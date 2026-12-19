//! The walk's chain of shapes ([`LevelStack`]), and the facts the walk fixed of each shape on it, each
//! beside the unit that fixed it ([`Tables`]), with the doors they are read and written through.
//!
//! A **read door** gathers the unit it read a fact of ([`Gathers`]), so a rule cannot take a fact
//! without what it waits on. The few reads that gather nothing are each a door named for it, with
//! its reason; the compiler holds that there is no other, since no table is named outside this
//! file. A **write door** is reached through [`Level::write`] alone, which hands back where it wrote
//! ([`Wrote`]), to log for the unit's record to lay ([`Tables::laid`]).
//!
//! A level also holds the memos that stand while it does, and what its shape gives the class of the
//! frame body it runs in: a block's and a module body's are [folded](Level::fold) into the shape
//! enclosing them. [`ChainLevel`] is a position on the chain, outermost [`ChainLevel::ROOT`]: not a
//! lexical level ([`LexicalLevel`](crate::scope::LexicalLevel)), which numbers the lexical chain of
//! bodies a type node's variable is declared along.

use std::ops::{Index, IndexMut};

use crate::memory::{
    BumpAllocator, BumpBackedMap, BumpBackedSet, BumpVec, Lays, bump_set, bump_table, collect,
};
use crate::scope::{
    Address, Arms, BodyShape, CandidateList, Contribution, Giver, InstanceRead, Keyed, Narrowing,
    Pick, Points, Restamp, Route, Segment, Selection, ShapeError, Site, Slot, StaticRegistered,
    StaticType, Traced, Tree, Typed, UseStatics,
};
use crate::type_lattice::Interval;
use crate::values::unknown;

use super::super::memo::MemoName;
use super::{Bound, PathTable, RanUnit, WalkMemo};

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

/// One shape on the chain: the facts the walk has fixed of it so far, beside its memos and what it
/// gives its frame body's class.
pub(super) struct Level<'p, 'o, 'graph> {
    shape: &'graph BodyShape<'graph>,
    /// Whether the shape roots a chain: the program or a quote's code.
    roots_chain: bool,
    /// The path table of the chain the shape sits on.
    paths: PathTable,
    /// What the walk fixed of the shape so far.
    tables: Tables<'p, 'o>,
    /// Each part the walk holds in place, marked before its tree is first read. Its place in the
    /// text gives it, so a read of it gathers nothing.
    held: BumpBackedSet<'p, Site>,
    /// Each part's peek, by site, made once.
    peeks: WalkMemo<'p, 'o, Site, Option<Interval>>,
    /// Whether each part is a value the frame body received, by site, read once: it reads only the
    /// chain's shapes and the builtins, which stay put while the level stands.
    received: WalkMemo<'p, 'o, Site, bool>,
    /// A `MODULE` body's builder captures' trees, resolved once a leaf on one of its binders is
    /// keyed on them.
    captures: WalkMemo<'p, 'o, (), &'o [(u32, Tree<'o>)]>,
    /// Whether a porous value leaves the shape: through its return, or an argument of a call it
    /// makes into a frame.
    exits: bool,
    /// A `MODULE` body's refusal, given where it is typed: the first type it was found composing
    /// that its `OVER` list does not name.
    unlisted: Option<ShapeError<'o>>,
    /// The minting sites of the blocks and module bodies the shape runs, folded in.
    folded: u32,
    /// Whether a block or module body the shape runs holds a minting site, a view over a closed
    /// tree included.
    minted_within: bool,
}

impl<'p, 'o, 'graph> Level<'p, 'o, 'graph> {
    /// A level for `shape`, of which the walk has fixed nothing.
    pub(super) fn new(
        shape: &'graph BodyShape<'graph>,
        roots_chain: bool,
        paths: PathTable,
        scratch: BumpAllocator<'p>,
    ) -> Self {
        Level {
            shape,
            roots_chain,
            paths,
            tables: Tables::new(shape, scratch),
            held: bump_set(scratch),
            peeks: WalkMemo::named(scratch, MemoName::Peeks),
            received: WalkMemo::named(scratch, MemoName::Received),
            captures: WalkMemo::named(scratch, MemoName::Captures),
            exits: false,
            unlisted: None,
            folded: 0,
            minted_within: false,
        }
    }

    pub(super) fn shape(&self) -> &'graph BodyShape<'graph> {
        self.shape
    }

    pub(super) fn roots_chain(&self) -> bool {
        self.roots_chain
    }

    pub(super) fn paths(&self) -> PathTable {
        self.paths
    }

    /// The shape's facts, to read.
    pub(super) fn tables(&self) -> &Tables<'p, 'o> {
        &self.tables
    }

    /// Mark the part at `site` held in place.
    pub(super) fn hold_in_place(&mut self, site: Site) {
        self.held.insert(site);
    }

    /// Whether the part at `site` is held in place.
    pub(super) fn holds_in_place(&self, site: Site) -> bool {
        self.held.contains(&site)
    }

    /// Write a fact of the shape through `door`: the shape's body, beside where it wrote, which the
    /// caller logs.
    pub(super) fn write(
        &mut self,
        door: impl FnOnce(&mut Tables<'p, 'o>) -> Wrote,
    ) -> (Segment, Wrote) {
        (self.shape.segment(), door(&mut self.tables))
    }

    pub(super) fn peeks(&self) -> &WalkMemo<'p, 'o, Site, Option<Interval>> {
        &self.peeks
    }

    pub(super) fn received(&self) -> &WalkMemo<'p, 'o, Site, bool> {
        &self.received
    }

    pub(super) fn captures(&self) -> &WalkMemo<'p, 'o, (), &'o [(u32, Tree<'o>)]> {
        &self.captures
    }

    /// Mark the shape with a porous exit: a porous value leaves it.
    pub(super) fn exit(&mut self) {
        self.exits = true;
    }

    /// Whether a porous value leaves the shape.
    pub(super) fn exits(&self) -> bool {
        self.exits
    }

    /// The sites this shape and the blocks and module bodies it runs mint at at run: every minting
    /// site but a view over a closed content tree.
    pub(super) fn run_mints(&self) -> u32 {
        self.tables.own_mints() + self.folded
    }

    /// Whether the shape, or a block or module body it runs, holds a minting site.
    pub(super) fn mints(&self) -> bool {
        self.minted_within || !self.tables.minting.is_empty()
    }

    /// Fold `inner`, a block or module body the shape runs, into it: its exits and its run's
    /// minting sites count toward the frame body enclosing it.
    pub(super) fn fold(&mut self, inner: &Level<'p, 'o, 'graph>) {
        self.exits |= inner.exits;
        self.folded += inner.run_mints();
        self.minted_within |= inner.mints();
    }

    /// Note `refusal`, a type the `MODULE` body reads that its `OVER` list does not name: the first
    /// stands.
    pub(super) fn unlist(&mut self, refusal: ShapeError<'o>) {
        self.unlisted.get_or_insert(refusal);
    }

    /// The refusal of the `MODULE` body, where it reads a type its `OVER` list does not name.
    pub(super) fn unlisted(&self) -> Option<ShapeError<'o>> {
        self.unlisted
    }
}

/// What reads a fact gathers: the unit that fixed it.
pub(super) trait Gathers {
    fn gather(&self, unit: RanUnit);
}

/// Where a unit wrote a fact into its owning body's [`Tables`]: a slot, a statement or a use of the
/// dense tables, a site or a level of the keyed ones, or an index into a list. A unit's record lays
/// what it wrote, never a scan of the whole body.
#[must_use]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Wrote {
    Declared(Slot),
    Registered(Slot),
    Binder(Slot),
    Statement(usize),
    Use(usize),
    Part(Site),
    Expression(Site),
    Selection(Site),
    Traced(Site),
    Settled(usize),
    Minting(Site),
    Instance(usize),
    Named(usize),
    Route(usize),
    Arms(usize),
    Retype(usize),
    Tree(usize),
    Picks(usize),
    Giver(Address),
}

/// The facts the walk fixed of one shape on its chain so far, each beside the unit that fixed it.
pub(super) struct Tables<'p, 'o> {
    /// The type half's facts: each type binder's declaration and each registration's entry, by
    /// slot, and each recorded type expression's type, by site.
    declared: BumpVec<'p, Option<(StaticType<'o>, RanUnit)>>,
    registered: BumpVec<'p, Option<(StaticRegistered<'o>, RanUnit)>>,
    expressions: BumpBackedMap<'p, Site, (StaticType<'o>, RanUnit)>,
    /// Each part's static type, by site: its latest where the walk typed it twice.
    parts: BumpBackedMap<'p, Site, (Interval, RanUnit)>,
    statements: BumpVec<'p, Option<(Interval, RanUnit)>>,
    binders: BumpVec<'p, (Bound<'o>, Option<RanUnit>)>,
    /// What the walk fixed about each keyworded use, by index into the shape's candidate lists.
    uses: BumpVec<'p, (UseStatics<'o>, Option<RanUnit>)>,
    /// Each keyworded use the walk selected a candidate at, by its node's site, beside the closed
    /// point each variable of the candidate's group solves to there, by group index.
    selections: BumpBackedMap<'p, Site, (Points<'o>, RanUnit)>,
    /// Each selected use of a callable body, by its node's site, beside what the site fixes of
    /// its callee's names.
    traced: BumpBackedMap<'p, Site, (Traced<'o>, RanUnit)>,
    /// Each `:!` whose operand's static upper end lies under its type, and each annotated binder's
    /// type part whose value's does.
    settled: BumpVec<'p, (Site, RanUnit)>,
    /// Each site where a quantified function is read, beside what the load fixed there.
    instances: BumpVec<'p, (Site, InstanceRead<'o>, RanUnit)>,
    /// Each call by name's contributions, by its argument part's site: per parameter in symbol
    /// order.
    named: BumpVec<'p, (Site, &'o [Contribution<'o>], RanUnit)>,
    /// Each tail call's route, by its node's site.
    routes: BumpVec<'p, (Site, Route<'o>, RanUnit)>,
    /// Each `MATCH`'s arms, by its node's site.
    arms: BumpVec<'p, (Site, Arms<'o>, RanUnit)>,
    /// Each retype to a closed declared type, by its settled site or member read's node site.
    retypes: BumpVec<'p, (Site, Restamp, RanUnit)>,
    /// Each of the shape's own minting sites, beside whether the view there is over a closed
    /// content tree, as its last typing found it, which mints nothing at run.
    minting: BumpBackedMap<'p, Site, (bool, RanUnit)>,
    /// Each `:|` ascription's site, beside its operand's content tree.
    trees: BumpVec<'p, (Site, &'o Tree<'o>, RanUnit)>,
    /// Each `:|` ascription's site, beside its view's picks.
    picks: BumpVec<'p, (Site, &'o [Pick<'o>], RanUnit)>,
    /// Who gives each module binder its content, by address — a slot or a part held in place —
    /// and a `MODULE` or `GROUP` body's closed built value ([`Typed::givers`]).
    givers: BumpBackedMap<'p, Address, (Giver<'o>, RanUnit)>,
}

impl<'p, 'o> Tables<'p, 'o> {
    /// The tables of `shape`, holding nothing yet.
    pub(super) fn new(shape: &BodyShape<'_>, scratch: BumpAllocator<'p>) -> Self {
        let (body, slots, lists) = (
            shape.body().len(),
            shape.slots(),
            shape.candidate_lists().len(),
        );
        let mut statements = BumpVec::with_capacity_in(body, scratch);
        statements.resize(body, None);
        let mut binders = BumpVec::with_capacity_in(slots, scratch);
        binders.resize(slots, (Bound::Type(unknown()), None));
        let mut declared = BumpVec::with_capacity_in(slots, scratch);
        declared.resize(slots, None);
        let mut registered = BumpVec::with_capacity_in(slots, scratch);
        registered.resize(slots, None);
        let mut uses = BumpVec::with_capacity_in(lists, scratch);
        uses.resize(lists, (UseStatics::UNFIXED, None));
        Tables {
            declared,
            registered,
            expressions: bump_table(scratch),
            parts: bump_table(scratch),
            statements,
            binders,
            uses,
            selections: bump_table(scratch),
            traced: bump_table(scratch),
            settled: BumpVec::new_in(scratch),
            instances: BumpVec::new_in(scratch),
            named: BumpVec::new_in(scratch),
            routes: BumpVec::new_in(scratch),
            arms: BumpVec::new_in(scratch),
            retypes: BumpVec::new_in(scratch),
            minting: bump_table(scratch),
            trees: BumpVec::new_in(scratch),
            picks: BumpVec::new_in(scratch),
            givers: bump_table(scratch),
        }
    }
}

/// The read doors: each gathers the unit that fixed what it returns.
impl<'o> Tables<'_, 'o> {
    /// The declaration of the type binder at `slot`.
    pub(super) fn declared(&self, slot: Slot, by: &impl Gathers) -> Option<StaticType<'o>> {
        read(self.declared[slot.index()], by)
    }

    /// The entry of the registration at `slot`.
    pub(super) fn registered(&self, slot: Slot, by: &impl Gathers) -> Option<StaticRegistered<'o>> {
        read(self.registered[slot.index()], by)
    }

    /// The type of the type expression at `site`.
    pub(super) fn expression(&self, site: Site, by: &impl Gathers) -> Option<StaticType<'o>> {
        read(self.expressions.get(&site).copied(), by)
    }

    /// The static type of the part at `site`, its latest where the walk typed it twice.
    pub(super) fn part(&self, site: Site, by: &impl Gathers) -> Option<Interval> {
        read(self.parts.get(&site).copied(), by)
    }

    /// The static type of the part held in place at `site`, where the walk holds one there.
    pub(super) fn held_part(&self, site: Site, by: &impl Gathers) -> Option<Interval> {
        self.holds_part(site).then(|| self.part(site, by)).flatten()
    }

    /// The static type of statement `index`.
    pub(super) fn statement(&self, index: usize, by: &impl Gathers) -> Option<Interval> {
        read(self.statements[index], by)
    }

    /// The static type of the binder at `slot`: `[Never, Any]` where no unit fixed one.
    pub(super) fn binder(&self, slot: Slot, by: &impl Gathers) -> Bound<'o> {
        let (bound, unit) = self.binders[slot.index()];
        if let Some(unit) = unit {
            by.gather(unit);
        }
        bound
    }

    /// What the walk fixed about the keyworded use at `index`.
    pub(super) fn use_at(&self, index: usize, by: &impl Gathers) -> UseStatics<'o> {
        let (fixed, unit) = self.uses[index];
        if let Some(unit) = unit {
            by.gather(unit);
        }
        fixed
    }

    /// The points the candidate selected at the use at `site` solves to, of index `index` where the
    /// shape lists its candidates. Where the walk selected none, the use's narrowing is the answer,
    /// so the unit that fixed it is gathered.
    pub(super) fn selection(
        &self,
        site: Site,
        index: Option<usize>,
        by: &impl Gathers,
    ) -> Option<Points<'o>> {
        let selected = read(self.selections.get(&site).copied(), by);
        if selected.is_none()
            && let Some(index) = index
        {
            self.use_at(index, by);
        }
        selected
    }

    /// Who gives the binder at `address` its content.
    pub(super) fn giver(&self, address: Address, by: &impl Gathers) -> Option<Giver<'o>> {
        read(self.givers.get(&address).copied(), by)
    }
}

/// The reads that gather nothing, each with why its reader needs none.
impl<'o> Tables<'_, 'o> {
    /// The static type of the binder at `slot`, for a reader whose note of the binder is the read:
    /// one deciding whether it is a module binder, which notes it where it is
    /// ([`Pass::note_module`](super::Pass::note_module)) and reads it again through
    /// [`binder`](Self::binder) where it is not; one reading a parameter for the paths through it,
    /// which name it already; and a quote's code settling its captures, whose entry waits on no
    /// read of their sources.
    pub(super) fn binder_ungathered(&self, slot: Slot) -> Bound<'o> {
        self.binders[slot.index()].0
    }

    /// The static type of the part at `site`, beside the unit that fixed it, for a reader that
    /// gathers that unit later: an inline body's entry, as it seeds the binders the part enters
    /// ([`Entering`](super::Entering)), and one deciding whether a part held in place is a module
    /// binder, as [`binder_ungathered`](Self::binder_ungathered) does.
    pub(super) fn part_ungathered(&self, site: Site) -> Option<(Interval, RanUnit)> {
        self.parts.get(&site).copied()
    }

    /// Who gives the binder at `address` its content: each reader gathers the binder's static type,
    /// which the settling unit fixed. A capture's giver is written from its source's static type
    /// alone, which a read crossing the capture gathers.
    pub(super) fn giver_ungathered(&self, address: Address) -> Option<Giver<'o>> {
        self.givers.get(&address).map(|(giver, _)| *giver)
    }

    /// Whether the walk holds a part in place at `site`: that it stands there, which its place in
    /// the text gives, and nothing of what it holds.
    pub(super) fn holds_part(&self, site: Site) -> bool {
        self.givers.contains_key(&Address::Held(site)) && self.parts.contains_key(&site)
    }

    /// How many of the shape's own minting sites mint at run: each but a view over a closed content
    /// tree.
    pub(super) fn own_mints(&self) -> u32 {
        self.minting.values().filter(|(closed, _)| !closed).count() as u32
    }

    /// Whether a rule typed statement `index` yet: how far its own unit has got.
    pub(super) fn statement_typed(&self, index: usize) -> bool {
        self.statements[index].is_some()
    }
}

/// The write doors: each keeps a fact beside `unit`, which fixed it, and hands back where.
impl<'o> Tables<'_, 'o> {
    /// Fix the declaration of the type binder at `slot`.
    pub(super) fn set_declared(
        &mut self,
        slot: Slot,
        typed: StaticType<'o>,
        unit: RanUnit,
    ) -> Wrote {
        self.declared[slot.index()] = Some((typed, unit));
        Wrote::Declared(slot)
    }

    /// Fix the entry of the registration at `slot`.
    pub(super) fn set_registered(
        &mut self,
        slot: Slot,
        typed: StaticRegistered<'o>,
        unit: RanUnit,
    ) -> Wrote {
        self.registered[slot.index()] = Some((typed, unit));
        Wrote::Registered(slot)
    }

    /// Fix the static type of the binder at `slot`.
    pub(super) fn set_binder(&mut self, slot: Slot, bound: Bound<'o>, unit: RanUnit) -> Wrote {
        self.binders[slot.index()] = (bound, Some(unit));
        Wrote::Binder(slot)
    }

    /// Fix the static type of statement `index`.
    pub(super) fn set_statement(&mut self, index: usize, typed: Interval, unit: RanUnit) -> Wrote {
        self.statements[index] = Some((typed, unit));
        Wrote::Statement(index)
    }

    /// Fix the narrowing of the keyworded use at `index`.
    pub(super) fn set_narrowing(
        &mut self,
        index: usize,
        narrowing: Narrowing<'o>,
        unit: RanUnit,
    ) -> Wrote {
        let (fixed, by) = &mut self.uses[index];
        fixed.narrowing = narrowing;
        *by = Some(unit);
        Wrote::Use(index)
    }

    /// Record what an answer selects among at the keyworded use at `index`.
    pub(super) fn set_undecided(
        &mut self,
        index: usize,
        undecided: &'o Selection<'o>,
        unit: RanUnit,
    ) -> Wrote {
        let (fixed, by) = &mut self.uses[index];
        fixed.undecided = Some(undecided);
        *by = Some(unit);
        Wrote::Use(index)
    }

    /// Fix the contributions of the keyworded use at `index`.
    pub(super) fn set_contributions(
        &mut self,
        index: usize,
        contributions: &'o [Contribution<'o>],
        unit: RanUnit,
    ) -> Wrote {
        let (fixed, by) = &mut self.uses[index];
        fixed.contributions = contributions;
        *by = Some(unit);
        Wrote::Use(index)
    }

    /// Record the static type of the part at `site`.
    pub(super) fn record_part(&mut self, site: Site, typed: Interval, unit: RanUnit) -> Wrote {
        self.parts.insert(site, (typed, unit));
        Wrote::Part(site)
    }

    /// Fix the type of the type expression at `site`.
    pub(super) fn set_expression(
        &mut self,
        site: Site,
        typed: StaticType<'o>,
        unit: RanUnit,
    ) -> Wrote {
        self.expressions.insert(site, (typed, unit));
        Wrote::Expression(site)
    }

    /// Record the points the candidate selected at the use at `site` solves to.
    pub(super) fn record_selection(
        &mut self,
        site: Site,
        points: Points<'o>,
        unit: RanUnit,
    ) -> Wrote {
        self.selections.insert(site, (points, unit));
        Wrote::Selection(site)
    }

    /// Record what the selected use at `site` fixes of its callee's names.
    pub(super) fn record_traced(&mut self, site: Site, traced: Traced<'o>, unit: RanUnit) -> Wrote {
        self.traced.insert(site, (traced, unit));
        Wrote::Traced(site)
    }

    /// Record that the ascription or annotated binder's type part at `site` is settled.
    pub(super) fn record_settled(&mut self, site: Site, unit: RanUnit) -> Wrote {
        self.settled.push((site, unit));
        Wrote::Settled(self.settled.len() - 1)
    }

    /// Record a minting site, `closed` where it is a view over a closed content tree.
    pub(super) fn record_minting(&mut self, site: Site, closed: bool, unit: RanUnit) -> Wrote {
        self.minting.insert(site, (closed, unit));
        Wrote::Minting(site)
    }

    /// Record what the walk fixed where a quantified function is read at `site`.
    pub(super) fn record_instance_read(
        &mut self,
        site: Site,
        read: InstanceRead<'o>,
        unit: RanUnit,
    ) -> Wrote {
        self.instances.push((site, read, unit));
        Wrote::Instance(self.instances.len() - 1)
    }

    /// Record a call by name's contributions by its argument part's site.
    pub(super) fn record_named(
        &mut self,
        site: Site,
        contributions: &'o [Contribution<'o>],
        unit: RanUnit,
    ) -> Wrote {
        self.named.push((site, contributions, unit));
        Wrote::Named(self.named.len() - 1)
    }

    /// Record the route of the tail call whose node sits at `site`.
    pub(super) fn record_route(&mut self, site: Site, route: Route<'o>, unit: RanUnit) -> Wrote {
        self.routes.push((site, route, unit));
        Wrote::Route(self.routes.len() - 1)
    }

    /// Record what the load fixed about the arms of the `MATCH` whose node sits at `site`.
    pub(super) fn record_arms(&mut self, site: Site, arms: Arms<'o>, unit: RanUnit) -> Wrote {
        self.arms.push((site, arms, unit));
        Wrote::Arms(self.arms.len() - 1)
    }

    /// Record what the retype at `site` re-stamps at.
    pub(super) fn record_retype(&mut self, site: Site, retype: Restamp, unit: RanUnit) -> Wrote {
        self.retypes.push((site, retype, unit));
        Wrote::Retype(self.retypes.len() - 1)
    }

    /// Record the content tree of the view the `:|` at `site` builds.
    pub(super) fn record_view_tree(
        &mut self,
        site: Site,
        tree: &'o Tree<'o>,
        unit: RanUnit,
    ) -> Wrote {
        self.trees.push((site, tree, unit));
        Wrote::Tree(self.trees.len() - 1)
    }

    /// Record the picks of the view the `:|` at `site` builds.
    pub(super) fn record_picks(
        &mut self,
        site: Site,
        picks: &'o [Pick<'o>],
        unit: RanUnit,
    ) -> Wrote {
        self.picks.push((site, picks, unit));
        Wrote::Picks(self.picks.len() - 1)
    }

    /// Write `giver` for the binder at `address`.
    pub(super) fn write_giver(
        &mut self,
        address: Address,
        giver: Giver<'o>,
        unit: RanUnit,
    ) -> Wrote {
        let earlier = self.givers.insert(address, (giver, unit));
        debug_assert!(earlier.is_none(), "one unit gives a binder its content");
        Wrote::Giver(address)
    }
}

impl<'o> Tables<'_, 'o> {
    /// The facts at each of `wrote` that a unit `ours` holds for fixed, laid through `lay`: a fact
    /// another unit fixed again since is that unit's. The writes are sorted by kind, then by key, so
    /// each table keyed as its writes are comes out sorted; `lists` is the shape's candidate lists,
    /// which its uses index. The body's class and signature are the walk's to add.
    pub(super) fn laid(
        &self,
        wrote: &[Wrote],
        ours: impl Fn(RanUnit) -> bool,
        lists: Keyed<'_, (Site, CandidateList<'_>)>,
        lay: impl Lays<'o>,
        scratch: BumpAllocator<'_>,
    ) -> Typed<'o> {
        let mut declared = BumpVec::new_in(scratch);
        let mut registered = BumpVec::new_in(scratch);
        let mut binders = BumpVec::new_in(scratch);
        let mut statements = BumpVec::new_in(scratch);
        let mut uses = BumpVec::new_in(scratch);
        let mut parts = BumpVec::new_in(scratch);
        let mut expressions = BumpVec::new_in(scratch);
        let mut selections = BumpVec::new_in(scratch);
        let mut traced = BumpVec::new_in(scratch);
        let mut settled = BumpVec::new_in(scratch);
        let (mut minting, mut closed) = (BumpVec::new_in(scratch), 0);
        let mut instances = BumpVec::new_in(scratch);
        let mut named = BumpVec::new_in(scratch);
        let mut routes = BumpVec::new_in(scratch);
        let mut arms = BumpVec::new_in(scratch);
        let mut retypes = BumpVec::new_in(scratch);
        let mut trees = BumpVec::new_in(scratch);
        let mut picks = BumpVec::new_in(scratch);
        let mut givers = BumpVec::new_in(scratch);
        for wrote in wrote.iter().copied() {
            match wrote {
                Wrote::Declared(slot) => {
                    if let Some((typed, held)) = self.declared[slot.index()]
                        && ours(held)
                    {
                        declared.push((slot, typed));
                    }
                }
                Wrote::Registered(slot) => {
                    if let Some((typed, held)) = self.registered[slot.index()]
                        && ours(held)
                    {
                        registered.push((slot, typed));
                    }
                }
                Wrote::Binder(slot) => {
                    if let (typed, Some(held)) = self.binders[slot.index()]
                        && ours(held)
                    {
                        binders.push((slot, typed));
                    }
                }
                Wrote::Statement(index) => {
                    if let Some((typed, held)) = self.statements[index]
                        && ours(held)
                    {
                        statements.push((index as u32, typed));
                    }
                }
                Wrote::Use(index) => {
                    if let (fixed, Some(held)) = self.uses[index]
                        && ours(held)
                        && !fixed.is_unfixed()
                    {
                        uses.push((lists[index].0, fixed));
                    }
                }
                Wrote::Part(site) => {
                    if let Some((typed, held)) = self.parts.get(&site)
                        && ours(*held)
                    {
                        parts.push((site, *typed));
                    }
                }
                Wrote::Expression(site) => {
                    if let Some((typed, held)) = self.expressions.get(&site)
                        && ours(*held)
                    {
                        expressions.push((site, *typed));
                    }
                }
                Wrote::Selection(site) => {
                    if let Some((points, held)) = self.selections.get(&site)
                        && ours(*held)
                    {
                        selections.push((site, *points));
                    }
                }
                Wrote::Traced(site) => {
                    if let Some((call, held)) = self.traced.get(&site)
                        && ours(*held)
                    {
                        traced.push((site, *call));
                    }
                }
                Wrote::Settled(index) => {
                    let (site, held) = self.settled[index];
                    if ours(held) {
                        settled.push(site);
                    }
                }
                Wrote::Minting(site) => {
                    if let Some((over_closed, held)) = self.minting.get(&site)
                        && ours(*held)
                    {
                        minting.push(site);
                        closed += u32::from(*over_closed);
                    }
                }
                Wrote::Instance(index) => {
                    let (site, read, held) = self.instances[index];
                    if ours(held) {
                        instances.push((site, read));
                    }
                }
                Wrote::Named(index) => {
                    let (site, read, held) = self.named[index];
                    if ours(held) {
                        named.push((site, read));
                    }
                }
                Wrote::Route(index) => {
                    let (site, route, held) = self.routes[index];
                    if ours(held) {
                        routes.push((site, route));
                    }
                }
                Wrote::Arms(index) => {
                    let (site, fixed, held) = self.arms[index];
                    if ours(held) {
                        arms.push((site, fixed));
                    }
                }
                Wrote::Retype(index) => {
                    let (site, retype, held) = self.retypes[index];
                    if ours(held) {
                        retypes.push((site, retype));
                    }
                }
                Wrote::Tree(index) => {
                    let (site, tree, held) = self.trees[index];
                    if ours(held) {
                        trees.push((site, tree));
                    }
                }
                Wrote::Picks(index) => {
                    let (site, picked, held) = self.picks[index];
                    if ours(held) {
                        picks.push((site, picked));
                    }
                }
                Wrote::Giver(address) => {
                    let (giver, held) = self.givers[&address];
                    if ours(held) {
                        givers.push((address, giver));
                    }
                }
            }
        }
        let sites = |sites: &mut BumpVec<'_, Site>| {
            sites.sort_unstable();
            sites.dedup();
            Keyed::from_sorted(collect(lay, sites.iter().copied()))
        };
        let (settled, minting) = (sites(&mut settled), sites(&mut minting));
        newest(&mut instances);
        newest(&mut named);
        newest(&mut routes);
        newest(&mut arms);
        newest(&mut retypes);
        newest(&mut trees);
        newest(&mut picks);
        Typed {
            declared: keyed(lay, &declared),
            registered: keyed(lay, &registered),
            expressions: keyed(lay, &expressions),
            parts: keyed(lay, &parts),
            statements: keyed(lay, &statements),
            binders: keyed(lay, &binders),
            settled,
            instances: Keyed::sorted(lay, &mut instances),
            uses: Keyed::sorted(lay, &mut uses),
            selections: keyed(lay, &selections),
            traced: keyed(lay, &traced),
            by_name: Keyed::sorted(lay, &mut named),
            routes: Keyed::sorted(lay, &mut routes),
            arms: Keyed::sorted(lay, &mut arms),
            retypes: Keyed::sorted(lay, &mut retypes),
            trees: Keyed::sorted(lay, &mut trees),
            picks: Keyed::sorted(lay, &mut picks),
            givers: Keyed::sorted(lay, &mut givers),
            minting,
            signature: None,
            exits: false,
            closed,
            folded: 0,
        }
    }
}

/// The fact `held`, its unit gathered.
fn read<T>(held: Option<(T, RanUnit)>, by: &impl Gathers) -> Option<T> {
    let (fact, unit) = held?;
    by.gather(unit);
    Some(fact)
}

/// `entries`, written in key order, laid through `lay` as a keyed table.
fn keyed<'o, K: Ord + Copy, V: Copy>(lay: impl Lays<'o>, entries: &[(K, V)]) -> Keyed<'o, (K, V)> {
    Keyed::from_sorted(collect(lay, entries.iter().copied()))
}

/// Keep the newest of `held`'s records at each key: the latest written last.
fn newest<K: Ord + Copy, T>(held: &mut BumpVec<'_, (K, T)>) {
    // A stable sort keeps the records at one site in order, the newest last.
    held.sort_by_key(|(site, _)| *site);
    held.reverse();
    held.dedup_by_key(|(site, _)| *site);
}

#[cfg(test)]
mod tests;
