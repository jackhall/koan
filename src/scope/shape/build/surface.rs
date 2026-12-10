//! The **surfaced-name reader**: which names — and which operator groups — a
//! `USING <operand> SCOPE <body>` operand surfaces, read where the shape is built.
//!
//! The body is a block whose parameters are exactly those names, so a surfaced name resolves like
//! any other local and no coordinate names a member. That only works if the names are readable
//! statically, so the reader walks the operand's spine back to a declaration that states its
//! members — a `MODULE` or `GROUP` binder's body, the `SIG` an ascription at the site names, a
//! `LET` rooted at either, a value or type alias, a `WITH` pin, and a meet, `&`, of those — and
//! refuses anything else, a union included, naming the ascription the site needs.
//!
//! An operand that surfaces a `GROUP` — a group binder, or a `SIG` whose body holds a bodyless
//! `GROUP` head — surfaces its group too, so the body may write an operator run of its members. A
//! group is content, so the record a binder surfaces is the one its claim already holds and the
//! record a signature surfaces is built here, from the same member scan.
//!
//! The keyworded heads an operand declares are surfaced too, each under each of its keys: a
//! signature's bodyless heads, as records of where each head, its `SIG` and the ascription naming
//! it are written, which the load types through the ascription's pins; and a `MODULE` or `GROUP`
//! body's definitions, as records of where each definition and the module's binder are written.
//! The block holds one registration per key, over every head at it.
//!
//! The reader records no mention and pushes no capture: it only reads names. The operand itself is
//! walked as an ordinary eager argument by the mention pass.
//!
//! It also answers how a value name is bound to a quantified function ([`Quantified`]): a module
//! body's member, read unmarked anywhere the load's walk instantiates it; a keyworded form's name
//! or a surfaced member, read only at a call's head; or any other binding, the load's walk's to
//! instantiate or refuse.
//!
//! See [README.md § Names that arrive at run time](../../README.md#names-that-arrive-at-run-time).

use crate::memory::{BumpAllocator, BumpVec, collect, resident};
use crate::parse::BuiltinShapeId;
use crate::parse::quantifier_entries;
use crate::parse::{BinderSurface, BucketKeys, fn_def_binder_bucket, op_def_binder_bucket};
use crate::parse::{BodyKind, DefinitionKind, Role};
use crate::parse::{ExpressionPart, KEYWORDS, KExpression, KeyElement, Mark};
use crate::symbols::{BinderSymbol, KeywordSymbol, StaticName};
use crate::type_lattice::DeclaredGroup;

use super::super::super::groups::{
    BuiltinGroup, Claim, builtin_equal, declared_group, groups_equal,
};
use super::super::{Position, ShapeError, ShapeKind, Site, Slot, SurfacedHead, Which};
use super::{Builder, body_of, quoted_body};
use crate::scope::signature::reads_type_parameters;
use crate::source::SourceRef;

/// The meet connector, `&`, whose operands a header surfaces together.
static MEET: StaticName<KeywordSymbol> = crate::static_name!(KeywordSymbol, "&");

/// What one operand surfaces: its names, sorted and each once, the operator groups the body may
/// chain under, and its signature's bodyless keyworded heads. The binders pass sorts the names
/// into layout order, so the reader owes no ordering of its own; a meet's operands may each
/// declare one name, which the block binds once.
pub(super) struct Surfaced<'x, 'graph> {
    pub names: BumpVec<'x, BinderSymbol>,
    pub groups: BumpVec<'x, &'graph DeclaredGroup<'graph>>,
    /// The names among `names` bound to quantified functions, read only at the head of a call.
    pub quantified: BumpVec<'x, BinderSymbol>,
    /// Each surfaced head, under each bucket key a definition with that head registers at.
    pub heads: BumpVec<'x, SurfacedKey<'graph>>,
    /// The draft level the block will be built at, which each head's places count hops from.
    body: usize,
}

/// One bucket key a surfaced head registers the block at: the head, the key, which of the head's
/// keys it is, and whether the head is an operator's.
#[derive(Clone, Copy)]
pub(super) struct SurfacedKey<'graph> {
    pub head: SurfacedHead<'graph>,
    pub elements: &'graph [KeyElement],
    pub which: Which,
    pub operator: bool,
}

impl<'x, 'graph> Surfaced<'x, 'graph> {
    pub(super) fn new(scratch: BumpAllocator<'x>) -> Self {
        Surfaced {
            names: BumpVec::new_in(scratch),
            groups: BumpVec::new_in(scratch),
            quantified: BumpVec::new_in(scratch),
            heads: BumpVec::new_in(scratch),
            body: 0,
        }
    }
}

impl<'graph, 'x> Builder<'graph, 'x, '_> {
    /// The names `node`'s operand surfaces — `node` being a whole `USING … SCOPE` form at
    /// `statement` of the draft at `level`.
    pub(super) fn surfaced(
        &self,
        level: usize,
        statement: u32,
        node: &KExpression<'graph>,
        out: &mut Surfaced<'x, 'graph>,
    ) -> Result<(), ShapeError<'graph>> {
        let operand = &node
            .parts
            .get(1)
            .ok_or(ShapeError::Malformed {
                form: BuiltinShapeId::UsingScope,
                at: node.source,
            })?
            .value;
        // One rule applied per unit of fuel, so an alias that names itself terminates.
        let mut fuel = self
            .chain
            .iter()
            .map(|draft| draft.nodes.len())
            .sum::<usize>()
            + 1;
        let at = Position::statement(statement as usize);
        out.body = level + 1;
        self.value_names(level, at, operand, out, &mut fuel)
            .map_err(|()| ShapeError::Unsurfaced {
                at: self.part_source(level, statement, self.site(level, operand)),
                site: self.site(level, operand),
            })?;
        // A name two operands of a meet both declare is surfaced once.
        for names in [&mut out.names, &mut out.quantified] {
            names.sort_unstable();
            names.dedup();
        }
        Ok(())
    }

    /// The names the value `part` denotes, read in the draft at `level` at position `at`.
    fn value_names(
        &self,
        level: usize,
        at: Position,
        part: &ExpressionPart<'graph>,
        out: &mut Surfaced<'x, 'graph>,
        fuel: &mut usize,
    ) -> Result<(), ()> {
        spend(fuel)?;
        match part {
            ExpressionPart::Expression(node) => {
                match node.cache().builtin_shape().map(|shape| shape.id) {
                    Some(BuiltinShapeId::AscribeOpaque | BuiltinShapeId::AscribeTransparent) => {
                        let signature = &node.parts.get(2).ok_or(())?.value;
                        let ascription = (level, self.site(level, signature));
                        self.type_names(level, at, signature, ascription, out, fuel)
                    }
                    Some(_) => Err(()),
                    // A parenthesized operand wrapping one part is that part.
                    None => match node.parts {
                        [only] => self.value_names(level, at, &only.value, out, fuel),
                        _ => Err(()),
                    },
                }
            }
            ExpressionPart::Identifier(name) => {
                let name = BinderSymbol::Value(*name);
                let (level, at, slot, statement) = self.declaring(level, name, at).ok_or(())?;
                match statement
                    .cache()
                    .builtin_shape()
                    .map(|shape| shape.id.without_over())
                {
                    Some(
                        BuiltinShapeId::Module
                        | BuiltinShapeId::GroupFoldLeft
                        | BuiltinShapeId::GroupFoldRight
                        | BuiltinShapeId::GroupPairwiseFoldLeft
                        | BuiltinShapeId::GroupPairwiseFoldRight,
                    ) => {
                        self.surfaced_group(statement, out)?;
                        let module = ((out.body - level) as u32, slot);
                        body_binders(statement, module, out)
                    }
                    Some(BuiltinShapeId::LetValue) => {
                        let rhs = role_part(statement, Role::Rhs).ok_or(())?;
                        self.value_names(level, at, rhs, out, fuel)
                    }
                    // An annotated binder holds its value to its type, as `:!` does.
                    Some(BuiltinShapeId::LetAnnotated) => {
                        let annotation = role_part(statement, Role::TypeExpression).ok_or(())?;
                        let ascription = (level, self.site(level, annotation));
                        self.type_names(level, at, annotation, ascription, out, fuel)
                    }
                    _ => Err(()),
                }
            }
            _ => Err(()),
        }
    }

    /// The members the type `part` declares, read in the draft at `level` at position `at`, beside
    /// the level and site of the ascription that wrote it.
    fn type_names(
        &self,
        level: usize,
        at: Position,
        part: &ExpressionPart<'graph>,
        ascription: (usize, Site),
        out: &mut Surfaced<'x, 'graph>,
        fuel: &mut usize,
    ) -> Result<(), ()> {
        spend(fuel)?;
        match part {
            ExpressionPart::Expression(node) | ExpressionPart::SigiledTypeExpr(node) => {
                let keyword = |part: &ExpressionPart<'_>, expected: &StaticName<KeywordSymbol>| matches!(part, ExpressionPart::Keyword(symbol) if *symbol == expected.symbol());
                let mut names = |part| self.type_names(level, at, part, ascription, out, fuel);
                match node.parts {
                    [only] => names(&only.value),
                    // `<Sig> WITH {…}`: a pin changes no name.
                    [pinned, with, _] if keyword(&with.value, &KEYWORDS.with) => {
                        names(&pinned.value)
                    }
                    // A meet declares what each operand does.
                    [left, meet, right] if keyword(&meet.value, &MEET) => {
                        names(&left.value)?;
                        names(&right.value)
                    }
                    [meet, operands] if keyword(&meet.value, &MEET) => {
                        let ExpressionPart::ListLiteral(operands) = operands.value else {
                            return Err(());
                        };
                        for operand in operands.iter() {
                            names(operand.as_part().ok_or(())?)?;
                        }
                        Ok(())
                    }
                    // A union, or any other connector, declares no one set of names.
                    _ => Err(()),
                }
            }
            ExpressionPart::Type(name) if self.skips(name) => Err(()),
            ExpressionPart::Type(name) => {
                let name = BinderSymbol::Type(*name);
                let (level, at, slot, statement) = self.declaring(level, name, at).ok_or(())?;
                match statement.cache().builtin_shape().map(|shape| shape.id) {
                    Some(BuiltinShapeId::Sig | BuiltinShapeId::QuantifiedSig) => {
                        let hops = |declared: usize| (out.body - declared) as u32;
                        let places = ((hops(level), slot), (hops(ascription.0), ascription.1));
                        self.sig_members(statement, places, out)
                    }
                    Some(BuiltinShapeId::LetValue) => {
                        let rhs = role_part(statement, Role::Rhs).ok_or(())?;
                        self.type_names(level, at, rhs, ascription, out, fuel)
                    }
                    _ => Err(()),
                }
            }
            _ => Err(()),
        }
    }

    /// The groups a `USING` body holds, out of the ones its operand surfaced: the ones it does not
    /// already have.
    ///
    /// A group equal to a builtin one, and a group an enclosing frame already holds, say nothing
    /// new and are dropped. Anything else that would give a member a second chaining — a builtin
    /// group covering it, a `UNARY OP` marking it, a visible group that is not this one — is
    /// refused, since a symbol chains one way for the whole build.
    pub(super) fn surfaced_groups(
        &self,
        at: SourceRef,
        surfaced: &Surfaced<'x, 'graph>,
    ) -> Result<BumpVec<'x, &'graph DeclaredGroup<'graph>>, ShapeError<'graph>> {
        let mut kept = BumpVec::new_in(self.scratch);
        for group in surfaced.groups.iter() {
            if builtin_equal(group) {
                continue;
            }
            let refused = |symbol| ShapeError::RedeclaresGroup { symbol, at };
            let mut already = false;
            for member in group.members {
                if BuiltinGroup::of(*member).is_some()
                    || matches!(self.claims.get(*member), Some(Claim::Unary))
                {
                    return Err(refused(*member));
                }
                match self.frame.visible(*member) {
                    Some(visible) if groups_equal(visible, group) => already = true,
                    Some(_) => return Err(refused(*member)),
                    None => {}
                }
            }
            if !already {
                kept.push(*group);
            }
        }
        Ok(kept)
    }

    /// The group a `GROUP` binder surfaces: the one record its claim already holds, so a group
    /// surfaced twice is surfaced once. A `GROUP` written out equal to a builtin group claims
    /// nothing and surfaces nothing — the language already says what it says.
    fn surfaced_group(
        &self,
        statement: &KExpression<'graph>,
        out: &mut Surfaced<'x, 'graph>,
    ) -> Result<(), ()> {
        let Some(declared) = declared_group(statement, self.scratch)? else {
            return Ok(());
        };
        let first = *declared.members.first().ok_or(())?;
        if let Some(Claim::Group(record)) = self.claims.get(first) {
            out.groups.push(record);
        }
        Ok(())
    }

    /// The names a `SIG` declares — its head parameters and its body's members — the groups its
    /// bodyless `GROUP` heads do, and its bodyless `EXPR` and `OP` heads, each under the keys a
    /// definition with that head registers at, beside `places`: where the `SIG`'s binder and the
    /// ascription naming it lie, in hops from the block. Anything else in a signature body is read
    /// by nobody here.
    ///
    /// A signature's group lives in its operator channel, so no claim holds a record for it and one
    /// is built here, in program storage, from the same member scan a `GROUP` statement takes.
    fn sig_members(
        &self,
        statement: &KExpression<'graph>,
        (signature, ascription): ((u32, Slot), (u32, Site)),
        out: &mut Surfaced<'x, 'graph>,
    ) -> Result<(), ()> {
        if let Some(group) = role_part(statement, Role::Quantifiers) {
            for entry in quantifier_entries(group) {
                out.names.push(BinderSymbol::Type(entry.name.ok_or(())?));
            }
        }
        let definition =
            role_part(statement, Role::Definition(DefinitionKind::Members)).ok_or(())?;
        let ExpressionPart::ListLiteral(members) = definition else {
            return Err(());
        };
        for member in members.iter() {
            let line = (member.as_part().and_then(quoted_body))
                .ok_or(())?
                .statement_spine();
            match line.cache().builtin_shape().map(|shape| shape.id) {
                Some(BuiltinShapeId::LetValue) => {
                    out.names.push(
                        line.statement_binder_plan()
                            .and_then(|plan| plan.name)
                            .ok_or(())?,
                    );
                }
                Some(BuiltinShapeId::Val) => {
                    let ExpressionPart::Identifier(name) = line.parts.get(1).ok_or(())?.value
                    else {
                        return Err(());
                    };
                    out.names.push(BinderSymbol::Value(name));
                    if role_part(line, Role::TypeExpression).is_some_and(quantified_type) {
                        out.quantified.push(BinderSymbol::Value(name));
                    }
                }
                Some(
                    BuiltinShapeId::GroupHeadFoldLeft
                    | BuiltinShapeId::GroupHeadFoldRight
                    | BuiltinShapeId::GroupHeadPairwiseFoldLeft
                    | BuiltinShapeId::GroupHeadPairwiseFoldRight,
                ) => {
                    // Scanned into scratch, then re-homed: the record a held group names is read
                    // by every activation, so it rests in program storage.
                    let group = declared_group(line, self.scratch)?.ok_or(())?;
                    let writer = self.brand.writer();
                    out.groups.push(resident(
                        writer,
                        DeclaredGroup {
                            members: collect(writer, group.members.iter().copied()),
                            mode: group.mode,
                        },
                    ));
                }
                Some(
                    id @ (BuiltinShapeId::ExpressionHead
                    | BuiltinShapeId::QuantifiedExpressionHead
                    | BuiltinShapeId::OperatorHead
                    | BuiltinShapeId::OperatorHeadReturning
                    | BuiltinShapeId::UnaryOperatorHeadReturning),
                ) => {
                    let writer = self.brand.writer();
                    let keys = match id {
                        BuiltinShapeId::ExpressionHead
                        | BuiltinShapeId::QuantifiedExpressionHead => {
                            fn_def_binder_bucket(writer, line)
                        }
                        _ => op_def_binder_bucket(writer, line),
                    }
                    .ok_or(())?;
                    let head = SurfacedHead::Signature {
                        head: line,
                        signature,
                        ascription,
                    };
                    let operator = !matches!(
                        id,
                        BuiltinShapeId::ExpressionHead | BuiltinShapeId::QuantifiedExpressionHead
                    );
                    push_keys(head, keys, operator, out);
                }
                // A result-less `UNARY OP` head is refused where the signature is typed.
                Some(BuiltinShapeId::UnaryOperatorHead) => {}
                _ => return Err(()),
            }
        }
        Ok(())
    }

    /// How the value `name`, read through `mark` in the draft at `level` at `at`, is bound to a
    /// quantified function: see [`Quantified`]. [`Builder::resolve`]'s walk, with nothing recorded:
    /// a `$` name skips each local up to its code and reads outward from there, unmarked, and any
    /// other name stops at its code, since a `\` name is what an `EVAL` offers, checked there.
    pub(super) fn quantified(
        &self,
        level: usize,
        name: BinderSymbol,
        at: Position,
        mark: Option<Mark>,
    ) -> Quantified {
        if !matches!(name, BinderSymbol::Value(_)) {
            return Quantified::No;
        }
        let (mut level, mut at, mut mark) = (level, at, mark);
        loop {
            let draft = &self.chain[level];
            let names = draft.channels();
            if !mark.is_some_and(Mark::is_bound)
                && let Some(index) = names.find(name)
                && at.sees(names.get(index))
            {
                return match names.get(index).0.checked_sub(1) {
                    Some(statement) => {
                        let statement = draft.nodes[statement as usize].statement_spine();
                        match statement.cache().builtin_shape().map(|shape| shape.id) {
                            Some(BuiltinShapeId::CombinedQuantifiedExpression) => {
                                Quantified::CallOnly
                            }
                            Some(BuiltinShapeId::CombinedExpression)
                                if binds_own_variable(statement) =>
                            {
                                Quantified::CallOnly
                            }
                            _ if draft.kind == ShapeKind::Module
                                && quantified_statement(statement) =>
                            {
                                Quantified::Member
                            }
                            _ => Quantified::No,
                        }
                    }
                    None if draft.quantified.contains(&name) => Quantified::CallOnly,
                    None => Quantified::No,
                };
            }
            match (draft.named, draft.kind, mark) {
                // A traced body's `$` name reads where its quote is written, and its `\` name
                // outside it; an unmarked one stops at it.
                (Some(written), _, Some(Mark::Written(_) | Mark::Filled(_))) => {
                    (level, at, mark) = (written, self.chain[written].end(), None);
                    continue;
                }
                (Some(_), _, Some(Mark::Built)) => mark = None,
                (Some(_), _, None) => return Quantified::No,
                (None, ShapeKind::Code, Some(Mark::Written(_) | Mark::Filled(_))) => mark = None,
                (None, ShapeKind::Program | ShapeKind::Code, _) => return Quantified::No,
                _ => {}
            }
            let Some(parent) = level.checked_sub(1) else {
                return Quantified::No;
            };
            level = parent;
            at = self.chain[level].boundary();
        }
    }

    /// The draft level, the position a read there takes, the slot `name` binds and the statement
    /// declaring it — [`Builder::resolve`]'s walk with nothing recorded. `None` for a builtin, a
    /// parameter (which declares no statement), a hole of a quote's code, and a name with no
    /// binding at all.
    fn declaring(
        &self,
        level: usize,
        name: BinderSymbol,
        at: Position,
    ) -> Option<(usize, Position, Slot, &KExpression<'graph>)> {
        let (mut level, mut at) = (level, at);
        loop {
            let draft = &self.chain[level];
            let names = draft.channels();
            if let Some(index) = names.find(name)
                && at.sees(names.get(index))
            {
                let declared = names.get(index);
                let statement = declared.0.checked_sub(1)? as usize;
                let statement = draft.nodes[statement].statement_spine();
                return Some((level, declared, Slot(index as u32), statement));
            }
            if matches!(draft.kind, ShapeKind::Program | ShapeKind::Code) {
                return None;
            }
            level = level.checked_sub(1)?;
            at = self.chain[level].boundary();
        }
    }
}

/// The names the body of a `MODULE` or `GROUP` binder binds, read through the very call the binders
/// pass makes, so the two cannot drift, which of them are bound to quantified functions, and each
/// definition's keys, the binder lying at `module`.
fn body_binders<'graph>(
    statement: &KExpression<'graph>,
    module: (u32, Slot),
    out: &mut Surfaced<'_, 'graph>,
) -> Result<(), ()> {
    let body = body_of(role_part(statement, Role::Body(BodyKind::Module)).ok_or(())?).ok_or(())?;
    for (line, _) in body.body_statements() {
        let Some(plan) = line.statement_binder_plan() else {
            continue;
        };
        if let Some(name) = plan.name {
            out.names.push(name);
            if quantified_statement(line) {
                out.quantified.push(name);
            }
        }
        if let Some(keys) = plan.buckets {
            let definition = line.statement_spine();
            let operator = definition
                .cache()
                .builtin_shape()
                .and_then(|form| form.binder)
                .is_some_and(|binder| binder.surface == BinderSurface::OperatorDef);
            let head = SurfacedHead::Body { definition, module };
            push_keys(head, keys, operator, out);
        }
    }
    Ok(())
}

/// Push `head` under each of its `keys`, a unary operator's two keys told apart.
fn push_keys<'graph>(
    head: SurfacedHead<'graph>,
    keys: BucketKeys<'graph>,
    operator: bool,
    out: &mut Surfaced<'_, 'graph>,
) {
    for (which, elements) in keys.iter().enumerate() {
        out.heads.push(SurfacedKey {
            head,
            elements,
            which: Which::of(keys.count(), which),
            operator,
        });
    }
}

/// How a value name is bound to a quantified function, which decides where it may be read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Quantified {
    /// Not quantified, or a plain `LET` of a quantified `FN` outside a module body: the load's walk
    /// instantiates that binding or refuses it.
    No,
    /// A module body's plain `LET` of a quantified `FN`: read at the head of a call, or unmarked
    /// where the load's walk instantiates it.
    Member,
    /// A keyworded form's name, or a quantified member a `USING … SCOPE` body surfaces: read only at
    /// the head of a call.
    CallOnly,
}

/// Whether `statement`'s value is a quantified function a keyworded form binds: a
/// `LET … = FN EXPR FOR ALL …`, or a bare `EXPR FOR ALL …` definition.
pub(super) fn quantified_value(statement: &KExpression<'_>) -> bool {
    match statement.cache().builtin_shape().map(|shape| shape.id) {
        Some(
            BuiltinShapeId::CombinedQuantifiedExpression
            | BuiltinShapeId::QuantifiedExpressionDefinition,
        ) => true,
        Some(BuiltinShapeId::CombinedExpression | BuiltinShapeId::ExpressionDefinition) => {
            binds_own_variable(statement)
        }
        _ => false,
    }
}

/// Whether `statement` binds a quantified function: a `LET` of a quantified `FN`, or a
/// `LET … = FN EXPR FOR ALL …`, or either spelled without `FOR ALL` over a slot binding a variable.
fn quantified_statement(statement: &KExpression<'_>) -> bool {
    match statement.cache().builtin_shape().map(|shape| shape.id) {
        Some(BuiltinShapeId::CombinedQuantifiedExpression) => true,
        Some(BuiltinShapeId::CombinedExpression) => binds_own_variable(statement),
        Some(BuiltinShapeId::LetValue) => role_part(statement, Role::Rhs).is_some_and(|rhs| {
            written_as(rhs, BuiltinShapeId::QuantifiedLambda)
                || form_node(rhs, BuiltinShapeId::Lambda).is_some_and(binds_own_variable)
        }),
        _ => false,
    }
}

/// Whether a signature member's type part is a quantified function type or expression shape: one
/// written with a `FOR ALL`, or one a slot of which binds a variable.
fn quantified_type(part: &ExpressionPart<'_>) -> bool {
    written_as(part, BuiltinShapeId::QuantifiedLambdaType)
        || written_as(part, BuiltinShapeId::QuantifiedExpressionHead)
        || form_node(part, BuiltinShapeId::LambdaType).is_some_and(binds_own_variable)
        || form_node(part, BuiltinShapeId::ExpressionHead).is_some_and(binds_own_variable)
}

/// Whether the callable or callable type `node` declares has a slot binding a variable: a type
/// parameter its signature's own types or its return read ([`reads_type_parameters`]), which makes
/// it quantified as a `FOR ALL` does — decided by the head's syntax alone.
pub(super) fn binds_own_variable(node: &KExpression<'_>) -> bool {
    let (Some(signature), Some(ret)) = (
        role_part(node, Role::Signature).or_else(|| role_part(node, Role::Head)),
        role_part(node, Role::TypeExpression),
    ) else {
        return false;
    };
    reads_type_parameters(signature, ret)
}

/// `part`, through one-part wrappers and a sigil, where it is a node of the form `id`.
fn form_node<'n, 'g>(
    part: &'n ExpressionPart<'g>,
    id: BuiltinShapeId,
) -> Option<&'n KExpression<'g>> {
    let (ExpressionPart::Expression(node) | ExpressionPart::SigiledTypeExpr(node)) = part else {
        return None;
    };
    match (node.cache().builtin_shape(), node.parts) {
        (Some(form), _) => (form.id == id).then_some(node),
        (None, [only]) => form_node(&only.value, id),
        _ => None,
    }
}

/// Whether `part`, through one-part wrappers and a sigil, is a node of the form `id`.
fn written_as(part: &ExpressionPart<'_>, id: BuiltinShapeId) -> bool {
    let (ExpressionPart::Expression(node) | ExpressionPart::SigiledTypeExpr(node)) = part else {
        return false;
    };
    match (node.cache().builtin_shape(), node.parts) {
        (Some(form), _) => form.id == id,
        (None, [only]) => written_as(&only.value, id),
        _ => false,
    }
}

/// The one part of `node` its form gives `role`.
fn role_part<'n, 'graph>(
    node: &'n KExpression<'graph>,
    role: Role,
) -> Option<&'n ExpressionPart<'graph>> {
    let form = node.cache().builtin_shape()?;
    form.roles()
        .zip(node.parts)
        .find(|(held, _)| *held == role)
        .map(|(_, part)| &part.value)
}

/// One rule's worth of fuel.
fn spend(fuel: &mut usize) -> Result<(), ()> {
    *fuel = fuel.checked_sub(1).ok_or(())?;
    Ok(())
}
