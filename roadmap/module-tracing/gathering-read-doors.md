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
  comment argues the views read closed trees alone. No program looks up
  `rebuilds` or `modules`: a view is built over a module that is no view
  itself, so the load never reads a member a view rebuilt. One table is
  gathered by one of its two readers and not the other.
- `selection_at` gathers the use's unit, not the unit stored beside the
  selection.
- `follow` returns the capture a read crossed, and some callers drop it.

**Acceptance criteria.**

- A level's tables are fields of one type, private to it, whose read doors
  gather and return the fact. The reads that gather nothing are doors of
  their own, named for it.
- Every fact the walk keeps, a body's signature among them, rests beside the
  unit that fixed it. A body's class and mint counts are load facts no
  frontier tracks, and their tables are
  [walk-state-owners](walk-state-owners.md)'.
- A memo's hit gathers what its miss gathered. A law holds a unit typed with
  every memo cleared to the frontier it has with them warm.
- A read that crosses a capture into code notes the capture as its giver
  says ([which binders are names](../../design/binding-graph.md#which-binders-are-names)),
  and a hole it reads.

**Directions.**

- *One memo type — decided.* One type for the walk's memo tables. A miss's
  gathering is laid as a frontier of its own, beside the still-running units
  it read, and a hit reads that frontier as one entry and gathers those
  units. A hit poses none of the miss's questions again: they stay in the
  miss's unit record.
- *A table said to read nothing a binding changes — decided.* The check: a
  test holds each such memo's miss to gathering nothing.

## Dependencies

**Requires:** none.

**Unblocks:**

- [One owner per group of the walk's tables](walk-state-owners.md) — a level's tables behind their doors.
