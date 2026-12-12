//! The lattice's typed relations: every relation the rest of koan calls, over typed handles. Each
//! wraps the relation of the same name and says, where it wraps a result, why the result keeps its
//! handle's promise.
//!
//! The split is the point. The **order**, `join` and `meet` relate concrete types and nothing else,
//! so they take and return [`KType`]s. *Fits*, the unifier, and the ranking and judging relations
//! read parametric types — a variable by the rigid rule, a scheme by instantiation — so they take
//! [`Parametric`] or [`DeclaredType`] operands. Inside the lattice every relation runs over
//! [`Linked`] nodes: each function here enters its operands once and reads its result back as a
//! handle.

use crate::symbols::{BinderSymbol, TypeSymbol};
use bumpstorage::{BumpAllocator, BumpVec};

use super::chain::TypeChain;
use super::handle::{DeclaredType, Handle, KType, Naming, Parametric, Scheme, TypeHandle};
use super::lattice;
use super::node::{Group, PathClass, PieceStep, TypeNode, Variable};
use super::order;
use super::ranking::{self, Judged};
use super::schema::{self, Members};
use super::shape::Specificity;
use super::sig_relations::{self, FitsFailure, MeetMember, SolveRefused};
use super::stored::Linked;
use super::substitute::{self, Side};
use super::tiers::Habitat;
use super::unify::{self, Interval, SolveRecord};
use super::walk::Variance;

/// Each of `handles`' nodes, entered once into `scratch`.
fn enter_all<'s, 'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    handles: impl ExactSizeIterator<Item = Handle>,
) -> BumpVec<'s, Linked<'run>> {
    let mut nodes = BumpVec::with_capacity_in(handles.len(), scratch);
    nodes.extend(handles.map(|handle| types.enter(handle)));
    nodes
}

/// Whether `a` is below `b` in the one order: reflexive, transitive and antisymmetric over concrete
/// types, which hold no rigid variable. An opaque carrier is an atom of the order.
pub fn is_subtype_of<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    a: KType,
    b: KType,
) -> bool {
    order::is_subtype_of(types, scratch, a.linked(types), b.linked(types))
}

/// Whether `a` fits `b`: the order, but for the clauses that solve — a scheme through an
/// instance, a signature type through its members — and the rigid rule, under which a variable
/// lies under its bound and above only itself, `Never` and its lower end.
pub fn fits<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    a: impl Into<DeclaredType<Parametric>>,
    b: impl Into<DeclaredType<Parametric>>,
) -> bool {
    let (a, b) = (types.enter(a.into().raw()), types.enter(b.into().raw()));
    order::fits(types, scratch, a, b)
}

/// Whether the type a position carries fills the slot declared there — *fits*, read from the
/// slot's side.
pub fn satisfied_by<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    slot: impl Into<DeclaredType<Parametric>>,
    carried: impl Into<DeclaredType<Parametric>>,
) -> bool {
    let slot = types.enter(slot.into().raw());
    let carried = types.enter(carried.into().raw());
    order::satisfied_by(types, scratch, slot, carried)
}

/// The least upper bound of two concrete types: a concrete union of concrete members.
pub fn join<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    a: KType,
    b: KType,
) -> KType {
    KType::read(lattice::join(
        types,
        scratch,
        a.linked(types),
        b.linked(types),
    ))
}

/// The join of every type `iter` yields; `Never`, the join's identity, for none.
pub fn join_iter<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    iter: impl IntoIterator<Item = KType>,
) -> KType {
    KType::read(lattice::join_iter(
        types,
        scratch,
        iter.into_iter().map(|kt| kt.linked(types)),
    ))
}

/// The greatest lower bound of two concrete types. Every pair it reaches is concrete, so every node
/// it rebuilds is.
pub fn meet<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    a: KType,
    b: KType,
) -> KType {
    KType::read(lattice::meet_through_variables(
        types,
        scratch,
        a.linked(types),
        b.linked(types),
    ))
}

/// Solve `declared`'s group against one concrete argument per slot, class by class — what a
/// keyworded call admits by — each variable `pinned` names (in group order; empty for none) fixed
/// first: a variable a slot binds, at the type that slot's argument names. The solution in the
/// shape's group order; `None` when some class does not admit, when `declared` is not a shape, or
/// when the arguments are not one per slot.
///
/// Every contribution is part of a concrete argument and every bound and pin is concrete, so the
/// solution is.
pub fn admit_by_class<'ty, 's>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'s>,
    declared: DeclaredType<KType>,
    pinned: &[Option<KType>],
    arguments: &[KType],
) -> Option<&'s [KType]> {
    let nodes = enter_all(
        types,
        scratch,
        arguments.iter().map(|argument| argument.raw()),
    );
    let mut pins = BumpVec::with_capacity_in(pinned.len(), scratch);
    pins.extend(pinned.iter().map(|pin| pin.map(|pin| pin.linked(types))));
    let solution =
        ranking::admit_by_class(types, scratch, types.enter(declared.raw()), &pins, &nodes)?;
    Some(scratch.alloc_slice_fill_iter(solution.iter().map(|solved| KType::read(solved))))
}

/// Which slots of `declared` its group's solve reads: each typed at a variable its own priority
/// class is the first to mention and no slot binds. Empty for anything that is not a shape.
pub fn solving_slots<'ty, 's>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'s>,
    declared: DeclaredType<Parametric>,
) -> &'s [bool] {
    ranking::solving_slots(types, scratch, types.enter(declared.raw()))
}

/// Judge `declared` against one static type per slot, class by class: *never*, *always* or *maybe*,
/// beside each variable's interval. Each variable `pinned` names (in group order; empty for none)
/// is fixed first, at exactly its pin: a variable a slot binds, at the type that slot's argument
/// names, closed or rigid.
pub fn judge_by_class<'ty: 's, 's>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'s>,
    declared: DeclaredType<Parametric>,
    pinned: &[Option<Parametric>],
    arguments: &[Interval<Parametric>],
) -> Judged<'s> {
    let mut nodes = BumpVec::with_capacity_in(arguments.len(), scratch);
    nodes.extend(arguments.iter().map(|argument| argument.linked(types)));
    let mut pins = BumpVec::with_capacity_in(pinned.len(), scratch);
    pins.extend(pinned.iter().map(|pin| pin.map(|pin| pin.linked(types))));
    ranking::judge_by_class(types, scratch, types.enter(declared.raw()), &pins, &nodes)
}

/// The piece `step` of the closed `base`: what a call's solve pins a piece variable to once it
/// has solved the piece's base to `base` (README § A piece of another variable). A structural
/// piece is the projection's; a member piece is what `base` fits its signature at, where that fit
/// closes. `None` where `base` may lack the piece, where no call admits.
pub fn piece<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    base: KType,
    step: PieceStep,
) -> Option<KType> {
    let solved = ranking::piece(types, scratch, Group::EMPTY, base.linked(types), step)?;
    Some(KType::read(solved))
}

/// What the type member `label` of `meet`, a meet of signature types, is for the modules fitting
/// it ([`MeetMember`]), read off its parts alone: what [`piece`]'s member step through the meet
/// answers for each module. Two types the parts fix it at are one where `same` says so: by handle
/// where neither holds a variable, and over variables, as the caller decides it. `None` where
/// `meet` is no meet.
pub fn meet_member<'ty, N: Naming<'ty>>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    meet: N,
    label: TypeSymbol,
    same: &mut dyn FnMut(N, N) -> bool,
) -> Option<MeetMember<N>> {
    let TypeNode::SignatureMeet { members } = meet.linked(types).view() else {
        return None;
    };
    let parts = members.iter().copied();
    let mut same = |a: Linked<'ty>, b: Linked<'ty>| a == b || same(N::read(a), N::read(b));
    Some(
        match sig_relations::meet_member(types, scratch, parts, label, &mut same) {
            MeetMember::Declared {
                fixed,
                open,
                guaranteed,
            } => MeetMember::Declared {
                fixed: fixed.map(N::read),
                open,
                guaranteed,
            },
            MeetMember::Absent => MeetMember::Absent,
            MeetMember::Disagrees => MeetMember::Disagrees,
            MeetMember::Varies { guaranteed } => MeetMember::Varies { guaranteed },
        },
    )
}

/// `read`, a member type of the signature `signature`, under `pins`: each head parameter they pin
/// replaced by its pin, beside the first head parameter `read` reads that they leave open, which
/// each module fitting the application fixes at a type of its own. How a member is read through an
/// application, and a meet's manifest member ([`meet_member`]).
pub fn under_pins<'ty, S: Substitutable, B: TypeHandle>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    signature: KType,
    pins: &[(BinderSymbol, B)],
    read: S,
) -> (S, Option<TypeSymbol>) {
    let signature = signature.linked(types);
    let mut linked = BumpVec::with_capacity_in(pins.len(), scratch);
    linked.extend((pins.iter()).map(|(name, pin)| (*name, pin.linked(types))));
    let mut unpinned = None;
    let read = sealed::Substitutable::through(read, types, |node| {
        let (read, open) = sig_relations::under_pins(types, scratch, signature, &linked, node);
        unpinned = open;
        read
    });
    (read, unpinned)
}

/// Whether `pin` lies within the bound `signature`'s head parameter `label` was declared under, a
/// view's carrier read at the bound it was sealed under: what *fits* asks of each pin of an asked
/// application the offered side does not pin alike, since no module fits outside it. A pin over a
/// variable a call solves is the solve's to check. `None` where `signature` is no signature naming
/// `label` a head parameter.
pub fn pin_within_bound<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    signature: KType,
    label: TypeSymbol,
    pin: Parametric,
) -> Option<bool> {
    let TypeNode::Signature { schema, .. } = signature.linked(types).view() else {
        return None;
    };
    let parameter = types.enter(schema::member(schema.parameters, label)?.raw());
    let bound = schema::parameter_bound(parameter);
    Some(unify::within_head_bound(
        types,
        scratch,
        pin.linked(types),
        bound,
        &[],
    ))
}

/// One priority class's step over the slots a caller knows: each `(slot, argument)` of `slots`
/// admits the argument, jointly, in a collector over the group bounded by `bounds` with each
/// variable `pinned` names pinned — what an earlier class solved — then the collector solves. Each
/// interval is read over `slots`' positions, a point where `exact` (every argument one type)
/// and the solve is reproducible.
pub fn class_step<'s, 'ty: 's>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'s>,
    bounds: &[KType],
    pinned: &[Option<Parametric>],
    slots: &[(Parametric, Parametric)],
    exact: bool,
) -> SolveRecord<'s> {
    let bounds = enter_all(types, scratch, bounds.iter().map(|bound| bound.raw()));
    let mut entered = BumpVec::with_capacity_in(pinned.len(), scratch);
    entered.extend(pinned.iter().map(|to| to.map(|to| to.linked(types))));
    let mut pairs = BumpVec::with_capacity_in(slots.len(), scratch);
    pairs.extend(
        (slots.iter()).map(|(slot, argument)| (slot.linked(types), argument.linked(types))),
    );
    ranking::class_step(types, scratch, &bounds, &entered, &pairs, exact)
}

/// Whether `argument`'s lower end, read below its variables as [`judge_by_class`] reads it, lies
/// outside `slot`: every type the run can carry there lies outside it too.
pub fn lower_end_outside<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    argument: Interval<Parametric>,
    slot: impl Into<DeclaredType<Parametric>>,
) -> bool {
    let slot = types.enter(slot.into().raw());
    ranking::lower_end_outside(types, scratch, argument.lower.linked(types), slot)
}

/// Whether `a` strictly outranks `b` at `class`, as [`select_by_class`] eliminates by.
pub fn outranks<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    a: DeclaredType<Parametric>,
    b: DeclaredType<Parametric>,
    class: u16,
) -> bool {
    let (a, b) = (types.enter(a.raw()), types.enter(b.raw()));
    ranking::outranks(types, scratch, a, b, class)
}

/// The survivors of the class-by-class elimination over `shapes`, as indices into `shapes`.
pub fn select_by_class<'ty, 's>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'s>,
    shapes: &[DeclaredType<Parametric>],
) -> BumpVec<'s, usize> {
    let nodes = enter_all(types, scratch, shapes.iter().map(|shape| shape.raw()));
    ranking::select_by_class(types, scratch, &nodes)
}

/// Rank two candidates under one bucket key and ranking, lexicographically by class.
pub fn shape_specificity<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    a: DeclaredType<Parametric>,
    b: DeclaredType<Parametric>,
) -> Specificity {
    let (a, b) = (types.enter(a.raw()), types.enter(b.raw()));
    sig_relations::shape_specificity(types, scratch, a, b)
}

/// Whether `offered` fits every application `asked` holds — *fits* over two signature types.
pub fn sig_fits<'run: 's, 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    offered: impl Into<Parametric>,
    asked: impl Into<Parametric>,
) -> Result<(), FitsFailure<'run, 's>> {
    let offered = offered.into().linked(types);
    let asked = asked.into().linked(types);
    sig_relations::sig_fits(types, scratch, offered, asked)
}

/// `offered` fitted against the one application of `signature` with `pins`, and what that solves
/// each of `signature`'s head parameters to. A solution may hold the offered side's stand-ins for
/// its own unpinned parameters, so it is parametric.
pub fn fits_application<'run: 's, 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    offered: KType,
    signature: KType,
    pins: &[(BinderSymbol, KType)],
) -> Result<Members<'s, TypeSymbol, Parametric>, FitsFailure<'run, 's>> {
    let mut nodes = BumpVec::with_capacity_in(pins.len(), scratch);
    nodes.extend(pins.iter().map(|(name, pin)| (*name, pin.linked(types))));
    let (offered, signature) = (offered.linked(types), signature.linked(types));
    let solution = sig_relations::fits_application(types, scratch, offered, signature, &nodes)?;
    Ok(Members::from_pairs(
        scratch,
        solution
            .iter()
            .map(|(name, solved)| (*name, Parametric::read(solved))),
    ))
}

/// Rewrite every free `Quantified(i)` inside `kt` to `bindings[i]`. What a solved call applies to
/// a position it reads under its group.
pub fn substitute_quantified<'ty, B: TypeHandle>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    kt: Parametric,
    bindings: &[B],
) -> Parametric {
    let bindings = enter_all(types, scratch, bindings.iter().map(|binding| binding.raw()));
    Parametric::read(substitute::substitute_quantified(
        types,
        scratch,
        kt.linked(types),
        &bindings,
    ))
}

/// `scheme` at a solved call: its body, substituted through `bindings`, in the scheme's group
/// order. The body binds no group, so it is a [`Parametric`] — concrete where every binding is.
pub fn instantiate_quantified<'ty, B: TypeHandle>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    scheme: Scheme,
    bindings: &[B],
) -> Parametric {
    let bindings = enter_all(types, scratch, bindings.iter().map(|binding| binding.raw()));
    Parametric::read(substitute::instantiate_quantified(
        types,
        scratch,
        types.enter(scheme.raw()),
        &bindings,
    ))
}

/// *Fits*' instantiation clause for a function scheme, answering the least instance under
/// `wanted`, a function type, as a solve record in group order: unsolved where the scheme does not
/// fit `wanted`, and a variable no contribution reaches reported unreached. Each entry is a
/// contribution's join or meet, so a solution under a `T` is a `T`.
pub fn instance_under<'s, 'run: 's, T: TypeHandle>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    scheme: Scheme,
    wanted: T,
) -> SolveRecord<'s, T> {
    let scheme = types.enter(scheme.raw());
    sig_relations::instance_under(types, scratch, scheme, wanted.linked(types))
}

/// A call by name's solve of `group`, a function type's group, from closed arguments: each
/// variable `pinned` names (in group order; empty for none) pinned first, at the type a parameter
/// binding it names; then each `(declared, given, variance)` of `pairs` admitted jointly and the
/// group solved; then each piece variable pinned to the piece of its base's solution, and each
/// pair typed at a piece admitted again. The solve [`instance_under`] runs over a function type's
/// parameter and return pairs. A variable no pair reaches solves to its bound.
pub fn solve_by_name<'s, 'run: 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    group: Group<'_>,
    pinned: &[Option<KType>],
    pairs: &[(Parametric, KType, Variance)],
) -> Result<BumpVec<'s, KType>, SolveRefused> {
    let mut pins = BumpVec::with_capacity_in(pinned.len(), scratch);
    pins.extend(pinned.iter().map(|pin| pin.map(|pin| pin.linked(types))));
    let mut entered = BumpVec::with_capacity_in(pairs.len(), scratch);
    entered.extend((pairs.iter()).map(|(declared, given, variance)| {
        (declared.linked(types), given.linked(types), *variance)
    }));
    sig_relations::solve_pairs(types, scratch, group, &pins, &entered)
}

/// `kt` with every variable replaced by its bound. A parametric type holds no scheme, so every
/// variable in it is free and the result is concrete.
pub fn erase_rigid<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    kt: Parametric,
) -> KType {
    KType::read(substitute::erase_rigid(types, scratch, kt.linked(types)))
}

/// `kt` read from above with every variable at its two ends — the concrete type above every
/// instance. A parametric type holds no scheme, so every variable in it is read and the result is
/// concrete.
pub fn bound_above<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    kt: Parametric,
) -> KType {
    KType::read(substitute::bound_above(types, scratch, kt.linked(types)))
}

/// `scheme` read from above, each variable free in it — a lexical variable, a head parameter — at
/// its two ends. Its own group stays bound, so it is still a scheme, and holds no variable outside
/// that group.
pub fn scheme_bound_above<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    scheme: Scheme,
) -> Scheme {
    let node = substitute::bound_above(types, scratch, types.enter(scheme.raw()));
    super::handle::wrap(node.handle())
}

/// `kt` read through intervals: each free variable that `interval` answers for replaced by the end
/// `side` takes at its position; one it answers `None` for is kept. The interval `interval` answers
/// is entered where it is handed back. A scheme's own group sits under its binder, so a scheme
/// read through intervals keeps it and is still a scheme.
pub fn read_through<'ty, S: Substitutable>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    kt: S,
    side: Side,
    interval: &mut impl FnMut(Variable) -> Option<Interval<Parametric>>,
) -> S {
    sealed::Substitutable::through(kt, types, |node| {
        substitute::read_through(types, scratch, node, side, &mut |_, node| {
            interval(Variable::of(node)?.typed()).map(|ends| ends.linked(types))
        })
    })
}

/// What a substitution of lexical levels or head parameters keeps the kind of: a type that may
/// hold a variable stays one, and a scheme keeps its group, since no scheme captures a lexical
/// variable or a head parameter.
pub trait Substitutable: Copy + sealed::Substitutable {}

mod sealed {
    use super::{DeclaredType, Habitat, Linked, Parametric, Scheme, TypeChain, TypeHandle};
    use crate::types::handle::wrap;

    pub trait Substitutable {
        /// `self` rebuilt through `rebuild` over its node, its kind kept.
        fn through<'run>(
            self,
            types: &TypeChain<'run, impl Habitat<'run>>,
            rebuild: impl FnOnce(Linked<'run>) -> Linked<'run>,
        ) -> Self;
    }

    impl Substitutable for Parametric {
        fn through<'run>(
            self,
            types: &TypeChain<'run, impl Habitat<'run>>,
            rebuild: impl FnOnce(Linked<'run>) -> Linked<'run>,
        ) -> Self {
            wrap(rebuild(types.enter(self.raw())).handle())
        }
    }

    // A concrete type holds no variable a substitution binds, and a carrier's answer is
    // concrete, so a rebuild of one is concrete.
    impl Substitutable for super::KType {
        fn through<'run>(
            self,
            types: &TypeChain<'run, impl Habitat<'run>>,
            rebuild: impl FnOnce(Linked<'run>) -> Linked<'run>,
        ) -> Self {
            wrap(rebuild(types.enter(self.raw())).handle())
        }
    }

    impl Substitutable for Scheme {
        fn through<'run>(
            self,
            types: &TypeChain<'run, impl Habitat<'run>>,
            rebuild: impl FnOnce(Linked<'run>) -> Linked<'run>,
        ) -> Self {
            wrap(rebuild(types.enter(self.raw())).handle())
        }
    }

    impl Substitutable for DeclaredType<Parametric> {
        fn through<'run>(
            self,
            types: &TypeChain<'run, impl Habitat<'run>>,
            rebuild: impl FnOnce(Linked<'run>) -> Linked<'run>,
        ) -> Self {
            match self {
                DeclaredType::Type(kt) => DeclaredType::Type(kt.through(types, rebuild)),
                DeclaredType::Scheme(scheme) => {
                    DeclaredType::Scheme(scheme.through(types, rebuild))
                }
            }
        }
    }
}

impl Substitutable for Parametric {}
impl Substitutable for KType {}
impl Substitutable for Scheme {}
impl Substitutable for DeclaredType<Parametric> {}

/// `kt` with each path variable `binding` answers for replaced by its answer: a type a walk fixed,
/// read through its paths' resolutions.
pub fn substitute_paths<'ty, S: Substitutable>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    kt: S,
    binding: &mut impl FnMut(PathClass, TypeSymbol) -> Option<Parametric>,
) -> S {
    sealed::Substitutable::through(kt, types, |node| {
        substitute::substitute_paths(types, scratch, node, &mut |class, name| {
            binding(class, name).map(|answer| answer.linked(types))
        })
    })
}

/// `kt` with each opaque view's carrier `binding` answers for replaced by its answer: a view's
/// carriers read as what they hide over the module it is built over. `binding` is handed each
/// carrier `kt` holds, inside a signature or an application too.
pub fn substitute_carriers<'ty, S: Substitutable>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    kt: S,
    binding: &mut impl FnMut(KType) -> Option<KType>,
) -> S {
    sealed::Substitutable::through(kt, types, |node| {
        substitute::substitute_carriers(types, scratch, node, &mut |carrier| {
            binding(KType::read(carrier)).map(|answer| answer.linked(types))
        })
    })
}

/// `kt` with each head parameter `bindings` names replaced by its binding — how a signature's member
/// types are read under a module's solution, a view's mints or an application's pins.
pub fn substitute_parameters<'ty, S: Substitutable, B: TypeHandle>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    kt: S,
    bindings: Members<'_, TypeSymbol, B>,
) -> S {
    let bindings = Members::from_pairs(
        scratch,
        bindings
            .iter()
            .map(|(name, binding)| (*name, binding.linked(types))),
    );
    sealed::Substitutable::through(kt, types, |node| {
        substitute::substitute_parameters(types, scratch, node, bindings)
    })
}
