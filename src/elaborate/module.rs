//! A module's **self-signature**: a value slot per value binder at its value's type — or, where its
//! `LET` annotates it at a union, at that union ([`born_at_annotation`]), and where the load holds
//! it as an opaque value, at the erased type it holds it at ([`born_opaque`]) — a manifest member
//! per type binder at the handle it holds, and a keyworded member per registration at the
//! expression shape its function registers.
//!
//! One builder, [`module_signature`], serves both ends, and a `SIG` declaration besides: it is the
//! closed rule [`sealed_signature`] over the body's skeleton ([`module_signing`]). The run reads it off the activation its
//! body ran in ([`self_signature`]), each value slot at the memo its value already carries, at the
//! union its annotation resolves to, or at the erased type the load holds it at; the load's walk
//! hands it each binder's exact static type, its closed union annotation, or its erased type,
//! where the load knows every one. So the load's exact signature
//! is the very handle the run computes. A
//! registration's shape is the one its function was born with, which only the function layer
//! reads, so the caller hands those in. A module's signature declares no head parameter: a body
//! binds every name it declares.

use crate::memory::BumpAllocator;
use crate::scope::Holding;
use crate::scope::{BodyShape, Reading, ShapeKind, Signed, Signing, Slot, sealed_signature};
use crate::symbols::BinderSymbol;
use crate::type_lattice::{DeclaredType, Interval, KType, Parametric, TypeNode};
use crate::values::{Chain, KnottedFamily, Value, erasing};

/// The self-signature of the module whose body `activation` ran, `keyworded` holding the shape each
/// of its registrations' functions registers. Every slot is bound: the caller runs the body to
/// completion and only then ties the binder.
pub fn self_signature<'graph, XF: KnottedFamily<'graph>>(
    activation: &Reading<'_, 'graph, '_, XF>,
    keyworded: &[DeclaredType<KType>],
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> KType {
    let shape = activation.shape();
    let members = activation.slots().map(|(slot, value)| {
        let bound = match (shape.slot_name(slot), value) {
            (BinderSymbol::Type(_), Value::Type(held)) => DeclaredType::Type(held.handle().into()),
            (BinderSymbol::Type(_), _) => unreachable!("a type binder's slot holds a type value"),
            _ => match born_at(activation, slot, types, scratch) {
                Some(born) => DeclaredType::Type(born),
                None => value.ktype(),
            }
            .into(),
        };
        (slot, bound)
    });
    module_signature(shape, members, keyworded, types, scratch)
}

/// The type the value binder at `slot` of `activation`'s module body is born at, other than what
/// its value carries: its `LET`'s annotation as the run resolves it, where [`born_at_annotation`]
/// holds, or else the erased type the load holds it at ([`born_opaque`]). `None` for any other
/// binder. An annotation that does not resolve faulted where its `LET` was bound, so it is never
/// read here.
fn born_at<'graph, XF: KnottedFamily<'graph>>(
    activation: &Reading<'_, 'graph, '_, XF>,
    slot: Slot,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Option<KType> {
    let (shape, facts) = (activation.shape(), activation.facts());
    let annotated = shape.annotation(slot).and_then(|written| {
        let annotation = facts.denoted(types, shape, shape.site(written)).ok()?;
        born_at_annotation(types, annotation).then_some(annotation)
    });
    annotated.or_else(|| match facts.binder_type(types, shape, slot)? {
        Holding::Type(typed) => born_opaque(types, scratch, typed),
        Holding::Scheme(..) => None,
    })
}

/// The erased type a module member whose binder the load types at `typed` is born at, where
/// `typed` holds an opaque value ([`held_opaque`](crate::values::held_opaque)): its lower end, an
/// erasing type, the point the load holds the value at, whatever the value carries. The build
/// alone types the member, so a module bound over an opaque value states it opaque. The run's
/// [`self_signature`] and the load's walk both ask it, so the two sign one handle.
pub fn born_opaque(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    typed: Interval,
) -> Option<KType> {
    let lower = super::judge::static_of(types, typed.lower)?;
    erasing(types, scratch, lower).then_some(lower)
}

/// Whether a module member whose `LET` annotates it at the closed type `annotation` is born at it:
/// a union, which re-stamps no value, so the module's signature declares the member at the union
/// while its value keeps its own variant. Any other annotation — `Module` and `Code` among them,
/// which re-stamp nothing either — leaves the member at what it carries. The run's
/// [`self_signature`] and the load's walk both ask it, so the two sign one handle.
pub fn born_at_annotation(types: &Chain<'_, '_, '_, '_>, annotation: KType) -> bool {
    matches!(
        super::judge::closed_type_node(types, annotation),
        TypeNode::Union { .. }
    )
}

/// The signature of a module whose body is `shape`: each slot of `members` a value slot at its
/// type — a quantified callable's scheme included — or, for a type binder, a manifest member at
/// the handle it holds; `keyworded` each registration's shape. A registration's slot names no
/// member, so `members` may hold it or not. A `GROUP` body's chaining is part of what it is.
pub fn module_signature(
    shape: &BodyShape<'_>,
    members: impl IntoIterator<Item = (Slot, DeclaredType<Parametric>)>,
    keyworded: &[DeclaredType<KType>],
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> KType {
    let keyworded = keyworded
        .iter()
        .map(|shape| DeclaredType::<Parametric>::from(*shape));
    let (signed, operands) = module_signing(shape, members, keyworded, scratch);
    sealed_signature(types, scratch, &signed, operands)
}

/// The skeleton of [`module_signature`] over `members` and `keyworded`, each written over names,
/// beside the types it reads: what a binding seals as a fresh load's module signature.
pub fn module_signing<'x>(
    shape: &BodyShape<'_>,
    members: impl IntoIterator<Item = (Slot, DeclaredType<Parametric>)>,
    keyworded: impl IntoIterator<Item = DeclaredType<Parametric>>,
    scratch: BumpAllocator<'x>,
) -> (Signed<'x>, &'x [DeclaredType<Parametric>]) {
    debug_assert_eq!(shape.kind(), ShapeKind::Module);
    let mut draft = Signing::module(scratch);
    for (slot, bound) in members {
        match (shape.slot_name(slot), bound) {
            (BinderSymbol::Value(name), bound) => draft.insert_value_slot(name, bound),
            (BinderSymbol::Type(name), DeclaredType::Type(held)) => {
                draft.insert_manifest(name, held);
            }
            (BinderSymbol::Type(_), DeclaredType::Scheme(_)) => {
                unreachable!("a type binder holds a type")
            }
            // A registration names no member: its keyworded member is a shape, handed in.
            (BinderSymbol::Registration(_), _) => {}
            (BinderSymbol::Key(_), _) => unreachable!("no binder declares a key"),
        }
    }
    for shape in keyworded {
        draft.push_keyworded(shape);
    }
    // A `GROUP` body holds the group it declares, and that chaining is part of what the module is:
    // a signature stating the same group is what it satisfies. A `MODULE` holds none.
    for group in shape.held_groups() {
        draft.push_operator_group(group.members, group.mode);
    }
    draft.finished()
}
