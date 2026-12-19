//! The folds' read of a body's shared frontiers: what it hands on is what each frontier holds laid
//! flat.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;

use crate::memory::{Bump, BumpVec};
use crate::scope::tests::with_shapes;
use crate::scope::{Address, Cut, Frontier, Noted, Segment, Slot, UnitIndex, Unknown};

use super::super::folds::each_reached;

/// Callables nested in callables, a block and a module body, so frontiers span chains of
/// several depths.
const SOURCE: &str = "LET f = (FN :{x :Number, n :Number} -> :(FN :{y :Number} -> Number) = #(\n  \
                      LET g = (FN :{y :Number} -> Number = #(1 < (y) <= 3))\n  \
                      MODULE m = ((LET h = (FN :{z :Number} -> Number = #(z))))\n  g\n))\n\
                      LET k = (FN :{w :Number} -> Number = #(w))\n\
                      LET z = 2\n1 < (z) <= 3";

/// One frontier to lay: indices of its own unknowns, of the earlier frontiers it reads beside the
/// segment each is cut at, and of the unit it is the frontier of. Each index is taken modulo what
/// the shape table holds.
type Node = (Vec<u16>, Vec<(u16, u16)>, u16, u16);

fn nodes() -> impl Strategy<Value = Vec<Node>> {
    let node = (
        prop::collection::vec(any::<u16>(), 0..5),
        prop::collection::vec((any::<u16>(), any::<u16>()), 0..4),
        any::<u16>(),
        any::<u16>(),
    );
    prop::collection::vec(node, 1..16)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: crate::tests::case_share(1, 1), ..ProptestConfig::default() })]

    /// Over frontiers each reading earlier ones at arbitrary cuts, each body is handed the unknowns
    /// its units' frontiers hold laid flat, each beside units that hold it: one, or where several
    /// do, two at least.
    #[test]
    fn a_body_is_handed_what_its_units_frontiers_hold_laid_flat(nodes in nodes()) {
        with_shapes(SOURCE, |shapes, _, _, _| {
            let scratch = Bump::new();
            let bodies = shapes.bodies();
            let unknowns: Vec<Unknown> = (bodies.iter())
                .flat_map(|body| {
                    (0..body.slots()).map(|slot| Unknown {
                        segment: body.segment(),
                        at: Address::Slot(Slot(slot as u32)),
                    })
                })
                .collect();
            let pick = |at: u16, of: usize| at as usize % of;
            let mut laid: Vec<(Segment, UnitIndex, Frontier<'_>)> = Vec::new();
            for (own, reads, body, unit) in &nodes {
                let mut staged = BumpVec::new_in(&scratch);
                staged.extend(own.iter().map(|at| Noted::named(unknowns[pick(*at, unknowns.len())])));
                let mut cuts = BumpVec::new_in(&scratch);
                if !laid.is_empty() {
                    cuts.extend(reads.iter().map(|(read, from)| Cut {
                        frontier: laid[pick(*read, laid.len())].2,
                        from: bodies[pick(*from, bodies.len())].segment(),
                    }));
                }
                let frontier = Frontier::laid(&scratch, &mut staged, &cuts);
                let body = bodies[pick(*body, bodies.len())];
                let unit = match pick(*unit, body.units().len() + 1) {
                    0 => UnitIndex::ENTRY,
                    run => UnitIndex::of_run(run - 1),
                };
                laid.push((body.segment(), unit, frontier));
            }
            let mut handed = BTreeMap::<(Segment, Unknown), BTreeSet<UnitIndex>>::new();
            each_reached(&laid, &scratch, |body, unit, unknown| {
                handed.entry((body, unknown)).or_default().insert(unit);
            });
            let mut holding = BTreeMap::<(Segment, Unknown), BTreeSet<UnitIndex>>::new();
            for (body, unit, frontier) in &laid {
                for unknown in frontier.unknowns() {
                    holding.entry((*body, unknown)).or_default().insert(*unit);
                }
            }
            prop_assert_eq!(handed.keys().collect::<Vec<_>>(), holding.keys().collect::<Vec<_>>());
            for (held, units) in &holding {
                let handed = &handed[held];
                prop_assert!(handed.is_subset(units), "{:?} is handed for a unit not holding it", held);
                prop_assert!(handed.len() >= units.len().min(2), "{:?} is handed for too few units", held);
            }
            Ok(())
        })?;
    }
}

/// The bytes [`each_reached`] lays over a chain of `length` units, each reading the one before and
/// one unknown of its own.
fn laid_over_a_chain(length: usize) -> usize {
    let (frontiers, scratch) = (Bump::new(), Bump::new());
    let mut chain: Vec<(Segment, UnitIndex, Frontier<'_>)> = Vec::new();
    for at in 0..length {
        let mut own = BumpVec::new_in(&frontiers);
        own.push(Noted::named(Unknown {
            segment: Segment(1),
            at: Address::Slot(Slot(at as u32)),
        }));
        let before = chain.last().map(|(_, _, frontier)| Cut {
            frontier: *frontier,
            from: Segment(1),
        });
        let frontier = Frontier::laid(&frontiers, &mut own, before.as_slice());
        chain.push((Segment(1), UnitIndex::of_run(at), frontier));
    }
    each_reached(&chain, &scratch, |_, _, _| {});
    scratch.allocated_bytes()
}

/// A chain of units is read in room linear in its length: no unit's unknowns are laid out beside
/// those of the units it reads.
#[test]
fn a_chain_of_units_is_read_in_linear_room() {
    let (short, long) = (laid_over_a_chain(1 << 9), laid_over_a_chain(1 << 12));
    assert!(
        long <= short * 12,
        "a chain eight times as long lays {long} bytes, not {short}"
    );
}
