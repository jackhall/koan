# A seed's writes reach its entry unit through one door

**Problem.** The walk seeds each binder of a body's entry in a unit of its own,
whose owner is the entry unit ([`walk.rs`](../../src/dispatch/walk.rs),
`entry`), so a read of the binder gathers the seed alone. What the seed fixes
belongs in the entry unit's record, and reaches it by several routes:

- `owner_of`, through `fixing()`, `wrote()` and `lay_question`;
- a move by hand of the paths the seed resolved, which `settle` and
  `witnessed` push into the innermost unit
  ([`paths.rs`](../../src/dispatch/walk/paths.rs));
- a move by hand of the questions the seed posed, by `take_posed` and
  `repose`;
- the owner relation spelled again inline, in the record's `ours` test;
- `set_born`, `keep_signature` and the list of named variables, written
  straight into the innermost unit
  ([`reads.rs`](../../src/dispatch/walk/reads.rs)), where a seed's write would
  be lost with the seed. No seed reaches them today.

**Acceptance criteria.**

- Every write of a seed to its entry unit's record goes through one door,
  which finds the record's owner. The two moves by hand are gone.
- A seed's own stamps stay the seed's: a table cell it fixes, a path entry it
  resolves and a holder it records each name the seed, so a reader of the
  binder gathers the seed alone, and every frontier is as before.

## Dependencies

**Requires:** none.

**Unblocks:**

- [One owner per group of the walk's tables](walk-state-owners.md) — the units' owner holds one write door.
