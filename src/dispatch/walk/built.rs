//! The content trees the walk built ([`BuiltTrees`]): each expression's on the chain, each binder's
//! once per binding, and what tree application worked out over them.
//!
//! What must agree here: a binder whose tree is being read stands in `reading` until its read ends.
//! A tree shaped by more than the text — cut on a binder still being read, or falling back on a
//! closure not closed yet — is kept beside its [`Standing`], which the memo's miss it is worked out
//! in carries ([`Units`](super::Units)), so every memo a fallback reaches tells it. Whatever else a
//! tree reads is typed before it ([units](../../scope/README.md#units)).

use crate::memory::{BumpAllocator, BumpVec};
use crate::scope::{Binder, BinderAt, BodyShape, Identity, Segment, Slot, Tree};

use super::super::graph::trees::TreeMemos;
use super::super::memo::MemoName;
use super::{MemoKept, WalkMemo, Written};

/// A shape's address, which keys what the walk read off each shape.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct ShapeAddress(usize);

/// The address of the captures a body's tree is read under, which is no shape's.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct CapturesAddress(usize);

/// An expression's tree on the chain: its shape's address, where it is written, and the binder
/// holding it whole, which a part is of itself once the walk holds it in place.
pub(super) type TreeKey = (ShapeAddress, Written, Option<BinderAt>);

/// A binder's tree: its shape's address, its slot and, read through a body's tree, the address of
/// that tree's captures.
pub(super) type BinderKey = (ShapeAddress, Slot, Option<CapturesAddress>);

/// How long what a memo keeps stands: for good; until a closure a fallback it holds waits on
/// closes; while each binder read whose cycle cut it is running; or not at all.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Standing<'p> {
    /// Each closure not closed yet that a fallback it holds waits on.
    closures: &'p [Segment],
    /// Whether it was worked out from something kept that stood no longer.
    lapsed: bool,
    cut: Option<Cut>,
}

/// The outermost and the innermost binder read a tree is cut on, each by its serial. A read inside
/// another begins after it and ends before it, so every one between runs while the innermost does.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Cut {
    outermost: u32,
    innermost: u32,
}

impl<'p> Standing<'p> {
    /// What the text alone shaped.
    pub(super) const FOR_GOOD: Standing<'p> = Standing {
        closures: &[],
        lapsed: false,
        cut: None,
    };

    /// What was worked out from something kept that stands no longer: it never stands.
    pub(super) const LAPSED: Standing<'p> = Standing {
        lapsed: true,
        ..Standing::FOR_GOOD
    };

    /// How long what this shaped stands where it falls back on the closure `body` too, not closed
    /// yet.
    pub(super) fn until_closed(self, body: Segment, scratch: BumpAllocator<'p>) -> Self {
        if self.closures.contains(&body) {
            return self;
        }
        let mut closures = BumpVec::with_capacity_in(self.closures.len() + 1, scratch);
        closures.extend_from_slice(self.closures);
        closures.push(body);
        Standing {
            closures: closures.leak(),
            ..self
        }
    }

    /// The closures it stands until one of closes.
    pub(super) fn closures(self) -> &'p [Segment] {
        self.closures
    }

    /// How long what both shaped stands.
    pub(super) fn and(self, other: Standing<'p>, scratch: BumpAllocator<'p>) -> Self {
        let holds =
            |one: &[Segment], other: &[Segment]| other.iter().all(|each| one.contains(each));
        let closures = match (self.closures, other.closures) {
            (mine, theirs) if holds(mine, theirs) => mine,
            (mine, theirs) if holds(theirs, mine) => theirs,
            (mine, theirs) => {
                let mut both = BumpVec::with_capacity_in(mine.len() + theirs.len(), scratch);
                both.extend_from_slice(mine);
                both.extend(theirs.iter().filter(|each| !mine.contains(each)));
                both.leak()
            }
        };
        Standing {
            closures,
            lapsed: self.lapsed || other.lapsed,
            cut: match (self.cut, other.cut) {
                (Some(one), Some(other)) => Some(Cut {
                    outermost: one.outermost.min(other.outermost),
                    innermost: one.innermost.max(other.innermost),
                }),
                (one, other) => one.or(other),
            },
        }
    }

    /// How long the tree `ended` read stands outside that read. A cut on the binder itself reads
    /// alike wherever it is read from, and what else it is cut on runs while the read around does.
    pub(super) fn outside(self, ended: Ended) -> Self {
        Standing {
            cut: (self.cut)
                .filter(|cut| cut.outermost != ended.serial)
                .map(|cut| Cut {
                    innermost: cut.innermost.min(ended.around),
                    ..cut
                }),
            ..self
        }
    }
}

/// A binder read that ended, by serial, and the one running around it.
pub(super) struct Ended {
    serial: u32,
    around: u32,
}

/// A binder whose tree is being read: which, and its read's serial.
type Reading = ((ShapeAddress, Slot), u32);

/// The content trees the walk built, and which binders' it is building.
pub(super) struct BuiltTrees<'p, 'o> {
    trees: WalkMemo<'p, 'o, TreeKey, Tree<'o>>,
    binders: WalkMemo<'p, 'o, BinderKey, Tree<'o>>,
    /// Each binder whose tree is being read: a binder read through itself reads as a leaf.
    reading: BumpVec<'p, Reading>,
    /// How many binder reads have begun.
    begun: u32,
    /// What tree application worked out: a chain of views reads each once.
    applied: TreeMemos<'p, 'o, MemoKept<'p, 'o>>,
    /// Each binder a leaf of an open tree reads in the run being typed, by the tree's identity.
    leaf_binders: WalkMemo<'p, 'o, Identity, &'p [Binder]>,
}

impl ShapeAddress {
    /// `shape`'s address.
    pub(super) fn of(shape: &BodyShape<'_>) -> Self {
        ShapeAddress(std::ptr::from_ref(shape).addr())
    }
}

impl CapturesAddress {
    /// The address of `captures`.
    pub(super) fn of(captures: &[(u32, Tree<'_>)]) -> Self {
        CapturesAddress(captures.as_ptr().addr())
    }
}

impl<'p, 'o> BuiltTrees<'p, 'o> {
    pub(super) fn new(scratch: BumpAllocator<'p>) -> Self {
        BuiltTrees {
            trees: WalkMemo::named(scratch, MemoName::Trees),
            binders: WalkMemo::named(scratch, MemoName::Binders),
            reading: BumpVec::new_in(scratch),
            begun: 0,
            applied: TreeMemos::named(scratch),
            leaf_binders: WalkMemo::named(scratch, MemoName::LeafBinders),
        }
    }

    pub(super) fn trees(&self) -> &WalkMemo<'p, 'o, TreeKey, Tree<'o>> {
        &self.trees
    }

    pub(super) fn binders(&self) -> &WalkMemo<'p, 'o, BinderKey, Tree<'o>> {
        &self.binders
    }

    pub(super) fn applied(&self) -> &TreeMemos<'p, 'o, MemoKept<'p, 'o>> {
        &self.applied
    }

    pub(super) fn leaf_binders(&self) -> &WalkMemo<'p, 'o, Identity, &'p [Binder]> {
        &self.leaf_binders
    }

    /// Whether what is kept beside `standing` still stands, each closure it waits on aside: the
    /// store says which have closed.
    pub(super) fn stands(&self, standing: Standing<'_>) -> bool {
        !standing.lapsed
            && (standing.cut)
                .is_none_or(|cut| (self.reading.iter()).any(|(_, serial)| *serial == cut.innermost))
    }

    /// Begin reading the tree of the binder at `slot` of the shape at `address`; or, where it is
    /// being read already, how long what its cycle cuts stands.
    pub(super) fn begin(&mut self, address: ShapeAddress, slot: Slot) -> Result<(), Standing<'p>> {
        let key = (address, slot);
        if let Some((_, serial)) = self.reading.iter().find(|(reading, _)| *reading == key) {
            let cut = Some(Cut {
                outermost: *serial,
                innermost: *serial,
            });
            return Err(Standing {
                cut,
                ..Standing::FOR_GOOD
            });
        }
        self.begun += 1;
        self.reading.push((key, self.begun));
        Ok(())
    }

    /// End the read begun last.
    pub(super) fn end(&mut self) -> Ended {
        let (_, serial) = self.reading.pop().expect("a binder is being read");
        Ended {
            serial,
            around: self.reading.last().map_or(0, |(_, serial)| *serial),
        }
    }
}

#[cfg(test)]
mod tests;
