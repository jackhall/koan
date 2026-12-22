# Sorted lookups through one view

**Problem.** Koan finds an entry, or the run of entries sharing a key, in a
slice sorted by that key by hand, with its own `binary_search_by_key` or pair
of `partition_point` calls at each site: about thirty of them, among them a
channel's run ([channels.rs](../../src/scope/channels.rs)), a builtin's
overloads ([builtins.rs](../../src/scope/builtins.rs)), a segment's folds
([folds.rs](../../src/build/folds.rs)) and the fold to the binding graph's
text ([build/lay.rs](../../src/build/lay.rs)). Each searches by halves however
short its slice, and each spells the bounds of a run again.

**Acceptance criteria.**

- Every lookup in `src/` of an entry, or of the run of entries sharing a key,
  in a slice sorted by that key goes through `bumpstorage`'s `Sorted` view.
- No `binary_search_by_key`, `binary_search_by` or `partition_point` call in
  `src/` searches such a slice.
- The koan test suite passes unchanged.

**Directions.**

- *How an entry names its key — open.* (a) Each entry type implements the
  view's key trait. (b) A site passes a key function to the view. Recommended:
  (a), so the key is spelled once per type and not per site.

## Dependencies

**Requires:** none — `bumpstorage`'s `Sorted` view is in place.
