# Reads that gather

**Problem.** The walk stores each fact beside the unit that fixed it, and a
read must gather that unit so the reader's
[frontier](../../src/build/README.md#frontiers-and-seams) holds what the fact
read. The read and the gather are separate calls:

- Most read doors in [`reads.rs`](../../src/dispatch/walk/reads.rs) gather.
  Three skip it on purpose and say so, as does `giver` in
  [`binders.rs`](../../src/dispatch/walk/binders.rs), which leans on every
  reader gathering the binder's static type.
- Some skip it silently: `signature_of` over a body on the chain, whose field
  carries no unit; `held_type`, which reads a level's table directly;
  `held_identities`, which reads a unit's record raw.
- Some memo tables keep no unit and replay nothing on a hit: the views'
  `steps`, `rebuilds`, `modules` and `sides`
  ([`views.rs`](../../src/dispatch/walk/views.rs)), and `leaf_binders`. A
  comment argues the views read closed trees alone. One table is gathered by
  one of its two readers and not the other.
- `selection_at` gathers the use's unit, not the unit stored beside the
  selection.
- `follow` returns the capture a read crossed, and some callers drop it.

**Acceptance criteria.**

- A level's tables are fields of one type, private to it, whose read doors
  gather and return the fact. The reads that gather nothing are doors of
  their own, named for it.
- Every fact the walk keeps, a body's signature among them, rests beside the
  unit that fixed it.
- A memo's hit gathers what its miss gathered. A law holds a unit typed with
  every memo cleared to the frontier it has with them warm.
- A read that crosses a capture into code notes the capture.

**Directions.**

- *One memo type — open.* One type for the walk's memo tables, a miss
  recording the units it gathered and a hit gathering each, as the reach memo
  does now; or each table kept as written and brought to that rule.
  Recommended: one type.
- *A table said to read nothing a binding changes — open.* Replay as any
  other, or check on each miss that it gathered nothing. Recommended: the
  check, which turns the comment into a test.

## Dependencies

**Requires:** none.

**Unblocks:**

- [One owner per group of the walk's tables](walk-state-owners.md) — a level's tables behind their doors.
