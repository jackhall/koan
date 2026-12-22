//! Lists of lists laid in a bump at their exact length, one flat slice per kind of list, each
//! owner keeping its own subslice: how the graph's storage ([graph.rs](../graph.rs)) holds what
//! each node, call and body lists, and how the lay ([lay.rs](lay.rs)) holds its working lists in
//! its scratch bump without a list per index outgrowing its buffer: [`Lists`] grows at its end
//! only, and an [`Index`] is counted before it is filled.

use std::ops::Range;

use bumpstorage::{Bump, BumpVec};

/// Lays every list of `lists` in `bump`, end to end in one slice of their total length, and
/// yields each list's subslice, in order. Reads `lists` three times.
pub(crate) fn lay_runs<'g, T: Copy + 'g, L>(
    bump: &'g Bump,
    lists: impl Iterator<Item = L> + Clone,
) -> impl Iterator<Item = &'g [T]>
where
    L: IntoIterator<Item = T>,
    L::IntoIter: ExactSizeIterator,
{
    let total = lists.clone().map(|list| list.into_iter().len()).sum();
    let mut items = lists.clone().flatten();
    let flat: &'g [T] =
        bump.alloc_slice_fill_with(total, |_| items.next().expect("a list as long as counted"));
    let mut start = 0;
    lists.map(move |list| {
        let end = start + list.into_iter().len();
        let run = &flat[start..end];
        start = end;
        run
    })
}

/// Lays every list of `lists` in `bump` as [`lay_runs`] does, and the slice of their subslices.
pub(crate) fn lay_lists<'g, T: Copy + 'g, L>(
    bump: &'g Bump,
    lists: impl Iterator<Item = L> + Clone,
) -> &'g [&'g [T]]
where
    L: IntoIterator<Item = T>,
    L::IntoIter: ExactSizeIterator,
{
    let count = lists.clone().count();
    let mut runs = lay_runs(bump, lists);
    bump.alloc_slice_fill_with(count, |_| runs.next().expect("as many lists as counted"))
}

/// Lays the `len` items `items` yields in `bump`.
///
/// # Panics
///
/// Where `items` yields fewer than `len`.
pub(crate) fn laid_from<T>(bump: &Bump, len: usize, items: impl IntoIterator<Item = T>) -> &[T] {
    let mut items = items.into_iter();
    bump.alloc_slice_fill_with(len, |_| items.next().expect("as many items as laid"))
}

/// Lists written end to end, each closed before the next begins: one buffer of items and one of
/// ends, both grown at their end only.
pub(crate) struct Lists<'s, T> {
    items: BumpVec<'s, T>,
    ends: BumpVec<'s, u32>,
}

impl<'s, T: Copy> Lists<'s, T> {
    /// No lists, growing in `bump`.
    pub(crate) fn new(bump: &'s Bump) -> Self {
        Lists {
            items: BumpVec::new_in(bump),
            ends: BumpVec::new_in(bump),
        }
    }

    /// Adds `item` to the list being written.
    pub(crate) fn push(&mut self, item: T) {
        self.items.push(item);
    }

    /// Sorts the list being written and drops its repeats, then closes it: a set, laid whole.
    pub(crate) fn close_set(&mut self)
    where
        T: Ord,
    {
        let start = self.ends.last().map_or(0, |&end| end as usize);
        self.items[start..].sort_unstable();
        let mut kept = start;
        for at in start..self.items.len() {
            if kept == start || self.items[kept - 1] != self.items[at] {
                self.items[kept] = self.items[at];
                kept += 1;
            }
        }
        self.items.truncate(kept);
        self.close();
    }

    /// Closes the list being written; the next push begins another.
    pub(crate) fn close(&mut self) {
        let end = u32::try_from(self.items.len()).expect("a lay's lists fit u32");
        self.ends.push(end);
    }

    /// The closed list `list`.
    pub(crate) fn get(&self, list: usize) -> &[T] {
        self.span(list..list + 1)
    }

    /// The items of the closed lists `lists`, end to end.
    pub(crate) fn span(&self, lists: Range<usize>) -> &[T] {
        let start = lists.start.checked_sub(1).map_or(0, |last| self.ends[last]);
        let end = lists.end.checked_sub(1).map_or(0, |last| self.ends[last]);
        &self.items[start.min(end) as usize..end as usize]
    }

    /// Every closed list, in order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &[T]> + Clone {
        (0..self.ends.len()).map(|list| self.get(list))
    }
}

/// A reverse index: per key, the values filed under it, in the order they were filed. Built in
/// two passes over its pairs, counting then filling, so it is laid whole at its exact length.
pub(crate) struct Index<'s, T> {
    /// Where each key's values start in `values`, and after the last key, their total.
    starts: &'s [u32],
    values: &'s [T],
}

impl<'s, T: Copy> Index<'s, T> {
    /// The index over `keys` keys of `pairs`, each a key and a value filed under it, laid in
    /// `bump`. Reads `pairs` three times.
    pub(crate) fn new(
        bump: &'s Bump,
        keys: usize,
        pairs: impl Iterator<Item = (usize, T)> + Clone,
    ) -> Self {
        let starts: &'s mut [u32] = bump.alloc_slice_fill_copy(keys + 1, 0);
        for (key, _) in pairs.clone() {
            starts[key + 1] += 1;
        }
        for key in 0..keys {
            starts[key + 1] += starts[key];
        }
        let values: &'s mut [T] = match pairs.clone().next() {
            // Each slot holds the first value until its own is written.
            Some((_, first)) => bump.alloc_slice_fill_copy(starts[keys] as usize, first),
            None => &mut [],
        };
        // Each key's next free slot; it ends at the next key's start.
        let next: &mut [u32] = bump.alloc_slice_copy(&starts[..keys]);
        for (key, value) in pairs {
            values[next[key] as usize] = value;
            next[key] += 1;
        }
        Index { starts, values }
    }

    /// The values filed under `key`, in the order they were filed.
    pub(crate) fn get(&self, key: usize) -> &'s [T] {
        &self.values[self.starts[key] as usize..self.starts[key + 1] as usize]
    }

    /// How many keys the index has.
    pub(crate) fn keys(&self) -> usize {
        self.starts.len() - 1
    }

    /// Lays each key's values in `bump`, as [`lay_runs`] does.
    pub(crate) fn laid<'g>(&self, bump: &'g Bump) -> impl Iterator<Item = &'g [T]> + use<'g, 's, T>
    where
        T: 'g,
    {
        let index = *self;
        lay_runs(
            bump,
            (0..self.keys()).map(move |key| index.get(key).iter().copied()),
        )
    }
}

impl<T> Clone for Index<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Index<'_, T> {}

#[cfg(test)]
mod tests;
