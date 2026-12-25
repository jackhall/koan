//! The load's **folds**: what the load decides per body once its walk has run, read off the
//! shapes and the walk's records alone ([the folds](README.md#the-folds)).
//!
//! - **Caching.** Each body's record says whether its frame caches, as its closing class has it.
//! - **Entry and seams.** The parameters a callable's, a block's or a quote's code's entry binds
//!   are those some unit beneath it holds in its frontier, its entry aside, whatever that unit's
//!   seam — the latest bind site among its frontier's unknowns — since no later seam binds a
//!   parameter; and the slots any body binds at a statement that any frontier holds and the run
//!   binds are its statement seams, each of one [`SeamKind`]: a binder given at its statement, one
//!   a path through an open tree is rooted at, one given through other names whose own carried
//!   type is read, or a type name whose declaration the load left open. A body's units are read
//!   together, each frontier they share where it rests ([`each_reached`]), so no frontier's names
//!   are laid out.
//! - **Binders.** The module binders a body captures that its frontiers note, and the parts each
//!   body holds in place.
//! - **Capture gate.** The captures a frame binds at entry, and the binder of a body around it
//!   each builder capture lands at, laid once every body's waits, seams and binders are: the
//!   frame reads them and follows no capture itself.
//! - **Contract.** Each lexical variable a contribution or a solution names is composed by every
//!   callable, `MODULE` body or quote's code between the body reading it and its home. The walk
//!   refuses a `MODULE` body composing a type its `OVER` list does not name. A quote's code also
//!   composes each variable some unit inside it holds in its frontier: its frame reads through no
//!   activation around it, so its entry binds what its value carries.

use crate::memory::{
    BumpAllocator, BumpBackedMap, BumpBackedSet, BumpVec, Lays, bump_set, bump_table, collect,
    resident,
};
use crate::scope::{
    Address, Binder, BinderAt, BodyClass, BodyShape, Caching, CaptureSlot, ClosureCapture,
    Coordinate, Folds, Frontier, Giver, Lands, LexicalLevel, LoadFacts, Position, Resolved, Root,
    Seam, SeamKind, Segment, ShapeKind, Shapes, Site, Slot, Target, UnitIndex, Unknown,
};

/// The folds of every body `load` holds records for, by segment, laid through `lay`.
pub fn fold<'o>(
    load: &LoadFacts<'o>,
    lay: impl Lays<'o>,
    scratch: BumpAllocator<'_>,
) -> &'o [Folds<'o>] {
    let shapes = load.shapes();
    let count = shapes.bodies().len();
    // What the walk recorded, gathered from every unit's record.
    let mut rooting: BumpVec<'_, (Segment, Slot)> = BumpVec::new_in(scratch);
    let mut frontiers: BumpVec<'_, (Segment, UnitIndex, Frontier<'o>)> = BumpVec::new_in(scratch);
    let mut contract = BumpVec::with_capacity_in(count, scratch);
    for shape in shapes.bodies() {
        let mut each = BumpVec::new_in(scratch);
        each.resize(shapes.layout(shape.segment()).len(), false);
        contract.push(each);
    }
    let mut binders: BumpVec<'_, BumpVec<'_, Unknown>> = BumpVec::with_capacity_in(count, scratch);
    binders.resize_with(count, || BumpVec::new_in(scratch));
    let mut held: BumpVec<'_, (Segment, Site)> = BumpVec::new_in(scratch);
    for (unit, (facts, frontier)) in load.own_units() {
        // A part held in place is no seam: the run binds its held slot whatever its content. A
        // class read off a closed tree reads nothing the run binds.
        rooting.extend((facts.paths.iter()).filter_map(|(_, (entry, resolution))| {
            match (entry.root, resolution.resolved) {
                (
                    Root::Binder(Binder {
                        body,
                        at: BinderAt::Slot(slot),
                    }),
                    Resolved::Class(_),
                ) if !resolution.tree.closed() => Some((body, slot)),
                _ => None,
            }
        }));
        frontiers.push((unit.segment, unit.unit, frontier));
        for (segment, typed) in facts.typed.entries() {
            held.extend(
                (typed.givers.iter())
                    .filter_map(|(address, _)| match address {
                        Address::Held(site) => Some(*site),
                        _ => None,
                    })
                    .filter(|site| binds_held(shapes, *segment, *site))
                    .map(|site| (*segment, site)),
            );
        }
        for named in facts.named_variables {
            compose(shapes, named.reading, named.level, &mut contract);
        }
    }
    // Each name an entry binds, and each a statement does, that some unit waits on.
    let (mut waiting, mut seaming) = (bump_set(scratch), bump_set(scratch));
    each_reached(&frontiers, scratch, |reading, unit, unknown| {
        match shapes.level(unknown.segment, unknown.at) {
            Some(level) => compose_code(shapes, reading, level, &mut contract),
            None => capture_binder(shapes, reading, unknown, &mut binders),
        }
        if waits_at_entry(shapes, (reading, unit), unknown) {
            waiting.insert((unknown.segment, unknown.at));
        }
        if let Some(slot) = seamed(shapes, (reading, unit), unknown) {
            seaming.insert((unknown.segment, slot));
        }
    });
    let (waiting, seaming) = (sorted(waiting, scratch), sorted(seaming, scratch));
    for each in binders.iter_mut() {
        each.sort_unstable();
        each.dedup();
    }
    held.sort_unstable();
    held.dedup();
    let held_in = |segment: Segment| {
        let from = held.partition_point(|(each, _)| *each < segment);
        let to = held.partition_point(|(each, _)| *each <= segment);
        collect(lay, held[from..to].iter().map(|(_, site)| *site))
    };
    rooting.sort_unstable();
    rooting.dedup();
    let mut folds = BumpVec::with_capacity_in(count, scratch);
    for (at, shape) in shapes.bodies().iter().enumerate() {
        let segment = shape.segment();
        let frame = shapes.owner(segment);
        let contract = collect(lay, contract[at].iter().copied());
        // A quote's code that does not type has nothing an `EVAL` reads but its refusal.
        let closing = load
            .closing(frame)
            .filter(|(closing, _)| closing.refusal.is_none());
        let Some((closing, _)) = closing else {
            folds.push(Folds {
                caching: None,
                waits: &[],
                seams: &[],
                contract,
                binders: collect(lay, binders[segment.index() as usize].iter().copied()),
                captures: &[],
                landings: &[],
                held: held_in(segment),
            });
            continue;
        };
        let caches = matches!(closing.class, Some(BodyClass::Sealed { caches: true, .. }));
        let callable = segment == frame && shape.kind() == ShapeKind::Callable;
        let caching = Caching { caches };
        let waits = match callable || matches!(shape.kind(), ShapeKind::Block | ShapeKind::Code) {
            true => {
                let from = waiting.partition_point(|(each, _)| *each < segment);
                let to = waiting.partition_point(|(each, _)| *each <= segment);
                collect(lay, waiting[from..to].iter().map(|(_, at)| *at))
            }
            false => &[],
        };
        let from = seaming.partition_point(|(each, _)| *each < segment);
        let to = seaming.partition_point(|(each, _)| *each <= segment);
        folds.push(Folds {
            caching: Some(resident(lay, caching)),
            waits,
            seams: {
                let mut seams = BumpVec::new_in(scratch);
                seams.extend(seaming[from..to].iter().filter_map(|(_, slot)| {
                    let kind = seam_kind(load, shape, *slot, &rooting)?;
                    Some(Seam { slot: *slot, kind })
                }));
                collect(lay, seams.iter().copied())
            },
            contract,
            binders: collect(lay, binders[segment.index() as usize].iter().copied()),
            captures: &[],
            landings: &[],
            held: held_in(segment),
        });
    }
    // The capture gate reads every body's waits, seams and binders, so it is laid once they are.
    for at in 0..folds.len() {
        let gate = Gate {
            load,
            folds: &folds,
        };
        let shape = &shapes.bodies()[at];
        let mut captures = BumpVec::new_in(scratch);
        let mut landings = BumpVec::new_in(scratch);
        let segment = shape.segment();
        for index in 0..shapes.capture_count(segment, folds[at].binders.len()) {
            let capture = CaptureSlot(index as u32);
            if gate.binds(shape, capture) {
                captures.push(capture);
            }
            if matches!(
                shapes.capture_place(segment, capture),
                ClosureCapture::Builder(_)
            ) && let Some(binder) = gate.lands(segment, capture)
            {
                landings.push((capture, binder));
            }
        }
        folds[at].captures = collect(lay, captures.iter().copied());
        folds[at].landings = collect(lay, landings.iter().copied());
    }
    collect(lay, folds.iter().copied())
}

/// The frame's capture gate, read off the load's givers and the folds laid so far: which captures
/// a frame binds at entry, and the binder of a body around it each builder capture lands at.
struct Gate<'g, 'o> {
    load: &'g LoadFacts<'o>,
    folds: &'g [Folds<'o>],
}

impl Gate<'_, '_> {
    /// Whether a frame of `shape` binds its capture `capture` at entry, as the load names it: the
    /// entry waits on it; or its source is a binder the run binds, a binder capture's as the folds
    /// list it, a builder capture's where it lands;
    /// or it is a builder capture whose source crosses a quote's code's capture the code's entry
    /// binds.
    fn binds(&self, shape: &BodyShape<'_>, capture: CaptureSlot) -> bool {
        let segment = shape.segment();
        let folds = &self.folds[segment.index() as usize];
        if folds.waits.contains(&Address::Capture(capture)) {
            return true;
        }
        match self.load.shapes().capture_place(segment, capture) {
            ClosureCapture::Builder(_) => self.lands_bound(segment, capture),
            ClosureCapture::Type(_) => false,
            ClosureCapture::Binder(index) => {
                (folds.binders.get(index)).is_some_and(|source| self.run_binds(*source))
            }
        }
    }

    /// The binder of a body around `segment` its builder capture `capture` lands at, where it reads
    /// a module the run binds.
    fn lands(&self, segment: Segment, capture: CaptureSlot) -> Option<Unknown> {
        let Some(Lands::Binder { at, slot }) = self.load.shapes().follow(segment, read(capture))
        else {
            return None;
        };
        (at != segment && self.lands_bound(segment, capture)).then_some(Unknown {
            segment: at,
            at: Address::Slot(slot),
        })
    }

    /// Whether the builder capture `capture` of `segment` reads a module the run binds: through a
    /// quote's code's capture the code's entry binds, or at a binder the run binds.
    fn lands_bound(&self, segment: Segment, capture: CaptureSlot) -> bool {
        let shapes = self.load.shapes();
        self.crosses_given(segment, capture)
            || matches!(shapes.follow(segment, read(capture)), Some(Lands::Binder { at, slot })
                if self.run_binds(Unknown { segment: at, at: Address::Slot(slot) }))
    }

    /// Whether the run binds `binder`, as the load names it: its giver is its body's entry or its
    /// statement, or its body binds it at its entry, which some unit waits on it at, as a record
    /// parameter a path reads a module out of, or at its statement as a seam.
    fn run_binds(&self, binder: Unknown) -> bool {
        let shape = self.load.shapes().shape_at(binder.segment);
        let given = matches!(
            self.load.giver(shape, binder.at),
            Some(Giver::Entry(_) | Giver::Statement(_))
        );
        let folds = &self.folds[binder.segment.index() as usize];
        let seams = folds.seams;
        given
            || folds.waits.contains(&binder.at)
            || matches!(binder.at, Address::Slot(slot)
                if seams.binary_search_by_key(&slot, |seam| seam.slot).is_ok())
    }

    /// Whether the builder capture `capture` of `segment` is read, along its source, through a
    /// quote's code's capture the code's entry binds: a module the load settled as given there.
    fn crosses_given(&self, segment: Segment, capture: CaptureSlot) -> bool {
        let shapes = self.load.shapes();
        let mut given = false;
        crate::scope::follow(shapes, segment, read(capture), |at, taken| {
            let crossed = shapes.shape_at(at);
            given |= crossed.kind() == ShapeKind::Code
                && matches!(
                    self.load.giver(crossed, Address::Capture(taken)),
                    Some(Giver::Entry(_))
                );
        });
        given
    }
}

/// The coordinate of the capture `capture`, read in its own body.
fn read(capture: CaptureSlot) -> Coordinate {
    Coordinate::Activation {
        hops: 0,
        target: Target::Capture(capture),
    }
}

/// Why the frame binds the statement seam `slot` of `shape`, where it does: its giver is its
/// statement, a path through an open tree is rooted at it (`rooting`, by body and slot, sorted), it
/// is given through other names, or it is a type name whose declaration the load left open. A read
/// of a binder given through other names notes those, so a seam at one is a read of the type it
/// carries, which no other name gives.
fn seam_kind(
    load: &LoadFacts<'_>,
    shape: &crate::scope::BodyShape<'_>,
    slot: Slot,
    rooting: &[(Segment, Slot)],
) -> Option<SeamKind> {
    if let Some(Giver::Statement(_)) = load.giver(shape, Address::Slot(slot)) {
        return Some(SeamKind::Named);
    }
    if rooting.binary_search(&(shape.segment(), slot)).is_ok() {
        return Some(SeamKind::Rooted);
    }
    if let Some(Giver::Through(_)) = load.giver(shape, Address::Slot(slot)) {
        return Some(SeamKind::Carried);
    }
    load.declares_open(shape, slot).then_some(SeamKind::Type)
}

/// Whether the part held in place at `site` of `segment` binds at a statement of its own: one in
/// a unit that runs in its owning body after the entry, a block's or a `MODULE` body's in the unit
/// of its encloser that runs it. A part in an entry's unit binds nowhere of its own.
fn binds_held(shapes: &Shapes<'_>, segment: Segment, site: Site) -> bool {
    let (mut owner, mut unit) = (segment, shapes.shape_at(segment).unit_of_site(site));
    while let ShapeKind::Block | ShapeKind::Module = shapes.shape_at(owner).kind() {
        let Some(running) = shapes.birth_unit(owner) else {
            break;
        };
        (owner, unit) = (running.segment, running.unit);
    }
    unit.run_index().is_some()
}

/// Whether `unknown`, which `unit` of `reading` holds in its frontier, is one the entry of the body
/// declaring it binds, so waits on: a parameter, or a quote's code's capture, of a body with an
/// entry around the unit. A body's own entry holds its parameters' types, which it binds nothing
/// past: whatever reads a parameter waits on its names too.
fn waits_at_entry(
    shapes: &Shapes<'_>,
    (reading, unit): (Segment, UnitIndex),
    unknown: Unknown,
) -> bool {
    let entered = |segment: Segment| {
        matches!(
            shapes.shape_at(segment).kind(),
            ShapeKind::Callable | ShapeKind::Block | ShapeKind::Code
        )
    };
    let bound = match unknown.at {
        Address::Slot(slot) => {
            shapes.shape_at(unknown.segment).position_of(slot) == Position::PARAMETER
        }
        Address::Capture(_) => true,
        Address::Held(_) | Address::Part(_) => false,
    };
    bound
        && entered(unknown.segment)
        && !(unit == UnitIndex::ENTRY && entered(reading))
        && shapes.encloses(unknown.segment, reading)
}

/// The slot of `unknown`, which `unit` of `reading` holds in its frontier, where a statement binds
/// it: the cell running its body binds again once that does. A unit's own binders are what it
/// fixes, not what it waits on.
fn seamed(
    shapes: &Shapes<'_>,
    (reading, unit): (Segment, UnitIndex),
    unknown: Unknown,
) -> Option<Slot> {
    let Address::Slot(slot) = unknown.at else {
        return None;
    };
    let declaring = shapes.shape_at(unknown.segment);
    let own = unknown.segment == reading && declaring.unit_of_slot(slot) == unit;
    (declaring.position_of(slot) != Position::PARAMETER && !own).then_some(slot)
}

/// What `set` holds, sorted.
fn sorted<'x, T: Ord + Copy + std::hash::Hash>(
    set: BumpBackedSet<'_, T>,
    scratch: BumpAllocator<'x>,
) -> BumpVec<'x, T> {
    let mut sorted = BumpVec::with_capacity_in(set.len(), scratch);
    sorted.extend(set.iter().copied());
    sorted.sort_unstable();
    sorted
}

/// Which units of one body [`each_reached`] read a frontier for, each beside the widest cut it read
/// it at: the two widest.
#[derive(Clone, Copy)]
struct ReadFor {
    body: Segment,
    units: [Option<(UnitIndex, Segment)>; 2],
}

impl ReadFor {
    /// Note that `unit` reads the frontier at `from`: whether that can hand on anything new.
    fn read(&mut self, unit: UnitIndex, from: Segment) -> bool {
        let held = self.units.iter().flatten();
        let covering = held.filter(|(_, held)| *held <= from);
        if covering.clone().count() == 2 || covering.clone().any(|(held, _)| *held == unit) {
            return false;
        }
        if let Some((_, held)) = (self.units.iter_mut().flatten()).find(|(held, _)| *held == unit) {
            *held = from;
            return true;
        }
        // The narrower of the two gives way: an empty place, else the latest cut.
        let narrower = (self.units.iter_mut())
            .max_by_key(|held| held.map_or((1, Segment(0)), |(_, from)| (0, from)))
            .expect("two places");
        *narrower = Some((unit, from));
        true
    }
}

/// Hand `each` every unknown the `frontiers` of one body's units hold, beside that body and a unit
/// of it holding it: one such unit, and where two or more do, two at least. Some are handed more
/// than once.
///
/// Frontiers read only ended ones, so they form a DAG many units share. It is read where it rests,
/// each frontier again only for a second unit or a wider cut, so nothing is laid per frontier but
/// its place in one table.
pub(super) fn each_reached(
    frontiers: &[(Segment, UnitIndex, Frontier<'_>)],
    scratch: BumpAllocator<'_>,
    mut each: impl FnMut(Segment, UnitIndex, Unknown),
) {
    let mut read: BumpBackedMap<'_, (usize, usize), ReadFor> = bump_table(scratch);
    let mut stack = BumpVec::new_in(scratch);
    for (body, unit, frontier) in frontiers {
        stack.push((*frontier, Segment(0)));
        while let Some((at, from)) = stack.pop() {
            if at.top().is_none_or(|top| top < from) {
                continue;
            }
            let fresh = ReadFor {
                body: *body,
                units: [None; 2],
            };
            let held = read.entry(at.identity()).or_insert(fresh);
            if held.body != *body {
                *held = fresh;
            }
            if !held.read(*unit, from) {
                continue;
            }
            let own = at.own_unknowns().filter(|unknown| unknown.segment >= from);
            own.for_each(|unknown| each(*body, *unit, unknown));
            stack.extend((at.reads().iter()).map(|cut| (cut.frontier, cut.from.max(from))));
        }
    }
}

/// Mark the lexical variable at `level`, which a unit of `reading` holds in its frontier, composed
/// by each quote's code between `reading` and its home.
fn compose_code(
    shapes: &Shapes<'_>,
    reading: Segment,
    level: LexicalLevel,
    contract: &mut BumpVec<'_, BumpVec<'_, bool>>,
) {
    let mut at = reading;
    while shapes.home(at, level).is_none() {
        if shapes.shape_at(at).kind() == ShapeKind::Code {
            let layout = shapes.layout(at);
            if let Some(index) = layout.iter().position(|(held, _)| *held == level) {
                contract[at.index() as usize][index] = true;
            }
        }
        let Some((parent, _)) = shapes.parent(at) else {
            return;
        };
        at = parent;
    }
}

/// Capture `binder`, a binder of a body around `reading` that `reading`'s records read through no
/// type capture, in each callable or `MODULE` body between them, so a frame of each can bind it.
/// None where a quote's code lies between, whose entry binds what its value carries, or where
/// `binder` lies on no body around `reading`.
fn capture_binder(
    shapes: &Shapes<'_>,
    reading: Segment,
    binder: Unknown,
    binders: &mut BumpVec<'_, BumpVec<'_, Unknown>>,
) {
    let mut between = smallvec::SmallVec::<[Segment; 4]>::new();
    let mut at = reading;
    while at != binder.segment {
        match shapes.shape_at(at).kind() {
            ShapeKind::Callable | ShapeKind::Module => between.push(at),
            ShapeKind::Code => return,
            ShapeKind::Block | ShapeKind::Program => {}
        }
        let Some((parent, _)) = shapes.parent(at) else {
            return;
        };
        at = parent;
    }
    for body in between {
        binders[body.index() as usize].push(binder);
    }
}

/// Mark the lexical variable at `level`, read from `reading`, composed by each callable, `MODULE`
/// body or quote's code between `reading` and its home.
fn compose(
    shapes: &Shapes<'_>,
    reading: Segment,
    level: LexicalLevel,
    contract: &mut BumpVec<'_, BumpVec<'_, bool>>,
) {
    let mut at = reading;
    loop {
        if shapes.home(at, level).is_some() {
            return;
        }
        let shape = shapes.shape_at(at);
        if matches!(
            shape.kind(),
            ShapeKind::Callable | ShapeKind::Module | ShapeKind::Code
        ) {
            let layout = shapes.layout(at);
            if let Some(index) = layout.iter().position(|(held, _)| *held == level) {
                contract[at.index() as usize][index] = true;
            }
        }
        match shapes.parent(at) {
            None => return,
            Some((parent, _)) => at = parent,
        }
    }
}
