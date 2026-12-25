//! A signature's members: where each sits in a module of the signature, and what the signature
//! declares it at — the one lookup the type reader ([`reads`](super::reads)), the builtin rules
//! and the module layout share.
//!
//! **Layout order.**
//!
//! > Value members, sorted by name; then type members, sorted by name, a signature's parameters and
//! > manifest members merged into one run; then a body-born module's registrations, in slot order.
//!
//! The signature alone places a named member ([`schema_member`]): a body-born module's tie and a
//! `USING` block place each member by name through it, so `m.f` is an index, not a search, and
//! nothing assumes a body's or a block's slot order matches. A signature names a keyworded member
//! by its shape, never by a slot, so the registration run is the tail past every named member: a
//! body-born module's registrations in slot order, or each overload a view carries for its
//! signature's keyworded members, in the signature's order.
//!
//! The sort is by interned symbol, which is a hash — not by the text of the name. Nothing reads
//! the order as alphabetical, and a test that pins one must read the symbols, not the source.

use crate::memory::{BumpAllocator, BumpVec};
use crate::scope::Rule;
use crate::symbols::{BinderSymbol, TypeSymbol};
use crate::type_lattice::{
    DeclaredType, KType, MeetMember, Members, Parametric, SigSchema, TypeNode, meet_member,
    under_pins,
};
use crate::values::Chain;

use super::judge::{self, Derives};

/// How many members of a module of signature `schema` are values — the index the type channel
/// starts at.
pub fn value_count(schema: &SigSchema<'_>) -> usize {
    schema.value_slots.len()
}

/// How many members a module of signature `schema` has.
pub fn member_count(schema: &SigSchema<'_>, scratch: BumpAllocator<'_>) -> usize {
    value_count(schema) + type_members(schema, scratch).len()
}

/// The type members in layout order: a declared signature's parameters and its manifest members
/// merged into one run by name. A module's schema has no parameters.
pub fn type_members<'x>(
    schema: &SigSchema<'_>,
    scratch: BumpAllocator<'x>,
) -> Members<'x, TypeSymbol> {
    Members::from_pairs(
        scratch,
        schema
            .parameters
            .iter()
            .chain(schema.manifest_members)
            .copied(),
    )
}

/// Where the member `name` sits in a module of signature `schema`, beside the type `schema`
/// declares it at: a value slot's type or scheme, or a type member's — a manifest member's type or
/// a head parameter. `None` where `schema` names no such member, and for a registration or a key,
/// which a signature names by shape.
pub fn schema_member(
    schema: &SigSchema<'_>,
    scratch: BumpAllocator<'_>,
    name: BinderSymbol,
) -> Option<(usize, DeclaredType<Parametric>)> {
    match name {
        BinderSymbol::Value(name) => {
            let index = rank(&schema.value_slots, name)?;
            Some((index, schema.value_slots[index].1))
        }
        BinderSymbol::Type(name) => {
            let members = type_members(schema, scratch);
            let index = rank(&members, name)?;
            Some((value_count(schema) + index, members[index].1.into()))
        }
        BinderSymbol::Registration(_) | BinderSymbol::Key(_) => None,
    }
}

/// Where `name` sits in a symbol-sorted member table — a binary search, since a table is built
/// only sorted.
fn rank<N: Ord + Copy, T>(table: &[(N, T)], name: N) -> Option<usize> {
    table.binary_search_by(|(held, _)| held.cmp(&name)).ok()
}

/// The schema of the signature `handle` is, if it is one.
pub fn schema_of<'run>(handle: KType, types: &Chain<'run, '_, '_, '_>) -> Option<SigSchema<'run>> {
    match judge::closed_type_node(types, handle) {
        TypeNode::Signature { schema, .. } => Some(schema),
        _ => None,
    }
}

/// A member a signature declares, as a read of it sees it.
#[derive(Clone, Copy)]
pub struct SignatureMember {
    /// Its declared type — a type member's own type, a value slot's type or scheme — each pin of
    /// the application substituted.
    pub declared: DeclaredType<Parametric>,
    /// The first head parameter it names that the application leaves unpinned, which stands for a
    /// different type at each module the read may reach.
    pub unpinned: Option<TypeSymbol>,
}

/// The member `name` of every module under `upper`, a signature or an application of one, a
/// variable read through its bound — a union's value member joined over its members, a meet's the
/// meet of what each application declaring it declares: `None` where `upper` is no such type, or
/// declares no such member, or is a meet leaving a parameter the member names unpinned or
/// declaring a type member or a scheme two ways. An application's pins are read as they are, a
/// variable in one kept: a pin is invariant, so its variable has no bound to read it through.
/// A variable no binding gives a type is read through its bound ([`judge::variable_above`]); a
/// variable whose declared bound holds no module has no member at any binding. A value
/// member of a type a run's binding decides is [`Rule::SignatureValue`]'s output over it: over
/// `FOR ALL` names alone licensed by the bound ([`judge::bound_declares`]), `None` where the bound
/// declares none; through a module the run builds, partial on whether the module declares it
/// ([`judge::defined_else`]), `Any` where it does not. An arrival guard is read at the type it
/// arrives at ([`judge::arriving`]).
pub fn signature_member<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    upper: Parametric,
    name: BinderSymbol,
) -> Option<SignatureMember> {
    // An operand's arrival guard is its type where it arrives; every caller guards again.
    let upper = judge::arriving(marks, types, upper);
    // A module's own signature written over names declares its members over them.
    if let Some(read) = judge::signed_member(marks, types, upper, name) {
        return read.map(|declared| SignatureMember {
            declared,
            unpinned: None,
        });
    }
    if judge::variable_outside(types, scratch, upper, KType::EMPTY_SIGNATURE) {
        return None;
    }
    // A meet whose every part declaring the member leaves a parameter it names unpinned declares it
    // at no one type, whatever a binding makes the pins of the others.
    if let BinderSymbol::Value(_) = name
        && meets_open(marks, types, scratch, upper, name)
    {
        return None;
    }
    // A value member of a type a binding decides is what the binding's module declares, read
    // whole. Over `FOR ALL` names alone, the bound licenses it, so every binding declares it;
    // through a module the run builds, `Any`, the read's fallback, where the module declares none.
    if let BinderSymbol::Value(value) = name
        && judge::varies(types, upper)
        && matches!(
            judge::names_held(types, scratch, upper),
            judge::Names::RunBound | judge::Names::Path
        )
    {
        let operands = [DeclaredType::Type(upper)];
        let rule = Rule::SignatureValue(value);
        let read = if judge::over_for_all_names(marks, types, scratch, upper) {
            if !judge::bound_declares(marks, types, scratch, upper, name) {
                return None;
            }
            judge::ruled_one(marks, types, scratch, rule, &operands)
        } else {
            judge::defined_else(marks, types, scratch, (rule, &operands), KType::ANY.into())?
                .map(Some)
        };
        return read.ok().flatten().map(|declared| SignatureMember {
            declared: DeclaredType::Type(declared),
            unpinned: None,
        });
    }
    if let Some(above) = judge::variable_above(types, scratch, upper) {
        return signature_member(marks, types, scratch, above.into(), name);
    }
    // A variable is read through its bound above, so the node read here is none; a signature is
    // closed content, which no substitution enters.
    let (declared, pinned) = match judge::node_unless_variable(types, upper)? {
        TypeNode::Signature { .. } => (judge::static_of(types, upper)?, None),
        TypeNode::SignatureApply { signature, pins } => (signature, Some(pins)),
        // A union's value member is the join of its members', where each declares it at a type.
        TypeNode::Union { members } if matches!(name, BinderSymbol::Value(_)) => {
            let mut joined = BumpVec::with_capacity_in(members.len(), scratch);
            for each in members.iter() {
                match signature_member(marks, types, scratch, each, name)? {
                    SignatureMember {
                        declared: DeclaredType::Type(declared),
                        unpinned: None,
                    } => joined.push(declared),
                    _ => return None,
                }
            }
            return Some(SignatureMember {
                declared: DeclaredType::Type(types.union_of(scratch, &joined)),
                unpinned: None,
            });
        }
        // A meet's type member is the one its parts fix it at, as the lattice reads it, two types
        // over variables one where a binding would make them one.
        TypeNode::SignatureMeet { .. } if let BinderSymbol::Type(label) = name => {
            let mut same = |a, b| judge::same(marks, types, scratch, a, b);
            return match meet_member(types, scratch, upper, label, &mut same)? {
                MeetMember::Declared {
                    fixed: Some(read),
                    open: false,
                    ..
                } => Some(SignatureMember {
                    declared: DeclaredType::Type(read),
                    unpinned: None,
                }),
                _ => None,
            };
        }
        // A meet's value member is the meet of the types each application declaring it at a type it
        // pins reads it at.
        TypeNode::SignatureMeet { members } => {
            let mut met: Option<DeclaredType<Parametric>> = None;
            for each in members.iter() {
                let Some(read) = signature_member(marks, types, scratch, each, name) else {
                    continue;
                };
                if read.unpinned.is_some() {
                    continue;
                }
                met = Some(match met {
                    None => read.declared,
                    Some(held) => match (held.as_type(), read.declared.as_type()) {
                        (Some(a), Some(b)) => {
                            DeclaredType::Type(judge::met(marks, types, scratch, a, b).ok()?)
                        }
                        // Two applications declaring a scheme otherwise disagree.
                        _ if judge::same(marks, types, scratch, held, read.declared) => held,
                        _ => return None,
                    },
                });
            }
            return met.map(|declared| SignatureMember {
                declared,
                unpinned: None,
            });
        }
        _ => return None,
    };
    let mut pins = BumpVec::new_in(scratch);
    pins.extend((pinned.iter()).flat_map(|pins| pins.iter()));
    applied_member(types, scratch, declared, &pins, name)
}

/// Whether `ty` is a meet, formed or left to a binding ([`Rule::Meet`]), whose every part declaring
/// its member `name` leaves a head parameter the member names unpinned.
fn meets_open<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
    name: BinderSymbol,
) -> bool {
    let (mut open, mut pinned) = (false, false);
    judge::each_met(marks, types, ty, &mut |part| {
        if let Some(read) = signature_member(marks, types, scratch, part, name) {
            match read.unpinned {
                Some(_) => open = true,
                None => pinned = true,
            }
        }
    });
    open && !pinned
}

/// The member `name` of every module fitting `signature`, a declared signature, at `pinned`: its
/// declared type with each pin substituted as it is, a variable kept. `None` where `signature`
/// declares no such member.
pub fn applied_member(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    signature: KType,
    pinned: &[(BinderSymbol, Parametric)],
    name: BinderSymbol,
) -> Option<SignatureMember> {
    let schema = schema_of(signature, types)?;
    let (_, read) = schema_member(&schema, scratch, name)?;
    let (declared, unpinned) = under_pins(types, scratch, signature, pinned, read);
    Some(SignatureMember { declared, unpinned })
}
