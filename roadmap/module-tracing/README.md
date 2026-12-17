# Module tracing

How far the load follows a module. A module is a value, so the load reads
each module-valued expression as a
[content tree](../../design/modules.md#the-load-and-the-run) and decides, for
each binder that holds one, who gives it its content: the text, a binding of
other names, or its own binding at its body's entry or at its statement
([which bind site owns a question](../../design/binding-graph.md#which-bind-site-owns-a-question)).
The load records that decision once, as each module binder's giver in its
unit record ([load-time types](../../src/scope/README.md#load-time-types)),
and every reader takes it. The items here carry a module through more of the
text: a view, a member of a view or of a body that captures, a nominal
parameter, a callee the text does not name, a view nested in a module, and an
opaque value a module holds. What it buys the language: a functor's call, a
view and a member read decided at build wherever the text shows the module,
so a refusal under one is the load's and
its instance is made before anything runs.

Each tracing item adds a way for a module binder to be known, and writes
that giver rather than one more test in each reader. Two items turn what the
walk keeps by convention into what its types hold, so a tracing item is held
to the walk's rules as it is written:
[reads that gather](gathering-read-doors.md) and
[an unfilled typing that writes nothing](unfilled-typing-writes.md). Over
those two, [one owner per group of the walk's tables](walk-state-owners.md)
splits the walk's state. What a `PassesName` edge carries is
[the binding graph](../../design/binding-graph.md#edges)'s, the walk and the
folds [the build](../../src/build/README.md)'s, and where the load's pass
runs [one build](../one-build/README.md)'s.

## Suggested order

The `Requires:` edges fix that the third item below follows the two before
it, and that the fifth, sixth and eighth follow
[every derived name is a name of the graph](../one-build/derived-names-in-the-graph.md).
The rest is a preference, chosen so no item rewrites what an earlier one
wrote and so what another project waits on comes before a leaf.

The first four are written against the walk as it stands. The fifth, sixth
and eighth each add a case to tree application under a binding, and wait on
[a decision](#what-the-tracing-items-wait-on). The seventh follows the sixth,
and the ninth shares a door with it.

1. [Reads that gather](gathering-read-doors.md) — makes a level's tables
   private, which leaves them few write doors.
2. [An unfilled typing that writes nothing](unfilled-typing-writes.md) — its
   write handle guards those doors.
3. [One owner per group of the walk's tables](walk-state-owners.md) — ahead of
   the tracing items, so each adds its tables to an owner and not to the one
   struct.
4. [An opaque value a module holds](opaque-module-members.md) — the one item
   with a program that panics today, where the others' refuse late. It rests
   on none of the three before it, so it can come first.
5. [A module passed through a view](views-traced.md) — the view tree node the
   next item reads members through. Waits on the decision.
6. [A module passed through a member of a view or of a body that captures](view-members-traced.md)
   — the member chain past a capturing body that the next item's functor
   result is read by. Waits on the decision.
7. [A callee read by a member path or a call's result](callees-read-by-path.md)
   — every direction decided.
8. [A module read out of a nominal parameter](nominal-parameters-traced.md) —
   the largest, with what a parameter binds still open and ruled with the
   decision. The last of the four
   [a view hiding by type alone](../types/views-hide-by-type.md) requires.
9. [An opaque view nested in a module, laid at load](opaque-views-nested-at-load.md)
   — a leaf that starts from an attribution, and shares its nested-view door
   with the sixth.

### What the tracing items wait on

A content tree's parts become names of the graph, each answered by the
crate's evaluation
([every derived name is a name of the graph](../one-build/derived-names-in-the-graph.md)).
Two directions of that item stay open: whether a tree that tree application
derives under a binding is answered by an evaluation under the view a call
passes or stays the domain's, and what a building node's name is bound to.

Three items here are written against tree application as the domain works it
out ([the domain](../../src/dispatch/graph/README.md#the-domain)):

- [A module passed through a view](views-traced.md) adds a view tree node
  and applies it to a binding.
- [A module passed through a member of a view or of a body that captures](view-members-traced.md)
  chooses between two ways of writing a body's captures into a member's
  tree. Under an evaluation neither is written: a member is a name answered
  under the view its captures give.
- [A module read out of a nominal parameter](nominal-parameters-traced.md)
  asks what a record or union parameter binds, which is the question of a
  building node's name asked of the same record value.

Written first, each adds a case that an evaluation then restates. So the two
directions are ruled with what a parameter binds, as one design, where that
item is planned, and each of the three requires it. The first four items are
needed whichever way it goes.

What bounds the answer: tree application has two callers. The walk applies a
tree as it types the text, before any graph is laid (`TreeFacts` in
[the walk's trees](../../src/dispatch/walk/trees.rs)), and the domain applies
one under a binding (`Applying` in
[`graph/modules.rs`](../../src/dispatch/graph/modules.rs)). An evaluation has
to serve both, and nothing yet shows that it can. Where it cannot, a derived
tree stays the domain's: the three items drop the edge and are written as
they stand, ahead of that item.

## Next items

This project's items not marked optional with no unshipped prerequisite — ready
to start. Regenerated by `python3 tools/doclinks.py sync-next`; do not edit by
hand.

- [A callee read by a member path or a call's result](callees-read-by-path.md)
- [Reads that gather](gathering-read-doors.md)
- [An opaque value a module holds](opaque-module-members.md)
- [An opaque view nested in a module, laid at load](opaque-views-nested-at-load.md)
- [An unfilled typing that writes nothing](unfilled-typing-writes.md)

## Unplanned work

Known gaps with no item behind them yet — recorded so they are not rediscovered
as surprises, not scheduled.

- **A statement and a use are bare indices.** Each is a `usize` into a
  level's dense tables in [`walk.rs`](../../src/dispatch/walk.rs), so one
  passed for the other compiles, where the walk's chain levels, shape
  addresses and units are types of their own
  ([`indices.rs`](../../src/dispatch/walk/indices.rs)). No item needs them
  apart yet.

- **Faults the walk's census suspects.** Read off the code and reproduced by
  no program yet, in [`walk.rs`](../../src/dispatch/walk.rs): `instance`
  asserts that `located` finds a variable in every open type, and it finds
  none in a derived name whose term's types are closed; a typing that keeps a
  use whole a second time leaves the first's entry in `selections`, which
  `selection_at` still returns; a part held in place in an entry unit that a
  body captures reaches an `expect` in
  [`records.rs`](../../src/scope/records.rs); and `keeps_scheme` and `bound`
  differ for a binder with no statement and for a statement that is neither a
  `LET` nor a registration. Each wants a program that reaches it, then a fix
  or a note of why none does.
- **A `:!` of a captured parameter typed at a `FOR ALL` name panics the
  load.** Under

  ```koan
  SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
  EXPR FOR ALL #[Elt] #(USE p :Elt) -> Number = #(
    EVAL #(($p :! Shaped).s + 1) -> Number
  )
  MODULE ma = (LET s = 1)
  PRINT (USE ma)
  ```

  the fold leaves a stored question to the run, and the assertion in
  [`substrate.rs`](../../src/program/substrate.rs) that it leaves none fails.
  The same retype outside the quote's code loads. It wants the question the
  fold leaves found, then a fix.
