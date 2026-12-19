//! What a shape's tables count ([`Tables`]), written through their own doors.

use super::super::units::Units;
use super::*;
use crate::dispatch::tests::statics::loaded;
use crate::memory::Bump;
use crate::scope::{Keyed, UnitId, UnitIndex};

/// A minting site typed twice is one site, and one closed view where its last typing found it one.
/// No program is known to type one twice in a unit.
#[test]
fn a_minting_site_typed_twice_counts_once_as_its_last_typing_found_it() {
    let source = "LET one = 1\nLET two = 2\n";
    loaded(source, |program| {
        let (shape, scratch) = (program.shape(), Bump::new());
        let mut units = Units::new(&scratch);
        let unit = units.open(UnitId {
            segment: shape.segment(),
            unit: UnitIndex::ENTRY,
        });
        let [first, second] = [0, 1].map(|at| shape.site_of_node(&shape.body()[at]));
        let mut tables = Tables::new(shape, &scratch);
        // Each typing of either site, beside how many sites then mint at run and how many are
        // views over a closed tree.
        let typings = [
            (first, true, (0, 1)),
            (first, true, (0, 1)),
            (second, true, (0, 2)),
            (second, false, (1, 1)),
            (second, false, (1, 1)),
        ];
        let mut wrote = BumpVec::new_in(&scratch);
        for (site, closed, (mints, views)) in typings {
            wrote.push(tables.record_minting(site, closed, unit));
            wrote.sort_unstable();
            wrote.dedup();
            let ours = |held| held == unit;
            let laid = tables.laid(&wrote, ours, Keyed::EMPTY, &scratch, &scratch);
            assert_eq!((tables.own_mints(), laid.closed), (mints, views));
            assert_eq!(laid.minting.len() as u32, mints + views);
        }
    });
}
