//! One memo table, which the walk and tree application keep what they worked out in.
//!
//! An entry rests beside what its owner **files** with it: the walk's, what computing the entry
//! gathered ([`MemoKept`](super::walk)), which a hit gathers again; the binding graph's domain, `()`,
//! since a binding reads laid records alone. A hit hands back both, so a reader cannot take a value
//! without what it read. The walk files how long the entry stands too, and works out again one that
//! no longer does.
//!
//! Under test, `cold` loads a program with every lookup of the walk's tables missing: the cold law
//! (`tests::memos`) compares the frontiers of a program so loaded with those of one loaded warm.

use std::cell::RefCell;
use std::hash::Hash;

use crate::memory::{BumpAllocator, BumpBackedMap, bump_table};

/// A memo table: each key's value beside what its owner files with it. Interior-mutable, so a read
/// through a shared reference can fill it.
pub struct Memo<'p, K, V, T> {
    kept: RefCell<BumpBackedMap<'p, K, (V, T)>>,
    /// Whether the load that made the table clears it: every lookup misses.
    #[cfg(test)]
    cleared: bool,
    #[cfg(test)]
    name: Option<MemoName>,
}

impl<'p, K: Eq + Hash, V: Copy, T: Copy> Memo<'p, K, V, T> {
    /// A table no cold load clears: the domain's.
    pub fn new(scratch: BumpAllocator<'p>) -> Self {
        Memo {
            kept: RefCell::new(bump_table(scratch)),
            #[cfg(test)]
            cleared: false,
            #[cfg(test)]
            name: None,
        }
    }

    /// The walk's table `name`, which a cold load clears.
    pub fn named(
        scratch: BumpAllocator<'p>,
        #[cfg_attr(not(test), allow(unused_variables))] name: MemoName,
    ) -> Self {
        Memo {
            #[cfg(test)]
            cleared: COLD.with(std::cell::Cell::get),
            #[cfg(test)]
            name: Some(name),
            ..Memo::new(scratch)
        }
    }

    /// What is kept at `key`: `None` where the table is cleared.
    pub fn hit(&self, key: &K) -> Option<(V, T)> {
        #[cfg(test)]
        if self.cleared {
            return None;
        }
        self.held(key)
    }

    /// What is kept at `key`, cleared or not: a read of the table as state, for a reader that
    /// cannot work the value out.
    pub fn held(&self, key: &K) -> Option<(V, T)> {
        let held = self.kept.borrow().get(key).copied();
        #[cfg(test)]
        if held.is_some() {
            READ.with(|read| read.set(self.name));
        }
        held
    }

    /// Keep `value` at `key` beside `filed`, in place of what was held there.
    pub fn file(&self, key: K, value: V, filed: T) {
        self.kept.borrow_mut().insert(key, (value, filed));
    }

    /// Which of the walk's tables this is.
    #[cfg(test)]
    pub fn name(&self) -> Option<MemoName> {
        self.name
    }
}

/// Each of the walk's memo tables.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MemoName {
    Reached,
    Trees,
    Binders,
    Fits,
    Views,
    Restamps,
    Steps,
    Sides,
    RetypedMembers,
    LeafBinders,
    TermLeaves,
    Peeks,
    Received,
    Captures,
    Through,
    Resolutions,
}

#[cfg(test)]
impl MemoName {
    /// Every table, in the order each indexes a count by.
    pub const ALL: [MemoName; 16] = [
        MemoName::Reached,
        MemoName::Trees,
        MemoName::Binders,
        MemoName::Fits,
        MemoName::Views,
        MemoName::Restamps,
        MemoName::Steps,
        MemoName::Sides,
        MemoName::RetypedMembers,
        MemoName::LeafBinders,
        MemoName::TermLeaves,
        MemoName::Peeks,
        MemoName::Received,
        MemoName::Captures,
        MemoName::Through,
        MemoName::Resolutions,
    ];

    /// Whether the table's miss reads nothing a binding changes, so gathers nothing.
    pub fn pure(self) -> bool {
        matches!(
            self,
            MemoName::Sides | MemoName::LeafBinders | MemoName::TermLeaves | MemoName::Received
        )
    }
}

#[cfg(test)]
thread_local! {
    /// Whether a table the walk makes now is cleared.
    static COLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The table an entry was last read off, which the walk counts the read by.
    static READ: std::cell::Cell<Option<MemoName>> = const { std::cell::Cell::new(None) };
}

/// The table an entry was last read off on this thread.
#[cfg(test)]
pub fn last_read() -> Option<MemoName> {
    READ.with(std::cell::Cell::get)
}

/// Run `load` with every lookup of the walk's memo tables missing, so it works out each entry at
/// each read.
#[cfg(test)]
pub fn cold<R>(load: impl FnOnce() -> R) -> R {
    /// Clears the switch however `load` ends, so a panicking case leaves it off for the next.
    struct Cleared;
    impl Drop for Cleared {
        fn drop(&mut self) {
            COLD.with(|switch| switch.set(false));
        }
    }
    COLD.with(|switch| switch.set(true));
    let _cleared = Cleared;
    load()
}
