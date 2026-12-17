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
  its minting sites once each while the count counts each typing. Whether a
  module body mints (`module_mints`), a level's porous exit and whether a body
  it runs mints are kept beside no unit: load facts no frontier tracks.
- **The write log.** A level table's write is laid only where a matching
  entry is logged, and a body's signature reaches its record around the log.
- **Trees.** A tree's memo is keyed without the binder its read names, so a
  part held in place, such as the `EVAL` in
  `SAME (((EVAL code -> Zeroed) :| Ord).zero) (fixed.zero)`, reads as a leaf
  on its holder where `viewed_tree` reaches the memo first, and as unnamed
  where a reader naming no binder does. On the chain a provisional tree is
  frozen in the tree memo, and a binder's tree is kept out of the binder memo
  only where the binder's own read falls back, not where its right-hand
  side's tree is provisional
  ([`trees.rs`](../../src/dispatch/walk/trees.rs)). A call leaf holding a
  candidate the load could not resolve is settled.
- **The path kept of a class.** `classes`
  ([`paths.rs`](../../src/dispatch/walk/paths.rs)) keeps the first path
  resolved of each path class, and `class_binders`, `reach` and `witnessed`
  hand its root binder, and the `LET` binder holding its call, into
  [frontiers](../../src/build/README.md#frontiers-and-seams). Both are that
  path's own, so a frontier turns on the order of statements that read nothing
  of each other. Where `MKU` has two overloads, returning
  `(Zeroed WITH {Zero = Number})` and `(Zeroed WITH {Zero = Str})`, in

  ```koan
  EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Str = #(
    LET a = (MKU x)
    LET b = (MKU x)
    LET p :(a.Zero) = a.zero
    LET q :(b.Zero) = b.zero
    "done"
  )
  ```

  `p` waits on `a` and `Elt`, and `q` on `b`, `a` and `Elt`. With `q` written
  first, `p` waits on `b`, `a` and `Elt`, and `q` on `b` and `Elt`. A record
  and its alias do the same: where `mk` is a parameter returning
  `:{a :Counter}`, `k` is a `Counter` and `FIRST` takes two operands, in

  ```koan
  LET r = (mk {})
  LET s = r
  LET x = (FIRST r.a.zero AND k.zero)
  LET y = (FIRST s.a.zero AND 1)
  ```

  `x` waits on `r` and `k`, and on `s` too where `y` is written first.

  `reordering_independent_statements_of_a_body_changes_no_fact`
  (`dispatch/tests/statics.rs`) compares no frontier. The build's lay
  ([`lay.rs`](../../src/build/lay.rs)) keeps a first path of each class for
  itself, and nothing holds it to the walk's.
- **Fields as channels.** `ahead` is a stack some pushes never pop; a level's
  statement cursor is swapped and restored around two early returns
  ([`paths.rs`](../../src/dispatch/walk/paths.rs)); `open_path` carries a
  result out of a call.
- **Outside the walk.** A capture's offset past the type captures is
  computed at several sites
  ([`records.rs`](../../src/scope/records.rs),
  [`body.rs`](../../src/program/body.rs),
  [`folds.rs`](../../src/build/folds.rs)).

**Acceptance criteria.**

- The walk's tables are fields of owner types with private state: the chain,
  the units and their gatherings, the holders, the tree memos, the view memos
  and the demand bookkeeping. No method outside an owner reads its fields.
- A provisional tree, a call leaf holding an unresolved candidate among
  them, is kept out of every memo that freezes a tree.
- A part held in place reads as the same tree from every reader, and the
  memo cold law (`dispatch/tests/memos.rs`) holds over the programs it
  leaves out for the tree memo's key.
- A reach is recomputed after any write to what it reads: a test records a
  built tree and a module's retyped members and finds the next reach fresh.
- A unit's count of closed views is the number of its minting sites that are
  one.
- Reordering independent statements of a body changes no frontier, its names
  and its marks alike: a property test holds it, over draws that read two paths
  of one class.
- Each `LET` binder holding a class's call, and each root of a class's paths,
  that a frontier names in another's place gives that other's content at run: a
  test binds either and finds the reader's answers alike. Where one does not,
  the frontier names the reader's own.
- No field of the walk carries a result out of a call or a cursor across one.
- A capture's place in its body's frame is computed by one function.
- The `modgraph` score of `src/dispatch` falls.

**Directions.**

- *The grouping — open.* The six owners above, or what
  [`modgraph`](../../tools/modgraph) scores best once the item this requires
  has moved its tables. Recommended: score candidate groupings first.
- *What a class's reader names — open.* The path of the class its own statement
  reads, or one path the class's text picks whatever order the walk resolves
  them in. Keeping the last path resolved in place of the first cures the
  `MKU` program and not the aliased record. Gathering the kept path's unit adds
  waits on names the reader does not read.

## Dependencies

**Requires:**

- [An unfilled typing that writes nothing](unfilled-typing-writes.md) — which tables a typing may write.

**Unblocks:** none — a leaf.
