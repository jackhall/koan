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

  A path's resolution is filed beside the whole unit that first resolved it,
  so a later reader of the same path gathers that unit's waits: with `y`
  reading `r.a.zero` too, `y` waits on `k`. And a class's reader names the
  first holder of its tree in slot order: in

  ```koan
  LET w = (m :| Counter)
  LET v = (m :| Counter)
  LET n = (SAME v.zero AND m.zero)
  ```

  `n` names `w`. `reordering_independent_statements_of_a_body_changes_no_fact`
  (`dispatch/tests/statics.rs`) compares no frontier.
- **The path the run reads.** The build's lay
  ([`lay.rs`](../../src/build/lay.rs)) keeps a first path of each class for
  itself, and module substitution reads a class off that path's root alone
  ([`classes.rs`](../../src/dispatch/graph/classes.rs)). Where `WRAP` returns
  a view of a module built from its parameter, the debug build panics on

  ```koan
  EXPR #(SUBJECT m :Counter) -> Str = #(
    LET d = (WRAP m)
    LET c = (WRAP m)
    LET f = (FN :{n :Number} -> (c.Carrier) = #(c.zero))
    (PRINT (f {n = 1}))
    "done"
  )
  ```

  since `f` binds `c` and the kept path is rooted at `d`; with `d` and `c`
  swapped it prints.
- **Fields as channels.** `ahead` is a stack some pushes never pop; a level's
  statement cursor, which nothing reads, is swapped and restored around two
  early returns ([`paths.rs`](../../src/dispatch/walk/paths.rs)); `open_path`,
  `unlisted` and `escaped` carry a result out of a call.
- **Outside the walk.** A capture's offset past the type captures is
  computed at several sites
  ([`records.rs`](../../src/scope/records.rs),
  [`body.rs`](../../src/program/body.rs),
  [`folds.rs`](../../src/build/folds.rs)).

**Acceptance criteria.**

- The walk's tables are fields of owner types with private state: the chain,
  the units and their gatherings, the holders, the tree memos, the view memos,
  the demand bookkeeping and the path tables. No method outside an owner reads
  its fields.
- A provisional tree is kept out of every memo that freezes a tree, a call
  leaf holding a candidate whose registration is not typed yet among them,
  and a chain of reads through such trees reads each tree once.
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
- A frontier names the reader's own path's root and call holder, never
  another path's of its class.
- The run reads a class off whichever binder holding its tree the binding
  binds: a test binds either of two `LET` binders holding one call and finds
  the reader's answers alike, and a run of the program above prints alike in
  either order.
- No field of the walk carries a result out of a call or a cursor across one.
- A capture's place in its body's frame is computed by one function.
- The `modgraph` score of `src/dispatch` falls.

**Directions.**

- *The grouping — decided.* The six owners above and the path tables, each in
  a file of its own, whose types only the walk's façade names: scored by
  [`modgraph`](../../tools/modgraph), an owner another file imports raises
  the score.
- *What a class's reader names — decided.* The path its own statement reads.
  One path the class's text picks cannot serve: where `LET q :(b.Zero) = b.zero`
  comes between `LET b = (MKU x)` and `LET a = (MKU x)`, `q` cannot wait on
  `a`.
- *A provisional tree — decided.* Kept until the walk next finishes a body, or
  while the binder read whose cycle cut shaped it runs. Keeping none makes a
  chain of doubled records grow geometrically.
- *Which unresolved call leaf is provisional — decided.* One whose candidate's
  registration is not typed yet; a candidate across a frame boundary, or no
  callable, is settled.

## Dependencies

**Requires:**

- [A quote's code typed once](../one-build/quote-typed-once.md) — one typing, which may write every table.
- [A seed's writes reach its entry unit through one door](seed-writes-one-door.md) — the units' owner holds one write door.

**Unblocks:** none — a leaf.
