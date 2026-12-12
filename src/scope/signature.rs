//! What a callable's signature declares for its body: the `<name> :<Type>` pairs of a quoted `EXPR`
//! head and a record schema's fields as parameters, the names of a `FOR ALL` list or dict — bounded
//! or not — as type parameters, `_` and a rank as nothing.
//!
//! The signature's *types*, a `FOR ALL` name's bound among them, are read where the form runs, so
//! they are mentions of the enclosing shape; only the names are the body's. A type reading one of
//! the head's own parameters — `elem.Carrier`, `TYPE OF elem` — is a **head read**, no mention:
//! the body declares a hidden type slot for each ([`read_head_reads`]), and the elaborator reads it
//! with the head's group ([`src/elaborate/README.md` § A head reading its
//! parameters](../elaborate/README.md#a-head-reading-its-parameters)).

use crate::memory::BumpVec;
use crate::parse::{
    SlotLabel, declarator_parameters, next_is_type_slot, quantifier_entries, slot_label,
};

pub(crate) use crate::parse::quoted_body;
use crate::parse::{BodyKind, BuiltinShapeId, ExpressionPart, KExpression, Role};
use crate::symbols::{BinderSymbol, HeadRead, TypeSymbol, ValueSymbol};

use super::spelling::{SpelledRoot, path_spelling, type_of_operand, value_chain_root};

/// The label of the `<label> :<Type>` pair starting at `index`, if one starts there: a name, `_`, or
/// a rank. Only a name declares anything.
pub(crate) fn pair_label(run: &KExpression<'_>, index: usize) -> Option<SlotLabel> {
    let label = slot_label(&run.parts[index].value)?;
    next_is_type_slot(run.parts, index + 1).then_some(label)
}

/// The run of pairs a signature part holds: a `:{…}` schema's field list or a quoted `EXPR` head.
pub(crate) fn signature_run<'graph>(
    part: &ExpressionPart<'graph>,
) -> Option<&'graph KExpression<'graph>> {
    match part {
        ExpressionPart::RecordType(node) | ExpressionPart::QuotedExpression(node) => Some(node),
        _ => None,
    }
}

/// Push every name `part` declares as a signature onto `into`.
pub(crate) fn declare_parameters(part: &ExpressionPart<'_>, into: &mut BumpVec<'_, BinderSymbol>) {
    let Some(run) = signature_run(part) else {
        return;
    };
    let mut index = 0;
    while index < run.parts.len() {
        match pair_label(run, index) {
            Some(label) => {
                into.extend(label.name());
                index += 2;
            }
            None => index += 1,
        }
    }
}

/// The type parameters a callable's signature reads in its own types: each name a `<Name> :<Type>`
/// pair of `signature` declares that some pair's type part or the return `ret` reads, beside its
/// slot — the pair's position among the pairs. Each is a variable of the callable's own group,
/// which that slot **binds**: a call solves it to the type the slot's argument names.
pub(crate) fn read_type_parameters<'x>(
    signature: &ExpressionPart<'_>,
    ret: &ExpressionPart<'_>,
    scratch: crate::memory::BumpAllocator<'x>,
) -> BumpVec<'x, (u16, TypeSymbol)> {
    let mut read = BumpVec::new_in(scratch);
    let Some(run) = signature_run(signature) else {
        return read;
    };
    let mut types = BumpVec::new_in(scratch);
    let mut declared = BumpVec::new_in(scratch);
    let (mut index, mut slot) = (0, 0u16);
    while index < run.parts.len() {
        match pair_label(run, index) {
            Some(label) => {
                types.push(&run.parts[index + 1].value);
                if let Some(BinderSymbol::Type(name)) = label.name() {
                    declared.push((slot, name));
                }
                slot += 1;
                index += 2;
            }
            None => index += 1,
        }
    }
    read.extend(declared.iter().copied().filter(|(_, name)| {
        reads_type_name(ret, *name) || types.iter().any(|part| reads_type_name(part, *name))
    }));
    read
}

/// The signature part and return part of `form`, a callable form with a written body: `None` for an
/// operator, whose head reads none of its parameters, and for every other form.
pub(crate) fn callable_head<'graph>(
    form: &KExpression<'graph>,
) -> Option<(
    &'graph ExpressionPart<'graph>,
    &'graph ExpressionPart<'graph>,
)> {
    let shape = form.cache().builtin_shape()?;
    let (mut signature, mut ret, mut lambda) = (None, None, false);
    for (role, part) in shape.roles().zip(form.parts) {
        match role {
            Role::Signature | Role::Head => signature = Some(&part.value),
            Role::TypeExpression if ret.is_none() => ret = Some(&part.value),
            Role::Body(BodyKind::Lambda) => lambda = true,
            _ => {}
        }
    }
    lambda.then_some((signature?, ret?))
}

/// The value parameters a signature's `<name> :<Type>` pairs declare, in written order.
fn value_parameters<'x>(
    signature: &ExpressionPart<'_>,
    scratch: crate::memory::BumpAllocator<'x>,
) -> BumpVec<'x, ValueSymbol> {
    let mut names = BumpVec::new_in(scratch);
    let Some(run) = signature_run(signature) else {
        return names;
    };
    let mut index = 0;
    while index < run.parts.len() {
        match pair_label(run, index) {
            Some(label) => {
                if let Some(BinderSymbol::Value(name)) = label.name() {
                    names.push(name);
                }
                index += 2;
            }
            None => index += 1,
        }
    }
    names
}

/// Each distinct **head read** a callable's signature makes of its own parameters, in the order a
/// walk of its pairs' types, then its return `ret`, meets them: `elem.Carrier`, a path rooted at a
/// value parameter with no member between, or `TYPE OF elem`. A read through a member of the
/// parameter, `elem.inner.Carrier`, is no head read; the elaborator refuses it. A function type or
/// expression shape written inside the head reads its own parameters, so the walk does not enter
/// one.
pub(crate) fn read_head_reads<'x>(
    signature: &ExpressionPart<'_>,
    ret: &ExpressionPart<'_>,
    scratch: crate::memory::BumpAllocator<'x>,
) -> BumpVec<'x, (ValueSymbol, HeadRead)> {
    let mut reads = BumpVec::new_in(scratch);
    let parameters = value_parameters(signature, scratch);
    if parameters.is_empty() {
        return reads;
    }
    let mut each = |part: &ExpressionPart<'_>| {
        head_reads_in(part, &parameters, scratch, &mut |read| {
            if !reads.contains(&read) {
                reads.push(read);
            }
        })
    };
    if let Some(run) = signature_run(signature) {
        let mut index = 0;
        while index < run.parts.len() {
            match pair_label(run, index) {
                Some(_) => {
                    each(&run.parts[index + 1].value);
                    index += 2;
                }
                None => index += 1,
            }
        }
    }
    each(ret);
    reads
}

/// Hand `found` each head read of one of `parameters` the type expression `part` makes.
fn head_reads_in(
    part: &ExpressionPart<'_>,
    parameters: &[ValueSymbol],
    scratch: crate::memory::BumpAllocator<'_>,
    found: &mut dyn FnMut((ValueSymbol, HeadRead)),
) {
    let node = match part {
        ExpressionPart::Expression(node)
        | ExpressionPart::SigiledTypeExpr(node)
        | ExpressionPart::RecordType(node) => node,
        ExpressionPart::ListLiteral(items) => {
            for item in items.iter() {
                head_reads_in(item.part(), parameters, scratch, found);
            }
            return;
        }
        ExpressionPart::DictLiteral(pairs) => {
            for (key, value) in pairs.iter() {
                head_reads_in(key, parameters, scratch, found);
                head_reads_in(value, parameters, scratch, found);
            }
            return;
        }
        ExpressionPart::RecordLiteral(pairs) => {
            for (_, value) in pairs.iter() {
                head_reads_in(value, parameters, scratch, found);
            }
            return;
        }
        _ => return,
    };
    if let Some(spelled) = path_spelling(node, scratch)
        && let SpelledRoot::Name(ExpressionPart::Identifier(root)) = spelled.root
    {
        if spelled.chain.is_empty() && parameters.contains(root) {
            found((*root, HeadRead::Member(spelled.label)));
        }
        return;
    }
    if let Some(operand) = type_of_operand(node) {
        if let Some((root, true)) = value_chain_root(operand)
            && parameters.contains(&root)
        {
            found((root, HeadRead::TypeOf));
        }
        return;
    }
    if node.cache().builtin_shape().is_some_and(|form| {
        matches!(
            form.id,
            BuiltinShapeId::LambdaType
                | BuiltinShapeId::QuantifiedLambdaType
                | BuiltinShapeId::ExpressionHead
                | BuiltinShapeId::QuantifiedExpressionHead
        )
    }) {
        return;
    }
    for inner in node.parts {
        head_reads_in(&inner.value, parameters, scratch, found);
    }
}

/// Whether the type expression `part` reads the type name `name` anywhere in it.
fn reads_type_name(part: &ExpressionPart<'_>, name: TypeSymbol) -> bool {
    match part {
        ExpressionPart::Type(read) => *read == name,
        ExpressionPart::Expression(node)
        | ExpressionPart::SigiledTypeExpr(node)
        | ExpressionPart::RecordType(node)
        | ExpressionPart::QuotedExpression(node) => node
            .parts
            .iter()
            .any(|inner| reads_type_name(&inner.value, name)),
        ExpressionPart::ListLiteral(items) => {
            items.iter().any(|item| reads_type_name(item.part(), name))
        }
        ExpressionPart::DictLiteral(pairs) => pairs
            .iter()
            .any(|(key, value)| reads_type_name(key, name) || reads_type_name(value, name)),
        _ => false,
    }
}

/// Push every type parameter a `FOR ALL` group declares onto `into`, bounded or not. A malformed
/// entry declares nothing; the elaborator refuses it.
pub(crate) fn declare_quantifiers(part: &ExpressionPart<'_>, into: &mut BumpVec<'_, BinderSymbol>) {
    into.extend(quantifier_entries(part).filter_map(|entry| entry.name.map(BinderSymbol::Type)));
}

/// Push every type parameter a `(<P>… -> <Name>)` family head names onto `into` — a parameterized
/// `UNION`'s, which its variants' payloads read.
pub(crate) fn declare_family_parameters(
    part: &ExpressionPart<'_>,
    into: &mut BumpVec<'_, BinderSymbol>,
) {
    into.extend(declarator_parameters(part).map(BinderSymbol::Type));
}

/// The bound parts a `FOR ALL` group writes, in written order. A bound is a type expression read
/// where the form runs, so its names are mentions of the enclosing shape.
pub(crate) fn quantifier_bounds<'g>(
    part: &ExpressionPart<'g>,
) -> impl Iterator<Item = &'g ExpressionPart<'g>> {
    quantifier_entries(part).filter_map(|entry| entry.bound)
}

/// The statements of an in-place body part, if it is a parenthesized body.
pub(crate) fn body_of<'graph>(
    part: &ExpressionPart<'graph>,
) -> Option<&'graph KExpression<'graph>> {
    match part {
        ExpressionPart::Expression(node) => Some(node),
        _ => None,
    }
}

/// The quote a binding's right-hand side `rhs` traces to: a written quote holding no splice, whose
/// code the load builds where it is written. The one rule an `EVAL`'s operand and a callable's
/// body share when the load follows a name to its quote.
pub(crate) fn traced_quote<'graph>(
    rhs: &'graph ExpressionPart<'graph>,
) -> Option<&'graph KExpression<'graph>> {
    match rhs {
        ExpressionPart::QuotedExpression(code) if !code.composes() => Some(code),
        _ => None,
    }
}
