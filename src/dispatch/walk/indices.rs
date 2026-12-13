//! The walk's index spaces, each a type of its own so one passed where another is wanted does not
//! compile:
//!
//! - [`ChainLevel`]: a position on the walk's chain of shapes ([`LevelStack`]), outermost
//!   [`ChainLevel::ROOT`]. Not a lexical level ([`LexicalLevel`](crate::scope::LexicalLevel)),
//!   which numbers the lexical chain of bodies a type node's variable is declared along.
//! - [`ShapeAddress`]: a shape's pointer, which keys the pass's memos of what it read off a shape.
//! - [`CapturesAddress`]: the address of the captures a body's tree is read under.
//! - [`RanUnit`]: a unit the walk ran, by index into its [`Units`], which every fact the walk
//!   holds is tagged with; [`ReadUnit`]: a unit whose record it only read ([`ReadUnits`]); and
//!   [`Tag`], either, which only a search that gathers both kinds holds.
//!
//! None converts to another, and no field is readable outside this file: what the walk needs of
//! an index is a method here.

use std::ops::{Index, IndexMut};

use crate::memory::BumpVec;
use crate::scope::{BodyShape, Frontier, Tree, UnitId};

use super::{Level, UnitState};

/// A position on the walk's chain of shapes, outermost [`ROOT`](Self::ROOT): what indexes
/// [`LevelStack`]. Not a lexical level, which numbers the lexical chain, nor a shape's address.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(super) struct ChainLevel(usize);

impl ChainLevel {
    /// The chain's first shape: the program, or a composed code.
    pub(super) const ROOT: ChainLevel = ChainLevel(0);

    /// The level `hops` shapes out from this one; `None` past the root.
    pub(super) fn outward(self, hops: u32) -> Option<ChainLevel> {
        self.0.checked_sub(hops as usize).map(ChainLevel)
    }

    /// The level just outside this one; `None` at the root.
    pub(super) fn outer(self) -> Option<ChainLevel> {
        self.outward(1)
    }

    /// The level just inside this one.
    pub(super) fn inner(self) -> ChainLevel {
        ChainLevel(self.0 + 1)
    }

    /// This level and each one outside it, innermost first.
    pub(super) fn down_to_root(self) -> impl Iterator<Item = ChainLevel> {
        self.down_to(ChainLevel::ROOT)
    }

    /// This level and each one outside it down to `first`, innermost first.
    pub(super) fn down_to(self, first: ChainLevel) -> impl Iterator<Item = ChainLevel> {
        (first.0..=self.0).rev().map(ChainLevel)
    }

    /// This level and each one inside it up to `last`, outermost first.
    pub(super) fn up_to(self, last: ChainLevel) -> impl Iterator<Item = ChainLevel> {
        (self.0..=last.0).map(ChainLevel)
    }
}

/// A shape's address, which keys the pass's tables of what it read off each shape.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct ShapeAddress(usize);

impl ShapeAddress {
    /// `shape`'s address.
    pub(super) fn of(shape: &BodyShape<'_>) -> Self {
        ShapeAddress(std::ptr::from_ref(shape).addr())
    }
}

/// The address of the captures a body's tree is read under: keys `Pass::binders` beside a shape's
/// address, and is no shape's.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct CapturesAddress(usize);

impl CapturesAddress {
    /// The address of `captures`.
    pub(super) fn of(captures: &[(u32, Tree<'_>)]) -> Self {
        CapturesAddress(captures.as_ptr().addr())
    }
}

/// The walk's chain of shapes, innermost last, indexed by [`ChainLevel`] alone.
pub(super) struct LevelStack<'p, 'o, 'graph>(BumpVec<'p, Level<'p, 'o, 'graph>>);

impl<'p, 'o, 'graph> LevelStack<'p, 'o, 'graph> {
    pub(super) fn new(levels: BumpVec<'p, Level<'p, 'o, 'graph>>) -> Self {
        LevelStack(levels)
    }

    pub(super) fn push(&mut self, level: Level<'p, 'o, 'graph>) {
        self.0.push(level);
    }

    pub(super) fn pop(&mut self) -> Option<Level<'p, 'o, 'graph>> {
        self.0.pop()
    }

    pub(super) fn last(&self) -> Option<&Level<'p, 'o, 'graph>> {
        self.0.last()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Each level's shape and facts, outermost first.
    pub(super) fn iter(&self) -> std::slice::Iter<'_, Level<'p, 'o, 'graph>> {
        self.0.iter()
    }

    /// Drop every level from `depth` in.
    pub(super) fn truncate(&mut self, depth: ChainLevel) {
        self.0.truncate(depth.0);
    }

    /// The innermost level. The chain must hold one.
    pub(super) fn innermost(&self) -> ChainLevel {
        ChainLevel(self.0.len() - 1)
    }

    /// The level the next shape pushed takes.
    pub(super) fn depth(&self) -> ChainLevel {
        ChainLevel(self.0.len())
    }

    /// Each level beside its facts, outermost first.
    pub(super) fn levels(
        &self,
    ) -> impl DoubleEndedIterator<Item = (ChainLevel, &Level<'p, 'o, 'graph>)> {
        self.0
            .iter()
            .enumerate()
            .map(|(at, level)| (ChainLevel(at), level))
    }

    /// The innermost level whose facts pass `test`.
    pub(super) fn position_from_innermost(
        &self,
        test: impl FnMut(&Level<'p, 'o, 'graph>) -> bool,
    ) -> Option<ChainLevel> {
        self.0.iter().rposition(test).map(ChainLevel)
    }

    /// The levels from the root to `level`, both included.
    pub(super) fn up_to(&self, level: ChainLevel) -> &[Level<'p, 'o, 'graph>] {
        &self.0[..=level.0]
    }

    /// Take every level inside `level` off the chain, outermost first, to [`extend`](Self::extend)
    /// it with again.
    pub(super) fn split_off_above(
        &mut self,
        level: ChainLevel,
    ) -> BumpVec<'p, Level<'p, 'o, 'graph>> {
        self.0.split_off(level.0 + 1)
    }

    pub(super) fn extend(&mut self, levels: BumpVec<'p, Level<'p, 'o, 'graph>>) {
        self.0.extend(levels);
    }
}

impl<'p, 'o, 'graph> Index<ChainLevel> for LevelStack<'p, 'o, 'graph> {
    type Output = Level<'p, 'o, 'graph>;

    fn index(&self, level: ChainLevel) -> &Self::Output {
        &self.0[level.0]
    }
}

impl IndexMut<ChainLevel> for LevelStack<'_, '_, '_> {
    fn index_mut(&mut self, level: ChainLevel) -> &mut Self::Output {
        &mut self.0[level.0]
    }
}

/// A unit the walk ran, by index into [`Units`]: the one a fact the walk holds was computed in,
/// which a read of the fact gathers the frontier of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct RanUnit(u32);

/// A unit whose record the walk only read, by index into [`ReadUnits`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct ReadUnit(u32);

/// A unit a search gathered: one the walk ran, or one whose record it only read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Tag {
    Ran(RanUnit),
    Read(ReadUnit),
}

impl From<RanUnit> for Tag {
    fn from(unit: RanUnit) -> Self {
        Tag::Ran(unit)
    }
}

/// The units the walk ran, and every closing, indexed by [`RanUnit`] alone.
pub(super) struct Units<'p, 'o>(BumpVec<'p, UnitState<'p, 'o>>);

impl<'p, 'o> Units<'p, 'o> {
    pub(super) fn new(units: BumpVec<'p, UnitState<'p, 'o>>) -> Self {
        Units(units)
    }

    /// Add `state`, handing back the unit it is.
    pub(super) fn push(&mut self, state: UnitState<'p, 'o>) -> RanUnit {
        let unit = RanUnit(u32::try_from(self.0.len()).expect("a walk runs fewer than 2^32 units"));
        self.0.push(state);
        unit
    }
}

impl<'p, 'o> Index<RanUnit> for Units<'p, 'o> {
    type Output = UnitState<'p, 'o>;

    fn index(&self, unit: RanUnit) -> &Self::Output {
        &self.0[unit.0 as usize]
    }
}

impl IndexMut<RanUnit> for Units<'_, '_> {
    fn index_mut(&mut self, unit: RanUnit) -> &mut Self::Output {
        &mut self.0[unit.0 as usize]
    }
}

/// The units whose records the walk read without running them, each beside its record's
/// frontier, indexed by [`ReadUnit`] alone.
pub(super) struct ReadUnits<'p, 'o>(BumpVec<'p, (UnitId, Frontier<'o>)>);

impl<'p, 'o> ReadUnits<'p, 'o> {
    pub(super) fn new(units: BumpVec<'p, (UnitId, Frontier<'o>)>) -> Self {
        ReadUnits(units)
    }

    /// Add `unit`, read at `frontier`, handing back the read unit it is.
    pub(super) fn push(&mut self, unit: UnitId, frontier: Frontier<'o>) -> ReadUnit {
        let read =
            ReadUnit(u32::try_from(self.0.len()).expect("a walk reads fewer than 2^32 units"));
        self.0.push((unit, frontier));
        read
    }
}

impl<'o> Index<ReadUnit> for ReadUnits<'_, 'o> {
    type Output = (UnitId, Frontier<'o>);

    fn index(&self, unit: ReadUnit) -> &Self::Output {
        &self.0[unit.0 as usize]
    }
}
