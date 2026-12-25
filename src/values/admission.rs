//! Slot admission: whether a type slot takes a value, a raw AST part, or a working part — the type
//! dispatch reads off a raw part — the one rule a construction is checked by, the one rule
//! a member sealed behind an opaque view's barrier is checked by, and the one rule each container
//! kind's memo is derived by.
//!
//! A value is checked by the one lattice relation over its memoized type, never by walking its
//! contents. A raw part is checked by shape, since an unevaluated literal has no value yet;
//! [`admits_part`] is also the one rule the shape builder's static check admits a written part by.
//!
//! A value sealed behind an opaque view is read through nowhere outside the view: its carrier lies
//! under `Any` alone, so only a slot naming the carrier takes it, and only the view's own functions,
//! behind their barriers, see the payload.

use crate::memory::{Bump, BumpAllocator, BumpBackedSet, BumpVec, bump_set};
use crate::parse::{ExpressionPart, KLiteral, ListItem, template_fields};
use crate::symbols::BinderSymbol;
use crate::type_lattice::{
    Collector, DeclaredType, KKind, KType, NodeSchema, Parametric, TypeHandle, TypeNode, Variance,
    admits_with, satisfied_by, substitute_quantified,
};

use super::fill::filled_union;
use super::{Chain, Knotted, Value, WorkingPart};

/// Whether `slot` takes `value`: *fits* over the value's memoized type — a quantified callable's
/// scheme fitting a function slot through an instance.
pub fn satisfies<X: Knotted>(
    slot: KType,
    value: &Value<'_, X>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> bool {
    satisfied_by(types, scratch, slot, value.ktype())
}

/// What a construction `(Head payload)` refuses, its payload typed as the construction was asked
/// over: a value's concrete type, or a static type at the load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstructionRefused<T = KType> {
    /// The head names nothing a construction builds: no newtype, no family with a representation.
    /// An application of a family is no head either.
    NotConstructible(KType),
    /// The payload's type does not satisfy the newtype's representation.
    Misfit {
        identity: KType,
        representation: KType,
        payload: T,
    },
    /// The payload's type cannot be solved against the family's representation: a structural
    /// mismatch, or contributions to one parameter joining outside its bound.
    Unsolved { family: KType, payload: T },
}

/// The identity a construction whose head denotes `head` produces over a payload of type `payload`.
/// Every construction is checked here — an ordinary one through
/// [`Tagged::construct`](super::Tagged::construct), a knot's tagged node by the tie over its derived
/// payload type.
///
/// A newtype gives `head` itself, when `payload` satisfies its representation. A family with a
/// representation gives its application at the least arguments `payload` solves the representation
/// to, a parameter the payload does not reach taking `Never`: `Boxed` over a number gives
/// `:(Boxed {Type = Number})`.
///
/// Over a concrete payload the identity is concrete, and over a static type — which may hold a
/// lexical variable — it may hold one too.
pub fn construction<T: TypeHandle + From<KType> + Into<DeclaredType<Parametric>>>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    head: KType,
    payload: T,
) -> Result<T, ConstructionRefused<T>> {
    match types.member_schema(head) {
        Some(NodeSchema::NewType(representation)) => {
            if satisfied_by(types, scratch, representation, payload) {
                Ok(head.into())
            } else {
                Err(ConstructionRefused::Misfit {
                    identity: head,
                    representation,
                    payload,
                })
            }
        }
        Some(NodeSchema::TypeConstructor {
            representation: Some(representation),
            param_names,
        }) => {
            // What the payload solves the parameters to is a `T`, as the payload is.
            let mut collector = Collector::<T>::least(types, scratch, param_names.len());
            let solved = admits_with(
                types,
                scratch,
                representation,
                payload,
                Variance::Co,
                &mut collector,
            )
            .ok()
            .and_then(|()| collector.solve(types).ok())
            .ok_or(ConstructionRefused::Unsolved {
                family: head,
                payload,
            })?;
            let mut arguments = BumpVec::with_capacity_in(param_names.len(), scratch);
            arguments.extend(
                param_names
                    .iter()
                    .zip(solved.iter())
                    .map(|(name, ktype)| (BinderSymbol::Type(*name), *ktype)),
            );
            Ok(types.constructor_apply(scratch, head, &arguments))
        }
        _ => Err(ConstructionRefused::NotConstructible(head)),
    }
}

/// The type a tagged value's payload is read at: its identity's representation — a newtype's, a
/// family application's with its arguments substituted, a bare family's with each parameter at
/// `Any`. `None` for an identity with none: an opaque view's carrier, a family that constructs
/// nothing.
pub fn representation(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    identity: KType,
) -> Option<KType> {
    let read = payload_of(types, scratch, identity.into())?;
    Some(types.concrete(read).expect(FAMILY))
}

/// The type the run reads a value's fields at, as `builtins::field` peels a tagged value: `ty`
/// itself where it is no tagged identity, else the [`representation`] its tagged layers peel down
/// to — a newtype's, a variant's payload, a family application's with its arguments substituted —
/// stopping at a layer with none or one already peeled.
pub fn untagged(types: &Chain<'_, '_, '_, '_>, scratch: BumpAllocator<'_>, ty: KType) -> KType {
    let mut peeled = BumpVec::new_in(scratch);
    let mut layer = ty;
    while let Some(next) = representation(types, scratch, layer) {
        if next == layer || peeled.contains(&next) {
            break;
        }
        peeled.push(layer);
        layer = next;
    }
    layer
}

/// Whether a value declared at `declared`, a record or a tagged value, may hold a module where a
/// chain of field reads reaches it: through records' fields, tagged layers and unions' members,
/// each type entered once.
pub fn may_hold_module(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    declared: KType,
) -> bool {
    let mut stack = BumpVec::new_in(scratch);
    let mut entered: BumpBackedSet<_> = bump_set(scratch);
    stack.push(declared);
    while let Some(at) = stack.pop() {
        if !entered.insert(at) {
            continue;
        }
        match types.node(at) {
            _ if at.kind_of(types) == KKind::Signature || at == KType::ANY => return true,
            TypeNode::Record { fields } => stack.extend(fields.iter().map(|(_, field)| field)),
            TypeNode::Union { members } => stack.extend(members.iter()),
            _ => stack.extend(representation(types, scratch, at)),
        }
    }
    false
}

/// [`representation`] of a variant written over names, `:(Elt -> Option)`'s `Some`: a family
/// application's representation with its arguments, which may hold names, substituted.
pub fn payload_of(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    identity: Parametric,
) -> Option<Parametric> {
    if let Some(NodeSchema::NewType(representation)) = types.member_schema(identity) {
        return Some(representation.into());
    }
    let (family, arguments) = match types.node(identity) {
        TypeNode::ConstructorApply {
            constructor,
            arguments,
        } => (constructor, Some(arguments)),
        _ => (identity, None),
    };
    let Some(NodeSchema::TypeConstructor {
        representation: Some(representation),
        param_names,
    }) = types.member_schema(family)
    else {
        return None;
    };
    let mut bindings = BumpVec::with_capacity_in(param_names.len(), scratch);
    bindings.extend(param_names.iter().map(|name| {
        arguments
            .and_then(|arguments| arguments.get(name.symbol()))
            .unwrap_or(KType::ANY.into())
    }));
    Some(substitute_quantified(
        types,
        scratch,
        representation,
        &bindings,
    ))
}

/// Why a family's representation read at its arguments is concrete: it reads its own parameters
/// and nothing else, and each argument is concrete.
const FAMILY: &str = "a family's representation reads only its own parameters";

/// Whether a construction through `head` solves its identity from its payload — `head` names a
/// family with a representation — rather than taking `head` itself: a newtype, or a head that
/// constructs nothing, which the check then refuses. The tie reads the latter two as a cut.
pub fn solves_identity(types: &Chain<'_, '_, '_, '_>, head: KType) -> bool {
    matches!(
        types.member_schema(head),
        Some(NodeSchema::TypeConstructor {
            representation: Some(_),
            ..
        })
    )
}

/// What sealing a payload under an opaque view's carrier refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SealRefused {
    /// The identity is no opaque view's carrier.
    NotACarrier(KType),
    /// The payload's type does not satisfy what the source binds the member to.
    Misfit { carrier: KType, witness: KType },
    /// A value crossing a barrier inwards at a carrier is not sealed under it.
    NotSealed { carrier: KType },
}

/// The identity a payload of type `payload` takes when sealed under `carrier`, the carrier an
/// opaque ascription hides a parameter the source binds to `witness` behind.
///
/// The barrier's rule, beside [`construction`]: a carrier records no representation for a
/// construction to check against, so what is checked is the source's own binding. Sealing happens
/// where a view is built, never where a koan program writes a construction.
pub fn sealing(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    carrier: KType,
    witness: KType,
    payload: DeclaredType<KType>,
) -> Result<KType, SealRefused> {
    if !types.is_carrier(carrier) {
        return Err(SealRefused::NotACarrier(carrier));
    }
    if satisfied_by(types, scratch, witness, payload) {
        Ok(carrier)
    } else {
        Err(SealRefused::Misfit { carrier, witness })
    }
}

/// The type dispatch matches a raw part on, and the one a diagnostic naming the slot renders. `None`
/// for a keyword, which fills no slot. A literal is its leaf, a container literal the join of its
/// elements' part types — the rule its value will memoize once it evaluates — a name token
/// `Identifier`, a parenthesized or quoted body its code kind, a sigiled body its slot leaf and a
/// type token `ProperType`, the kind a type name denotes.
pub fn part_ktype(
    part: &ExpressionPart<'_>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Option<KType> {
    let element =
        |part: &ExpressionPart<'_>| part_ktype(part, types, scratch).unwrap_or(KType::ANY);
    Some(match part {
        ExpressionPart::Keyword(_) => return None,
        ExpressionPart::Literal(KLiteral::Number(_)) => KType::NUMBER,
        ExpressionPart::Literal(KLiteral::String(_)) => KType::STR,
        ExpressionPart::Literal(KLiteral::Boolean(_)) => KType::BOOL,
        ExpressionPart::Literal(KLiteral::Null) => KType::NULL,
        // A spread's elements are unknown before it evaluates.
        ExpressionPart::ListLiteral(items) => list_type(
            types,
            scratch,
            items
                .iter()
                .map(|item| item.as_part().map_or(KType::ANY, element)),
        ),
        // A brace's value is unknown before it evaluates.
        ExpressionPart::Template(template) if template.kept() => {
            let [strings, values] = template_fields();
            let fields = [
                (strings, list_type(types, scratch, [KType::STR].into_iter())),
                (values, list_type(types, scratch, [KType::ANY].into_iter())),
            ];
            record_type(types, scratch, fields.into_iter())
        }
        ExpressionPart::Template(_) => KType::STR,
        ExpressionPart::DictLiteral(pairs) => dict_type(
            types,
            scratch,
            pairs
                .iter()
                .map(|(key, value)| (element(key), element(value))),
        ),
        ExpressionPart::RecordLiteral(fields) => record_type(
            types,
            scratch,
            fields.iter().map(|(name, value)| (*name, element(value))),
        ),
        ExpressionPart::MarkedUse(..)
        | ExpressionPart::FilledUse(..)
        | ExpressionPart::Splice(_) => KType::EXPRESSION,
        ExpressionPart::Expression(node) | ExpressionPart::QuotedExpression(node) => {
            node.code_kind()
        }
        ExpressionPart::SigiledTypeExpr(_) => KType::SIGILED_TYPE_EXPR,
        ExpressionPart::RecordType(_) => KType::RECORD_TYPE,
        ExpressionPart::Type(_) | ExpressionPart::MarkedName(_, BinderSymbol::Type(_)) => {
            KType::PROPER_TYPE
        }
        ExpressionPart::Identifier(_) | ExpressionPart::MarkedName(..) => KType::IDENTIFIER,
    })
}

/// The type a list over cells of types `elements` memoizes: the list of the union of their filled
/// types ([`filled_union`]), `Never` for none. Every list's memo is derived here —
/// [`List::new`](super::List::new)'s over its cells, the tie's over a data node's staged cells, and
/// the load's over a literal whose elements are exact.
pub fn list_type(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    elements: impl Iterator<Item = KType>,
) -> KType {
    types.list(filled_union(types, scratch, elements))
}

/// The type a dict over entries of key and value types `entries` memoizes: the dict of its keys'
/// union and of the union of its values' filled types. Every dict's memo is derived here, over the
/// entries a repeated key leaves.
pub fn dict_type(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    entries: impl Iterator<Item = (KType, KType)>,
) -> KType {
    let (mut keys, mut values) = (BumpVec::new_in(scratch), BumpVec::new_in(scratch));
    for (key, value) in entries {
        keys.push(key);
        values.push(value);
    }
    types.dict(
        types.union_of(scratch, &keys),
        filled_union(types, scratch, values.into_iter()),
    )
}

/// The type a record over `fields` memoizes: the record of each field's type. Every record's memo
/// is derived here.
pub fn record_type<H: TypeHandle>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    fields: impl ExactSizeIterator<Item = (BinderSymbol, H)>,
) -> H {
    let mut field_types = BumpVec::with_capacity_in(fields.len(), scratch);
    field_types.extend(fields);
    types.record(scratch, &field_types)
}

/// Whether `slot` takes a raw part, by shape. A container literal admits by its elements, each
/// record filled against the others at its position as the run's [fill](super::fill) fills it; a
/// union admits what any member admits; a family top admits what some concrete type of its family
/// admits, as a union does; a code kind admits a part whose own code kind lies under it; a kind
/// slot takes a type token only for `ProperType` and `AnyType`; a quantified slot takes what its
/// bound takes. A function, nominal, carrier, signature, shape, constructor-application, deferred
/// or sibling slot admits no raw part — only a resolved value.
pub fn admits_part(
    slot: Parametric,
    part: &ExpressionPart<'_>,
    types: &Chain<'_, '_, '_, '_>,
) -> bool {
    admits_part_at(slot, part, types, None)
}

/// One step from a position in a container literal down to a part's position.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Element,
    Value,
    Field(BinderSymbol),
}

/// The positions of a container literal's parts, each reached from its parent by one step; the
/// literal itself is position 0, and the position an edge leads to is its index plus one. A
/// position names a field when some record literal there writes it: the field the fill lays at
/// `Null` in a record there that does not.
struct Positions<'x> {
    edges: BumpVec<'x, (u32, Step)>,
}

impl<'x> Positions<'x> {
    fn of(literal: &ExpressionPart<'_>, scratch: BumpAllocator<'x>) -> Self {
        let mut positions = Positions {
            edges: BumpVec::new_in(scratch),
        };
        positions.lay(literal, 0);
        positions
    }

    fn lay(&mut self, part: &ExpressionPart<'_>, at: u32) {
        match part {
            ExpressionPart::RecordLiteral(fields) => {
                for (name, field) in fields.iter() {
                    let child = self.step(at, Step::Field(*name));
                    self.lay(field, child);
                }
            }
            ExpressionPart::ListLiteral(items) => {
                let child = self.step(at, Step::Element);
                // A spread lays no element of its own.
                (items.iter().filter_map(ListItem::as_part)).for_each(|item| self.lay(item, child));
            }
            ExpressionPart::DictLiteral(pairs) => {
                let child = self.step(at, Step::Value);
                pairs.iter().for_each(|(_, value)| self.lay(value, child));
            }
            _ => {}
        }
    }

    fn child(&self, at: u32, step: Step) -> Option<u32> {
        let edge = self.edges.iter().position(|edge| *edge == (at, step))?;
        Some(edge as u32 + 1)
    }

    fn step(&mut self, at: u32, step: Step) -> u32 {
        self.child(at, step).unwrap_or_else(|| {
            self.edges.push((at, step));
            self.edges.len() as u32
        })
    }
}

/// [`admits_part`] at a position of an enclosing container literal, if any. A container literal
/// outside one lays its own positions; one inside reads the enclosing literal's, which already
/// hold its parts.
fn admits_part_at(
    slot: Parametric,
    part: &ExpressionPart<'_>,
    types: &Chain<'_, '_, '_, '_>,
    at: Option<(&Positions<'_>, u32)>,
) -> bool {
    match types.node(slot) {
        TypeNode::Any => true,
        TypeNode::Quantified { bound, .. }
        | TypeNode::Lexical { bound, .. }
        | TypeNode::Path { bound, .. }
        | TypeNode::Derived { bound, .. }
        | TypeNode::Projection { bound, .. } => admits_part_at(bound.into(), part, types, at),
        TypeNode::Never => false,
        TypeNode::AnyValue => matches!(
            part,
            ExpressionPart::Literal(_)
                | ExpressionPart::ListLiteral(_)
                | ExpressionPart::Template(_)
                | ExpressionPart::DictLiteral(_)
                | ExpressionPart::RecordLiteral(_)
        ),
        TypeNode::Identifier
        | TypeNode::Symbol
        | TypeNode::TypeNameToken
        | TypeNode::Expression
        | TypeNode::SigiledTypeExpr
        | TypeNode::RecordType
        | TypeNode::Literal
        | TypeNode::Block
        | TypeNode::Declaration
        | TypeNode::Binder
        | TypeNode::Name
        | TypeNode::Keyword
        | TypeNode::AnyCode => types
            .concrete(slot)
            .is_some_and(|slot| part.code_kind().is_some_and(|kind| kind.within_code(slot))),
        // A raw part reports its kind alone, so the names a slot offers constrain nothing here.
        TypeNode::CodeNeeding { kind, .. } | TypeNode::CodeUnbuilt { kind } => {
            part.code_kind().is_some_and(|part| part.within_code(kind))
        }
        TypeNode::Number => matches!(part, ExpressionPart::Literal(KLiteral::Number(_))),
        TypeNode::Str => match part {
            ExpressionPart::Literal(KLiteral::String(_)) => true,
            ExpressionPart::Template(template) => !template.kept(),
            _ => false,
        },
        TypeNode::Bool => matches!(part, ExpressionPart::Literal(KLiteral::Boolean(_))),
        TypeNode::Null => matches!(part, ExpressionPart::Literal(KLiteral::Null)),
        TypeNode::List { element } => {
            let ExpressionPart::ListLiteral(items) = part else {
                return false;
            };
            within(part, at, Step::Element, |at| {
                // A spread's elements are unknown before it evaluates, so no slot admits it raw.
                (items.iter()).all(|item| {
                    item.as_part()
                        .is_some_and(|item| admits_part_at(element, item, types, at))
                })
            })
        }
        TypeNode::Dict { key, value } => {
            let ExpressionPart::DictLiteral(pairs) = part else {
                return false;
            };
            within(part, at, Step::Value, |at| {
                pairs.iter().all(|(k, v)| {
                    (k.is_wildcard() || admits_part(key, k, types))
                        && admits_part_at(value, v, types, at)
                })
            })
        }
        TypeNode::Record { fields } => match part {
            ExpressionPart::RecordLiteral(written) => fields.iter().all(|(name, field)| {
                let below = at.and_then(|(positions, from)| {
                    Some((positions, positions.child(from, Step::Field(name))?))
                });
                match written.iter().find(|(held, _)| *held == name) {
                    Some((_, part)) => admits_part_at(field, part, types, below),
                    // The fill lays a field another record at this position writes at `Null`.
                    None => {
                        below.is_some()
                            && admits_part(field, &ExpressionPart::Literal(KLiteral::Null), types)
                    }
                }
            }),
            _ => false,
        },
        TypeNode::OfKind(kind) => {
            matches!(part, ExpressionPart::Type(_))
                && matches!(kind, KKind::ProperType | KKind::AnyType)
        }
        TypeNode::Union { members } => members
            .iter()
            .any(|member| admits_part_at(member, part, types, at)),
        TypeNode::KFunction { .. }
        | TypeNode::Scheme { .. }
        | TypeNode::SetMember { .. }
        | TypeNode::Parameter { .. }
        | TypeNode::Carrier { .. }
        | TypeNode::Signature { .. }
        | TypeNode::SignatureApply { .. }
        | TypeNode::SignatureMeet { .. }
        | TypeNode::ExpressionShape { .. }
        | TypeNode::ConstructorApply { .. }
        | TypeNode::DeferredReturn(_)
        | TypeNode::Sibling(_) => false,
    }
}

/// Run `check` at the position one `step` below `at` — below a container literal's own positions
/// when no literal encloses `literal`.
fn within(
    literal: &ExpressionPart<'_>,
    at: Option<(&Positions<'_>, u32)>,
    step: Step,
    check: impl FnOnce(Option<(&Positions<'_>, u32)>) -> bool,
) -> bool {
    match at {
        Some((positions, from)) => check(positions.child(from, step).map(|to| (positions, to))),
        None => {
            let scratch = Bump::new();
            let positions = Positions::of(literal, &scratch);
            check(positions.child(0, step).map(|to| (&positions, to)))
        }
    }
}

/// Whether `slot` takes a working part: an AST part by shape, a spliced value by its type. A node
/// the scheduler synthesized and a staging hole denote no value yet, so only an `Any` slot takes one.
pub fn admits<X: Knotted>(
    slot: KType,
    part: &WorkingPart<'_, '_, X>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> bool {
    match part {
        WorkingPart::Ast(part) => admits_part(slot.into(), part, types),
        WorkingPart::Spliced { value, .. } => satisfies(slot, value, types, scratch),
        WorkingPart::Expression(_) | WorkingPart::RecordType(_) | WorkingPart::StagedSlot => {
            slot == KType::ANY
        }
    }
}
