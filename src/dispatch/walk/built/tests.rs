//! How long a kept tree stands ([`Standing`]), over [`BuiltTrees`] alone: which programs meet which
//! fallback is `dispatch::tests`' to say.

use super::*;
use crate::memory::Bump;

const ONE: ShapeAddress = ShapeAddress(1);

/// Run `test` over tables holding nothing.
fn over(test: impl for<'p> FnOnce(&mut BuiltTrees<'p, '_>, BumpAllocator<'p>)) {
    let bump = Bump::new();
    test(&mut BuiltTrees::new(&bump), &bump);
}

/// What a read of the binder at `slot`, already running, cuts.
fn cut<'p>(built: &mut BuiltTrees<'p, '_>, slot: u32) -> Standing<'p> {
    (built.begin(ONE, Slot(slot))).expect_err("the binder is being read")
}

fn begin(built: &mut BuiltTrees<'_, '_>, slot: u32) {
    assert!(built.begin(ONE, Slot(slot)).is_ok());
}

#[test]
fn a_tree_a_cycle_cuts_stands_while_every_read_it_is_cut_on_runs() {
    over(|built, scratch| {
        begin(built, 1);
        begin(built, 2);
        let both = cut(built, 1).and(cut(built, 2), scratch);
        let outer = cut(built, 1);
        assert!(built.stands(both) && built.stands(outer));
        // The inner read ends: what is cut on it no longer stands, what is cut on the outer does.
        let ended = built.end();
        assert!(!built.stands(both) && built.stands(outer));
        assert!(built.stands(both.outside(ended)));
        let ended = built.end();
        assert!(!built.stands(outer));
        assert!(outer.outside(ended) == Standing::FOR_GOOD);
        // Read again, the binder begins another read, which the old cut is not on.
        begin(built, 1);
        assert!(!built.stands(outer));
        built.end();
    });
}

#[test]
fn what_is_worked_out_from_something_lapsed_never_stands() {
    over(|built, scratch| {
        begin(built, 1);
        let shaped = cut(built, 1).and(Standing::LAPSED, scratch);
        assert!(!built.stands(shaped));
        let ended = built.end();
        assert!(!built.stands(shaped.outside(ended)));
    });
}

#[test]
fn what_waits_on_closures_waits_on_each_once() {
    over(|built, scratch| {
        let [one, other] = [1, 2].map(|at| Standing::FOR_GOOD.until_closed(Segment(at), scratch));
        assert!(built.stands(one));
        // A tree over both waits on each, once.
        let both = one.and(other, scratch);
        assert_eq!(both.closures(), [Segment(1), Segment(2)]);
        assert_eq!(both.and(one, scratch).closures(), both.closures());
        assert!(one.until_closed(Segment(2), scratch) == both);
        assert!(both.until_closed(Segment(1), scratch) == both);
        assert_eq!(other.and(both, scratch).closures(), both.closures());
        assert!(Standing::FOR_GOOD.and(Standing::FOR_GOOD, scratch) == Standing::FOR_GOOD);
    });
}
