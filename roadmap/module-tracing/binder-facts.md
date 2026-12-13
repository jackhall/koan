# What the load decided of a binder

Who gives a value binder its content, recorded once by the walk and read by
the folds, the lay, tree application and the frame.

**Problem.** The walk decides, for each value binder — a slot, a capture, a
part held in place — who gives it its content
([which bind site owns a question](../../design/binding-graph.md#which-bind-site-owns-a-question)):
the text, a binding of other names, its own binding at its body's entry, or
its own binding at its statement. It records the binder's static type and its
content tree and not the decision, so each reader recovers the decision by
testing those two:

- **Whether it holds a module.** Read off the static type by about a dozen
  tests of two kinds: `holds_module` in
  [`reads.rs`](../../src/dispatch/walk/reads.rs), which reads the type's
  structure, and a kind test in `holds_whole` and at four more sites of
  [`walk.rs`](../../src/dispatch/walk.rs). They differ on a union of
  signatures, whose kind is no signature's. A binder read before its unit
  types it reads `[Never, Any]` and is no module.
- **Whether its type is the name of the type it carries.** The name
  ([derived names](../../src/build/README.md#derived-names)) is minted at five
  sites under four guards — `seed_slot`, `signed`, `held_at` and `crossing`
  in `walk.rs`, and `value_holding` in
  [`types.rs`](../../src/dispatch/walk/types.rs) — and with two terms:
  `held_at` gives the name the binder's static ends and the others
  `[Never, Module]`. So under

  ```koan
  SIG Counter = #[(VAL zero :Number)]
  SIG Tagged = #[(VAL tag :Str)]
  EXPR #(SHOW m :(Counter | Tagged)) -> Str = #(
    LET r = m
    LET kept :(TYPE OF r) = r
    "done"
  )
  MODULE ints = (LET zero = 0)
  PRINT (SHOW ints)
  ```

  `r` is typed by one name and `:(TYPE OF r)` reads it by another.
  Four readers then test a static type for the name, each its own way:
  [`fold`](../../src/build/folds.rs), `born` in
  [`trees.rs`](../../src/dispatch/walk/trees.rs), `exact_over_own` in
  `reads.rs` and `own_ends` in [`held.rs`](../../src/build/lay/held.rs).
  `fold` takes the lattice to do it, where
  [the folds](../../src/build/README.md#the-folds) read no type, and tree
  application under a binding does not answer `born` at all
  ([`trees.rs`](../../src/dispatch/graph/trees.rs)).
- **Whether the load saw its content.** The frame's bind code
  ([`body.rs`](../../src/program/body.rs)) keeps a statement seam only where
  its tree is a leaf or the seam is rooting, and its declaration is not
  closed: a test written twice, the copies differing. `Folds.rooting` holds
  the two exceptions that test has needed so far.
- **Whether it is a holder.** `members` and `held_in_place` in `walk.rs`
  decide it under different guards, and a part held in place is one only
  where two of a level's tables both hold its site.
- **Whether a frame binds a captured module.** The frame's bind code binds a
  capture wherever the value it holds at run is a module
  ([`body.rs`](../../src/program/body.rs)), whatever the load decided of the
  binder it captures, and a quote's code's capture is decided again at each
  read that crosses it (`crossing`).

**Acceptance criteria.**

- A module binder's fact in its unit record — a slot, a part held in place,
  or a quote's code's capture — states who gives it its content: the text,
  other names, its body's entry or its statement. Beside that it holds its
  content tree, and the name of the type it carries where it has one. A value
  binder that holds no module has no fact beyond its static type, save a
  record value or variant a `MODULE` body builds closed. One function of the
  walk writes the fact, and the carried name has one constructor, which no
  other site can call without a compile error.
- `fold` takes no type lattice.
- A statement seam is a binder the run binds: the frame's bind code tests no
  content tree's shape and no declaration's closedness to keep one. A law
  under the debug net holds a frame to binding a slot at its statement
  exactly where a frontier reads it and its fact says its statement, a path
  through an open tree is rooted at it, or it is a type name whose
  declaration the load left open.
- A frame binds a captured module where the load names it, never by testing
  the value it holds, and a law under the debug net holds it to that. Under

  ```koan
  SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
  EXPR #(USE p :Module) -> Number = #(
    LET r = (p :! Shaped)
    EVAL #(
      (PRINT "inside")
      ($r.s + 1)
    ) -> Number
  )
  MODULE mb = (LET s = "one")
  PRINT (USE mb)
  ```

  the `EVAL` is refused at its entry, before anything prints.
- A binder has one carried name: in the program above, the static type of
  `r` and the type `:(TYPE OF r)` reads are one type at load.
- One test says a binder holds a module: a signature, an application of one,
  a meet of those, a union of any of these, or a name bounded by any of
  these. A call, an `EVAL` or a `:|` typed at a union of signatures, or at a
  union of names each bounded by one, is a holder written in place as under
  a `LET`: a test counts the bind sites of both spellings and they agree.
- Tree application answers which binder births a `MODULE` body alike at load
  and under a binding: the tree a binding builds over a module the load could
  not sign is the walk's tree with the binding substituted.
- Every program's output and every refusal are unchanged.

**Directions.**

- *One carried name per binder — decided.* The door mints a binder's name
  once and every read of the type the binder carries takes it. Its ends are
  the binder's static ends.
- *Which test says a binder holds a module — decided.* The structural one,
  the rule [the binding graph](../../design/binding-graph.md#which-bind-site-owns-a-question)
  states for a union of signatures, at every site that decides whether a
  binder or a part is a holder. A site that asks a value's kind at each
  binding keeps the kind test, since its kind mark is what makes an instance
  ask again.
- *Where the fact is decided — decided.* Where the binder's unit settles it,
  and a quote's code's capture at the code's entry. No binder's case changes
  after its settle once a `MODULE` binder is settled after its tree is known.
- *The fact's shape — decided.* One enum of the four givers, each case
  holding only what it can, beside the static type, which stays where the
  unit writes it as it types the binder.
- *A path rooted at a binder through an open tree — decided.* It stays a read
  of the binder: a fold over the path records, a seam saying which kind it
  is.
- *A binder its unit has not typed — decided.* Absent, so a read must handle
  it.
- *The carried name's one constructor — decided.* A token only the walk's
  binder door can make, which names a `dispatch` type from `scope` until
  [one build](../one-build/README.md) merges the two.

## Dependencies

**Requires:** none.

**Unblocks:**

- [A module passed through a view](views-traced.md) — the view tree node a holder's fact holds.
- [A module passed through a member of a view or of a body that captures](view-members-traced.md) — a member chain read past both.
- [A module read out of a nominal parameter](nominal-parameters-traced.md) — a binder a record or union parameter gives.
- [A callee read by a member path or a call's result](callees-read-by-path.md) — a holder's fact read at a call's head.
- [An opaque view nested in a module, laid at load](opaque-views-nested-at-load.md) — a member's view over a binder the load knows.
- [An opaque value a module holds](opaque-module-members.md) — a module's type where a member is opaque.
- [One owner per group of the walk's tables](walk-state-owners.md) — the binder tables as one type.
