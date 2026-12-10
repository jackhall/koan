//! Intervals: a collector's bounds, the interval a solve reports per variable, and a type read
//! through intervals. The worked examples a law cannot name; the interval law itself is in
//! [`properties`](super::properties).

use crate::symbols::{BinderSymbol, SymbolInterner};
use bumpstorage::{Bump, BumpAllocator};

use super::raw::substitute::{Side, read_through};
use super::raw::unify::admits;
use crate::types::chain::TypeChain;
use crate::types::handle::{Handle, KType, TypeHandle};
use crate::types::unify::{Collector, Interval};
use crate::types::walk::Variance;

/// A chain, an interner and a region.
struct World<'r> {
    region: BumpAllocator<'r>,
    types: TypeChain<'r, crate::types::tiers::BumpHalf<'r>>,
    symbols: SymbolInterner,
}

impl<'r> World<'r> {
    fn new(region: BumpAllocator<'r>) -> Self {
        World {
            region,
            types: crate::types::tests::tiered(region),
            symbols: SymbolInterner::new(),
        }
    }

    /// `FN :{<name> :<param>} -> <ret>`, binding no group.
    fn function(&self, name: &str, param: Handle, ret: Handle) -> Handle {
        let name = BinderSymbol::declared(name, &self.symbols).expect("a bindable token");
        self.types.function_type(self.region, &[(name, param)], ret)
    }

    fn union(&self, members: &[Handle]) -> Handle {
        self.types.union_of(self.region, members)
    }

    /// The one variable of a group bounded by `bound`, solved over `declared` against `carried`,
    /// and its interval.
    fn interval(
        &self,
        bound: KType,
        declared: Handle,
        carried: Handle,
        exact: bool,
    ) -> Interval<Handle> {
        let entered = |handle: Handle| self.types.enter(handle);
        let record = crate::types::ranking::class_step(
            &self.types,
            self.region,
            &[entered(bound.raw())],
            &[None],
            &[(entered(declared), entered(carried))],
            exact,
        );
        record.intervals().expect("the group solves")[0].raw()
    }
}

/// Under `FOR ALL #{Elt: Number} #(F x :(Elt | Null)) -> Elt`, `F null` solves `Elt` to its bound.
#[test]
fn a_variable_no_contribution_reaches_solves_to_its_bound() {
    let bump = Bump::new();
    let world = World::new(&bump);
    let elt = world.types.quantified(0, KType::NUMBER).raw();
    let slot = world.union(&[elt, KType::NULL.raw()]);
    let mut collector = Collector::<Handle>::new(&world.types, world.region, &[KType::NUMBER]);
    admits(
        &world.types,
        world.region,
        slot,
        KType::NULL.raw(),
        Variance::Co,
        &mut collector,
    )
    .expect("null admits");
    assert_eq!(
        collector.solve(&world.types).unwrap().as_slice(),
        [KType::NUMBER.raw()]
    );
}

#[test]
fn a_solve_reports_an_interval_per_variable() {
    let bump = Bump::new();
    let world = World::new(&bump);
    let elt = world.types.quantified(0, KType::ANY).raw();
    assert_eq!(
        world.interval(KType::ANY, elt, KType::NUMBER.raw(), false),
        Interval::within(KType::NUMBER),
        "a bare slot reaches the variable from below",
    );
    assert_eq!(
        world.interval(KType::ANY, elt, KType::NUMBER.raw(), true),
        Interval::point(KType::NUMBER.raw()),
        "an exact argument pins it",
    );
    assert_eq!(
        world.interval(
            KType::ANY,
            world.function("x", elt, KType::NULL.raw()),
            world.function("x", KType::NUMBER.raw(), KType::NULL.raw()),
            false,
        ),
        Interval {
            lower: KType::NUMBER.raw(),
            upper: Handle::ANY
        },
        "a contravariant position bounds it from below alone",
    );
    let list_of_number = world.types.list(KType::NUMBER.raw());
    assert_eq!(
        world.interval(
            KType::ANY,
            world.union(&[world.types.list(elt), KType::NULL.raw()]),
            world.union(&[list_of_number, KType::NULL.raw()]),
            false,
        ),
        Interval::within(KType::ANY),
        "an argument may miss a position under a union",
    );
}

/// `FN :{y :Elt} -> Elt` with `Elt` between `Number` and `Number | Str`.
#[test]
fn a_type_reads_through_intervals_by_variance() {
    let bump = Bump::new();
    let world = World::new(&bump);
    let elt = world.types.quantified(0, KType::ANY).raw();
    let number_or_str = world.union(&[KType::NUMBER.raw(), KType::STR.raw()]);
    let f = world.function("y", elt, elt);
    let read = |side| {
        read_through(&world.types, world.region, f, side, &mut |_, _| {
            Some(Interval {
                lower: KType::NUMBER.raw(),
                upper: number_or_str,
            })
        })
    };
    assert_eq!(
        read(Side::Above),
        world.function("y", KType::NUMBER.raw(), number_or_str)
    );
    assert_eq!(
        read(Side::Below),
        world.function("y", number_or_str, KType::NUMBER.raw())
    );
}

/// Whether a run reproduces a solve over static types naming the lexical variable `Outer`: a
/// contribution handed whole to a cell does, a read through `Outer`'s ends or a meet over it does
/// not, and a failure does where the failing verdict is concrete.
mod reproducible {
    use super::*;
    use crate::symbols::TypeSymbol;
    use crate::types::handle::wrap;
    use crate::types::node::Step;
    use crate::types::unify::{Condition, Reasons};

    /// The lexical variable `Outer` at level 0 under `bound`.
    fn outer(world: &World<'_>, bound: KType) -> Handle {
        let name = TypeSymbol::declared("Outer", &world.symbols).expect("a Type token");
        world.types.lexical(0, name, bound).raw()
    }

    /// `kt`, which the test builds closed, as a bound.
    fn closed(world: &World<'_>, kt: Handle) -> KType {
        world.types.concrete(wrap(kt)).expect("a closed type")
    }

    /// A one-variable collector after admitting each `(declared, carried)` pair, and whether every
    /// admission succeeded.
    fn collect<'w>(
        world: &World<'w>,
        pairs: &[(Handle, Handle)],
    ) -> (Collector<'w, 'w, Handle>, bool) {
        let mut collector = Collector::<Handle>::new(&world.types, world.region, &[KType::ANY]);
        let admitted = pairs.iter().all(|(declared, carried)| {
            admits(
                &world.types,
                world.region,
                *declared,
                *carried,
                Variance::Co,
                &mut collector,
            )
            .is_ok()
        });
        (collector, admitted)
    }

    #[test]
    fn a_contribution_handed_whole_to_a_cell_is_reproducible() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let list_of_outer = world.types.list(outer(&world, KType::ANY));
        let (collector, admitted) = collect(&world, &[(elt, list_of_outer)]);
        assert!(admitted);
        assert_eq!(
            collector.solve(&world.types).unwrap().as_slice(),
            [list_of_outer]
        );
        assert!(
            collector
                .solve_reporting(&world.types, true)
                .report
                .is_none()
        );
    }

    /// A declared list against `Outer` bounded by a list reads no end: `Elt` takes `Outer`'s
    /// element, which each binding reduces to what its own solve gives.
    #[test]
    fn a_solve_over_a_variables_piece_is_reproducible() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let numbers = world.types.list(KType::NUMBER.raw());
        let outer = outer(&world, closed(&world, numbers));
        let (collector, admitted) = collect(&world, &[(world.types.list(elt), outer)]);
        assert!(admitted);
        let element = world
            .types
            .projection(world.region, wrap(outer), Step::Element)
            .expect("a list's element");
        assert_eq!(
            collector.solve(&world.types).unwrap().as_slice(),
            [element.raw()]
        );
        assert!(
            collector
                .solve_reporting(&world.types, true)
                .report
                .is_none()
        );
    }

    /// A declared function against `Outer` bounded by one has no piece to unfold into, so the
    /// solve reads `Outer` through its bound.
    #[test]
    fn a_read_through_a_variables_bound_is_not_reproducible() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let number = KType::NUMBER.raw();
        let outer = outer(&world, closed(&world, world.function("x", number, number)));
        let (collector, admitted) = collect(&world, &[(world.function("x", number, elt), outer)]);
        assert!(admitted);
        assert_eq!(collector.solve(&world.types).unwrap().as_slice(), [number]);
        assert!(
            collector
                .solve_reporting(&world.types, true)
                .report
                .is_some()
        );
    }

    #[test]
    fn a_split_bound_is_not_reproducible() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let numbers = world.types.list(KType::NUMBER.raw());
        let outer = outer(
            &world,
            closed(&world, world.union(&[numbers, KType::STR.raw()])),
        );
        let declared = world.union(&[world.types.list(elt), KType::STR.raw()]);
        let (collector, admitted) = collect(&world, &[(declared, outer)]);
        assert!(admitted);
        assert!(
            collector
                .solve_reporting(&world.types, true)
                .report
                .is_some()
        );
    }

    /// `Number | Elt` tries `Number` first; at a binding of `Outer` under `Number` it admits there.
    #[test]
    fn a_false_verdict_over_a_variable_is_not_reproducible() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let outer = outer(&world, KType::ANY);
        let declared = world.union(&[KType::NUMBER.raw(), elt]);
        let (collector, admitted) = collect(&world, &[(declared, outer)]);
        assert!(admitted);
        assert_eq!(collector.solve(&world.types).unwrap().as_slice(), [outer]);
        assert!(
            collector
                .solve_reporting(&world.types, true)
                .report
                .is_some()
        );
    }

    /// A solve of `declared` over `carried` under `bounds`, and whether a run reproduces it.
    fn solve_over(
        world: &World<'_>,
        bounds: &[KType],
        declared: Handle,
        carried: Handle,
    ) -> (Vec<Handle>, bool) {
        let mut collector = Collector::<Handle>::new(&world.types, world.region, bounds);
        admits(
            &world.types,
            world.region,
            declared,
            carried,
            Variance::Co,
            &mut collector,
        )
        .expect("admitted");
        let reported = collector.solve_reporting(&world.types, true);
        let solution = reported.solution.expect("solved");
        (solution.to_vec(), reported.report.is_none())
    }

    /// `(LIST OF Elt) | Item` over `(LIST OF Number) | Outer` solves `Item` to `Outer`; at
    /// `Outer = Never` the run's union is `LIST OF Number`, and `Item` takes its bound.
    #[test]
    fn a_member_a_binding_may_absorb_is_not_reproducible() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let item = world.types.quantified(1, KType::STR).raw();
        let declared = world.union(&[world.types.list(elt), item]);
        let numbers = world.types.list(KType::NUMBER.raw());
        let bounds = [KType::ANY, KType::STR];
        let outer = outer(&world, KType::STR);
        let (statics, reproducible) =
            solve_over(&world, &bounds, declared, world.union(&[numbers, outer]));
        assert_eq!(statics, [KType::NUMBER.raw(), outer]);
        let (run, _) = solve_over(&world, &bounds, declared, numbers);
        assert_eq!(run, [KType::NUMBER.raw(), KType::STR.raw()]);
        assert!(!reproducible);
    }

    /// `Number | Elt` over an `Outer` under `Number` admits through `Number`, leaving `Elt` at its
    /// bound; at `Outer = Never` the run reaches `Elt` too.
    #[test]
    fn a_member_chosen_for_a_variable_is_not_reproducible() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let declared = world.union(&[KType::NUMBER.raw(), elt]);
        let bounds = [KType::ANY];
        let (statics, reproducible) =
            solve_over(&world, &bounds, declared, outer(&world, KType::NUMBER));
        assert_eq!(statics, [KType::ANY.raw()]);
        let (run, _) = solve_over(&world, &bounds, declared, Handle::NEVER);
        assert_eq!(run, [Handle::NEVER]);
        assert!(!reproducible);
    }

    /// A member holding a variable alone in the carried union routes the same at every binding.
    #[test]
    fn a_lone_member_holding_a_variable_is_reproducible() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let item = world.types.quantified(1, KType::STR).raw();
        let declared = world.union(&[world.types.list(elt), item]);
        let list_of_outer = world.types.list(outer(&world, KType::ANY));
        let (_, reproducible) =
            solve_over(&world, &[KType::ANY, KType::STR], declared, list_of_outer);
        assert!(reproducible);
    }

    /// One contravariant contribution `Outer` meets the bound `Any` at `Outer`, which lies under
    /// `Any` at every binding: the meet is that operand, so the solve is reproducible.
    #[test]
    fn a_single_contravariant_contribution_over_a_variable_is_reproducible() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let outer = outer(&world, KType::ANY);
        let (collector, admitted) = collect(
            &world,
            &[(
                world.function("x", elt, KType::NULL.raw()),
                world.function("x", outer, KType::NULL.raw()),
            )],
        );
        assert!(admitted);
        let reported = collector.solve_reporting(&world.types, true);
        assert_eq!(reported.solution.unwrap().as_slice(), [outer]);
        assert!(reported.report.is_none());
    }

    /// `Outer`, unbounded, met with `Number` under the bound `Any` is a meet over a name: its
    /// operands are the bound, then `Number` and `Outer` in handle order.
    #[test]
    fn a_meet_over_a_variable_reports_its_operands() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let outer = outer(&world, KType::ANY);
        let takes = |param| world.function("x", param, KType::NULL.raw());
        let (collector, admitted) = collect(
            &world,
            &[
                (takes(elt), takes(outer)),
                (takes(elt), takes(KType::NUMBER.raw())),
            ],
        );
        assert!(admitted);
        let report = collector
            .solve_reporting(&world.types, true)
            .report
            .expect("a meet over a name is reported");
        assert!(report.reasons.is_empty() && report.conditions.is_empty());
        let [meet] = report.meets else {
            panic!("one meet: {report:?}")
        };
        let mut ceilings = [KType::NUMBER.raw(), outer];
        ceilings.sort_unstable();
        assert_eq!(meet.variable, 0);
        assert_eq!(meet.operands, [KType::ANY.raw(), ceilings[0], ceilings[1]]);
    }

    /// `Str` must fit `Outer` under `Number`: `Str` lies outside `Number`, so no binding of `Outer`
    /// fits it, and the solve fails reproducibly.
    #[test]
    fn a_check_its_ends_refute_is_a_reproducible_failure() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let outer = outer(&world, KType::NUMBER);
        let takes = |param| world.function("x", param, KType::NULL.raw());
        let (collector, admitted) = collect(
            &world,
            &[(takes(elt), takes(outer)), (elt, KType::STR.raw())],
        );
        assert!(admitted);
        let reported = collector.solve_reporting(&world.types, true);
        assert!(reported.solution.is_err());
        assert!(reported.report.is_none());
    }

    /// `ONLY x :Elt` under `#{Elt: Number}` over `Outer`: `Outer` must fit `Number`, and where it
    /// does `Elt` is `Outer`.
    #[test]
    fn a_check_over_a_variable_is_a_condition() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::NUMBER).raw();
        let outer = outer(&world, KType::ANY);
        let mut collector = Collector::<Handle>::new(&world.types, world.region, &[KType::NUMBER]);
        admits(
            &world.types,
            world.region,
            elt,
            outer,
            Variance::Co,
            &mut collector,
        )
        .expect("admitted");
        let reported = collector.solve_reporting(&world.types, true);
        assert!(reported.solution.is_err());
        let report = reported.report.expect("a condition is reported");
        assert!(report.reasons.is_empty() && report.meets.is_empty());
        assert_eq!(
            report.conditions,
            [Condition {
                a: outer,
                b: KType::NUMBER.raw()
            }]
        );
        let conditional = report.conditional.expect("a conditional solution");
        assert_eq!(conditional.types, [outer]);
    }

    #[test]
    fn a_failure_over_a_variable_is_not_reproducible() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let (mut collector, _) = collect(&world, &[]);
        collector.pin(&world.types, 0, KType::ANY, KType::NUMBER.raw());
        let admitted = admits(
            &world.types,
            world.region,
            elt,
            outer(&world, KType::ANY),
            Variance::Co,
            &mut collector,
        );
        assert!(
            admitted.is_err(),
            "a pin refuses what does not lie under it"
        );
        let report = collector.solve_reporting(&world.types, false).report;
        assert!(report.is_some_and(|report| report.reasons.contains(Reasons::FAILED_FIT)));
    }

    /// `:{v :Elt, n :Number} | (LIST OF Elt)` over `:{v :Str, n :Outer}` drops the list, whose
    /// greatest instance the carried record does not fit; a binding of `Outer` may change that, so
    /// the drop is a member choice.
    #[test]
    fn a_member_dropped_over_a_variable_is_chosen() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let field = |name: &str| BinderSymbol::declared(name, &world.symbols).expect("a field");
        let record = |v: Handle, n: Handle| {
            world
                .types
                .record(world.region, &[(field("v"), v), (field("n"), n)])
        };
        let declared = world.union(&[record(elt, KType::NUMBER.raw()), world.types.list(elt)]);
        let carried = record(KType::STR.raw(), outer(&world, KType::ANY));
        let (collector, admitted) = collect(&world, &[(declared, carried)]);
        let report = collector.solve_reporting(&world.types, admitted).report;
        assert!(report.is_some_and(|report| report.reasons.contains(Reasons::CHOSE_MEMBER)));
    }

    #[test]
    fn a_concrete_failure_is_reproducible() {
        let bump = Bump::new();
        let world = World::new(&bump);
        let elt = world.types.quantified(0, KType::ANY).raw();
        let (collector, admitted) = collect(
            &world,
            &[
                (elt, outer(&world, KType::ANY)),
                (KType::STR.raw(), KType::NUMBER.raw()),
            ],
        );
        assert!(!admitted);
        assert!(
            collector
                .solve_reporting(&world.types, false)
                .report
                .is_none()
        );
    }
}
