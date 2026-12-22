//! The **bump tier**: storage outside any cell graph, for the type lattice's root, the binding
//! graph's instances and the scratch a caller passes. A bump here has no reach and no cell; it is
//! released whole when its owner drops. The lattice, `bindgraph` and koan rest on it, and it
//! depends on none of them.
//!
//! The tier is a collections arena — growable vectors, a hash map, a bare hash table and a hash set
//! over `&Bump` as an [`Allocator`](allocator_api2::alloc::Allocator) — which a cell's `Writer`
//! has no verbs for, so it does not pretend to be a region.
//! Callers use bumpalo's own verbs (`alloc`, `alloc_slice_copy`, `alloc_slice_fill_iter`,
//! `alloc_str`) through [`BumpAllocator`]; there is no door layer over them.
//!
//! [`strongly_connected_components`] is the index-graph walk staged here.
//!
//! [`Sorted`] is a `Copy` view over a slice sorted by its entries' [`SortKey`], scanned while it
//! is short and searched by halves past [`LINEAR_MAX`].
//!
//! [`DigestTable`] is the one structure here that grows without an allocator: it lays fixed runs
//! through [`LaysRuns`], which a bump implements here and a region's writer implements in koan, so
//! a cell's region can host it. [`FrozenTable`] is its read-only twin, laid once in a bump, which
//! holds no cell.
//!
//! This is the workspace's only import of `bumpalo`, `allocator_api2` and `hashbrown`.
//!
//! **Nothing with drop glue goes in.** Bumpalo runs no destructor, so a value owning heap memory
//! would leak it. [`bump_table`] asserts that for a table's entries at compile time; a slice or a
//! single value is the caller's to keep `Copy`.
//!
//! See [README.md](../README.md).

#![forbid(unsafe_code)]

use std::hash::BuildHasher;

mod components;
mod digest_table;
mod frozen_table;
mod sorted;
/// Crate-wide test scaffolding: the property-case share.
#[cfg(test)]
mod tests;

pub use components::strongly_connected_components;
pub use digest_table::{DigestTable, Keyed, LaysRuns, Slot};
pub use frozen_table::FrozenTable;
pub use sorted::{LINEAR_MAX, SortKey, Sorted};

/// The arena the tier allocates from; its owner releases it whole.
pub type Bump = bumpalo::Bump;

/// The tier's allocation capability: a shared borrow of a bump, which is both bumpalo's verb
/// receiver and the [`Allocator`](allocator_api2::alloc::Allocator) the tier's collections take.
pub type BumpAllocator<'a> = &'a Bump;

impl<'r> LaysRuns<'r> for BumpAllocator<'r> {
    fn lay<T>(self, len: usize, fill: impl FnMut(usize) -> T) -> &'r [T] {
        const {
            assert!(
                !std::mem::needs_drop::<T>(),
                "a bump-laid run must carry no drop glue: the bump runs no destructor",
            )
        };
        self.alloc_slice_fill_with(len, fill)
    }

    fn text(self, text: &str) -> &'r str {
        self.alloc_str(text)
    }
}

/// A growable vector whose buffer lives in a bump.
pub type BumpVec<'a, T> = allocator_api2::vec::Vec<T, BumpAllocator<'a>>;

/// A hash table whose buckets live in a bump. Built through `bump_table`.
pub type BumpBackedMap<'a, K, V, S = hashbrown::DefaultHashBuilder> =
    hashbrown::HashMap<K, V, S, BumpAllocator<'a>>;

/// A hash table of bare entries whose buckets live in a bump: the caller hashes each entry and
/// finds one by comparing what it holds. Built through `bump_hash_table`.
pub type BumpHashTable<'a, T> = hashbrown::HashTable<T, BumpAllocator<'a>>;

/// A hash set whose buckets live in a bump. Built through `bump_set`.
pub type BumpBackedSet<'a, T, S = hashbrown::DefaultHashBuilder> =
    hashbrown::HashSet<T, S, BumpAllocator<'a>>;

/// Build a table over `bump`, **proving at compile time** that its entries carry no drop glue. The
/// bump runs no destructor, so a `Drop`-bearing key or value would silently leak whatever it owns;
/// the assert is monomorphization-checked, so an entry field that brings glue in is a build error
/// at the declaration that admitted it rather than a leak.
pub fn bump_table<'a, K, V, S: BuildHasher + Default>(
    bump: BumpAllocator<'a>,
) -> BumpBackedMap<'a, K, V, S> {
    const {
        assert!(
            !std::mem::needs_drop::<K>() && !std::mem::needs_drop::<V>(),
            "a bump-backed table's entries must carry no drop glue: the bump runs no destructor",
        )
    };
    hashbrown::HashMap::with_hasher_in(S::default(), bump)
}

/// Build a hash table over `bump`, proving at compile time that its entries carry no drop glue,
/// as [`bump_table`] does.
pub fn bump_hash_table<'a, T>(bump: BumpAllocator<'a>) -> BumpHashTable<'a, T> {
    const {
        assert!(
            !std::mem::needs_drop::<T>(),
            "a bump-backed table's entries must carry no drop glue: the bump runs no destructor",
        )
    };
    hashbrown::HashTable::new_in(bump)
}

/// Build a set over `bump`, proving at compile time that its members carry no drop glue, as
/// [`bump_table`] does for a table's entries.
pub fn bump_set<'a, T, S: BuildHasher + Default>(
    bump: BumpAllocator<'a>,
) -> BumpBackedSet<'a, T, S> {
    const {
        assert!(
            !std::mem::needs_drop::<T>(),
            "a bump-backed set's members must carry no drop glue: the bump runs no destructor",
        )
    };
    hashbrown::HashSet::with_hasher_in(S::default(), bump)
}
