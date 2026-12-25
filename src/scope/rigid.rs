//! The **rigid answer**: what every binding gives a question, where one does
//! ([design/binding-graph.md](../../design/binding-graph.md)).
//!
//! One rule per question kind, [`rigid_answer`]: the closed door's answer where every type the
//! question judges is closed; else an answer only where no binding within the names' ends changes
//! it. Every door of the walk answers rigidly by it at the load (`elaborate::judge`), and the
//! binding graph answers an instance's positions left open by it (`dispatch::graph::ask`), so the
//! load and an instance read one rule and a stored site question decides alike under either.
//!
//! The helpers read a variable's declared bound, or a head no binding rebuilds as another, never
//! what a binding gives a name.

use crate::memory::{BumpAllocator, BumpBackedMap, BumpVec, bump_table};
use crate::symbols::{BinderSymbol, TypeSymbol, ValueSymbol};
use crate::type_lattice::{
    DeclaredType, DerivedId, Interval, Judged, KType, Parametric, PathClass, Side, TypeHandle,
    TypeNode, Variable, Verdict, bound_above, fits, is_subtype_of, meet, read_through,
    scheme_bound_above, scheme_slots, shape_slots,
};
use crate::values::{Chain, record_type};

use super::derived::{DerivedTerm, Operand, Reading, above, as_declared};
use super::facts::Unknown;
use super::heads::{
    declares_at, judge_signed, parameter_bound, read_at_pins, signature_outside, value_under_pins,
};
use super::question::{Answer, Question, answer, free_variables, never_overlaps, unsatisfiable};
use super::rule::Rule;
use super::runs::solve_read;
use super::signed::Entry;
use super::tree::Identity;
use super::typed::{Resolved, Shaped};

/// `interval`'s one type, where its two ends are one handle: a test that lays no question, so an
/// instance keeps the arm the load took. Its caller owes that its arm for `None` claims no more
/// than its arm for `Some`: it widens (reads the value as inexact), renames (gives the value
/// another name for the same type, as a carried name does), asks by hand (poses the question
/// itself), or refuses the text by a language rule (as `TYPE OF` refuses an inexact operand). A
/// rule whose instances must take the sharper arm asks whether the ends are the same type instead,
/// a question the walk's judgement doors pose.
pub fn spelled_point<T: Copy + Eq>(interval: Interval<T>) -> Option<T> {
    interval.is_exact().then_some(interval.upper)
}

/// What a reader knows of the names a question is written over.
pub trait NameFacts {
    /// The term the derived name `id` names, where the reader holds it.
    fn term(&self, id: DerivedId) -> Option<DerivedTerm<'_>>;

    /// The bound `variable` is declared with, where its own node does not hold it: a `FOR ALL` name's
    /// written over an encloser's names, and the one a signature puts on the head parameter a path
    /// reads. A check may rely on it, though an opaque view's carrier lies outside its own.
    fn bound(&self, variable: Variable) -> Option<Parametric> {
        let _ = variable;
        None
    }

    /// The identity of the module the paths of `class` read their type member off, and the signature
    /// they are read through, where the reader knows both.
    fn path(&self, class: PathClass) -> Option<(Identity, Parametric)> {
        let _ = class;
        None
    }

    /// Where the paths of `class` read their type member off what the module binder `binder` holds,
    /// the signature they are read through: `Some(None)` where they read the module's own.
    fn reads(&self, class: PathClass, binder: Unknown) -> Option<Option<Parametric>> {
        let _ = (class, binder);
        None
    }

    /// The type `variable` is another name of, where the reader knows one: what the module a
    /// `USING` reads declares for a type name its block surfaces.
    fn surfaced(&self, variable: Variable) -> Option<Parametric> {
        let _ = variable;
        None
    }

    /// Whether a call or an `EVAL`'s entry gives `variable` its type, so a check over it waits for
    /// that. Otherwise its bound is all a body may rely on, and a check its bound does not settle
    /// is refused where it is written. A name whose term the reader does not hold waits.
    fn waits(&self, variable: Variable) -> bool {
        let _ = variable;
        true
    }
}

/// The names of a reader that knows nothing of them: no term, and every check over one waits.
pub struct NoNames;

impl NameFacts for NoNames {
    fn term(&self, _: DerivedId) -> Option<DerivedTerm<'_>> {
        None
    }
}

/// The names of a reader that knows their terms alone.
pub struct Terms<'f, 'term>(pub &'f dyn Fn(DerivedId) -> Option<DerivedTerm<'term>>);

impl NameFacts for Terms<'_, '_> {
    fn term(&self, id: DerivedId) -> Option<DerivedTerm<'_>> {
        (self.0)(id)
    }
}

/// The answer every binding gives `question`, where one does: the closed door's over closed types;
/// over names, each kind's rule below, which reads what `names` knows of them. `None` is undecided: a binding decides it.
pub fn rigid_answer(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    question: &Question<'_>,
) -> Option<Answer> {
    if closed(types, question) {
        return answer(types, scratch, question);
    }
    match *question {
        Question::Verdict {
            shape,
            arguments,
            solved,
        } => {
            let read = solve_read(types, scratch, arguments, solved);
            let judged = judge_signed(types, scratch, shape, read);
            rigid_verdict(types, scratch, names, question, judged)
        }
        // A rigid refusal holds at every binding ([`unsatisfiable`]); a fit at the upper end holds
        // within it.
        Question::NeverSatisfies { value, wanted } => {
            if unsatisfiable(types, scratch, value, wanted).is_some() {
                Some(Answer::Never)
            } else if fits(types, scratch, value.upper, wanted) {
                Some(Answer::Satisfiable)
            } else {
                None
            }
        }
        Question::Satisfies { value, wanted } => satisfies(types, scratch, names, value, wanted),
        // *Fits* that holds over names holds at every binding within their ends.
        Question::Fits { a, b } => {
            (a.rebounds.is_empty() && fits(types, scratch, a.ty, b)).then_some(Answer::Bool(true))
        }
        Question::Same { a, b } if a == b => Some(Answer::Bool(true)),
        Question::Same { a, b } => apart(types, scratch, a, b).then_some(Answer::Bool(false)),
        // A name that is a signature at every binding is of the signature kind, whatever its
        // bound: a union of signatures is a proper type.
        Question::Kind { ty } if signature_name(types, names, ty) => {
            Some(Answer::Kind(crate::type_lattice::KKind::Signature))
        }
        Question::Kind { ty } => (!kind_varies(types, ty))
            .then(|| Answer::Kind(bound_above(types, scratch, ty).kind_of(types))),
        Question::Module { ty } => module(types, scratch, names, ty).map(Answer::Bool),
        // The order relates closed types alone; a variable whose declared bound lies under a closed
        // `b` does at every binding.
        Question::Under { a, b } => (types.concrete(b))
            .is_some_and(|b| rigid_within(types, scratch, a, b))
            .then_some(Answer::Bool(true)),
        // A candidate's and an arm's run answer by their own rule, *may* standing for every binding.
        Question::Runs { .. } | Question::Arms { .. } => answer(types, scratch, question),
        Question::Overlaps {
            registered,
            against,
        } => never_overlaps(types, scratch, registered, against).then_some(Answer::Overlaps(None)),
        // A signature is one at every pin, so a field read over it reads a module member.
        Question::Defined {
            rule: Rule::Fielded,
            operands: [DeclaredType::Type(ty)],
        } if matches!(
            types.node(*ty),
            TypeNode::Signature { .. }
                | TypeNode::SignatureApply { .. }
                | TypeNode::SignatureMeet { .. }
        ) =>
        {
            Some(Answer::Bool(true))
        }
        // A head no binding changes says whether a type is a function.
        Question::IsFunction { ty } => match types.node(ty) {
            TypeNode::KFunction { .. } => Some(Answer::Bool(true)),
            TypeNode::Union { .. } => None,
            node if is_variable(&node) => None,
            _ => Some(Answer::Bool(false)),
        },
        Question::Restamp { .. }
        | Question::Outranks { .. }
        | Question::Defined { .. }
        | Question::Declared { .. }
        | Question::Closed { .. } => None,
    }
}

/// Whether every value of the static type `value` satisfies `wanted` at every binding: its upper end
/// fits, or a type written over names that lies above it does ([`above`]). Undecided where that
/// takes the bound of a module's type member ([`Reading::CARRIERS`]), or where a name either reads
/// waits for a call or an entry and some value may satisfy it there. Else refused.
fn satisfies(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    value: Interval,
    wanted: Parametric,
) -> Option<Answer> {
    if holds_read(types, scratch, names, value.upper, wanted, &Reading::RIGID) {
        return Some(Answer::Satisfiable);
    }
    if holds_read(
        types,
        scratch,
        names,
        value.upper,
        wanted,
        &Reading::CARRIERS,
    ) {
        return None;
    }
    let waits = [value.upper, wanted].into_iter().any(|ty| {
        (free_variables(types, scratch, ty.into()).iter()).any(|variable| names.waits(*variable))
    });
    (!waits || unsatisfiable(types, scratch, value, wanted).is_some()).then_some(Answer::Never)
}

/// Whether `value` fits `wanted`, as it is written or read one of the ways `readings`.
fn holds_read(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    value: Parametric,
    wanted: Parametric,
    readings: &[Reading],
) -> bool {
    let holds = |reading| {
        let mut holding = Holding {
            types,
            scratch,
            names,
            reading,
            asked: bump_table(scratch),
        };
        holding.holds(value, wanted)
    };
    holds(None) || (readings.iter()).any(|reading| holds(Some(*reading)))
}

/// Whether `value` fits `wanted` at every binding but an opaque view's.
fn holds_bounded(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    value: Parametric,
    wanted: Parametric,
) -> bool {
    let read = |readings| holds_read(types, scratch, names, value, wanted, readings);
    read(&Reading::RIGID) || read(&Reading::CARRIERS)
}

/// Whether `(head argument)` holds at every binding but an opaque view's, over a head whose static type's upper end is
/// `head` and an argument typed `payload`: `head`, or what it lies under ([`above`]), is a list, a
/// string or code the argument indexes or slices, a dict whose key it is, a function whose
/// parameters it names and fits, or a union whose every member is one of these.
pub fn takes_argument(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    head: Parametric,
    payload: Interval,
) -> bool {
    holds_above(types, scratch, names, head, |head| {
        head_takes(types, scratch, names, head, payload)
    })
}

/// Whether `holds` of `ty`, or of a type `ty` lies under at every binding but an opaque view's
/// ([`above`]).
pub fn holds_above(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    ty: Parametric,
    holds: impl Fn(Parametric) -> bool,
) -> bool {
    holds(ty)
        || (Reading::RIGID.into_iter().chain(Reading::CARRIERS))
            .any(|reading| holds(above(types, scratch, names, ty, reading)))
}

/// [`takes_argument`] of a `head` read as it stands, a name at its bound.
fn head_takes(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    head: Parametric,
    payload: Interval,
) -> bool {
    let holds = |value: Interval, wanted: Parametric| {
        holds_bounded(types, scratch, names, value.upper, wanted)
    };
    // A record a name stands for may name more fields than its bound does.
    let (fields, exactly) = match types.node(payload.upper) {
        TypeNode::Record { fields } => (Some(fields), true),
        _ => match types.node(Parametric::from(bound_above(types, scratch, payload.upper))) {
            TypeNode::Record { fields } => (Some(fields), false),
            _ => (None, true),
        },
    };
    let node = types.node(head);
    match node {
        _ if head == KType::NEVER.into() => true,
        TypeNode::Union { members } => {
            (members.iter()).all(|each| head_takes(types, scratch, names, each, payload))
        }
        TypeNode::Dict { key, .. } => {
            let scalar = types.union_of(scratch, &[KType::STR, KType::NUMBER, KType::BOOL]);
            holds(payload, scalar.into()) && holds(payload, key)
        }
        TypeNode::KFunction { params, .. } => {
            let declares = |field: BinderSymbol| params.get(field.symbol()).is_some();
            exactly
                && fields.is_none_or(|fields| fields.keys().all(declares))
                && holds(payload, record_type(types, scratch, params.iter()))
        }
        _ if is_variable(&node) => {
            let bound = bound_above(types, scratch, head);
            head_takes(types, scratch, names, bound.into(), payload)
        }
        _ => {
            let code = (types.concrete(head))
                .is_some_and(|head| is_subtype_of(types, scratch, head, KType::ANY_CODE));
            let indexed =
                code || head == KType::STR.into() || matches!(node, TypeNode::List { .. });
            let number = Parametric::from(KType::NUMBER);
            let ends = [slice_end("from"), slice_end("to")];
            let named = ends.map(|end| fields.and_then(|fields| fields.get(end.symbol())));
            // A slice of code may name the path of what it slices.
            let path = (fields.filter(|_| code))
                .and_then(|fields| fields.get(slice_end("path").symbol()))
                .is_none_or(|path| holds(Interval::point(path), types.list(number)));
            let slices = ends.map(|end| record_type(types, scratch, [(end, number)].into_iter()));
            indexed
                && path
                && (exactly || named.iter().all(Option::is_some))
                && holds(
                    payload,
                    types.union_of(scratch, &[number, slices[0], slices[1]]),
                )
                && (named.iter().flatten()).all(|end| holds(Interval::point(*end), number))
        }
    }
}

/// The field a slice's argument names an end of the slice, or its path, by.
fn slice_end(name: &str) -> BinderSymbol {
    BinderSymbol::Value(ValueSymbol::classify(name).expect("a value name"))
}

/// One pass of [`satisfies`]: whether a type fits a wanted one at every binding, what it lies under
/// read as `reading` reads, or as written for `None`. Each pair is asked once, so modules sharing
/// their parts cost no more than the parts.
struct Holding<'c, 'run, 'p, 'reg, 'lay, 'x> {
    types: &'c Chain<'run, 'p, 'reg, 'lay>,
    scratch: BumpAllocator<'x>,
    names: &'c dyn NameFacts,
    reading: Option<Reading>,
    asked: BumpBackedMap<'x, (Parametric, Parametric), bool>,
}

/// Whether `value` is a variant of the union `wanted`, both of one declaration over names: a
/// variant lies under its union at every binding.
fn variant_of(
    types: &Chain<'_, '_, '_, '_>,
    names: &dyn NameFacts,
    value: Parametric,
    wanted: Parametric,
) -> bool {
    if super::derived::variant_read(types, names, value) == Some(wanted) {
        return true;
    }
    let nominal = |ty: Parametric| match types.node(ty) {
        TypeNode::Derived { term, .. } => match names.term(term)? {
            DerivedTerm::Nominal {
                group,
                operands,
                output,
            } => Some((group, operands, output)),
            _ => None,
        },
        _ => None,
    };
    let (Some((group, operands, member)), Some((declared, over, union))) =
        (nominal(value), nominal(wanted))
    else {
        return false;
    };
    let same = (group, operands) == (declared, over);
    same && match (group.handed(member), group.handed(union)) {
        (Some(super::Handed::Member(index)), Some(super::Handed::Binder(binder))) => {
            (group.binders.iter())
                .any(|(name, variants)| *name == binder && variants.contains(&index))
        }
        _ => false,
    }
}

impl Holding<'_, '_, '_, '_, '_, '_> {
    fn holds(&mut self, value: Parametric, wanted: Parametric) -> bool {
        if let Some(held) = self.asked.get(&(value, wanted)) {
            return *held;
        }
        let upper = match self.reading {
            Some(reading) => above(self.types, self.scratch, self.names, value, reading),
            None => value,
        };
        // A type fits itself and what is written over it, though what it lies under may not.
        let held = self.known_alike(value, wanted)
            || fits(self.types, self.scratch, value, wanted)
            || (upper != value && fits(self.types, self.scratch, upper, wanted))
            || applied_under(self.types, upper, wanted)
            || variant_of(self.types, self.names, upper, wanted)
            || at_its_carrier(self.types, self.scratch, self.names, upper, wanted)
            || self.under_parts(upper, wanted)
            || self.signed_under(upper, wanted);
        self.asked.insert((value, wanted), held);
        held
    }

    /// Whether `value` or `wanted` is another name of a type the load knows — one a `USING` block
    /// surfaces ([`NameFacts::surfaced`]), or one read off a declaration ([`as_declared`]) — and
    /// `value` fits `wanted` with that name read as the type it is.
    fn known_alike(&mut self, value: Parametric, wanted: Parametric) -> bool {
        let (types, names) = (self.types, self.names);
        let known = |ty: Parametric| match types.node(ty) {
            TypeNode::Lexical { .. } => (free_variables(types, self.scratch, ty.into()).first())
                .and_then(|variable| names.surfaced(*variable)),
            _ => as_declared(types, names, ty),
        };
        match (known(value), known(wanted)) {
            (None, None) => false,
            (held, asked) => {
                let (held, asked) = (held.unwrap_or(value), asked.unwrap_or(wanted));
                (held, asked) != (value, wanted) && self.holds(held, asked)
            }
        }
    }

    /// Whether `value` fits `wanted` part by part: a list, a dict or a record whose parts fit the
    /// wanted ones, or a value under each part of a meet, by the order or as a module does.
    fn under_parts(&mut self, value: Parametric, wanted: Parametric) -> bool {
        let types = self.types;
        match (types.node(value), types.node(wanted)) {
            (TypeNode::List { element }, TypeNode::List { element: within }) => {
                self.holds(element, within)
            }
            (
                TypeNode::Dict { key, value },
                TypeNode::Dict {
                    key: keys,
                    value: values,
                },
            ) => self.holds(key, keys) && self.holds(value, values),
            (TypeNode::Record { fields }, TypeNode::Record { fields: within }) => (within.iter())
                .all(|(name, within)| {
                    (fields.get(name.symbol())).is_some_and(|field| self.holds(field, within))
                }),
            (_, TypeNode::Derived { term, .. }) => {
                let Some(DerivedTerm::Output {
                    rule: Rule::Meet,
                    operands: [DeclaredType::Type(a), DeclaredType::Type(b)],
                    ..
                }) = self.names.term(term)
                else {
                    return false;
                };
                [*a, *b].into_iter().all(|part| {
                    // Under both parts by the order is under their meet.
                    let ordered = value == part
                        || (types.concrete(part)).is_some_and(|part| {
                            is_subtype_of(
                                types,
                                self.scratch,
                                bound_above(types, self.scratch, value),
                                part,
                            )
                        });
                    if ordered {
                        return true;
                    }
                    let bound = bound_above(types, self.scratch, part);
                    is_subtype_of(types, self.scratch, bound, KType::EMPTY_SIGNATURE)
                        && self.holds(value, part)
                })
            }
            _ => false,
        }
    }

    /// Whether `value`, a module's own signature written over names ([`DerivedTerm::Signature`]), an
    /// application of a signature, or a union of types under `wanted`, fits the signature `wanted`: a type for each head parameter
    /// `wanted` leaves unpinned, under which the module holds each member `wanted` declares.
    fn signed_under(&mut self, value: Parametric, wanted: Parametric) -> bool {
        let (types, scratch, names) = (self.types, self.scratch, self.names);
        let held = match types.node(value) {
            TypeNode::Union { members } => {
                return (members.iter()).all(|each| self.holds(each, wanted));
            }
            TypeNode::SignatureMeet { members }
                if !matches!(types.node(wanted), TypeNode::SignatureMeet { .. }) =>
            {
                return (members.iter()).any(|each| self.holds(each, wanted));
            }
            TypeNode::SignatureApply { signature, pins } => {
                let TypeNode::Signature { schema, .. } = types.node(signature) else {
                    return false;
                };
                let whole = (schema.parameters.iter())
                    .all(|(label, _)| pins.get(BinderSymbol::Type(*label).symbol()).is_some());
                if !whole || !schema.keyworded.is_empty() || !schema.operators.is_empty() {
                    return false;
                }
                Members::Applied(value)
            }
            TypeNode::Derived { term, .. } => match names.term(term) {
                Some(DerivedTerm::Signature { signed, operands }) if !signed.declared => {
                    Members::Own(signed, operands)
                }
                _ => return false,
            },
            _ => return false,
        };
        let (signature, pinned) = match types.node(wanted) {
            TypeNode::SignatureMeet { members } => {
                return (members.iter()).all(|each| self.holds(value, each));
            }
            TypeNode::SignatureApply { signature, pins } => (signature, Some(pins)),
            _ => match types.concrete(wanted) {
                Some(signature) => (signature, None),
                None => return false,
            },
        };
        let TypeNode::Signature { schema, .. } = types.node(signature) else {
            return false;
        };
        let own = held;
        let held = |name| own.member(types, scratch, name);
        let mut pins = BumpVec::with_capacity_in(schema.parameters.len(), scratch);
        for (label, parameter) in schema.parameters.iter() {
            let name = BinderSymbol::Type(*label);
            if let Some(pin) = pinned.and_then(|pins| pins.get(name.symbol())) {
                pins.push((name, pin));
                continue;
            }
            // The least type the slots declared at the parameter itself fix it at.
            let mut at = BumpVec::new_in(scratch);
            for (slot, read) in schema.value_slots.iter() {
                if *read == DeclaredType::Type(*parameter) {
                    match held(BinderSymbol::Value(*slot)) {
                        Some(ty) => at.push(ty),
                        None => return false,
                    }
                }
            }
            let solved = match held(name) {
                Some(manifest) => manifest,
                None if at.is_empty() => return false,
                None => types.union_of(scratch, &at),
            };
            let bound = parameter_bound(types, signature, *label);
            if !bound.is_some_and(|bound| self.holds(solved, bound.into())) {
                return false;
            }
            pins.push((name, solved));
        }
        let under = |ty| match ty {
            DeclaredType::Type(ty) => read_at_pins(types, scratch, ty, &pins),
            DeclaredType::Scheme(_) => None,
        };
        for (name, declared) in schema.manifest_members.iter() {
            if held(BinderSymbol::Type(*name)) != read_at_pins(types, scratch, *declared, &pins) {
                return false;
            }
        }
        for (name, declared) in schema.value_slots.iter() {
            let (Some(own), Some(declared)) = (held(BinderSymbol::Value(*name)), under(*declared))
            else {
                return false;
            };
            if !self.holds(own, declared) {
                return false;
            }
        }
        for declared in schema.keyworded {
            let Some(declared) = under(*declared) else {
                return false;
            };
            let Members::Own(signed, operands) = own else {
                return false;
            };
            if !(signed.keyworded(operands))
                .any(|own| own.as_type().is_some_and(|own| self.holds(own, declared)))
            {
                return false;
            }
        }
        (schema.operators.iter()).all(|group| {
            matches!(own, Members::Own(signed, _)
                if signed.entries.contains(&Entry::Group(group.members, group.mode)))
        })
    }
}

/// Where [`Holding::signed_under`] reads the members a module holds.
#[derive(Clone, Copy)]
enum Members<'held> {
    /// Its own signature, written over names.
    Own(
        &'held super::signed::Signed<'held>,
        &'held [DeclaredType<Parametric>],
    ),
    /// A signature applied at a type for each head parameter, which it lies under.
    Applied(Parametric),
}

impl Members<'_> {
    /// The type the module holds its member `name` at, a type member's the type itself.
    fn member(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        name: BinderSymbol,
    ) -> Option<Parametric> {
        match (*self, name) {
            (Members::Own(signed, operands), _) => signed.member(operands, name)?.as_type(),
            (Members::Applied(applied), BinderSymbol::Value(name)) => {
                value_under_pins(types, scratch, applied, name)
            }
            (Members::Applied(applied), _) => match types.node(applied) {
                TypeNode::SignatureApply { pins, .. } => pins.get(name.symbol()),
                _ => None,
            },
        }
    }
}

/// Whether `value` is a signature that lies under `wanted` whatever its pins are bound to: an
/// application lies under its own signature, and under that signature applied at some of its pins.
fn applied_under(types: &Chain<'_, '_, '_, '_>, value: Parametric, wanted: Parametric) -> bool {
    if value == wanted {
        return true;
    }
    match (types.node(value), types.node(wanted)) {
        (TypeNode::Union { members }, _) => members
            .iter()
            .all(|each| applied_under(types, each, wanted)),
        (_, TypeNode::SignatureMeet { members }) => {
            members.iter().all(|each| applied_under(types, value, each))
        }
        (_, TypeNode::Union { members }) => {
            members.iter().any(|each| applied_under(types, value, each))
        }
        (TypeNode::SignatureMeet { members }, _) => members
            .iter()
            .any(|each| applied_under(types, each, wanted)),
        (TypeNode::SignatureApply { signature, .. }, TypeNode::Signature { .. }) => {
            wanted == signature.into()
        }
        (
            TypeNode::SignatureApply {
                signature,
                pins: arguments,
            },
            TypeNode::SignatureApply {
                signature: asked,
                pins,
            },
        ) => {
            signature == asked
                && (pins.iter()).all(|(name, pin)| arguments.get(name.symbol()) == Some(pin))
        }
        _ => false,
    }
}

/// Whether `value` is a member read off a module at a name, and `wanted` that same module's type
/// member the signature declares it at: `m.zero` at `m.Carrier`.
fn at_its_carrier(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    value: Parametric,
    wanted: Parametric,
) -> bool {
    let term = |ty| match types.node(ty) {
        TypeNode::Derived { term, .. } => names.term(term),
        _ => None,
    };
    if part_path(types, names, value, wanted) {
        return true;
    }
    let value = match term(value) {
        // A read that is refused where its module lacks the member is that member's.
        Some(read @ DerivedTerm::Decided { .. }) => {
            (read.above(types, scratch, Operand::First)).and_then(&term)
        }
        read => read,
    };
    let Some(DerivedTerm::Output {
        rule: Rule::SignatureValue(name) | Rule::MemberInstance { name, .. },
        operands: [DeclaredType::Type(module), ..],
        ..
    }) = value
    else {
        return false;
    };
    if let TypeNode::Path {
        class, name: label, ..
    } = types.node(wanted)
    {
        let Some(DerivedTerm::Carried(carried)) = term(*module) else {
            return false;
        };
        return match names.reads(class, carried.binder()) {
            Some(Some(through)) => declares_at(types, through, name, label),
            Some(None) => holds_above(types, scratch, names, carried.ends().upper, |bound| {
                holds_its_pin(types, bound, name, label)
            }),
            None => false,
        };
    }
    let Some(DerivedTerm::Output {
        rule: Rule::PathThrough(label),
        operands: [DeclaredType::Type(root), DeclaredType::Type(through)],
        ..
    }) = term(wanted)
    else {
        return false;
    };
    module == root && declares_at(types, *through, name, label)
}

/// Whether every module under `bound` holds its value member `name` at its own type member `label`:
/// a signature declaring `name` at its head parameter `label`, an application of one, or a union of
/// those. The order puts only that signature's applications under either, and the one a module
/// carries pins `label` at the type its `name` was fitted at.
fn holds_its_pin(
    types: &Chain<'_, '_, '_, '_>,
    bound: Parametric,
    name: ValueSymbol,
    label: TypeSymbol,
) -> bool {
    match types.node(bound) {
        TypeNode::Union { members } => {
            (members.iter()).all(|each| holds_its_pin(types, each, name, label))
        }
        TypeNode::Signature { .. } | TypeNode::SignatureApply { .. } => {
            declares_at(types, bound, name, label)
        }
        _ => false,
    }
}

/// Whether `value` is a module's type member read through one part of a meet, and `wanted` the same
/// member read through the whole. A module held at a meet carries each part at the least type it
/// fits that part at, and the meet at the join of those.
fn part_path(
    types: &Chain<'_, '_, '_, '_>,
    names: &dyn NameFacts,
    value: Parametric,
    wanted: Parametric,
) -> bool {
    let path = |ty| match types.node(ty) {
        TypeNode::Path { class, name, .. } => Some((name, names.path(class)?)),
        _ => None,
    };
    let (Some((read, (module, part))), Some((label, (at, whole)))) = (path(value), path(wanted))
    else {
        return false;
    };
    let TypeNode::SignatureMeet { members } = types.node(whole) else {
        return false;
    };
    read == label && module == at && members.iter().any(|each| each == part)
}

/// [`rigid_answer`] of the verdict question `question`, for a door that judged it already: `judged`
/// is its [`judge_signed`] judgement, *always* and *never* holding at every binding within the
/// arguments' ends, and *maybe* the answer over closed types alone. Past that, *always* over what
/// the arguments lie under ([`above`]) holds at every binding too.
pub fn rigid_verdict(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    question: &Question<'_>,
    judged: Judged<'_>,
) -> Option<Answer> {
    let Question::Verdict { shape, .. } = *question else {
        unreachable!("a verdict door asks a verdict question");
    };
    if judged.verdict == Verdict::Never
        || solved_always(types, scratch, names, shape, &judged, &Reading::RIGID)
    {
        return Some(Answer::Verdict(judged.verdict));
    }
    if closed(types, question) {
        return shape
            .rebounds
            .is_empty()
            .then_some(Answer::Verdict(judged.verdict));
    }
    always_read(types, scratch, names, question, &Reading::RIGID)
        .then_some(Answer::Verdict(Verdict::Always))
}

/// Whether the verdict question `question` is *always* at every binding but an opaque view's, which
/// is asked it again: over what its arguments lie under with a module's type members read by their
/// bounds.
pub fn verdict_bounded(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    question: &Question<'_>,
) -> bool {
    !closed(types, question) && always_read(types, scratch, names, question, &Reading::CARRIERS)
}

/// Whether `judged` is *always*. Bounds written over names are judged at their upper ends, so it
/// holds only where what the solve gives each such variable lies under its bound as written, read
/// one of the ways `readings`.
fn solved_always(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    shape: Shaped<'_>,
    judged: &Judged<'_>,
    readings: &[Reading],
) -> bool {
    judged.verdict == Verdict::Always
        && (shape.rebounds.0.iter()).all(|(at, bound)| {
            (judged.solve.intervals())
                .and_then(|solved| solved.get(usize::from(*at)))
                .is_some_and(|solved| {
                    holds_read(types, scratch, names, solved.upper, *bound, readings)
                })
        })
}

/// Whether the verdict question `question` is *always* over what its arguments lie under, each read
/// one of the ways `readings`.
fn always_read(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    question: &Question<'_>,
    readings: &[Reading],
) -> bool {
    let Question::Verdict {
        shape, arguments, ..
    } = *question
    else {
        unreachable!("a verdict door asks a verdict question");
    };
    let always = |read: &[Interval]| {
        *read != *arguments && {
            let judged = judge_signed(types, scratch, shape, read);
            solved_always(types, scratch, names, shape, &judged, readings)
        }
    };
    let alone = solves_alone(types, scratch, shape, arguments.len());
    let slots = (arguments, alone);
    if always(at_their_slots(
        types, scratch, names, shape, slots, readings,
    )) {
        return true;
    }
    for reading in readings {
        for heads in [Heads::AsRead, Heads::Unpinned, Heads::Own] {
            let read = arguments.iter().enumerate().map(|(position, argument)| {
                let upper = above(types, scratch, names, argument.upper, *reading);
                let lower = argument.lower;
                match heads {
                    Heads::AsRead => Interval { lower, upper },
                    Heads::Unpinned => Interval {
                        lower,
                        upper: unpinned(types, scratch, upper),
                    },
                    // The module fits its signature at the pins it holds, so it fits what that does.
                    Heads::Own => match pinned_at_its_own(types, scratch, position, upper) {
                        own if own != upper => Interval::point(own),
                        _ if alone[position] => {
                            Interval::point(bound_above_name(types, upper).unwrap_or(upper))
                        }
                        _ => Interval { lower, upper },
                    },
                }
            });
            if always(scratch.alloc_slice_fill_iter(read)) {
                return true;
            }
        }
    }
    false
}

/// `arguments`, each read at what its slot of `shape` shows it lies under at every binding: the
/// slot itself, where that names no variable of the shape's group, the bound of the variable the
/// slot is, where no other slot names it (`alone`), or the signature the slot applies, each head
/// parameter pinned at a name of the argument's own ([`pinned_at_its_own`]). Any other is as it is.
fn at_their_slots<'x>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    names: &dyn NameFacts,
    shape: Shaped<'_>,
    (arguments, alone): (&[Interval], &[bool]),
    readings: &[Reading],
) -> &'x [Interval] {
    let mut read = BumpVec::with_capacity_in(arguments.len(), scratch);
    read.extend_from_slice(arguments);
    let mut place = |position: usize, slot: Parametric| {
        let mut solved = false;
        read_through(types, scratch, slot, Side::Above, &mut |variable| {
            solved |= matches!(variable, Variable::Quantified { .. });
            None
        });
        let wanted = match types.node(slot) {
            _ if !solved => slot,
            TypeNode::SignatureApply { signature, .. } => signature.into(),
            TypeNode::Quantified { bound, .. } if alone.get(position) == Some(&true) => {
                bound.into()
            }
            _ => return,
        };
        let Some(argument) = arguments.get(position) else {
            return;
        };
        // A closed argument is judged as it stands.
        let open = types.concrete(argument.upper).is_none() || types.concrete(slot).is_none();
        if open && holds_read(types, scratch, names, argument.upper, wanted, readings) {
            read[position] = Interval::point(pinned_at_its_own(types, scratch, position, wanted));
        }
    };
    match shape.ty {
        DeclaredType::Type(ty) => {
            (shape_slots(ty, types).enumerate()).for_each(|(at, slot)| place(at, slot));
        }
        DeclaredType::Scheme(scheme) => {
            (scheme_slots(scheme, types).enumerate()).for_each(|(at, slot)| place(at, slot));
        }
    }
    read.leak()
}

/// For each of the `count` slots of `shape`, whether no other slot names a variable it does. What
/// such a slot takes at the type an argument lies under, it takes at the argument too: one solution
/// of its variables serves both. Two slots sharing a variable are solved class by class, so what
/// two bounds agree on, two types under them may not.
fn solves_alone<'x>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    shape: Shaped<'_>,
    count: usize,
) -> &'x [bool] {
    let DeclaredType::Scheme(scheme) = shape.ty else {
        return scratch.alloc_slice_fill_copy(count, true);
    };
    let mut named = BumpVec::new_in(scratch);
    for slot in scheme_slots(scheme, types) {
        let mut names = BumpVec::new_in(scratch);
        read_through(types, scratch, slot, Side::Above, &mut |variable| {
            if let Variable::Quantified { index, .. } = variable {
                names.push(index);
            }
            None
        });
        named.push(names);
    }
    let alone = |at: usize| {
        shape.rebounds.is_empty()
            && named.get(at).is_some_and(|own| {
                (named.iter().enumerate())
                    .all(|(other, names)| other == at || !names.iter().any(|it| own.contains(it)))
            })
    };
    scratch.alloc_slice_fill_with(count, alone)
}

/// The bound of `ty`, where it is a `FOR ALL` name.
fn bound_above_name(types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> Option<Parametric> {
    match types.node(ty) {
        TypeNode::Lexical { bound, .. } => Some(bound.into()),
        _ => None,
    }
}

/// How a verdict reads the head parameters of an argument's signature.
#[derive(Clone, Copy)]
enum Heads {
    /// At the pins its type writes.
    AsRead,
    /// At none ([`unpinned`]).
    Unpinned,
    /// Each unpinned one at the type its module holds there ([`pinned_at_its_own`]).
    Own,
}

/// `ty`, the type argument `position` lies under, with each head parameter it leaves unpinned
/// pinned at a name of its own: every module under it holds some type there, which the name stands
/// for, related to no other argument's.
fn pinned_at_its_own(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    position: usize,
    ty: Parametric,
) -> Parametric {
    let (signature, pinned) = match types.node(ty) {
        TypeNode::SignatureMeet { members } => {
            let read = scratch.alloc_slice_fill_iter(
                (members.iter()).map(|each| pinned_at_its_own(types, scratch, position, each)),
            );
            return types.signature_meet(scratch, read);
        }
        // A name's module lies under the name's bound; one bounded by no signature is no module.
        TypeNode::Lexical { bound, .. } => {
            let own = pinned_at_its_own(types, scratch, position, bound.into());
            return if own == bound.into() { ty } else { own };
        }
        TypeNode::SignatureApply { signature, pins } => (signature, Some(pins)),
        TypeNode::Signature { .. } => match types.concrete(ty) {
            Some(signature) => (signature, None),
            None => return ty,
        },
        _ => return ty,
    };
    let TypeNode::Signature { schema, .. } = types.node(signature) else {
        return ty;
    };
    let mut pins = BumpVec::with_capacity_in(schema.parameters.len(), scratch);
    for (label, _) in schema.parameters.iter() {
        let name = BinderSymbol::Type(*label);
        let pin = (pinned.and_then(|pins| pins.get(name.symbol()))).unwrap_or_else(|| {
            let class = Resolved::argument_class(position, signature, *label);
            types.path_variable(class, *label, KType::ANY)
        });
        pins.push((name, pin));
    }
    types.signature_apply(scratch, signature, &pins)
}

/// `ty` with each application of a signature over names, itself or a member of a union, read as the
/// signature it applies, which it lies under.
fn unpinned(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> Parametric {
    match types.node(ty) {
        TypeNode::SignatureApply { signature, .. } if types.concrete(ty).is_none() => {
            signature.into()
        }
        TypeNode::Union { members } if types.concrete(ty).is_none() => {
            let read = scratch.alloc_slice_fill_iter(
                (members.iter()).map(|member| unpinned(types, scratch, member)),
            );
            types.union_of(scratch, read)
        }
        _ => ty,
    }
}

/// Whether every type `question` judges is closed.
fn closed(types: &Chain<'_, '_, '_, '_>, question: &Question<'_>) -> bool {
    let mut closed = true;
    question.each_type(&mut |ty| closed &= types.concrete_declared(ty).is_some());
    closed
}

/// Whether `value`'s lower end lies outside `bound` at every binding: its lower end read below its
/// variables lies outside `bound` read above its own
/// ([`lower_end_outside`](crate::type_lattice::lower_end_outside)), or, under a closed bound,
/// by the names a signature declares, which it declares at every pin though the lattice reads it
/// below as `Never` ([`signature_outside`]).
pub fn lower_end_outside_signed(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    value: Interval,
    bound: DeclaredType<Parametric>,
) -> bool {
    let above = match bound {
        DeclaredType::Type(bound) => {
            DeclaredType::Type(Parametric::from(bound_above(types, scratch, bound)))
        }
        DeclaredType::Scheme(scheme) => {
            DeclaredType::Scheme(scheme_bound_above(types, scratch, scheme))
        }
    };
    crate::type_lattice::lower_end_outside(types, scratch, value, above)
        || (bound.as_type().and_then(|bound| types.concrete(bound)))
            .is_some_and(|asked| signature_outside(types, value.lower, asked))
}

/// Whether no binding makes `a` and `b` one type: two closed types that differ, a type that holds
/// a variable against a closed type it is at no binding ([`never_the`]), or two heads no binding
/// rebuilds that differ. A scheme is judged apart from nothing.
pub fn apart(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    a: DeclaredType<Parametric>,
    b: DeclaredType<Parametric>,
) -> bool {
    let (DeclaredType::Type(a), DeclaredType::Type(b)) = (a, b) else {
        return false;
    };
    match (types.concrete(a), types.concrete(b)) {
        (Some(a), Some(b)) => a != b,
        (None, Some(closed)) => never_the(types, scratch, a, closed),
        (Some(closed), None) => never_the(types, scratch, b, closed),
        (None, None) => matches!(
            (stable_head(&types.node(a)), stable_head(&types.node(b))),
            (Some(a), Some(b)) if a != b
        ),
    }
}

/// Whether no binding makes `open`, which holds a variable, the closed type `closed`. `Never` where
/// `open` is `Never` at no binding; a type outside the bound above every binding of `open`; a
/// union, which lies above each member at every binding, where a closed member lies outside
/// `closed`; a head no binding rebuilds, where `closed`'s head differs.
fn never_the(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    open: Parametric,
    closed: KType,
) -> bool {
    if closed == KType::NEVER {
        return !may_be_never(types, DeclaredType::Type(open));
    }
    if !is_subtype_of(types, scratch, closed, bound_above(types, scratch, open)) {
        return true;
    }
    match types.node(open) {
        TypeNode::Union { members } => members.iter().any(|member| {
            (types.concrete(member))
                .is_some_and(|member| !is_subtype_of(types, scratch, member, closed))
        }),
        node => {
            stable_head(&node).is_some_and(|head| stable_head(&types.node(closed)) != Some(head))
        }
    }
}

/// The head of `node` where a binding writes into it but never rebuilds it as another head: a
/// list, a dict, a record or a function type.
fn stable_head<H: TypeHandle>(node: &TypeNode<'_, H>) -> Option<u8> {
    match node {
        TypeNode::List { .. } => Some(0),
        TypeNode::Dict { .. } => Some(1),
        TypeNode::Record { .. } => Some(2),
        TypeNode::KFunction { .. } => Some(3),
        _ => None,
    }
}

/// Whether `ty`, which holds a variable, is a module at every binding or at none. A bare variable
/// is one where its term names a signature ([`signature_name`]), and none where its bound meets no
/// signature; a signature or its application is one; a union or a signature meet may come out one
/// or not; any other head is none.
fn module(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    ty: Parametric,
) -> Option<bool> {
    if bare_variable(types, DeclaredType::Type(ty)) {
        if signature_name(types, names, ty) {
            return Some(true);
        }
        return variable_outside(types, scratch, ty, KType::EMPTY_SIGNATURE).then_some(false);
    }
    match types.node(ty) {
        TypeNode::Signature { .. } | TypeNode::SignatureApply { .. } => Some(true),
        TypeNode::Union { .. } | TypeNode::SignatureMeet { .. } => None,
        _ => Some(false),
    }
}

/// Whether `ty` is a derived name that is a signature at every binding, read off its term in
/// `names`: a view's name ([`Rule::View`]), the type a `:Module` binder carries
/// ([`DerivedTerm::Carried`]), or a signature written over names ([`DerivedTerm::Signature`]).
pub fn signature_name(
    types: &Chain<'_, '_, '_, '_>,
    names: &dyn NameFacts,
    ty: Parametric,
) -> bool {
    let TypeNode::Derived { term, .. } = types.node(ty) else {
        return false;
    };
    matches!(
        names.term(term),
        Some(
            DerivedTerm::Output {
                rule: Rule::View,
                ..
            } | DerivedTerm::Signature { .. }
        )
    ) || names.term(term).is_some_and(|term| term.carries_a_module())
}

/// Whether `end` is a lexical variable, a derived name or a projection whose declared bound lies
/// under `ceiling` in the order: every binding lies under the bound, so it lies under `ceiling`.
pub fn rigid_within(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    end: Parametric,
    ceiling: KType,
) -> bool {
    match types.node(end) {
        TypeNode::Lexical { bound, .. }
        | TypeNode::Derived { bound, .. }
        | TypeNode::Projection { bound, .. } => is_subtype_of(types, scratch, bound, ceiling),
        _ => false,
    }
}

/// Whether `ty` is a variable whose declared bound meets `other` at `Never` alone, so that no
/// binding of it lies under `other`: a binding lies under the bound, or is a view's carrier, which
/// lies under nothing but `Any` and a union holding it.
pub fn variable_outside(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
    other: KType,
) -> bool {
    (types.node(ty).rigid_bound())
        .is_some_and(|bound| meet(types, scratch, bound, other) == KType::NEVER)
}

/// Whether some binding makes `ty` `Never`: a variable may be bound to it, and a union is it where
/// every member is; any other head is never `Never`.
pub fn may_be_never(types: &Chain<'_, '_, '_, '_>, ty: DeclaredType<Parametric>) -> bool {
    let DeclaredType::Type(ty) = ty else {
        return false;
    };
    if let Some(closed) = types.concrete(ty) {
        return closed == KType::NEVER;
    }
    match types.node(ty) {
        TypeNode::Union { members } => members
            .iter()
            .all(|member| may_be_never(types, DeclaredType::Type(member))),
        node => is_variable(&node),
    }
}

/// Whether a binding decides the kind of `ty`: a variable, or a union holding one.
pub fn kind_varies(types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> bool {
    bare_variable(types, DeclaredType::Type(ty))
        || (matches!(types.node(ty), TypeNode::Union { .. }) && types.concrete(ty).is_none())
}

/// Whether `ty` is a variable itself, not a type built over one.
pub fn bare_variable(types: &Chain<'_, '_, '_, '_>, ty: DeclaredType<Parametric>) -> bool {
    match ty {
        DeclaredType::Type(ty) => types.concrete(ty).is_none() && is_variable(&types.node(ty)),
        DeclaredType::Scheme(_) => false,
    }
}

/// Whether `node` is a variable's own node.
pub fn is_variable<H: TypeHandle>(node: &TypeNode<'_, H>) -> bool {
    matches!(
        node,
        TypeNode::Quantified { .. }
            | TypeNode::Lexical { .. }
            | TypeNode::Path { .. }
            | TypeNode::Derived { .. }
            | TypeNode::Parameter { .. }
            | TypeNode::Projection { .. }
    )
}
