//! Each chain's path entries, and what the walk read of each class of them ([`PathTables`]).
//!
//! What must agree here: a class's recipe is the first of its paths resolved in the same table, so
//! [`settle`](PathTables::settle) writes both; and a path being resolved stands among `resolving`
//! until it is ([`PathTables::within`]), since one met meanwhile stands for itself.

use crate::memory::{BumpAllocator, BumpBackedMap, BumpVec, bump_table};
use crate::scope::{BodyShape, PathEntry, PathName, Resolution, Segment};
use crate::type_lattice::{Parametric, PathClass};

use super::super::super::graph::classes::ClassOf;
use super::super::super::memo::{Memo, MemoName};
use super::super::{MemoKept, WalkMemo};

/// The table of one chain being typed, by its place among [`PathTables`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in super::super) struct PathTable(usize);

/// One chain's path entries, by name: a spelled path's from its first read, a minted one's from
/// where the walk mints it. It opens empty: every walk names a path and a class alike, whatever it
/// read before.
struct ChainPaths<'p, 'o, 'graph> {
    root: &'graph BodyShape<'graph>,
    entries: BumpBackedMap<'p, PathName, Entry<'o>>,
    /// What each entry resolved to, once the walk resolved it. Read as state, cleared or not: a
    /// reader holding a path's name alone cannot resolve it.
    resolutions: Memo<'p, PathName, Resolution<'o>, MemoKept<'p, 'o>>,
    /// The application each spelled entry reads its label through, which its entry is read with. A
    /// minted entry's names it, so its entry holds it.
    through: WalkMemo<'p, 'o, PathName, Option<Parametric>>,
    /// What the walk read of each class: the first of its paths it resolved, beside that path's
    /// resolution. The class's content fixes what its tree reads, but the path's root and the
    /// binder holding a call are that path's own, which no read of the class names: each reader
    /// noted its own path's. Nothing rests beside it, for the same reason.
    classes: BumpBackedMap<'p, PathClass, ClassOf<'o>>,
    /// Each entry being resolved.
    resolving: BumpVec<'p, PathName>,
}

/// One entry of a chain's paths.
#[derive(Clone, Copy)]
struct Entry<'o> {
    entry: PathEntry<'o>,
    /// The signature the root holds at every run, written over names, where the path may read no
    /// type member off it: the load refuses the path where it is a signature, and lays a question a
    /// binding answers where it is a variable.
    lacks: Option<Parametric>,
}

/// The path table of each chain being typed, outermost first.
pub(in super::super) struct PathTables<'p, 'o, 'graph> {
    scratch: BumpAllocator<'p>,
    tables: BumpVec<'p, ChainPaths<'p, 'o, 'graph>>,
}

impl<'p, 'o, 'graph> PathTables<'p, 'o, 'graph> {
    pub(in super::super) fn new(scratch: BumpAllocator<'p>) -> Self {
        PathTables {
            scratch,
            tables: BumpVec::new_in(scratch),
        }
    }

    /// The table the next chain opened takes.
    pub(in super::super) fn next(&self) -> PathTable {
        PathTable(self.tables.len())
    }

    /// Open the table of the chain `root` roots, empty.
    pub(in super::super) fn open(&mut self, root: &'graph BodyShape<'graph>) {
        self.tables.push(ChainPaths {
            root,
            entries: bump_table(self.scratch),
            resolutions: Memo::named(self.scratch, MemoName::Resolutions),
            through: WalkMemo::named(self.scratch, MemoName::Through),
            classes: bump_table(self.scratch),
            resolving: BumpVec::new_in(self.scratch),
        });
    }

    /// Close the table of the chain `root` roots: each resolution rests in the record of the unit
    /// that made it.
    pub(in super::super) fn close(&mut self, root: &'graph BodyShape<'graph>) {
        let table = self.tables.pop().expect("a chain's paths are open");
        debug_assert!(std::ptr::eq(table.root, root));
    }

    fn at(&self, PathTable(at): PathTable) -> &ChainPaths<'p, 'o, 'graph> {
        &self.tables[at]
    }

    fn at_mut(&mut self, PathTable(at): PathTable) -> &mut ChainPaths<'p, 'o, 'graph> {
        &mut self.tables[at]
    }

    /// The segment of the body rooting the chain of `table`.
    pub(in super::super) fn root(&self, table: PathTable) -> Segment {
        self.at(table).root.segment()
    }

    /// The table of the chain `root` roots, where it is open.
    pub(in super::super) fn rooted_at(&self, root: Segment) -> Option<PathTable> {
        (self.tables.iter())
            .rposition(|table| table.root.segment() == root)
            .map(PathTable)
    }

    /// The entry `name`, where `table` holds it, its application as last read.
    pub(in super::super) fn entry(
        &self,
        table: PathTable,
        name: PathName,
    ) -> Option<PathEntry<'o>> {
        let table = self.at(table);
        let entry = table.entries.get(&name)?.entry;
        let through = (table.through.held(&name)).map_or(entry.through, |(through, _)| through);
        Some(PathEntry { through, ..entry })
    }

    /// What the entry `name` resolved to, beside what resolving it gathered, where the walk resolved
    /// it.
    pub(in super::super) fn resolution(
        &self,
        table: PathTable,
        name: PathName,
    ) -> Option<(Resolution<'o>, MemoKept<'p, 'o>)> {
        self.at(table).resolutions.held(&name)
    }

    /// The signature the root of the entry `name` lacks its member in.
    pub(in super::super) fn lacks(&self, table: PathTable, name: PathName) -> Option<Parametric> {
        self.at(table).entries.get(&name)?.lacks
    }

    /// Hold `entry`, not resolved yet.
    pub(in super::super) fn hold(&mut self, table: PathTable, entry: PathEntry<'o>) {
        let held = Entry { entry, lacks: None };
        self.at_mut(table).entries.insert(entry.name, held);
    }

    /// The application each spelled entry of `table` reads its label through.
    pub(in super::super) fn through(
        &self,
        table: PathTable,
    ) -> &WalkMemo<'p, 'o, PathName, Option<Parametric>> {
        &self.at(table).through
    }

    /// Whether the entry `name` is being resolved.
    pub(in super::super) fn resolving(&self, table: PathTable, name: PathName) -> bool {
        self.at(table).resolving.contains(&name)
    }

    /// Run `resolve` over `walk` while the entry `name` is being resolved, `of` its tables.
    pub(in super::super) fn within<W, R>(
        walk: &mut W,
        of: impl Fn(&mut W) -> &mut Self,
        (table, name): (PathTable, PathName),
        resolve: impl FnOnce(&mut W) -> R,
    ) -> R {
        of(walk).at_mut(table).resolving.push(name);
        let resolved = resolve(walk);
        of(walk).at_mut(table).resolving.pop();
        resolved
    }

    /// Note that `entry` resolved to `resolution`, `kept` beside what resolving it gathered, its
    /// root lacking its member in `lacks`.
    pub(in super::super) fn settle(
        &mut self,
        table: PathTable,
        entry: PathEntry<'o>,
        (resolution, kept): (Resolution<'o>, MemoKept<'p, 'o>),
        lacks: Option<Parametric>,
    ) {
        let table = self.at_mut(table);
        table.resolutions.file(entry.name, resolution, kept);
        if let Some(held) = table.entries.get_mut(&entry.name) {
            held.lacks = lacks;
        }
        if let Some(class) = resolution.recipe_of(table.root.segment(), &entry) {
            (table.classes)
                .entry(class)
                .or_insert(ClassOf { entry, resolution });
        }
    }

    /// What `class` reads, where `table` holds one of its paths.
    pub(in super::super) fn class(
        &self,
        table: PathTable,
        class: PathClass,
    ) -> Option<ClassOf<'o>> {
        self.at(table).classes.get(&class).copied()
    }

    /// What `class` reads, where an open table holds one of its paths, the innermost first.
    pub(in super::super) fn class_read(&self, class: PathClass) -> Option<ClassOf<'o>> {
        (self.tables.iter().rev()).find_map(|table| table.classes.get(&class).copied())
    }
}
