# One owner per group of the walk's tables

**Problem.** The walk's state is one struct of about forty-five fields
([`walk.rs`](../../src/dispatch/walk.rs)), and any of its methods reads any
of them, so tables that must agree agree by how their writers are written:

- **Holders.** `holding`, `holders`, `held` and the count `fixings` move
  together through `hold`, and the reach memo is valid per `fixings`. A
  module's retyped members and a content tree recorded as built change what a
  reach reads without changing the count.
- **Minting.** A body's count of views over closed trees and of the mints it
  folds in is kept on the level and on the unit, and a unit's record lists
  its minting sites once each while the count counts each typing.
- **The write log.** A level table's write is laid only where a matching
  entry is logged, and a body's signature reaches its record around the log.
- **Trees.** A tree's memo is keyed without the binder its read names; a
  provisional tree is kept on the chain and not in the binder memo.
- **Fields as channels.** `ahead` is a stack some pushes never pop; a level's
  statement cursor is swapped and restored around two early returns
  ([`paths.rs`](../../src/dispatch/walk/paths.rs)); `open_path` carries a
  result out of a call.
- **Outside the walk.** A fold's rooting seams are a subset of its seams by
  how the fold builds them, and a capture's offset past the type captures is
  computed at three sites
  ([`records.rs`](../../src/scope/records.rs),
  [`body.rs`](../../src/program/body.rs)).

**Acceptance criteria.**

- The walk's tables are fields of owner types with private state: the chain,
  the units and their gatherings, the holders, the tree memos, the view memos
  and the demand bookkeeping. No method outside an owner reads its fields.
- A reach is recomputed after any write to what it reads: a test records a
  built tree and a module's retyped members and finds the next reach fresh.
- A unit's count of closed views is the number of its minting sites that are
  one.
- No field of the walk carries a result out of a call or a cursor across one.
- A capture's place in its body's frame is computed by one function.
- The `modgraph` score of `src/dispatch` falls.

**Directions.**

- *The grouping — open.* The six owners above, or what
  [`modgraph`](../../tools/modgraph) scores best once the items this requires
  have moved their tables. Recommended: score candidate groupings first.

## Dependencies

**Requires:**

- [What the load decided of a binder](binder-facts.md) — the binder tables as one fact.
- [The walk's indices, phases and sentinels as types](walk-vocabulary.md) — the index types the owners are keyed by.
- [One layout per site rule](site-question-layouts.md) — the site tables as one type.
- [Reads that gather](gathering-read-doors.md) — a level's tables behind their doors.
- [An unfilled typing that writes nothing](unfilled-typing-writes.md) — which tables a typing may write.

**Unblocks:** none — a leaf.
