//! **Derived names**: a type a typing rule needs written over run-bound names that no other lattice
//! node spells — a piece the bound does not guarantee, a meet, the result of a rule whose case a
//! binding decides — named by a [`TypeNode::Derived`]
//! beside the **term** that types it
//! ([build/README.md § Derived names](../build/README.md#derived-names)).
//!
//! A derived name's term is one output of a [`Rule`] over operands written over names, given by the
//! rule's closed function, or a **decided** name: the question that decides it, beside one type per
//! answer ([`DerivedTerm::Decided`]). The binding graph's answered name, typed by one edge per arm
//! of its deciding question, is the same shape. Its closed ends hold every binding's. A `:Module`
//! binder is typed by the name of the type its argument carries ([`DerivedTerm::Carried`]), which
//! a binding of the binder gives.
//!
//! A name is identified by its term's content ([`DerivedTerm::id`]), as a path class is, so every
//! walk that meets a term names it alike. One function, [`handed`], gives a term its type — closed,
//! written over names, or the term's name — and a binding gives a derived name what `handed` gives
//! its term with the binding written in ([`rebound`]), so every reader writing one binding into a
//! name holds one handle. A walk lays each name it meets ([`Derived`]), and a reader finds a name's
//! term by its id ([`Binds::term`]).
//!
//! A derived name renders as its term: [`Spellings`], the symbols door, names it with the
//! spelling its rule gives (`(ELEMENT OF Elt)`), each type the term reads an operand rendered as
//! any type renders. The lattice's `Term` is a type's minting term, a different thing.

use std::fmt::Write as _;

use crate::dispatch::Minting;
use crate::memory::{
    BumpAllocator, BumpBackedMap, BumpBackedSet, BumpVec, Lays, bump_table, collect,
};
use crate::source::SourceRef;
use crate::symbols::{BinderSymbol, Symbol, SymbolInterner, ValueSymbol};
use crate::type_lattice::{
    DeclaredType, DerivedId, Interval, KType, Parametric, PathClass, Side, SpellingPiece, TypeNode,
    Variable, bound_above, is_subtype_of, join, meet, read_through,
};
use crate::values::Chain;
use crate::values::digest::{DigestHasher, Tag};

use super::facts::Unknown;
use super::heads::{may_be_quantified, value_bound, value_under_pins};
use super::nominal::{Handed, Nominals, Schema, sealed_nominals};
use super::question::{Answer, Question, free_variables, rebound};
use super::record_types::Closed;
use super::rigid::{NameFacts, NoNames, is_variable, rigid_answer, spelled_point};
use super::rule::Rule;
use super::shape::Segment;
use super::signed::{Signed, sealed_signature};
use super::typed::Resolved;

/// How a [`DerivedTerm::Carried`] name is spelled: by the binder holding the module, or by the
/// call, `EVAL` or `:|` written in place that a holder holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Carrier {
    Binder(ValueSymbol),
    Written(SourceRef),
}

/// What a binder with a carried name holds, by what it is declared at.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Holds {
    /// A module, at every binding.
    Module,
    /// A value of the type a call solves a type variable to.
    Solved,
    /// A value of one member of a union.
    Member,
}

/// The term of the name of the type a module binder carries ([`DerivedTerm::Carried`]). Its
/// fields are private: only [`new`](Self::new), which takes a [`Minting`] token only the walk's
/// binder door makes, builds one, so no other site mints a binder's carried name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CarriedTerm {
    binder: Unknown,
    name: Carrier,
    holds: Holds,
    lower: Parametric,
    bound: Parametric,
}

impl CarriedTerm {
    /// The term of the type the binder `binder`, spelled `name`, carries, within `ends`.
    pub(crate) fn new(
        _: &Minting,
        binder: Unknown,
        name: Carrier,
        holds: Holds,
        ends: Interval,
    ) -> Self {
        CarriedTerm {
            binder,
            name,
            holds,
            lower: ends.lower,
            bound: ends.upper,
        }
    }

    /// The module binder whose carried type this is.
    pub fn binder(&self) -> Unknown {
        self.binder
    }

    /// How the name is spelled.
    pub fn name(&self) -> Carrier {
        self.name
    }

    /// What the binder holds.
    pub fn holds(&self) -> Holds {
        self.holds
    }

    /// The ends every binding's carried type lies within.
    pub fn ends(&self) -> Interval {
        Interval {
            lower: self.lower,
            upper: self.bound,
        }
    }

    /// This term with each end rewritten, as a binding writes into it.
    fn written(self, mut end: impl FnMut(Parametric) -> Parametric) -> Self {
        CarriedTerm {
            lower: end(self.lower),
            bound: end(self.bound),
            ..self
        }
    }
}

/// What a derived name stands for, every type it reads written over names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DerivedTerm<'a> {
    /// Output `output` of `rule` over `operands`: a type no question decides, given by the rule's
    /// closed function.
    Output {
        rule: Rule,
        operands: &'a [DeclaredType<Parametric>],
        output: u8,
    },
    /// The type on the answer `decision` takes: one type per answer, so a binding gives the type
    /// on the answer the closed door gives it.
    Decided {
        decision: Decider<'a>,
        arms: &'a [Parametric],
    },
    /// Member `output` of the nominal component `group` sealed over `operands`, each type the
    /// declaration door read written over names ([`sealed_nominals`]): the identity a binding
    /// seals.
    Nominal {
        group: &'a Nominals<'a>,
        operands: &'a [Parametric],
        output: u8,
    },
    /// The declared signature `signed` reads at `operands`, each member's type written over names
    /// ([`sealed_signature`]): the signature a binding declares.
    Signature {
        signed: &'a Signed<'a>,
        operands: &'a [DeclaredType<Parametric>],
    },
    /// The type the module a binding binds to the module binder `binder`, spelled `name`,
    /// carries: a signature within `[lower, bound]`, written over names, at every binding, which
    /// no other node spells. A `:Module` parameter's ends are `Never` and the empty signature; a
    /// module binder the run builds lies within its static type's ends, so a binding closing both
    /// to one point gives that point, as a fresh load with the binding declared types the binder.
    Carried(CarriedTerm),
    /// The rigid of the name at `name`: whatever the run binds there, where no answer gives the
    /// name content, between `lower` and `upper`. One per name and bounds, related to no other
    /// variable, so two names numbered alike in two bodies never meet ([`NameAddress`]).
    Rigid {
        name: NameAddress,
        lower: KType,
        upper: KType,
    },
    /// The name at `name` left open inside content a caller passes, or an ask's position whose
    /// content is open or a rigid, between `lower` and `upper`: its own unknown, apart from every
    /// name the callee binds and every other position of the ask.
    Open {
        name: NameAddress,
        lower: KType,
        upper: KType,
    },
}

/// Where a name a rigid or an open variable stands for lies in its base, stable across loads of
/// one text: a site name by its lexical address, an answered name by its term's id, a path class's
/// by the class, or
/// one position of an ask whose content held the variable `of`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum NameAddress {
    Site(Unknown),
    Answered(DerivedId),
    Asked { position: u16, of: DerivedId },
    Path(PathClass),
}

/// A closed type under every one of `arms` at every binding: the meet of each read below its
/// variables. `Never` for no arms, and where the meet holds an opaque carrier, since a name's bound
/// holds none (the hidden-bound law).
pub fn below_every(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    arms: &[Parametric],
) -> KType {
    let below = |arm: &Parametric| {
        let read = read_through(types, scratch, *arm, Side::Below, &mut |variable| {
            let ends = variable.interval();
            Some(Interval {
                lower: ends.lower.into(),
                upper: ends.upper.into(),
            })
        });
        (types.concrete(read)).expect("a type read at its variables' ends is concrete")
    };
    (arms.iter().map(below))
        .reduce(|met, arm| meet(types, scratch, met, arm))
        .filter(|met| !types.holds_carrier(*met))
        .unwrap_or(KType::NEVER)
}

/// Which operand of a meet [`above`] reads it by: the meet lies under either.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Operand {
    First,
    Second,
}

/// Which names [`above`] reads by the bound each is declared with ([`NameFacts::bound`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bounded {
    /// None.
    Neither,
    /// A `FOR ALL` name, whose every binding lies under its bound.
    Names,
    /// A module's type member too. A module held as an opaque view has a carrier that lies outside
    /// the bound, so what this reading shows is asked again at each binding.
    Carriers,
}

/// How [`above`] reads a type: a meet by its operand `meet`, and each name `bounded` holds by its
/// bound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reading {
    pub meet: Operand,
    pub bounded: Bounded,
}

impl Reading {
    /// Each way to read a type from above that holds at every binding, the narrowest first.
    pub const RIGID: [Reading; 4] = [
        Reading::of(Operand::First, Bounded::Neither),
        Reading::of(Operand::Second, Bounded::Neither),
        Reading::of(Operand::First, Bounded::Names),
        Reading::of(Operand::Second, Bounded::Names),
    ];

    /// Each way that holds at every binding but an opaque view's.
    pub const CARRIERS: [Reading; 2] = [
        Reading::of(Operand::First, Bounded::Carriers),
        Reading::of(Operand::Second, Bounded::Carriers),
    ];

    const fn of(meet: Operand, bounded: Bounded) -> Self {
        Reading { meet, bounded }
    }

    /// Whether it reads `variable`, no derived name, by its bound.
    fn bounds(self, variable: Variable) -> bool {
        match self.bounded {
            Bounded::Neither => false,
            Bounded::Names => !matches!(variable, Variable::Path { .. }),
            Bounded::Carriers => true,
        }
    }
}

/// A type written over names that `ty` lies under at every binding, each derived name `names` holds
/// the term of read by what its term lies under ([`DerivedTerm::above`]), as `reading` reads. One
/// with no such type is kept, and is read by its closed ends.
pub fn above(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    ty: Parametric,
    reading: Reading,
) -> Parametric {
    match types.concrete(ty) {
        Some(_) => ty,
        None => ReadAbove {
            types,
            scratch,
            names,
            reading,
            read: bump_table(scratch),
            fitted: false,
        }
        .ty(ty),
    }
}

/// [`above`] by the narrowest reading, as a refusal spells the type of the value it refuses.
pub fn spelled_above(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    ty: Parametric,
) -> Parametric {
    above(types, scratch, names, ty, Reading::RIGID[0])
}

/// One [`above`]: what it read each derived name as, so a term many terms share is read once.
///
/// A module read at a name's bound fits the bound, and its members fit what the bound declares them
/// at. `fitted` holds that of the type last read, and each derived name's beside it: a member off
/// such a module lies under its declared type unless the module may declare it quantified ([`may_be_quantified`]).
struct ReadAbove<'c, 'run, 'p, 'reg, 'lay, 'x> {
    types: &'c Chain<'run, 'p, 'reg, 'lay>,
    scratch: BumpAllocator<'x>,
    names: &'c dyn NameFacts,
    reading: Reading,
    read: BumpBackedMap<'x, DerivedId, (Option<Parametric>, bool)>,
    fitted: bool,
}

impl ReadAbove<'_, '_, '_, '_, '_, '_> {
    fn ty(&mut self, ty: Parametric) -> Parametric {
        let (types, scratch) = (self.types, self.scratch);
        if types.concrete(ty).is_some() {
            return ty;
        }
        read_through(types, scratch, ty, Side::Above, &mut |variable| {
            let Variable::Derived { term, lower, .. } = variable else {
                let bound =
                    (self.names.bound(variable)).filter(|_| self.reading.bounds(variable))?;
                // A carrier's reading is asked again at each call, of the module it is given.
                self.fitted |= !matches!(variable, Variable::Path { .. });
                return Some(Interval {
                    lower: KType::NEVER.into(),
                    upper: self.ty(bound),
                });
            };
            let (upper, fitted) = match self.read.get(&term) {
                Some(read) => *read,
                None => {
                    // A name met again inside its own term is kept.
                    self.read.insert(term, (None, false));
                    let around = std::mem::replace(&mut self.fitted, false);
                    let read = self.names.term(term).and_then(|term| self.term(term));
                    let read = (read, std::mem::replace(&mut self.fitted, around));
                    self.read.insert(term, read);
                    read
                }
            };
            self.fitted |= fitted;
            Some(Interval {
                lower: lower.into(),
                upper: upper?,
            })
        })
    }

    fn term(&mut self, term: DerivedTerm<'_>) -> Option<Parametric> {
        match term.above(self.types, self.scratch, self.reading.meet) {
            Some(upper) => Some(self.ty(upper)),
            None => self.respelled(term),
        }
    }

    /// What an output of a rule that reads a wider operand no narrower lies under: the rule's
    /// output over what each operand lies under, where that is closed or the rule spells it.
    fn respelled(&mut self, term: DerivedTerm<'_>) -> Option<Parametric> {
        let DerivedTerm::Output {
            rule,
            operands,
            output,
        } = term
        else {
            return None;
        };
        if let Some(declared) = declared_output(self.types, self.names, term) {
            return Some(self.ty(declared));
        }
        // A member read off a module or a record is what each type its operand lies under declares.
        // An instance of a member declared at a type is that type.
        if let (
            Rule::SignatureValue(name)
            | Rule::FieldAbove(BinderSymbol::Value(name))
            | Rule::MemberInstance { name, .. },
            [DeclaredType::Type(holder), ..],
        ) = (rule, operands)
        {
            let holder = self.ty(*holder);
            if let Some(read) = self.member(holder, name) {
                let (types, scratch) = (self.types, self.scratch);
                if self.fitted && may_be_quantified(types, scratch, self.names, read, false) {
                    return None;
                }
                return Some(self.ty(read));
            }
        }
        // What a newtype declared over names builds is of that newtype, whatever its payload.
        if let (Rule::Construction { upper: true }, [DeclaredType::Type(head), _]) =
            (rule, operands)
            && (representation(self.types, self.names, *head, None).is_some()
                || variant_read(self.types, self.names, *head).is_some())
        {
            return Some(*head);
        }
        if !rule.widens(output) {
            return None;
        }
        let mut wider = BumpVec::with_capacity_in(operands.len(), self.scratch);
        for operand in operands {
            wider.push(match *operand {
                DeclaredType::Type(ty) => self.ty(ty).into(),
                scheme => scheme,
            });
        }
        if *wider == *operands {
            return None;
        }
        let term = DerivedTerm::Output {
            rule,
            operands: &wider,
            output,
        };
        handed(self.types, self.scratch, term, &mut |_| Err(()))
            .ok()
            .flatten()
    }

    /// The type `holder` declares its value member or field `name` at: a signature or an
    /// application under its pins, a module's own signature written over names, a record type, or
    /// a union of those, each member read. `None` where one declares it at no type.
    fn member(&mut self, holder: Parametric, name: ValueSymbol) -> Option<Parametric> {
        let (types, scratch) = (self.types, self.scratch);
        match types.node(holder) {
            TypeNode::Union { members } => {
                let mut read = BumpVec::with_capacity_in(members.len(), scratch);
                for each in members.iter() {
                    read.push(self.member(each, name)?);
                }
                Some(types.union_of(scratch, &read))
            }
            TypeNode::Record { fields, .. } => fields.get(BinderSymbol::Value(name).symbol()),
            // Every binding of a `FOR ALL` name lies under its bound.
            TypeNode::Lexical { bound, .. } | TypeNode::Quantified { bound, .. }
                if self.reading.bounded != Bounded::Neither =>
            {
                self.fitted = true;
                self.member(bound.into(), name)
            }
            TypeNode::Derived { term, .. } => match self.names.term(term)? {
                DerivedTerm::Signature { signed, operands } => {
                    (signed.member(operands, BinderSymbol::Value(name))?).as_type()
                }
                _ => self.member(representation(types, self.names, holder, None)?, name),
            },
            _ => value_under_pins(types, scratch, holder, name).or_else(|| {
                // An opaque view's carrier lies outside the bound its parameter has.
                (self.reading.bounded == Bounded::Carriers)
                    .then(|| value_bound(types, holder, name).map(Parametric::from))?
            }),
        }
    }
}

/// The union `ty` names a variant of, where `ty` is a read of one that is no family, by a clause's
/// label or as `Union.Label` ([`Rule::Variant`], [`Rule::Member`]).
pub(super) fn variant_read(
    types: &Chain<'_, '_, '_, '_>,
    names: &dyn NameFacts,
    ty: Parametric,
) -> Option<Parametric> {
    let TypeNode::Derived { term, .. } = types.node(ty) else {
        return None;
    };
    match names.term(term)? {
        DerivedTerm::Output {
            rule: Rule::Variant(label) | Rule::Member(label),
            operands: [DeclaredType::Type(union)],
            ..
        } => representation(types, names, *union, Some(label)).map(|_| *union),
        _ => None,
    }
}

/// The representation the newtype `ty`, or variant `variant` of the union `ty`, is declared at over
/// names: `None` for any other type, a family, and a representation that reads a fellow of its own
/// component.
fn representation(
    types: &Chain<'_, '_, '_, '_>,
    names: &dyn NameFacts,
    ty: Parametric,
    variant: Option<Symbol>,
) -> Option<Parametric> {
    let TypeNode::Derived { term, .. } = types.node(ty) else {
        return None;
    };
    let DerivedTerm::Nominal {
        group,
        operands,
        output,
    } = names.term(term)?
    else {
        return None;
    };
    let schema = match (group.handles.get(usize::from(output))?, variant) {
        (Handed::Member(index), None) => group.schemas[*index],
        (Handed::Binder(binder), Some(variant)) => {
            let (_, owned) = group.binders.iter().find(|(name, _)| name == binder)?;
            let index = (owned.iter()).find(|index| group.name(**index).symbol() == variant)?;
            group.schemas[*index]
        }
        _ => return None,
    };
    let Schema::NewType(at) = schema else {
        return None;
    };
    let representation = *operands.get(usize::from(at))?;
    reads_no_fellow(types, representation).then_some(representation)
}

/// Whether `ty`, a representation of a nominal component, is seen to read no fellow of it.
fn reads_no_fellow(types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> bool {
    let none = |each: Parametric| reads_no_fellow(types, each);
    match types.node(ty) {
        TypeNode::List { element } => none(element),
        TypeNode::Dict { key, value } => none(key) && none(value),
        TypeNode::Record { fields } => fields.iter().all(|(_, field)| none(field)),
        TypeNode::Union { members } => members.iter().all(none),
        TypeNode::Number
        | TypeNode::Str
        | TypeNode::Bool
        | TypeNode::Null
        | TypeNode::Any
        | TypeNode::SetMember { .. } => true,
        node => is_variable(&node),
    }
}

/// The type `ty` is at every binding, where it is a derived name read off a declaration written
/// over names: a newtype's field, or the payload of a union's variant.
pub(super) fn as_declared(
    types: &Chain<'_, '_, '_, '_>,
    names: &dyn NameFacts,
    ty: Parametric,
) -> Option<Parametric> {
    let TypeNode::Derived { term, .. } = types.node(ty) else {
        return None;
    };
    declared_output(types, names, names.term(term)?)
}

/// [`as_declared`] of the name `term` names.
fn declared_output(
    types: &Chain<'_, '_, '_, '_>,
    names: &dyn NameFacts,
    term: DerivedTerm<'_>,
) -> Option<Parametric> {
    let DerivedTerm::Output {
        rule,
        operands: [DeclaredType::Type(owner)],
        ..
    } = term
    else {
        return None;
    };
    match rule {
        Rule::Member(name) => match types.node(representation(types, names, *owner, None)?) {
            TypeNode::Record { fields } => fields.get(name),
            _ => None,
        },
        Rule::Payload(label) => representation(types, names, *owner, Some(label)),
        _ => None,
    }
}

impl DerivedTerm<'_> {
    /// A type written over the names the term reads that every binding's type lies under, a meet's
    /// its operand `operand`. `None` where [`ends`](Self::ends) says all that is known.
    pub fn above(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        operand: Operand,
    ) -> Option<Parametric> {
        match *self {
            DerivedTerm::Output { rule, operands, .. } => {
                rule.above((types, scratch), operands, operand)
            }
            // A binding whose signature lacks the member is refused at the read, so a value reads it.
            DerivedTerm::Decided {
                decision:
                    Decider::Answer(Question::Defined {
                        rule: Rule::SignatureValue(_) | Rule::PathThrough(_),
                        ..
                    }),
                arms: [_, read],
            } => Some(*read),
            DerivedTerm::Decided { arms, .. } => Some(types.union_of(scratch, arms)),
            DerivedTerm::Carried(carried) => Some(carried.bound),
            DerivedTerm::Nominal { .. }
            | DerivedTerm::Signature { .. }
            | DerivedTerm::Rigid { .. }
            | DerivedTerm::Open { .. } => None,
        }
    }

    /// Whether this is the type a module binder carries: a [`Carried`](DerivedTerm::Carried) name
    /// under a signature, so a signature at every binding. One under `Any` declares no bound.
    pub fn carries_a_module(&self) -> bool {
        matches!(*self, DerivedTerm::Carried(carried)
            if carried.holds == Holds::Module && carried.bound != Parametric::from(KType::ANY))
    }
}

impl NameAddress {
    fn fed(&self, hasher: &mut DigestHasher) {
        match *self {
            NameAddress::Site(unknown) => {
                hasher.count(0).feed(unknown);
            }
            NameAddress::Answered(id) => {
                hasher.count(1).feed(id);
            }
            NameAddress::Asked { position, of } => {
                hasher.count(2).count(usize::from(position)).feed(of);
            }
            NameAddress::Path(class) => {
                hasher.count(3).feed(class);
            }
        }
    }
}

/// What decides a [decided](DerivedTerm::Decided) name's answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decider<'a> {
    /// A question, its answer's index the arm.
    Answer(Question<'a>),
}

/// What a binding gives the rigid names a type is written over: what a substitution reads.
pub trait Binds {
    /// The closed type the binding gives the lexical variable at `level`, where it binds it.
    fn level(&self, types: &Chain<'_, '_, '_, '_>, level: usize) -> Option<KType>;

    /// The term the derived name `id` names, where a table the reader reaches holds it. A name
    /// whose term no table holds is left as it is.
    fn term(&self, id: DerivedId) -> Option<DerivedTerm<'_>> {
        let _ = id;
        None
    }

    /// What this binding gave the derived name `id` before, where it keeps answers: a memo for
    /// every closing under the binding, so a name met again is not substituted again. `None` where
    /// it keeps none.
    fn bound_kept(&self, id: DerivedId) -> Option<Option<Parametric>> {
        let _ = id;
        None
    }

    /// Keep what this binding gives the derived name `id` ([`bound_kept`](Self::bound_kept)).
    fn keep_bound(&self, id: DerivedId, bound: Option<Parametric>) {
        let _ = (id, bound);
    }

    /// The answer every binding of the names this one leaves gives `question`, a decided name's
    /// with the binding written in. A binding that keeps answers decides a use's selection or a
    /// `MATCH`'s arms once ([`Decision`](super::question::Decision)).
    fn rigid(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        question: &Question<'_>,
    ) -> Option<Answer> {
        decided_rigidly(types, scratch, question)
    }

    /// What the binding makes the variable of the path class `class`: the closed type a bound
    /// module binder the class's paths read through gives it (module substitution), or the class
    /// its paths fall in once the binding is written into their application or tree. `None` where
    /// it leaves the class as it is.
    fn class(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        class: PathClass,
    ) -> Option<Resolved> {
        let _ = (types, scratch, class);
        None
    }

    /// The derived name for `term`, a term no closed rule, spelling or rigid answer types, laid
    /// where the reader keeps the names it meets. `None` where the reader names none, which
    /// leaves the name it substitutes as it is.
    fn name(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        term: DerivedTerm<'_>,
    ) -> Option<Parametric> {
        let _ = (types, scratch, term);
        None
    }

    /// The type the module the binding binds to the module binder `binder` carries, where it binds
    /// one ([`DerivedTerm::Carried`]).
    fn carried(&self, binder: Unknown) -> Option<KType> {
        let _ = binder;
        None
    }

    /// What the binding writes in for `variable` whole, consulted before every other door: a type
    /// that may still be written over names, such as content holding an open variable. `None`
    /// where it leaves the other doors to answer.
    fn written(&self, types: &Chain<'_, '_, '_, '_>, variable: Variable) -> Option<Parametric> {
        let _ = (types, variable);
        None
    }
}

/// A binding of the levels `bound` gives, which names no derived name: a test's, or a closer's
/// over a quote's captures.
pub struct LevelsOnly<'f>(pub &'f dyn Fn(usize) -> Option<KType>);

impl Binds for LevelsOnly<'_> {
    fn level(&self, _: &Chain<'_, '_, '_, '_>, level: usize) -> Option<KType> {
        (self.0)(level)
    }
}

impl<'a> DerivedTerm<'a> {
    /// The term's name: a digest of its content, alike across two lays and every walk that meets
    /// it, as a path class is named by its content.
    pub fn id(&self) -> DerivedId {
        let mut hasher = DigestHasher::new(Tag::Derived);
        match *self {
            DerivedTerm::Output {
                rule,
                operands,
                output,
            } => {
                hasher.count(0).feed(rule).count(usize::from(output));
                hasher.count(operands.len());
                for operand in operands {
                    hasher.feed(operand.digest());
                }
            }
            DerivedTerm::Decided {
                decision: Decider::Answer(question),
                arms,
            } => {
                hasher.count(1);
                question.fed(&mut hasher);
                hasher.count(arms.len());
                for arm in arms {
                    hasher.feed(arm.digest());
                }
            }
            DerivedTerm::Nominal {
                group,
                operands,
                output,
            } => {
                hasher.count(2).feed(group).count(usize::from(output));
                hasher.count(operands.len());
                for operand in operands {
                    hasher.feed(operand.digest());
                }
            }
            DerivedTerm::Signature { signed, operands } => {
                hasher.count(3).feed(signed).count(operands.len());
                for operand in operands {
                    hasher.feed(operand.digest());
                }
            }
            DerivedTerm::Carried(carried) => {
                hasher
                    .count(4)
                    .feed(carried.binder)
                    .feed(carried.lower.digest())
                    .feed(carried.bound.digest());
            }
            DerivedTerm::Rigid { name, lower, upper } => {
                hasher.count(5);
                name.fed(&mut hasher);
                hasher.feed(lower.digest()).feed(upper.digest());
            }
            DerivedTerm::Open { name, lower, upper } => {
                hasher.count(6);
                name.fed(&mut hasher);
                hasher.feed(lower.digest()).feed(upper.digest());
            }
        }
        let bits = hasher.finished().bits();
        DerivedId([bits as u64, (bits >> 64) as u64])
    }

    /// Hand `each` every type the term reads: a rule's operands, or a decided name's question's
    /// types and its arms. A carried term reads its module binder, not its ends.
    pub fn each_type(&self, each: &mut dyn FnMut(DeclaredType<Parametric>)) {
        match *self {
            DerivedTerm::Output { operands, .. } => operands.iter().for_each(|ty| each(*ty)),
            DerivedTerm::Decided {
                decision: Decider::Answer(question),
                arms,
            } => {
                question.each_type(each);
                arms.iter().for_each(|arm| each((*arm).into()));
            }
            DerivedTerm::Nominal { operands, .. } => {
                operands.iter().for_each(|operand| each((*operand).into()));
            }
            DerivedTerm::Signature { operands, .. } => operands.iter().for_each(|ty| each(*ty)),
            DerivedTerm::Carried(_) => {}
            DerivedTerm::Rigid { lower, upper, .. } | DerivedTerm::Open { lower, upper, .. } => {
                each(lower.into());
                each(upper.into());
            }
        }
    }

    /// The term with `binds` written into every type it reads, beside whether any changed.
    pub fn substituted<'x>(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'x>,
        binds: &dyn Binds,
    ) -> (DerivedTerm<'x>, bool) {
        let mut changed = false;
        let mut written = |ty: DeclaredType<Parametric>| match rebound(types, scratch, ty, binds) {
            Closed::Same => ty,
            Closed::Type(closed) => {
                changed = true;
                closed.into()
            }
            Closed::Partial(partial) => {
                changed = true;
                partial
            }
        };
        let term = match *self {
            DerivedTerm::Output {
                rule,
                operands,
                output,
            } => {
                let mut each = BumpVec::with_capacity_in(operands.len(), scratch);
                each.extend(operands.iter().map(|operand| written(*operand)));
                DerivedTerm::Output {
                    rule,
                    operands: collect(scratch, each.iter().copied()),
                    output,
                }
            }
            DerivedTerm::Decided {
                decision: Decider::Answer(question),
                arms,
            } => {
                let mut each = BumpVec::with_capacity_in(arms.len(), scratch);
                each.extend(arms.iter().map(|arm| match written((*arm).into()) {
                    DeclaredType::Type(arm) => arm,
                    DeclaredType::Scheme(_) => unreachable!("an arm is a type"),
                }));
                let arms = collect(scratch, each.iter().copied());
                let (question, asked) = question.substituted(types, scratch, binds);
                changed |= asked;
                DerivedTerm::Decided {
                    decision: Decider::Answer(question),
                    arms,
                }
            }
            DerivedTerm::Nominal {
                group,
                operands,
                output,
            } => {
                let mut each = BumpVec::with_capacity_in(operands.len(), scratch);
                each.extend(
                    operands
                        .iter()
                        .map(|operand| match written((*operand).into()) {
                            DeclaredType::Type(operand) => operand,
                            DeclaredType::Scheme(_) => unreachable!("a schema reads a type"),
                        }),
                );
                DerivedTerm::Nominal {
                    group: crate::memory::resident(scratch, group.laid(scratch)),
                    operands: collect(scratch, each.iter().copied()),
                    output,
                }
            }
            DerivedTerm::Signature { signed, operands } => {
                let mut each = BumpVec::with_capacity_in(operands.len(), scratch);
                each.extend(operands.iter().map(|operand| written(*operand)));
                DerivedTerm::Signature {
                    signed: crate::memory::resident(scratch, signed.laid(scratch)),
                    operands: collect(scratch, each.iter().copied()),
                }
            }
            DerivedTerm::Carried(carried) => {
                DerivedTerm::Carried(carried.written(|end| match written(end.into()) {
                    DeclaredType::Type(end) => end,
                    DeclaredType::Scheme(_) => unreachable!("an end is a type"),
                }))
            }
            // A rigid's and an open variable's bounds are closed: no binding writes into them.
            DerivedTerm::Rigid { name, lower, upper } => DerivedTerm::Rigid { name, lower, upper },
            DerivedTerm::Open { name, lower, upper } => DerivedTerm::Open { name, lower, upper },
        };
        (term, changed)
    }

    /// Closed ends holding what every binding gives the term: a rule's, or for a decided name
    /// `Never` up to the join of its arms' bounds. An end holding an opaque carrier is widened past
    /// it, a lower end to `Never` and an upper end to `Any`, since a name's bound holds no carrier
    /// (the hidden-bound law); the carrier stays in the term.
    pub fn ends(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
    ) -> (KType, KType) {
        let (lower, bound) = self.carried_ends(types, scratch);
        (
            match types.holds_carrier(lower) {
                true => KType::NEVER,
                false => lower,
            },
            match types.holds_carrier(bound) {
                true => KType::ANY,
                false => bound,
            },
        )
    }

    /// [`ends`](Self::ends) before widening past a carrier.
    fn carried_ends(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
    ) -> (KType, KType) {
        match *self {
            DerivedTerm::Output {
                rule,
                operands,
                output,
            } => rule.ends((types, scratch), operands, output),
            DerivedTerm::Decided { arms, .. } => {
                let bound = (arms.iter()).fold(KType::NEVER, |joined, arm| {
                    join(types, scratch, joined, bound_above(types, scratch, *arm))
                });
                (below_every(types, scratch, arms), bound)
            }
            // A nominal's and a signature's arguments may be `Never` at a binding, which no
            // closed type lies under but `Never`.
            DerivedTerm::Nominal { .. } => (KType::NEVER, KType::ANY),
            // A signature lies under the empty signature at every binding.
            DerivedTerm::Signature { .. } => (KType::NEVER, KType::EMPTY_SIGNATURE),
            DerivedTerm::Carried(carried) => (
                below_every(types, scratch, &[carried.lower]),
                bound_above(types, scratch, carried.bound),
            ),
            DerivedTerm::Rigid { lower, upper, .. } | DerivedTerm::Open { lower, upper, .. } => {
                (lower, upper)
            }
        }
    }

    /// Write the spelling the term renders as, each type it reads an operand: a rule's, or a decided name's arms, `(ONE OF a, b)`.
    fn spell(
        &self,
        f: &mut Spelled<'_>,
        (types, symbols): (&Chain<'_, '_, '_, '_>, &SymbolInterner),
    ) -> std::fmt::Result {
        match *self {
            DerivedTerm::Output {
                rule,
                operands,
                output,
            } => rule.spell(f, (types, symbols), operands, output),
            DerivedTerm::Decided { arms, .. } => {
                f.write_str("(ONE OF ")?;
                for (at, arm) in arms.iter().enumerate() {
                    if at > 0 {
                        f.write_str(", ")?;
                    }
                    f.operand(*arm);
                }
                f.write_str(")")
            }
            DerivedTerm::Nominal {
                group,
                operands,
                output,
            } => {
                let named = match group.handles.get(usize::from(output)) {
                    Some(Handed::Member(index)) => group.members.get(*index).map(|member| member.0),
                    Some(Handed::Binder(name)) => Some(*name),
                    _ => None,
                };
                f.write_str("(")?;
                match named {
                    Some(name) => write!(f, "{}", symbols.display(name.symbol()))?,
                    None => write!(f, "#{output}")?,
                }
                f.write_str(" DECLARED OVER ")?;
                for (at, operand) in operands.iter().enumerate() {
                    if at > 0 {
                        f.write_str(", ")?;
                    }
                    f.operand(*operand);
                }
                f.write_str(")")
            }
            DerivedTerm::Signature { operands, .. } => {
                f.write_str("(SIG DECLARED OVER ")?;
                for (at, operand) in operands.iter().enumerate() {
                    if at > 0 {
                        f.write_str(", ")?;
                    }
                    match operand {
                        DeclaredType::Type(ty) => f.operand(*ty),
                        DeclaredType::Scheme(_) => f.write_str("Any")?,
                    }
                }
                f.write_str(")")
            }
            DerivedTerm::Carried(carried) => match carried.name {
                Carrier::Binder(name) => {
                    write!(f, "(CARRIED BY {})", symbols.display(name.symbol()))
                }
                Carrier::Written(source) => write!(f, "(CARRIED BY {})", source.text()),
            },
            DerivedTerm::Rigid { name, .. } => {
                f.write_str("(RIGID ")?;
                spell_address(f, name)?;
                f.write_str(")")
            }
            DerivedTerm::Open { name, .. } => {
                f.write_str("(OPEN ")?;
                spell_address(f, name)?;
                f.write_str(")")
            }
        }
    }

    /// The term laid through `lay`.
    pub fn laid<'to>(&self, lay: impl Lays<'to>) -> DerivedTerm<'to> {
        match *self {
            DerivedTerm::Output {
                rule,
                operands,
                output,
            } => DerivedTerm::Output {
                rule,
                operands: collect(lay, operands.iter().copied()),
                output,
            },
            DerivedTerm::Decided {
                decision: Decider::Answer(question),
                arms,
            } => DerivedTerm::Decided {
                decision: Decider::Answer(question.laid(lay)),
                arms: collect(lay, arms.iter().copied()),
            },
            DerivedTerm::Nominal {
                group,
                operands,
                output,
            } => DerivedTerm::Nominal {
                group: crate::memory::resident(lay, group.laid(lay)),
                operands: collect(lay, operands.iter().copied()),
                output,
            },
            DerivedTerm::Signature { signed, operands } => DerivedTerm::Signature {
                signed: crate::memory::resident(lay, signed.laid(lay)),
                operands: collect(lay, operands.iter().copied()),
            },
            DerivedTerm::Carried(carried) => DerivedTerm::Carried(carried),
            DerivedTerm::Rigid { name, lower, upper } => DerivedTerm::Rigid { name, lower, upper },
            DerivedTerm::Open { name, lower, upper } => DerivedTerm::Open { name, lower, upper },
        }
    }
}

/// A name address as a rigid's or an open variable's spelling shows it: short, and unlike any
/// other address.
fn spell_address(f: &mut Spelled<'_>, name: NameAddress) -> std::fmt::Result {
    let short = |id: DerivedId| id.0[0] >> 40;
    match name {
        NameAddress::Site(unknown) => write!(f, "{}.{:?}", unknown.segment.index(), unknown.at),
        NameAddress::Answered(id) => write!(f, "{:x}", short(id)),
        NameAddress::Asked { position, of } => write!(f, "{:x}.{position}", short(of)),
        NameAddress::Path(class) => write!(f, "path {:x}", class.0[0] >> 40),
    }
}

/// **The type `term` hands back**: a rule's closed output where every operand is closed, else what
/// the rule writes over the names, else `name`'s name for it; a decided term's one arm where every
/// arm is it, the arm of its rigid answer ([`rigid_answer`]), else `name`'s. A door hands back what
/// this gives its term, and a binding gives a derived name what this gives its term with the
/// binding written in, so a rule hands back one handle at load and under every binding. `None`
/// where the closed rule has no answer over closed operands; `name`'s error where it names none.
pub fn handed<E>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    term: DerivedTerm<'_>,
    name: &mut dyn FnMut(DerivedTerm<'_>) -> Result<Parametric, E>,
) -> Result<Option<Parametric>, E> {
    let named =
        |name: &mut dyn FnMut(DerivedTerm<'_>) -> Result<Parametric, E>| name(term).map(Some);
    match term {
        DerivedTerm::Output {
            rule,
            operands,
            output,
        } => {
            let mut closed = BumpVec::with_capacity_in(operands.len(), scratch);
            closed.extend(operands.iter().map_while(|ty| types.concrete_declared(*ty)));
            if closed.len() == operands.len() {
                let outputs = rule.closed(types, scratch, &closed);
                return Ok(outputs
                    .and_then(|outputs| outputs.get(usize::from(output)).map(|ty| (*ty).into())));
            }
            let spelled = rule.spelled(types, scratch, operands);
            match spelled.get(usize::from(output)).copied().flatten() {
                Some(written) => Ok(Some(written)),
                None => named(name),
            }
        }
        DerivedTerm::Decided {
            decision: Decider::Answer(question),
            arms,
        } => {
            let rigid = &mut |question: &Question<'_>| decided_rigidly(types, scratch, question);
            match decided_arm(&question, arms, rigid) {
                Some(arm) => Ok(Some(arm)),
                None => named(name),
            }
        }
        DerivedTerm::Nominal {
            group,
            operands,
            output,
        } => {
            // A family's representation holds its parameters' quantifiers, which no binding writes.
            let names = |operand: &Parametric| {
                !free_variables(types, scratch, (*operand).into()).is_empty()
            };
            if operands.iter().any(names) {
                return named(name);
            }
            let sealed = sealed_nominals(types, scratch, group, operands);
            Ok(sealed.and_then(|sealed| sealed.get(usize::from(output)).map(|ty| (*ty).into())))
        }
        DerivedTerm::Signature { signed, operands } => {
            if operands
                .iter()
                .any(|operand| !free_variables(types, scratch, *operand).is_empty())
            {
                return named(name);
            }
            Ok(Some(
                sealed_signature(types, scratch, signed, operands).into(),
            ))
        }
        // A module binder closed to one point is that point; spelled otherwise, it falls to the
        // binding (widens).
        DerivedTerm::Carried(carried)
            if spelled_point(Interval {
                lower: carried.lower,
                upper: carried.bound,
            })
            .is_some_and(|point| types.concrete(point).is_some()) =>
        {
            Ok(Some(carried.bound))
        }
        DerivedTerm::Carried(_) | DerivedTerm::Rigid { .. } | DerivedTerm::Open { .. } => {
            named(name)
        }
    }
}

/// The rigid answer to `question`, a decided name's, which asks no module of a name and so reads no
/// term.
fn decided_rigidly(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    question: &Question<'_>,
) -> Option<Answer> {
    rigid_answer(types, scratch, &NoNames, question)
}

/// The type of the decided term of `question` over `arms`, where it is no name: the one arm where
/// every arm is it, else the arm of the answer `rigid` gives the question.
pub(super) fn decided_arm(
    question: &Question<'_>,
    arms: &[Parametric],
    rigid: &mut dyn FnMut(&Question<'_>) -> Option<Answer>,
) -> Option<Parametric> {
    lone_arm(arms).or_else(|| Some(arms[rigid(question)?.index_in(question) as usize]))
}

/// The one type every arm of a decided term is, where they are one.
pub fn lone_arm(arms: &[Parametric]) -> Option<Parametric> {
    let (first, rest) = arms.split_first()?;
    (rest.iter().all(|arm| arm == first)).then_some(*first)
}

/// The **symbols door** a store names derived names through: each is rendered by its term's
/// spelling, whose words render through the interner the program's refusals render through.
#[derive(Clone, Copy)]
pub struct Spellings<'x> {
    symbols: &'x SymbolInterner,
}

impl<'x> Spellings<'x> {
    pub fn new(symbols: &'x SymbolInterner) -> Self {
        Spellings { symbols }
    }

    /// The interner it spells through.
    pub fn symbols(&self) -> &'x SymbolInterner {
        self.symbols
    }

    /// The derived name of `term`: named by its id and rendered by its spelling, between the
    /// term's ends.
    pub fn named<'a>(
        &self,
        (types, scratch): (&Chain<'_, '_, '_, '_>, BumpAllocator<'_>),
        term: DerivedTerm<'a>,
    ) -> DerivedName<'a> {
        let mut spelled = Spelled::new(scratch);
        term.spell(&mut spelled, (types, self.symbols))
            .expect("a spelling writes to its scratch");
        let (lower, bound) = term.ends(types, scratch);
        let id = term.id();
        // A name whose ends are one type is that type at every binding. Ends that cross hold no
        // type: a binding gives the name no value, as one under which no candidate of a selection
        // runs gives the use none, so it is `Never`.
        let ty = if lower == bound && lower != KType::NEVER {
            lower.into()
        } else if lower == KType::NEVER || is_subtype_of(types, scratch, lower, bound) {
            types.derived(scratch, id, spelled.finished(), lower, bound)
        } else {
            KType::NEVER.into()
        };
        DerivedName { id, term, ty }
    }
}

/// A derived name's spelling as its rule writes it: runs of text, and between them the types it
/// reads, each an operand rendered as any type renders, so a part the term shares is one node.
pub struct Spelled<'x> {
    scratch: BumpAllocator<'x>,
    pieces: BumpVec<'x, SpellingPiece<'x, Parametric>>,
    text: BumpVec<'x, u8>,
}

impl<'x> Spelled<'x> {
    fn new(scratch: BumpAllocator<'x>) -> Self {
        Spelled {
            scratch,
            pieces: BumpVec::new_in(scratch),
            text: BumpVec::new_in(scratch),
        }
    }

    /// Write `ty` as the next operand.
    pub fn operand(&mut self, ty: Parametric) {
        #[cfg(test)]
        SPELLED.with(|spelled| spelled.set(spelled.get() + 1));
        self.close_text();
        self.pieces.push(SpellingPiece::Operand(ty));
    }

    fn close_text(&mut self) {
        if !self.text.is_empty() {
            let text = std::mem::replace(&mut self.text, BumpVec::new_in(self.scratch));
            let text = std::str::from_utf8(text.leak()).expect("written as UTF-8");
            self.pieces.push(SpellingPiece::Text(text));
        }
    }

    fn finished(mut self) -> &'x [SpellingPiece<'x, Parametric>] {
        self.close_text();
        self.pieces.leak()
    }
}

#[cfg(test)]
thread_local! {
    /// `test`-only: how many operands derived names' spellings have written.
    pub static SPELLED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl std::fmt::Write for Spelled<'_> {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        self.text.extend_from_slice(text.as_bytes());
        Ok(())
    }
}

/// A derived name or a path class that one transitive read of the names a type reads followed, by
/// the segment it was read in. A read follows each once: what a term or a class reads is the same
/// wherever the read meets it, and terms share the terms they read, so following one each time it
/// is met costs exponentially in how deeply terms nest.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Visit {
    Derived(Segment, DerivedId),
    Class(Segment, PathClass),
}

/// What one transitive read has followed ([`Visit`]).
pub type Visited<'x> = BumpBackedSet<'x, Visit>;

/// One derived name: its term's id, its term, and the lattice node that names it, which holds the
/// id, its rendering as its name and its closed ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DerivedName<'a> {
    pub id: DerivedId,
    pub term: DerivedTerm<'a>,
    pub ty: Parametric,
}

impl DerivedName<'_> {
    /// The name laid through `lay`.
    pub fn laid<'to>(&self, lay: impl Lays<'to>) -> DerivedName<'to> {
        DerivedName {
            id: self.id,
            term: self.term.laid(lay),
            ty: self.ty,
        }
    }

    /// Hand `each` every type a reader of the name reads: its own, each its term reads, and a
    /// carried term's ends, which a binding is written into and which lead to no name of their own
    /// ([`DerivedTerm::each_type`]).
    pub fn each_type(&self, each: &mut dyn FnMut(DeclaredType<Parametric>)) {
        each(self.ty.into());
        self.term.each_type(each);
        if let DerivedTerm::Carried(carried) = self.term {
            each(carried.lower.into());
            each(carried.bound.into());
        }
    }
}

/// The derived names one walk laid, sorted by id: the table a reader finds a name's term in.
#[derive(Clone, Copy, Default, Debug)]
pub struct Derived<'a> {
    names: &'a [DerivedName<'a>],
}

impl<'a> Derived<'a> {
    /// The table of a walk that laid no name.
    pub const EMPTY: Derived<'static> = Derived { names: &[] };

    /// `names`, a walk's laid names, each of its own id, as a table: sorted by id, laid through
    /// `lay`.
    pub fn sorted<'n, 'x: 'n>(
        lay: impl Lays<'a>,
        scratch: BumpAllocator<'_>,
        names: impl Iterator<Item = &'n DerivedName<'x>>,
    ) -> Self {
        let mut sorted = BumpVec::new_in(scratch);
        sorted.extend(names.copied());
        sorted.sort_unstable_by_key(|name| name.id);
        Derived {
            names: collect(lay, sorted.iter().map(|name| name.laid(lay))),
        }
    }

    /// The name whose id is `id`.
    pub fn get(&self, id: DerivedId) -> Option<&'a DerivedName<'a>> {
        let at = (self.names)
            .binary_search_by_key(&id, |name| name.id)
            .ok()?;
        Some(&self.names[at])
    }

    /// Every name, sorted by id.
    pub fn names(&self) -> &'a [DerivedName<'a>] {
        self.names
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The table laid through `lay`, each name's term laid with it.
    pub fn laid<'to>(&self, lay: impl Lays<'to>) -> Derived<'to> {
        Derived {
            names: collect(lay, self.names.iter().map(|name| name.laid(lay))),
        }
    }

    /// Hand `each` every type the table's names and their terms read.
    pub fn each_type(&self, each: &mut dyn FnMut(DeclaredType<Parametric>)) {
        self.names.iter().for_each(|name| name.each_type(each));
    }
}

#[cfg(test)]
mod tests;
