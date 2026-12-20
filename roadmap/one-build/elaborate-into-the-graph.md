# Elaboration builds the graph

One pass that types the text and writes the binding graph as it goes.

**Problem.** The load types the whole text in
[the walk](../../src/build/README.md#the-one-walk), settles it in the folds,
and lays the graph from what both recorded. Laying a question needs types, so
the typing runs first, and it runs without the graph. The walk therefore
keeps its own copy of what [`bindgraph`](../../bindgraph/README.md) does:
the order names depend on each other, which bind site owns what, how a
recursion is typed, and memos of each. A fault in one copy is no fault in the
other, and a rule that meets an undecided answer has to record something for
the fold to read, where several record "no".

**Acceptance criteria.**

- Each expression's typing rule runs once. It asks the graph's builder for
  each judgement, and only a judgement a binding may change is asked again.
- `src/dispatch/walk/`, `src/build/folds.rs`, the frontiers of the unit
  records, and the half of [`lay.rs`](../../src/build/lay.rs) that turns
  records into a text are gone. The typing rules are in
  [`src/elaborate/`](../../src/elaborate/README.md).
- No rule takes an undecided answer for "no". The candidates a
  `USING … SCOPE` header surfaces are a question the graph holds, and
  `header_picks` in [`layout.rs`](../../src/knot/module/layout.rs) no longer
  gives up where a binding may make two members one.
- A call whose callee recurs through it is typed by the crate's rule for a
  knot that carries one type.
- Where a frame stores each type, a quote's own refusal, which parts are held
  and which captures a solve names are facts the pass records of a body.
- Every program prints what it printed, and every refusal reads as it did.

**Directions.**

- *Types on demand — decided.* A rule that needs the type of a name not yet
  typed has it typed then. No pass orders the text first.
- *What an ask leaves — decided.* Nothing where it is answered at every
  binding. Otherwise a question, whose reads are the names its asks and arms
  mention.
- *How the rules move — open.* All at once, or one expression shape at a time
  with the walk reading the builder meanwhile.

## Dependencies

**Requires:**

- [A graph built as it is asked](../../bindgraph/roadmap/built-as-asked.md) —
  the builder the rules ask.
- [One tree application](one-tree-application.md) — a module's content read
  without the walk.
- [A check over a `FOR ALL` name holds at every binding](../types/checks-at-every-binding.md)
  — fewer judgements left open, so fewer to carry over.

**Unblocks:**

- [An `EVAL` types its code before it runs](eval-typed-at-entry.md) — the pass
  an entry runs over its code.
- [The run reads site answers](run-reads-site-answers.md) — where each
  expression shape's rule lives.
- [A small union split where it is bound](small-unions-split.md) — a body
  typed once per member.
