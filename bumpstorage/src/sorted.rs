//! The **sorted view**: a slice sorted by a key its entries name through [`SortKey`], searched by
//! a linear scan while it is short and by halves past that. A binding graph finds a statement's
//! node through one per body; koan's sorted lookups take the same view.
//!
//! A short slice is scanned from the front, stopping at the first key past the one sought: below
//! [`LINEAR_MAX`] entries that beats halving, whose branches the predictor cannot learn. The
//! crossover is measured by this module's ignored bench, `linear_max_crossover`.

use super::BumpAllocator;

/// The longest slice a [`Sorted`] view scans from the front; past it, the view searches by
/// halves. Measured by `linear_max_crossover` in release, over hits and misses: scanning is
/// faster up to 14 entries (`u32` keys 1.7 against 2.0 ns, `(u32, u32)` keys 4.6 against 5.1),
/// even at 16, and slower from 20 on.
pub const LINEAR_MAX: usize = 14;

/// An entry of a [`Sorted`] view, naming the key the view is sorted by.
pub trait SortKey {
    /// What the entries are ordered by.
    type Key: Ord + Copy;
    /// This entry's key.
    fn sort_key(&self) -> Self::Key;
}

/// A pair is keyed by its first half.
impl<K: Ord + Copy, V> SortKey for (K, V) {
    type Key = K;
    fn sort_key(&self) -> K {
        self.0
    }
}

/// A `Copy` view over a slice sorted by its entries' [`SortKey`]. Entries may share a key; a
/// [`run`](Self::run) gives every entry that does.
pub struct Sorted<'r, T>(&'r [T]);

impl<T> Clone for Sorted<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Sorted<'_, T> {}

impl<T> Default for Sorted<'_, T> {
    fn default() -> Self {
        Sorted(&[])
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Sorted<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.0).finish()
    }
}

impl<'r, T: SortKey> Sorted<'r, T> {
    /// The view over `entries`, which must already be sorted by key.
    pub fn new(entries: &'r [T]) -> Self {
        debug_assert!(
            entries
                .windows(2)
                .all(|pair| pair[0].sort_key() <= pair[1].sort_key()),
            "a sorted view's entries are sorted by key",
        );
        Sorted(entries)
    }

    /// Lay `len` entries, the `i`th from `fill(i)`, at their exact length in `bump`, and sort them
    /// there by key. Entries sharing a key keep no particular order.
    pub fn laid(bump: BumpAllocator<'r>, len: usize, fill: impl FnMut(usize) -> T) -> Self {
        const {
            assert!(
                !std::mem::needs_drop::<T>(),
                "a bump-laid view must carry no drop glue: the bump runs no destructor",
            )
        };
        let entries = bump.alloc_slice_fill_with(len, fill);
        entries.sort_unstable_by_key(SortKey::sort_key);
        Sorted(entries)
    }

    /// Every entry, in key order.
    pub fn entries(self) -> &'r [T] {
        self.0
    }

    /// An entry whose key is `key`, if one is.
    pub fn get(self, key: T::Key) -> Option<&'r T> {
        let at = self.first_at_least(key);
        self.0.get(at).filter(|entry| entry.sort_key() == key)
    }

    /// Every entry whose key is `key`, in order.
    pub fn run(self, key: T::Key) -> &'r [T] {
        let start = self.first_at_least(key);
        let rest = &self.0[start..];
        let len = if rest.len() <= LINEAR_MAX {
            rest.iter()
                .position(|entry| entry.sort_key() != key)
                .unwrap_or(rest.len())
        } else {
            rest.partition_point(|entry| entry.sort_key() <= key)
        };
        &rest[..len]
    }

    /// Every entry whose key is at most `key`, in order: a prefix of the view.
    pub fn upto(self, key: T::Key) -> &'r [T] {
        let end = if self.0.len() <= LINEAR_MAX {
            scan_past(self.0, key)
        } else {
            self.0.partition_point(|entry| entry.sort_key() <= key)
        };
        &self.0[..end]
    }

    /// The index of the first entry whose key is not below `key`, or the length.
    fn first_at_least(self, key: T::Key) -> usize {
        if self.0.len() <= LINEAR_MAX {
            scan_to(self.0, key)
        } else {
            halve_to(self.0, key)
        }
    }
}

/// The index of the first entry whose key is not below `key`, scanning from the front.
fn scan_to<T: SortKey>(entries: &[T], key: T::Key) -> usize {
    entries
        .iter()
        .position(|entry| entry.sort_key() >= key)
        .unwrap_or(entries.len())
}

/// The index of the first entry whose key is past `key`, scanning from the front.
fn scan_past<T: SortKey>(entries: &[T], key: T::Key) -> usize {
    entries
        .iter()
        .position(|entry| entry.sort_key() > key)
        .unwrap_or(entries.len())
}

/// The index of the first entry whose key is not below `key`, searching by halves.
fn halve_to<T: SortKey>(entries: &[T], key: T::Key) -> usize {
    entries.partition_point(|entry| entry.sort_key() < key)
}

#[cfg(test)]
mod tests;
