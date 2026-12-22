//! The laws.
//!
//! Every statement here is a property of the algebra, not a pin on a particular input: a rewrite of
//! any walk has these as its oracle. One chain per test thread, so handles generated inside one
//! law all name content the same table holds; each case brings its own scratch region, dropped with
//! the case.
//!
//! The order, join and meet are laws over concrete types, stated through the typed relations;
//! *fits* is stated over every generated type. The laws about the lattice's own machinery — the
//! unifier, ranking, substitution, interning — read their draws raw, as the lattice does.
//!
//! A law draws a case that meets its precondition by construction ([`super::generators`]); an
//! assertion a generator guarantees says so in its message. What remains is a `prop_assume!`, and
//! each config caps the rejects, so a law whose draws drift off their precondition fails loudly.

use proptest::prelude::*;
use proptest::strategy::ValueTree;

use super::RawSchemes;
use super::raw::RawRegistry;
use super::raw::ranking::{
    Verdict, admit_by_class, admit_by_class_fixing, admit_by_class_pinned, judge_by_class,
    solving_slots,
};
use super::raw::shape::{keys_equal, shape_classes, shape_of};
use super::raw::sig_relations::{admits_shape, shape_specificity, sig_fits};
use super::raw::signatures::{applications, applications_under, is_signature_type};
use super::raw::substitute::{
    Side, bound_above, collect_siblings, read_through, substitute_parameters, substitute_quantified,
};
use super::raw::unify::admits;
use super::raw::walk::{visit, visit_free_quantified};
use super::raw::{lattice, order};
use crate::symbols::{BinderSymbol, TypeSymbol};
use crate::types::chain::TypeChain;
use crate::types::handle::{DeclaredType, Handle, KType, Parametric, TypeHandle, wrap};
use crate::types::kind::KKind;
use crate::types::node::Binding as GroupBinding;
use crate::types::node::{DerivedId, Group, NodeSchema, PieceStep, Step, TypeNode, Variable};
use crate::types::ranking::STAND_IN_LEVEL;
use crate::types::schema::{Members, canonical_overloads, member, parameter_bound};
use crate::types::shape::{DispatchTokenElement, Specificity, shape_slots};
use crate::types::sig_relations::MeetMember;
use crate::types::tiers::{Agent, BumpHalf, Habitat};
use crate::types::typed::{
    fits, fits_application, instance_under, instantiate_quantified, is_subtype_of, join, meet,
    meet_member, pin_within_bound, satisfied_by, scheme_bound_above, solve_by_name,
};
use crate::types::unify::{Collector, Interval, SolveRecord, UnifyFailure};
use crate::types::walk::Variance;
use crate::types::walk::unary::Visit;
use crate::types::window::{RecursiveGroupWindow, RelativeSchema};
use bumpstorage::{Bump, BumpAllocator, BumpVec};

use super::generators::{
    Groups, Placement, Vocabulary, World, admitted_pair_with, adopted_with_unions_reversed,
    arb_admitted_pair, arb_any, arb_any_with, arb_argument_pair, arb_arguments,
    arb_bounded_head_chain, arb_chain, arb_concrete, arb_fits_chain, arb_function_type,
    arb_instance_chain, arb_lexical, arb_opaque, arb_ordered_pair, arb_over_head_parameter,
    arb_own_instance, arb_pinnable, arb_placement, arb_projection, arb_sealed_member,
    arb_shape_below, arb_shape_pair, arb_shape_type, arb_signature, arb_signature_type,
    arb_uninhabited_slot_chain, arb_uninhabited_slot_under_a_scheme, arb_wanted_instance, placed,
    under_with, with_scratch,
};

thread_local! {
    /// One live chain and one alphabet per test thread — proptest runs each `#[test]` on its
    /// own, so a law's generated handles all name content one table holds.
    static WORLD: World = World::new();
}

fn world() -> World {
    WORLD.with(|world| world.clone())
}

fn registry() -> std::rc::Rc<super::generators::WorldTypes> {
    world().types
}

/// A generated type at the standard depth.
fn one() -> BoxedStrategy<DeclaredType<Parametric>> {
    arb_any(world(), 3)
}

/// A generated concrete type at the standard depth: what the order, join and meet relate.
fn concrete() -> BoxedStrategy<KType> {
    arb_concrete(world(), 3)
}

/// A shallower concrete one, for the ternary laws over the concrete lattice.
fn small_concrete() -> BoxedStrategy<KType> {
    arb_concrete(world(), 2)
}

/// A generated expression shape. The laws whose subject is a shape draw from here rather than from
/// the whole vocabulary, where most draws would satisfy them vacuously.
fn shape() -> BoxedStrategy<DeclaredType<Parametric>> {
    arb_shape_type(world(), 3)
}

/// A generated signature type, for the laws whose subject is one.
fn signature_type() -> BoxedStrategy<KType> {
    arb_signature_type(world(), 3)
}

/// A generated function type, for the same reason [`shape`] exists: the laws about a binder's
/// group have nothing to say about a draw that is not one.
fn function() -> BoxedStrategy<DeclaredType<Parametric>> {
    arb_function_type(world(), 3)
}

/// A binder over a group of its own, over anything, nested binders included.
const BINDER: Vocabulary = Vocabulary {
    groups: Groups::Always,
    ..Vocabulary::ANY
};

/// A binder whose only variables are its own group's, and which nests no binder: its instance at
/// concrete bindings is concrete.
const CLOSED_BINDER: Vocabulary = Vocabulary {
    variables: false,
    groups: Groups::Outer,
};

/// A binder that may name lexical variables, and which nests no binder: its instance is concrete
/// once a run binds them.
const OPEN_BINDER: Vocabulary = Vocabulary {
    variables: true,
    groups: Groups::Outer,
};

/// The binary laws take the whole of whatever depth the tier asks for: the space two generated
/// types range over is the widest any law here draws from, and a thin sweep of it proves little.
///
/// A law may reject at most as many cases as it runs, so one whose draws meet its precondition
/// less than half the time fails with proptest's table of reasons rather than passing thinly.
fn binary() -> ProptestConfig {
    ProptestConfig {
        cases: crate::tests::case_share(1, 1),
        max_global_rejects: crate::tests::case_share(1, 1),
        ..ProptestConfig::default()
    }
}

/// [`binary`] for the laws whose precondition only a sixteenth to a seventh of their draws meet,
/// built as near as a generator can: a solve resting on a condition, which needs a group bound a
/// binding may break, an admission that reads no end, a binding where every condition holds, and
/// a scheme holding a piece. Twice the rejections a sixteenth needs, so the routine tier's few
/// cases do not run short.
fn sparse() -> ProptestConfig {
    ProptestConfig {
        max_global_rejects: crate::tests::case_share(32, 1),
        ..binary()
    }
}

/// [`binary`] for the laws whose draws meet their precondition almost always: a law may reject a
/// quarter as many cases as it runs, so a generator drifting off its precondition shows early.
fn strict() -> ProptestConfig {
    ProptestConfig {
        max_global_rejects: crate::tests::case_share(1, 4),
        ..binary()
    }
}

/// Three deep trees per case, so the ternary laws take three-eighths of the binary depth to land
/// near the same wall-clock — the ratio holds at whatever the tier sets, and so does the reject
/// budget's.
fn ternary() -> ProptestConfig {
    ProptestConfig {
        cases: crate::tests::case_share(3, 8),
        max_global_rejects: crate::tests::case_share(3, 8),
        ..ProptestConfig::default()
    }
}

// --- 1. Join and meet ---

proptest! {
    #![proptest_config(binary())]

    #[test]
    fn join_and_meet_are_commutative_and_idempotent(a in concrete(), b in concrete()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert_eq!(join(&types, scratch, a, b), join(&types, scratch, b, a));
        prop_assert_eq!(meet(&types, scratch, a, b), meet(&types, scratch, b, a));
        prop_assert_eq!(join(&types, scratch, a, a), a);
        prop_assert_eq!(meet(&types, scratch, a, a), a);
    }

    #[test]
    fn join_and_meet_absorb_each_other(a in concrete(), b in concrete()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert_eq!(join(&types, scratch, a, meet(&types, scratch, a, b)), a);
        prop_assert_eq!(meet(&types, scratch, a, join(&types, scratch, a, b)), a);
    }

    #[test]
    fn never_and_any_are_the_identities(a in concrete()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert_eq!(join(&types, scratch, a, KType::NEVER), a);
        prop_assert_eq!(meet(&types, scratch, a, KType::ANY), a);
    }
}

proptest! {
    #![proptest_config(ternary())]

    #[test]
    fn join_and_meet_are_associative(a in small_concrete(), b in small_concrete(), c in small_concrete()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert_eq!(
            join(&types, scratch, join(&types, scratch, a, b), c),
            join(&types, scratch, a, join(&types, scratch, b, c))
        );
        prop_assert_eq!(
            meet(&types, scratch, meet(&types, scratch, a, b), c),
            meet(&types, scratch, a, meet(&types, scratch, b, c))
        );
    }

}

// --- 2. The order ---

proptest! {
    #![proptest_config(binary())]

    #[test]
    fn the_order_is_reflexive_and_bounded(a in concrete()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(is_subtype_of(&types, scratch, a, a));
        prop_assert!(is_subtype_of(&types, scratch, KType::NEVER, a));
        prop_assert!(is_subtype_of(&types, scratch, a, KType::ANY));
    }

    #[test]
    fn the_order_is_antisymmetric((a, b) in arb_ordered_pair(world(), 3)) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(is_subtype_of(&types, scratch, a, b), "the pair is ordered");
        if is_subtype_of(&types, scratch, b, a) {
            prop_assert_eq!(a, b);
        }
    }

    #[test]
    fn the_order_agrees_with_join_and_meet(a in concrete(), b in concrete()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let below = is_subtype_of(&types, scratch, a, b);
        prop_assert_eq!(below, join(&types, scratch, a, b) == b);
        prop_assert_eq!(below, meet(&types, scratch, a, b) == a);
    }

    /// The rigid rule belongs to *fits*: the order relates concrete types only.
    #[test]
    fn below_a_rigid_variable_fit_itself_and_what_fits_its_lower_end(
        a in one(),
        b in arb_lexical(world()),
        same in any::<bool>(),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let b = DeclaredType::Type(b);
        let a = if same { b } else { a };
        let lower = types.node(b.raw()).rigid_lower().expect("a rigid variable has a lower end");
        prop_assert_eq!(
            fits(&types, scratch, a, b),
            a == b || fits(&types, scratch, a, lower)
        );
    }

    #[test]
    fn fits_is_reflexive(a in one()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(fits(&types, scratch, a, a));
    }

    #[test]
    fn fits_contains_the_order((a, b) in arb_ordered_pair(world(), 3)) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(is_subtype_of(&types, scratch, a, b), "the pair is ordered");
        prop_assert!(fits(&types, scratch, a, b));
        prop_assert!(satisfied_by(&types, scratch, b, a));
    }

    #[test]
    fn no_type_lies_below_two_family_tops(a in concrete()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let tops = [KType::ANY_VALUE, KType::ANY_TYPE, KType::ANY_CODE]
            .into_iter()
            .filter(|top| is_subtype_of(&types, scratch, a, *top))
            .count();
        prop_assert!(tops <= 1 || a == KType::NEVER, "a type lies below {} family tops", tops);
    }
}

proptest! {
    #![proptest_config(ternary())]

    #[test]
    fn the_order_is_transitive((a, b, c) in arb_chain(world(), 2)) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(is_subtype_of(&types, scratch, a, b), "the chain's first step is ordered");
        prop_assert!(is_subtype_of(&types, scratch, b, c), "the chain's second step is ordered");
        prop_assert!(is_subtype_of(&types, scratch, a, c));
    }

    #[test]
    fn fits_is_transitive((a, b, c) in arb_fits_chain(world(), 2)) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(fits(&types, scratch, a, b), "the chain's first step fits");
        prop_assert!(fits(&types, scratch, b, c), "the chain's second step fits");
        prop_assert!(fits(&types, scratch, a, c));
    }
}

proptest! {
    #![proptest_config(binary())]

    /// *Fits* is transitive through a written-order shape whose slot no value inhabits — a record
    /// type with a field at `Never`, bare, as a list's element or as a dict's value. A slot type no
    /// value inhabits stands for no call, as `Never` does, so the class walk solves no variable at
    /// it, though it must still fit its slot.
    #[test]
    fn fits_is_transitive_through_an_uninhabited_slot(
        (a, b, c) in arb_uninhabited_slot_chain(world()),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(fits(&types, scratch, b, c), "each slot of `c` lies under `b`'s");
        if fits(&types, scratch, a, b) {
            prop_assert!(fits(&types, scratch, a, c));
        }
    }

    /// *Fits* is transitive through a scheme to a shape whose slot no value inhabits: that slot
    /// fits the scheme's only where it fits the ground the scheme's variable is bounded by, so the
    /// walk never reads the scheme as wider than the ground shape below it.
    #[test]
    fn fits_is_transitive_through_a_scheme_to_an_uninhabited_slot(
        (a, b, c) in arb_uninhabited_slot_under_a_scheme(world()),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(fits(&types, scratch, a, b), "each slot of `b` lies under `a`'s");
        if fits(&types, scratch, b, c) {
            prop_assert!(fits(&types, scratch, a, c));
        }
    }
}

proptest! {
    #![proptest_config(binary())]

    /// The chains [`fits_is_transitive`] never draws: an opaque view's signature, a signature over
    /// a head parameter bounded as its carrier's source was, and a signature over another bound, a
    /// ground slot, or a parameter bounded by the slot's type, each slot holding the variable at a
    /// covariant or a contravariant position. A hidden bound read anywhere but a head's fit, or read
    /// there at a contravariant position, breaks the chain.
    #[test]
    fn fits_is_transitive_through_a_bounded_head_parameter(
        (a, b, c) in arb_bounded_head_chain(world()),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let fits = |a: KType, b: KType| sig_fits(&types, scratch, a.raw(), b.raw()).is_ok();
        prop_assert!(fits(a, b), "a view fits the signature its source fits");
        if fits(b, c) {
            prop_assert!(fits(a, c));
        }
    }

    /// The chains [`fits_is_transitive`] almost never draws: a binder, its instance at a least
    /// instance, and a type whose two positions take that instance apart.
    #[test]
    fn fits_is_transitive_through_an_instance((a, b, c) in arb_instance_chain(world())) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(fits(&types, scratch, a, b), "the binder fits its instance");
        prop_assert!(fits(&types, scratch, b, c), "the instance fits the split");
        prop_assert!(fits(&types, scratch, a, c), "the binder fits the split");
    }
}

/// An instance record's solution where every variable was reached: the instance the load makes.
fn fixed_instance<T: Copy>(record: SolveRecord<'_, T>) -> Option<&[T]> {
    record
        .solved
        .filter(|_| record.reached.iter().all(|reached| *reached))
        .map(|solved| solved.types)
}

proptest! {
    #![proptest_config(strict())]

    /// An instance is taken of a scheme exactly where the scheme fits the type it is wanted at:
    /// the door answers *fits*' instantiation clause, and only adds which instance.
    #[test]
    fn an_instance_exists_where_its_scheme_fits(
        (scheme, wanted) in prop_oneof![
            arb_wanted_instance(world(), 3, BINDER, Vocabulary::CLOSED),
            arb_wanted_instance(world(), 3, BINDER, Vocabulary::CONCRETE),
        ]
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let result = instance_under(&types, scratch, scheme, wanted);
        prop_assert_eq!(
            result.solved.is_none(),
            !fits(&types, scratch, scheme, wanted)
        );
    }

    /// A call by name solves a function scheme's group as *fits* does: handed the scheme's
    /// parameter and return pairs against a closed function type, the by-name door answers the
    /// instance [`instance_under`] takes there, pieces included, and refuses where it takes none.
    #[test]
    fn a_call_by_name_solves_as_an_instance_is_taken(
        (scheme, wanted) in arb_wanted_instance(world(), 3, CLOSED_BINDER, Vocabulary::CONCRETE)
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let wanted = types.concrete(wanted).expect("a concrete vocabulary's function is concrete");
        let instance = instance_under(&types, scratch, scheme, wanted).solved;
        let view = DeclaredType::<Parametric>::Scheme(scheme).view(&types);
        let (
            TypeNode::KFunction { params, ret },
            TypeNode::KFunction { params: given, ret: given_ret },
        ) = (view.body, types.node(wanted))
        else {
            unreachable!("a function scheme is wanted at a function type")
        };
        // A parameter the wanted type lacks is a misnamed call, which never reaches the solve.
        if params.keys().any(|name| given.get(name.symbol()).is_none()) {
            prop_assert!(instance.is_none());
            return Ok(());
        }
        let mut pairs: Vec<(Parametric, KType, Variance)> = (params.iter())
            .map(|(name, declared)| {
                (declared, given.get(name.symbol()).expect("checked"), Variance::Co)
            })
            .collect();
        pairs.push((ret, given_ret, Variance::Contra));
        let solved = solve_by_name(&types, scratch, view.group, &[], &pairs).ok();
        prop_assert_eq!(solved.as_deref(), instance.map(|solution| solution.types));
    }

    /// A least instance under a concrete type is concrete, and the instance it makes fits the type
    /// it was wanted at. *Fits*, not the order: a signature is ordered by its applications, so an
    /// instance returning a signature fits a wanted one that asks no member without lying under it.
    #[test]
    fn an_instance_fits_the_type_it_is_wanted_at(
        (scheme, wanted) in arb_own_instance(world(), 3, CLOSED_BINDER, Vocabulary::CONCRETE)
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let wanted = types.concrete(wanted).expect("a concrete scheme's ground instance is concrete");
        let solution = fixed_instance(instance_under(&types, scratch, scheme, wanted));
        prop_assume!(solution.is_some());
        let solution = solution.expect("assumed");
        let instance = types
            .concrete(instantiate_quantified(&types, scratch, scheme, solution))
            .expect("a concrete scheme's instance under a concrete type is concrete");
        prop_assert!(fits(&types, scratch, instance, wanted));
    }

    /// An instance made under a wanted type holding lexical variables holds at every run: with each
    /// lexical variable bound as a run binds it, the instance at the solution so bound fits the
    /// wanted type so bound, each entry lies within its variable's bound, and binding commutes with
    /// instantiating — the run's instance is the load's, bound.
    #[test]
    fn an_instance_over_lexical_variables_holds_at_every_binding(
        (scheme, wanted) in arb_own_instance(world(), 3, OPEN_BINDER, Vocabulary::CLOSED),
        draw in draw(),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let solution = fixed_instance(instance_under(&types, scratch, scheme, wanted));
        prop_assume!(solution.is_some());
        let solution = solution.expect("assumed");
        prop_assert!(
            !types.is_concrete(wanted.raw()),
            "an instance at lexical bindings names a lexical variable"
        );
        let bind = |kt: Handle| instance(&types, scratch, kt, &draw);
        let run_solution: Vec<Handle> = solution.iter().map(|each| bind(each.raw())).collect();
        let made = instantiate_quantified(&types, scratch, scheme, solution);
        let (run_made, run_wanted) = (bind(made.raw()), bind(wanted.raw()));
        // A scheme binding no nested group holds no variable a run leaves free.
        prop_assert!(
            types.is_concrete(run_made)
                && types.is_concrete(run_wanted)
                && run_solution.iter().all(|each| types.is_concrete(*each)),
            "a run binds every lexical variable"
        );
        prop_assert!(order::fits(&types, scratch, run_made, run_wanted));
        for (entry, bound) in run_solution.iter().zip(types.split(scheme.raw()).0.bounds) {
            prop_assert!(order::fits(&types, scratch, *entry, bound.raw()));
        }
        prop_assert_eq!(
            bind(instantiate_quantified(&types, scratch, scheme, &run_solution).raw()),
            run_made
        );
    }
}

// --- 3. Unions ---

proptest! {
    #![proptest_config(binary())]

    #[test]
    fn union_of_is_canonical(members in prop::collection::vec(concrete(), 1..5)) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let union = types.union_of(scratch, &members);
        let mut reversed = members.clone();
        reversed.reverse();
        prop_assert_eq!(union, types.union_of(scratch, &reversed));
        prop_assert_eq!(union, types.union_of(scratch, &[union]));
        // Flattening: wrapping the result in another union changes nothing.
        let mut nested = members.clone();
        nested.push(union);
        prop_assert_eq!(union, types.union_of(scratch, &nested));
        // Never is dropped and `Any` absorbs.
        let mut with_never = members.clone();
        with_never.push(KType::NEVER);
        prop_assert_eq!(union, types.union_of(scratch, &with_never));
        let mut with_any = members.clone();
        with_any.push(KType::ANY);
        prop_assert_eq!(KType::ANY, types.union_of(scratch, &with_any));
        // No member of a canonical union lies below the union of the others.
        if let TypeNode::Union { members: kept } = types.node(union) {
            for (index, member) in kept.iter().enumerate() {
                let others: Vec<KType> = kept
                    .iter()
                    .enumerate()
                    .filter(|(peer, _)| *peer != index)
                    .map(|(_, other)| other)
                    .collect();
                let rest = types.union_of(scratch, &others);
                prop_assert!(
                    !is_subtype_of(&types, scratch, member, rest),
                    "a canonical union kept a member below the rest",
                );
            }
        }
        // Every member is below the union, and the union is below anything all members are below.
        for member in &members {
            prop_assert!(is_subtype_of(&types, scratch, *member, union));
        }
    }
}

proptest! {
    #![proptest_config(binary())]

    #[test]
    fn a_union_holding_the_three_family_tops_is_any(
        members in prop::collection::vec(concrete(), 0..4),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let tops = [KType::ANY_VALUE, KType::ANY_TYPE, KType::ANY_CODE];
        let mut tops_last = members.clone();
        tops_last.extend(tops);
        prop_assert_eq!(types.union_of(scratch, &tops_last), KType::ANY);
        let mut tops_first = tops.to_vec();
        tops_first.extend(members.iter().rev());
        prop_assert_eq!(types.union_of(scratch, &tops_first), KType::ANY);
    }
}

// --- 4. Interning ---

proptest! {
    #![proptest_config(binary())]

    #[test]
    fn equal_content_interns_once(a in one(), b in one()) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert_eq!(types.list(a), types.list(a));
        prop_assert_eq!(types.dict(a, b), types.dict(a, b));
        // A node read back out and re-interned names the same handle.
        prop_assert_eq!(types.intern(scratch, types.enter(a).view()).handle(), a);
        prop_assert_eq!(types.intern(scratch, types.enter(b).view()).handle(), b);
    }

    /// The probe flags interning stores beside a node answer what a walk over the type would: a free
    /// quantifier reachable without crossing a shape's binder, any rigid variable reachable at all,
    /// anything parametric, a variable no scheme binds, an opaque carrier, the two porosity
    /// answers, and an opaque carrier
    /// reachable inside a signature too, each its definition.
    #[test]
    fn the_probe_flags_are_their_walks(declared in one()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let a = declared.raw();
        let quantified = visit(&types, scratch, a, &mut |_, node, _| match node {
            // Either binder's group is its own, so nothing under one is free here.
            _ if node.binds_quantifiers() => Visit::Skip,
            TypeNode::Quantified { .. } => Visit::Stop,
            _ => Visit::Descend,
        });
        let rigid = visit(&types, scratch, a, &mut |_, node, _| match node {
            TypeNode::Quantified { .. }
            | TypeNode::Lexical { .. }
            | TypeNode::Path { .. }
            | TypeNode::Derived { .. }
            | TypeNode::Parameter { .. } => Visit::Stop,
            _ => Visit::Descend,
        });
        // A quantified binder is parametric itself, as is every variable; a signature and a sealed
        // member are leaves to the walk.
        let parametric = visit(&types, scratch, a, &mut |_, node, _| match node {
            _ if node.binds_quantifiers() => Visit::Stop,
            TypeNode::Quantified { .. }
            | TypeNode::Lexical { .. }
            | TypeNode::Path { .. }
            | TypeNode::Derived { .. }
            | TypeNode::Parameter { .. } => Visit::Stop,
            _ => Visit::Descend,
        });
        // A variable no scheme binds, a scheme's body read too.
        let outside = visit(&types, scratch, a, &mut |_, node, _| match node {
            TypeNode::Lexical { .. }
            | TypeNode::Path { .. }
            | TypeNode::Derived { .. }
            | TypeNode::Parameter { .. }
            | TypeNode::Projection { .. } => Visit::Stop,
            _ => Visit::Descend,
        });
        // An opaque carrier is concrete, and no variable.
        let carrier = visit(&types, scratch, a, &mut |_, node, _| match node {
            TypeNode::Carrier { .. } => Visit::Stop,
            _ => Visit::Descend,
        });
        prop_assert_eq!(types.contains_quantified(a), quantified);
        prop_assert_eq!(types.contains_rigid(a), rigid);
        prop_assert_eq!(types.is_concrete(a), !parametric);
        prop_assert_eq!(types.contains_carrier(a), carrier);
        prop_assert_eq!(types.enter(a).contains_outside(), outside);
        let deep_carrier =
            deep_walk(&types, scratch, a, &|node| matches!(node, TypeNode::Carrier { .. }));
        prop_assert_eq!(types.enter(a).contains_deep_carrier(), deep_carrier);
        prop_assert!(!carrier || deep_carrier, "a carrier outside a signature is reachable");
        prop_assert_eq!(
            types.enter(a).contains_sibling(),
            deep_walk(&types, scratch, a, &|node| matches!(node, TypeNode::Sibling(_))),
        );
        prop_assert_eq!(types.is_porous(a), porous_walk(&types, a));
        prop_assert_eq!(types.is_exposing(a), exposing_walk(&types, a));
        // The checked conversion agrees: a scheme is never concrete, and a type is where no
        // variable is reachable from it.
        let concrete = match declared {
            DeclaredType::Type(kt) => types.concrete(kt).is_some(),
            DeclaredType::Scheme(_) => false,
        };
        prop_assert_eq!(concrete, !parametric);
    }

    /// A type holding a carrier lies under, or fits, a type only where that type is porous, over
    /// drawn pairs.
    #[test]
    fn a_carrier_lies_only_under_a_porous_type(
        a in concrete().prop_filter("holds a carrier", |a| registry().holds_carrier(*a)),
        b in concrete().prop_filter("holds no carrier", |b| !registry().holds_carrier(*b)),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        if order::is_subtype_of(&types, scratch, a, b) || order::fits(&types, scratch, a, b) {
            prop_assert!(types.is_porous(b), "a carrier reached a type that is not porous");
        }
    }

    /// The same law over a type built under a drawn one by widening it with a fresh carrier, so it
    /// cannot pass by the generators' luck in lining a pair up.
    #[test]
    fn widening_with_a_carrier_reaches_only_a_porous_type((a, b) in widened_with_a_carrier()) {
        let (world, types) = (world(), registry());
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(types.contains_carrier(a), "the move holds its carrier");
        prop_assert!(order::is_subtype_of(&types, scratch, a, b), "the move builds a type under b");
        prop_assert!(
            types.is_porous(b),
            "{} reached {}, which is not porous",
            crate::types::display_name(wrap::<Parametric>(a), &world.types, &world.symbols),
            crate::types::display_name(wrap::<Parametric>(b), &world.types, &world.symbols),
        );
    }

    /// Reading every carrier back as `Number` leaves none reachable, inside a signature or out.
    #[test]
    fn reading_every_carrier_back_leaves_none(declared in one()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let number = types.enter(KType::NUMBER.raw());
        let read = crate::types::substitute::substitute_carriers(
            &types,
            scratch,
            types.enter(declared.raw()),
            &mut |_| Some(number),
        );
        prop_assert!(!read.contains_deep_carrier());
    }
}

/// Reading carriers back holds at each placement a sibling takes, a scheme's group bound among
/// them, and the read-back is the type written at the answer: one type, one handle. The placements
/// are few, so each is checked once.
#[test]
fn a_carrier_reads_back_at_every_placement() {
    let (types, world) = (registry(), world());
    let bump = Bump::new();
    let scratch = &bump;
    let carrier = types.carrier(world.type_names[1], KType::ANY, crate::types::ContentKey(7));
    // A bound holds no carrier outside a signature.
    for placement in Placement::ALL
        .into_iter()
        .filter(|at| *at != Placement::InBound)
    {
        let held = placed(&*types, scratch, &world, carrier, placement);
        assert!(
            types.enter(held.raw()).contains_deep_carrier(),
            "a carrier placed {placement:?} is reachable"
        );
        let mut answer = |at: KType| (at == carrier).then_some(KType::NUMBER);
        let read = crate::types::typed::substitute_carriers(&*types, scratch, held, &mut answer);
        assert_eq!(
            read,
            placed(&*types, scratch, &world, KType::NUMBER, placement)
        );
    }
}

/// A symmetric tie settles without a search: eight variables under one bound, met only in one
/// union, take one branch rather than 8!, and a rebuild finds the same handle.
#[test]
fn a_symmetric_group_numbers_without_a_search() {
    let world = world();
    let types = &world.types;
    let names: Vec<TypeSymbol> = (0..8)
        .map(|index| {
            TypeSymbol::declared(&format!("Same{index}"), &world.symbols).expect("a Type token")
        })
        .collect();
    let bounds = vec![KType::NUMBER; names.len()];
    let build = |indices: &mut dyn Iterator<Item = usize>| {
        with_scratch(|scratch| {
            let vars: Vec<Handle> = indices
                .map(|index| types.quantified(index, KType::NUMBER).raw())
                .collect();
            let union = types.union_of(scratch, &vars);
            let params = [(world.binders[0], union)];
            (types.function_scheme_raw(scratch, &names, &bounds, &params, KType::NULL.raw())).0
        })
    };
    assert_eq!(build(&mut (0..8)), build(&mut (0..8).rev()));
}

/// A function scheme's draw whose variables occur only inside unions: each variable's bound (`Number`
/// or `Str`), and each position — the parameters, then the return — as a union of members, each a
/// form over one or two variables. Beside it, a permutation of the declaration order.
type SetOnly = (Vec<bool>, Vec<Vec<(u8, usize, usize)>>);

fn set_only_scheme() -> BoxedStrategy<(SetOnly, Vec<usize>)> {
    (2..=3usize)
        .prop_flat_map(|arity| {
            let member = (0..5u8, 0..arity, 0..arity);
            let position = prop::collection::vec(member, 2..=4);
            (
                (
                    prop::collection::vec(any::<bool>(), arity),
                    prop::collection::vec(position, 2..=3),
                ),
                Just((0..arity).collect::<Vec<_>>()).prop_shuffle(),
            )
        })
        .boxed()
}

/// [`set_only_scheme`]'s draw built with variable `i` declared at `permutation[i]`: a member is
/// the variable itself (form 0), its list (1), `FN :{x :i} -> j` (2), `DICT OF i j` (3) or
/// `:{x :i, y :j}` (4).
fn set_only_build(world: &World, (bounds, positions): &SetOnly, permutation: &[usize]) -> Handle {
    let types = &world.types;
    let bound = |number: bool| if number { KType::NUMBER } else { KType::STR };
    let vars: Vec<Handle> = (permutation.iter().zip(bounds))
        .map(|(at, number)| types.quantified(*at, bound(*number)).raw())
        .collect();
    let mut declared = vec![KType::NUMBER; bounds.len()];
    for (at, number) in permutation.iter().zip(bounds) {
        declared[*at] = bound(*number);
    }
    let (x, y) = (world.binders[0], world.binders[1]);
    with_scratch(|scratch| {
        let mut built: Vec<Handle> = (positions.iter())
            .map(|members| {
                let members: Vec<Handle> = (members.iter())
                    .map(|(form, i, j)| match form {
                        0 => vars[*i],
                        1 => types.list(vars[*i]),
                        2 => types.function_type(scratch, &[(x, vars[*i])], vars[*j]),
                        3 => types.dict(vars[*i], vars[*j]),
                        _ => types.record(scratch, &[(x, vars[*i]), (y, vars[*j])]),
                    })
                    .collect();
                types.union_of(scratch, &members)
            })
            .collect();
        let ret = built.pop().expect("the return is the last position");
        let params: Vec<(BinderSymbol, Handle)> =
            world.binders.iter().copied().zip(built).collect();
        let names = &world.type_names[..bounds.len()];
        types
            .function_scheme_raw(scratch, names, &declared, &params, ret)
            .0
    })
}

/// A drawn concrete type `b` beside the type [`under_with`] builds under it, holding a fresh
/// carrier; a draw no move reaches is redrawn.
fn widened_with_a_carrier() -> BoxedStrategy<(Handle, Handle)> {
    concrete()
        .prop_filter_map("no move reaches under the draw", |b| {
            let bump = Bump::new();
            under_with(&world(), &bump, b.raw()).map(|a| (a, b.raw()))
        })
        .boxed()
}

/// Whether `seek` holds at a node reachable from `root`, inside a signature or an application too:
/// the walk the two deep probe flags answer, entering a signature through the handles it holds.
fn deep_walk<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    root: Handle,
    seek: &impl Fn(&TypeNode<'run, Handle>) -> bool,
) -> bool {
    visit(types, scratch, root, &mut |at, node, _| match node {
        _ if seek(node) => Visit::Stop,
        TypeNode::Signature { .. } | TypeNode::SignatureApply { .. } => {
            let mut found = false;
            types.signature_handles(types.enter(at), &mut |held| {
                found = found || deep_walk(types, scratch, held.handle(), seek);
            });
            if found { Visit::Stop } else { Visit::Skip }
        }
        _ => Visit::Descend,
    })
}

/// [`TypeChain::porous`] by its definition, as a descent: whether a type minted at run, or one
/// built over it, can lie under or fit `kt`.
fn porous_walk<'ty>(types: &TypeChain<'ty, impl Habitat<'ty>>, kt: Handle) -> bool {
    let at = |child: Handle| porous_walk(types, child);
    match types.node(kt) {
        TypeNode::Any
        | TypeNode::AnyValue
        | TypeNode::Record { .. }
        | TypeNode::Signature { .. }
        | TypeNode::SignatureApply { .. }
        | TypeNode::SignatureMeet { .. }
        | TypeNode::Quantified { .. }
        | TypeNode::Lexical { .. }
        | TypeNode::Path { .. }
        | TypeNode::Derived { .. }
        | TypeNode::Projection { .. }
        | TypeNode::Parameter { .. }
        | TypeNode::DeferredReturn(_)
        | TypeNode::Sibling(_) => true,
        // An application lies under the bare family it applies.
        TypeNode::SetMember { kind, .. } => kind == KKind::TypeConstructor,
        TypeNode::List { element } => at(element),
        TypeNode::Dict { key, value } => at(key) || at(value),
        TypeNode::Union { members } => members.iter().any(at),
        // What lies under an application differs from it only in its arguments.
        TypeNode::ConstructorApply { arguments, .. } => arguments.values().any(at),
        TypeNode::Scheme { body, .. } => at(body),
        // A parameter or slot not typed `Any` admits a union with a minted type.
        TypeNode::KFunction { params, ret } => params.values().any(|p| p != Handle::ANY) || at(ret),
        TypeNode::ExpressionShape { elements, ret, .. } => elements.iter().any(
            |element| matches!(element, DispatchTokenElement::Slot(slot) if slot != Handle::ANY),
        ) || at(ret),
        _ => false,
    }
}

/// [`TypeChain::exposing`] by its definition, as a descent: whether a value seen at `kt` can
/// expose a part or payload of a type minted at run.
fn exposing_walk<'ty>(types: &TypeChain<'ty, impl Habitat<'ty>>, kt: Handle) -> bool {
    let part = |child: Handle| {
        exposing_walk(types, child)
            || (matches!(
                types.node(child),
                TypeNode::KFunction { .. }
                    | TypeNode::ExpressionShape { .. }
                    | TypeNode::Scheme { .. }
            ) && porous_walk(types, child))
    };
    match types.node(kt) {
        TypeNode::Any
        | TypeNode::AnyValue
        | TypeNode::OfKind(_)
        | TypeNode::Signature { .. }
        | TypeNode::SignatureApply { .. }
        | TypeNode::SignatureMeet { .. }
        | TypeNode::Quantified { .. }
        | TypeNode::Lexical { .. }
        | TypeNode::Path { .. }
        | TypeNode::Derived { .. }
        | TypeNode::Projection { .. }
        | TypeNode::Parameter { .. }
        | TypeNode::Carrier { .. }
        | TypeNode::DeferredReturn(_)
        | TypeNode::SetMember { .. }
        | TypeNode::Sibling(_) => true,
        TypeNode::Union { members } => porous_walk(types, kt) || members.iter().any(part),
        TypeNode::List { element } => part(element),
        TypeNode::Dict { key, value } => part(key) || part(value),
        TypeNode::Record { fields } => fields.values().any(part),
        TypeNode::ConstructorApply {
            constructor,
            arguments,
        } => part(constructor.raw()) || arguments.values().any(part),
        _ => false,
    }
}

// --- 5. Substitution ---

proptest! {
    #![proptest_config(binary())]

    /// A type reads a head parameter exactly where substituting it changes the type: a binding of
    /// a parameter it does not read leaves it whole, and one it reads moves it, read at a fresh
    /// carrier, which no other member absorbs.
    #[test]
    fn a_type_mentions_a_head_parameter_where_substituting_it_moves_it(
        (name, a) in arb_over_head_parameter(world(), 2),
        b in concrete(),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let substituted =
            |to: KType| substitute_parameters(&types, scratch, a, Members::from_pairs(scratch, [(name, to)]));
        if types.mentions_parameter(scratch, world().declared(a), name) {
            let fresh = types.carrier(name, KType::ANY, crate::types::ContentKey(u128::MAX));
            prop_assert_ne!(substituted(fresh), a);
        } else {
            prop_assert_eq!(substituted(b), a);
        }
    }

    /// What a view asks of a slot whose two sides read alike: whether a value of it can hand out a
    /// module at a signature leaving a head parameter of its own unpinned. A signature with a
    /// parameter does; a list and a function's return hand out what their part does, and a
    /// function's parameter hands out nothing.
    #[test]
    fn a_type_yields_an_unpinned_signature_through_covariant_positions_alone(
        t in prop_oneof![concrete(), arb_signature_type(world(), 2)],
        signature in arb_signature(world(), 2),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let x = world().binders[0];
        let yields = |kt: KType| types.yields_unpinned_signature(scratch, world().declared(kt.raw()));
        prop_assert_eq!(yields(types.list(t)), yields(t));
        prop_assert_eq!(yields(types.function_type(scratch, &[(x, KType::NUMBER)], t)), yields(t));
        prop_assert!(!yields(types.function_type(scratch, &[(x, t)], KType::NUMBER)));
        let TypeNode::Signature { schema, .. } = types.node(signature) else {
            unreachable!("a drawn signature is one");
        };
        prop_assert_eq!(yields(signature), !schema.parameters.is_empty());
    }

    #[test]
    fn substitution_of_nothing_is_the_identity(a in one(), b in one()) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert_eq!(substitute_quantified::<Handle>(&types, scratch, a, &[]), a);
        if !types.contains_quantified(a) {
            prop_assert_eq!(substitute_quantified(&types, scratch, a, &[b, b, b]), a);
        }
        let none: Members<'_, TypeSymbol, Handle> = Members::EMPTY;
        prop_assert_eq!(substitute_parameters(&types, scratch, a, none), a);
    }

    /// A type read through its variables' intervals from above lies over every instance of it, and
    /// read from below under every instance: what a load-time verdict over a variable rests on. An
    /// instance binds each lexical and path variable within its ends, as a run does, and any other
    /// at `Never`. A pin over a variable is read by its own rule, since the order compares pins by
    /// handle. A type holding a binder is not drawn: relating two of them runs the unifier, whose
    /// completeness is not this law's subject.
    #[test]
    fn reading_through_bounds_brackets_every_instance(
        a in arb_any_with(world(), 3, Vocabulary::CLOSED),
        draw in draw(),
    ) {
        let a = a.raw();
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let above = bound_above(&types, scratch, a);
        let below = read_through(&types, scratch, a, Side::Below, &mut |_, node| {
            Some(Variable::of(node)?.interval().raw())
        });
        prop_assert!(!types.contains_rigid(above));
        prop_assert!(!types.contains_rigid(below));
        prop_assert!(order::is_subtype_of(&types, scratch, a, above));
        let lowest = [KType::NEVER; 8];
        let bound = instance(&types, scratch, a, &draw);
        let instance = substitute_quantified(&types, scratch, bound, &lowest);
        prop_assert!(order::is_subtype_of(&types, scratch, instance, above));
        prop_assert!(order::is_subtype_of(&types, scratch, below, instance));
    }

    /// A type read at the lower ends of its variables fits itself read at their upper ends, a
    /// nested binder included: the two readings of one slot the judge compares before any call.
    /// Over a binder *fits* is the unifier's instantiation clause, so this law draws one against
    /// itself where the one above draws none.
    #[test]
    fn a_type_read_below_its_variables_fits_itself_read_above(a in one()) {
        let a = a.raw();
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let below = read_through(&types, scratch, a, Side::Below, &mut |_, node| {
            Some(Variable::of(node)?.interval().raw())
        });
        let above = bound_above(&types, scratch, a);
        prop_assert!(order::fits(&types, scratch, below, above));
    }

    /// A pin over a call's own variable, with nothing else reaching it, solves it at what the
    /// carried module fixes: its own pin where it applies the signature pinning the parameter, else
    /// what its least fit to the signature solves the parameter to, which it then fits at. A fit whose solution names one of
    /// the module's own unpinned parameters, or a rigid variable it holds only inside its
    /// signature, fixes nothing, and no fit admits nothing.
    #[test]
    fn a_pin_over_a_variable_solves_it_at_the_fit(
        (signature, name, offered) in arb_pinnable(world()),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let parameter = BinderSymbol::Type(name);
        let variable = types.quantified(0, KType::ANY);
        let declared =
            types.signature_apply::<Parametric>(scratch, signature, &[(parameter, variable)]);
        let mut collector = Collector::<Handle>::new(&types, scratch, &[KType::ANY]);
        let admitted =
            admits(&types, scratch, declared.raw(), offered.raw(), Variance::Co, &mut collector);
        let solved = match admitted {
            Ok(()) => collector.solve(&types).ok().map(|solution| solution[0]),
            Err(_) => None,
        };
        let pins: Vec<Handle> = applications(&types, scratch, offered.raw())
            .expect("a signature type")
            .iter()
            .filter(|application| application.signature.handle() == signature.raw())
            .filter_map(|application| application.pin(name.symbol()))
            .map(|pin| pin.handle())
            .collect();
        let expected = match pins.first() {
            Some(first) => {
                prop_assume!(pins.iter().all(|pin| pin == first));
                Some(*first)
            }
            None => match fits_application(&types, scratch, offered, signature, &[]) {
                // A stand-in for one of the module's own parameters is a lexical variable at a
                // level far past every one the world draws. A rigid variable the module holds only
                // inside its signature is one no binding reaches there.
                Ok(solution) => member(solution, name).map(|solved| solved.raw()).filter(|solved| {
                    let rigid = |node: &TypeNode<'_, _>| {
                        matches!(node, TypeNode::Lexical { .. } | TypeNode::Path { .. } | TypeNode::Derived { .. })
                    };
                    let mut reached = Vec::new();
                    visit(&types, scratch, offered.raw(), &mut |at, node, _| {
                        if rigid(node) {
                            reached.push(at);
                        }
                        Visit::Descend
                    });
                    !visit(&types, scratch, *solved, &mut |at, node, _| match *node {
                        TypeNode::Lexical { level, .. } if level >= STAND_IN_LEVEL / 2 => Visit::Stop,
                        _ if rigid(node) && !reached.contains(&at) => Visit::Stop,
                        _ => Visit::Descend,
                    })
                }),
                Err(_) => None,
            },
        };
        prop_assert_eq!(solved, expected);
        if let Some(solved) = solved {
            let at = types.signature_apply::<Handle>(scratch, signature, &[(parameter, solved)]);
            prop_assert!(order::fits(&types, scratch, offered.raw(), at));
        }
    }

    /// A pin over a variable admits every type the offered side fits the signature at, beside
    /// what else reaches the variable: with a ground `other` contributed below it, a solve lies
    /// above `other` where the offered type fits the signature pinned at it, and there is one
    /// wherever its least fit fixes the parameter and some ground above `other` and within the
    /// parameter's bound is a type the offered type fits the signature at.
    #[test]
    fn a_pin_over_a_variable_admits_every_type_its_fit_does(
        (signature, name, offered) in arb_pinnable(world()),
        other in 0..world().grounds().len(),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let grounds = world().grounds();
        let other = grounds[other];
        let parameter = BinderSymbol::Type(name);
        let variable = types.quantified(0, KType::ANY);
        let declared =
            types.signature_apply::<Parametric>(scratch, signature, &[(parameter, variable)]);
        let mut collector = Collector::<Handle>::new(&types, scratch, &[KType::ANY]);
        let admitted =
            admits(&types, scratch, declared.raw(), offered.raw(), Variance::Co, &mut collector)
                .and_then(|()| {
                    admits(&types, scratch, variable.raw(), other.raw(), Variance::Co, &mut collector)
                });
        let solved = match admitted {
            Ok(()) => collector.solve(&types).ok().map(|solution| solution[0]),
            Err(_) => None,
        };
        let fits_at = |at: Handle| {
            let pinned = types.signature_apply::<Handle>(scratch, signature, &[(parameter, at)]);
            order::fits(&types, scratch, offered.raw(), pinned)
        };
        if let Some(solved) = solved {
            prop_assert!(fits_at(solved), "the offered type does not fit at the solve");
            prop_assert!(
                order::is_subtype_of(&types, scratch, other.raw(), solved),
                "the solve lies below what reached the variable"
            );
        }
        let TypeNode::Signature { schema, .. } = types.node(signature.raw()) else {
            unreachable!("a declared signature")
        };
        let bound = parameter_bound(types.enter(member(schema.parameters, name).expect("its parameter").raw()));
        let within = |at: Handle| {
            order::is_subtype_of(&types, scratch, other.raw(), at)
                && order::is_subtype_of(&types, scratch, at, bound.handle())
        };
        let above = grounds.iter().any(|at| within(at.raw()) && fits_at(at.raw()));
        // A least fit naming a variable the offered type holds only inside a signature fixes
        // nothing ([`fits_at_open`](crate::types::sig_relations::fits_at_open)).
        let fixes = crate::types::sig_relations::fits_at_open(
            &types,
            scratch,
            types.enter(offered.raw()),
            types.enter(signature.raw()),
            &[],
        )
        .is_some();
        prop_assert!(
            !(above && fixes) || solved.is_some(),
            "a type the offered type fits at above `other` has no solve"
        );
    }

    /// A pin over a union of two of the group's variables solves each where a pin over one alone
    /// solves it, whichever order the union stores its members in: both members admit the point
    /// the carried side fixes, neither is more specific, so both keep their contributions.
    #[test]
    fn a_pin_over_a_union_of_variables_solves_each_at_the_fit(
        (signature, name, offered) in arb_pinnable(world()),
    ) {
        let world = world();
        let types = &world.types;
        let bump = Bump::new();
        let scratch = &bump;
        let parameter = BinderSymbol::Type(name);
        let pinned_at = |pin: Parametric| {
            types.signature_apply::<Parametric>(scratch, signature, &[(parameter, pin)]).raw()
        };
        let alone = solved_over(types, scratch, pinned_at(types.quantified(0, KType::ANY)), offered.raw(), &[KType::ANY]);
        let both = types.union_of(scratch, &[types.quantified(0, KType::ANY), types.quantified(1, KType::ANY)]);
        let declared = pinned_at(both);
        let expected = alone.map(|solved| vec![solved[0], solved[0]]);
        prop_assert_eq!(solved_over(types, scratch, declared, offered.raw(), &[KType::ANY, KType::ANY]), expected.clone());
        let region = Bump::new();
        let there = beside(&world, &region);
        there.adopt(world.branch(), offered);
        adopted_with_unions_reversed(&world, &there, scratch, declared);
        prop_assert_eq!(solved_over(&there, scratch, declared, offered.raw(), &[KType::ANY, KType::ANY]), expected);
    }

    /// No module fits a signature pinned outside its parameter's bound: a type fits an application
    /// so pinned only where it lies under it in the order, holding that very pin.
    #[test]
    fn a_pin_outside_its_bound_fits_by_the_order_alone(
        (signature, name, offered) in arb_pinnable(world()),
        pin in 0..world().grounds().len(),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let pin = world().grounds()[pin];
        let asked =
            types.signature_apply::<KType>(scratch, signature, &[(BinderSymbol::Type(name), pin)]);
        let TypeNode::Signature { schema, .. } = types.node(signature.raw()) else {
            unreachable!("a declared signature")
        };
        let bound = parameter_bound(types.enter(member(schema.parameters, name).expect("its parameter").raw()));
        let within = pin_within_bound(&types, scratch, signature, name, pin.into());
        prop_assert_eq!(within, Some(order::is_subtype_of(&types, scratch, pin.raw(), bound.handle())));
        if within == Some(false) {
            prop_assert_eq!(
                fits(&types, scratch, offered, asked),
                is_subtype_of(&types, scratch, offered, asked),
                "a type fits a signature pinned outside its bound, and not by the order"
            );
        }
    }

    /// A pin is read within its parameter's bound at the bound a view's carrier was sealed under.
    /// A view — a module whose slot holds a carrier where the parameter was — fits the signature
    /// pinned at its carrier exactly where the bound the carrier was sealed under lies within the
    /// parameter's. A pin over a variable is solved wherever the view fits the signature, at a pin
    /// the view fits at, though the carrier lies under `Any` alone: so a variable bounded as the
    /// parameter is, whose body reads that bound, is never solved to the carrier.
    #[test]
    fn a_pin_at_a_carrier_reads_the_bound_it_was_sealed_under(
        (signature, name, _) in arb_pinnable(world()),
        met in 0..world().grounds().len(),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let met = world().grounds()[met];
        let parameter = BinderSymbol::Type(name);
        let TypeNode::Signature { schema, .. } = types.node(signature.raw()) else {
            unreachable!("a declared signature")
        };
        let bound: KType = wrap(
            parameter_bound(types.enter(member(schema.parameters, name).expect("its parameter").raw()))
                .handle(),
        );
        let carrier = types.carrier(name, met, crate::types::ContentKey(7));
        let (slot, declared) = schema.value_slots[0];
        let view = {
            let sealed = Members::from_pairs(scratch, [(name, carrier)]);
            let mut draft = crate::types::SchemaDraft::new(scratch);
            let read = substitute_parameters(&types, scratch, declared.raw(), sealed);
            draft.insert_value_slot(slot, world().declared(read));
            types.signature(scratch, draft)
        };
        let pinned_at = |pin: Handle| {
            types.signature_apply::<Handle>(scratch, signature, &[(parameter, pin)])
        };
        let sealed_within = is_subtype_of(&types, scratch, met, bound);
        prop_assert_eq!(
            pin_within_bound(&types, scratch, signature, name, carrier.into()),
            Some(sealed_within),
            "a carrier is not read at the bound it was sealed under"
        );
        prop_assert_eq!(
            order::fits(&types, scratch, view.raw(), pinned_at(carrier.raw())),
            sealed_within,
            "a view fits its signature pinned at its carrier where its sealed bound does not"
        );
        let over = |variable: KType| {
            let declared = pinned_at(types.quantified(0, variable).raw());
            solved_over(&types, scratch, declared, view.raw(), &[variable]).map(|solved| solved[0])
        };
        let solved = over(KType::ANY);
        prop_assert_eq!(
            solved.is_some(),
            order::fits(&types, scratch, view.raw(), signature.raw()),
            "a pin over a variable is not solved where the view fits the signature"
        );
        if let Some(solved) = solved {
            prop_assert!(
                order::fits(&types, scratch, view.raw(), pinned_at(solved)),
                "the view does not fit at the solve"
            );
        }
        prop_assert!(
            over(bound) != Some(carrier.raw()) || bound == KType::ANY,
            "a variable under the parameter's bound is solved to a carrier outside it"
        );
    }
}

proptest! {
    #![proptest_config(binary())]

    /// A projection bound at its base is the binding's piece: substituting a binding of the base
    /// variable, drawn within its ends as a run binds one, gives what the door answers over that
    /// binding at the same steps, and it lies between the projection's two ends.
    #[test]
    fn a_projection_over_a_binding_is_its_piece(
        projection in arb_projection(world()),
        drawn in concrete(),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let projection = projection.raw();
        let TypeNode::Projection { lower: ends_lower, bound: ends_bound, .. } = types.node(projection)
        else {
            return Ok(());
        };
        // The steps from the base out, and the base lexical variable.
        let mut steps = Vec::new();
        let mut at = projection;
        while let TypeNode::Projection { base, step, .. } = types.node(at) {
            steps.push(step);
            at = base;
        }
        let (lower, bound) = types.node(at).rigid_lower().zip(types.node(at).rigid_bound())
            .expect("a projection's base is a rigid variable or a projection");
        let binding = join(&types, scratch, lower, meet(&types, scratch, bound, drawn));
        prop_assert!(
            matches!(types.node(at), TypeNode::Lexical { .. } | TypeNode::Derived { .. }),
            "a projection's base is a lexical variable, a derived name or a projection",
        );
        let substituted = read_through(&types, scratch, projection, Side::Above, &mut |kt, _| {
            (kt == at).then(|| Interval::point(binding.raw()))
        });
        let mut piece = Parametric::from(binding);
        for step in steps.iter().rev() {
            piece = types
                .projection(scratch, piece, *step)
                .expect("every binding has the piece");
        }
        prop_assert_eq!(substituted, piece.raw());
        prop_assert!(order::is_subtype_of(&types, scratch, ends_lower.raw(), substituted));
        prop_assert!(order::is_subtype_of(&types, scratch, substituted, ends_bound.raw()));
    }

    /// A projection read through a point interval its base's bound does not hold reads as its own
    /// end, and nothing panics: the binding may lack the piece, and the projection's end lies around
    /// every binding's piece. Where the binding has the piece at every step, it reads as that piece.
    #[test]
    fn a_projection_read_past_its_bound_is_its_own_end(
        projection in arb_projection(world()),
        drawn in concrete(),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let projection = projection.raw();
        let TypeNode::Projection { bound: ends_bound, .. } = types.node(projection) else {
            return Ok(());
        };
        let mut steps = Vec::new();
        let mut at = projection;
        while let TypeNode::Projection { base, step, .. } = types.node(at) {
            steps.push(step);
            at = base;
        }
        let read = read_through(&types, scratch, projection, Side::Above, &mut |kt, _| {
            (kt == at).then(|| Interval::point(drawn.raw()))
        });
        let mut piece = Some(Parametric::from(drawn));
        for step in steps.iter().rev() {
            piece = piece.and_then(|piece| types.projection(scratch, piece, *step));
        }
        prop_assert_eq!(read, piece.map_or(ends_bound.raw(), |piece| piece.raw()));
    }

    /// The door's answers are canonical: a projection it answers is over a variable — never over
    /// a composite or a union, which it reads through — with ends that do not meet and a bound
    /// above `Never`; and where it answers a variable's piece, the variable's two ends have that
    /// piece too, so no binding lacks it.
    #[test]
    fn a_projection_is_canonical(a in one()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let Some(a) = a.as_type() else {
            return Ok(());
        };
        let variable = types.node(a.raw()).rigid_interval();
        let world = world();
        let steps = [Step::Element, Step::Key, Step::Value]
            .into_iter()
            .chain(world.binders.iter().map(|name| Step::Field(*name)));
        for step in steps {
            let answer = types.projection(scratch, a, step);
            if let Some(answer) = answer
                && let TypeNode::Projection { base, lower, bound, .. } = types.node(answer.raw())
            {
                let over_a_variable = matches!(
                    types.node(base),
                    TypeNode::Lexical { .. } | TypeNode::Derived { .. } | TypeNode::Projection { .. }
                );
                prop_assert!(over_a_variable, "a projection is over a variable");
                prop_assert_ne!(lower, bound, "a projection whose ends meet is their point");
                prop_assert_ne!(bound, KType::NEVER);
            }
            if types.is_concrete(a.raw()) {
                prop_assert!(answer.is_none_or(|answer| types.is_concrete(answer.raw())));
            }
            match (variable, answer) {
                (Some(ends), Some(_)) if matches!(
                    types.node(a.raw()),
                    TypeNode::Lexical { .. } | TypeNode::Projection { .. }
                ) => {
                    prop_assert!(types.projection(scratch, ends.upper.into(), step).is_some());
                    prop_assert!(types.projection(scratch, ends.lower.into(), step).is_some());
                }
                _ => {}
            }
        }
    }
}

// --- 6. Shapes ---

proptest! {
    #![proptest_config(strict())]

    /// Re-minting a shape through its scheme door with the group it already carries returns the
    /// very handle: the group order is idempotent.
    #[test]
    fn interning_a_shapes_own_content_is_a_fixed_point(a in shape()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let view = a.view(&types);
        if let TypeNode::ExpressionShape {
            elements,
            classes,
            ret,
        } = view.body
        {
            let elements: Vec<_> = elements.iter().collect();
            let again = types.shape_scheme(
                scratch,
                view.group.names,
                view.group.bounds,
                view.group.binding,
                &elements,
                classes.copied_into(scratch),
                ret,
            ).expect("a group the door admits");
            prop_assert_eq!(again.handle, a);
        }
    }

    /// Every occurrence of a shape's own variable carries the bound the shape stores for it.
    #[test]
    fn a_shape_stores_the_bounds_its_occurrences_carry(a in shape()) {
        let a = a.raw();
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let stored = types.split(a).0.bounds;
        let mut carried: Vec<Option<KType>> = vec![None; stored.len()];
        visit(&types, scratch, a, &mut |_, node, context| match *node {
            TypeNode::Quantified { index, bound } if context.binder_depth() == 1 => {
                if let Some(slot) = carried.get_mut(index) {
                    *slot = Some(bound);
                }
                Visit::Skip
            }
            // A nested group's variables are its own.
            _ if node.binds_quantifiers() && context.binder_depth() > 0 => Visit::Skip,
            _ => Visit::Descend,
        });
        for (index, bound) in stored.iter().enumerate() {
            prop_assert!(carried[index].is_none_or(|carried| carried == *bound));
        }
    }

    /// The function twin of [`interning_a_shapes_own_content_is_a_fixed_point`].
    #[test]
    fn interning_a_functions_own_content_is_a_fixed_point(a in function()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let view = a.view(&types);
        if let TypeNode::KFunction { params, ret } = view.body {
            let params: Vec<_> = params.iter().collect();
            let again =
                types.function_scheme(
                scratch,
                view.group.names,
                view.group.bounds,
                view.group.binding,
                &params,
                ret,
            ).expect("a group the door admits");
            prop_assert_eq!(again.handle, a);
        }
    }

    /// One type, one handle: a scheme's quantifier names are render-only, so re-minting it through
    /// its door under fresh names returns the very handle.
    #[test]
    fn a_scheme_is_one_handle_whatever_its_names(a in prop_oneof![shape(), function()]) {
        if a.as_scheme().is_none() {
            return Ok(());
        }
        let world = world();
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let view = a.view(&types);
        // Outside the drawn alphabet, so every name changes.
        let renamed: Vec<TypeSymbol> = (0..view.group.names.len())
            .map(|index| {
                TypeSymbol::declared(&format!("Renamed{index}"), &world.symbols)
                    .expect("a Type token")
            })
            .collect();
        let again = match view.body {
            TypeNode::KFunction { params, ret } => {
                let params: Vec<_> = params.iter().collect();
                types.function_scheme(
                    scratch,
                    &renamed,
                    view.group.bounds,
                    view.group.binding,
                    &params,
                    ret,
                ).expect("a group the door admits")
            }
            TypeNode::ExpressionShape {
                elements,
                classes,
                ret,
            } => {
                let elements: Vec<_> = elements.iter().collect();
                types.shape_scheme(
                    scratch,
                    &renamed,
                    view.group.bounds,
                    view.group.binding,
                    &elements,
                    classes.copied_into(scratch),
                    ret,
                ).expect("a group the door admits")
            }
            _ => unreachable!("a scheme's body is a function type or a shape"),
        };
        prop_assert_eq!(again.handle, a);
    }

    /// One type, one handle, read the other way: a scheme's binding slots are identity, so the
    /// same group and body re-minted with its slots binding no variable — or, where none does,
    /// its first variable — is another handle, and so is one that moves a bound variable to
    /// another slot no other variable is bound at.
    #[test]
    fn another_binding_slot_is_another_handle(a in prop_oneof![shape(), function()]) {
        if a.as_scheme().is_none() {
            return Ok(());
        }
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let view = a.view(&types);
        let slots = match view.body {
            TypeNode::KFunction { params, .. } => params.len(),
            TypeNode::ExpressionShape { elements, .. } => elements
                .iter()
                .filter(|element| matches!(element, DispatchTokenElement::Slot(_)))
                .count(),
            _ => unreachable!("a scheme's body is a function type or a shape"),
        };
        if slots == 0 {
            return Ok(());
        }
        let mint = |binding: &[GroupBinding]| match view.body {
            TypeNode::KFunction { params, ret } => {
                let params: Vec<_> = params.iter().collect();
                types.function_scheme(scratch, view.group.names, view.group.bounds, binding, &params, ret).expect("a group the door admits")
            }
            TypeNode::ExpressionShape { elements, classes, ret } => {
                let elements: Vec<_> = elements.iter().collect();
                types.shape_scheme(
                    scratch,
                    view.group.names,
                    view.group.bounds,
                    binding,
                    &elements,
                    classes.copied_into(scratch),
                    ret,
                ).expect("a group the door admits")
            }
            _ => unreachable!("a scheme's body is a function type or a shape"),
        };
        let mut other = vec![GroupBinding::Solved; view.group.binding.len()];
        if !view.group.binds_otherwise() {
            other[0] = GroupBinding::Names(0);
        }
        prop_assert_ne!(mint(&other).handle, a);
        let mut moved = view.group.binding.to_vec();
        let Some(variable) = moved.iter().position(|each| matches!(each, GroupBinding::Names(_))) else {
            return Ok(());
        };
        let free = (0..slots).find(|slot| {
            !view.group.binding.contains(&GroupBinding::Names(u16::try_from(*slot).expect("few slots")))
        });
        if let Some(free) = free {
            moved[variable] = GroupBinding::Names(u16::try_from(free).expect("few slots"));
        }
        if free.is_some() {
            prop_assert_ne!(mint(&moved).handle, a);
        }
    }

    /// The same law where the group's variables meet only inside unions, so no ordered position
    /// numbers them: declaring the variables in any order builds one handle.
    #[test]
    fn a_scheme_is_one_handle_whatever_order_declares_it((draw, permutation) in set_only_scheme()) {
        let world = world();
        let arity = permutation.len();
        let unpermuted: Vec<usize> = (0..arity).collect();
        prop_assert_eq!(
            set_only_build(&world, &draw, &unpermuted),
            set_only_build(&world, &draw, &permutation),
        );
    }

    /// The function twin of [`a_shape_stores_the_bounds_its_occurrences_carry`].
    #[test]
    fn a_function_stores_the_bounds_its_occurrences_carry(a in function()) {
        let a = a.raw();
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let stored = types.split(a).0.bounds;
        let mut carried: Vec<Option<KType>> = vec![None; stored.len()];
        visit(&types, scratch, a, &mut |_, node, context| match *node {
            TypeNode::Quantified { index, bound } if context.binder_depth() == 1 => {
                if let Some(slot) = carried.get_mut(index) {
                    *slot = Some(bound);
                }
                Visit::Skip
            }
            // A nested group's variables are its own.
            _ if node.binds_quantifiers() && context.binder_depth() > 0 => Visit::Skip,
            _ => Visit::Descend,
        });
        for (index, bound) in stored.iter().enumerate() {
            prop_assert!(carried[index].is_none_or(|carried| carried == *bound));
        }
    }

    #[test]
    fn specificity_flips_when_its_arguments_swap(a in shape(), b in shape()) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert_eq!(
            shape_specificity(&types, scratch, a, a),
            Specificity::Equal,
            "a shape is not `Equal` to itself"
        );
        let forward = shape_specificity(&types, scratch, a, b);
        let backward = shape_specificity(&types, scratch, b, a);
        let flipped = match forward {
            Specificity::StrictlyMore => Specificity::StrictlyLess,
            Specificity::StrictlyLess => Specificity::StrictlyMore,
            other => other,
        };
        prop_assert_eq!(
            flipped, backward,
            "specificity did not flip: forward {:?} backward {:?}",
            forward, backward
        );
    }

    #[test]
    fn specificity_refuses_anything_that_is_not_a_shape(a in one(), b in shape()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        // Two things that are not both shapes share no bucket to rank under. The empty element run
        // a non-shape reads as would otherwise make every pair of leaves compare `Equal`. A shape
        // scheme is a shape: specificity reads through it.
        if shape_of(&types, a.raw()).is_none() {
            let (a, b) = (a.raw(), b.raw());
            prop_assert_eq!(shape_specificity(&types, scratch, a, b), Specificity::Incomparable);
            prop_assert_eq!(shape_specificity(&types, scratch, b, a), Specificity::Incomparable);
            prop_assert!(!admits_shape(&types, scratch, a, b));
            prop_assert!(!admits_shape(&types, scratch, b, a));
        }
    }

    /// Over monomorphic shapes the ranking is pointwise *fits* folded class by class: the first class
    /// whose slots fit the pair one way only decides, and two rankings of one key are unrelated.
    /// *Fits*, not the order: a slot ranks by what it admits, and a signature asking more members
    /// fits one asking fewer without lying under it.
    #[test]
    fn monomorphic_specificity_is_the_lexicographic_pointwise_fold(
        (a, b) in arb_shape_pair(world(), 3, Vocabulary::CONCRETE),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(
            shape_of(&types, a).is_some_and(|shape| shape.quantifiers.is_empty())
                && shape_of(&types, b).is_some_and(|shape| shape.quantifiers.is_empty())
                && keys_equal(a, b, &types),
            "the pair is two monomorphic shapes over one key"
        );
        let actual = shape_specificity(&types, scratch, a, b);
        let (ranking, other) = (shape_classes(a, &types), shape_classes(b, &types));
        if ranking != other {
            prop_assert_eq!(actual, Specificity::Incomparable);
            return Ok(());
        }
        let left: Vec<Handle> = shape_slots(a, &types).collect();
        let right: Vec<Handle> = shape_slots(b, &types).collect();
        let class = |index: usize| usize::from(ranking.get(index));
        let mut expected = Specificity::Equal;
        for current in 0..left.len() {
            let in_class = || (0..left.len()).filter(|index| class(*index) == current);
            let more = in_class().all(|i| order::fits(&types, scratch, left[i], right[i]));
            let less = in_class().all(|i| order::fits(&types, scratch, right[i], left[i]));
            match (more, less) {
                (true, false) => {
                    expected = Specificity::StrictlyMore;
                    break;
                }
                (false, true) => {
                    expected = Specificity::StrictlyLess;
                    break;
                }
                (true, true) => {}
                (false, false) => expected = Specificity::Incomparable,
            }
        }
        prop_assert_eq!(actual, expected);
    }

    #[test]
    fn a_shape_below_another_admits_what_it_admits((a, b) in arb_shape_below(world(), 3)) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(
            shape_of(&types, a).is_some_and(|shape| shape.quantifiers.is_empty())
                && shape_of(&types, b).is_some_and(|shape| shape.quantifiers.is_empty())
                && keys_equal(a, b, &types),
            "the pair is two monomorphic shapes over one key"
        );
        prop_assume!(order::fits(&types, scratch, a, b));
        // `a ≤ b` on monomorphic shapes means every position `b` accepts, `a` accepts too.
        let arity = shape_slots(a, &types).count();
        let world = world();
        let mut runner = proptest::test_runner::TestRunner::deterministic();
        for _ in 0..8 {
            let arguments = arb_arguments(world.clone(), arity)
                .new_tree(&mut runner)
                .expect("the argument strategy produces a tuple")
                .current();
            if admits_tuple(&types, scratch, b, &arguments) {
                prop_assert!(admits_tuple(&types, scratch, a, &arguments));
            }
        }
    }

}

proptest! {
    #![proptest_config(sparse())]

    /// A shape that fits another admits every call the other admits, class by class: a
    /// signature's view never promises a call its overload refuses. Both are read as a run binds
    /// their lexical variables, the other drawn among the shapes the first admits, its return
    /// `Any`; each call carries inhabited types the other's slots hold.
    #[test]
    fn a_fitting_shape_admits_every_call_the_other_does(
        (a, b) in admitted_pair(),
        draw in admitted_draw(),
        calls in prop::collection::vec(draw(), 4),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let (a, b) = (instance(&types, scratch, a.raw(), &draw), instance(&types, scratch, b.raw(), &draw));
        // The calls' subject is the slots: `b` returns `Any`, which every return lies under.
        let TypeNode::ExpressionShape { elements, classes, .. } = types.node(b) else {
            return Ok(());
        };
        let elements: Vec<_> = elements.iter().collect();
        let classes: Vec<u16> = classes.iter().collect();
        let b = types.shape_type(&elements, &classes, KType::ANY.raw());
        prop_assume!(keys_equal(a, b, &types) && order::fits(&types, scratch, a, b));
        let (pins_a, pins_b) = (binding_pins(&types, a), binding_pins(&types, b));
        // A slot binding a variable binds it to the type its argument names, which these calls,
        // carrying types alone, do not model.
        prop_assume!(pins_a.iter().chain(&pins_b).all(Option::is_none));
        for call in &calls {
            let (_, carried) = static_and_carried(&types, scratch, b, b, call);
            // A value carries an inhabited type, so no call carries one that holds none.
            if carried.iter().any(|carried| types.uninhabited(types.enter(*carried))) {
                continue;
            }
            if admit_by_class_pinned(&types, scratch, b, &pins_b, &carried).is_some() {
                prop_assert!(
                    admit_by_class_pinned(&types, scratch, a, &pins_a, &carried).is_some(),
                    "a shape fits another yet refuses a call the other admits"
                );
            }
        }
    }
}

/// Whether `shape` admits one argument tuple at its slot positions.
fn admits_tuple<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    shape: Handle,
    arguments: &[KType],
) -> bool {
    let mut collector = Collector::<Handle>::new(types, scratch, types.split(shape).0.bounds);
    for (slot, argument) in shape_slots(shape, types).zip(arguments) {
        if admits(
            types,
            scratch,
            slot,
            argument.raw(),
            Variance::Co,
            &mut collector,
        )
        .is_err()
        {
            return false;
        }
    }
    collector.solve(types).is_ok()
}

// --- 7. Unification ---

proptest! {
    #![proptest_config(binary())]

    #[test]
    fn admission_without_quantifiers_is_the_order(
        a in arb_any_with(world(), 3, Vocabulary::CLOSED),
        b in one(),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let mut collector = Collector::<Handle>::new(&types, scratch, &[]);
        let admitted = admits(&types, scratch, a, b, Variance::Co, &mut collector).is_ok();
        prop_assert_eq!(admitted, order::satisfied_by(&types, scratch, a, b));
    }

    /// A carrier is an atom: it lies under itself, a union holding it and `Any`, and above only
    /// itself and `Never`, in the order and in *fits* alike.
    #[test]
    fn a_carrier_lies_under_any_alone(
        a in concrete(),
        b in one(),
        carrier in arb_opaque(world()),
    ) {
        let (a, b, carrier) = (a.raw(), b.raw(), carrier.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let holding = a == carrier
            || a == Handle::ANY
            || matches!(types.node(a), TypeNode::Union { members } if members.contains(carrier));
        prop_assert_eq!(order::is_subtype_of(&types, scratch, carrier, a), holding);
        let atom = |x: Handle| x == carrier || x == Handle::NEVER;
        prop_assert_eq!(order::is_subtype_of(&types, scratch, a, carrier), atom(a));
        prop_assert_eq!(order::fits(&types, scratch, b, carrier), atom(b));
    }

    #[test]
    fn a_carried_variable_is_admitted_where_its_bound_is(a in one(), b in arb_lexical(world())) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let bound = types.node(b).rigid_bound().expect("a rigid variable has a bound");
        // A generated type holds no free quantifier, so a declared side that has one is built:
        // `a | LIST OF X` reaches the unifier's leaf through the list, and a union bound spanning
        // `a`'s members and the list reaches its member-by-member fallback.
        let variable = types.list(types.quantified(0, KType::ANY).raw());
        for declared in [a, types.union_of(scratch, &[a, variable])] {
            let mut through_bound = Collector::<Handle>::new(&types, scratch, &[KType::ANY]);
            if admits(&types, scratch, declared, bound.raw(), Variance::Co, &mut through_bound)
                .is_err()
            {
                continue;
            }
            let mut collector = Collector::<Handle>::new(&types, scratch, &[KType::ANY]);
            prop_assert!(
                admits(&types, scratch, declared, b, Variance::Co, &mut collector).is_ok(),
                "a position its bound fills refused the variable",
            );
        }
    }

    /// A type over a group's variables lies under `Any` and above `Never` whatever they solve to,
    /// so the unifier admits both extremes at every slot, a structural one included. Each variable
    /// binds as a bare one given the extreme part by part would: `Never` where it pairs
    /// covariantly, its bound where it pairs only contravariantly or not at all.
    #[test]
    fn a_solve_puts_every_type_under_any_and_over_never(
        (a, _) in arb_argument_pair(world(), 3, BINDER),
    ) {
        let a = a.raw();
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let bounds = types.split(a).0.bounds;
        for slot in shape_slots(a, &types) {
            for (carried, variance) in [(Handle::NEVER, Variance::Co), (Handle::ANY, Variance::Contra)] {
                let mut collector = Collector::<Handle>::new(&types, scratch, bounds);
                prop_assert!(
                    admits(&types, scratch, slot, carried, variance, &mut collector).is_ok(),
                    "a slot refused an extreme of the order",
                );
                let solution = collector.solve(&types);
                prop_assert!(solution.is_ok());
                let mut covariant = vec![false; bounds.len()];
                visit_free_quantified(&types, scratch, slot, variance, &mut |index, context| {
                    covariant[index] |= context.variance() == Variance::Co;
                    Visit::Descend
                });
                for (index, solved) in solution.expect("asserted").iter().enumerate() {
                    let expected = if covariant[index] { Handle::NEVER } else { bounds[index].raw() };
                    prop_assert_eq!(*solved, expected, "a variable bound unlike a bare one");
                }
            }
        }
    }

    #[test]
    fn a_solution_is_the_least_instance_of_its_contributions(
        (a, b) in arb_admitted_pair(world(), 3, BINDER),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let bounds = types.split(a).0.bounds;
        prop_assert!(!bounds.is_empty(), "the candidate binds a group");
        let slots: Vec<Handle> = shape_slots(a, &types).collect();
        let arguments: Vec<Handle> = shape_slots(b, &types).collect();
        prop_assert!(keys_equal(a, b, &types), "the pair shares one key");
        let mut collector = Collector::<Handle>::new(&types, scratch, bounds);
        for (slot, argument) in slots.iter().zip(arguments.iter()) {
            prop_assert!(
                admits(&types, scratch, *slot, *argument, Variance::Co, &mut collector).is_ok(),
                "a slot refused its own instance",
            );
        }
        let solution = match collector.solve(&types) {
            Ok(solution) => solution,
            // A solve fails only where the set its pair denotes is empty.
            Err(UnifyFailure::Disagree { lower, upper, .. }) => {
                prop_assert!(!order::fits(&types, scratch, lower, upper));
                return Ok(());
            }
            Err(UnifyFailure::Mismatch) => return Ok(()),
        };
        // Substituting the solution into the declared slots yields positions the arguments fill.
        for (slot, argument) in slots.iter().zip(arguments.iter()) {
            let solved = substitute_quantified(&types, scratch, *slot, &solution);
            prop_assert!(order::satisfied_by(&types, scratch, solved, *argument));
        }
        // Admission does not depend on the order the slots are read.
        let mut backwards = Collector::<Handle>::new(&types, scratch, bounds);
        for (slot, argument) in slots.iter().zip(arguments.iter()).rev() {
            prop_assert!(
                admits(&types, scratch, *slot, *argument, Variance::Co, &mut backwards).is_ok()
            );
        }
        let again = backwards.solve(&types).ok();
        prop_assert_eq!(again.as_deref(), Some(&solution[..]));

        for (index, solved) in solution.iter().enumerate() {
            let (lower, upper) = collector.contributions(index);
            let bound = collector.bound(index).raw();
            // The least instance of the pair: its lower end where a lower contribution reached the
            // variable, and its upper end otherwise. An end is the extremum of its contributions
            // where they have one: the very handle over concrete contributions, and over
            // parametric ones a handle lying under it and over it, since a parametric operand
            // joins to the union, which keeps a variable beside a member the rigid rule orders
            // with it.
            let agrees = |solved: Handle, extremum: Handle, concrete: bool| {
                if concrete {
                    solved == extremum
                } else {
                    order::is_subtype_of(&types, scratch, solved, extremum)
                        && order::is_subtype_of(&types, scratch, extremum, solved)
                }
            };
            if !lower.is_empty() {
                // The join, but that a parametric join an upper contribution equals in the order is
                // spelled as that ceiling: a pin contributes from both sides and fits by handle.
                let joined = lattice::join_iter(&types, scratch, lower.iter().copied());
                prop_assert!(
                    *solved == joined
                        || (!types.is_concrete(joined)
                            && upper.contains(solved)
                            && agrees(*solved, joined, false)),
                    "the solution is the join or a ceiling it equals"
                );
                let concrete_ceiling = upper.iter().find(|ceiling| {
                    types.is_concrete(**ceiling) && agrees(**ceiling, joined, false)
                });
                if let Some(ceiling) = concrete_ceiling.filter(|_| !types.is_concrete(joined)) {
                    prop_assert_eq!(*solved, *ceiling);
                }
                for ceiling in upper.iter().chain([&bound]) {
                    prop_assert!(order::fits(&types, scratch, *solved, *ceiling));
                }
                let maximum = lower.iter().find(|candidate| {
                    lower.iter().all(|other| order::is_subtype_of(&types, scratch, *other, **candidate))
                });
                if let Some(maximum) = maximum {
                    let concrete = lower.iter().all(|each| types.is_concrete(*each));
                    prop_assert!(agrees(*solved, *maximum, concrete));
                }
            } else {
                let met = upper
                    .iter()
                    .fold(bound, |met, each| lattice::meet_through_variables(&types, scratch, met, *each));
                prop_assert_eq!(*solved, met);
                let minimum = upper.iter().find(|candidate| {
                    upper.iter().chain([&bound]).all(|other| {
                        order::is_subtype_of(&types, scratch, **candidate, *other)
                    })
                });
                if let Some(minimum) = minimum {
                    let concrete = upper.iter().all(|each| types.is_concrete(*each));
                    prop_assert!(agrees(*solved, *minimum, concrete));
                }
            }
            // Every solution fits its variable's declared bound.
            prop_assert!(order::fits(&types, scratch, *solved, bound));
        }
    }
}

/// What one case draws: per slot, where its static type comes from and its mode (within it,
/// exactly it, or bounded below); the argument pool and the types a carried argument is met with;
/// and per lexical level, the type the run binds it to.
#[derive(Clone, Debug)]
struct Draw {
    picks: Vec<(u8, u8)>,
    pool: Vec<KType>,
    drawn: Vec<KType>,
    instances: Vec<u8>,
}

/// A candidate shape over anything, and a shape over its key binding no group, mostly its own
/// instance at pool types or lexical variables over them, whose slots a call's static types may be
/// drawn from.
fn candidate_pair() -> BoxedStrategy<(DeclaredType<Parametric>, DeclaredType<Parametric>)> {
    arb_argument_pair(world(), 3, Vocabulary::ANY)
}

/// A candidate shape over anything beside arguments it admits by construction: what the laws
/// needing a call to solve draw, since an unrelated shape admits a candidate only by accident.
fn admitted_pair() -> BoxedStrategy<(DeclaredType<Parametric>, DeclaredType<Parametric>)> {
    arb_admitted_pair(world(), 3, Vocabulary::ANY)
}

/// A [`Draw`], weighted toward the candidate's own slot and the argument shape's, mostly its
/// instance, so the static solve succeeds often enough for the laws to bite.
fn draw() -> impl Strategy<Value = Draw> {
    draw_from(prop_oneof![4 => Just(0u8), 2 => Just(1u8), 1 => Just(2u8)])
}

/// A candidate shape binding a group beside arguments it admits by construction, each lexical
/// variable among them up to `Any`, above its slot variable's bound: what the laws over a solve's
/// conditions draw, since a solve rests on a condition only where a binding may break its bound.
fn conditioned_pair() -> BoxedStrategy<(DeclaredType<Parametric>, DeclaredType<Parametric>)> {
    let grouped = Vocabulary {
        variables: true,
        groups: Groups::Always,
    };
    admitted_pair_with(world(), 3, grouped, true)
}

/// A [`Draw`] for the laws over a solve's conditions: the argument shape's slots, where the
/// widened lexical variables sit, drawn four times as often as the candidate's own.
fn conditioned_draw() -> impl Strategy<Value = Draw> {
    draw_from(prop_oneof![1 => Just(0u8), 4 => Just(1u8)])
}

/// A [`Draw`] for the laws that need a call to be admitted: a static type from the pool is almost
/// never admitted, so only the candidate's own slots and the argument shape's are drawn from.
fn admitted_draw() -> impl Strategy<Value = Draw> {
    draw_from(prop_oneof![2 => Just(0u8), 1 => Just(1u8)])
}

/// A [`Draw`] whose static types come from where `source` says.
fn draw_from(source: impl Strategy<Value = u8>) -> impl Strategy<Value = Draw> {
    (
        prop::collection::vec((source, 0u8..3), 4),
        arb_arguments(world(), 4),
        arb_arguments(world(), 4),
        prop::collection::vec(0u8..3, 2),
    )
        .prop_map(|(picks, pool, drawn, instances)| Draw {
            picks,
            pool,
            drawn,
            instances,
        })
}

/// `kt` as the run carries it: each lexical variable replaced by the type the run binds its level
/// to — its bound, its lower end, or the bound met with a pool type and joined with the lower end,
/// as `draw` says — and each path variable alike, by its class. A run binds a name to the type a
/// value carries, which is never `Never`: where the draw's choice is `Never`, it binds the bound.
fn instance<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    kt: Handle,
    draw: &Draw,
) -> Handle {
    read_through(
        types,
        scratch,
        kt,
        Side::Above,
        &mut |_, node| match Variable::of(node)? {
            // A derived name is bound as the lexical variable at its term's first word is.
            variable @ (Variable::Lexical { lower, bound, .. }
            | Variable::Derived { lower, bound, .. }) => Some(Interval::point({
                let level = match variable {
                    Variable::Derived {
                        term: DerivedId([word, _]),
                        ..
                    } => word as usize,
                    Variable::Lexical { level, .. } => level,
                    _ => unreachable!("matched above"),
                };
                let chosen = match draw.instances.get(level).copied().unwrap_or(0) {
                    0 => bound,
                    1 => lower,
                    _ => join(
                        types,
                        scratch,
                        lower,
                        meet(types, scratch, bound, draw.pool[level % draw.pool.len()]),
                    ),
                };
                inhabited(chosen, bound).raw()
            })),
            // A path class's variable is bound as the lexical variable at its class's index is,
            // its lower end `Never`: to its bound, or its bound met with one of two pool types.
            Variable::Path { class, bound, .. } => Some(Interval::point({
                let index = class.0[0] as usize;
                let chosen = match draw.instances.get(index).copied().unwrap_or(0) {
                    0 => bound,
                    pick => meet(
                        types,
                        scratch,
                        bound,
                        draw.pool[(index + pick as usize) % draw.pool.len()],
                    ),
                };
                inhabited(chosen, bound).raw()
            })),
            _ => None,
        },
    )
}

/// `chosen`, the type a run binds a name to, where some value carries it; else `bound`.
fn inhabited(chosen: KType, bound: KType) -> KType {
    match chosen == KType::NEVER {
        true => bound,
        false => chosen,
    }
}

/// Static arguments for `a`, one per slot, beside carried arguments within them. Slot `k`'s static
/// type is drawn by `draw.picks[k]` from `a`'s own slot at its group's bounds, from one of `b`'s so
/// read, or from the argument pool. Its mode is the pick's second element: `1` is exactly the
/// static type, carried as the run carries it; `2`, where the static type holds no rigid variable
/// and meets a drawn type above `Never`, is bounded below by that meet, which it carries; anything
/// else is within the static type, carrying it met with a drawn type, or as the run carries it where
/// that meet is `Never`. No call passes an argument no value carries: a slot whose drawn static type
/// is `Never`, or runs as `Never`, takes the next source in turn, and `Any` past the last.
fn static_and_carried<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    a: Handle,
    b: Handle,
    draw: &Draw,
) -> (Vec<Interval<Handle>>, Vec<Handle>) {
    // Each slot at its group's bounds: the instance a call reaches when every variable takes its
    // bound.
    let at_bounds = |shape: Handle| -> Vec<Handle> {
        let bounds = types.split(shape).0.bounds;
        shape_slots(shape, types)
            .map(|slot| substitute_quantified(types, scratch, slot, bounds))
            .collect()
    };
    let (own, other) = (at_bounds(a), at_bounds(b));
    let mut arguments = Vec::with_capacity(own.len());
    let mut carried = Vec::with_capacity(own.len());
    for (k, (source, mode)) in draw.picks.iter().take(own.len()).enumerate() {
        let from = |source: u8| match source {
            0 => Some(own[k]),
            1 => (!other.is_empty()).then(|| other[k % other.len()]),
            _ => Some(draw.pool[k].raw()),
        };
        let (static_type, run) = (0..3)
            .filter_map(|turn| from((source + turn) % 3))
            .map(|static_type| (static_type, instance(types, scratch, static_type, draw)))
            .find(|(static_type, run)| *static_type != Handle::NEVER && *run != Handle::NEVER)
            .unwrap_or((KType::ANY.raw(), KType::ANY.raw()));
        let below =
            lattice::meet_through_variables(types, scratch, static_type, draw.drawn[k].raw());
        let (argument, one) = match mode {
            1 => (Interval::point(static_type), run),
            2 if !types.contains_rigid(static_type) && below != Handle::NEVER => (
                Interval {
                    lower: below,
                    upper: static_type,
                },
                below,
            ),
            _ => (
                Interval {
                    lower: Handle::NEVER,
                    upper: static_type,
                },
                match lattice::meet_through_variables(types, scratch, run, draw.drawn[k].raw()) {
                    met if met == Handle::NEVER => run,
                    met => met,
                },
            ),
        };
        debug_assert!(argument.upper != Handle::NEVER && one != Handle::NEVER);
        arguments.push(argument);
        carried.push(one);
    }
    (arguments, carried)
}

/// `interval` with each end as the run carries it.
fn carried_interval<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    interval: Interval<Handle>,
    draw: &Draw,
) -> Interval<Handle> {
    Interval {
        lower: instance(types, scratch, interval.lower, draw),
        upper: instance(types, scratch, interval.upper, draw),
    }
}

/// Whether `kt` lies within `interval`.
fn within<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    kt: Handle,
    interval: Interval<Handle>,
) -> bool {
    order::is_subtype_of(types, scratch, interval.lower, kt)
        && order::is_subtype_of(types, scratch, kt, interval.upper)
}

/// The class-step door over every slot of `shape` at once, nothing pinned: each slot admits its
/// argument, jointly, then the group solves.
fn step_jointly<'s, 'run: 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    shape: Handle,
    arguments: &[Handle],
    exact: bool,
) -> SolveRecord<'s> {
    step_pinned(types, scratch, shape, arguments, None, exact)
}

/// [`step_jointly`] with the group's first variable pinned to `first`, where one is given.
fn step_pinned<'s, 'run: 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    shape: Handle,
    arguments: &[Handle],
    first: Option<Handle>,
    exact: bool,
) -> SolveRecord<'s> {
    let bounds: Vec<_> = (types.split(shape).0.bounds.iter())
        .map(|bound| types.enter(bound.raw()))
        .collect();
    let mut pinned = vec![None; bounds.len()];
    if let Some(slot) = pinned.first_mut() {
        *slot = first.map(|first| types.enter(first));
    }
    let pairs: Vec<_> = (shape_slots(shape, types).zip(arguments))
        .map(|(slot, argument)| (types.enter(slot), types.enter(*argument)))
        .collect();
    crate::types::ranking::class_step(types, scratch, &bounds, &pinned, &pairs, exact)
}

/// What a call pins `shape`'s group to before any class, in group order: each variable a slot
/// binds at its bound, a type the call could name there.
fn binding_pins<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    shape: Handle,
) -> Vec<Option<Handle>> {
    let group = types.split(shape).0;
    (0..group.bounds.len())
        .map(|variable| {
            group
                .named_by(variable)
                .map(|_| group.bounds[variable].raw())
        })
        .collect()
}

/// [`step_jointly`]'s solution, where it solves.
fn solve_jointly<'s, 'run: 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    shape: Handle,
    arguments: &[Handle],
) -> Option<Vec<Handle>> {
    let solved = step_jointly(types, scratch, shape, arguments, false).solved?;
    Some(solved.types.iter().map(|each| each.raw()).collect())
}

proptest! {
    #![proptest_config(binary())]

    /// For carried types each within its static interval, every solution over the carried types
    /// lies in the interval reported over the static ones.
    #[test]
    fn a_carried_solution_lies_in_its_static_interval(
        (a, b) in admitted_pair(),
        draw in admitted_draw(),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let (arguments, carried) = static_and_carried(&types, scratch, a, b, &draw);
        let run_interval = |interval| carried_interval(&types, scratch, interval, &draw);
        let uppers: Vec<Handle> = arguments.iter().map(|argument| argument.upper).collect();
        // Over exact arguments the static solve is the call's own where a run reproduces it.
        let all_exact = arguments.iter().all(|argument| argument.is_exact());
        let statics = step_jointly(&types, scratch, a, &uppers, all_exact);
        let solution = solve_jointly(&types, scratch, instance(&types, scratch, a, &draw), &carried);
        prop_assume!(statics.solved.is_some() && solution.is_some());
        let (reported, solution) = (statics.intervals().expect("assumed"), solution.expect("assumed"));
        for (solved, interval) in solution.iter().zip(reported.iter()) {
            prop_assert!(
                within(&types, scratch, *solved, run_interval(interval.raw())),
                "a carried solution left its static interval",
            );
        }
    }

    /// A reproducible solve commutes with binding: where the collector reports a static solve the
    /// same at every binding of the lexical variables it names, binding each as a run does and then
    /// solving gives the static solution so bound, and fails exactly where the static solve fails.
    #[test]
    fn a_reproducible_solve_commutes_with_binding(
        (a, b) in candidate_pair(),
        draw in draw(),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let (arguments, _) = static_and_carried(&types, scratch, a, b, &draw);
        let uppers: Vec<Handle> = arguments.iter().map(|argument| argument.upper).collect();
        // A closed solve is the closed laws' to state.
        prop_assume!(
            types.contains_rigid(a) || uppers.iter().any(|upper| types.contains_rigid(*upper))
        );
        let statics = step_jointly(&types, scratch, a, &uppers, false);
        prop_assume!(statics.reproducible());
        let statics = statics.solved.map(|solved| solved.types);
        let bound: Vec<Handle> = uppers
            .iter()
            .map(|upper| instance(&types, scratch, *upper, &draw))
            .collect();
        let run = solve_jointly(&types, scratch, instance(&types, scratch, a, &draw), &bound);
        prop_assert_eq!(run.is_some(), statics.is_some(), "a run failed where the load did not, or the other way");
        if let (Some(statics), Some(run)) = (statics, run) {
            for (solved, ran) in statics.iter().zip(run.iter()) {
                prop_assert_eq!(
                    instance(&types, scratch, solved.raw(), &draw),
                    *ran,
                    "a run's solution is not the static one bound",
                );
            }
        }
    }

    /// A fit holds at every binding: where a static argument fits a slot, or another static
    /// argument, over lexical variables, the two fit with each variable bound as a run binds it.
    /// What lets a load trust a *fits* that holds, leaving only one that fails to the run.
    #[test]
    fn a_fit_holds_at_every_binding(
        (a, b) in candidate_pair(),
        draw in draw(),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let (arguments, _) = static_and_carried(&types, scratch, a, b, &draw);
        let bind = |kt: Handle| instance(&types, scratch, kt, &draw);
        let uppers: Vec<Handle> = arguments.iter().map(|argument| argument.upper).collect();
        let asked: Vec<Handle> = shape_slots(a, &types)
            .chain(shape_slots(b, &types))
            .chain(uppers.iter().copied())
            .collect();
        for upper in &uppers {
            for asked in &asked {
                if order::fits(&types, scratch, *upper, *asked) {
                    prop_assert!(
                        order::fits(&types, scratch, bind(*upper), bind(*asked)),
                        "a fit that holds at load fails at a binding"
                    );
                }
            }
        }
    }

    /// A reproducible judged solve commutes with binding: where a candidate's solve record says a
    /// run reproduces it, judging the candidate bound over its arguments bound reaches the
    /// intervals the load reached, bound, wherever both solve.
    #[test]
    fn a_reproducible_judged_solve_commutes_with_binding(
        (a, b) in candidate_pair(),
        draw in draw(),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let (arguments, _) = static_and_carried(&types, scratch, a, b, &draw);
        let judged = judge_by_class(&types, scratch, a, &arguments);
        let bind = |kt: Handle| instance(&types, scratch, kt, &draw);
        let bound: Vec<Interval<Handle>> = (arguments.iter())
            .map(|argument| Interval { lower: bind(argument.lower), upper: bind(argument.upper) })
            .collect();
        let run = judge_by_class(&types, scratch, bind(a), &bound);
        if let (true, Some(load), Some(run)) =
            (judged.solve.reproducible(), judged.solve.intervals(), run.solve.intervals())
        {
            for (load, run) in load.iter().zip(run) {
                prop_assert_eq!(bind(load.lower.raw()), run.lower.raw(), "a lower end moved");
                prop_assert_eq!(bind(load.upper.raw()), run.upper.raw(), "an upper end moved");
            }
        }
    }

    /// A pinned step commutes with binding as an unpinned one does: with the group's first variable
    /// pinned to a type under its bound, as an earlier class pins it, a reproducible static step
    /// bound is the run's step, pinned to that type bound, and fails exactly where the run fails.
    #[test]
    fn a_reproducible_pinned_step_commutes_with_binding(
        (a, b) in candidate_pair(),
        draw in draw(),
        pin in 0usize..3,
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let (arguments, _) = static_and_carried(&types, scratch, a, b, &draw);
        // The pin: the first variable's bound, `Never`, or a static argument's upper end where it
        // lies under that bound. A shape binding no group pins nothing.
        let uppers: Vec<Handle> = arguments.iter().map(|argument| argument.upper).collect();
        let first = types.split(a).0.bounds.first().map(|bound| match pin {
            1 => Handle::NEVER,
            2 => uppers
                .first()
                .copied()
                .filter(|upper| order::fits(&types, scratch, *upper, bound.raw()))
                .unwrap_or(bound.raw()),
            _ => bound.raw(),
        });
        let statics = step_pinned(&types, scratch, a, &uppers, first, false);
        prop_assume!(statics.reproducible());
        let bound: Vec<Handle> = uppers
            .iter()
            .map(|upper| instance(&types, scratch, *upper, &draw))
            .collect();
        let run_first = first.map(|first| instance(&types, scratch, first, &draw));
        let run_shape = instance(&types, scratch, a, &draw);
        let run = step_pinned(&types, scratch, run_shape, &bound, run_first, false);
        prop_assert_eq!(run.solved.is_some(), statics.solved.is_some(), "a run failed where the load did not, or the other way");
        if let (Some(statics), Some(run)) = (statics.solved, run.solved) {
            for (solved, ran) in statics.types.iter().zip(run.types.iter()) {
                prop_assert_eq!(
                    instance(&types, scratch, solved.raw(), &draw),
                    ran.raw(),
                    "a run's pinned solution is not the static one bound",
                );
            }
        }
    }

    /// A seeded solve is the class steps taken in turn: with each variable a slot binds pinned
    /// first, admitting class by class solves as one [`class_step`] per class does, each step
    /// pinned to what the binding slots and the earlier classes fixed. A step fixes each variable
    /// it reached, and leaves one it names and did not reach to the next class naming it, the last
    /// class naming it fixing it whatever reached it. No step solves a piece variable: it is pinned
    /// to the piece of its base once the base is fixed, and each slot typed at it whose class came
    /// no later is stepped again, as a check.
    #[test]
    fn a_seeded_admission_is_its_class_steps(
        (a, b) in admitted_pair(),
        draw in admitted_draw(),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let (_, carried) = static_and_carried(&types, scratch, a, b, &draw);
        let run_shape = instance(&types, scratch, a, &draw);
        let pins = binding_pins(&types, run_shape);
        let admitted = admit_by_class_pinned(&types, scratch, run_shape, &pins, &carried);
        let (group, body) = types.split(run_shape);
        let TypeNode::ExpressionShape { classes, .. } = types.node(body) else {
            return Ok(());
        };
        let slots: Vec<Handle> = shape_slots(run_shape, &types).collect();
        let classes: Vec<u16> = classes.iter().collect();
        let bounds: Vec<_> = group.bounds.iter().map(|bound| types.enter(bound.raw())).collect();
        let arity = bounds.len();
        let names = |slot: usize, variable: usize| {
            types.references_quantifier(scratch, types.enter(slots[slot]), variable)
        };
        let mut first: Vec<Option<u16>> = (0..arity)
            .map(|variable| {
                (0..slots.len())
                    .filter(|slot| names(*slot, variable) && group.piece_of(variable).is_none())
                    .map(|slot| classes[slot])
                    .min()
                    .filter(|_| pins[variable].is_none())
            })
            .collect();
        let mut fixed: Vec<Option<_>> = pins.iter().map(|pin| pin.map(|pin| types.enter(pin))).collect();
        let mut stepped = Some(());
        // Each piece whose base no class fixes.
        let pin_piece = |fixed: &mut Vec<Option<_>>, variable: usize| {
            let (of, step) = group.piece_of(variable).expect("a piece");
            let base = fixed[of].unwrap_or(bounds[of]);
            fixed[variable] = crate::types::ranking::piece(&types, scratch, Group::EMPTY, base, step);
            fixed[variable].is_some()
        };
        for variable in 0..arity {
            if group.piece_of(variable).is_some_and(|(of, _)| first[of].is_none())
                && !pin_piece(&mut fixed, variable)
            {
                stepped = None;
            }
        }
        // A slot typed at pieces alone, one of them pinned no earlier than its class, is only
        // stepped again once that piece is pinned.
        let deferred = |first: &[Option<u16>], slot: usize| {
            let typed: Vec<usize> = (0..arity).filter(|v| names(slot, *v)).collect();
            !typed.is_empty()
                && typed.iter().all(|v| group.piece_of(*v).is_some())
                && typed.iter().any(|v| {
                    let of = group.piece_of(*v).expect("a piece").0;
                    first[of].is_some_and(|at| at >= classes[slot])
                })
        };
        let next_class = |variable: usize, after: u16| {
            (0..slots.len())
                .filter(|slot| classes[*slot] > after && names(*slot, variable))
                .map(|slot| classes[slot])
                .min()
        };
        let count = classes.iter().map(|class| usize::from(*class) + 1).max().unwrap_or(0);
        for class in 0..count {
            if stepped.is_none() {
                break;
            }
            let class = u16::try_from(class).expect("few classes");
            let pairs: Vec<_> = (0..slots.len())
                .filter(|slot| classes[*slot] == class && !deferred(&first, *slot))
                .map(|slot| (types.enter(slots[slot]), types.enter(carried[slot])))
                .collect();
            let record = crate::types::ranking::class_step(&types, scratch, &bounds, &fixed, &pairs, false);
            let Some(solved) = record.solved else {
                stepped = None;
                break;
            };
            for variable in 0..arity {
                if fixed[variable].is_none() && first[variable] == Some(class) {
                    match (record.reached[variable], next_class(variable, class)) {
                        (false, Some(next)) => first[variable] = Some(next),
                        _ => fixed[variable] = Some(types.enter(solved.types[variable].raw())),
                    }
                }
            }
            let pinned_here = |variable: usize| {
                group.piece_of(variable).is_some_and(|(of, _)| first[of] == Some(class))
            };
            for variable in (0..arity).filter(|variable| pinned_here(*variable)) {
                if !pin_piece(&mut fixed, variable) {
                    stepped = None;
                }
            }
            let late: Vec<_> = (0..slots.len())
                .filter(|slot| {
                    classes[*slot] <= class
                        && (0..arity).any(|variable| pinned_here(variable) && names(*slot, variable))
                })
                .map(|slot| (types.enter(slots[slot]), types.enter(carried[slot])))
                .collect();
            if !late.is_empty()
                && crate::types::ranking::class_step(&types, scratch, &bounds, &fixed, &late, false)
                    .solved
                    .is_none()
            {
                stepped = None;
            }
        }
        prop_assert_eq!(admitted.is_some(), stepped.is_some(), "the class steps and the seeded solve disagree on admission");
        if let Some(admitted) = admitted {
            for (variable, solved) in admitted.iter().enumerate() {
                let stepped = fixed[variable].map_or(group.bounds[variable].raw(), |to| to.handle());
                prop_assert_eq!(*solved, stepped, "a seeded solve fixed a variable unlike its class step");
            }
        }
    }

    /// A solve reads only its solving slots and the slots of the class that fixed a variable its
    /// first class left unreached: with other calls' arguments at the slots that solve nothing,
    /// wherever the shape admits them, the solution is the same. A slot the door misses would carry
    /// another call's argument into the solve.
    #[test]
    fn a_solution_reads_only_its_solving_slots(
        (a, b) in admitted_pair(),
        draw in admitted_draw(),
        others in prop::collection::vec(draw(), 4),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let (_, carried) = static_and_carried(&types, scratch, a, b, &draw);
        let run_shape = instance(&types, scratch, a, &draw);
        // A call pins each variable a slot binds before any class, as every caller does.
        let pins = binding_pins(&types, run_shape);
        let fixing = admit_by_class_fixing(&types, scratch, run_shape, &pins, &carried);
        prop_assume!(fixing.is_some());
        let (solution, fixing) = fixing.expect("assumed");
        let classes = shape_classes(run_shape, &types);
        let slot_types: Vec<Handle> = shape_slots(run_shape, &types).collect();
        let static_solving = solving_slots(&types, scratch, run_shape);
        // A slot solves for this call where it is a solving slot, or where its class fixed a
        // variable it names that its first class left unreached.
        let solving: Vec<bool> = (0..carried.len())
            .map(|slot| {
                static_solving[slot]
                    || (0..fixing.len()).any(|variable| {
                        fixing[variable] == Some(classes.get(slot))
                            && types.references_quantifier(scratch, types.enter(slot_types[slot]), variable)
                    })
            })
            .collect();
        for other in &others {
            let (_, elsewhere) = static_and_carried(&types, scratch, a, b, other);
            // The other call's arguments at every slot that solves nothing at once, then at each
            // alone: one argument that misses its slot leaves the others to be checked.
            let swapped = |at: &dyn Fn(usize) -> bool| -> Vec<Handle> {
                (0..carried.len())
                    .map(|slot| if at(slot) { elsewhere[slot] } else { carried[slot] })
                    .collect()
            };
            let mut mixes = vec![swapped(&|slot| !solving[slot])];
            mixes.extend(
                (0..carried.len())
                    .filter(|slot| !solving[*slot])
                    .map(|only| swapped(&|slot| slot == only)),
            );
            for mixed in mixes {
                if let Some(mixed) = admit_by_class_pinned(&types, scratch, run_shape, &pins, &mixed) {
                    prop_assert_eq!(mixed, solution, "a solve read a slot that solves nothing");
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(strict())]

    /// A verdict holds of every call within the static types: *always* admits, *never* does not,
    /// and a solution lies in the intervals judging reported.
    #[test]
    fn a_verdict_holds_of_every_call_within_its_static_types(
        (a, b) in candidate_pair(),
        draw in draw(),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let (arguments, carried) = static_and_carried(&types, scratch, a, b, &draw);
        let run_interval = |interval| carried_interval(&types, scratch, interval, &draw);
        let judged = judge_by_class(&types, scratch, a, &arguments);
        // The run binds the candidate's lexical variables as it binds its arguments'.
        let run_shape = instance(&types, scratch, a, &draw);
        let admitted = admit_by_class(&types, scratch, run_shape, &carried);
        match judged.verdict {
            Verdict::Always => prop_assert!(admitted.is_some(), "an always candidate refused"),
            Verdict::Never => prop_assert!(admitted.is_none(), "a never candidate admitted"),
            Verdict::Maybe => {}
        }
        if let (Some(reported), Some(solution)) = (judged.solve.solved.map(|solved| solved.intervals), admitted) {
            for (solved, interval) in solution.iter().zip(reported) {
                prop_assert!(
                    within(&types, scratch, *solved, run_interval(interval.raw())),
                    "a class-by-class solution left its judged interval",
                );
            }
        }
    }
}

proptest! {
    #![proptest_config(strict())]

    /// A union admits a carried type alike whatever order its members are stored in: the members
    /// it keeps turn on specificity, never on storage. The members are subterms of a drawn binder
    /// that name its own group, and lists of them, ties included; the union over them is solved
    /// against the drawn type and against every member's greatest instance, once where it was
    /// built and once in a chain that laid it with its members reversed.
    #[test]
    fn a_union_admits_alike_in_any_order(
        binder in prop_oneof![
            arb_own_instance(world(), 3, BINDER, Vocabulary::CONCRETE)
                .prop_map(|(scheme, _)| scheme.raw()),
            arb_shape_pair(world(), 3, BINDER).prop_map(|(shape, _)| shape.raw()),
        ],
        drawn in concrete(),
    ) {
        let world = world();
        let types = &world.types;
        let bump = Bump::new();
        let scratch = &bump;
        // Every distinct subterm naming the binder's own group, its positions and what lies in them,
        // each beside a list of itself; up to three kept.
        let mut subterms: Vec<Handle> = Vec::new();
        visit(types, scratch, binder, &mut |kt, node, context| {
            if context.binder_depth() > 1 || (node.binds_quantifiers() && context.binder_depth() > 0) {
                return Visit::Skip;
            }
            if context.binder_depth() == 1 && types.contains_quantified(kt) {
                subterms.push(kt);
            }
            Visit::Descend
        });
        let mut members: Vec<Parametric> = Vec::new();
        for candidate in subterms.iter().flat_map(|kt| [*kt, types.list(*kt)]) {
            if members.len() < 3 && !members.contains(&wrap(candidate)) {
                members.push(wrap(candidate));
            }
        }
        prop_assume!(members.len() >= 2);
        let union = types.union_of(scratch, &members).raw();
        prop_assume!(matches!(types.enter(union).view(), TypeNode::Union { .. }));
        let region = Bump::new();
        let there = beside(&world, &region);
        adopted_with_unions_reversed(&world, &there, scratch, union);
        // No value carries `Never`, which every member admits.
        let mut carried = vec![drawn.raw()];
        carried.extend(members.iter().map(|member| bound_above(types, scratch, member.raw())));
        for one in carried.into_iter().filter(|one| *one != KType::NEVER.raw()) {
            there.adopt(world.branch(), wrap::<Parametric>(one));
            prop_assert_eq!(
                solved_over(types, scratch, union, one, &[]),
                solved_over(&there, scratch, union, one, &[]),
            );
        }
    }

    /// A carried union at a contravariant position solves alike whatever order its members were
    /// interned in: every member the declared side lies under keeps its contributions, so a
    /// variable there is bounded by each. The declared side is a function over a group variable,
    /// bare, in a list or in a record; the carried one a function over a union of the same shape
    /// over two or three drawn types, solved once where it was built and once in a chain that laid
    /// its unions reversed.
    #[test]
    fn a_carried_union_solves_alike_in_either_interning_order(
        shape in 0..3u8,
        drawn in prop::collection::vec(concrete(), 2..4),
    ) {
        let world = world();
        let types = &world.types;
        let bump = Bump::new();
        let scratch = &bump;
        let x = world.binders[0];
        let shaped = |kt: Parametric| match shape {
            0 => kt,
            1 => types.list(kt),
            _ => types.record(scratch, &[(x, kt)]),
        };
        let variable = types.quantified(0, KType::ANY);
        let declared = types.function_type(scratch, &[(x, shaped(variable))], KType::NULL.into());
        let options: Vec<Parametric> = drawn.iter().map(|kt| shaped((*kt).into())).collect();
        let union = types.union_of(scratch, &options);
        prop_assume!(matches!(types.enter(union.raw()).view(), TypeNode::Union { .. }));
        let carried = types.function_type(scratch, &[(x, union)], KType::NULL.into());
        let region = Bump::new();
        let there = beside(&world, &region);
        there.adopt(world.branch(), declared);
        adopted_with_unions_reversed(&world, &there, scratch, carried.raw());
        prop_assert_eq!(
            solved_over(types, scratch, declared.raw(), carried.raw(), &[KType::ANY]),
            solved_over(&there, scratch, declared.raw(), carried.raw(), &[KType::ANY]),
        );
    }
}

/// What `carried` solves `declared`'s variables to, by handle — a union's handle ignores its
/// member order — or `None` where it admits no solution. Cells past `bounds` are bounded by `Any`.
fn solved_over<'r>(
    types: &TypeChain<'r, impl Habitat<'r>>,
    scratch: BumpAllocator<'_>,
    declared: Handle,
    carried: Handle,
    bounds: &[KType],
) -> Option<Vec<Handle>> {
    let mut collector = Collector::<Handle>::new(types, scratch, bounds);
    admits(
        types,
        scratch,
        declared,
        carried,
        Variance::Co,
        &mut collector,
    )
    .ok()?;
    collector
        .solve(types)
        .ok()
        .map(|solution| solution.to_vec())
}

proptest! {
    #![proptest_config(binary())]

    /// A carried lexical variable, or a projection of one, against a declared list, dict or record
    /// over a group's variables, solves each to its projection at that child wherever its bound
    /// guarantees every piece — a solve each run reproduces, since each binding's solve pairs the
    /// child with that projection's reduction.
    #[test]
    fn a_solve_over_a_carried_lexical_variable_contributes_its_projection(
        carried in prop_oneof![arb_projection(world()), arb_lexical(world())],
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let variable = matches!(
            types.node(carried.raw()),
            TypeNode::Lexical { .. } | TypeNode::Derived { .. } | TypeNode::Projection { .. }
        );
        prop_assume!(variable);
        let (first, second) = (types.quantified(0, KType::ANY), types.quantified(1, KType::ANY));
        let mut declared = vec![
            (types.list(first), vec![Step::Element]),
            (types.dict(first, second), vec![Step::Key, Step::Value]),
        ];
        for name in world().binders.iter() {
            let record = types.record(scratch, &[(*name, first)]);
            declared.push((record, vec![Step::Field(*name)]));
        }
        for (declared, steps) in declared {
            let pieces: Option<Vec<Parametric>> = steps
                .iter()
                .map(|step| types.projection(scratch, carried, *step))
                .collect();
            let Some(pieces) = pieces else {
                continue;
            };
            let mut collector = Collector::<Handle>::new(&types, scratch, &[KType::ANY, KType::ANY]);
            prop_assert!(
                admits(&types, scratch, declared.raw(), carried.raw(), Variance::Co, &mut collector)
                    .is_ok(),
                "a position every binding fills refused the variable",
            );
            prop_assert!(collector.solve_reporting(&types, true).report.is_none());
            let solution = collector.solve(&types).expect("a solve over pieces succeeds");
            for (solved, piece) in solution.iter().zip(&pieces) {
                prop_assert_eq!(*solved, piece.raw());
            }
        }
    }
}

// --- 8. Sealing ---

proptest! {
    #![proptest_config(binary())]

    #[test]
    fn sealing_is_order_insensitive_and_idempotent(
        reprs in prop::collection::vec((small_concrete(), arb_placement()), 1..4),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let world = world();
        let names: Vec<_> = world.type_names[..reprs.len().min(3)].to_vec();
        let reprs = &reprs[..names.len()];
        let forwards = seal(&types, scratch, &world, &names, reprs, false);
        let backwards = seal(&types, scratch, &world, &names, reprs, true);
        // The same group presented in either member order seals to the same handles.
        let mut mirrored = backwards.clone();
        mirrored.reverse();
        prop_assert_eq!(forwards.clone(), mirrored);
        // Re-presenting the same group yields the same handles.
        prop_assert_eq!(forwards, seal(&types, scratch, &world, &names, reprs, false));
    }

    /// A sealed member's absolute schema names its fellows by their member handles: no sibling is
    /// left in it, inside a signature or out.
    #[test]
    fn a_sealed_schema_holds_no_sibling(member in arb_sealed_member(world(), 3)) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let Some(NodeSchema::NewType(repr)) = types.member_schema(member) else {
            unreachable!("a drawn member is a sealed newtype");
        };
        prop_assert!(collect_siblings(&types, scratch, repr.raw()).is_empty());
    }

    /// A relative type's sibling flag is its walk, at every placement, and rewriting every sibling
    /// as `Number` leaves none reachable.
    #[test]
    fn rewriting_every_sibling_leaves_none(repr in small_concrete(), placement in arb_placement()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let world = world();
        let window = RecursiveGroupWindow::new(scratch, &[(world.type_names[0], KKind::NewType)]);
        let sibling = window.sibling(world.type_names[0], KKind::NewType, &*types);
        let relative = placed(&*types, scratch, &world, sibling, placement);
        let relative = types.record(scratch, &[(world.binders[0], relative), (world.binders[1], repr)]);
        prop_assert!(types.enter(relative.raw()).contains_sibling(), "a placed sibling is reachable");
        prop_assert!(deep_walk(&types, scratch, relative.raw(), &|node| matches!(node, TypeNode::Sibling(_))));
        let number = types.enter(KType::NUMBER.raw());
        let rewritten = crate::types::substitute::rewrite_siblings(
            &types,
            scratch,
            types.enter(relative.raw()),
            &|_| number,
        );
        prop_assert!(!rewritten.contains_sibling());
    }

    /// The absolute twin of a relative signature over a sibling is the signature written over
    /// the member that sibling names, and the handle the sealed schemas that held it hold.
    #[test]
    fn the_absolute_of_a_relative_signature_is_its_standalone_twin(
        reprs in prop::collection::vec(small_concrete(), 1..4),
        placement in arb_placement(),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let world = world();
        let names: Vec<_> = world.type_names[..reprs.len().min(3)].to_vec();
        let reprs = &reprs[..names.len()];
        let announced: Vec<(TypeSymbol, KKind)> =
            names.iter().map(|name| (*name, KKind::NewType)).collect();
        let window = RecursiveGroupWindow::new(scratch, &announced);
        let mut held = Vec::new();
        for (index, repr) in reprs.iter().enumerate() {
            let successor = window.sibling(names[(index + 1) % names.len()], KKind::NewType, &*types);
            let relative = placed(&*types, scratch, &world, successor, placement);
            held.push(relative);
            // The relative type alone, so the sealed schema holds its absolute twin whole.
            let body = types.record(scratch, &[(world.binders[0], relative), (world.binders[1], *repr)]);
            window.fill_member(index, RelativeSchema::NewType(body), &*types, scratch);
        }
        let sealed = window.sealed().expect("the window seals on its last fill");
        for (index, relative) in held.into_iter().enumerate() {
            let successor = sealed.member((index + 1) % names.len()).expect("sealed");
            let twin = placed(&*types, scratch, &world, successor, placement);
            prop_assert_eq!(sealed.absolute(&*types, scratch, relative), twin);
            let member = sealed.member(index).expect("sealed");
            let Some(NodeSchema::NewType(repr)) = types.member_schema(member) else {
                unreachable!("a sealed newtype");
            };
            let TypeNode::Record { fields } = types.node(repr) else {
                unreachable!("a record representation stays one");
            };
            prop_assert_eq!(fields.get(world.binders[0].symbol()), Some(twin));
        }
    }
}

/// Seal a group of newtypes over `reprs`, each also referencing its successor as a sibling at its
/// placement, in announcement order or reversed, over a window hosted in `scratch`. Returns the
/// member handles in announcement order.
fn seal<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    world: &World,
    names: &[TypeSymbol],
    reprs: &[(KType, Placement)],
    reversed: bool,
) -> Vec<KType> {
    let order: Vec<usize> = if reversed {
        (0..names.len()).rev().collect()
    } else {
        (0..names.len()).collect()
    };
    let announced: Vec<(TypeSymbol, KKind)> = order
        .iter()
        .map(|index| (names[*index], KKind::NewType))
        .collect();
    let window = RecursiveGroupWindow::new(scratch, &announced);
    for (position, index) in order.iter().enumerate() {
        let (repr, placement) = reprs[*index];
        let successor = window.sibling(names[(index + 1) % names.len()], KKind::NewType, types);
        let successor = placed(types, scratch, world, successor, placement);
        let body = types.union_of(scratch, &[repr, successor]);
        window.fill_member(position, RelativeSchema::NewType(body), types, scratch);
    }
    let sealed = window.sealed().expect("the window seals on its last fill");
    (0..names.len())
        .map(|index| sealed.member(index).expect("every announced member sealed"))
        .collect()
}

// --- 9. Signatures ---

proptest! {
    #![proptest_config(binary())]

    /// *Fits* holds of a signature type and itself and of anything and `Module`, and the meet of
    /// two signature types fits both.
    #[test]
    fn fits_bounds_the_signature_meet(a in signature_type(), b in signature_type()) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        prop_assert!(
            is_signature_type(&types, a) && is_signature_type(&types, b),
            "the pair is two signature types"
        );
        prop_assert!(sig_fits(&types, scratch, a, a).is_ok());
        prop_assert!(sig_fits(&types, scratch, a, Handle::EMPTY_SIGNATURE).is_ok());
        let met = lattice::meet_through_variables(&types, scratch, a, b);
        prop_assert!(sig_fits(&types, scratch, met, a).is_ok());
        prop_assert!(sig_fits(&types, scratch, met, b).is_ok());
    }

    /// For two signature types the order is R-5 over their applications, and nothing solves.
    #[test]
    fn the_signature_order_is_its_rule(a in signature_type(), b in signature_type()) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let lower = applications(&types, scratch, a).expect("a signature type has applications");
        let upper = applications(&types, scratch, b).expect("a signature type has applications");
        prop_assert_eq!(
            order::is_subtype_of(&types, scratch, a, b),
            applications_under(&lower, &upper)
        );
    }

    /// Every interned schema is stored in its canonical order — the invariant that lets every
    /// reader walk a table straight through and look a name up by binary search.
    #[test]
    fn a_schema_is_stored_in_canonical_order(a in arb_signature(world(), 3)) {
        let types = registry();
        let TypeNode::Signature { schema, .. } = types.node(a) else {
            unreachable!("a drawn signature is one");
        };
        prop_assert!(schema.parameters.windows(2).all(|w| w[0].0 < w[1].0));
        prop_assert!(schema.manifest_members.windows(2).all(|w| w[0].0 < w[1].0));
        prop_assert!(schema.value_slots.windows(2).all(|w| w[0].0 < w[1].0));
        prop_assert!(
            schema
                .operators
                .iter()
                .all(|group| group.members.windows(2).all(|w| w[0] < w[1]))
        );
    }
}

// --- 10. Rendering ---

/// A generated type held one to four levels deep in a type that holds each level twice: a
/// record's two fields, a union of a list and a dict over it, a list of a record pairing it with
/// its list, or a dict to a record of it. What a labelled rendering labels.
fn shared() -> BoxedStrategy<Handle> {
    let world = world();
    (one(), prop::collection::vec(0u8..4, 1..5))
        .prop_map(move |(a, forms)| {
            let (types, names) = (&world.types, &world.binders);
            let mut at = a.raw();
            for form in forms {
                at = with_scratch(|scratch| match form {
                    0 => types.record(scratch, &[(names[0], at), (names[1], at)]),
                    1 => types.union_of(scratch, &[types.list(at), types.dict(at, at)]),
                    2 => {
                        let paired =
                            types.record(scratch, &[(names[0], at), (names[1], types.list(at))]);
                        types.list(paired)
                    }
                    _ => types.dict(at, types.record(scratch, &[(names[2], at)])),
                });
            }
            at
        })
        .boxed()
}

/// `text` with the labels its legend defines written back in, each where it stands: after a
/// slot's `:`, as a union's member, or bare.
fn expanded(text: &str) -> String {
    let Some((body, legend)) = text.split_once("\n  where ") else {
        return text.to_string();
    };
    let definitions: Vec<&str> = legend
        .split("\n        ")
        .map(|line| {
            line.split_once(" = ")
                .expect("a legend line defines a label")
                .1
        })
        .collect();
    fn expand(text: &str, definitions: &[&str]) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('@') {
            let (before, after) = rest.split_at(at);
            let digits = after[1..].chars().take_while(char::is_ascii_digit).count();
            let number: usize = after[1..=digits].parse().expect("a label's number");
            let definition = expand(definitions[number - 1], definitions);
            if before.ends_with(':') && definition.starts_with(':') {
                out.push_str(&before[..before.len() - 1]);
                out.push_str(&definition);
            } else if (before.ends_with(":(") || before.ends_with("| "))
                && definition.starts_with(":(")
            {
                out.push_str(before);
                out.push_str(&definition[1..]);
            } else {
                out.push_str(before);
                out.push_str(&definition);
            }
            rest = &after[1 + digits..];
        }
        out.push_str(rest);
        out
    }
    expand(body, &definitions)
}

proptest! {
    #![proptest_config(binary())]

    #[test]
    fn rendering_is_total_and_deterministic(a in one()) {
        let world = world();
        let once = crate::types::display_name(a, &world.types, &world.symbols).to_string();
        let twice = crate::types::display_name(a, &world.types, &world.symbols).to_string();
        prop_assert!(!once.is_empty());
        prop_assert_eq!(once, twice);
    }

    /// A labelled rendering, each label written back in where it stands, is the whole rendering;
    /// one with no label is the whole rendering as it is.
    #[test]
    fn a_labelled_rendering_expands_to_the_whole(a in shared()) {
        let world = world();
        let labelled = crate::types::display_name(wrap::<Parametric>(a), &world.types, &world.symbols)
            .to_string();
        let whole =
            crate::types::display_name_whole(wrap::<Parametric>(a), &world.types, &world.symbols)
                .to_string();
        prop_assert_eq!(expanded(&labelled), whole);
    }

    #[test]
    fn a_canonical_overload_set_is_an_antichain(
        overloads in prop::collection::vec(shape(), 1..4)
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let mut kept = BumpVec::with_capacity_in(overloads.len(), scratch);
        kept.extend_from_slice(&overloads);
        canonical_overloads(&types, scratch, &mut kept);
        // Canonical by subsumption, the same rule `union_of` applies to a union's members: no
        // concrete survivor lies below another, so no member promises only what a sibling already
        // does. The order is a partial order over concrete types alone, so a parametric member is
        // kept and reduces nothing.
        let concrete = |overload: &DeclaredType<Parametric>| types.enter(overload.raw()).is_concrete();
        for (index, one) in kept.iter().enumerate() {
            for (peer, other) in kept.iter().enumerate() {
                prop_assert!(
                    index == peer
                        || !(concrete(one) && concrete(other))
                        || !order::is_subtype_of(&types, scratch, other.raw(), one.raw()),
                    "a canonical overload set kept a member below another",
                );
            }
        }
        // And the drop is complete: everything dropped has a survivor standing for it, so the
        // canonical set promises everything the input did.
        for dropped in &overloads {
            prop_assert!(
                kept.contains(dropped)
                    || kept
                        .iter()
                        .any(|survivor| {
                            order::is_subtype_of(&types, scratch, survivor.raw(), dropped.raw())
                        }),
                "an overload was dropped with no survivor below it",
            );
        }
    }
}

// --- Tiers ---

/// A fresh branch chain over the world's frozen load and a fresh agent tier, in `region`.
fn beside<'r>(world: &World, region: &'r Bump) -> TypeChain<'r, BumpHalf<'r>> {
    TypeChain::new(
        world.frozen,
        Agent::in_region(region),
        BumpHalf::new(region),
    )
}

/// Whether `kt` reads in `there` exactly as in the world: one digest recomputed off its content,
/// one set of flags, one pair of handle bits, one rendering — which enters every handle a side
/// table holds.
fn reads_alike<'r>(
    world: &World,
    there: &TypeChain<'r, BumpHalf<'r>>,
    kt: DeclaredType<Parametric>,
) -> bool {
    let scratch = Bump::new();
    let (here, laid) = (world.types.enter(kt.raw()), there.enter(kt.raw()));
    crate::types::digest::node_digest(&scratch, &laid.view()) == here.digest()
        && laid.flags() == here.flags()
        && laid.handle().in_root() == here.handle().in_root()
        && laid.handle().is_concrete() == here.handle().is_concrete()
        && crate::types::display_name(kt, there, &world.symbols).to_string()
            == crate::types::display_name(kt, &world.types, &world.symbols).to_string()
}

proptest! {
    #![proptest_config(binary())]

    /// A copy's transfer re-lays a type at its own digest and flags: adopted into a fresh branch
    /// over the same root, every generated type reads as it did where it was built.
    #[test]
    fn an_adopted_type_reads_as_its_source(kt in one()) {
        let world = world();
        let region = Bump::new();
        let there = beside(&world, &region);
        there.adopt(world.branch(), kt);
        prop_assert!(reads_alike(&world, &there, kt));
    }

    /// A term mints back its type: exported from where it was built for a reader over the same
    /// root, then minted into that reader, every generated type reads as it did, and the term
    /// copied nothing the reader already resolved.
    #[test]
    fn a_minted_term_reads_as_its_source(kt in one()) {
        let world = world();
        let region = Bump::new();
        let there = beside(&world, &region);
        let (lay, scratch) = (Bump::new(), Bump::new());
        let term = world.types.export(kt, &there, &lay, &scratch);
        prop_assert_eq!(term.is_empty(), kt.raw().in_root());
        there.mint(&term);
        prop_assert!(reads_alike(&world, &there, kt));
        // A reader that holds the type already is handed nothing to mint.
        prop_assert!(world.types.export(kt, &there, &lay, &scratch).is_empty());
    }

    /// A merge enters every node of its source: each then resolves without a link.
    #[test]
    fn a_merge_finds_every_source_entry(kt in one()) {
        let world = world();
        world.types.enter(kt.raw());
        let region = Bump::new();
        let there = beside(&world, &region);
        let Some(branch) = world.branch() else {
            return Ok(());
        };
        there.merge(branch);
        let mut every = true;
        branch.each_digest(|digest| every &= there.find(digest).is_some());
        prop_assert!(every);
    }

    /// A chain linked to the generating chain's branch reads every generated type as the world
    /// does, and holds exactly the handles it read: one, unless the root holds it.
    #[test]
    fn a_linked_chain_reads_through_and_holds_what_it_read(kt in one()) {
        let world = world();
        world.types.enter(kt.raw());
        let region = Bump::new();
        let there = beside(&world, &region);
        if let Some(branch) = world.branch() {
            there.link(branch);
        }
        prop_assert!(reads_alike(&world, &there, kt));
        let rooted = world.frozen.find(kt.raw().digest()).is_some();
        let read = there.own_len();
        prop_assert!(read >= usize::from(!rooted));
        let before = read;
        there.enter(kt.raw());
        prop_assert_eq!(there.own_len(), before, "a second read caches nothing more");
    }
}

// --- Handle flags ---

proptest! {
    #![proptest_config(binary())]

    /// A handle's two flags are not its identity: under any flags, it equals, hashes and orders
    /// as itself, and its digest holds neither.
    #[test]
    fn a_handles_flags_are_not_its_identity(kt in one()) {
        use std::hash::BuildHasher;
        let handle = kt.raw();
        let hasher = std::collections::hash_map::RandomState::new();
        for (in_root, concrete) in [(false, false), (false, true), (true, false), (true, true)] {
            let flagged = Handle::new(handle.digest(), in_root, concrete);
            prop_assert_eq!(flagged, handle);
            prop_assert_eq!(hasher.hash_one(flagged), hasher.hash_one(handle));
            prop_assert_eq!(flagged.cmp(&handle), std::cmp::Ordering::Equal);
        }
        prop_assert_eq!(handle.digest().0 >> 126, 0);
    }

    /// A handle's flags are true of its node, and so are each of its children's: in-root where the
    /// root holds the node, concrete where nothing parametric is reachable from it.
    #[test]
    fn a_handles_flags_are_true(kt in one()) {
        let world = world();
        let node = world.types.enter(kt.raw());
        let mut handles = vec![node.handle()];
        crate::types::walk::unary::children(&node.view(), &mut |child, _| {
            handles.push(child.handle());
        });
        for handle in handles {
            prop_assert_eq!(handle.in_root(), world.frozen.find(handle.digest()).is_some());
            prop_assert_eq!(handle.is_concrete(), world.types.enter(handle).is_concrete());
        }
    }

    /// `concrete_declared` is `concrete` lifted over a declared type: a scheme where no variable
    /// but its own group's is reachable from it, so that reading it from above leaves it as it is,
    /// and every scheme so read.
    #[test]
    fn concrete_declared_lifts_concrete(kt in one()) {
        let world = world();
        let bump = Bump::new();
        let lifted = world.types.concrete_declared(kt);
        match kt {
            DeclaredType::Scheme(scheme) => {
                let above = scheme_bound_above(&world.types, &bump, scheme);
                prop_assert_eq!(lifted, (above == scheme).then_some(DeclaredType::Scheme(scheme)));
                prop_assert_eq!(
                    world.types.concrete_declared(DeclaredType::Scheme(above)),
                    Some(DeclaredType::Scheme(above))
                );
            }
            DeclaredType::Type(kt) => {
                prop_assert_eq!(lifted, world.types.concrete(kt).map(DeclaredType::Type));
            }
        }
    }
}

proptest! {
    #![proptest_config(sparse())]

    /// A conditional solve commutes with binding: where a static solve's report gives no reason
    /// and has a conditional solution, binding each lexical variable as a run does and then solving
    /// succeeds exactly where every condition, bound, holds; and there each meet variable is the
    /// meet of its operands bound, and every other variable the conditional solution bound.
    #[test]
    fn a_conditional_solve_commutes_with_binding(
        (a, b) in conditioned_pair(),
        draw in conditioned_draw(),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let (arguments, _) = static_and_carried(&types, scratch, a, b, &draw);
        let uppers: Vec<Handle> = arguments.iter().map(|argument| argument.upper).collect();
        let statics = step_jointly(&types, scratch, a, &uppers, false);
        let report = statics.report.filter(|report| report.reasons.is_empty());
        prop_assume!(report.is_some_and(|report| report.conditional.is_some()));
        let report = report.expect("assumed");
        let conditional = report.conditional.expect("assumed");
        let bind = |kt: Handle| instance(&types, scratch, kt, &draw);
        let bound: Vec<Handle> = uppers.iter().map(|upper| bind(*upper)).collect();
        let run = solve_jointly(&types, scratch, bind(a), &bound);
        let holds = (report.conditions.iter())
            .all(|condition| order::fits(&types, scratch, bind(condition.a.raw()), bind(condition.b.raw())));
        prop_assert_eq!(run.is_some(), holds, "a run failed where every condition held, or the other way");
        let Some(run) = run else {
            return Ok(());
        };
        for (variable, ran) in run.iter().enumerate() {
            match report.meets.iter().find(|meet| usize::from(meet.variable) == variable) {
                Some(meet) => {
                    let mut operands: Vec<Handle> =
                        meet.operands[1..].iter().map(|operand| bind(operand.raw())).collect();
                    operands.sort_unstable();
                    operands.dedup();
                    let met = operands.iter().fold(meet.operands[0].raw(), |met, operand| {
                        lattice::meet_through_variables(&types, scratch, met, *operand)
                    });
                    prop_assert_eq!(met, *ran, "a run's meet is not the meet of its operands bound");
                }
                None => prop_assert_eq!(
                    bind(conditional.types[variable].raw()),
                    *ran,
                    "a run's solution is not the conditional one bound",
                ),
            }
        }
    }

    /// A conditional judged solve commutes with binding: where a candidate's report gives no reason
    /// and has a conditional solution, and every condition holds at a binding, judging the
    /// candidate bound over its arguments bound solves, save where a later class or a slot typed
    /// at a downstream variable may refuse, and
    /// reaches the conditional intervals bound for each variable no later class solves again and
    /// no meet answers.
    #[test]
    fn a_conditional_judged_solve_commutes_with_binding(
        (a, b) in conditioned_pair(),
        draw in conditioned_draw(),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let (arguments, _) = static_and_carried(&types, scratch, a, b, &draw);
        let judged = judge_by_class(&types, scratch, a, &arguments);
        let report = judged.solve.report.filter(|report| report.reasons.is_empty());
        prop_assume!(report.is_some_and(|report| report.conditional.is_some()));
        let report = report.expect("assumed");
        let conditional = report.conditional.expect("assumed");
        let bind = |kt: Handle| instance(&types, scratch, kt, &draw);
        prop_assume!(report.conditions.iter().all(|condition| {
            order::fits(&types, scratch, bind(condition.a.raw()), bind(condition.b.raw()))
        }));
        let bound: Vec<Interval<Handle>> = (arguments.iter())
            .map(|argument| Interval { lower: bind(argument.lower), upper: bind(argument.upper) })
            .collect();
        let run = judge_by_class(&types, scratch, bind(a), &bound);
        // A later class, which the load judged against a failed class's variables at their
        // bounds or against a meet, may refuse at a binding, as a verdict of *maybe* allows; so
        // may a slot typed at a downstream variable, judged against what a binding solves it to.
        // A shape of one class with neither solves where every condition holds.
        let Some(run) = run.solve.intervals() else {
            let classes = shape_classes(a, &types);
            let later_class = classes.iter().any(|class| class != classes.get(0));
            let arity = types.split(a).0.bounds.len();
            let downstream_slot = shape_slots(a, &types).any(|slot| {
                (0..arity).any(|variable| {
                    report.downstream & (1 << variable) != 0
                        && types.references_quantifier(scratch, slot, variable)
                })
            });
            prop_assert!(
                later_class || downstream_slot,
                "a run of one class did not solve where every condition held"
            );
            return Ok(());
        };
        for (variable, (load, run)) in conditional.intervals.iter().zip(run).enumerate() {
            let met = report.meets.iter().any(|meet| usize::from(meet.variable) == variable);
            if met || report.downstream & (1 << variable) != 0 {
                continue;
            }
            prop_assert_eq!(bind(load.lower.raw()), run.lower.raw(), "a lower end moved");
            prop_assert_eq!(bind(load.upper.raw()), run.upper.raw(), "an upper end moved");
        }
    }
}

// --- Piece variables ---

/// Whether `scheme`'s group holds a piece variable.
fn holds_a_piece<'ty>(types: &TypeChain<'ty, impl Habitat<'ty>>, scheme: Handle) -> bool {
    let group = types.split(scheme).0;
    (0..group.bounds.len()).any(|variable| group.piece_of(variable).is_some())
}

/// The piece `step` of `base`, read as a call's solve reads it.
fn piece_of<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    base: Handle,
    step: crate::types::node::PieceStep,
) -> Option<Handle> {
    let base = types.enter(base);
    crate::types::ranking::piece(types, scratch, Group::EMPTY, base, step).map(|p| p.handle())
}

/// `scheme` declared again with its variables in `order`, each piece's base and each occurrence
/// renumbered alike: the door's handle and the map from that declaration order to
/// the group's.
fn redeclared<'ty, 's>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'s>,
    scheme: Handle,
    order: &[usize],
) -> (Handle, &'s [usize]) {
    let (group, body) = types.split(scheme);
    let arity = order.len();
    // `order[declared]` is the group variable declared at `declared`; `at[variable]` the reverse.
    let mut at = vec![0; arity];
    for (declared, variable) in order.iter().enumerate() {
        at[*variable] = declared;
    }
    let names: Vec<TypeSymbol> = order
        .iter()
        .map(|variable| group.names[*variable])
        .collect();
    let bounds: Vec<KType> = order
        .iter()
        .map(|variable| group.bounds[*variable])
        .collect();
    let binding: Vec<GroupBinding> = (order.iter())
        .map(|variable| match group.binding_of(*variable) {
            GroupBinding::Piece { of, step } => GroupBinding::Piece {
                of: u16::try_from(at[usize::from(of)]).expect("a small group"),
                step,
            },
            each => each,
        })
        .collect();
    let renumbered: Vec<Handle> = (0..arity)
        .map(|variable| types.quantified(at[variable], group.bounds[variable]).raw())
        .collect();
    let renumber = |kt: Handle| substitute_quantified(types, scratch, kt, &renumbered);
    match types.node(body) {
        TypeNode::KFunction { params, ret } => {
            let params: Vec<(BinderSymbol, Handle)> = params
                .iter()
                .map(|(name, kt)| (name, renumber(kt)))
                .collect();
            types.function_scheme_binding_raw(
                scratch,
                &names,
                &bounds,
                &binding,
                &params,
                renumber(ret),
            )
        }
        TypeNode::ExpressionShape {
            elements,
            classes,
            ret,
        } => {
            let elements: Vec<DispatchTokenElement> = elements
                .iter()
                .map(|element| match element {
                    DispatchTokenElement::Slot(kt) => DispatchTokenElement::Slot(renumber(kt)),
                    keyword => keyword,
                })
                .collect();
            let classes: Vec<u16> = classes.iter().collect();
            types.shape_scheme_binding_raw(
                scratch,
                &names,
                &bounds,
                &binding,
                &elements,
                &classes,
                renumber(ret),
            )
        }
        _ => unreachable!("a scheme's body is a function type or a shape"),
    }
}

proptest! {
    #![proptest_config(sparse())]

    /// A piece variable is the piece of its base: wherever a call admits, the solution holds the
    /// piece of what its base solved to at each piece variable.
    #[test]
    fn a_piece_variable_solves_to_the_piece_of_its_base((a, b) in admitted_pair()) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        prop_assume!(holds_a_piece(&types, a));
        let bump = Bump::new();
        let scratch = &bump;
        let arguments: Vec<Handle> = shape_slots(b, &types).collect();
        let Some(solution) = admit_by_class(&types, scratch, a, &arguments) else {
            return Ok(());
        };
        let group = types.split(a).0;
        for variable in 0..group.bounds.len() {
            if let Some((of, step)) = group.piece_of(variable) {
                prop_assert_eq!(
                    Some(solution[variable]),
                    piece_of(&types, scratch, solution[of], step),
                    "a piece variable solved unlike the piece of its base",
                );
            }
        }
    }

    /// One type, one handle, with pieces: declaring a scheme's variables in any order, each
    /// piece's base renumbered with them, builds one handle.
    #[test]
    fn alpha_variants_with_a_renumbered_base_intern_once(
        a in prop_oneof![shape(), function()],
        keys in prop::collection::vec(any::<u8>(), 4),
    ) {
        let a = a.raw();
        let types = registry();
        prop_assume!(holds_a_piece(&types, a));
        let bump = Bump::new();
        let scratch = &bump;
        let arity = types.split(a).0.bounds.len();
        let mut order: Vec<usize> = (0..arity).collect();
        order.sort_by_key(|variable| (keys[*variable % keys.len()], *variable));
        prop_assert_eq!(redeclared(&types, scratch, a, &order).0, a);
    }

    /// No class solves a piece (README § A piece of another variable): a slot typed at pieces
    /// alone admits where it stands as it would moved to just after the slot its latest base is
    /// first typed at, in that slot's class. The same arguments, permuted alike, admit or not
    /// alike, at one solution.
    #[test]
    fn a_piece_slot_admits_as_it_does_after_its_base((a, b) in admitted_pair()) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let moved = piece_slot_moved(&types, scratch, a);
        prop_assume!(moved.is_some());
        let (shifted, placed, map) = moved.expect("assumed");
        let arguments: Vec<Handle> = shape_slots(b, &types).collect();
        let permuted: Vec<Handle> = placed.iter().map(|each| arguments[*each]).collect();
        let before = admit_by_class(&types, scratch, a, &arguments);
        let after = admit_by_class(&types, scratch, shifted, &permuted);
        prop_assert_eq!(before.is_some(), after.is_some(), "moving a piece slot changed admission");
        if let (Some(before), Some(after)) = (before, after) {
            for variable in 0..map.len() {
                prop_assert_eq!(before[variable], after[map[variable]], "moving a piece slot moved a solution");
            }
        }
    }

    /// A load-time verdict depends on no slot order: a slot typed at pieces alone is judged where
    /// it stands as it is moved to just after the slot its latest base is first typed at. The
    /// same static types, permuted alike, are *never*, *always* or *maybe* alike.
    #[test]
    fn a_piece_slot_judges_as_it_does_after_its_base(
        (a, b) in candidate_pair(),
        draw in draw(),
    ) {
        let (a, b) = (a.raw(), b.raw());
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let moved = piece_slot_moved(&types, scratch, a);
        prop_assume!(moved.is_some());
        let (shifted, placed, _) = moved.expect("assumed");
        let (arguments, _) = static_and_carried(&types, scratch, a, b, &draw);
        let permuted: Vec<Interval<Handle>> = placed.iter().map(|each| arguments[*each]).collect();
        let before = judge_by_class(&types, scratch, a, &arguments).verdict;
        let after = judge_by_class(&types, scratch, shifted, &permuted).verdict;
        prop_assert_eq!(before, after, "moving a piece slot changed the verdict");
    }
}

/// The closed module types a member piece through [`World::meets`]'s meets is read over: modules
/// whose parts agree and differ on the shared parameter, their union, a meet pinning both parts,
/// a module that fits only the first part, one that fits each part of `contra` apart, and three
/// declaring their own member, one fitting each part of `fixed_apart`.
fn meet_bases() -> Vec<KType> {
    let world = world();
    let meets = world.meets();
    let bump = Bump::new();
    let both = world.types.union_of(&bump, &[meets.agree, meets.differ]);
    vec![
        meets.agree,
        meets.differ,
        meets.wide,
        both,
        meets.first_only,
        meets.eats_apart,
        meets.own_number,
        meets.own_str,
        meets.own_apart,
    ]
}

/// One of [`meet_bases`].
fn meet_base() -> BoxedStrategy<KType> {
    prop::sample::select(meet_bases()).boxed()
}

/// Two of [`meet_bases`], the first fitting the second.
fn meet_base_below() -> BoxedStrategy<(KType, KType)> {
    let types = registry();
    let bump = Bump::new();
    let bases = meet_bases();
    let pairs: Vec<(KType, KType)> = (bases.iter())
        .flat_map(|lower| bases.iter().map(move |upper| (*lower, *upper)))
        .filter(|(lower, upper)| fits(&types, &bump, *lower, *upper))
        .collect();
    prop::sample::select(pairs).boxed()
}

/// [`World::meets`]'s two parts, each pinned at `at`, met.
fn meet_pinned_at<'ty>(types: &TypeChain<'ty, impl Habitat<'ty>>, at: KType) -> KType {
    let world = world();
    let (meets, label) = (world.meets(), world.type_names[0]);
    let bump = Bump::new();
    let pin = [(BinderSymbol::Type(label), at)];
    let parts = meets
        .parts
        .map(|part| types.signature_apply::<KType>(&bump, part, &pin));
    types.signature_meet(&bump, &parts)
}

proptest! {
    #![proptest_config(strict())]

    /// A member piece through a meet is the least type at which its base fits every part declaring
    /// the label: the base fits each part pinned at it, and every type the base fits each part at
    /// lies above it. Where there is none, no type fits each part. Through a meet one of whose
    /// parts pins the label, the piece is that pin, where the base fits every part at it.
    #[test]
    fn a_meet_piece_is_the_least_type_its_base_fits_every_part_at(base in meet_base()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let world = world();
        let (meets, label) = (world.meets(), world.type_names[0]);
        let read = |through| {
            piece_of(&types, scratch, base.raw(), PieceStep::Member { through, label })
        };
        let fits_each = |at: KType| fits(&types, scratch, base, meet_pinned_at(&types, at));
        let either = types.union_of(scratch, &[KType::NUMBER, KType::STR]);
        let candidates = [
            KType::NEVER, KType::NUMBER, KType::STR, KType::BOOL, either, KType::ANY,
            types.list(KType::NUMBER),
        ];
        match read(meets.open) {
            Some(piece) => {
                let piece = types.concrete(wrap(piece)).expect("a closed base's piece is closed");
                prop_assert!(fits_each(piece), "the base does not fit each part at its piece");
                for at in candidates.iter().filter(|at| fits_each(**at)) {
                    prop_assert!(
                        is_subtype_of(&types, scratch, piece, *at),
                        "the base fits each part below its piece"
                    );
                }
            }
            None => prop_assert!(
                !candidates.iter().any(|at| fits_each(*at)),
                "the base fits each part at one type but has no piece"
            ),
        }
        prop_assert_eq!(
            read(meets.mixed),
            fits_each(KType::NUMBER).then_some(KType::NUMBER.raw())
        );
    }

    /// A meet member its parts alone guarantee ([`meet_member`]) is total: every base fitting the
    /// meet has the piece through it. Parts each leaving it open under one bound and reading it
    /// only covariantly guarantee it, as parts fixing it alike do — a pin, a manifest member
    /// closed under its pins, and a manifest member over an open parameter beside a closed one —
    /// and as manifest members over open parameters alone do, each the module's own. A part
    /// reading it contravariantly or both ways does not, nor a pin beside a manifest member over
    /// an open parameter, and a base may fit a meet of either with no piece.
    #[test]
    fn a_guaranteed_meet_member_is_total(base in meet_base()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let world = world();
        let (meets, label) = (world.meets(), world.type_names[0]);
        let member = |meet: KType| meet_member(&types, scratch, meet, label, &mut |a, b| a == b);
        let guaranteed = |meet: KType| {
            matches!(
                member(meet),
                Some(
                    MeetMember::Declared { guaranteed: true, .. }
                        | MeetMember::Varies { guaranteed: true }
                )
            )
        };
        let both = types.signature_meet(scratch, &[meets.parts[0], meets.cell]);
        let declared = |fixed: Option<KType>, open: bool, guaranteed: bool| {
            Some(MeetMember::Declared { fixed, open, guaranteed })
        };
        prop_assert_eq!(member(both), declared(None, true, false));
        prop_assert_eq!(member(meets.boxed), Some(MeetMember::Varies { guaranteed: false }));
        prop_assert_eq!(member(meets.fixed_pin), declared(Some(KType::NUMBER), false, true));
        prop_assert_eq!(member(meets.settled), declared(Some(KType::NUMBER), false, true));
        prop_assert_eq!(member(meets.own), Some(MeetMember::Varies { guaranteed: true }));
        prop_assert!(guaranteed(meets.open) && guaranteed(meets.wide));
        prop_assert!(!guaranteed(meets.mixed) && !guaranteed(meets.contra));
        // Each guaranteeing meet is fitted by some base, so the law below is not vacuous.
        for meet in [meets.fixed_pin, meets.settled, meets.own] {
            prop_assert!(fits(&types, scratch, meets.own_number, meet));
        }
        for meet in [
            meets.open, meets.mixed, meets.wide, meets.contra, both, meets.boxed,
            meets.fixed_pin, meets.settled, meets.own,
        ] {
            let step = PieceStep::Member { through: meet, label };
            if guaranteed(meet) && fits(&types, scratch, base, meet) {
                prop_assert!(
                    piece_of(&types, scratch, base.raw(), step).is_some(),
                    "a base fitting a guaranteeing meet lacks its piece"
                );
            }
        }
        let apart = PieceStep::Member { through: meets.contra, label };
        prop_assert!(fits(&types, scratch, meets.eats_apart, meets.contra));
        prop_assert!(piece_of(&types, scratch, meets.eats_apart.raw(), apart).is_none());
        let unsettled = PieceStep::Member { through: meets.boxed, label };
        prop_assert!(fits(&types, scratch, meets.own_str, meets.boxed));
        prop_assert!(piece_of(&types, scratch, meets.own_str.raw(), unsettled).is_none());
    }

    /// A meet member its parts fix apart ([`MeetMember::Disagrees`]) is no base's: no base has
    /// the piece through the meet, whether it fits the meet or not.
    #[test]
    fn a_disagreeing_meet_member_is_absent(base in meet_base()) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let world = world();
        let (meets, label) = (world.meets(), world.type_names[0]);
        // Each disagreeing meet is fitted by some base, so the law is not vacuous.
        prop_assert!(fits(&types, scratch, meets.differ, meets.split));
        prop_assert!(fits(&types, scratch, meets.own_apart, meets.fixed_apart));
        for meet in [meets.fixed_apart, meets.split] {
            prop_assert_eq!(
                meet_member(&types, scratch, meet, label, &mut |a, b| a == b),
                Some(MeetMember::Disagrees)
            );
            let step = PieceStep::Member { through: meet, label };
            prop_assert!(
                piece_of(&types, scratch, base.raw(), step).is_none(),
                "a base has a piece its meet's parts fix apart"
            );
        }
    }

    /// A meet piece survives below its base and shrinks: a base fitting another that has the piece
    /// has it too, under the other's.
    #[test]
    fn a_meet_piece_survives_below_its_base_and_shrinks(
        (lower, upper) in meet_base_below(),
        mixed in any::<bool>(),
    ) {
        let types = registry();
        let bump = Bump::new();
        let scratch = &bump;
        let world = world();
        let (meets, label) = (world.meets(), world.type_names[0]);
        let through = if mixed { meets.mixed } else { meets.open };
        let step = PieceStep::Member { through, label };
        if let Some(up) = piece_of(&types, scratch, upper.raw(), step) {
            let low = piece_of(&types, scratch, lower.raw(), step);
            prop_assert!(low.is_some(), "a base below one with the piece lacks it");
            let (low, up) = (wrap(low.expect("checked")), wrap(up));
            prop_assert!(
                is_subtype_of(
                    &types,
                    scratch,
                    types.concrete(low).expect("closed"),
                    types.concrete(up).expect("closed"),
                ),
                "a base below one with the piece has a wider piece"
            );
        }
    }
}

/// `shape` with a slot typed at pieces alone, each of whose bases some slot is typed at, moved to
/// just after the slot its latest base is first typed at, in that slot's class: the moved shape,
/// each of its slot positions' original slot, and the map from `shape`'s group order to its. `None`
/// where `shape` has no such slot, or a slot without a keyword before it.
fn piece_slot_moved<'ty, 's>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'s>,
    shape: Handle,
) -> Option<(Handle, Vec<usize>, &'s [usize])> {
    if !holds_a_piece(types, shape) {
        return None;
    }
    let (group, body) = types.split(shape);
    let TypeNode::ExpressionShape {
        elements,
        classes,
        ret,
    } = types.node(body)
    else {
        return None;
    };
    let slots: Vec<Handle> = shape_slots(shape, types).collect();
    let classes: Vec<u16> = (0..slots.len()).map(|slot| classes.get(slot)).collect();
    let arity = group.bounds.len();
    let names = |slot: usize, variable: usize| {
        types.references_quantifier(scratch, types.enter(slots[slot]), variable)
    };
    let first = |variable: usize| {
        (0..slots.len())
            .filter(|slot| names(*slot, variable))
            .min_by_key(|slot| classes[*slot])
    };
    // The slot typed at pieces alone, each of whose bases some slot is typed at, and the slot
    // its latest base is first typed at.
    let (slot, base) = (0..slots.len()).find_map(|slot| {
        let typed: Vec<usize> = (0..arity).filter(|v| names(slot, *v)).collect();
        if typed.is_empty() || typed.iter().any(|v| group.piece_of(*v).is_none()) {
            return None;
        }
        let bases: Option<Vec<usize>> = (typed.iter())
            .map(|v| first(group.piece_of(*v).expect("a piece").0))
            .collect();
        Some((slot, bases?.into_iter().max_by_key(|base| classes[*base])?))
    })?;
    // Slot positions in the moved shape: `slot` just after `base`.
    let mut placed: Vec<usize> = (0..slots.len()).filter(|each| *each != slot).collect();
    let after = placed
        .iter()
        .position(|each| *each == base)
        .expect("the base stays")
        + 1;
    placed.insert(after, slot);
    // The moved slot takes its base's class, and the classes stay dense.
    let mut moved_classes: Vec<u16> = placed
        .iter()
        .map(|each| {
            if *each == slot {
                classes[base]
            } else {
                classes[*each]
            }
        })
        .collect();
    if !(0..slots.len()).any(|each| each != slot && classes[each] == classes[slot]) {
        for class in moved_classes.iter_mut() {
            if *class > classes[slot] {
                *class -= 1;
            }
        }
    }
    let keywords: Vec<DispatchTokenElement> = elements
        .iter()
        .filter(|element| matches!(element, DispatchTokenElement::Keyword(_)))
        .collect();
    if keywords.len() != slots.len() {
        return None;
    }
    let run: Vec<DispatchTokenElement> = keywords
        .iter()
        .zip(&placed)
        .flat_map(|(keyword, each)| [*keyword, DispatchTokenElement::Slot(slots[*each])])
        .collect();
    let binding: Vec<GroupBinding> = (0..arity).map(|v| group.binding_of(v)).collect();
    let (shifted, map) = types.shape_scheme_binding_raw(
        scratch,
        group.names,
        group.bounds,
        &binding,
        &run,
        &moved_classes,
        ret,
    );
    Some((shifted, placed, map))
}
