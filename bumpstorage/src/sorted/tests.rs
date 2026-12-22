//! The sorted view's lookups against the standard library's binary search, at every length on
//! both sides of [`LINEAR_MAX`], and the bench that measures it.

use std::hint::black_box;
use std::time::Instant;

use super::{LINEAR_MAX, SortKey, Sorted, halve_to, scan_to};
use crate::Bump;

/// Entries keyed `0, 0, 2, 4, 4, 4, 6, …`: some keys run, every odd key misses.
fn entries(len: usize) -> Vec<(u32, usize)> {
    (0..len)
        .map(|index| ((index as u32 / 3 + index as u32 % 2) * 2, index))
        .scan(0, |floor, (key, index)| {
            *floor = key.max(*floor);
            Some((*floor, index))
        })
        .collect()
}

#[test]
fn lookups_agree_with_binary_search() {
    for len in 0..=3 * LINEAR_MAX {
        let entries = entries(len);
        let view = Sorted::new(&entries);
        let top = entries.last().map_or(0, |entry| entry.0) + 2;
        for key in 0..=top {
            let start = entries.partition_point(|entry| entry.0 < key);
            let end = entries.partition_point(|entry| entry.0 <= key);
            assert_eq!(view.run(key), &entries[start..end], "run {key} of {len}");
            assert_eq!(view.upto(key), &entries[..end], "upto {key} of {len}");
            let found = entries.binary_search_by_key(&key, |entry| entry.0).is_ok();
            assert_eq!(view.get(key).is_some(), found, "get {key} of {len}");
            if let Some(entry) = view.get(key) {
                assert_eq!(entry.0, key);
            }
        }
    }
}

#[test]
fn a_laid_view_is_sorted_at_its_exact_length() {
    let bump = Bump::new();
    let view = Sorted::laid(&bump, 40, |index| (((index * 17) % 40) as u32, index));
    assert_eq!(view.entries().len(), 40);
    assert!(view.entries().windows(2).all(|pair| pair[0].0 <= pair[1].0));
    assert_eq!(view.get(17).map(|entry| entry.1), Some(1));
    assert!(Sorted::<(u32, u32)>::default().get(0).is_none());
}

/// Per lookup, the time to find a key's first entry by scanning and by halving, over keys that
/// hit and keys that miss (`0, 1, …, 2n`, of entries keyed `0, 2, …`).
fn time_lookups<T: SortKey>(entries: &[T], keys: &[T::Key]) -> (f64, f64) {
    const ROUNDS: usize = 200_000;
    let per = |find: &dyn Fn(&[T], T::Key) -> usize| {
        let start = Instant::now();
        let mut sum = 0;
        for _ in 0..ROUNDS {
            for &key in keys {
                sum += find(black_box(entries), black_box(key));
            }
        }
        black_box(sum);
        start.elapsed().as_secs_f64() * 1e9 / (ROUNDS * keys.len()) as f64
    };
    (per(&scan_to), per(&halve_to))
}

/// Not a test: the bench that sets [`LINEAR_MAX`], the longest slice where scanning from the
/// front is no slower than halving. Run it in release: `cargo test -p bumpstorage --release
/// linear_max_crossover -- --ignored --nocapture`.
#[test]
#[ignore]
fn linear_max_crossover() {
    for n in [1, 2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 32, 48, 64] {
        let narrow: Vec<(u32, u32)> = (0..n).map(|index| (2 * index, index)).collect();
        let narrow_keys: Vec<u32> = (0..=2 * n).collect();
        let wide: Vec<((u32, u32), u32)> =
            (0..n).map(|index| ((index, 2 * index), index)).collect();
        let wide_keys: Vec<(u32, u32)> = (0..=2 * n).map(|key| (key / 2, key)).collect();
        let (narrow_scan, narrow_halve) = time_lookups(&narrow, &narrow_keys);
        let (wide_scan, wide_halve) = time_lookups(&wide, &wide_keys);
        eprintln!(
            "n {n:>2}: u32 scan {narrow_scan:.2}ns halve {narrow_halve:.2}ns; \
             (u32, u32) scan {wide_scan:.2}ns halve {wide_halve:.2}ns"
        );
    }
}
