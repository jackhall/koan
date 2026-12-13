//! One type expression, part by part: a name read through the activation, a composite built from
//! the handles its parts elaborate to.
//!
//! A part elaborates to a [`Parametric`] type: a `FOR ALL` name reads as its quantified variable, a
//! signature's head parameter as itself, and a run-bound name at load as its lexical variable. A
//! quantified callable's type is a [`Scheme`](crate::type_lattice::Scheme), written only as the
//! whole type of a signature member ([`Elaborator::part_declared`]). An operand whose value over a
//! variable can differ from substituting first — a meet, a projection's owner, an application's
//! head, a `NEEDING` kind — is read concrete.

use std::cell::Cell;

use super::judge;
use super::reads::{Reads, TypeAt, ValueAt};
use crate::memory::{BumpAllocator, BumpVec};
use crate::parse::{BuiltinShapeId, KEYWORDS};
use crate::parse::{ExpressionPart, KExpression};
use crate::parse::{SlotLabel, needed_entry, needing, quantifier_entries};
use crate::scope::{
    Coordinate, Elaboration, PathSpelling, Rule, Site, Slot, SpelledRoot, Spelling, Target, WIDEST,
    Width, applied, declared_member, declared_variant, head_params, pair_label, path_spelling,
    read_head_reads, read_type_parameters, signature_run, type_of_operand, unbuilt,
    value_chain_root, variant_named,
};
use crate::symbols::{
    BinderSymbol, HeadRead, KeywordSymbol, StaticName, Symbol, SymbolInterner, TypeSymbol,
    ValueSymbol,
};
use crate::type_lattice::{
    Binding, DeclaredType, DispatchTokenElement, GroupIntern, KType, MeetMember, Parametric,
    PieceStep, SigOrigin, Step, TypeNode, dense_classes, meet_member, member,
};
use crate::values::Chain;

/// The head of a spelling over a head: closed, or a type declared over run-bound names.
enum Head {
    Closed(KType),
    Declared,
}

/// Why a type whose names are all closed is concrete.
const CLOSED: &str = "a type holding no variable is concrete";

/// The connector keywords of the formless composites.
struct Connectors {
    list: StaticName<KeywordSymbol>,
    of: StaticName<KeywordSymbol>,
    map: StaticName<KeywordSymbol>,
    union: StaticName<KeywordSymbol>,
    meet: StaticName<KeywordSymbol>,
}

static CONNECTORS: Connectors = Connectors {
    list: crate::static_name!(KeywordSymbol, "LIST"),
    of: crate::static_name!(KeywordSymbol, "OF"),
    map: crate::static_name!(KeywordSymbol, "MAP"),
    union: crate::static_name!(KeywordSymbol, "|"),
    meet: crate::static_name!(KeywordSymbol, "&"),
};

/// `part` as a type, its names read through `reader`: every name is the mention `reader`'s shape
/// recorded at its site, which must read as a type, save one a `FOR ALL` group inside `part`
/// declares.
pub fn type_expression<'graph, R: Reads<'graph> + ?Sized>(
    part: &ExpressionPart<'graph>,
    reader: &R,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Result<Parametric, Elaboration> {
    #[cfg(test)]
    super::elaborated();
    let groups = Groups::TOP;
    Elaborator {
        reader,
        types,
        scratch,
        fellows: Fellows::NONE,
        locals: &[],
        binder: Cell::new(false),
    }
    .part(part, &groups)
}

/// The `FOR ALL` groups enclosing a part, innermost first, and the head whose slot or return type
/// the part is part of.
#[derive(Clone, Copy)]
pub(super) struct Groups<'q, 'graph> {
    pub(super) names: &'q [TypeSymbol],
    /// Each name's bound, parallel to `names`. Empty while a group's own bounds are elaborated:
    /// every name then reads bounded by `Any`, and a bound holding one is refused.
    pub(super) bounds: &'q [KType],
    pub(super) outer: Option<&'q Groups<'q, 'graph>>,
    /// The head whose own parameters the part may read; `None` outside a head's types.
    pub(super) head: Option<&'q HeadParameters<'q, 'graph>>,
}

impl Groups<'_, '_> {
    /// No group and no head: what a type expression outside every callable's head reads under.
    pub(super) const TOP: Groups<'static, 'static> = Groups {
        names: &[],
        bounds: &[],
        outer: None,
        head: None,
    };
}

/// A head whose types may read its own parameters
/// ([§ A head reading its parameters](README.md#a-head-reading-its-parameters)). Each parameter's
/// declared type is elaborated once, before any read of it, and every read of it is answered then:
/// a pin, a member's type, a derived name, the declared type, or a **hidden variable** of the
/// head's group, numbered past the group's written names and named for rendering alone.
pub(super) struct HeadParameters<'q, 'graph> {
    /// Each value parameter beside its type part, in written order.
    parameters: &'q [(ValueSymbol, &'graph ExpressionPart<'graph>)],
    /// Each head read the head's types make, as [`read_head_reads`] lists them.
    reads: &'q [(ValueSymbol, HeadRead)],
    /// The group's written names, which the hidden variables follow and are named apart from.
    written: &'q [TypeSymbol],
    /// Each parameter's declared type as far as the head has read it, parallel to `parameters`.
    declared: &'q [Cell<Declared>],
    /// Each read's answer, parallel to `reads`: `None` until it is answered.
    answered: &'q [Cell<Option<Result<Parametric, ReadRefused>>>],
    /// Each hidden variable, in group order past the written names: at most one per read, and
    /// `None` past the last.
    hidden: &'q [Cell<Option<Hidden>>],
}

/// A parameter's declared type, as far as its head has read it.
#[derive(Clone, Copy)]
enum Declared {
    Unread,
    /// Being elaborated: a read of it now is a cycle.
    Reading,
    /// Elaborated, with each read of it applied: what the parameter is declared at.
    Read(Parametric),
}

/// One hidden variable of a head's group: the key of its hidden slot, where a head read of a
/// parameter mints it — a piece of a `FOR ALL` name its head reads, `Elt.size`, has none — its
/// render name, its bound and how a call solves it.
#[derive(Clone, Copy)]
pub(super) struct Hidden {
    pub(super) key: Option<TypeSymbol>,
    pub(super) name: TypeSymbol,
    pub(super) bound: KType,
    pub(super) binding: Binding,
}

/// What a head's member read of a parameter reads, where its declared type has the member.
enum MemberRead {
    /// This type: a pin, a manifest member's type, or a derived name.
    At(Parametric),
    /// A head parameter the declared type leaves unpinned, which a hidden variable pins.
    Unpinned,
    /// A head parameter some part of a meet leaves unpinned, beside the one type the parts fixing
    /// it fix it at, if any: one member for the whole meet, which that type or else a hidden
    /// variable pins in each open part, and which a binding of the head's own `FOR ALL` name has
    /// where it fits every part declaring it at one type.
    InMeet { fixed: Option<Parametric> },
    /// The member a binding of the head's own `FOR ALL` name at `of` fits its bound `through` at:
    /// a piece variable.
    Piece { of: u16, through: KType },
}

/// Why a head read is refused, worded at the read's site once it is met.
#[derive(Clone, Copy)]
enum ReadRefused {
    NoSuchMember { owner: Parametric, name: Symbol },
    Disagrees { owner: Parametric, name: Symbol },
    Unsupported,
    Elaborated(Elaboration),
}

impl<'q, 'graph> HeadParameters<'q, 'graph> {
    /// The head over `parameters` and `reads`, past a group written with `written`, room for
    /// `hidden` hidden variables, its state laid in `scratch`.
    fn new(
        parameters: &'q [(ValueSymbol, &'graph ExpressionPart<'graph>)],
        reads: &'q [(ValueSymbol, HeadRead)],
        written: &'q [TypeSymbol],
        hidden: usize,
        scratch: BumpAllocator<'q>,
    ) -> Self {
        HeadParameters {
            parameters,
            reads,
            written,
            declared: scratch
                .alloc_slice_fill_with(parameters.len(), |_| Cell::new(Declared::Unread)),
            answered: scratch.alloc_slice_fill_with(reads.len(), |_| Cell::new(None)),
            hidden: scratch.alloc_slice_fill_with(hidden, |_| Cell::new(None)),
        }
    }

    /// The position of `parameter` among the head's parameters.
    fn index(&self, parameter: ValueSymbol) -> Option<usize> {
        self.parameters
            .iter()
            .position(|(name, _)| *name == parameter)
    }

    /// The hidden variable of the read `read` of `parameter`, bounded by `bound` and solved as
    /// `binding` says: named its label, or the parameter capitalized.
    fn hide(
        &self,
        (types, symbols): (&Chain<'_, '_, '_, '_>, &SymbolInterner),
        (parameter, read): (ValueSymbol, HeadRead),
        bound: KType,
        binding: Binding,
    ) -> Parametric {
        let key = TypeSymbol::head_read(parameter, read);
        let tools = (types, symbols);
        match read {
            HeadRead::Member(label) => {
                let base = symbols.render(label.symbol());
                self.mint(tools, Some(key), &base, bound, binding)
            }
            HeadRead::TypeOf => {
                let written = symbols.render(parameter.symbol());
                self.mint(tools, Some(key), &Capitalized(&written), bound, binding)
            }
        }
    }

    /// The piece variable `binding` gives, a piece of one of the group's written names, bounded
    /// by `bound`: one per piece, named for it as [`mint`](Self::mint) names one.
    fn piece(
        &self,
        tools: (&Chain<'_, '_, '_, '_>, &SymbolInterner),
        base: &dyn std::fmt::Display,
        bound: KType,
        binding: Binding,
    ) -> Parametric {
        match self
            .hidden()
            .position(|held| held.key.is_none() && held.binding == binding)
        {
            Some(at) => tools.0.quantified(self.written.len() + at, bound),
            None => self.mint(tools, None, base, bound, binding),
        }
    }

    /// A new hidden variable keyed `key`, bounded by `bound` and solved as `binding` says, named
    /// `base` with the smallest free integer suffix where the group already holds that name.
    fn mint(
        &self,
        (types, symbols): (&Chain<'_, '_, '_, '_>, &SymbolInterner),
        key: Option<TypeSymbol>,
        base: &dyn std::fmt::Display,
        bound: KType,
        binding: Binding,
    ) -> Parametric {
        let taken = |name: TypeSymbol| {
            self.written.contains(&name) || self.hidden().any(|held| held.name == name)
        };
        let mut name = symbols.render_name(&base.to_string());
        let mut suffix = 2;
        while taken(name) {
            name = symbols.render_name(&format!("{base}{suffix}"));
            suffix += 1;
        }
        let count = self.hidden().count();
        self.hidden[count].set(Some(Hidden {
            key,
            name,
            bound,
            binding,
        }));
        types.quantified(self.written.len() + count, bound)
    }

    /// Record `answer` for the head read `read` of `parameter`.
    fn answer(
        &self,
        parameter: ValueSymbol,
        read: HeadRead,
        answer: Result<Parametric, ReadRefused>,
    ) {
        if let Some(at) = self.read_index(parameter, read) {
            self.answered[at].set(Some(answer));
        }
    }

    /// The answer to the head read `read` of `parameter`, where it is answered.
    fn answered(
        &self,
        parameter: ValueSymbol,
        read: HeadRead,
    ) -> Option<Result<Parametric, ReadRefused>> {
        self.answered[self.read_index(parameter, read)?].get()
    }

    /// The position of the head read `read` of `parameter` among the head's reads.
    fn read_index(&self, parameter: ValueSymbol, read: HeadRead) -> Option<usize> {
        self.reads
            .iter()
            .position(|each| *each == (parameter, read))
    }

    /// Every hidden variable, in group order.
    pub(super) fn hidden(&self) -> impl Iterator<Item = Hidden> + '_ {
        self.hidden.iter().map_while(Cell::get)
    }
}

/// A `FOR ALL` group as written: its names in written order, each with its elaborated bound —
/// `Any` for a name written without one — beside each name whose bound a callable's own group
/// writes over an encloser's names, with that bound as written: its laid bound is the bound's
/// upper end at every binding, and the run writes the binding's content in where the callable is
/// born.
pub(super) struct QuantifierGroup<'x> {
    pub(super) names: BumpVec<'x, TypeSymbol>,
    pub(super) bounds: BumpVec<'x, KType>,
    /// How a call solves each name: [`Binding::Names`] at the slot of a type parameter the
    /// signature's own types read ([`read_type_parameters`]), [`Binding::Solved`] for a `FOR ALL`
    /// name.
    pub(super) binding: BumpVec<'x, Binding>,
    pub(super) related: BumpVec<'x, (TypeSymbol, Parametric)>,
}

impl<'x> QuantifierGroup<'x> {
    /// The group an unquantified callable carries.
    pub(super) fn empty(scratch: BumpAllocator<'x>) -> Self {
        QuantifierGroup {
            names: BumpVec::new_in(scratch),
            bounds: BumpVec::new_in(scratch),
            binding: BumpVec::new_in(scratch),
            related: BumpVec::new_in(scratch),
        }
    }

    /// The group with each type parameter `signature`'s own types or `ret` read added as a
    /// variable bounded by `Any`, which the parameter's slot binds: a shape's slot by its position,
    /// or — for a `function`'s record schema — the parameter's index in symbol-sorted key order. A
    /// name the `FOR ALL` group already declares stays the group's.
    pub(super) fn reading(
        mut self,
        signature: &ExpressionPart<'_>,
        ret: &ExpressionPart<'_>,
        function: bool,
        scratch: BumpAllocator<'_>,
    ) -> Self {
        let read = read_type_parameters(signature, ret, scratch);
        if read.is_empty() {
            return self;
        }
        let sorted = function.then(|| {
            let mut names = BumpVec::new_in(scratch);
            if let Some(run) = crate::scope::signature_run(signature) {
                let mut index = 0;
                while index < run.parts.len() {
                    match pair_label(run, index) {
                        Some(label) => {
                            names.extend(label.name());
                            index += 2;
                        }
                        None => index += 1,
                    }
                }
            }
            names.sort_by_key(|name: &BinderSymbol| name.symbol());
            names
        });
        for (slot, name) in read.iter().copied() {
            if self.names.contains(&name) {
                continue;
            }
            let slot = match &sorted {
                Some(sorted) => sorted
                    .iter()
                    .position(|declared| *declared == BinderSymbol::Type(name))
                    .map_or(slot, |at| u16::try_from(at).expect("few parameters")),
                None => slot,
            };
            self.names.push(name);
            self.bounds.push(KType::ANY);
            self.binding.push(Binding::Names(slot));
        }
        self
    }
}

/// A head's group with its hidden variables past its written names: what a scheme door takes, beside
/// each hidden variable's key, which its hidden slot is declared under.
pub(super) struct HiddenGroup<'x> {
    names: BumpVec<'x, TypeSymbol>,
    bounds: BumpVec<'x, KType>,
    binding: BumpVec<'x, Binding>,
    pub(super) keys: BumpVec<'x, Option<TypeSymbol>>,
}

/// Where a name sits among the enclosing groups.
enum Quantifier {
    /// The innermost group's quantifier at this position.
    Innermost(usize),
    /// An enclosing group's, read under a nested shape whose own group shadows it.
    Shadowed,
    /// No group's: a mention.
    Free,
}

impl Groups<'_, '_> {
    fn find(&self, name: TypeSymbol) -> Quantifier {
        if let Some(index) = self.names.iter().position(|declared| *declared == name) {
            return Quantifier::Innermost(index);
        }
        let mut outer = self.outer;
        while let Some(group) = outer {
            if group.names.contains(&name) {
                return Quantifier::Shadowed;
            }
            outer = group.outer;
        }
        Quantifier::Free
    }
}

/// A member of the component being declared, named by its relative handle until the group seals,
/// with the parameter names it takes when it is a family — symbol-sorted, empty otherwise.
#[derive(Clone, Copy)]
pub(super) struct Fellow<'f> {
    pub(super) slot: Slot,
    pub(super) handle: Parametric,
    pub(super) params: &'f [TypeSymbol],
}

/// A component's signature or alias fellow not yet read, by its slot: `Some` with its relative
/// type, read on first mention, or the refusal of a cycle through signatures and aliases alone;
/// `None` for a slot that names no such fellow.
pub(super) type Unread<'e> = &'e dyn Fn(Slot) -> Option<Result<Parametric, Elaboration>>;

/// The fellow members of the component being declared, as a type expression in it reads them.
#[derive(Clone, Copy)]
pub(super) struct Fellows<'e> {
    /// Each fellow at the relative handle it is named by until the group seals: a nominal member's
    /// own sibling, a `UNION` binder's union of its variants' siblings, and a signature's or
    /// alias's relative type once it is read.
    pub(super) read: &'e [Fellow<'e>],
    /// The signature and alias fellows not yet read. `None` once every fellow is read, and outside
    /// a component.
    pub(super) unread: Option<Unread<'e>>,
}

impl Fellows<'_> {
    /// No fellow: an ordinary type expression, or a member declared alone.
    pub(super) const NONE: Fellows<'static> = Fellows {
        read: &[],
        unread: None,
    };
}

/// What elaborating one expression reads through.
pub(super) struct Elaborator<'e, 'run, 'p, 'x, 'reg, R: ?Sized> {
    pub(super) reader: &'e R,
    pub(super) types: &'e Chain<'run, 'p, 'reg, 'e>,
    pub(super) scratch: BumpAllocator<'x>,
    /// Fellow members of the component being declared, each named by its relative handle until the
    /// group seals. [`Fellows::NONE`] for an ordinary type expression.
    pub(super) fellows: Fellows<'e>,
    /// Names declared inside the definition being elaborated and holding no slot of the enclosing
    /// shape — a `SIG`'s head parameters and manifest members, and a higher-kinded declarator's
    /// parameters. Empty outside a definition.
    pub(super) locals: &'e [(TypeSymbol, Parametric)],
    /// Whether the next composite node may be a quantified function type or expression shape: set
    /// for one signature member's type, and cleared by the first composite the elaborator reaches,
    /// so a quantified type nested inside one is refused.
    pub(super) binder: Cell<bool>,
}

impl<'graph, 'x, R: Reads<'graph> + ?Sized> Elaborator<'_, '_, '_, 'x, '_, R> {
    /// `part` as a type. A quantified callable's type is refused here: it is written only as the
    /// whole type of a signature member, which [`part_declared`](Self::part_declared) reads.
    pub(super) fn part(
        &self,
        part: &ExpressionPart<'graph>,
        groups: &Groups<'_, 'graph>,
    ) -> Result<Parametric, Elaboration> {
        match self.part_declared(part, groups)? {
            DeclaredType::Type(kt) => Ok(kt),
            DeclaredType::Scheme(_) => Err(Elaboration::Quantified {
                site: self.reader.shape().site(part),
            }),
        }
    }

    /// `part` as a declared type: a type, or — where [`binder`](Self::binder) allows one, as the
    /// whole type of a signature member — a quantified callable's scheme.
    pub(super) fn part_declared(
        &self,
        part: &ExpressionPart<'graph>,
        groups: &Groups<'_, 'graph>,
    ) -> Result<DeclaredType<Parametric>, Elaboration> {
        let site = self.reader.shape().site(part);
        match part {
            ExpressionPart::Type(name) => self.name(site, *name, groups).map(DeclaredType::Type),
            // A marked name resolves past the definition's own quantifiers and names, through the
            // mention the shape recorded.
            ExpressionPart::MarkedName(_, BinderSymbol::Type(name)) => {
                self.mention(site, *name).map(DeclaredType::Type)
            }
            ExpressionPart::Expression(node) | ExpressionPart::SigiledTypeExpr(node) => {
                self.node_declared(site, node, groups)
            }
            ExpressionPart::RecordType(node) => {
                self.binder.set(false);
                let mut fields = BumpVec::new_in(self.scratch);
                self.pairs(site, node, groups, |name, ktype| {
                    fields.push((name, ktype));
                    Ok(())
                })?;
                Ok(DeclaredType::Type(self.types.record(self.scratch, &fields)))
            }
            _ => Err(Elaboration::Unsupported { site }),
        }
    }

    /// A type name: a quantifier of the innermost group, or the type its mention reads.
    fn name(
        &self,
        site: Site,
        name: TypeSymbol,
        groups: &Groups<'_, 'graph>,
    ) -> Result<Parametric, Elaboration> {
        match groups.find(name) {
            Quantifier::Innermost(index) => {
                let bound = groups.bounds.get(index).copied().unwrap_or(KType::ANY);
                return Ok(self.types.quantified(index, bound));
            }
            Quantifier::Shadowed => return Err(Elaboration::Unsupported { site }),
            Quantifier::Free => {}
        }
        // A name the definition declares records no mention, so it is answered before the mention
        // lookup, which would otherwise find nothing to read.
        if let Some((_, handle)) = self.locals.iter().find(|(declared, _)| *declared == name) {
            return Ok(*handle);
        }
        self.mention(site, name)
    }

    /// A type name read through the mention the shape recorded at `site`. A run-bound name reads
    /// as its lexical variable, which no group's binder captures.
    fn mention(&self, site: Site, name: TypeSymbol) -> Result<Parametric, Elaboration> {
        // A definition declares its own names, so the shape records no mention for one. Every
        // other name a type expression reads has one; a definition-local name reaching here has
        // not been declared yet — a forward reference the local table cannot answer.
        let Some(mention) = self.reader.shape().mention(site) else {
            return Err(Elaboration::Unsupported { site });
        };
        // A fellow member of the component being declared is not bound yet: it is named by the
        // relative handle its still-open window minted, or, for a signature or alias not read yet,
        // by its relative type, read now. A definition part opens no nested shape, so every fellow
        // mention is local to the declaring shape.
        if let Coordinate::Activation {
            hops: 0,
            target: Target::Local(slot),
        } = mention.coordinate
        {
            if let Some(fellow) = self.fellows.read.iter().find(|fellow| fellow.slot == slot) {
                return Ok(fellow.handle);
            }
            if let Some(answer) = self.fellows.unread.and_then(|unread| unread(slot)) {
                return answer;
            }
        }
        match self.reader.type_at(mention.coordinate) {
            TypeAt::Type(handle) => Ok(handle.into()),
            TypeAt::Rigid(handle) => Ok(handle),
            TypeAt::NotAType => Err(Elaboration::NotAType { name, site }),
            TypeAt::Unknown(unwalked) => Err(Elaboration::Unknown { site, unwalked }),
        }
    }

    /// The member read `node`, at `site`, where it is a **path** by its tokens ([`path_spelling`]):
    /// a type member read through a value name holding a module, a chain of value members rooted at
    /// one, or such a chain rooted at an expression written in place — as the reader reads the path.
    /// `None` where `node` is no path, or its root name has no mention, which leaves the projection
    /// to a type's own members.
    pub(super) fn module_member(
        &self,
        site: Site,
        node: &KExpression<'graph>,
    ) -> Option<Result<Parametric, Elaboration>> {
        let PathSpelling { root, chain, label } = path_spelling(node, self.scratch)?;
        match root {
            SpelledRoot::Inline(root) => {
                let read =
                    self.reader
                        .inline_member(site, self.reader.shape().site(root), &chain, label);
                Some(match read {
                    Ok(read) => path_type(site, label, read, KType::EMPTY_SIGNATURE),
                    Err(path) => Err(Elaboration::Unresolved { site, path }),
                })
            }
            SpelledRoot::Name(root) => {
                let mention = self
                    .reader
                    .shape()
                    .mention(self.reader.shape().site(root))?;
                let read =
                    self.reader
                        .member_type(mention.coordinate, site, &chain, label, self.types);
                Some(match read {
                    Ok(read) => {
                        let (read, owner) = read?;
                        path_type(site, label, read, owner)
                    }
                    Err(path) => Err(Elaboration::Unresolved { site, path }),
                })
            }
        }
    }

    /// The head `head` of a spelling over a head, at `site`: closed, or a type declared over
    /// run-bound names, whose declaration licenses the spelling. A run-bound name, a path's
    /// variable among them, is no head at any binding, since the type a value carries is always
    /// applied ([`Spelling::Head`]); `refused` where it names a `FOR ALL` variable or a head
    /// parameter, which no head spelling takes.
    fn head(
        &self,
        site: Site,
        head: Parametric,
        refused: Elaboration,
    ) -> Result<Head, Elaboration> {
        match judge::names_held(self.types, self.scratch, head) {
            judge::Names::Closed => Ok(Head::Closed(
                judge::static_of(self.types, head).expect(CLOSED),
            )),
            judge::Names::RunBound | judge::Names::Path => {
                match judge::declared(self.reader.marks(), self.types, head) {
                    Some(_) => Ok(Head::Declared),
                    None => Err(self.unlicensed(site, head, Spelling::Head)),
                }
            }
            judge::Names::Unbound => Err(refused),
        }
    }

    /// The closed head `head`, refused `refused` where it is a declaration over names: a spelling
    /// no declaration over names takes, a code kind's.
    fn closed_head(
        &self,
        site: Site,
        head: Parametric,
        refused: Elaboration,
    ) -> Result<KType, Elaboration> {
        match self.head(site, head, refused)? {
            Head::Closed(closed) => Ok(closed),
            Head::Declared => Err(refused),
        }
    }

    /// `rule`'s output over `operands`, a type declared over run-bound names among them whose
    /// declaration licenses the spelling: the derived name a binding reads it through. `refused`
    /// where it has none; `Unknown` outside a walk, where no binding is written in.
    fn ruled(
        &self,
        site: Site,
        rule: Rule,
        operands: &[DeclaredType<Parametric>],
        refused: Elaboration,
    ) -> Result<Parametric, Elaboration> {
        match judge::ruled_one(
            self.reader.marks(),
            self.types,
            self.scratch,
            rule,
            operands,
        ) {
            Ok(Some(ruled)) => Ok(ruled),
            Ok(None) => Err(refused),
            Err(unwalked) => Err(Elaboration::Unknown {
                site,
                unwalked: unwalked.into(),
            }),
        }
    }

    /// The record type over `named`, by name: the arguments or pins a spelling's rule reads.
    fn named(&self, named: &[(BinderSymbol, Parametric)]) -> DeclaredType<Parametric> {
        DeclaredType::Type(self.types.record(self.scratch, named))
    }

    /// The refusal of `spelling` over the run-bound `name` at `site`, which its bound does not
    /// license at every binding.
    fn unlicensed(&self, site: Site, name: Parametric, spelling: Spelling) -> Elaboration {
        Elaboration::Unlicensed {
            name,
            written: self.reader.written_bound(name, self.types),
            spelling,
            site,
        }
    }

    /// The member `name` of `owner`, written `Owner.name`, at `site`. A closed owner's is a variant
    /// of the union under it, else a field of the record under it, else, over a union of record
    /// types, the union of their fields. An owner over run-bound names reads a variant its text
    /// shows — a family applied at a name, or a union declared over one, whose declaration
    /// licenses the read — else it is the lattice's projection, where the owner's bound
    /// guarantees the field; elsewhere it is refused, as a variant read off a run-bound name always
    /// is, since a binding under a union may be a lone variant. `refused` where `owner` names a
    /// `FOR ALL` variable or a head parameter, which declares no member.
    fn member(
        &self,
        site: Site,
        owner: Parametric,
        name: BinderSymbol,
        refused: Elaboration,
    ) -> Result<Parametric, Elaboration> {
        let (types, scratch) = (self.types, self.scratch);
        let field = Step::Field(name);
        match judge::names_held(types, scratch, owner) {
            judge::Names::Closed => {
                let closed = judge::static_of(types, owner).expect(CLOSED);
                (declared_member(types, scratch, closed, name.symbol()).map(Parametric::from))
                    .or_else(|| types.projection(scratch, owner, field))
                    .ok_or(refused)
            }
            judge::Names::RunBound | judge::Names::Path => {
                if let Some(variant) = variant_named(types, owner, name.symbol()) {
                    return Ok(variant);
                }
                if let Some(declared) = judge::declared(self.reader.marks(), types, owner) {
                    if !declared.shows_member(types, scratch, name) {
                        return Err(refused);
                    }
                    let operands = [DeclaredType::Type(owner)];
                    return self.ruled(site, Rule::Member(name.symbol()), &operands, refused);
                }
                types.projection(scratch, owner, field).ok_or_else(|| {
                    let bound = judge::named_bound(types, scratch, owner);
                    let spelling = match declared_variant(types, scratch, bound, name.symbol()) {
                        Some(_) => Spelling::Variant(name.symbol()),
                        None => Spelling::Field(name.symbol()),
                    };
                    self.unlicensed(site, owner, spelling)
                })
            }
            judge::Names::Unbound => Err(refused),
        }
    }

    /// `Owner.name` at `site` in a head, `owner` one of the head's own `FOR ALL` names: the piece
    /// variable of the field `name` each binding of it has, where its bound guarantees the field.
    /// `Unsupported` over a hidden variable or a piece, a piece of a piece, and over a name of an
    /// enclosing head's group, read inside an unquantified `FN` type written in that head; `None`
    /// for any other owner, and where the bound does not guarantee the field.
    fn field_piece(
        &self,
        site: Site,
        owner: Parametric,
        name: BinderSymbol,
        groups: &Groups<'_, 'graph>,
    ) -> Option<Result<Parametric, Elaboration>> {
        let (types, scratch, marks) = (self.types, self.scratch, self.reader.marks());
        if judge::node_unless_variable(types, owner).is_some() {
            return None;
        }
        let TypeNode::Quantified { index, bound } = judge::own_variable(types, owner) else {
            return None;
        };
        // While a group's bounds are elaborated, no head is read, and a bound holding a name is
        // refused as such.
        let Some(head) = groups.head.filter(|head| index < head.written.len()) else {
            return (!groups.bounds.is_empty()).then_some(Err(Elaboration::Unsupported { site }));
        };
        let step = Step::Field(name);
        let piece = judge::piece(marks, types, scratch, bound.into(), step)?;
        let bound = judge::static_of(types, piece)?;
        let of = u16::try_from(index).expect("a stored group numbers its names in 16 bits");
        let symbols = self.reader.symbols();
        let binding = Binding::Piece {
            of,
            step: PieceStep::Step(step),
        };
        let written = symbols.render(name.symbol());
        let base = Capitalized(&written);
        Some(Ok(head.piece((types, symbols), &base, bound, binding)))
    }

    /// The name `owner` is written as, beside its bound, where `owner` is one of the head's own
    /// written `FOR ALL` names: a refusal names it so, since the bare variable has no name.
    fn head_name(
        &self,
        owner: Parametric,
        groups: &Groups<'_, 'graph>,
    ) -> Option<(TypeSymbol, Parametric)> {
        if judge::node_unless_variable(self.types, owner).is_some() {
            return None;
        }
        let TypeNode::Quantified { index, bound } = judge::own_variable(self.types, owner) else {
            return None;
        };
        Some((*groups.head?.written.get(index)?, bound.into()))
    }

    /// A parenthesized or sigiled type expression, refusing a scheme as [`part`](Self::part) does.
    pub(super) fn node(
        &self,
        site: Site,
        node: &KExpression<'graph>,
        groups: &Groups<'_, 'graph>,
    ) -> Result<Parametric, Elaboration> {
        match self.node_declared(site, node, groups)? {
            DeclaredType::Type(kt) => Ok(kt),
            DeclaredType::Scheme(_) => Err(Elaboration::Quantified { site }),
        }
    }

    /// A parenthesized or sigiled type expression as a declared type: a quantified function type
    /// or expression shape is a scheme, where [`binder`](Self::binder) allows one.
    pub(super) fn node_declared(
        &self,
        site: Site,
        node: &KExpression<'graph>,
        groups: &Groups<'_, 'graph>,
    ) -> Result<DeclaredType<Parametric>, Elaboration> {
        let unsupported = Elaboration::Unsupported { site };
        let parts = node.parts;
        if let [only] = parts {
            return self.part_declared(&only.value, groups);
        }
        if let Some(read) = self.head_read(site, node, groups) {
            self.binder.set(false);
            return read.map(DeclaredType::Type);
        }
        let binder = self.binder.take();
        let quantified = Elaboration::Quantified { site };
        // `Ctor {Param = Type, …}` — a declared type constructor applied to its arguments by
        // member name. It resolves no builtin shape: the head is a type name and the payload a
        // record literal, so the arm is keyed structurally, ahead of the table lookup.
        if let [head, payload] = parts
            && let ExpressionPart::RecordLiteral(arguments) = &payload.value
        {
            let head = self.part(&head.value, groups)?;
            let constructor = self.head(site, head, unsupported)?;
            let mut arguments_typed = BumpVec::with_capacity_in(arguments.len(), self.scratch);
            for (name, argument) in arguments.iter() {
                arguments_typed.push((*name, self.part(argument, groups)?));
            }
            let applied = match constructor {
                Head::Closed(constructor) => self.apply(site, constructor, &arguments_typed)?,
                Head::Declared => {
                    // The declaration names its parameters, each once.
                    let declared = judge::declared(self.reader.marks(), self.types, head);
                    let params = declared.as_ref().and_then(judge::Declared::params);
                    let params = params.ok_or(unsupported)?;
                    let each_once = arguments_typed.len() == params.len()
                        && (arguments_typed.iter()).all(|(name, _)| {
                            params
                                .iter()
                                .any(|param| BinderSymbol::Type(*param) == *name)
                        });
                    if !each_once {
                        return Err(unsupported);
                    }
                    let operands = [head.into(), self.named(&arguments_typed)];
                    self.ruled(site, Rule::Applied { sole: false }, &operands, unsupported)?
                }
            };
            return Ok(DeclaredType::Type(applied));
        }
        if let Some(form) = node.cache().builtin_shape() {
            let part = |index: usize| &parts[index].value;
            return match form.id {
                // A type parameter the signature's own types read is a variable of its group, so
                // a type reading one is quantified as a `FOR ALL` makes it.
                BuiltinShapeId::LambdaType => {
                    let group = QuantifierGroup::empty(self.scratch).reading(
                        part(1),
                        part(3),
                        true,
                        self.scratch,
                    );
                    if !binder && !group.names.is_empty() {
                        return Err(quantified);
                    }
                    let (interned, _) = self.function(&group, part(1), part(3), groups)?;
                    // A head read a hidden variable answers makes the type quantified too.
                    if !binder && matches!(interned.handle, DeclaredType::Scheme(_)) {
                        return Err(quantified);
                    }
                    Ok(interned.handle)
                }
                BuiltinShapeId::QuantifiedLambdaType if !binder => Err(quantified),
                BuiltinShapeId::QuantifiedExpressionHead if !binder => Err(quantified),
                BuiltinShapeId::QuantifiedLambdaType => {
                    let group = (self.group(part(3), groups, false)?).reading(
                        part(4),
                        part(6),
                        true,
                        self.scratch,
                    );
                    Ok(self.function(&group, part(4), part(6), groups)?.0.handle)
                }
                BuiltinShapeId::ExpressionHead => {
                    let group = QuantifierGroup::empty(self.scratch).reading(
                        part(1),
                        part(3),
                        false,
                        self.scratch,
                    );
                    if !binder && !group.names.is_empty() {
                        return Err(quantified);
                    }
                    let shape = self.shape(&group, part(1), part(3), groups)?;
                    // A head read a hidden variable answers makes the shape quantified too.
                    if !binder && matches!(shape, DeclaredType::Scheme(_)) {
                        return Err(quantified);
                    }
                    self.keyworded_head(binder, part(1), part(3), shape)
                }
                BuiltinShapeId::QuantifiedExpressionHead => {
                    let group = (self.group(part(3), groups, false)?).reading(
                        part(4),
                        part(6),
                        false,
                        self.scratch,
                    );
                    let shape = self.shape(&group, part(4), part(6), groups)?;
                    self.keyworded_head(binder, part(4), part(6), shape)
                }
                BuiltinShapeId::Attribute => {
                    if let Some(member) = self.module_member(site, node) {
                        return member.map(DeclaredType::Type);
                    }
                    let owner = self.part(part(1), groups)?;
                    let name = match part(2) {
                        ExpressionPart::Type(name) => BinderSymbol::Type(*name),
                        ExpressionPart::Identifier(name) => BinderSymbol::Value(*name),
                        _ => return Err(unsupported),
                    };
                    if let Some(piece) = self.field_piece(site, owner, name, groups) {
                        return piece.map(DeclaredType::Type);
                    }
                    let refused = match self.head_name(owner, groups) {
                        Some((variable, bound)) => Elaboration::NoPiece {
                            name: variable,
                            member: name.symbol(),
                            bound,
                            site,
                        },
                        None => Elaboration::NoSuchMember {
                            owner,
                            name: name.symbol(),
                            site,
                        },
                    };
                    Ok(DeclaredType::Type(self.member(site, owner, name, refused)?))
                }
                _ => Err(unsupported),
            };
        }
        self.composite(site, node, groups).map(DeclaredType::Type)
    }

    /// A composite of the formless connectors: a list, a dict, a union, a meet, an application, a
    /// code kind needing names or unbuilt, or a pinned signature.
    fn composite(
        &self,
        site: Site,
        node: &KExpression<'graph>,
        groups: &Groups<'_, 'graph>,
    ) -> Result<Parametric, Elaboration> {
        let unsupported = Elaboration::Unsupported { site };
        let parts = node.parts;
        // `TYPE OF x` over any value but a parameter of the head it is written in.
        if let Some(operand) = type_of_operand(node) {
            return self.type_of(site, node, operand);
        }
        let keyword = |index: usize, expected: &StaticName<KeywordSymbol>| matches!(parts[index].value, ExpressionPart::Keyword(symbol) if symbol == expected.symbol());
        match parts.len() {
            3 if keyword(0, &CONNECTORS.list) && keyword(1, &CONNECTORS.of) => {
                Ok(self.types.list(self.part(&parts[2].value, groups)?))
            }
            // `Type -> Ctor` — the arity-one sugar for the application above. A function type
            // starts with `FN`, so a bare `->` here is always an application.
            3 if keyword(1, &KEYWORDS.arrow) => {
                let head = self.part(&parts[2].value, groups)?;
                let constructor = match self.head(site, head, unsupported)? {
                    Head::Closed(constructor) => constructor,
                    Head::Declared => {
                        let declared = judge::declared(self.reader.marks(), self.types, head);
                        let params = declared.as_ref().and_then(judge::Declared::params);
                        let [_] = params.ok_or(unsupported)? else {
                            return Err(unsupported);
                        };
                        let argument = self.part(&parts[0].value, groups)?;
                        let operands = [head.into(), argument.into()];
                        let rule = Rule::Applied { sole: true };
                        return self.ruled(site, rule, &operands, unsupported);
                    }
                };
                let [param] = self.param_names(constructor).ok_or(unsupported)? else {
                    return Err(unsupported);
                };
                let argument = self.part(&parts[0].value, groups)?;
                self.apply(site, constructor, &[(BinderSymbol::Type(*param), argument)])
            }
            // `Kind NEEDING #[y …]` — a code kind below `Code`, and a list of quotes each of one
            // name or of a bucket key.
            3 if let Some((kind, quotes)) = needing(node) => {
                let head = self.part(kind, groups)?;
                let kind = self.closed_head(site, head, unsupported)?;
                if kind.code_parent().is_none() {
                    return Err(unsupported);
                }
                let mut names = BumpVec::with_capacity_in(quotes.len(), self.scratch);
                for quote in quotes.iter() {
                    names.push(
                        needed_entry(quote.as_part().ok_or(unsupported)?).ok_or(unsupported)?,
                    );
                }
                Ok(
                    crate::scope::needing(self.types, self.scratch, kind, &names)
                        .ok_or(unsupported)?
                        .into(),
                )
            }
            // `UNBUILT Kind` — `Code` or a code kind below it, whatever its code needs.
            2 if keyword(0, &KEYWORDS.unbuilt) => {
                let head = self.part(&parts[1].value, groups)?;
                let kind = self.closed_head(site, head, unsupported)?;
                Ok(unbuilt(self.types, kind).ok_or(unsupported)?.into())
            }
            // `Sig WITH {Param = Type, …}` — a declared signature with some head parameters pinned.
            3 if keyword(1, &KEYWORDS.with)
                && let ExpressionPart::RecordLiteral(pins) = &parts[2].value =>
            {
                let head = self.part(&parts[0].value, groups)?;
                let signature = match self.head(site, head, unsupported)? {
                    Head::Closed(signature) => signature,
                    Head::Declared => {
                        let declared = judge::declared(self.reader.marks(), self.types, head);
                        let Some(judge::Declared::Signature(signed)) = declared else {
                            return Err(unsupported);
                        };
                        let mut pinned = BumpVec::with_capacity_in(pins.len(), self.scratch);
                        for (name, pin) in pins.iter() {
                            let BinderSymbol::Type(parameter) = name else {
                                return Err(unsupported);
                            };
                            if !signed.declares_parameter(*parameter) {
                                return Err(unsupported);
                            }
                            pinned.push((*name, self.part(pin, groups)?));
                        }
                        let operands = [head.into(), self.named(&pinned)];
                        return self.ruled(site, Rule::Pinned, &operands, unsupported);
                    }
                };
                self.pin(site, signature, pins, groups)
            }
            4 if keyword(0, &CONNECTORS.map) && keyword(2, &KEYWORDS.arrow) => {
                let key = self.part(&parts[1].value, groups)?;
                let value = self.part(&parts[3].value, groups)?;
                Ok(self.types.dict(key, value))
            }
            // `A | B`. A longer run is an operator run, which the shape builder already chained
            // into the unary call below, so nothing here walks a union part by part.
            3 if keyword(1, &CONNECTORS.union) => {
                let members = [
                    self.part(&parts[0].value, groups)?,
                    self.part(&parts[2].value, groups)?,
                ];
                Ok(self.types.union_of(self.scratch, &members))
            }
            // `| [A B C]` — the chained form of `A | B | C`, under the builtin unary union group.
            2 if keyword(0, &CONNECTORS.union) => {
                let ExpressionPart::ListLiteral(operands) = parts[1].value else {
                    return Err(unsupported);
                };
                let mut members = BumpVec::with_capacity_in(operands.len(), self.scratch);
                for member in operands.iter() {
                    members.push(self.part(member.as_part().ok_or(unsupported)?, groups)?);
                }
                Ok(self.types.union_of(self.scratch, &members))
            }
            // `A & B`, and `& [A B C]`, its chained form — the meet, as a union is the join. A meet
            // that comes out `Never` is a type like any other; only a bound refuses it. An operand
            // naming a `FOR ALL` variable or a head parameter is refused: each call solves the
            // variable, so the meet cannot be taken here.
            3 if keyword(1, &CONNECTORS.meet) => {
                let operands = [
                    self.part(&parts[0].value, groups)?,
                    self.part(&parts[2].value, groups)?,
                ];
                self.meet(self.reader.shape().site(&parts[1].value), &operands)
            }
            2 if keyword(0, &CONNECTORS.meet) => {
                let ExpressionPart::ListLiteral(written) = parts[1].value else {
                    return Err(unsupported);
                };
                let mut operands = BumpVec::with_capacity_in(written.len(), self.scratch);
                for operand in written.iter() {
                    let operand = operand.as_part().ok_or(unsupported)?;
                    operands.push(self.part(operand, groups)?);
                }
                self.meet(self.reader.shape().site(&parts[0].value), &operands)
            }
            _ => Err(unsupported),
        }
    }

    /// `node`, `TYPE OF operand` at `site`, over a value that is no parameter of its head: the
    /// static type the walk fixed for the operand, a value name or a chain of value member reads
    /// rooted at one, where the load knows it exactly — closed, rigid over names a run binds, or a
    /// module binder's carried type as its derived name. A scheme refuses as `Quantified`, and any
    /// other type as [`InexactOperand`](Elaboration::InexactOperand). A member read is exact as
    /// the walk reads one: off an exact signature, at a member the run retypes it to exactly.
    fn type_of(
        &self,
        site: Site,
        node: &KExpression<'graph>,
        operand: &ExpressionPart<'graph>,
    ) -> Result<Parametric, Elaboration> {
        let unsupported = Elaboration::Unsupported { site };
        let inexact = Elaboration::InexactOperand {
            read: node.source,
            site,
        };
        let (root, chain) = value_chain(operand, self.scratch).ok_or(unsupported)?;
        let shape = self.reader.shape();
        let mention = shape.mention(shape.site(root)).ok_or(unsupported)?;
        let (types, scratch, marks) = (self.types, self.scratch, self.reader.marks());
        let read = (self.reader.value_type(mention.coordinate, types))
            .map_err(|path| Elaboration::Unresolved { site, path })?;
        let mut held = match read {
            ValueAt::Exact(held) => held,
            ValueAt::Scheme => return Err(Elaboration::Quantified { site }),
            ValueAt::Inexact => return Err(inexact),
        };
        for step in chain.iter() {
            if !matches!(
                judge::node_unless_variable(types, held),
                Some(
                    TypeNode::Signature { .. }
                        | TypeNode::SignatureApply { .. }
                        | TypeNode::SignatureMeet { .. }
                )
            ) {
                return Err(inexact);
            }
            let name = BinderSymbol::Value(*step);
            held = match super::members::signature_member(marks, types, scratch, held, name) {
                Some(super::members::SignatureMember {
                    declared: DeclaredType::Type(declared),
                    unpinned: None,
                }) if judge::member_lower(marks, types, scratch, declared) == declared => declared,
                Some(super::members::SignatureMember {
                    declared: DeclaredType::Scheme(_),
                    ..
                }) => return Err(Elaboration::Quantified { site }),
                Some(_) => return Err(inexact),
                None => {
                    return Err(Elaboration::NoSuchMember {
                        owner: held,
                        name: step.symbol(),
                        site,
                    });
                }
            };
        }
        Ok(held)
    }

    /// The meet of `operands`, refused at `site` — the `&` — when one names a `FOR ALL` variable or
    /// a head parameter and some operand is no signature type: the meet relates concrete types
    /// only, and each call solves the variable. A meet of signature types is a set of applications,
    /// compared by their pins' handles, so one over a variable stays symbolic: built whole
    /// through the lattice's signature meet. Otherwise each operand past the first is met through
    /// the rule ([`Rule::Meet`]): closed operands meet, and over a run-bound name the meet is a
    /// derived name whose term meets what the binding gives each: `Elt & Number` is `Number` where
    /// `Elt` is `Number`, and a path's variable is met so, a binding closing it by module
    /// substitution. One over names outside a walk, where no binding is written in, is left for the
    /// run.
    fn meet(&self, site: Site, operands: &[Parametric]) -> Result<Parametric, Elaboration> {
        use judge::Names;
        let unbound = (operands.iter())
            .any(|operand| judge::names_held(self.types, self.scratch, *operand) == Names::Unbound);
        if unbound {
            let signature = |operand: &Parametric| {
                matches!(
                    judge::node_unless_variable(self.types, *operand),
                    Some(
                        TypeNode::Signature { .. }
                            | TypeNode::SignatureApply { .. }
                            | TypeNode::SignatureMeet { .. }
                    )
                )
            };
            if !operands.iter().all(signature) {
                return Err(Elaboration::MeetOverVariable { site });
            }
            return Ok(self.types.signature_meet(self.scratch, operands));
        }
        let mut met: Parametric = KType::ANY.into();
        for operand in operands {
            met = judge::met(self.reader.marks(), self.types, self.scratch, met, *operand)
                .map_err(|unwalked| Elaboration::Unknown {
                    site,
                    unwalked: unwalked.into(),
                })?;
        }
        Ok(met)
    }

    /// A `FOR ALL` group's names and bounds, in written order: a list of name quotes, or a dict of
    /// name quotes to bound quotes; an entry naming no lone type is unsupported. Every bound is
    /// read under the group with no bounds of its own, so a bound naming one of the group's names
    /// is refused. A callable's own group (`own`) may bound a name over an encloser's names
    /// ([`bound`](Self::bound)); a type's may not.
    pub(super) fn group(
        &self,
        part: &ExpressionPart<'graph>,
        groups: &Groups<'_, 'graph>,
        own: bool,
    ) -> Result<QuantifierGroup<'x>, Elaboration> {
        let mut group = QuantifierGroup::empty(self.scratch);
        let mut written = BumpVec::new_in(self.scratch);
        for entry in quantifier_entries(part) {
            let name = entry.name.ok_or(Elaboration::Unsupported {
                site: self.reader.shape().site(entry.written),
            })?;
            group.names.push(name);
            group.binding.push(Binding::Solved);
            written.push(entry.bound);
        }
        // A bound is no type of a head, so it reads none of the head's parameters.
        let unbounded = Groups {
            names: &group.names,
            bounds: &[],
            outer: Some(groups),
            head: None,
        };
        for (name, bound) in group.names.iter().zip(written) {
            group.bounds.push(match bound {
                Some(part) => {
                    let (laid, over_names) = self.bound(part, &unbounded, own)?;
                    if let Some(written) = over_names {
                        group.related.push((*name, written));
                    }
                    laid
                }
                None => KType::ANY,
            });
        }
        Ok(group)
    }

    /// A bound: a closed, inhabited type, beside the bound as written where it reads an encloser's
    /// run-bound names. A callable's own group (`own`) lays such a bound at its upper end at every
    /// binding (`bound_above`, never read as the names' bounds, which a contravariant position
    /// would put below an instance), and the run writes the binding's content in where the
    /// callable is born; inside a type it is refused
    /// ([`BoundOverRunBound`](Elaboration::BoundOverRunBound)), since no type written over names
    /// holds a scheme whose bound a binding decides. One naming any other type variable — a `FOR
    /// ALL` name or a signature's head parameter — or that is `Never` is refused at its site.
    pub(super) fn bound(
        &self,
        part: &ExpressionPart<'graph>,
        groups: &Groups<'_, 'graph>,
        own: bool,
    ) -> Result<(KType, Option<Parametric>), Elaboration> {
        let site = self.reader.shape().site(part);
        let refused = Elaboration::Bound { site };
        let before = self.reader.rigid_reads();
        let written = self.part(part, groups)?;
        let over_names = self.reader.rigid_reads() > before;
        if over_names && !own {
            return Err(Elaboration::BoundOverRunBound { site });
        }
        let laid = match over_names {
            true if judge::names_held(self.types, self.scratch, written)
                == judge::Names::Unbound =>
            {
                return Err(refused);
            }
            true => judge::upper_end(self.types, self.scratch, written).into(),
            false => written,
        };
        // An opaque carrier is concrete, but a variable's bound holds none.
        match judge::static_of(self.types, laid) {
            Some(bound) if bound != KType::NEVER && !self.types.holds_carrier(bound) => {
                Ok((bound, over_names.then_some(written)))
            }
            _ => Err(refused),
        }
    }

    /// The parameter names a constructor head takes: a fellow family's while its group is open, a
    /// declared family's, or — for a union every member of
    /// which takes one parameter set — that set, since applying the union applies each member.
    fn param_names(&self, constructor: KType) -> Option<&[TypeSymbol]> {
        if let Some(fellow) = self
            .fellows
            .read
            .iter()
            .find(|fellow| fellow.handle == constructor.into() && !fellow.params.is_empty())
        {
            return Some(fellow.params);
        }
        head_params(self.types, constructor)
    }

    /// A declared type constructor applied to `arguments`, keyed by the parameter names the
    /// family declares: every parameter named once, and no name the family does not declare. A
    /// parameterized union's head applies each of its variants at the same arguments.
    fn apply(
        &self,
        site: Site,
        constructor: KType,
        arguments: &[(BinderSymbol, Parametric)],
    ) -> Result<Parametric, Elaboration> {
        let unsupported = Elaboration::Unsupported { site };
        let declared = self.param_names(constructor).ok_or(unsupported)?;
        applied(self.types, self.scratch, constructor, declared, arguments).ok_or(unsupported)
    }

    /// `signature` with `pins` fixing head parameters by name: `signature` a declared signature,
    /// and each key one of its parameters. The parser has refused a repeated key.
    fn pin(
        &self,
        site: Site,
        signature: KType,
        pins: &[(BinderSymbol, ExpressionPart<'graph>)],
        groups: &Groups<'_, 'graph>,
    ) -> Result<Parametric, Elaboration> {
        let unsupported = Elaboration::Unsupported { site };
        let TypeNode::Signature { schema, .. } = judge::closed_type_node(self.types, signature)
        else {
            return Err(unsupported);
        };
        if schema.origin != SigOrigin::Declared {
            return Err(unsupported);
        }
        let mut pinned = BumpVec::with_capacity_in(pins.len(), self.scratch);
        for (name, pin) in pins {
            let BinderSymbol::Type(parameter) = name else {
                return Err(unsupported);
            };
            if member(schema.parameters, *parameter).is_none() {
                return Err(unsupported);
            }
            pinned.push((*name, self.part(pin, groups)?));
        }
        if let Some((name, pin, bound)) =
            crate::scope::pin_outside_bound(self.types, self.scratch, signature, &pinned)
        {
            let name = name.symbol();
            return Err(Elaboration::PinOutsideBound {
                name,
                pin,
                bound,
                site,
            });
        }
        crate::scope::pinned(self.types, self.scratch, signature, &pinned).ok_or(unsupported)
    }

    /// `FN [FOR ALL <names>] <schema> -> <return>`: a scheme over a non-empty group.
    ///
    /// A non-empty `group` opens a group of its own, which the fields and the return read under;
    /// an empty one reads them under `groups` unchanged, because an unquantified `FN` type written
    /// inside a quantified head keeps reading that head's variables.
    pub(super) fn function(
        &self,
        group: &QuantifierGroup<'_>,
        schema: &ExpressionPart<'graph>,
        ret: &ExpressionPart<'graph>,
        groups: &Groups<'_, 'graph>,
    ) -> Result<(GroupIntern<'x>, BumpVec<'x, Option<TypeSymbol>>), Elaboration> {
        let head = self.head_parameters(schema, ret, &group.names);
        let own = Groups {
            names: &group.names,
            bounds: &group.bounds,
            outer: Some(groups),
            head: head.as_ref(),
        };
        let reused = Groups {
            head: head.as_ref(),
            ..*groups
        };
        let groups = if group.names.is_empty() {
            &reused
        } else {
            &own
        };
        let site = self.reader.shape().site(schema);
        let ExpressionPart::RecordType(fields) = schema else {
            return Err(Elaboration::Unsupported { site });
        };
        let mut params = BumpVec::new_in(self.scratch);
        let mut index = 0;
        while index < fields.parts.len() {
            let Some(SlotLabel::Named(name)) = pair_label(fields, index) else {
                return Err(Elaboration::Unsupported { site });
            };
            let ktype = self.slot_type(Some(name), &fields.parts[index + 1].value, groups)?;
            params.push((name, ktype));
            index += 2;
        }
        let ret = self.part(ret, groups)?;
        let whole = self.with_hidden(group, head.as_ref());
        if !whole.names.is_empty() {
            storable(site, whole.names.len(), (Width::Parameters, params.len()))?;
        }
        let interned = self
            .types
            .function_scheme(
                self.scratch,
                &whole.names,
                &whole.bounds,
                &whole.binding,
                &params,
                ret,
            )
            .expect("the elaborator mints a piece only where its base's bound has it");
        Ok((interned, whole.keys))
    }

    /// `shape`, a signature's keyworded head (`binder`, the whole type of a member) over the quoted
    /// `head` and return `ret`, refused where a slot or the return is declared bare at a closed
    /// type that erases what it holds, or the return at `Module`: no body gives a return's hint.
    /// Any other expression shape is a type inside a type, which keeps one.
    fn keyworded_head(
        &self,
        binder: bool,
        head: &ExpressionPart<'graph>,
        ret: &ExpressionPart<'graph>,
        shape: DeclaredType<Parametric>,
    ) -> Result<DeclaredType<Parametric>, Elaboration> {
        if !binder {
            return Ok(shape);
        }
        let (types, scratch) = (self.types, self.scratch);
        let TypeNode::ExpressionShape {
            elements,
            ret: returned,
            ..
        } = shape.view(types).body
        else {
            return Ok(shape);
        };
        let erasing = |ty: Parametric| {
            super::judge::static_of(types, ty)
                .filter(|closed| crate::values::erasing(types, scratch, *closed))
        };
        let ExpressionPart::QuotedExpression(run) = head else {
            return Ok(shape);
        };
        let mut slots = elements.iter().filter_map(|element| match element {
            DispatchTokenElement::Slot(slot) => Some(slot),
            DispatchTokenElement::Keyword(_) => None,
        });
        let mut refused = None;
        walk_head(run, (), |element| {
            if let HeadElement::Slot(_, part) = element
                && let Some(slot) = slots.next()
                && let Some(written) = erasing(slot)
                && refused.is_none()
            {
                refused = Some(Elaboration::Erasing {
                    written,
                    binder: crate::scope::ErasingBinder::Slot,
                    site: self.reader.shape().site(part),
                });
            }
            Ok(())
        })
        .ok();
        if let Some(refused) = refused {
            return Err(refused);
        }
        let site = self.reader.shape().site(ret);
        if let Some(written) = erasing(returned) {
            return Err(Elaboration::Erasing {
                written,
                binder: crate::scope::ErasingBinder::Return,
                site,
            });
        }
        if super::judge::static_of(types, returned) == Some(KType::EMPTY_SIGNATURE) {
            return Err(Elaboration::ModuleReturn { site });
        }
        Ok(shape)
    }

    /// The **function** type an `EXPR` definition's head declares, bare or combined: the head's
    /// `<name> :<Type>` pairs as a params record, its keywords dropped, under a group of its own.
    ///
    /// A call through the function is by name, not by keyword, so this is the type its value holds;
    /// the head's shape goes only to the dispatch bucket. A `_` pair is unsupported here: a
    /// body-bearing definition names its parameters, and a function type has no positional slot
    /// to put a nameless one in.
    pub(super) fn head_function(
        &self,
        group: &QuantifierGroup<'_>,
        head: &ExpressionPart<'graph>,
        ret: &ExpressionPart<'graph>,
        groups: &Groups<'_, 'graph>,
    ) -> Result<(GroupIntern<'x>, BumpVec<'x, Option<TypeSymbol>>), Elaboration> {
        let reads = self.head_parameters(head, ret, &group.names);
        let own = Groups {
            names: &group.names,
            bounds: &group.bounds,
            outer: Some(groups),
            head: reads.as_ref(),
        };
        let reused = Groups {
            head: reads.as_ref(),
            ..*groups
        };
        let groups = if group.names.is_empty() {
            &reused
        } else {
            &own
        };
        let site = self.reader.shape().site(head);
        let unsupported = Elaboration::Unsupported { site };
        let ExpressionPart::QuotedExpression(run) = head else {
            return Err(unsupported);
        };
        let mut params = BumpVec::with_capacity_in(run.parts.len() / 2, self.scratch);
        walk_head(run, unsupported, |element| {
            if let HeadElement::Slot(label, slot) = element {
                let name = label.name().ok_or(unsupported)?;
                params.push((name, self.slot_type(Some(name), slot, groups)?));
            }
            Ok(())
        })?;
        let ret = self.part(ret, groups)?;
        let whole = self.with_hidden(group, reads.as_ref());
        if !whole.names.is_empty() {
            // Counted as the head's slots, as its author wrote them.
            storable(site, whole.names.len(), (Width::Slots, params.len()))?;
        }
        let interned = self
            .types
            .function_scheme(
                self.scratch,
                &whole.names,
                &whole.bounds,
                &whole.binding,
                &params,
                ret,
            )
            .expect("the elaborator mints a piece only where its base's bound has it");
        Ok((interned, whole.keys))
    }

    /// `EXPR [FOR ALL <names>] <head> -> <return>`: the head's keywords and typed slots, under a
    /// group of its own, ranked by the integers a signature member writes in its slots' places: a
    /// scheme over a non-empty group. An empty group still shadows every enclosing one, so a name
    /// one declares is refused here, and the shape binds nothing.
    pub(super) fn shape(
        &self,
        group: &QuantifierGroup<'_>,
        head: &ExpressionPart<'graph>,
        ret: &ExpressionPart<'graph>,
        groups: &Groups<'_, 'graph>,
    ) -> Result<DeclaredType<Parametric>, Elaboration> {
        let reads = self.head_parameters(head, ret, &group.names);
        let own = &Groups {
            names: &group.names,
            bounds: &group.bounds,
            outer: Some(groups),
            head: reads.as_ref(),
        };
        let unsupported = Elaboration::Unsupported {
            site: self.reader.shape().site(head),
        };
        let ExpressionPart::QuotedExpression(run) = head else {
            return Err(unsupported);
        };
        let mut elements = BumpVec::with_capacity_in(run.parts.len(), self.scratch);
        let mut ranks = BumpVec::with_capacity_in(run.parts.len() / 2, self.scratch);
        walk_head(run, unsupported, |element| {
            elements.push(match element {
                HeadElement::Keyword(symbol) => DispatchTokenElement::Keyword(symbol),
                HeadElement::Slot(label, slot) => {
                    ranks.push(label.rank());
                    DispatchTokenElement::Slot(self.slot_type(label.name(), slot, own)?)
                }
            });
            Ok(())
        })?;
        let classes = dense_classes(self.scratch, &ranks);
        let ret = self.part(ret, own)?;
        let whole = self.with_hidden(group, reads.as_ref());
        if !whole.names.is_empty() {
            let site = self.reader.shape().site(head);
            storable(site, whole.names.len(), (Width::Slots, ranks.len()))?;
        }
        Ok(self
            .types
            .shape_scheme(
                self.scratch,
                &whole.names,
                &whole.bounds,
                &whole.binding,
                &elements,
                classes,
                ret,
            )
            .expect("the elaborator mints a piece only where its base's bound has it")
            .handle)
    }

    /// The head written with `signature`, a quoted head or a parameter schema, and the return
    /// `ret`, over a group written with `written`: `None` where it declares no value parameter, so
    /// no type of it reads one.
    fn head_parameters<'q>(
        &self,
        signature: &ExpressionPart<'graph>,
        ret: &ExpressionPart<'graph>,
        written: &'q [TypeSymbol],
    ) -> Option<HeadParameters<'q, 'graph>>
    where
        'x: 'q,
    {
        let run = signature_run(signature)?;
        let mut parameters = BumpVec::new_in(self.scratch);
        let mut index = 0;
        while index < run.parts.len() {
            match pair_label(run, index) {
                Some(label) => {
                    if let Some(BinderSymbol::Value(name)) = label.name() {
                        parameters.push((name, &run.parts[index + 1].value));
                    }
                    index += 2;
                }
                None => index += 1,
            }
        }
        if parameters.is_empty() && written.is_empty() {
            return None;
        }
        let reads = read_head_reads(signature, ret, self.scratch);
        // A hidden variable is a head read's, or a piece, which one member read spells.
        let hidden = reads.len() + member_reads(signature) + member_reads(ret);
        Some(HeadParameters::new(
            parameters.leak(),
            reads.leak(),
            written,
            hidden,
            self.scratch,
        ))
    }

    /// The type of the head's slot `name`, written `part`: a parameter's declared type as the
    /// head reads it ([`parameter_declared`](Self::parameter_declared)), else `part` elaborated.
    fn slot_type(
        &self,
        name: Option<BinderSymbol>,
        part: &ExpressionPart<'graph>,
        groups: &Groups<'_, 'graph>,
    ) -> Result<Parametric, Elaboration> {
        if let (Some(head), Some(BinderSymbol::Value(name))) = (groups.head, name)
            && let Some(index) = head.index(name)
        {
            let site = self.reader.shape().site(part);
            return self.parameter_declared(head, groups, index, site);
        }
        self.part(part, groups)
    }

    /// The declared type of the parameter at `index` of `head`, elaborated once under `groups`
    /// and read at `site`, with every member read of it applied — each pin of a head parameter its
    /// type leaves unpinned, a hidden variable, and each member a binding of its head's own
    /// `FOR ALL` name has, a piece variable — and, where `TYPE OF` reads it and it is closed, a
    /// hidden variable bounded by it. A read of a parameter whose type is being elaborated is a
    /// cycle.
    fn parameter_declared(
        &self,
        head: &HeadParameters<'_, 'graph>,
        groups: &Groups<'_, 'graph>,
        index: usize,
        site: Site,
    ) -> Result<Parametric, Elaboration> {
        let (parameter, part) = head.parameters[index];
        match head.declared[index].get() {
            Declared::Read(declared) => return Ok(declared),
            Declared::Reading => return Err(Elaboration::ParameterCycle { parameter, site }),
            Declared::Unread => {}
        }
        head.declared[index].set(Declared::Reading);
        // A refusal leaves the parameter unread, so a later read words its own refusal.
        let unread = |refused| {
            head.declared[index].set(Declared::Unread);
            refused
        };
        let written = self.part(part, groups).map_err(unread)?;
        let at = self.reader.shape().site(part);
        let tools = (self.types, self.reader.symbols());
        let mut pins = BumpVec::new_in(self.scratch);
        let reads = head.reads.iter().filter(|(read, _)| *read == parameter);
        for (_, read) in reads.clone() {
            let HeadRead::Member(label) = *read else {
                continue;
            };
            let hidden = |binding| head.hide(tools, (parameter, *read), KType::ANY, binding);
            let answer = match self.member_read(at, written, label, head.written.len()) {
                Ok(MemberRead::At(read)) => Ok(read),
                Ok(MemberRead::Unpinned) => {
                    let hidden = hidden(Binding::Solved);
                    pins.push((BinderSymbol::Type(label), hidden));
                    Ok(hidden)
                }
                Ok(MemberRead::Piece { of, through }) => {
                    let step = PieceStep::Member { through, label };
                    Ok(hidden(Binding::Piece { of, step }))
                }
                Ok(MemberRead::InMeet { fixed: None }) => {
                    let hidden = hidden(Binding::Solved);
                    pins.push((BinderSymbol::Type(label), hidden));
                    Ok(hidden)
                }
                Ok(MemberRead::InMeet { fixed: Some(read) }) => {
                    pins.push((BinderSymbol::Type(label), read));
                    Ok(read)
                }
                Err(refused) => Err(refused),
            };
            head.answer(parameter, *read, answer);
        }
        let mut declared = match pins.is_empty() {
            true => written,
            false => self.repinned(at, written, &pins).map_err(unread)?,
        };
        if reads.clone().any(|(_, read)| *read == HeadRead::TypeOf) {
            if let Some(closed) = judge::static_of(self.types, declared) {
                let read = (parameter, HeadRead::TypeOf);
                declared = head.hide(tools, read, closed, Binding::Solved);
            }
            head.answer(parameter, HeadRead::TypeOf, Ok(declared));
        }
        head.declared[index].set(Declared::Read(declared));
        Ok(declared)
    }

    /// The type member `label` of a parameter declared at `declared`, read in a head at `site`
    /// whose group writes `written` names: the pin, where `declared` pins it; `Unpinned` where
    /// `declared` names it a head parameter it leaves unpinned, which a hidden variable stands
    /// for; that member's type, where `declared` declares it a manifest member; over an encloser's
    /// run-bound name, the derived name that reads it through the name's bound at each binding;
    /// and over the head's own `FOR ALL` name, what its bound answers, where a binding fits the
    /// bound at the member, a piece of the name.
    fn member_read(
        &self,
        site: Site,
        declared: Parametric,
        label: TypeSymbol,
        written: usize,
    ) -> Result<MemberRead, ReadRefused> {
        let (types, scratch, marks) = (self.types, self.scratch, self.reader.marks());
        let name = BinderSymbol::Type(label);
        let variable = judge::node_unless_variable(types, declared).is_none();
        match variable.then(|| judge::own_variable(types, declared)) {
            // A head's own `FOR ALL` name, read through its bound: what each binding fits the bound
            // at. A hidden variable or a piece is no name the head wrote.
            Some(TypeNode::Quantified { index, bound }) => {
                if index >= written {
                    return Err(ReadRefused::Unsupported);
                }
                let of = u16::try_from(index).expect("a stored group numbers its names in 16 bits");
                return Ok(
                    match self.member_read(site, bound.into(), label, written)? {
                        MemberRead::Unpinned | MemberRead::InMeet { .. } => {
                            MemberRead::Piece { of, through: bound }
                        }
                        read => read,
                    },
                );
            }
            Some(TypeNode::Lexical { bound, .. }) => {
                // Through a meet, the run reads the one member a module fitting it may lack.
                let unsure =
                    super::paths::unsure_through(marks, types, scratch, declared, &[], label);
                if let Some((owner, member)) = unsure {
                    let name = label.symbol();
                    return Err(ReadRefused::Elaborated(match member {
                        MeetMember::Disagrees => Elaboration::MemberDisagrees { owner, name, site },
                        _ => Elaboration::MemberUnsure { owner, name, site },
                    }));
                }
                let through =
                    super::paths::declared_through(marks, types, scratch, declared, &[], label);
                let declares = through.is_some()
                    || super::members::signature_member(marks, types, scratch, bound.into(), name)
                        .is_some();
                if !declares {
                    return Err(ReadRefused::NoSuchMember {
                        owner: bound.into(),
                        name: label.symbol(),
                    });
                }
                let through = through
                    .and_then(|through| judge::static_of(types, through))
                    .unwrap_or(KType::EMPTY_SIGNATURE);
                let operands = [
                    DeclaredType::Type(declared),
                    DeclaredType::Type(through.into()),
                ];
                let refused = Elaboration::Unsupported { site };
                return (self.ruled(site, Rule::PathThrough(label), &operands, refused))
                    .map(MemberRead::At)
                    .map_err(ReadRefused::Elaborated);
            }
            _ => {}
        }
        let applied = match judge::node_unless_variable(types, declared) {
            Some(TypeNode::Signature { .. }) => {
                judge::static_of(types, declared).map(|signature| (signature, None))
            }
            Some(TypeNode::SignatureApply { signature, pins }) => Some((signature, Some(pins))),
            _ => None,
        };
        if let Some((signature, pins)) = applied
            && let Some(schema) = super::members::schema_of(signature, types)
            && member(schema.parameters, label).is_some()
        {
            let pin = pins.and_then(|pins| {
                (pins.iter())
                    .find(|(pinned, _)| *pinned == name)
                    .map(|(_, pin)| pin)
            });
            return Ok(pin.map_or(MemberRead::Unpinned, MemberRead::At));
        }
        // A meet has one member `label`: the type every part fixing it fixes it at, those parts
        // agreeing, and where some part leaves it open, one that part is pinned at too.
        if let Some(member) = meet_member(types, scratch, declared, label, &mut |a, b| a == b) {
            let (owner, name) = (declared, label.symbol());
            return match member {
                MeetMember::Declared {
                    fixed, open: true, ..
                } => Ok(MemberRead::InMeet { fixed }),
                MeetMember::Declared {
                    fixed: Some(read),
                    open: false,
                    ..
                } => Ok(MemberRead::At(read)),
                MeetMember::Declared {
                    fixed: None,
                    open: false,
                    ..
                } => unreachable!("a part declaring the member fixes it or leaves it open"),
                MeetMember::Disagrees => Err(ReadRefused::Disagrees { owner, name }),
                MeetMember::Varies { .. } => Err(ReadRefused::Unsupported),
                MeetMember::Absent => Err(ReadRefused::NoSuchMember { owner, name }),
            };
        }
        match super::members::signature_member(marks, types, scratch, declared, name) {
            Some(super::members::SignatureMember {
                declared: DeclaredType::Type(read),
                unpinned: None,
            }) => Ok(MemberRead::At(read)),
            Some(_) => Err(ReadRefused::Unsupported),
            None => Err(ReadRefused::NoSuchMember {
                owner: declared,
                name: label.symbol(),
            }),
        }
    }

    /// `declared`, a signature or an application of one, with `pins` added to its own; a meet of
    /// such, with each part pinned at those of `pins` it leaves open.
    fn repinned(
        &self,
        site: Site,
        declared: Parametric,
        pins: &[(BinderSymbol, Parametric)],
    ) -> Result<Parametric, Elaboration> {
        let unsupported = Elaboration::Unsupported { site };
        if let Some(TypeNode::SignatureMeet { members }) =
            judge::node_unless_variable(self.types, declared)
        {
            let mut parts = BumpVec::with_capacity_in(members.len(), self.scratch);
            for part in members.iter() {
                let mut own = BumpVec::new_in(self.scratch);
                own.extend((pins.iter()).filter(|(name, _)| self.leaves_open(part, *name)));
                parts.push(match own.is_empty() {
                    true => part,
                    false => self.repinned(site, part, &own)?,
                });
            }
            return Ok(self.types.signature_meet(self.scratch, &parts));
        }
        let mut all = BumpVec::new_in(self.scratch);
        let signature = match judge::node_unless_variable(self.types, declared) {
            Some(TypeNode::Signature { .. }) => judge::static_of(self.types, declared),
            Some(TypeNode::SignatureApply { signature, pins }) => {
                all.extend(pins.iter());
                Some(signature)
            }
            _ => None,
        };
        all.extend_from_slice(pins);
        crate::scope::pinned(
            self.types,
            self.scratch,
            signature.ok_or(unsupported)?,
            &all,
        )
        .ok_or(unsupported)
    }

    /// Whether `part`, a signature or an application of one, names `name` a head parameter its
    /// pins leave open.
    fn leaves_open(&self, part: Parametric, name: BinderSymbol) -> bool {
        let (signature, pinned) = match judge::node_unless_variable(self.types, part) {
            Some(TypeNode::Signature { .. }) => (judge::static_of(self.types, part), false),
            Some(TypeNode::SignatureApply { signature, pins }) => {
                (Some(signature), pins.iter().any(|(held, _)| held == name))
            }
            _ => (None, false),
        };
        let BinderSymbol::Type(label) = name else {
            return false;
        };
        !pinned
            && signature
                .and_then(|signature| super::members::schema_of(signature, self.types))
                .is_some_and(|schema| member(schema.parameters, label).is_some())
    }

    /// `node`, at `site`, as a head read of a parameter of the head `groups` is in: `elem.Carrier`
    /// or `TYPE OF elem`, answered from the parameter's declared type, and one through the
    /// parameter's members refused as [`ParameterChain`](Elaboration::ParameterChain). `None`
    /// where `node` reads no parameter of that head.
    fn head_read(
        &self,
        site: Site,
        node: &KExpression<'graph>,
        groups: &Groups<'_, 'graph>,
    ) -> Option<Result<Parametric, Elaboration>> {
        let head = groups.head?;
        let chained = Elaboration::ParameterChain {
            read: node.source,
            site,
        };
        let (parameter, read) = match path_spelling(node, self.scratch) {
            Some(spelled) => {
                let SpelledRoot::Name(ExpressionPart::Identifier(root)) = spelled.root else {
                    return None;
                };
                head.index(*root)?;
                if !spelled.chain.is_empty() {
                    return Some(Err(chained));
                }
                (*root, HeadRead::Member(spelled.label))
            }
            None => {
                let (root, alone) = value_chain_root(type_of_operand(node)?)?;
                head.index(root)?;
                if !alone {
                    return Some(Err(chained));
                }
                (root, HeadRead::TypeOf)
            }
        };
        let index = head.index(parameter)?;
        if let Err(refused) = self.parameter_declared(head, groups, index, site) {
            return Some(Err(refused));
        }
        Some(match head.answered(parameter, read) {
            Some(Ok(read)) => Ok(read),
            Some(Err(ReadRefused::NoSuchMember { owner, name })) => {
                Err(Elaboration::NoSuchMember { owner, name, site })
            }
            Some(Err(ReadRefused::Disagrees { owner, name })) => {
                Err(Elaboration::MemberDisagrees { owner, name, site })
            }
            Some(Err(ReadRefused::Elaborated(refused))) => Err(refused),
            Some(Err(ReadRefused::Unsupported)) | None => Err(Elaboration::Unsupported { site }),
        })
    }

    /// `group` with `head`'s hidden variables past its written names, each solved by the call:
    /// the names, bounds and binding a scheme door takes, beside each hidden variable's key.
    fn with_hidden(
        &self,
        group: &QuantifierGroup<'_>,
        head: Option<&HeadParameters<'_, 'graph>>,
    ) -> HiddenGroup<'x> {
        let mut hidden = BumpVec::new_in(self.scratch);
        hidden.extend(head.into_iter().flat_map(HeadParameters::hidden));
        let mut names = BumpVec::with_capacity_in(group.names.len() + hidden.len(), self.scratch);
        let mut bounds = BumpVec::with_capacity_in(names.capacity(), self.scratch);
        let mut binding = BumpVec::with_capacity_in(names.capacity(), self.scratch);
        let mut keys: BumpVec<'x, Option<TypeSymbol>> =
            BumpVec::with_capacity_in(hidden.len(), self.scratch);
        names.extend_from_slice(&group.names);
        bounds.extend_from_slice(&group.bounds);
        binding.extend_from_slice(&group.binding);
        for each in hidden {
            names.push(each.name);
            bounds.push(each.bound);
            binding.push(each.binding);
            keys.push(each.key);
        }
        HiddenGroup {
            names,
            bounds,
            binding,
            keys,
        }
    }

    /// Each `<name> :<Type>` pair of a field list, its type elaborated; a `_` pair or anything
    /// that is not a pair is unsupported.
    fn pairs(
        &self,
        site: Site,
        run: &KExpression<'graph>,
        groups: &Groups<'_, 'graph>,
        mut field: impl FnMut(crate::symbols::BinderSymbol, Parametric) -> Result<(), Elaboration>,
    ) -> Result<(), Elaboration> {
        let mut index = 0;
        while index < run.parts.len() {
            let Some(SlotLabel::Named(name)) = pair_label(run, index) else {
                return Err(Elaboration::Unsupported { site });
            };
            field(name, self.part(&run.parts[index + 1].value, groups)?)?;
            index += 2;
        }
        Ok(())
    }
}

/// A value name's text with its first letter capitalized: the render name minted for it.
struct Capitalized<'w>(&'w str);

impl std::fmt::Display for Capitalized<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use std::fmt::Write;
        let mut letters = self.0.chars();
        for upper in letters.next().into_iter().flat_map(char::to_uppercase) {
            f.write_char(upper)?;
        }
        f.write_str(letters.as_str())
    }
}

/// How many member reads, `owner.name`, `part` spells, at any depth.
fn member_reads(part: &ExpressionPart<'_>) -> usize {
    match part {
        ExpressionPart::Expression(node)
        | ExpressionPart::SigiledTypeExpr(node)
        | ExpressionPart::RecordType(node)
        | ExpressionPart::QuotedExpression(node)
        | ExpressionPart::MarkedUse(_, node) => {
            let attribute = node
                .cache()
                .builtin_shape()
                .is_some_and(|form| form.id == BuiltinShapeId::Attribute);
            usize::from(attribute)
                + node
                    .parts
                    .iter()
                    .map(|each| member_reads(&each.value))
                    .sum::<usize>()
        }
        ExpressionPart::ListLiteral(items) => {
            items.iter().map(|item| member_reads(item.part())).sum()
        }
        ExpressionPart::DictLiteral(pairs) => (pairs.iter())
            .map(|(key, value)| member_reads(key) + member_reads(value))
            .sum(),
        ExpressionPart::RecordLiteral(pairs) => {
            pairs.iter().map(|(_, value)| member_reads(value)).sum()
        }
        _ => 0,
    }
}

/// `part` as a value name, or a chain of value member reads rooted at one: the name's part, beside
/// the members read from it in written order. `None` for any other part.
fn value_chain<'p, 'graph, 'x>(
    part: &'p ExpressionPart<'graph>,
    scratch: BumpAllocator<'x>,
) -> Option<(&'p ExpressionPart<'graph>, BumpVec<'x, ValueSymbol>)> {
    let mut chain = BumpVec::new_in(scratch);
    let mut at = part;
    loop {
        match at {
            ExpressionPart::Identifier(_) => break,
            ExpressionPart::Expression(node) => match (node.cache().builtin_shape(), node.parts) {
                (Some(form), [_, owner, label]) if form.id == BuiltinShapeId::Attribute => {
                    let ExpressionPart::Identifier(step) = label.value else {
                        return None;
                    };
                    chain.push(step);
                    at = &owner.value;
                }
                (None, [only]) => at = &only.value,
                _ => return None,
            },
            _ => return None,
        }
    }
    chain.reverse();
    Some((at, chain))
}

/// One element of an `EXPR` head's run.
#[derive(Clone, Copy)]
pub(super) enum HeadElement<'p, 'graph> {
    Keyword(KeywordSymbol),
    /// A `<label> :<Type>` pair: its label — a name, `_`, or a rank — and its type part.
    Slot(SlotLabel, &'p ExpressionPart<'graph>),
}

/// Hand each keyword and `<label> :<Type>` pair of an `EXPR` head's `run` to `each`, in written
/// order, or fail with `malformed` at the first part that is neither. The one walk every reader of
/// a head shares: its shape, its function type, and the shape a definition registers.
pub(super) fn walk_head<'p, 'graph, E>(
    run: &'p KExpression<'graph>,
    malformed: E,
    mut each: impl FnMut(HeadElement<'p, 'graph>) -> Result<(), E>,
) -> Result<(), E> {
    let mut index = 0;
    while index < run.parts.len() {
        match (&run.parts[index].value, pair_label(run, index)) {
            (_, Some(name)) => {
                each(HeadElement::Slot(name, &run.parts[index + 1].value))?;
                index += 2;
            }
            (ExpressionPart::Keyword(symbol), None) => {
                each(HeadElement::Keyword(*symbol))?;
                index += 1;
            }
            _ => return Err(malformed),
        }
    }
    Ok(())
}

/// What a path spelled at `site` reads, as a type: `NotAType` is a member `owner`, the module's
/// signature, does not declare.
fn path_type(
    site: Site,
    name: TypeSymbol,
    read: TypeAt,
    owner: KType,
) -> Result<Parametric, Elaboration> {
    match read {
        TypeAt::Type(held) => Ok(held.into()),
        TypeAt::Rigid(held) => Ok(held),
        TypeAt::Unknown(unwalked) => Err(Elaboration::Unknown { site, unwalked }),
        TypeAt::NotAType => Err(Elaboration::NoSuchMember {
            owner: owner.into(),
            name: name.symbol(),
            site,
        }),
    }
}

/// Refuse a quantified function type or expression shape at `site` over `names` `FOR ALL` names
/// and `positions` parameters or slots where either is past [`WIDEST`]: a stored solve names each
/// by a bit, and a call by name reaches the same stored solve as a keyworded use. The limit is the
/// representation's, not the language's.
fn storable(
    site: Site,
    names: usize,
    (width, positions): (Width, usize),
) -> Result<(), Elaboration> {
    let (width, count) = match names > WIDEST {
        true => (Width::Names, names),
        false => (width, positions),
    };
    match count > WIDEST {
        true => Err(Elaboration::TooWide { width, count, site }),
        false => Ok(()),
    }
}
