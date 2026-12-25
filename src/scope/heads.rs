//! **Spellings over a head**: a type spelled by reading a member off an owner (`Shape.Red`), or by
//! applying a head — a family at its arguments, a signature `WITH` its pins, a code kind `NEEDING`
//! names or `UNBUILT` — and a construction's upper end over its head. Each is a closed function of
//! the head here, which the elaborator runs over a
//! closed head, and which the [rule](super::Rule) of the derived name it lays over a run-bound head
//! runs under a binding, so a binding written in spells what a fresh load spells. Each is `None`
//! where the head admits no such spelling, the refusal the elaborator words. The signature an
//! opaque view carries over the application it shows ([`shown_view`]) is here too: the view's
//! rule, and the knot's view, build it through one door. So is a value member a closed signature
//! declares ([`signature_value`]), which a read through a `:Module` binder's carried type reads,
//! and a type member a closed module reads through what it is fit at ([`path_through`]), which a
//! path and a head's read through a `FOR ALL` name's bound read, as a frame's fill of a head read
//! does. A run pins a piece variable to its base's piece as the lattice's solve does
//! ([`pin_pieces`]).

use crate::memory::{BumpAllocator, BumpBackedSet, BumpVec, bump_set};
use crate::symbols::{BinderSymbol, Symbol, TypeSymbol, ValueSymbol};
use crate::type_lattice::{
    DeclaredType, Group, Interval, Judged, KType, MeetMember, Members, NodeSchema, Parametric,
    PieceStep, SchemaDraft, Side, SigOrigin, SigSchema, SolveRecord, TypeNode, Variable, Verdict,
    bound_above, constructor_param_names, fits, judge_by_class, meet_member, member, piece,
    pin_within_bound, read_through, scheme_slots, shape_slots, substitute_parameters, under_pins,
};
use crate::values::{Chain, ConstructionRefused};

use super::rigid::NameFacts;
use super::{Elaboration, Site};

/// The type the record under `owner` declares `name` with, read through every newtype layer above
/// it — a `NEWTYPE`'s representation, a union variant's payload. `None` when no record lies under
/// `owner` or it declares no `name`; a ring of newtypes with no record under it, `NEWTYPE Loop =
/// Loop`, is peeled once round and then refused.
pub fn declared_field(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    owner: KType,
    name: Symbol,
) -> Option<KType> {
    through_layers(types, scratch, owner, |layer| match types.node(layer) {
        TypeNode::Record { fields } => Some(fields.get(name)),
        _ => None,
    })
    .flatten()
}

/// The union a tag projection off `owner` reads its tags from: `owner` where it is a union, else
/// the first union its newtype layers peel down to, as [`declared_field`] peels to a record.
pub fn tag_union(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    owner: KType,
) -> Option<KType> {
    through_layers(types, scratch, owner, |layer| {
        types.is_union(layer).then_some(layer)
    })
}

/// The variant `name` a tag projection off `owner` names: the member `name` of its
/// [`tag_union`]. `None` where no union lies under `owner` or it declares no `name`.
pub fn declared_variant(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    owner: KType,
    name: Symbol,
) -> Option<KType> {
    tag_union(types, scratch, owner).and_then(|union| types.union_member_named(union, name))
}

/// The member `name` a type spelled `owner.name` reads: a variant of the union under `owner`, else
/// a field of the record under it.
pub fn declared_member(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    owner: KType,
    name: Symbol,
) -> Option<KType> {
    declared_variant(types, scratch, owner, name)
        .or_else(|| declared_field(types, scratch, owner, name))
}

/// The first of `owner` and the representations its newtype layers peel down to — a `NEWTYPE`'s,
/// a union variant's payload — that `read` answers, stopping at a layer that is no newtype or one
/// already peeled.
fn through_layers<R>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    owner: KType,
    read: impl Fn(KType) -> Option<R>,
) -> Option<R> {
    let mut peeled = BumpVec::new_in(scratch);
    let mut layer = owner;
    loop {
        if let Some(answer) = read(layer) {
            return Some(answer);
        }
        match types.member_schema(layer) {
            Some(NodeSchema::NewType(repr)) if !peeled.contains(&repr) => {
                peeled.push(layer);
                layer = repr;
            }
            _ => return None,
        }
    }
}

/// The parameterized union `union`, not yet applied, applied at `arguments`: each of its variants
/// applied at the same arguments, unioned. The caller has checked `arguments` against the
/// parameters the variants declare.
pub fn applied_union(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    union: KType,
    arguments: &[(BinderSymbol, Parametric)],
) -> Parametric {
    let TypeNode::Union { members } = types.node(union) else {
        unreachable!("`applied_union` applies a union")
    };
    debug_assert!(
        (members.iter())
            .all(|member| !matches!(types.node(member), TypeNode::ConstructorApply { .. })),
        "`applied_union` applies an unapplied union"
    );
    let mut applied = BumpVec::with_capacity_in(members.len(), scratch);
    applied.extend(
        members
            .iter()
            .map(|member| types.constructor_apply(scratch, member, arguments)),
    );
    types.union_of(scratch, &applied)
}

/// A union's variants, as a `MATCH … UNDER` clause names them: `union`'s members in stored order,
/// or `None` where `union` is no `Union` node. A label names the member of its name: a declared
/// variant by its own name, and a variant applied to arguments, as `:(Number -> Option)` applies
/// each, by its constructor's. A structural member, `Number` in `:(Maybe | Number)`, has no name,
/// so no label names it.
pub fn variants<'tier>(
    types: &Chain<'tier, '_, '_, '_>,
    union: impl Into<Parametric>,
) -> Option<impl Iterator<Item = Parametric> + 'tier> {
    match types.node(union.into()) {
        TypeNode::Union { members } => Some(members.iter()),
        _ => None,
    }
}

/// Whether `variant` is a family's variant applied to arguments, `:(Some {Elem = Number})`.
pub fn applied_variant(types: &Chain<'_, '_, '_, '_>, variant: impl Into<Parametric>) -> bool {
    matches!(
        types.node(variant.into()),
        TypeNode::ConstructorApply { .. }
    )
}

/// Whether `union`'s members are all a family's variants with nothing applied: a bare family
/// clause, `UNDER Option` of `UNION (Elem -> Option)`.
pub fn bare_family(types: &Chain<'_, '_, '_, '_>, union: impl Into<Parametric>) -> bool {
    variants(types, union).is_some_and(|mut members| {
        members.all(|member| {
            !applied_variant(types, member)
                && matches!(types.member_schema(member),
                    Some(NodeSchema::TypeConstructor { param_names, .. }) if !param_names.is_empty())
        })
    })
}

/// The member of `union` that `label` names, or `None` where none does or `union` is no union.
pub fn variant_named(
    types: &Chain<'_, '_, '_, '_>,
    union: impl Into<Parametric>,
    label: Symbol,
) -> Option<Parametric> {
    variants(types, union)?.find(|member| variant_label(types, *member) == Some(label))
}

/// [`variant_named`] over a closed union.
pub fn closed_variant(types: &Chain<'_, '_, '_, '_>, union: KType, label: Symbol) -> Option<KType> {
    let variant = variant_named(types, union, label)?;
    Some(
        types
            .concrete(variant)
            .expect("a closed union's variants are closed"),
    )
}

/// The name a label gives `variant`: a declared variant's own, an applied one's constructor's, and
/// `None` for a structural member.
pub fn variant_label(
    types: &Chain<'_, '_, '_, '_>,
    variant: impl Into<Parametric>,
) -> Option<Symbol> {
    let declared = match types.node(variant.into()) {
        TypeNode::ConstructorApply { constructor, .. } => constructor,
        node => return set_member_name(node),
    };
    set_member_name(types.node(declared))
}

/// A declared variant's name: a sealed set member's own.
fn set_member_name(node: TypeNode<'_, Parametric>) -> Option<Symbol> {
    match node {
        TypeNode::SetMember { name, .. } => Some(name.symbol()),
        _ => None,
    }
}

/// The parameter names a declared constructor head takes: a family's, or — for a union every
/// member of which takes one parameter set — that set, since applying the union applies each
/// member.
pub fn head_params<'n>(
    types: &Chain<'n, '_, '_, '_>,
    constructor: KType,
) -> Option<&'n [TypeSymbol]> {
    if let TypeNode::Union { members } = types.node(constructor) {
        let mut members = members.iter();
        let names = constructor_param_names(members.next()?, types)?;
        return members
            .all(|member| constructor_param_names(member, types) == Some(names))
            .then_some(names);
    }
    constructor_param_names(constructor, types)
}

/// `constructor` applied to `arguments`, keyed by `declared`, the parameter names it takes: every
/// parameter named once, and no name it does not declare. A parameterized union applies each of
/// its variants at the same arguments. `None` where the names do not match.
pub fn applied(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    constructor: KType,
    declared: &[TypeSymbol],
    arguments: &[(BinderSymbol, Parametric)],
) -> Option<Parametric> {
    let named =
        |name: &BinderSymbol| matches!(name, BinderSymbol::Type(name) if declared.contains(name));
    let repeated = (arguments.iter().enumerate())
        .any(|(index, (name, _))| arguments[..index].iter().any(|(seen, _)| seen == name));
    if arguments.len() != declared.len()
        || !arguments.iter().all(|(name, _)| named(name))
        || repeated
    {
        return None;
    }
    if types.is_union(constructor) {
        return Some(applied_union(types, scratch, constructor, arguments));
    }
    Some(types.constructor_apply(scratch, constructor, arguments))
}

/// `signature` with `pins` fixing head parameters by name: `None` where it is no declared
/// signature or a pin names none of its parameters.
pub fn pinned(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    signature: KType,
    pins: &[(BinderSymbol, Parametric)],
) -> Option<Parametric> {
    let TypeNode::Signature { schema, .. } = types.node(signature) else {
        return None;
    };
    if schema.origin != SigOrigin::Declared {
        return None;
    }
    for (name, _) in pins {
        let BinderSymbol::Type(parameter) = name else {
            return None;
        };
        member(schema.parameters, *parameter)?;
    }
    Some(types.signature_apply(scratch, signature, pins))
}

/// The bound of `signature`'s head parameter `label`: what every module fitting it solves the
/// parameter under. `None` where `signature` is no signature naming `label` a head parameter.
pub fn parameter_bound(
    types: &Chain<'_, '_, '_, '_>,
    signature: KType,
    label: TypeSymbol,
) -> Option<KType> {
    let TypeNode::Signature { schema, .. } = types.node(signature) else {
        return None;
    };
    match types.node(member(schema.parameters, label)?) {
        TypeNode::Parameter { bound, .. } => Some(bound),
        _ => unreachable!("a head parameter is a parameter node"),
    }
}

/// The type `signature` — a signature, an application of one written over names, or a meet of
/// those — declares its value member `name` at, under its pins. `None` at a scheme, and at a type
/// over a head parameter it leaves unpinned.
pub fn value_under_pins(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    signature: Parametric,
    name: ValueSymbol,
) -> Option<Parametric> {
    let (declared, pins) = match types.node(signature) {
        TypeNode::SignatureMeet { members } => {
            return (members.iter())
                .find_map(|member| value_under_pins(types, scratch, member, name));
        }
        TypeNode::SignatureApply { signature, pins } => (signature, Some(pins)),
        _ => (types.concrete(signature)?, None),
    };
    let TypeNode::Signature { schema, .. } = types.node(declared) else {
        return None;
    };
    let (_, read) = schema.value_slots.iter().find(|(held, _)| *held == name)?;
    let mut held = BumpVec::new_in(scratch);
    held.extend(pins.iter().flat_map(|pins| pins.iter()));
    read_at_pins(types, scratch, read.as_type()?, &held)
}

/// `ty`, a type a signature declares a member at, with each head parameter read as `pins` pins it.
/// `None` where they leave one it reads unpinned.
pub fn read_at_pins(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
    pins: &[(BinderSymbol, Parametric)],
) -> Option<Parametric> {
    let mut unpinned = false;
    let read = read_through(types, scratch, ty, Side::Above, &mut |variable| {
        let Variable::Parameter { name, .. } = variable else {
            return None;
        };
        let pin = (pins.iter()).find(|(held, _)| *held == BinderSymbol::Type(name));
        unpinned |= pin.is_none();
        pin.map(|(_, pin)| Interval::point(*pin))
    });
    (!unpinned).then_some(read)
}

/// The closed bound a signature under `through` — one, an application or a meet of those — puts on
/// its head parameter `label`: what a path's reader may take the member to lie under.
pub fn head_bound(
    types: &Chain<'_, '_, '_, '_>,
    through: Parametric,
    label: TypeSymbol,
) -> Option<KType> {
    match types.node(through) {
        TypeNode::Signature { .. } => parameter_bound(types, types.concrete(through)?, label),
        TypeNode::SignatureApply { signature, .. } => parameter_bound(types, signature, label),
        TypeNode::SignatureMeet { members } => {
            (members.iter()).find_map(|member| head_bound(types, member, label))
        }
        _ => None,
    }
}

/// Whether a module fitting a signature that declares a member at `ty` may declare it quantified,
/// whose type lies under no function's: `ty`, each name read at its bound, is a function's or a
/// union with one. Where `within`, also whether a module `ty` holds may so declare one of its own.
/// A list, a dict or a record holds no quantified function, and a nominal type's values are built
/// at its own declaration.
pub fn may_be_quantified(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    names: &dyn NameFacts,
    ty: Parametric,
    within: bool,
) -> bool {
    let mut met: BumpBackedSet<(Parametric, bool)> = bump_set(scratch);
    // Each type beside whether a module's member is declared at it.
    let mut open = BumpVec::new_in(scratch);
    open.push((ty, true));
    while let Some((ty, member)) = open.pop() {
        if !met.insert((ty, member)) {
            continue;
        }
        match types.node(ty) {
            TypeNode::KFunction { .. } if member => return true,
            TypeNode::Union { members } => open.extend(members.iter().map(|each| (each, member))),
            TypeNode::Lexical { bound, .. }
            | TypeNode::Quantified { bound, .. }
            | TypeNode::Parameter { bound, .. } => open.push((bound.into(), member)),
            TypeNode::Path { class, name, bound } => {
                let bound = names.bound(Variable::Path { class, name, bound });
                open.extend(bound.map(|bound| (bound, member)));
            }
            _ if !within => {}
            TypeNode::List { element } => open.push((element, false)),
            TypeNode::Dict { key, value } => open.extend([(key, false), (value, false)]),
            TypeNode::Record { fields } => {
                open.extend(fields.iter().map(|(_, field)| (field, false)));
            }
            TypeNode::ConstructorApply { arguments, .. } => {
                open.extend(arguments.iter().map(|(_, argument)| (argument, false)));
            }
            TypeNode::SignatureMeet { members } => {
                open.extend(members.iter().map(|each| (each, false)));
            }
            TypeNode::SignatureApply { signature, pins } => {
                open.push((signature.into(), false));
                open.extend(pins.iter().map(|(_, pin)| (pin, true)));
            }
            TypeNode::Signature { schema, .. } => {
                for (_, declared) in schema.value_slots.iter() {
                    open.extend(declared.as_type().map(|declared| (declared, true)));
                }
            }
            _ => {}
        }
    }
    false
}

/// The closed bound of the head parameter a signature under `through` declares its value member
/// `name` at. `None` where it declares the member at any other type.
pub fn value_bound(
    types: &Chain<'_, '_, '_, '_>,
    through: Parametric,
    name: ValueSymbol,
) -> Option<KType> {
    let signature = match types.node(through) {
        TypeNode::Signature { .. } => types.concrete(through)?,
        TypeNode::SignatureApply { signature, .. } => signature,
        TypeNode::SignatureMeet { members } => {
            return (members.iter()).find_map(|member| value_bound(types, member, name));
        }
        _ => return None,
    };
    let TypeNode::Signature { schema, .. } = types.node(signature) else {
        return None;
    };
    let (_, declared) = schema.value_slots.iter().find(|(held, _)| *held == name)?;
    match types.node(declared.as_type()?) {
        TypeNode::Parameter { name, .. } => parameter_bound(types, signature, name),
        _ => None,
    }
}

/// Whether a signature under `through` declares its value member `name` at its head parameter
/// `label`.
pub fn declares_at(
    types: &Chain<'_, '_, '_, '_>,
    through: Parametric,
    name: ValueSymbol,
    label: TypeSymbol,
) -> bool {
    let signature = match types.node(through) {
        TypeNode::SignatureApply { signature, .. } => signature,
        TypeNode::SignatureMeet { members } => {
            return (members.iter()).any(|member| declares_at(types, member, name, label));
        }
        _ => match types.concrete(through) {
            Some(signature) => signature,
            None => return false,
        },
    };
    let TypeNode::Signature { schema, .. } = types.node(signature) else {
        return false;
    };
    (schema.value_slots.iter()).any(|(held, read)| {
        *held == name
            && (read.as_type()).is_some_and(|read| {
                matches!(types.node(read), TypeNode::Parameter { name, .. } if name == label)
            })
    })
}

/// The first of `pins` that is closed and lies outside the bound of the head parameter of
/// `signature` it pins, a view's carrier read at the bound it was sealed under
/// ([`pin_within_bound`]), with that pin and bound: an application no module fits. A pin over a
/// variable is the call's solve to check.
pub fn pin_outside_bound(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    signature: KType,
    pins: &[(BinderSymbol, Parametric)],
) -> Option<(BinderSymbol, KType, KType)> {
    pins.iter().find_map(|(name, pin)| {
        let BinderSymbol::Type(label) = name else {
            return None;
        };
        let closed = types.concrete(*pin)?;
        let within = pin_within_bound(types, scratch, signature, *label, *pin)?;
        let bound = parameter_bound(types, signature, *label)?;
        (!within).then_some((*name, closed, bound))
    })
}

/// The code kind `kind` needing `names`: `None` where `kind` is no code kind below `Code`.
pub fn needing(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    kind: KType,
    names: &[BinderSymbol],
) -> Option<KType> {
    kind.code_parent()?;
    Some(types.code_needing(scratch, kind, names))
}

/// `UNBUILT kind`: `None` where `kind` is neither `Code` nor a code kind below it.
pub fn unbuilt(types: &Chain<'_, '_, '_, '_>, kind: KType) -> Option<KType> {
    if kind != KType::ANY_CODE && kind.code_parent().is_none() {
        return None;
    }
    Some(types.code_unbuilt(kind))
}

/// The upper end of a construction of the closed `head`, from `built`: the constructed type;
/// `Any` where `head` constructs nothing; and the bare head where the payload fits or solves no
/// instance.
pub fn constructed_upper<T: Copy + Into<Parametric>>(
    head: KType,
    built: Result<Parametric, ConstructionRefused<T>>,
) -> Parametric {
    match built {
        Err(ConstructionRefused::NotConstructible(_)) => KType::ANY.into(),
        Ok(constructed) => constructed,
        Err(_) => head.into(),
    }
}

/// The signature the view itself carries: each of `sig`'s parameters a manifest member at what `to`
/// gives it, each manifest member, value slot and keyworded member at its declared type read under
/// `to`. A view's signature is a module's, so it has no parameters, and it fits the signature it
/// was ascribed to.
pub fn view_signature(
    sig: &SigSchema<'_>,
    to: Members<'_, TypeSymbol, KType>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> KType {
    let mut draft = SchemaDraft::new(scratch);
    for (name, _) in sig.parameters.iter().copied() {
        draft.insert_manifest(name, member(to, name).expect("every parameter is bound"));
    }
    for (name, fixed) in sig.manifest_members.iter().copied() {
        draft.insert_manifest(name, substitute_parameters(types, scratch, fixed, to));
    }
    for (name, declared) in sig.value_slots.iter().copied() {
        draft.insert_value_slot(name, substitute_parameters(types, scratch, declared, to));
    }
    for declared in sig.keyworded.iter().copied() {
        draft.push_keyworded(substitute_parameters(types, scratch, declared, to));
    }
    types.signature(scratch, draft)
}

/// The type every module under the closed `signature` declares its value member `name` at: a
/// signature's or an application's under its pins, a union's the join of its members', a meet's
/// the meet of what each member declaring it at a type it pins declares, and `Never`'s `Never`,
/// since no module reaches the read; the type above every module's member where it declares it
/// only over a head parameter it leaves unpinned, and `Any` only at a scheme, reads the run judges
/// by value. `None` where it declares no such member.
pub fn signature_value(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    signature: KType,
    name: ValueSymbol,
) -> Option<KType> {
    if signature == KType::NEVER {
        return Some(KType::NEVER);
    }
    match types.node(signature) {
        TypeNode::Union { members } => {
            let mut joined = BumpVec::with_capacity_in(members.len(), scratch);
            for each in members.iter() {
                joined.push(signature_value(types, scratch, each, name)?);
            }
            Some(types.union_of(scratch, &joined))
        }
        TypeNode::SignatureMeet { members } => {
            let (mut met, mut above) = (None, None);
            for each in members.iter() {
                let (held, read) = match declared_value(types, scratch, each, name) {
                    Declared::No => continue,
                    Declared::Unread(read) => (&mut above, read),
                    Declared::At(read) => (&mut met, read),
                };
                *held = Some(held.map_or(read, |held| {
                    crate::type_lattice::meet(types, scratch, held, read)
                }));
            }
            met.or(above)
        }
        _ => match declared_value(types, scratch, signature, name) {
            Declared::At(read) | Declared::Unread(read) => Some(read),
            Declared::No => None,
        },
    }
}

/// The lower end of a read of the value member `name` through a module under the closed
/// `signature`: what a retype to [`signature_value`]'s type re-stamps at, but `Never` where some
/// module declares the member at a scheme or over a head parameter it leaves unpinned, whose
/// [`signature_value`] is only a type above what each module holds there, so nothing is re-stamped
/// at it. `None` where it declares no such member.
pub fn signature_value_below(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    signature: KType,
    name: ValueSymbol,
) -> Option<KType> {
    let read = signature_value(types, scratch, signature, name)?;
    if value_unread(types, scratch, signature, name) {
        return Some(KType::NEVER);
    }
    types.concrete(crate::values::retyped_to(types, scratch, read.into()).lower)
}

/// Whether some module under the closed `signature` declares its value member `name` at a scheme
/// or over a head parameter it leaves unpinned, as [`signature_value`] reads it.
fn value_unread(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    signature: KType,
    name: ValueSymbol,
) -> bool {
    match types.node(signature) {
        TypeNode::Union { members } => {
            (members.iter()).any(|each| value_unread(types, scratch, each, name))
        }
        TypeNode::SignatureMeet { members } => (members.iter()).any(|each| {
            matches!(
                declared_value(types, scratch, each, name),
                Declared::Unread(_)
            )
        }),
        _ => matches!(
            declared_value(types, scratch, signature, name),
            Declared::Unread(_)
        ),
    }
}

/// The type member `label` the closed module type `module` reads where it is fit through the
/// closed `through`: where `through` — a signature, an application of one, or a meet with such a
/// part — names `label` a head parameter, the member piece the lattice's solve pins
/// ([`piece`]), which over a meet is the one type at which `module` fits every part declaring
/// it; otherwise the module's own member ([`own_member`]). Over a union of modules, the union of
/// each one's. `None` where the module does not fit or has no such member. The empty signature as
/// `through` reads the module's own member.
pub fn path_through(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    module: KType,
    label: TypeSymbol,
    through: KType,
) -> Option<KType> {
    if names_parameter(types, through, label) {
        return piece(types, scratch, module, PieceStep::Member { through, label });
    }
    if let TypeNode::Union { members } = types.node(module) {
        let mut each = BumpVec::with_capacity_in(members.len(), scratch);
        for held in members.iter() {
            each.push(own_member(types, scratch, held, label)?);
        }
        return Some(types.union_of(scratch, &each));
    }
    own_member(types, scratch, module, label)
}

/// Pin each piece variable of `group` in `solution`, a closed solution in group order, to the
/// piece of its base's entry, as the lattice's solve pins it ([`piece`]). The solution is a
/// selected call's, and selection admits a call only where each piece exists.
pub fn pin_pieces(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    group: Group<'_>,
    solution: &mut [KType],
) {
    for variable in 0..solution.len() {
        let Some((of, step)) = group.piece_of(variable) else {
            continue;
        };
        solution[variable] = piece(types, scratch, solution[of], step)
            .expect("a selected call's solution has each piece");
    }
}

/// The type member `label` the closed `module`, a signature, an application of one or a meet of
/// such, declares itself: the pin, where it is an application pinning `label`, else its manifest
/// member, read under the application's pins ([`under_pins`]); over a meet, the one type its parts
/// fix it at, as the lattice reads a meet's member ([`meet_member`]). A module held at a meet
/// carries each open part at the least pin it fits that part at, so where the parts fix `label`
/// apart it is the join of those types, where `module` fits every part there ([`shared_pin`]).
/// `None` where it declares no such member at a closed type, or a meet's parts have none.
fn own_member(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    module: KType,
    label: TypeSymbol,
) -> Option<KType> {
    if let Some(member) = meet_member(types, scratch, module, label, &mut |a, b| a == b) {
        return match member {
            MeetMember::Declared { fixed, .. } => fixed,
            MeetMember::Disagrees => shared_pin(types, scratch, module, label),
            _ => None,
        };
    }
    let (signature, pins) = match types.node(module) {
        TypeNode::SignatureApply { signature, pins } => (signature, Some(pins)),
        _ => (module, None),
    };
    if let Some(pin) = pins.and_then(|pins| pins.get(BinderSymbol::Type(label).symbol())) {
        return Some(pin);
    }
    let TypeNode::Signature { schema, .. } = types.node(signature) else {
        return None;
    };
    let fixed = member(schema.manifest_members, label)?;
    let mut held = BumpVec::new_in(scratch);
    held.extend(pins.iter().flat_map(|pins| pins.iter()));
    types.concrete(under_pins(types, scratch, signature, &held, fixed).0)
}

/// The join of the types the parts of the closed meet `module` fix `label` at, a pin or a manifest
/// member, where `module` fits every part pinned at it and no manifest member is another. `None`
/// otherwise.
fn shared_pin(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    module: KType,
    label: TypeSymbol,
) -> Option<KType> {
    let TypeNode::SignatureMeet { members } = types.node(module) else {
        return None;
    };
    let name = BinderSymbol::Type(label);
    let mut at = BumpVec::with_capacity_in(members.len(), scratch);
    at.extend((members.iter()).filter_map(|part| own_member(types, scratch, part, label)));
    let shared = types.union_of(scratch, &at);
    let mut parts = BumpVec::with_capacity_in(members.len(), scratch);
    parts.extend(members.iter().map(|part| match types.node(part) {
        TypeNode::SignatureApply { signature, pins } => {
            let mut shown = BumpVec::with_capacity_in(pins.len(), scratch);
            shown.extend(pins.iter().map(|(held, pin)| match held == name {
                true => (held, shared),
                false => (held, pin),
            }));
            types.signature_apply(scratch, signature, &shown)
        }
        _ => part,
    }));
    let met = types.signature_meet(scratch, &parts);
    if !fits(types, scratch, module, met) {
        return None;
    }
    match meet_member(types, scratch, met, label, &mut |a, b| a == b) {
        Some(MeetMember::Declared { fixed, .. }) => fixed,
        Some(_) => None,
        // One part lies under the rest, pinned alike.
        None => Some(shared),
    }
}

/// Whether the closed `through`, a signature or an application of one, names `label` a head
/// parameter, pinned or open; a meet, where some part does.
fn names_parameter(types: &Chain<'_, '_, '_, '_>, through: KType, label: TypeSymbol) -> bool {
    if let TypeNode::SignatureMeet { members } = types.node(through) {
        return (members.iter()).any(|part| names_parameter(types, part, label));
    }
    let signature = match types.node(through) {
        TypeNode::SignatureApply { signature, .. } => signature,
        _ => through,
    };
    matches!(types.node(signature), TypeNode::Signature { schema, .. }
        if member(schema.parameters, label).is_some())
}

/// The type read off the closed `held` through `chain`, each step a record's field or a module's
/// value member. `None` where a step names none at a type.
pub(super) fn module_at(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    held: KType,
    chain: &[ValueSymbol],
) -> Option<KType> {
    chain
        .iter()
        .try_fold(held, |held, step| match types.node(held) {
            TypeNode::Record { fields } => fields.get(step.symbol()),
            _ => member_declared(types, scratch, held, *step)?.as_type(),
        })
}

/// Why a path reading `label`, at `site`, off the closed `module` has no type: the module has no
/// such member, or no one type for it.
pub(super) fn missing_member(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    (module, label): (KType, TypeSymbol),
    site: Site,
) -> Elaboration {
    let (owner, name) = (module.into(), label.symbol());
    match meet_member(types, scratch, module, label, &mut |a, b| a == b) {
        None | Some(MeetMember::Absent) => Elaboration::NoSuchMember { owner, name, site },
        Some(_) => Elaboration::MemberDisagrees { owner, name, site },
    }
}

/// Whether the closed `held` fixes the signature of the module read off it through `chain`, each
/// step a record's field or a module's value member: one declared at a signature leaving a
/// parameter open may pin more in the module a run holds. Not where a meet declares it, whose
/// parts may pin apart.
pub fn fixes_member(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    held: KType,
    chain: &[ValueSymbol],
) -> bool {
    let read = module_at(types, scratch, held, chain);
    let (signature, pins) = match read.map(|read| (read, types.node(read))) {
        Some((read, TypeNode::Signature { .. })) => (read, None),
        Some((_, TypeNode::SignatureApply { signature, pins })) => (signature, Some(pins)),
        _ => return false,
    };
    matches!(types.node(signature), TypeNode::Signature { schema, .. }
    if schema.parameters.iter().all(|(name, _)| {
        pins.is_some_and(|pins| pins.get(BinderSymbol::Type(*name).symbol()).is_some())
    }))
}

/// What every module under the closed `signature` declares its value member `name` at, a scheme
/// included: a signature's or an application's under its pins, read whole, where it closes; any
/// other head's as [`signature_value`] reads it. `None` where it declares no such member.
pub fn member_declared(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    signature: KType,
    name: ValueSymbol,
) -> Option<DeclaredType<KType>> {
    if let TypeNode::Signature { .. } | TypeNode::SignatureApply { .. } = types.node(signature)
        && let Some(read) = declared_read(types, scratch, signature, name)
        && let Some(closed) = types.concrete_declared(read)
    {
        return Some(closed);
    }
    signature_value(types, scratch, signature, name).map(DeclaredType::Type)
}

/// The value member `name` the closed `signature`, a signature or an application of one, declares,
/// read under its pins: a parameter it leaves unpinned stays in the read. `None` where it declares
/// none.
fn declared_read(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    signature: KType,
    name: ValueSymbol,
) -> Option<DeclaredType<Parametric>> {
    let (declared, pins) = match types.node(signature) {
        TypeNode::SignatureApply { signature, pins } => (signature, Some(pins)),
        _ => (signature, None),
    };
    let TypeNode::Signature { schema, .. } = types.node(declared) else {
        return None;
    };
    let (_, read) = schema.value_slots.iter().find(|(held, _)| *held == name)?;
    let mut to = BumpVec::new_in(scratch);
    for (parameter, _) in schema.parameters.iter() {
        if let Some(pin) = pins.and_then(|pins| pins.get(BinderSymbol::Type(*parameter).symbol())) {
            to.push((*parameter, pin));
        }
    }
    Some(substitute_parameters(
        types,
        scratch,
        *read,
        Members::from_pairs(scratch, to),
    ))
}

/// What a signature or an application of one declares a value member at.
enum Declared {
    /// No such member.
    No,
    /// A scheme, or a type over a head parameter the application leaves unpinned: the type above
    /// every module's member, `Any` for a scheme.
    Unread(KType),
    /// This type.
    At(KType),
}

/// What the closed `signature`, a signature or an application of one, declares its value member
/// `name` at, under its pins.
fn declared_value(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    signature: KType,
    name: ValueSymbol,
) -> Declared {
    let Some(read) = declared_read(types, scratch, signature, name) else {
        return Declared::No;
    };
    // A parameter the application leaves unpinned stays in the read, which is then not closed.
    let Some(read) = read.as_type() else {
        return Declared::Unread(KType::ANY);
    };
    match types.concrete(read) {
        Some(read) => Declared::At(read),
        None => Declared::Unread(bound_above(types, scratch, read)),
    }
}

/// Whether every type at or above `lower` lies outside the closed `asked`, read off names no pin
/// changes: `lower` a signature, an application of one or a meet of those, and `asked` a record,
/// which no signature type fits, or a signature naming a value slot or a manifest member none of
/// `lower`'s schemas declares, which *fits* asks for by name. `false` for every other head, a
/// variable included, whose binding decides it.
pub fn signature_outside(types: &Chain<'_, '_, '_, '_>, lower: Parametric, asked: KType) -> bool {
    match types.node(asked) {
        TypeNode::Record { .. } => offered_declares(types, lower, &|_| true).is_some(),
        _ => signature_lacked(types, lower, asked).is_some(),
    }
}

/// The first member the closed signature `asked` declares, a value slot before a manifest member,
/// that none of `lower`'s schemas declares: what a refusal by [`signature_outside`] names. `None`
/// where `asked` is no signature, or `lower` is no signature, application of one or meet of those.
pub fn signature_lacked(
    types: &Chain<'_, '_, '_, '_>,
    lower: Parametric,
    asked: KType,
) -> Option<BinderSymbol> {
    let lacks = |declares: &dyn Fn(&SigSchema<'_>) -> bool| {
        offered_declares(types, lower, declares) == Some(false)
    };
    let TypeNode::Signature { schema: asked, .. } = types.node(asked) else {
        return None;
    };
    let value = (asked.value_slots.iter())
        .map(|(name, _)| *name)
        .find(|name| lacks(&|schema| member(schema.value_slots, *name).is_some()));
    let manifest = || {
        (asked.manifest_members.iter())
            .map(|(name, _)| *name)
            .find(|name| lacks(&|schema| member(schema.manifest_members, *name).is_some()))
    };
    (value.map(BinderSymbol::Value)).or_else(|| manifest().map(BinderSymbol::Type))
}

/// Whether `ty`, a signature, an application of one or a meet of those, declares no member `name`:
/// a value slot for a value name, a manifest member or head parameter for a type name. `false` for
/// any other head.
pub fn signature_lacks(types: &Chain<'_, '_, '_, '_>, ty: Parametric, name: BinderSymbol) -> bool {
    let declares = |schema: &SigSchema<'_>| match name {
        BinderSymbol::Value(value) => member(schema.value_slots, value).is_some(),
        BinderSymbol::Type(held) => {
            member(schema.manifest_members, held).is_some()
                || member(schema.parameters, held).is_some()
        }
        BinderSymbol::Registration(_) | BinderSymbol::Key(_) => true,
    };
    offered_declares(types, ty, &declares) == Some(false)
}

/// [`judge_by_class`] of `shaped` over `arguments`, each variable its pins name fixed first, judged
/// *never* also where some argument's lower
/// end lies outside its closed slot by the names a signature declares ([`signature_outside`]),
/// which no binding changes. Every load-time verdict over arguments reads it.
pub fn judge_signed<'x, 'tier: 'x>(
    types: &Chain<'tier, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    shaped: crate::scope::Shaped<'_>,
    arguments: &[Interval],
) -> Judged<'x> {
    let shape = shaped.ty;
    let arity = match shape {
        DeclaredType::Scheme(scheme) => scheme.group(types).bounds.len(),
        DeclaredType::Type(_) => 0,
    };
    let pins = shaped.pins.in_group(scratch, arity);
    let judged = judge_by_class(types, scratch, shape, pins, arguments);
    let mut slots = BumpVec::new_in(scratch);
    match shape {
        DeclaredType::Type(shape) => slots.extend(shape_slots(shape, types)),
        DeclaredType::Scheme(scheme) => slots.extend(scheme_slots(scheme, types)),
    }
    let outside = judged.verdict != Verdict::Never
        && slots.len() == arguments.len()
        && (slots.iter().zip(arguments)).any(|(slot, argument)| {
            types
                .concrete(*slot)
                .is_some_and(|slot| signature_outside(types, argument.lower, slot))
        });
    match outside {
        true => Judged {
            verdict: Verdict::Never,
            solve: SolveRecord {
                solved: None,
                reached: &[],
                report: None,
            },
        },
        false => judged,
    }
}

/// Whether some schema `ty` is built from declares a member, by `declares`: `ty` a signature, an
/// application of one or a meet of those. `None` for any other head.
fn offered_declares(
    types: &Chain<'_, '_, '_, '_>,
    ty: Parametric,
    declares: &dyn Fn(&SigSchema<'_>) -> bool,
) -> Option<bool> {
    match types.node(ty) {
        TypeNode::Signature { schema, .. } => Some(declares(&schema)),
        TypeNode::SignatureApply { signature, .. } => {
            offered_declares(types, signature.into(), declares)
        }
        TypeNode::SignatureMeet { members } => members.iter().try_fold(false, |any, member| {
            Some(any | offered_declares(types, member, declares)?)
        }),
        _ => None,
    }
}

/// The signature a view at `shown` carries, where `shown` is a signature or an application of one
/// pinning every head parameter: what [`view_signature`] gives its pins. `None` where a parameter
/// is left unpinned, or `shown` is no declared signature's application.
pub fn shown_view(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    shown: KType,
) -> Option<KType> {
    let (declared, pins) = match types.node(shown) {
        TypeNode::SignatureApply { signature, pins } => (signature, Some(pins)),
        _ => (shown, None),
    };
    let TypeNode::Signature { schema, .. } = types.node(declared) else {
        return None;
    };
    let mut to = BumpVec::with_capacity_in(schema.parameters.len(), scratch);
    for (name, _) in schema.parameters.iter() {
        let pin = pins.and_then(|pins| pins.get(BinderSymbol::Type(*name).symbol()))?;
        to.push((*name, pin));
    }
    Some(view_signature(
        &schema,
        Members::from_pairs(scratch, to.iter().copied()),
        types,
        scratch,
    ))
}
