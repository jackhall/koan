//! What a **path** — a type member read through a module-valued expression — is where it runs, and
//! what the load records to compute it ([design/modules.md § Carriers and paths](../../design/modules.md#carriers-and-paths)).
//!
//! A path through a root whose declared type is an application naming the path's label a head
//! parameter is what the module fits that application at: the solution *fits* gives, as the view
//! door's does — the pin, where the application pins the label. A root declared at a `FOR ALL`
//! name is read through the name's bound, so it is what the binding fits the bound at. Every other
//! path reads the module's own type member, and one through a bound declaring no such member is
//! refused ([`lacks_through`]). The load records
//! the application once per path, as [`declared_through`] reads it off the root's declared type,
//! and resolves the path through [`path_binding`] wherever a layer knows the module exactly.

use crate::memory::{BumpAllocator, BumpVec};
use crate::symbols::{BinderSymbol, TypeSymbol, ValueSymbol};
use crate::type_lattice::{
    DeclaredType, KType, MeetMember, NodeSchema, Parametric, TypeNode, meet_member, member,
};
use crate::values::Chain;

use super::judge::{self, Derives, NoMarks};
use super::members::{SignatureMember, schema_of, signature_member};

/// The application a path is read through: `declared`, a root's declared type, walked through the
/// value members and record fields `chain` names, where the walk ends at an application of a
/// signature naming `label` a head parameter. A `FOR ALL` name's variable is read through its
/// bound, which every binding fits. `None` where it ends anywhere else, and the path reads the
/// module's own type member.
pub fn declared_through<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    declared: Parametric,
    chain: &[ValueSymbol],
    label: TypeSymbol,
) -> Option<Parametric> {
    let held = walked(marks, types, scratch, declared, chain)?;
    let held = judge::module_bound(marks, types, held).unwrap_or(held);
    // Any other variable — the type a `:Module` binder carries, a view's name — is a signature
    // pinning every head parameter at every binding, so no application: the path reads its own
    // member.
    let signature = match judge::node_unless_variable(types, held)? {
        // A signature is closed content, which no substitution enters.
        TypeNode::Signature { .. } => judge::static_of(types, held)?,
        TypeNode::SignatureApply { signature, .. } => signature,
        // A meet is fit through whole where a part names `label` a head parameter: the one type
        // at which a module fits every part declaring it, as a head's piece reads it. A module
        // fitting the meet may have no such type ([`unsure_through`]).
        TypeNode::SignatureMeet { members } => {
            let names = |part| declared_through(marks, types, scratch, part, &[], label).is_some();
            return members.iter().any(names).then_some(held);
        }
        _ => return None,
    };
    let schema = schema_of(signature, types)?;
    member(schema.parameters, label).is_some().then_some(held)
}

/// `declared`, a root's declared type, walked through the value members and record fields `chain`
/// names: a `FOR ALL` name's variable, a carrier and a head parameter left unpinned each read
/// through its bound. `None` where a step names no part at one type.
pub fn walked<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    declared: Parametric,
    chain: &[ValueSymbol],
) -> Option<Parametric> {
    let mut held = judge::name_bound(types, declared).map_or(declared, Parametric::from);
    // The signature whose head parameters `held`, a record it declares, may name unpinned.
    let mut open = None;
    for step in chain {
        let holder = judge::module_bound(marks, types, held).unwrap_or(held);
        let (inner, unpinned) = stepped(marks, types, scratch, holder, *step)?;
        let record = matches!(
            judge::node_unless_variable(types, inner),
            Some(TypeNode::Record { .. })
        );
        let within = match unpinned {
            Some(_) => Some(holder),
            None => open,
        };
        (held, open) = match judge::head_parameter(types, inner) {
            // A member declared at a head parameter itself fits what bounds the parameter.
            Some(label) => (
                crate::scope::head_bound(types, within?, label)?.into(),
                None,
            ),
            None if record => (inner, within),
            None if within.is_some() && judge::static_of(types, inner).is_none() => return None,
            None => (inner, None),
        };
    }
    Some(held)
}

/// The type a step `step` of a path reads off `held`, a declared type: a record's field or a
/// module's value member, as [`member_module`] steps where the path runs, beside the head
/// parameter the member names that `held` leaves unpinned. `None` where it has no such part at a
/// type.
fn stepped<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    held: Parametric,
    step: ValueSymbol,
) -> Option<(Parametric, Option<TypeSymbol>)> {
    // A newtype's fields are its representation's.
    let held = match types.member_schema(held) {
        Some(NodeSchema::NewType(representation)) => representation.into(),
        _ => held,
    };
    if let Some(TypeNode::Record { fields }) = judge::node_unless_variable(types, held) {
        return fields.get(step.symbol()).map(|field| (field, None));
    }
    match signature_member(marks, types, scratch, held, BinderSymbol::Value(step))? {
        SignatureMember {
            declared: DeclaredType::Type(inner),
            unpinned,
        } => Some((inner, unpinned)),
        _ => None,
    }
}

/// The meet a path through `declared`, walked through the value members `chain` names, reads its
/// member `label` through, with what that member is for the modules fitting it, where the meet
/// does not guarantee it ([`MeetMember`]): the load refuses the path, since a module fitting the
/// meet may lack the member at run. `None` where the walk ends at no meet naming `label` a head
/// parameter.
pub fn unsure_through<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    declared: Parametric,
    chain: &[ValueSymbol],
    label: TypeSymbol,
) -> Option<(Parametric, MeetMember<Parametric>)> {
    let held = walked(marks, types, scratch, declared, chain)?;
    let member = meet_member(types, scratch, held, label, &mut |a, b| a == b)?;
    declared_through(marks, types, scratch, held, &[], label)?;
    match member {
        MeetMember::Declared {
            guaranteed: true, ..
        }
        | MeetMember::Varies { guaranteed: true } => None,
        refused => Some((held, refused)),
    }
}

/// The bound of the `FOR ALL` name `declared` is, where a path through it, walked through the
/// value members and record fields `chain` names, reads a `label` the module signature the walk
/// ends at neither names a head parameter nor declares: no binding of the name has the member.
/// `None` for any other root, and where a step names no member, which the read refuses on its own.
pub fn lacks_through<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    declared: Parametric,
    chain: &[ValueSymbol],
    label: TypeSymbol,
) -> Option<KType> {
    let bound = judge::name_bound(types, declared)?;
    if declared_through(marks, types, scratch, bound.into(), chain, label).is_some() {
        return None;
    }
    let mut held: Parametric = bound.into();
    for step in chain {
        held = stepped(marks, types, scratch, held, *step)?.0;
    }
    let module = matches!(
        judge::node_unless_variable(types, held),
        Some(
            TypeNode::Signature { .. }
                | TypeNode::SignatureApply { .. }
                | TypeNode::SignatureMeet { .. }
        )
    );
    let declares = signature_member(marks, types, scratch, held, BinderSymbol::Type(label));
    (module && declares.is_none()).then_some(bound)
}

/// The type a path binds to where it runs: through the module of signature `held` — its root's —
/// walked through the value members and record fields `chain` names, the solution for `label` where
/// the module fits `through`, and otherwise the module's own type member `label`; over a union of
/// modules, the union of each one's. `None` where a step names no module member, or a module does
/// not fit or names no such member.
pub fn path_binding(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    held: KType,
    chain: &[ValueSymbol],
    label: TypeSymbol,
    through: Option<KType>,
) -> Option<KType> {
    if let TypeNode::Union { members } = judge::closed_type_node(types, held) {
        let mut each = BumpVec::with_capacity_in(members.len(), scratch);
        for member in members.iter() {
            each.push(path_binding(types, scratch, member, chain, label, through)?);
        }
        return Some(types.union_of(scratch, &each));
    }
    let inner = member_module(types, scratch, held, chain)?;
    match through {
        Some(through) => crate::scope::path_through(types, scratch, inner, label, through),
        // Off a meet pinning its parts apart, the one type the module fits every part at, if any.
        None => member_type(types, scratch, inner, BinderSymbol::Type(label)).or_else(|| {
            crate::scope::path_through(types, scratch, inner, label, KType::EMPTY_SIGNATURE)
        }),
    }
}

/// The signature of the module a value of type `signature` holds through the value members and
/// record fields `chain` names, each step's read off the one before it. `None` where a step names
/// no field or no member at a type, or names a head parameter its application leaves unpinned.
pub fn member_module(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    signature: KType,
    chain: &[ValueSymbol],
) -> Option<KType> {
    let mut held = signature;
    for step in chain {
        if let Some(NodeSchema::NewType(representation)) = types.member_schema(held) {
            held = representation;
        }
        held = match judge::closed_type_node(types, held) {
            TypeNode::Record { fields } => fields.get(step.symbol())?,
            _ => member_type(types, scratch, held, BinderSymbol::Value(*step))?,
        };
    }
    Some(held)
}

/// The member `name` of `of` read at a type, every head parameter it names pinned.
pub(super) fn member_type(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    of: KType,
    name: BinderSymbol,
) -> Option<KType> {
    // A closed signature's member names no run-bound name.
    match signature_member(&NoMarks, types, scratch, of.into(), name) {
        Some(SignatureMember {
            declared: DeclaredType::Type(declared),
            unpinned: None,
        }) => judge::static_of(types, declared),
        _ => None,
    }
}
