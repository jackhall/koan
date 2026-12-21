# A graph built as it is asked

**Problem.** A `Text` is filled in and then laid whole
([graph.rs](../src/graph.rs)), and nothing answers before the lay. An
embedder that needs an answer to go on describing its text keeps an evaluator
of its own, with its own dependency order, memos and rule for recursion
beside the crate's.

**Acceptance criteria.**

- A builder takes an ask with its operands' contents or bounds. It gives the
  answer where the answer holds at every binding, and otherwise keeps the ask.
- A question is laid only with an ask kept, and its reads are the names its
  asks and arms mention. No embedder lists them.
- A name asked for and not yet described is described then, and kept. A name
  asked for while it is being described is a knot, closed by the
  [rule the crate has for knots](../README.md#instances).
- The builder records, for a body and unit, a type that a binding there is to
  close. Such a record moves no owner and makes no question.
- Finishing the builder runs every check [`lay`](../src/graph/lay.rs) runs,
  and gives the graph `lay` gives for the same description. `Text::lay` is
  gone.
- Property tests hold two laws: an answer given early is the one that asking
  after the finish gives; and the graph does not depend on the order in which
  names were asked for.

**Directions.**

- *What an answer given early leaves behind — decided.* Nothing: no question,
  node or edge.
- *An answer from a name that may yet lie in a recursion — open.* How a name is
  bounded depends on whether the text puts it in a recursion, which text not yet
  described can still do. Either the builder answers from a name only once
  everything that name can need is described, or it answers sooner from the
  name's declared bounds alone. Recommended: the first, since the second leaves
  asks unanswered that the text decides.

## Dependencies

[The graph written out and read back](graph-export.md) reads a laid graph and
does not wait on this item. Shipped second, it says "finish" where it says `lay`.

**Requires:** none.

**Unblocks:**

- [Elaboration builds the graph](../../roadmap/one-build/elaborate-into-the-graph.md)
  — the builder the typing rules ask.
