//! The walk's **façade**: the one door every read and write of a fact goes through, so a rule
//! never names where a fact rests ([the store](../../build/README.md#the-store)).
//!
//! A fact the walk fixed rests in its shape's [`Tables`](super::level::Tables) while the shape is
//! on the chain, beside the unit that fixed it, each read through a door that gathers that unit,
//! and once it leaves the chain in that unit's record, an inline body's as an
//! owning body's; a module body's signature in the record of the unit that ran it; a callable's or
//! a quote's code's birth facts in its birth unit's; a body's closing facts in its closing record.
//!
//! A read gathers what the fact waits on, at unit grain: nothing for a fact of the unit running,
//! the gathering so far of a unit still running around it, and a read of the frontier of one that
//! ended or was only read, cut to the chain. An entry unit seeds each binder in a gathering of its
//! own, its **seed**, and a read of a binder gathers its seed alone. Only an unknown of a shape on
//! the chain is gathered. A record notes each variable its types name
//! ([`note_named`](Pass::note_named)); a door notes what it judged open.
//!
//! A **memo** keeps what one read worked out, for every later read of it ([`Memo`]). Its miss runs
//! inside a [`MemoGathering`]: what the running unit gathers meanwhile is kept apart too, and laid as
//! a frontier of its own as the miss ends. Each hit reads that frontier as one entry and gathers each
//! unit the miss gathered by tag, so a hit gathers what its miss gathered
//! ([`memoized`](Pass::memoized)). The questions the miss posed stay in its unit's record.
//!
//! The walk binds nothing: every unit it reaches runs, and a name it reads open stays open, for
//! the binding graph to answer the questions laid over it.

use std::convert::Infallible;
use std::hash::Hash;

use crate::elaborate::judge::{self, Derives, Marks, free_variables};
use crate::memory::Lays;
use crate::memory::{BumpVec, bump_set};
use crate::scope::KeyedEntry;
use crate::scope::Summary;
use crate::scope::{
    Address, Answer, Arms, BinderAt, BodyShape, Born, Contribution, Cut, DerivedId, DerivedTerm,
    Frontier, Giver, Identity, InstanceRead, LexicalLevel, Mark, Narrowing, Noted, OpenKind,
    OpenMark, Pick, Points, Posed, Question, Restamp, Route, Segment, ShapeKind, Site,
    SiteQuestion, Slot, Static, StaticCallable, StaticRegistered, StaticType, Store, Traced, Tree,
    Typed, UnitFacts, UnitId, Unknown, UseStatics, Visit, Visited, in_body_of,
};
use crate::symbols::{BinderSymbol, Symbol};
use crate::type_lattice::{
    DeclaredType, Interval, KType, Parametric, PathClass, Record, Side, TypeNode, Variable,
};

use super::super::memo::Memo;
#[cfg(test)]
use super::super::memo::MemoName;
use super::indices::ChainLevel;
use super::indices::Tag;
use super::level::{Gathers, Wrote};
use super::{Bound, Pass, Phase, RanUnit};

#[cfg(test)]
thread_local! {
    /// `test`-only: how many terms' leaves the walk has worked out.
    pub(crate) static LEAVES_FILLED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What a derived name's term reads at a leaf, through the derived names it reads in turn
/// ([`Pass::term_leaves`]): a lexical variable's level, the module binder whose carried type a
/// name is, or a path class. Read from a segment, each stands for unknowns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum TermLeaf {
    Level(LexicalLevel),
    Carried(Unknown),
    Class(PathClass),
}

/// Which part of a callable's function type a read takes: what the read gathers is the names
/// that part names.
#[derive(Clone, Copy)]
pub(super) enum Part {
    Return,
    Parameter(Symbol),
}

/// What one memo's miss gathered into its own unit's gathering, kept apart while it runs.
pub(super) struct MemoGathering<'p, 'o> {
    /// How many units were running as the miss began: it keeps what the innermost of them gathers,
    /// never what a unit the miss runs does.
    running: usize,
    noted: BumpVec<'p, Noted>,
    reads: BumpVec<'p, Cut<'o>>,
    /// Each unit the miss gathered by tag: one running around the miss's own, whose gathering is
    /// not laid yet, and the miss's own, which a hit in a later unit reads as ended.
    tags: BumpVec<'p, RanUnit>,
}

impl MemoGathering<'_, '_> {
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
    /// The miss's unit, which the test counts tell a hit from another unit by.
    #[cfg(test)]
    unit: RanUnit,
}

/// One of the walk's memo tables.
pub(super) type WalkMemo<'p, 'o, K, V> = Memo<'p, K, V, MemoKept<'p, 'o>>;

/// What a memo's miss hands back: its value, and whether the memo keeps it.
pub(super) enum Missed<V> {
    Keep(V),
    Pass(V),
}

/// How far the walk has gathered ([`Pass::gathered`]): how many gatherings are open, how much the
/// innermost holds, and how much the innermost miss keeps apart.
pub(super) struct Gathered {
    depth: usize,
    /// The innermost gathering's notes, reads and posed questions.
    held: [usize; 3],
    /// The innermost miss's notes, reads and tags.
    memo: [usize; 3],
}

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// Gather what a fact a search gathered, `tag`, waits on: a unit the walk ran as
    /// [`gather`](Self::gather) does, and a read unit's frontier.
    pub(super) fn gather_tag(&self, tag: Tag) {
        match tag {
            Tag::Ran(unit) => self.gather(unit),
            Tag::Read(read) => {
                let (unit, frontier) = self.read.borrow().units[read];
                self.note_frontier(frontier, unit.segment);
            }
        }
    }

    /// Gather what a fact the unit `tag` fixed waits on: nothing where `tag` is the unit running
    /// or one a refusal unwound, a running unit's gathering so far, an ended one's frontier.
    pub(super) fn gather(&self, tag: RanUnit) {
        if self.open.last() == Some(&tag) {
            // Nothing new to the unit running, and the unit's whole frontier to a later hit.
            self.in_miss(|miss| miss.tag(tag));
            return;
        }
        let state = &self.units[tag];
        match state.phase {
            Phase::Ended(frontier) => return self.note_frontier(frontier, state.id.segment),
            Phase::Unwound => return,
            Phase::Running => {}
        }
        let Some(at) = self.open.iter().position(|held| *held == tag) else {
            return;
        };
        self.in_miss(|miss| miss.tag(tag));
        let mut scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        let innermost = scopes.len() - 1;
        debug_assert!(at < innermost, "the innermost gathers nothing of itself");
        let (outer, inner) = scopes.split_at_mut(innermost);
        let (outer, inner) = (&outer[at], &mut inner[0]);
        #[cfg(test)]
        let before = inner.noted.len() + inner.reads.len();
        (inner.noted).extend(
            (outer.noted.iter())
                .copied()
                .filter(|noted| self.gathers(noted.unknown)),
        );
        // A read kept what lies at or above its cut; of that, what is still on the chain lies at
        // or above the innermost body on the chain enclosing the cut.
        inner.reads.extend(outer.reads.iter().map(|cut| Cut {
            frontier: cut.frontier,
            from: self.meet(cut.from),
        }));
        #[cfg(test)]
        super::count(|counts| counts.noted += inner.noted.len() + inner.reads.len() - before);
        self.scopes.set(scopes);
    }

    /// Whether `unknown` is gathered: of a shape on the chain.
    fn gathers(&self, unknown: Unknown) -> bool {
        (self.chain.iter()).any(|level| level.shape.segment() == unknown.segment)
    }

    /// The innermost body on the chain that is `segment` or encloses it, so a cut there lies on the
    /// chain of `segment`'s record. The chain is a root path: the root level is the program, which
    /// encloses every body, and each level the body enclosing the next, the levels above a callee's
    /// parent set aside while it is walked on demand.
    pub(super) fn meet(&self, mut segment: Segment) -> Segment {
        while self.level_of(segment).is_none() {
            segment = (self.shapes.parent(segment))
                .expect("the program encloses every body")
                .0;
        }
        segment
    }

    /// Add `unknowns` to the innermost gathering, each only named, unsorted: its frontier sorts
    /// and dedups it once, at `end`.
    pub(super) fn note(&self, unknowns: &[Unknown]) {
        if unknowns.is_empty() {
            return;
        }
        self.noting(unknowns.iter().copied().map(Noted::named));
    }

    /// Add `unknown` to the innermost gathering, open by `mark`: a judgement over it reached no
    /// answer that holds at every binding within its ends.
    pub(super) fn note_open(&self, unknown: Unknown, mark: OpenMark) {
        self.noting(std::iter::once(Noted {
            unknown,
            mark: Mark::Open(mark),
        }));
    }

    /// Hand `each` the unknowns `variable` is, read from `segment`: for a lexical variable the
    /// one homing its level, and for a [derived name](crate::scope::DerivedName) those of every
    /// variable its term reads, transitively, or the `:Module` binder whose carried type it is. A
    /// mark on a derived name is a mark on each name its term reads, and one on a path class's
    /// variable a mark on the module binder its paths read through. The read follows each derived
    /// name and class once ([`Visit`]).
    pub(super) fn each_unknown_of(
        &self,
        segment: Segment,
        variable: Variable,
        each: &mut dyn FnMut(Unknown),
    ) {
        self.unknowns_of(segment, variable, &mut bump_set(self.scratch), each);
    }

    /// [`each_unknown_of`](Self::each_unknown_of), past what `visited` holds. A derived name is
    /// read through its term's leaves ([`term_leaves`](Self::term_leaves)), each read from
    /// `segment` as the variable it stands for.
    pub(super) fn unknowns_of(
        &self,
        segment: Segment,
        variable: Variable,
        visited: &mut Visited<'_>,
        each: &mut dyn FnMut(Unknown),
    ) {
        match variable {
            Variable::Lexical { level, .. } => {
                self.leaf_unknowns(
                    segment,
                    TermLeaf::Level(LexicalLevel::of_node(level)),
                    visited,
                    each,
                );
            }
            Variable::Derived { term, .. } if visited.insert(Visit::Derived(segment, term)) => {
                for leaf in self.term_leaves(term).unwrap_or(&[]) {
                    self.leaf_unknowns(segment, *leaf, visited, each);
                }
            }
            Variable::Path { class, .. } => {
                self.leaf_unknowns(segment, TermLeaf::Class(class), visited, each);
            }
            _ => {}
        }
    }

    /// Hand `each` the unknowns `leaf`, read from `segment`, stands for: the one homing a level,
    /// a module binder and each source it crosses from, or the binders a class reads through.
    fn leaf_unknowns(
        &self,
        segment: Segment,
        leaf: TermLeaf,
        visited: &mut Visited<'_>,
        each: &mut dyn FnMut(Unknown),
    ) {
        match leaf {
            TermLeaf::Level(level) => {
                if let Some(unknown) = self.shapes.unknown_of_level(segment, level) {
                    each(unknown);
                }
            }
            // A capture crossing into code is its source wherever a binding binds that.
            TermLeaf::Carried(binder) => {
                let mut binder = Some(binder);
                while let Some(unknown) = binder {
                    each(unknown);
                    binder = self.shapes.crossed(unknown);
                }
            }
            TermLeaf::Class(class) => {
                if visited.insert(Visit::Class(segment, class)) {
                    self.class_binders(class, visited, each);
                }
            }
        }
    }

    /// What the term of the derived name `term` reads at its leaves, through the derived names it
    /// reads in turn, once each, memoized by id: what a term reads is the same wherever it is
    /// read, and terms share the terms they read. A carried name's leaf is its module binder.
    /// `None` where the store holds no such name; a term reading one is not kept, so a name laid
    /// later is read then.
    pub(super) fn term_leaves(&self, term: DerivedId) -> Option<&'p [TermLeaf]> {
        let Ok(leaves) = self.memoized_ref(
            |pass| &pass.term_leaves,
            term,
            |pass| Ok::<_, Infallible>(pass.read_term_leaves(term)),
        );
        leaves
    }

    /// [`term_leaves`](Self::term_leaves), worked out.
    fn read_term_leaves(&self, term: DerivedId) -> Missed<Option<&'p [TermLeaf]>> {
        let Some(name) = self.store.derived_name(term) else {
            return Missed::Pass(None);
        };
        #[cfg(test)]
        LEAVES_FILLED.with(|filled| filled.set(filled.get() + 1));
        let (mut leaves, mut whole) = (BumpVec::new_in(self.scratch), true);
        let mut push = |leaf| {
            if !leaves.contains(&leaf) {
                leaves.push(leaf);
            }
        };
        match name.term {
            DerivedTerm::Carried(carried) => push(TermLeaf::Carried(carried.binder())),
            _ => name.term.each_type(&mut |ty| {
                for variable in free_variables(self.types, self.scratch, ty) {
                    match variable {
                        Variable::Lexical { level, .. } => {
                            push(TermLeaf::Level(LexicalLevel::of_node(level)));
                        }
                        Variable::Path { class, .. } => push(TermLeaf::Class(class)),
                        Variable::Derived { term, .. } => match self.term_leaves(term) {
                            Some(read) => read.iter().for_each(|leaf| push(*leaf)),
                            None => whole = false,
                        },
                        _ => {}
                    }
                }
            }),
        }
        let leaves: &'p [TermLeaf] = crate::memory::collect(self.scratch, leaves.iter().copied());
        match whole {
            true => Missed::Keep(Some(leaves)),
            false => Missed::Pass(Some(leaves)),
        }
    }

    /// How far the walk has gathered: what [`ungather`](Self::ungather) drops back to.
    pub(super) fn gathered(&self) -> Gathered {
        let scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        let held = (scopes.last()).map_or([0; 3], |open| {
            [open.noted.len(), open.reads.len(), open.posed.len()]
        });
        let depth = scopes.len();
        self.scopes.set(scopes);
        let mut memo = [0; 3];
        self.in_miss(|miss| memo = [miss.noted.len(), miss.reads.len(), miss.tags.len()]);
        Gathered { depth, held, memo }
    }

    /// Drop what was gathered since `gathered`, so an attempt typed again gathers it once. A memo
    /// the attempt filled keeps what its miss gathered.
    pub(super) fn ungather(&self, gathered: Gathered) {
        let mut scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        scopes.truncate(gathered.depth);
        if let Some(open) = scopes.last_mut() {
            let [noted, reads, posed] = gathered.held;
            open.noted.truncate(noted);
            open.reads.truncate(reads);
            open.posed.truncate(posed);
        }
        self.scopes.set(scopes);
        self.in_miss(|miss| {
            let [noted, reads, tags] = gathered.memo;
            miss.noted.truncate(noted);
            miss.reads.truncate(reads);
            miss.tags.truncate(tags);
        });
    }

    /// Hand `each` what the innermost memo's miss keeps apart, where the unit it runs in is the
    /// innermost running: a unit the miss runs keeps its gathering to itself.
    fn in_miss(&self, each: impl FnOnce(&mut MemoGathering<'p, 'o>)) {
        let mut misses = self.misses.replace(BumpVec::new_in(self.scratch));
        if let Some(miss) = (misses.last_mut()).filter(|miss| miss.running == self.open.len()) {
            each(miss);
        }
        self.misses.set(misses);
    }

    /// Begin a memo's miss: keep apart what the unit running gathers until it ends.
    pub(super) fn open_miss(&self) {
        let mut misses = self.misses.replace(BumpVec::new_in(self.scratch));
        misses.push(MemoGathering {
            running: self.open.len(),
            noted: BumpVec::new_in(self.scratch),
            reads: BumpVec::new_in(self.scratch),
            tags: BumpVec::new_in(self.scratch),
        });
        self.misses.set(misses);
    }

    /// End the memo's miss begun last: what it gathered, laid as one frontier. A miss it ran inside
    /// holds it as a hit would, in one entry.
    pub(super) fn close_miss(&self) -> MemoKept<'p, 'o> {
        let mut misses = self.misses.replace(BumpVec::new_in(self.scratch));
        let mut miss = misses.pop().expect("a miss is running");
        self.misses.set(misses);
        debug_assert_eq!(
            miss.running,
            self.open.len(),
            "a miss ends in the unit it began in"
        );
        let unit = self.innermost();
        let frontier = Frontier::laid(self.lay, &mut miss.noted, &miss.reads);
        #[cfg(test)]
        super::count(|counts| {
            counts.frontier_entries += frontier.own().len() + frontier.reads().len();
        });
        let kept = MemoKept {
            frontier,
            segment: self.units[unit].id.segment,
            tags: miss.tags.leak(),
            #[cfg(test)]
            unit,
        };
        let cut = self.cut(kept.frontier, kept.segment);
        self.in_miss(|outer| {
            outer.reads.extend(cut);
            kept.tags.iter().for_each(|tag| outer.tag(*tag));
        });
        kept
    }

    /// End the memo's miss begun last, which keeps nothing: no hit reads what it gathered, so it is
    /// laid as no frontier, and a miss it ran inside holds it as it stands.
    fn pass_miss(&self) {
        let mut misses = self.misses.replace(BumpVec::new_in(self.scratch));
        let miss = misses.pop().expect("a miss is running");
        self.misses.set(misses);
        self.in_miss(|outer| {
            outer.noted.extend(miss.noted);
            outer.reads.extend(miss.reads);
            miss.tags.iter().for_each(|tag| outer.tag(*tag));
        });
    }

    /// End the miss begun last, which came to `missed`: its value, filed in `table` at `key` beside
    /// what the miss gathered where it is to be kept.
    fn end_miss<K: Eq + Hash, V: Copy, E>(
        &self,
        table: &WalkMemo<'p, 'o, K, V>,
        key: K,
        missed: Result<Missed<V>, E>,
    ) -> Result<V, E> {
        let value = match missed {
            Ok(Missed::Keep(value)) => value,
            Ok(Missed::Pass(value)) => {
                self.pass_miss();
                return Ok(value);
            }
            Err(error) => {
                self.pass_miss();
                return Err(error);
            }
        };
        let kept = self.close_miss();
        #[cfg(test)]
        if table.name().is_some_and(MemoName::pure) {
            assert!(
                kept.frontier.is_empty() && kept.tags.is_empty(),
                "a pure memo's miss gathers nothing: {:?}",
                table.name()
            );
        }
        table.file(key, value, kept);
        Ok(value)
    }

    /// Gather what reading a memo's entry kept beside `kept` reads: what its miss gathered.
    pub(super) fn replay(&self, kept: MemoKept<'p, 'o>) {
        #[cfg(test)]
        if let Some(name) = super::super::memo::last_read()
            && kept.unit != self.innermost()
        {
            super::count(|counts| counts.hits_across_units[name as usize] += 1);
        }
        self.note_frontier(kept.frontier, kept.segment);
        kept.tags.iter().for_each(|tag| self.gather(*tag));
    }

    /// What `table` keeps at `key`, or what `miss` works out there: a hit gathers what its miss
    /// gathered.
    pub(super) fn memoized<K: Copy + Eq + Hash, V: Copy, E>(
        &mut self,
        table: impl Fn(&Self) -> &WalkMemo<'p, 'o, K, V>,
        key: K,
        miss: impl FnOnce(&mut Self) -> Result<Missed<V>, E>,
    ) -> Result<V, E> {
        if let Some((value, kept)) = table(self).hit(&key) {
            self.replay(kept);
            return Ok(value);
        }
        self.open_miss();
        let missed = miss(self);
        self.end_miss(table(self), key, missed)
    }

    /// [`memoized`](Self::memoized), where the miss only reads the walk.
    pub(super) fn memoized_ref<K: Copy + Eq + Hash, V: Copy, E>(
        &self,
        table: impl Fn(&Self) -> &WalkMemo<'p, 'o, K, V>,
        key: K,
        miss: impl FnOnce(&Self) -> Result<Missed<V>, E>,
    ) -> Result<V, E> {
        if let Some((value, kept)) = table(self).hit(&key) {
            self.replay(kept);
            return Ok(value);
        }
        self.open_miss();
        let missed = miss(self);
        self.end_miss(table(self), key, missed)
    }

    /// What `table` keeps at `key`, gathered as a hit gathers it, for a reader that cannot work it
    /// out: the entry is state to it, so a cold load reads it too.
    pub(super) fn kept<K: Eq + Hash, V: Copy>(
        &self,
        table: &WalkMemo<'p, 'o, K, V>,
        key: &K,
    ) -> Option<V> {
        let (value, kept) = table.held(key)?;
        self.replay(kept);
        Some(value)
    }

    /// The questions the innermost gathering's unit posed, laid through `lay` in order.
    pub(super) fn posed<'to>(&self, lay: impl Lays<'to>) -> &'to [Posed<'to>] {
        let scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        let posed = (scopes.last()).map_or(&[][..], |open| {
            lay.fill(open.posed.len(), |at| open.posed[at].laid(lay))
        });
        self.scopes.set(scopes);
        posed
    }

    /// Take the questions the innermost gathering's unit posed, leaving it none.
    pub(super) fn take_posed(&self) -> BumpVec<'p, Posed<'p>> {
        let mut scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        let posed = (scopes.last_mut())
            .map(|open| std::mem::replace(&mut open.posed, BumpVec::new_in(self.scratch)));
        self.scopes.set(scopes);
        posed.unwrap_or_else(|| BumpVec::new_in(self.scratch))
    }

    /// Add `posed` to the innermost gathering's questions: a seed's are its entry unit's.
    pub(super) fn repose(&self, posed: BumpVec<'p, Posed<'p>>) {
        let mut scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        if let Some(open) = scopes.last_mut() {
            open.posed.extend(posed);
        }
        self.scopes.set(scopes);
    }

    /// Add each of `noted` the walk gathers to the innermost gathering.
    fn noting(&self, noted: impl Iterator<Item = Noted>) {
        let mut scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        if let Some(open) = scopes.last_mut() {
            let before = open.noted.len();
            open.noted
                .extend(noted.filter(|noted| self.gathers(noted.unknown)));
            let taken = &open.noted[before..];
            self.in_miss(|miss| miss.noted.extend_from_slice(taken));
            #[cfg(test)]
            super::count(|counts| counts.noted += taken.len());
        }
        self.scopes.set(scopes);
    }

    /// Add a read of `frontier`, the ended record of a unit or the closing of `segment`, to the
    /// innermost gathering, cut to the chain: one entry however many unknowns it holds.
    pub(super) fn note_frontier(&self, frontier: Frontier<'o>, segment: Segment) {
        let Some(cut) = self.cut(frontier, segment) else {
            return;
        };
        let mut scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        if let Some(open) = scopes.last_mut() {
            open.reads.push(cut);
            self.in_miss(|miss| miss.reads.push(cut));
            #[cfg(test)]
            super::count(|counts| counts.noted += 1);
        }
        self.scopes.set(scopes);
    }

    /// The read of `frontier`, a record of `segment`, cut to the chain: `None` where the cut keeps
    /// nothing.
    fn cut(&self, frontier: Frontier<'o>, segment: Segment) -> Option<Cut<'o>> {
        if frontier.is_empty() {
            return None;
        }
        let cut = Cut {
            frontier,
            from: self.meet(segment),
        };
        cut.keeps_any().then_some(cut)
    }

    /// Drop each unknown `shape` declares from the innermost gathering, as `shape` leaves the
    /// chain: a read cut at or inside `shape` is cut at its encloser instead.
    pub(super) fn leave(&self, shape: &BodyShape<'graph>) {
        let segment = shape.segment();
        let parent = self.shapes.parent(segment).map(|(parent, _)| parent);
        let drop = |noted: &mut BumpVec<'p, Noted>, reads: &mut BumpVec<'p, Cut<'o>>| {
            noted.retain(|noted| noted.unknown.segment != segment);
            // Only a cut inside `shape`: one at a body set aside beside it, while a callee is
            // walked on demand, may hold a lower segment without lying inside it.
            reads.retain_mut(|cut| match self.shapes.encloses(segment, cut.from) {
                false => true,
                true => parent.inspect(|parent| cut.from = *parent).is_some(),
            });
        };
        let mut scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        if let Some(open) = scopes.last_mut() {
            drop(&mut open.noted, &mut open.reads);
        }
        self.scopes.set(scopes);
        self.in_miss(|miss| drop(&mut miss.noted, &mut miss.reads));
    }

    /// The unknown the slot `slot` of the shape at `level` is.
    pub(super) fn unknown_at(&self, level: ChainLevel, slot: Slot) -> Unknown {
        Unknown {
            segment: self.chain[level].shape.segment(),
            at: Address::Slot(slot),
        }
    }

    /// Whether a unit of `shape` types `slot` as a member of a component of value binders.
    pub(super) fn component_types(&self, shape: &BodyShape<'graph>, slot: Slot) -> bool {
        let index = shape.component_index(slot);
        let component = &shape.components()[index.index()];
        // A component's unit, where it has one, is the unit its members bind at.
        let unit = shape.unit_of_slot(component.members[0]).run_index();
        shape.declarations(component.members[0]).is_none()
            && unit.is_some_and(|unit| {
                shape.units()[unit].work == crate::scope::UnitWork::Component(index)
            })
    }

    /// The chain level `segment` sits at, where it is on the chain.
    pub(super) fn level_of(&self, segment: Segment) -> Option<ChainLevel> {
        (self.chain).position_from_innermost(|level| level.shape.segment() == segment)
    }

    /// The record of `unit` as the walk has it, its frontier gathered: `None` where it is not
    /// written.
    pub(super) fn record_of(&self, unit: UnitId) -> Option<&'o UnitFacts<'o>> {
        let (facts, frontier) = self.store.fact(unit)?;
        self.note_frontier(frontier, unit.segment);
        Some(facts)
    }

    /// The record of `unit` the store holds, beside the tag a read of one of its facts gathers:
    /// one per unit, made at its first read. For a unit the walk does not run.
    pub(super) fn read_unit(&self, unit: UnitId) -> Option<(Tag, &'o UnitFacts<'o>)> {
        let (facts, frontier) = self.store.fact(unit)?;
        Some((self.read_tag(unit, frontier), facts))
    }

    /// The tag a read of `frontier`, the record of `unit`, gathers: made at its first read.
    fn read_tag(&self, unit: UnitId, frontier: Frontier<'o>) -> Tag {
        let mut read = self.read.borrow_mut();
        let read_unit = match read.tags.get(&unit) {
            Some(read_unit) => *read_unit,
            None => {
                let read_unit = read.units.push(unit, frontier);
                read.tags.insert(unit, read_unit);
                read_unit
            }
        };
        Tag::Read(read_unit)
    }

    /// The state of `unit` in this walk, where it ran it.
    fn state_of(&self, unit: UnitId) -> Option<(RanUnit, &super::UnitState<'p, 'o>)> {
        let tag = *self.started.get(&unit)?;
        Some((tag, &self.units[tag]))
    }

    /// The birth facts of `body`, a callable or a quote's code, its unit's frontier gathered.
    pub(super) fn born(&self, body: Segment) -> Option<Born<'o>> {
        let unit = self.shapes.birth_unit(body)?;
        if let Some((tag, state)) = self.state_of(unit)
            && let Some((_, born)) = state.born.iter().find(|(held, _)| *held == body)
        {
            self.gather(tag);
            return Some(*born);
        }
        let facts = self.record_of(unit)?;
        facts.born.get(body).map(|(_, born)| *born)
    }

    /// Read `read` off the facts the unit that ran `segment`, an inline body off the chain, keeps
    /// of it — its signature — its frontier gathered.
    pub(super) fn inline_facts<R>(
        &self,
        segment: Segment,
        read: impl FnOnce(&Typed<'o>) -> R,
    ) -> Option<R> {
        let unit = self.shapes.birth_unit(segment)?;
        if let Some((tag, state)) = self.state_of(unit)
            && let Some((_, typed)) = state.typed.iter().rev().find(|(held, _)| *held == segment)
        {
            self.gather(tag);
            return Some(read(typed));
        }
        let facts = self.record_of(unit)?;
        facts.typed.get(segment).map(|(_, typed)| read(typed))
    }

    /// Read `read` off the facts of `segment`, a body off the chain, that `unit` of it fixed, its
    /// frontier gathered.
    fn owner_facts<R>(
        &self,
        segment: Segment,
        unit: UnitId,
        read: impl FnOnce(&Typed<'o>) -> R,
    ) -> Option<R> {
        let facts = self.record_of(unit)?;
        facts.typed.get(segment).map(|(_, typed)| read(typed))
    }

    /// Read `read` off the facts of `segment` off the chain that hold a fact at `slot`.
    pub(super) fn off_chain_slot<R>(
        &self,
        segment: Segment,
        slot: Slot,
        read: impl FnOnce(&Typed<'o>) -> R,
    ) -> Option<R> {
        self.owner_facts(segment, self.shapes.slot_unit(segment, slot), read)
    }

    /// The static type of the binder at `slot` of the shape at `level`, as the walk has it now,
    /// gathered as its giver says where it is a module binder.
    pub(super) fn binder_at(&self, level: ChainLevel, slot: Slot) -> Bound<'o> {
        let bound = self.chain[level].tables.binder(slot, self);
        if let Some(unknown) = self.module_unknown(level, slot, bound) {
            self.note_module(unknown);
        }
        bound
    }

    /// The static type of the part held in place at `site` of the shape at `level`, its content
    /// gathered as [`binder_at`](Self::binder_at) gathers a binder's: `[Never, Any]` where the
    /// walk holds no part there.
    pub(super) fn held_holding(&self, level: ChainLevel, site: Site) -> Bound<'o> {
        let at = &self.chain[level];
        let Some(typed) = at.tables.held_part(site, self) else {
            return Bound::Type(crate::values::unknown());
        };
        let binder = crate::scope::Binder {
            body: at.shape.segment(),
            at: BinderAt::Held(site),
        };
        if self.holds_module(typed) {
            self.note_module(binder.unknown());
        }
        Bound::Type(typed)
    }

    /// Gather the module binder `unknown`, a binder of a shape on the chain, as its giver says: by
    /// itself where the run binds it, at its body's entry or its statement; by the names its tree
    /// reads through where those give its content; and not at all where the text does, or its
    /// unit has not settled it: that unit is still running around the read, and notes it as it
    /// settles it.
    pub(super) fn note_module(&self, unknown: Unknown) {
        match self.giver_ungathered(unknown) {
            None | Some(Giver::Text(_)) => {}
            Some(Giver::Through(tree)) => self.note_named_of(tree),
            Some(Giver::Entry(_) | Giver::Statement(_)) => self.note_named_unknown(unknown),
        }
    }

    /// Whether `typed`, the static type of the module binder `unknown` whose content tree is
    /// `tree`, is one point written over names a binding closes as a fresh load with that binding
    /// declared types the binder: type names, and of the module binders, the binder, a holder of
    /// its tree, or a name its tree reads through.
    pub(super) fn exact_over_read(
        &self,
        unknown: Unknown,
        typed: Interval,
        tree: Tree<'o>,
    ) -> bool {
        // Not spelled as one type: no (widens).
        if judge::spelled_point(typed).is_none() {
            return false;
        }
        let mut read = BumpVec::new_in(self.scratch);
        read.push(unknown);
        self.leaf_names(tree, &mut |name| read.push(name));
        // Every holder of the binder's tree holds its content: a binding of one gives the others.
        let mut holders = BumpVec::new_in(self.scratch);
        self.holders_of(unknown.segment, tree.identity(), &mut |holder, tag| {
            holders.push((holder.unknown(), tag));
            false
        });
        let upper = DeclaredType::Type(typed.upper);
        (free_variables(self.types, self.scratch, upper).iter()).all(|variable| {
            let mut names = 0;
            let mut within = true;
            self.each_unknown_of(unknown.segment, *variable, &mut |name| {
                names += 1;
                let holder = holders.iter().find(|(holder, _)| *holder == name);
                if let Some((_, tag)) = holder {
                    self.gather(*tag);
                }
                within &= holder.is_some() || read.contains(&name) || !self.is_module_binder(name);
            });
            names > 0 && within
        })
    }

    /// Gather `binder`, of the shape at `level`, named where a content tree holds a leaf on it: a
    /// module binder whose content a binding gives the tree by tree substitution.
    pub(super) fn note_leaf(&self, level: ChainLevel, binder: crate::scope::Binder) {
        if let Some(unknown) = self.chain_module_at(level, binder) {
            self.note_named_unknown(unknown);
        }
    }

    /// Gather named each name [`leaf_names`](Self::leaf_names) hands out for `tree` that the binding
    /// leaves unbound: a binding of it substitutes the tree.
    pub(super) fn note_named_of(&self, tree: Tree<'o>) {
        let mut named = BumpVec::new_in(self.scratch);
        self.leaf_names(tree, &mut |unknown| {
            if !named.contains(&unknown) {
                named.push(unknown);
            }
        });
        self.noting(named.into_iter().map(Noted::named));
    }

    /// Hand `each` the names a read of `tree`, a module's content tree, reads through: each module
    /// binder of the chain a leaf is on, and what decides each call leaf
    /// ([`call_unknowns`](Self::call_unknowns)). Nothing for a closed tree.
    pub(super) fn leaf_names(&self, tree: Tree<'o>, each: &mut dyn FnMut(Unknown)) {
        self.leaf_names_past(tree, &mut bump_set(self.scratch), each);
    }

    /// [`leaf_names`](Self::leaf_names), past what `visited` holds.
    pub(super) fn leaf_names_past(
        &self,
        tree: Tree<'o>,
        visited: &mut Visited<'_>,
        each: &mut dyn FnMut(Unknown),
    ) {
        for binder in self.leaf_binders(tree) {
            if let Some(unknown) = self.chain_module(*binder) {
                each(unknown);
            }
        }
        self.call_unknowns(&tree, visited, each);
    }

    /// Whether `unknown` is a module binder of the chain.
    fn is_module_binder(&self, unknown: Unknown) -> bool {
        let Address::Slot(slot) = unknown.at else {
            return false;
        };
        let binder = crate::scope::Binder::at_slot(unknown.segment, slot);
        self.chain_module(binder).is_some()
    }

    /// The unknown of `binder`, where it is a module binder of the chain.
    pub(super) fn chain_module(&self, binder: crate::scope::Binder) -> Option<Unknown> {
        self.chain_module_at(self.level_of(binder.body)?, binder)
    }

    /// The unknown of `binder`, of the shape at `level`, where it is a module binder. Read without
    /// gathering it, since its caller notes a module binder, and the note is the read. One that is
    /// none, as the walk has it now, is noted nowhere, so the unit that fixed its type is gathered.
    fn chain_module_at(&self, level: ChainLevel, binder: crate::scope::Binder) -> Option<Unknown> {
        let tables = &self.chain[level].tables;
        match binder.at {
            BinderAt::Slot(slot) => {
                let unknown = self.module_unknown(level, slot, tables.binder_ungathered(slot));
                if unknown.is_none() {
                    tables.binder(slot, self);
                }
                unknown
            }
            BinderAt::Held(site) => {
                if !tables.holds_part(site) {
                    return None;
                }
                let (typed, _) = tables.part_ungathered(site)?;
                if !self.holds_module(typed) {
                    tables.held_part(site, self);
                    return None;
                }
                Some(binder.unknown())
            }
        }
    }

    /// Whether a binding of the names [`leaf_names`](Self::leaf_names) hands out gives `tree`'s
    /// content whole: an open tree reading some such name, each of whose leaves is a call or on a
    /// module binder of the chain, read in the run being typed.
    pub(super) fn named_through(&self, tree: Tree<'o>) -> bool {
        let mut names = false;
        self.leaf_names(tree, &mut |_| names = true);
        matches!(tree.identity(), Identity::Open(_)) && names && self.leaves_named(tree)
    }

    /// Whether every leaf of `tree` is one [`leaf_names`](Self::leaf_names) names.
    fn leaves_named(&self, tree: Tree<'o>) -> bool {
        use crate::scope::{Leaf, Reach};
        !tree.reach(|tree| match *tree {
            _ if tree.closed() => Reach::Skip,
            Tree::Leaf(Leaf::Bound {
                binder,
                within: None,
                ..
            }) => match self.chain_module(binder) {
                Some(_) => Reach::Skip,
                None => Reach::Stop,
            },
            Tree::Leaf(Leaf::Bound { .. } | Leaf::Unnamed(_)) => Reach::Stop,
            _ => Reach::Enter,
        })
    }

    /// Each binder a leaf of `tree` reads in the run being typed, once, memoized by identity: a
    /// tree shares its subtrees, so a chain of views over one leaf reads it once.
    pub(super) fn leaf_binders(&self, tree: Tree<'o>) -> &'p [crate::scope::Binder] {
        if tree.closed() {
            return &[];
        }
        let Ok(binders) = self.memoized_ref(
            |pass| &pass.leaf_binders,
            tree.identity(),
            |pass| Ok::<_, Infallible>(Missed::Keep(pass.read_leaf_binders(tree))),
        );
        binders
    }

    /// [`leaf_binders`](Self::leaf_binders), worked out.
    fn read_leaf_binders(&self, tree: Tree<'o>) -> &'p [crate::scope::Binder] {
        let mut binders = BumpVec::new_in(self.scratch);
        if let Tree::Leaf(crate::scope::Leaf::Bound {
            binder,
            within: None,
            ..
        }) = tree
        {
            binders.push(binder);
        }
        tree.subtrees(&mut |subtree| {
            for binder in self.leaf_binders(*subtree) {
                if !binders.contains(binder) {
                    binders.push(*binder);
                }
            }
        });
        crate::memory::collect(self.scratch, binders.iter().copied())
    }

    /// Gather `unknown` named: a fact the walk wrote over it closes under a binding of it.
    pub(super) fn note_named_unknown(&self, unknown: Unknown) {
        self.noting(std::iter::once(Noted::named(unknown)));
    }

    /// Note named each lexical variable the types `visit` hands out hold, each read from
    /// `segment`: a record names them, so a binding of one reads it closed.
    pub(super) fn note_named(
        &self,
        segment: Segment,
        visit: impl FnOnce(&mut dyn FnMut(DeclaredType<Parametric>)),
    ) {
        let mut named = BumpVec::new_in(self.scratch);
        visit(&mut |ty| {
            for variable in free_variables(self.types, self.scratch, ty) {
                self.each_unknown_of(segment, variable, &mut |unknown| {
                    named.push(Noted::named(unknown));
                });
            }
        });
        self.noting(named.into_iter());
    }

    /// Log that the unit `tag` wrote at `wrote` in the shape at `level`, where that shape is the
    /// unit's own body: its record lays what it wrote.
    fn wrote(&mut self, level: ChainLevel, tag: RanUnit, wrote: Wrote) {
        let segment = self.chain[level].shape.segment();
        let owner = self.owner_of(tag);
        let state = &mut self.units[owner];
        if state.id.segment == segment {
            state.wrote.push(wrote);
        }
    }

    /// Fix the static type of the binder at `slot` of the shape at `level`.
    pub(super) fn set_binder(&mut self, level: ChainLevel, slot: Slot, bound: Bound<'o>) {
        let tag = self.open.last().copied();
        let wrote = self.chain[level].tables.set_binder(slot, bound, tag);
        if let Some(tag) = tag {
            self.wrote(level, tag, wrote);
        }
    }

    /// The static type of statement `index` of the shape at `level`, as the walk has it now.
    pub(super) fn statement_at(&self, level: ChainLevel, index: usize) -> Interval {
        let typed = self.chain[level].tables.statement(index, self);
        typed.unwrap_or_else(crate::values::unknown)
    }

    /// The static type of the last statement of the shape at `level`, where it has one.
    pub(super) fn last_statement(&self, level: ChainLevel) -> Option<Interval> {
        let last = self.chain[level].shape.body().len().checked_sub(1)?;
        Some(self.statement_at(level, last))
    }

    /// The static type of the last statement of `body`, a body off the chain whose walk has ended,
    /// where it has one.
    pub(super) fn returned_by(&self, body: &BodyShape<'graph>) -> Option<Interval> {
        let last = body.body().len().checked_sub(1)?;
        let unit = UnitId {
            segment: body.segment(),
            unit: body.unit_of_statement(last),
        };
        self.owner_facts(body.segment(), unit, |typed| {
            typed.statements.get(last as u32).map(|(_, typed)| *typed)
        })?
    }

    /// Fix the static type of statement `index` of the shape at `level`.
    pub(super) fn set_statement(&mut self, level: ChainLevel, index: usize, typed: Interval) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.set_statement(index, typed, tag);
        self.wrote(level, tag, wrote);
    }

    /// The static type the walk recorded for the part at `site` of the shape at `level`, its
    /// latest where it recorded more than one.
    pub(super) fn part_type(&self, level: ChainLevel, site: Site) -> Option<Interval> {
        self.chain[level].tables.part(site, self)
    }

    /// Record the static type of the part at `site` of the shape at `level`.
    pub(super) fn record_part(&mut self, level: ChainLevel, site: Site, typed: Interval) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.record_part(site, typed, tag);
        self.wrote(level, tag, wrote);
    }

    /// What the walk fixed about the keyworded use at `index` of the shape at `level`.
    pub(super) fn use_at(&self, level: ChainLevel, index: usize) -> UseStatics<'o> {
        self.chain[level].tables.use_at(index, self)
    }

    /// Fix the narrowing of the keyworded use at `index` of the shape at `level`.
    pub(super) fn set_narrowing(
        &mut self,
        level: ChainLevel,
        index: usize,
        narrowing: Narrowing<'o>,
    ) {
        let tag = self.innermost();
        let wrote = self.chain[level]
            .tables
            .set_narrowing(index, narrowing, tag);
        self.wrote(level, tag, wrote);
    }

    /// Record what an answer selects among at the keyworded use at `index` of the shape at
    /// `level`.
    pub(super) fn set_undecided(
        &mut self,
        level: ChainLevel,
        index: usize,
        undecided: &'o crate::scope::Selection<'o>,
    ) {
        let tag = self.innermost();
        let wrote = self.chain[level]
            .tables
            .set_undecided(index, undecided, tag);
        self.wrote(level, tag, wrote);
    }

    /// Fix the contributions of the keyworded use at `index` of the shape at `level`.
    pub(super) fn set_contributions(
        &mut self,
        level: ChainLevel,
        index: usize,
        contributions: &'o [Contribution<'o>],
    ) {
        let tag = self.innermost();
        let wrote = self.chain[level]
            .tables
            .set_contributions(index, contributions, tag);
        self.wrote(level, tag, wrote);
    }

    /// The point each variable of the candidate selected at the use at `site` of the shape at
    /// `level` solves to, where the walk selected one there.
    pub(super) fn selection_at(&self, level: ChainLevel, site: Site) -> Option<Points<'o>> {
        let at = &self.chain[level];
        let index = at.shape.candidate_lists().position(site);
        at.tables.selection(site, index, self)
    }

    /// Record the points the candidate selected at the use at `site` solves to.
    pub(super) fn record_selection(&mut self, level: ChainLevel, site: Site, points: Points<'o>) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.record_selection(site, points, tag);
        self.wrote(level, tag, wrote);
    }

    /// Record what the selected use at `site` fixes of its callee's names.
    pub(super) fn record_traced(&mut self, level: ChainLevel, site: Site, traced: Traced<'o>) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.record_traced(site, traced, tag);
        self.wrote(level, tag, wrote);
    }

    /// Record the content tree of the view the `:|` at `site` builds.
    pub(super) fn record_view_tree(&mut self, level: ChainLevel, site: Site, tree: &'o Tree<'o>) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.record_view_tree(site, tree, tag);
        self.wrote(level, tag, wrote);
        self.hold_view(self.chain[level].shape.segment(), site, tree, tag);
    }

    /// Record the picks of the view the `:|` at `site` builds.
    pub(super) fn record_picks(&mut self, level: ChainLevel, site: Site, picks: &'o [Pick<'o>]) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.record_picks(site, picks, tag);
        self.wrote(level, tag, wrote);
    }

    /// Write `giver` for the binder at `address` of the shape at `level`, as the unit `tag` decided
    /// it.
    pub(super) fn write_giver(
        &mut self,
        level: ChainLevel,
        address: Address,
        giver: Giver<'o>,
        tag: RanUnit,
    ) {
        let wrote = self.chain[level].tables.write_giver(address, giver, tag);
        self.wrote(level, tag, wrote);
    }

    /// Record that the ascription or annotated binder's type part at `site` is settled.
    pub(super) fn record_settled(&mut self, level: ChainLevel, site: Site) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.record_settled(site, tag);
        self.wrote(level, tag, wrote);
    }

    /// Record a minting site of the shape at `level`.
    pub(super) fn record_minting(&mut self, level: ChainLevel, site: Site) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.record_minting(site, tag);
        self.wrote(level, tag, wrote);
    }

    /// Record what the walk fixed where a quantified function is read at `site`.
    pub(super) fn record_instance_read(
        &mut self,
        level: ChainLevel,
        site: Site,
        read: InstanceRead<'o>,
    ) {
        let tag = self.innermost();
        let wrote = self.chain[level]
            .tables
            .record_instance_read(site, read, tag);
        self.wrote(level, tag, wrote);
    }

    /// Lay `question`, a rule decided at a site, in the record of the unit writing there: one per
    /// site and rule, the last laid standing.
    pub(super) fn lay_question(&mut self, question: SiteQuestion<'o>) {
        let owner = self.owner_of(self.innermost());
        let questions = &mut self.units[owner].questions;
        questions.retain(|held| held.key() != question.key());
        questions.push(question);
    }

    /// Record a call by name's contributions by its argument part's site.
    pub(super) fn record_named(
        &mut self,
        level: ChainLevel,
        site: Site,
        contributions: &'o [Contribution<'o>],
    ) {
        let tag = self.innermost();
        let wrote = self.chain[level]
            .tables
            .record_named(site, contributions, tag);
        self.wrote(level, tag, wrote);
    }

    /// Record what the retype at `site` re-stamps at.
    pub(super) fn record_retype(&mut self, level: ChainLevel, site: Site, retype: Restamp) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.record_retype(site, retype, tag);
        self.wrote(level, tag, wrote);
    }

    /// Record what the load fixed about the arms of the `MATCH` whose node sits at `site`.
    pub(super) fn record_arms(&mut self, level: ChainLevel, site: Site, arms: Arms<'o>) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.record_arms(site, arms, tag);
        self.wrote(level, tag, wrote);
    }

    /// Record the route of the tail call whose node sits at `site`.
    pub(super) fn record_route(&mut self, level: ChainLevel, site: Site, route: Route<'o>) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.record_route(site, route, tag);
        self.wrote(level, tag, wrote);
    }

    /// The type the walk fixed for the type expression at `site` of `shape`.
    pub(super) fn type_cell(&self, shape: &BodyShape<'graph>, site: Site) -> StaticType<'o> {
        let segment = shape.segment();
        if let Some(level) = self.level_of(segment) {
            let typed = self.chain[level].tables.expression(site, self);
            return typed.unwrap_or(Static::Unknown);
        }
        let expressions = shape.type_expressions();
        let statement = (expressions.binary_search_by_key(&site, |expression| expression.site))
            .ok()
            .map(|at| expressions[at].statement);
        let read = |facts: &Typed<'o>| facts.expressions.get(site).map(|(_, typed)| *typed);
        let typed = statement.and_then(|statement| {
            let unit = self.shapes.running(segment, statement);
            self.owner_facts(segment, unit, read).flatten()
        });
        typed.unwrap_or(Static::Unknown)
    }

    /// Fix the type of the type expression at `site` of the shape at `level`.
    pub(super) fn set_expression(&mut self, level: ChainLevel, site: Site, typed: StaticType<'o>) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.set_expression(site, typed, tag);
        self.wrote(level, tag, wrote);
    }

    /// The declaration the walk fixed for the type binder at `slot` of `shape`, and the binder
    /// itself where it is unknown.
    pub(super) fn declared_cell(&self, shape: &BodyShape<'graph>, slot: Slot) -> StaticType<'o> {
        let segment = shape.segment();
        let typed = match self.level_of(segment) {
            Some(level) => self.chain[level].tables.declared(slot, self),
            None => (self.off_chain_slot(segment, slot, |facts| {
                facts.declared.get(slot).map(|(_, typed)| *typed)
            }))
            .flatten(),
        }
        .unwrap_or(Static::Unknown);
        // A rigid declaration is read over the names it reads, which its reader gathers.
        if shape.declarations(slot).is_some() && matches!(typed, Static::Unknown) {
            self.note(&[Unknown {
                segment,
                at: Address::Slot(slot),
            }]);
        }
        typed
    }

    /// Fix the declaration of the type binder at `slot` of the shape at `level`.
    pub(super) fn set_declared(&mut self, level: ChainLevel, slot: Slot, typed: StaticType<'o>) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.set_declared(slot, typed, tag);
        self.wrote(level, tag, wrote);
    }

    /// The entry the walk fixed for the registration at `slot` of `shape`.
    pub(super) fn registered_cell(
        &self,
        shape: &BodyShape<'graph>,
        slot: Slot,
    ) -> StaticRegistered<'o> {
        let segment = shape.segment();
        match self.level_of(segment) {
            Some(level) => self.chain[level].tables.registered(slot, self),
            None => (self.off_chain_slot(segment, slot, |facts| {
                facts.registered.get(slot).map(|(_, typed)| *typed)
            }))
            .flatten(),
        }
        .unwrap_or(Static::Unknown)
    }

    /// Fix the entry of the registration at `slot` of the shape at `level`.
    pub(super) fn set_registered(
        &mut self,
        level: ChainLevel,
        slot: Slot,
        typed: StaticRegistered<'o>,
    ) {
        let tag = self.innermost();
        let wrote = self.chain[level].tables.set_registered(slot, typed, tag);
        self.wrote(level, tag, wrote);
    }

    /// The type the walk fixed for the callable body `body`.
    pub(super) fn callable_cell(&self, body: &BodyShape<'graph>) -> StaticCallable<'o> {
        self.born(body.segment())
            .map_or(Static::Unknown, |born| born.callable)
    }

    /// Record the birth facts of `body`, a callable the unit running births.
    pub(super) fn set_born(&mut self, body: Segment, born: Born<'o>) {
        let tag = self.innermost();
        let state = &mut self.units[tag];
        match (state.born.iter_mut()).find(|(held, _)| *held == body) {
            Some((_, held)) => *held = born,
            None => state.born.push((body, born)),
        }
    }

    /// The parameters and return of `callable`'s function type as its body reads it, its own group
    /// instantiated at `levels`: `None` where the walk did not type the callable.
    pub(super) fn function_in_body(
        &self,
        callable: StaticCallable<'o>,
        levels: &[Parametric],
    ) -> Option<(Record<'tier, Parametric>, Parametric)> {
        // A callable's own type is a function, never a variable.
        let ktype = in_body_of(callable, levels, self.types, self.scratch)?;
        match judge::node_unless_variable(self.types, ktype) {
            Some(TypeNode::KFunction { params, ret }) => Some((params, ret)),
            _ => None,
        }
    }

    /// The `part` of the function type of the callable body `body` as its body reads it, its own
    /// group at its group levels — each a lexical variable of one of its own `FOR ALL` names, which
    /// the read gathers where the part names it: `None` where the walk did not type the callable.
    pub(super) fn body_type(&self, body: &BodyShape<'graph>, part: Part) -> Option<Parametric> {
        let born = self.born(body.segment())?;
        // A bound over an encloser's names is read at its upper end, as its own levels are.
        let callable = born.callable;
        let map = match callable {
            Static::Closed(callable) => callable.quantifier_map,
            Static::Rigid { value, .. } => value.quantifier_map,
            Static::Unknown => return None,
        };
        let (types, scratch) = (self.types, self.scratch);
        let (params, ret) = self.function_in_body(callable, born.levels)?;
        let read = match part {
            Part::Return => ret,
            Part::Parameter(name) => params.get(name)?,
        };
        let mut named = BumpVec::new_in(scratch);
        // Which of its own levels the part names: a scan, which reads no end.
        judge::read_points(types, scratch, read, Side::Above, &mut |variable| {
            if let Variable::Lexical { level, .. } = variable {
                named.push(LexicalLevel::of_node(level));
            }
            None
        });
        // Each of its own names the part reads is gathered.
        for (name, index) in map.iter() {
            let level = (born.levels.get(index)).map(|at| judge::own_variable(types, *at));
            let Some(TypeNode::Lexical { level, .. }) = level else {
                continue;
            };
            if named.contains(&LexicalLevel::of_node(level))
                && let Some((slot, _)) = body.slot(BinderSymbol::Type(name))
            {
                let unknown = Unknown {
                    segment: body.segment(),
                    at: Address::Slot(slot),
                };
                self.note(&[unknown]);
            }
        }
        Some(read)
    }

    /// The `part` of the function type of the callable body at `level` as its body reads it: its
    /// own group instantiated at its group levels, its paths read through their resolutions.
    /// `None` where the walk did not type the callable, or a path it reads is not resolved.
    pub(super) fn in_body(&self, level: ChainLevel, part: Part) -> Option<Parametric> {
        let shape = self.chain[level].shape;
        let read = self.body_type(shape, part)?;
        match self.callable_cell(shape) {
            typed @ Static::Rigid { variables, .. } if typed.over_paths() => {
                self.through_paths(read, variables)
            }
            _ => Some(read),
        }
    }

    /// The solution the callable body `body` is born instantiated at, where the walk fixed one.
    pub(super) fn born_instance(&self, body: &BodyShape<'graph>) -> Option<InstanceRead<'o>> {
        self.born(body.segment())?.instance
    }

    /// Fix the solution the callable body `body` is born instantiated at, in the unit birthing it:
    /// one, or the one its encloser's use's answer takes ([`InstanceRead::OfUse`]).
    pub(super) fn fix_born_instance(
        &mut self,
        body: &'graph BodyShape<'graph>,
        solution: InstanceRead<'o>,
    ) {
        let segment = body.segment();
        let born = self.born(segment).unwrap_or(Born {
            callable: Static::Unknown,
            levels: &[],
            instance: None,
        });
        self.set_born(
            segment,
            Born {
                instance: Some(solution),
                ..born
            },
        );
    }

    /// The summary of the callable body `body`, where the walk closed it.
    pub(super) fn summary_of(&self, body: &BodyShape<'graph>) -> Option<Summary<'o>> {
        Some(self.closed(body.segment())?.summary)
    }

    /// The signature every run of the `MODULE` or `GROUP` body `body` ties, where the walk typed it
    /// exactly: its laid signature closed.
    pub(super) fn signature_of(&self, body: &BodyShape<'graph>) -> Option<KType> {
        let kept = match self.level_of(body.segment()) {
            // It is fixed as its binder's statement ends, after the body leaves the chain.
            Some(_) => None,
            None => self.inline_facts(body.segment(), |facts| facts.signature)?,
        };
        kept?.closed()
    }

    /// Whether the closing record of `body` stands for this walk: one it wrote. A test of progress,
    /// which gathers nothing.
    pub(super) fn has_closed(&self, body: &BodyShape<'graph>) -> bool {
        let segment = body.segment();
        self.store.close(segment).is_some() && self.walked.contains(&segment)
    }

    /// Whether the walk has walked `nested`, or need not: a quote's code the shape refused is left.
    pub(super) fn done(&self, nested: &BodyShape<'graph>) -> bool {
        self.walked.contains(&nested.segment())
            || (nested.kind() == ShapeKind::Code && nested.refusal().is_some())
    }

    /// The unknown the binder at `slot` of the shape at `level` is, where it is a module binder:
    /// a binding binds it to a closed content tree, so every fact reading its content waits on it.
    pub(super) fn module_unknown(
        &self,
        level: ChainLevel,
        slot: Slot,
        bound: Bound<'o>,
    ) -> Option<Unknown> {
        let shape = self.chain[level].shape;
        let (BinderSymbol::Value(_), Bound::Type(typed)) = (shape.slot_name(slot), bound) else {
            return None;
        };
        self.holds_module(typed).then_some(Unknown {
            segment: shape.segment(),
            at: Address::Slot(slot),
        })
    }

    /// How many closure slots a birth of `body` fills: its builder captures, then its layout.
    pub(super) fn capture_count(&self, body: &BodyShape<'graph>) -> usize {
        body.captures().len() + self.shapes.layout(body.segment()).len()
    }

    /// Whether `body`'s content composes its closure slot `capture`: a builder capture reading no
    /// top-level slot, or a type capture the contract names so far.
    pub(super) fn composes(
        &self,
        body: &BodyShape<'graph>,
        capture: crate::scope::CaptureSlot,
    ) -> bool {
        match capture.index().checked_sub(body.captures().len()) {
            None => body.composes(capture),
            Some(index) => self.composes_type(body, index),
        }
    }

    /// Whether `body`'s content composes its type capture at `index` past its builder captures:
    /// one a contribution or a solution read from inside it names, homed outside it. Gathers
    /// nothing: no unit rests beside what a body composes.
    pub(super) fn composes_type(&self, body: &BodyShape<'graph>, index: usize) -> bool {
        let layout = self.shapes.layout(body.segment());
        layout
            .get(index)
            .is_some_and(|(level, _)| self.composed.contains(&(body.segment(), *level)))
    }
}

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>> Gathers
    for Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    fn gather(&self, unit: RanUnit) {
        Pass::gather(self, unit);
    }
}

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>> Marks
    for Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// Note open each run-bound name of the chain `judged` or `slot` is written over: a lexical
    /// variable's, and the names a path variable or a derived name reads through.
    fn open(
        &self,
        kind: OpenKind,
        slot: Option<DeclaredType<Parametric>>,
        judged: DeclaredType<Parametric>,
    ) {
        #[cfg(test)]
        self.check_posed(kind, slot, judged);
        let mark = OpenMark::undecided(kind, slot, judged);
        let (types, scratch) = (self.types, self.scratch);
        let Some(innermost) = self.chain.last() else {
            return;
        };
        let segment = innermost.shape.segment();
        for ty in std::iter::once(judged).chain(slot) {
            for variable in free_variables(types, scratch, ty) {
                self.each_unknown_of(segment, variable, &mut |unknown| {
                    self.note_open(unknown, mark);
                });
            }
        }
    }

    /// Note `question` in the innermost gathering, laid in the walk's scratch, beside `rigid`.
    fn asked(&self, question: Question<'_>, rigid: Option<Answer>) {
        let mut scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        if let Some(open) = scopes.last_mut() {
            let question = question.laid(self.scratch);
            open.posed.push(Posed { question, rigid });
        }
        self.scopes.set(scopes);
        #[cfg(test)]
        super::count(|counts| counts.posed += 1);
    }

    fn term(&self, id: DerivedId) -> Option<DerivedTerm<'_>> {
        self.store.derived_name(id).map(|name| name.term)
    }

    fn declares_type(&self, level: usize) -> bool {
        let level = LexicalLevel::of_node(level);
        (self.chain.last()).is_some_and(|at| self.shapes.declares_type(at.shape.segment(), level))
    }
}

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>> Derives
    for Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    type Unwalked = Infallible;

    /// The name for `term`: every walk names a term alike, and the store lays it where no layer
    /// beneath holds it.
    fn derive(&self, term: DerivedTerm<'_>) -> Result<Parametric, Infallible> {
        Ok(self.store.derived(self.types, term).ty)
    }
}

#[cfg(test)]
impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// Refuse an open mark over `judged` and `slot` that the innermost gathering's last undecided
    /// posed question does not judge: a door that marks without posing its question whole. So
    /// every test's load checks it.
    fn check_posed(
        &self,
        kind: OpenKind,
        slot: Option<DeclaredType<Parametric>>,
        judged: DeclaredType<Parametric>,
    ) {
        let scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        // Marking reads a name's unknowns, which may pose rigid questions of its own.
        let posed = (scopes.last()).map(|open| {
            (open.posed.iter().rev())
                .find(|posed| posed.rigid.is_none())
                .copied()
        });
        self.scopes.set(scopes);
        let Some(posed) = posed else {
            return;
        };
        let judges = |posed: Posed<'_>| {
            let mut held = BumpVec::new_in(self.scratch);
            posed.question.each_type(&mut |ty| held.push(ty));
            held.contains(&judged) && slot.is_none_or(|slot| held.contains(&slot))
        };
        assert!(
            posed.is_some_and(judges),
            "a door marks {kind:?} open without posing its question whole"
        );
    }
}
