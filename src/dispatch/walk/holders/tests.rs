//! Each write to what a search for a class reads is followed by a fresh search ([`Holders`]), made
//! through its own door: no program is known whose search two of them would leave stale.

use super::super::units::{MemoKept, OnChain, Units};
use super::*;
use crate::memory::Bump;
use crate::scope::{Address, Giver, Keyed, TextContent, Typed, UnitId, UnitIndex};
use crate::values::ContentDigest;

const BODY: Segment = Segment(1);
const CLASS: PathClass = PathClass([1, 2]);

/// A chain holding every shape.
struct Everywhere;

impl OnChain for Everywhere {
    fn holds(&self, _: Segment) -> bool {
        true
    }

    fn meet(&self, segment: Segment) -> Segment {
        segment
    }
}

/// A unit, and a miss that gathered nothing.
fn kept<'p>(scratch: &'p Bump) -> (RanUnit, MemoKept<'p, 'p>) {
    let mut units = Units::new(scratch);
    let unit = units.open(UnitId {
        segment: BODY,
        unit: UnitIndex::ENTRY,
    });
    units.open_miss();
    (unit, units.close_miss(scratch, &Everywhere))
}

/// A record holding `typed` alone.
fn record<'a>(typed: &'a [(Segment, Typed<'a>)]) -> UnitFacts<'a> {
    UnitFacts {
        typed: Keyed::from_sorted(typed),
        born: Keyed::EMPTY,
        paths: Keyed::EMPTY,
        named_variables: &[],
        seeds: Keyed::EMPTY,
        posed: &[],
        questions: Keyed::EMPTY,
    }
}

/// The answer kept for `BODY`'s search, where it still stands.
fn answer(holders: &Holders<'_, '_>) -> Option<bool> {
    let key = holders.reach(BODY, CLASS);
    holders.reached().hit(&key).map(|(found, _)| found)
}

#[test]
fn a_reach_is_searched_again_after_each_write_to_what_it_reads() {
    let tree = Tree::Digest(ContentDigest::NONE, None);
    let given = [(
        Address::Slot(Slot(0)),
        Giver::Text(TextContent::Module(tree)),
    )];
    let typed = [(
        BODY,
        Typed {
            givers: Keyed::from_sorted(&given),
            ..Typed::EMPTY
        },
    )];
    let giving = record(&typed);
    let scratch = Bump::new();
    let (unit, kept) = kept(&scratch);
    let mut holders = Holders::new(&scratch);
    for write in 0..3 {
        let key = holders.reach(BODY, CLASS);
        holders.reached().file_alone(key, false, kept);
        assert_eq!(answer(&holders), Some(false), "a kept answer stands");
        match write {
            0 => holders.hold((BODY, Holder::Slot(Slot(0))), tree, &[], unit),
            1 => (holders.retyped_members()).file_alone(tree.identity(), &[], kept),
            _ => holders.recorded(&giving),
        }
        assert_eq!(answer(&holders), None, "write {write} is searched past");
    }
    // A record giving no content tree is nothing a search reads.
    let key = holders.reach(BODY, CLASS);
    holders.reached().file_alone(key, true, kept);
    holders.recorded(&record(&[(BODY, Typed::EMPTY)]));
    assert_eq!(answer(&holders), Some(true));
}
