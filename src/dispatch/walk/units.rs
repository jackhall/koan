//! The units the walk runs, and what each gathers and writes ([`Units`]).
//!
//! What must agree here: a unit running stands in `open` beside its gathering in `scopes`, at one
//! index; a memo's miss keeps apart what the unit it runs in gathers, so it names how many units
//! ran as it began; a unit's phase is its gathering's fate; and an entry unit and its seeds write
//! one draft. Each door here writes every table it touches, and no other file names one.
//!
//! - [`RanUnit`]: a unit the walk ran, by index into its [`Units`], which every fact the walk
//!   holds is tagged with.
//! - [`DraftIndex`]: the draft of the record a unit writes, which a write never names: it names
//!   the unit, or writes the innermost running.
//!
//! What a unit gathers is cut to the walk's chain, which the caller answers for ([`OnChain`]).

use std::cell::Cell;

use crate::memory::{BumpAllocator, BumpBackedMap, BumpVec, Lays, bump_table, collect, resident};
use crate::scope::{
    Born, Cut, Frontier, Keyed, KeyedEntry, NamedVariable, Noted, PathEntry, PathName, Posed,
    Resolution, Segment, SiteQuestion, Slot, Typed, UnitFacts, UnitId,
};

use super::{Standing, Wrote};

/// Where a segment lies on the walk's chain, which cuts what a unit gathers.
pub(super) trait OnChain {
    /// Whether the shape of `segment` is on the chain.
    fn holds(&self, segment: Segment) -> bool;

    /// The innermost body on the chain that is `segment` or encloses it.
    fn meet(&self, segment: Segment) -> Segment;
}

/// A unit the walk ran, by index into [`Units`]: the one a fact the walk holds was computed in,
/// which a read of the fact gathers the frontier of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct RanUnit(u32);

/// The draft of a record, by index into the drafts [`Units`] holds.
#[derive(Clone, Copy, PartialEq, Eq)]
struct DraftIndex(u32);

/// One running unit's gathering: each unknown it read itself beside why, and each ended frontier
/// it read, cut to the chain as it read it. Unsorted until its frontier lays it.
struct Gathering<'p, 'o> {
    noted: BumpVec<'p, Noted>,
    reads: BumpVec<'p, Cut<'o>>,
}

impl<'p> Gathering<'p, '_> {
    fn new(scratch: BumpAllocator<'p>) -> Self {
        Gathering {
            noted: BumpVec::new_in(scratch),
            reads: BumpVec::new_in(scratch),
        }
    }
}

/// What one memo's miss gathered into its own unit's gathering, kept apart while it runs.
struct MissGathering<'p, 'o> {
    /// How many units were running as the miss began: it keeps what the innermost of them gathers,
    /// never what a unit the miss runs does.
    running: usize,
    gathered: Gathering<'p, 'o>,
    /// Each unit the miss gathered by tag: one running around the miss's own, whose gathering is
    /// not laid yet, and the miss's own, which a hit in a later unit reads as ended.
    tags: BumpVec<'p, RanUnit>,
    /// How long what it read stands.
    standing: Standing<'p>,
}

impl MissGathering<'_, '_> {
    /// Keep `unit` among the units gathered by tag.
    fn tag(&mut self, unit: RanUnit) {
        if !self.tags.contains(&unit) {
            self.tags.push(unit);
        }
    }
}

/// What a memo keeps beside a value: what working it out gathered.
#[derive(Clone, Copy)]
pub(super) struct MemoKept<'p, 'o> {
    frontier: Frontier<'o>,
    /// The segment of the miss's unit, which a hit cuts the frontier at.
    segment: Segment,
    tags: &'p [RanUnit],
    standing: Standing<'p>,
    /// The miss's unit, which the test counts tell a hit from another unit by.
    #[cfg(test)]
    unit: RanUnit,
}

impl<'p> MemoKept<'p, '_> {
    /// How long the entry stands.
    pub(super) fn standing(&self) -> Standing<'p> {
        self.standing
    }

    /// Whether the miss gathered nothing.
    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.frontier.is_empty() && self.tags.is_empty()
    }
}

/// How far the walk has gathered ([`Units::gathered`]): how many gatherings are open, how much the
/// innermost holds, and how much the innermost miss keeps apart.
pub(super) struct Gathered {
    depth: usize,
    /// The innermost gathering's notes and reads.
    held: [usize; 2],
    /// The questions the innermost unit's draft holds posed.
    posed: usize,
    /// The innermost miss's notes, reads and tags.
    memo: [usize; 3],
}

/// Where a unit the walk ran stands.
#[derive(Clone, Copy)]
enum Phase<'o> {
    /// It runs: its gathering is the walk's.
    Running,
    /// It ended: its record's frontier.
    Ended(Frontier<'o>),
    /// A refusal unwound it before it ended: it wrote no record.
    Unwound,
}

/// One unit the walk ran, one owning body's closing, or one binder's seed.
#[derive(Clone, Copy)]
struct UnitState<'o> {
    id: UnitId,
    phase: Phase<'o>,
    draft: DraftIndex,
}

/// The record of a unit or a closing as the walk writes it. A seed has none of its own: what it
/// fixes is written in its entry unit's.
struct Draft<'p, 'o> {
    /// What the record keeps beside its body's own facts: the signature of each module body the
    /// unit ran; each callable or quote's code it births; each path it resolved first on its
    /// chain; what the folds read.
    typed: BumpVec<'p, (Segment, Typed<'o>)>,
    born: BumpVec<'p, (Segment, Born<'o>)>,
    paths: BumpVec<'p, ((Segment, PathName), (PathEntry<'o>, Resolution<'o>))>,
    named_variables: BumpVec<'p, NamedVariable>,
    /// An entry unit's seed of each binder, by slot.
    seeds: BumpVec<'p, (Slot, Frontier<'o>)>,
    /// The rules it decided at sites of its bodies whose asks a binding answers again.
    questions: BumpVec<'p, SiteQuestion<'o>>,
    /// Each question a door posed as the unit ran, in order, which a judgement poses through
    /// `&self`.
    posed: Cell<BumpVec<'p, Posed<'p>>>,
    /// Where it wrote into its owning body's level: what its record lays.
    wrote: BumpVec<'p, Wrote>,
    /// What its facts give its owning body's class beside its minting sites: a porous exit, and the
    /// run mints of the blocks and module bodies it ran.
    exits: bool,
    folded: u32,
}

impl<'p> Draft<'p, '_> {
    fn new(scratch: BumpAllocator<'p>) -> Self {
        Draft {
            typed: BumpVec::new_in(scratch),
            born: BumpVec::new_in(scratch),
            paths: BumpVec::new_in(scratch),
            named_variables: BumpVec::new_in(scratch),
            seeds: BumpVec::new_in(scratch),
            questions: BumpVec::new_in(scratch),
            posed: Cell::new(BumpVec::new_in(scratch)),
            wrote: BumpVec::new_in(scratch),
            exits: false,
            folded: 0,
        }
    }
}

/// The units the walk ran, and every closing and seed, with what each running one gathers and the
/// draft of each record they write.
pub(super) struct Units<'p, 'o> {
    scratch: BumpAllocator<'p>,
    units: BumpVec<'p, UnitState<'o>>,
    drafts: BumpVec<'p, Draft<'p, 'o>>,
    /// The tag of each unit the walk ran, by id: the newest where it has two.
    started: BumpBackedMap<'p, UnitId, RanUnit>,
    /// The units running, innermost last, each beside its gathering in `scopes`.
    open: BumpVec<'p, RanUnit>,
    scopes: Cell<BumpVec<'p, Gathering<'p, 'o>>>,
    /// The memos' misses running, innermost last, each with what it gathered kept apart.
    misses: Cell<BumpVec<'p, MissGathering<'p, 'o>>>,
}

/// Opening and ending units.
impl<'p, 'o> Units<'p, 'o> {
    pub(super) fn new(scratch: BumpAllocator<'p>) -> Self {
        Units {
            scratch,
            units: BumpVec::new_in(scratch),
            drafts: BumpVec::new_in(scratch),
            started: bump_table(scratch),
            open: BumpVec::new_in(scratch),
            scopes: Cell::new(BumpVec::new_in(scratch)),
            misses: Cell::new(BumpVec::new_in(scratch)),
        }
    }

    /// Open a gathering for the unit `id`, with a draft of its own.
    pub(super) fn open(&mut self, id: UnitId) -> RanUnit {
        let unit = self.open_closing(id);
        self.started.insert(id, unit);
        unit
    }

    /// Open a gathering for a body's closing, under the id `id`, which names its entry unit alone.
    pub(super) fn open_closing(&mut self, id: UnitId) -> RanUnit {
        let draft = DraftIndex(
            u32::try_from(self.drafts.len()).expect("a walk runs fewer than 2^32 units"),
        );
        self.drafts.push(Draft::new(self.scratch));
        self.push(id, draft)
    }

    /// Open a gathering for a seed of the innermost unit, an entry, whose draft it writes. The seed
    /// shares the entry's id, which names the entry alone.
    pub(super) fn open_seed(&mut self) -> RanUnit {
        let UnitState { id, draft, .. } = *self.state(self.innermost());
        self.push(id, draft)
    }

    /// Add a running unit of `id` writing `draft`, handing back the unit it is.
    fn push(&mut self, id: UnitId, draft: DraftIndex) -> RanUnit {
        let unit =
            RanUnit(u32::try_from(self.units.len()).expect("a walk runs fewer than 2^32 units"));
        self.units.push(UnitState {
            id,
            phase: Phase::Running,
            draft,
        });
        self.open.push(unit);
        self.with_scopes(|scopes| scopes.push(Gathering::new(self.scratch)));
        unit
    }

    /// End the innermost gathering, `unit`'s: its frontier, laid through `lay`.
    pub(super) fn end(&mut self, unit: RanUnit, lay: impl Lays<'o>) -> Frontier<'o> {
        let innermost = self.open.pop();
        debug_assert_eq!(innermost, Some(unit), "gatherings end innermost first");
        let mut gathered =
            self.with_scopes(|scopes| scopes.pop().expect("a running unit has its gathering"));
        let frontier = Frontier::laid(lay, &mut gathered.noted, &gathered.reads);
        #[cfg(test)]
        count_entries(frontier);
        self.units[unit.0 as usize].phase = Phase::Ended(frontier);
        frontier
    }

    /// Unwind the gatherings opened past `depth`, which a refusal left open.
    pub(super) fn unwind(&mut self, depth: usize) {
        self.unwound(depth);
    }

    /// [`unwind`](Self::unwind), handing back one frontier, laid through `lay`, of what they
    /// gathered beside `reads`.
    pub(super) fn unwind_to_frontier(
        &mut self,
        depth: usize,
        reads: impl Iterator<Item = Cut<'o>>,
        lay: impl Lays<'o>,
    ) -> Frontier<'o> {
        let mut merged = self.unwound(depth);
        merged.reads.extend(reads);
        Frontier::laid(lay, &mut merged.noted, &merged.reads)
    }

    /// What the gatherings opened past `depth` gathered, each unit unwound.
    fn unwound(&mut self, depth: usize) -> Gathering<'p, 'o> {
        let mut merged = Gathering::new(self.scratch);
        for unit in self.open.drain(depth..).rev() {
            self.units[unit.0 as usize].phase = Phase::Unwound;
        }
        self.with_scopes(|scopes| {
            for gathered in scopes.drain(depth..).rev() {
                merged.noted.extend(gathered.noted);
                merged.reads.extend(gathered.reads);
            }
        });
        merged
    }

    /// How many units are running.
    pub(super) fn depth(&self) -> usize {
        self.open.len()
    }

    /// The innermost unit running, where one is.
    pub(super) fn running(&self) -> Option<RanUnit> {
        self.open.last().copied()
    }

    /// The innermost unit running.
    pub(super) fn innermost(&self) -> RanUnit {
        self.running().expect("a unit is running")
    }

    /// The unit of `id` the walk ran, the newest where it ran two.
    pub(super) fn started(&self, id: UnitId) -> Option<RanUnit> {
        self.started.get(&id).copied()
    }

    /// Whether the walk ran the unit `id` to its end.
    pub(super) fn ended(&self, id: UnitId) -> bool {
        (self.started(id)).is_some_and(|unit| matches!(self.state(unit).phase, Phase::Ended(_)))
    }

    fn state(&self, unit: RanUnit) -> &UnitState<'o> {
        &self.units[unit.0 as usize]
    }

    /// Hand `each` the running units' gatherings, outermost first. `each` gathers nothing itself.
    fn with_scopes<R>(&self, each: impl FnOnce(&mut BumpVec<'p, Gathering<'p, 'o>>) -> R) -> R {
        let mut scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        let answer = each(&mut scopes);
        self.scopes.set(scopes);
        answer
    }

    /// [`with_scopes`](Self::with_scopes), over the misses running.
    fn with_misses<R>(&self, each: impl FnOnce(&mut BumpVec<'p, MissGathering<'p, 'o>>) -> R) -> R {
        let mut misses = self.misses.replace(BumpVec::new_in(self.scratch));
        let answer = each(&mut misses);
        self.misses.set(misses);
        answer
    }

    /// Hand `each` what the innermost memo's miss keeps apart, where the unit it runs in is the
    /// innermost running: a unit the miss runs keeps its gathering to itself.
    fn in_miss(&self, each: impl FnOnce(&mut MissGathering<'p, 'o>)) {
        self.with_misses(|misses| {
            if let Some(miss) = (misses.last_mut()).filter(|miss| miss.running == self.open.len()) {
                each(miss);
            }
        });
    }
}

/// Gathering what a unit reads.
impl<'p, 'o> Units<'p, 'o> {
    /// Gather what a fact `unit` fixed waits on: nothing where it is the unit running or one a
    /// refusal unwound, a running unit's gathering so far, an ended one's frontier.
    pub(super) fn gather(&self, unit: RanUnit, chain: &impl OnChain) {
        if self.running() == Some(unit) {
            // Nothing new to the unit running, and the unit's whole frontier to a later hit.
            self.in_miss(|miss| miss.tag(unit));
            return;
        }
        let state = self.state(unit);
        match state.phase {
            Phase::Ended(frontier) => {
                return self.note_frontier(frontier, state.id.segment, chain);
            }
            Phase::Unwound => return,
            Phase::Running => {}
        }
        let Some(at) = self.open.iter().position(|held| *held == unit) else {
            return;
        };
        self.in_miss(|miss| miss.tag(unit));
        self.with_scopes(|scopes| {
            let innermost = scopes.len() - 1;
            debug_assert!(at < innermost, "the innermost gathers nothing of itself");
            let (outer, inner) = scopes.split_at_mut(innermost);
            let (outer, inner) = (&outer[at], &mut inner[0]);
            #[cfg(test)]
            let before = inner.noted.len() + inner.reads.len();
            (inner.noted).extend(
                (outer.noted.iter())
                    .copied()
                    .filter(|noted| chain.holds(noted.unknown.segment)),
            );
            // A read kept what lies at or above its cut; of that, what is still on the chain lies
            // at or above the innermost body on the chain enclosing the cut.
            inner.reads.extend(outer.reads.iter().map(|cut| Cut {
                frontier: cut.frontier,
                from: chain.meet(cut.from),
            }));
            #[cfg(test)]
            super::count(|counts| counts.noted += inner.noted.len() + inner.reads.len() - before);
        });
    }

    /// Add each of `noted` whose shape is on the chain to the innermost gathering, unsorted: its
    /// frontier sorts and dedups it once, at [`end`](Self::end).
    pub(super) fn noting(&self, noted: impl Iterator<Item = Noted>, chain: &impl OnChain) {
        self.with_scopes(|scopes| {
            let Some(open) = scopes.last_mut() else {
                return;
            };
            let before = open.noted.len();
            open.noted
                .extend(noted.filter(|noted| chain.holds(noted.unknown.segment)));
            let taken = &open.noted[before..];
            self.in_miss(|miss| miss.gathered.noted.extend_from_slice(taken));
            #[cfg(test)]
            super::count(|counts| counts.noted += taken.len());
        });
    }

    /// Add a read of `frontier`, the ended record of a unit or the closing of `segment`, to the
    /// innermost gathering, cut to the chain: one entry however many unknowns it holds.
    pub(super) fn note_frontier(
        &self,
        frontier: Frontier<'o>,
        segment: Segment,
        chain: &impl OnChain,
    ) {
        let Some(cut) = cut(frontier, segment, chain) else {
            return;
        };
        self.with_scopes(|scopes| {
            if let Some(open) = scopes.last_mut() {
                open.reads.push(cut);
                self.in_miss(|miss| miss.gathered.reads.push(cut));
                #[cfg(test)]
                super::count(|counts| counts.noted += 1);
            }
        });
    }

    /// Drop each unknown the body `segment` declares from the innermost gathering, as it leaves the
    /// chain: a read cut at a body `inside` it is cut at `parent`, its encloser, instead.
    pub(super) fn leave(
        &self,
        segment: Segment,
        parent: Option<Segment>,
        inside: impl Fn(Segment) -> bool,
    ) {
        let drop = |gathered: &mut Gathering<'p, 'o>| {
            (gathered.noted).retain(|noted| noted.unknown.segment != segment);
            // Only a cut inside the body: one at a body set aside beside it, while a callee is
            // walked on demand, may hold a lower segment without lying inside it.
            gathered.reads.retain_mut(|cut| match inside(cut.from) {
                false => true,
                true => parent.inspect(|parent| cut.from = *parent).is_some(),
            });
        };
        self.with_scopes(|scopes| scopes.last_mut().map(&drop));
        self.in_miss(|miss| drop(&mut miss.gathered));
    }

    /// How far the walk has gathered: what [`ungather`](Self::ungather) drops back to.
    pub(super) fn gathered(&self) -> Gathered {
        let (depth, held) = self.with_scopes(|scopes| {
            let held = (scopes.last()).map_or([0; 2], |open| [open.noted.len(), open.reads.len()]);
            (scopes.len(), held)
        });
        let mut memo = [0; 3];
        self.in_miss(|miss| {
            let Gathering { noted, reads } = &miss.gathered;
            memo = [noted.len(), reads.len(), miss.tags.len()];
        });
        Gathered {
            depth,
            held,
            posed: self.posing(|posed| posed.len()).unwrap_or(0),
            memo,
        }
    }

    /// Drop what was gathered since `gathered`, so an attempt typed again gathers it once. A memo
    /// the attempt filled keeps what its miss gathered.
    pub(super) fn ungather(&self, gathered: Gathered) {
        let drop = |held: &mut Gathering<'p, 'o>, [noted, reads]: [usize; 2]| {
            held.noted.truncate(noted);
            held.reads.truncate(reads);
        };
        self.with_scopes(|scopes| {
            scopes.truncate(gathered.depth);
            if let Some(open) = scopes.last_mut() {
                drop(open, gathered.held);
            }
        });
        self.posing(|posed| posed.truncate(gathered.posed));
        self.in_miss(|miss| {
            let [noted, reads, tags] = gathered.memo;
            drop(&mut miss.gathered, [noted, reads]);
            miss.tags.truncate(tags);
        });
    }
}

/// A memo's miss: what the unit it runs in gathers meanwhile, kept apart too.
impl<'p, 'o> Units<'p, 'o> {
    /// Begin a memo's miss: keep apart what the unit running gathers until it ends.
    pub(super) fn open_miss(&self) {
        let miss = MissGathering {
            running: self.open.len(),
            gathered: Gathering::new(self.scratch),
            tags: BumpVec::new_in(self.scratch),
            standing: Standing::FOR_GOOD,
        };
        self.with_misses(|misses| misses.push(miss));
    }

    /// Change how long what the innermost miss read stands, by `change`.
    pub(super) fn restand(&self, change: impl FnOnce(Standing<'p>) -> Standing<'p>) {
        self.in_miss(|miss| miss.standing = change(miss.standing));
    }

    fn pop_miss(&self) -> MissGathering<'p, 'o> {
        let miss = self.with_misses(|misses| misses.pop().expect("a miss is running"));
        debug_assert_eq!(
            miss.running,
            self.open.len(),
            "a miss ends in the unit it began in"
        );
        miss
    }

    /// End the memo's miss begun last: what it gathered, laid through `lay` as one frontier. A miss
    /// it ran inside holds it as a hit would, in one entry.
    pub(super) fn close_miss(&self, lay: impl Lays<'o>, chain: &impl OnChain) -> MemoKept<'p, 'o> {
        let mut miss = self.pop_miss();
        let unit = self.innermost();
        let frontier = Frontier::laid(lay, &mut miss.gathered.noted, &miss.gathered.reads);
        #[cfg(test)]
        count_entries(frontier);
        let kept = MemoKept {
            frontier,
            segment: self.state(unit).id.segment,
            tags: miss.tags.leak(),
            standing: miss.standing,
            #[cfg(test)]
            unit,
        };
        let cut = cut(kept.frontier, kept.segment, chain);
        self.in_miss(|outer| {
            outer.gathered.reads.extend(cut);
            outer.standing = outer.standing.and(kept.standing, self.scratch);
            kept.tags.iter().for_each(|tag| outer.tag(*tag));
        });
        kept
    }

    /// End the memo's miss begun last, which keeps nothing: no hit reads what it gathered, so it is
    /// laid as no frontier, and a miss it ran inside holds it as it stands.
    pub(super) fn pass_miss(&self) {
        let miss = self.pop_miss();
        self.in_miss(|outer| {
            outer.gathered.noted.extend(miss.gathered.noted);
            outer.gathered.reads.extend(miss.gathered.reads);
            miss.tags.iter().for_each(|tag| outer.tag(*tag));
            outer.standing = outer.standing.and(miss.standing, self.scratch);
        });
    }

    /// Gather what reading a memo's entry kept beside `kept` reads: what its miss gathered.
    pub(super) fn replay(&self, kept: MemoKept<'p, 'o>, chain: &impl OnChain) {
        #[cfg(test)]
        if let Some(name) = super::super::memo::last_read()
            && kept.unit != self.innermost()
        {
            super::count(|counts| counts.hits_across_units[name as usize] += 1);
        }
        self.note_frontier(kept.frontier, kept.segment, chain);
        kept.tags.iter().for_each(|tag| self.gather(*tag, chain));
    }
}

/// Writing the records. Each door writes the draft of the innermost unit running but where it names
/// one.
impl<'p, 'o> Units<'p, 'o> {
    fn draft(&self, unit: RanUnit) -> &Draft<'p, 'o> {
        &self.drafts[self.state(unit).draft.0 as usize]
    }

    fn draft_mut(&mut self, unit: RanUnit) -> &mut Draft<'p, 'o> {
        let draft = self.state(unit).draft;
        &mut self.drafts[draft.0 as usize]
    }

    fn writing(&mut self) -> &mut Draft<'p, 'o> {
        self.draft_mut(self.innermost())
    }

    /// Whether `a` and `b` write one draft: an entry unit and its seeds.
    pub(super) fn same_draft(&self, a: RanUnit, b: RanUnit) -> bool {
        self.state(a).draft == self.state(b).draft
    }

    /// Hand `each` the questions posed so far for the record the unit running writes: none runs
    /// where the walk judges outside a unit. `each` poses none itself: what it did would be lost.
    pub(super) fn posing<R>(
        &self,
        each: impl FnOnce(&mut BumpVec<'p, Posed<'p>>) -> R,
    ) -> Option<R> {
        let held = &self.draft(self.running()?).posed;
        let mut posed = held.replace(BumpVec::new_in(self.scratch));
        let answer = each(&mut posed);
        held.set(posed);
        Some(answer)
    }

    /// Log that `unit` wrote at `wrote` in the body `segment`, where that is the unit's own: its
    /// record lays what it wrote.
    pub(super) fn log(&mut self, unit: RanUnit, segment: Segment, wrote: Wrote) {
        if self.state(unit).id.segment == segment {
            self.draft_mut(unit).wrote.push(wrote);
        }
    }

    /// Count what a block or module body the unit ran gives its owning body's class: whether a
    /// porous value left it, and how many sites it mints at at run.
    pub(super) fn fold(&mut self, exits: bool, mints: u32) {
        let draft = self.writing();
        draft.exits |= exits;
        draft.folded += mints;
    }

    /// Keep `frontier`, the seed of the binder at `slot`.
    pub(super) fn seeded(&mut self, slot: Slot, frontier: Frontier<'o>) {
        self.writing().seeds.push((slot, frontier));
    }

    /// Keep `typed`, the facts of the module body `segment` the unit ran: the newest typing of a
    /// body the unit types twice stands.
    pub(super) fn keep_typed(&mut self, segment: Segment, typed: Typed<'o>) {
        let held = &mut self.writing().typed;
        held.retain(|(each, _)| *each != segment);
        held.push((segment, typed));
    }

    /// The facts the running or ended unit `id` keeps of the module body `segment`, beside that
    /// unit.
    pub(super) fn kept_typed(&self, id: UnitId, segment: Segment) -> Option<(RanUnit, &Typed<'o>)> {
        let unit = self.started(id)?;
        let typed = &self.draft(unit).typed;
        let (_, held) = typed.iter().find(|(held, _)| *held == segment)?;
        Some((unit, held))
    }

    /// Keep the birth facts of `body`.
    pub(super) fn set_born(&mut self, body: Segment, born: Born<'o>) {
        let held = &mut self.writing().born;
        match held.iter_mut().find(|(held, _)| *held == body) {
            Some((_, held)) => *held = born,
            None => held.push((body, born)),
        }
    }

    /// The birth facts of `body` the unit `id` keeps, beside that unit.
    pub(super) fn born(&self, id: UnitId, body: Segment) -> Option<(RanUnit, Born<'o>)> {
        let unit = self.started(id)?;
        let born = &self.draft(unit).born;
        let (_, held) = born.iter().find(|(held, _)| *held == body)?;
        Some((unit, *held))
    }

    /// Keep the resolution of `entry`, a path of the chain `root` roots. One resolved again is kept
    /// again, since each class it was read as needs its recipe.
    pub(super) fn resolved(
        &mut self,
        root: Segment,
        entry: PathEntry<'o>,
        resolution: Resolution<'o>,
    ) {
        (self.writing().paths).push(((root, entry.name), (entry, resolution)));
    }

    /// Keep that the unit names `variable`, for the contract fold.
    pub(super) fn named_variable(&mut self, variable: NamedVariable) {
        self.writing().named_variables.push(variable);
    }

    /// Lay `question`, a rule decided at a site: one per site and rule, the last laid standing.
    pub(super) fn lay_question(&mut self, question: SiteQuestion<'o>) {
        let questions = &mut self.writing().questions;
        questions.retain(|held| held.key() != question.key());
        questions.push(question);
    }

    /// The questions the closing `unit` laid, which its closing record keeps.
    pub(super) fn questions(
        &mut self,
        unit: RanUnit,
        lay: impl Lays<'o>,
    ) -> Keyed<'o, SiteQuestion<'o>> {
        Keyed::sorted(lay, &mut self.draft_mut(unit).questions)
    }

    /// Where `unit` wrote into its owning body's level, sorted and once each, beside what it gives
    /// the body's class: whether a porous value leaves, and the mints of what it ran.
    pub(super) fn wrote(&mut self, unit: RanUnit) -> (BumpVec<'p, Wrote>, (bool, u32)) {
        let empty = BumpVec::new_in(self.scratch);
        let draft = self.draft_mut(unit);
        let mut wrote = std::mem::replace(&mut draft.wrote, empty);
        wrote.sort_unstable();
        wrote.dedup();
        (wrote, (draft.exits, draft.folded))
    }

    /// The record of `unit`, a unit of the body `segment`, once it has run: `own`, the body's own
    /// facts it fixed, beside what the unit kept as it ran.
    pub(super) fn record<L: Lays<'o>>(
        &mut self,
        unit: RanUnit,
        segment: Segment,
        own: Typed<'o>,
        lay: L,
    ) -> &'o UnitFacts<'o> {
        let scratch = self.scratch;
        let draft = self.draft_mut(unit);
        let mut typed = BumpVec::with_capacity_in(draft.typed.len() + 1, scratch);
        typed.push((segment, own));
        typed.extend(draft.typed.iter().copied());
        let posed = draft.posed.get_mut();
        let facts = UnitFacts {
            posed: lay.fill(posed.len(), |at| posed[at].laid(lay)),
            typed: Keyed::sorted(lay, &mut typed),
            born: Keyed::sorted(lay, &mut draft.born),
            paths: Keyed::sorted(lay, &mut draft.paths),
            named_variables: collect(lay, draft.named_variables.iter().copied()),
            seeds: Keyed::sorted(lay, &mut draft.seeds),
            questions: Keyed::sorted(lay, &mut draft.questions),
        };
        resident(lay, facts)
    }
}

/// The read of `frontier`, a record of `segment`, cut to the chain: `None` where the cut keeps
/// nothing.
pub(super) fn cut<'o>(
    frontier: Frontier<'o>,
    segment: Segment,
    chain: &impl OnChain,
) -> Option<Cut<'o>> {
    if frontier.is_empty() {
        return None;
    }
    let cut = Cut {
        frontier,
        from: chain.meet(segment),
    };
    cut.keeps_any().then_some(cut)
}

/// Count the entries of `frontier` as laid.
#[cfg(test)]
fn count_entries(frontier: Frontier<'_>) {
    super::count(|counts| counts.frontier_entries += frontier.own().len() + frontier.reads().len());
}
