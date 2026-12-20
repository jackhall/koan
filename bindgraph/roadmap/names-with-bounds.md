# A name has two bounds

**Problem.** The crate knows a name as bound to content or as open, and an
open one reaches the domain as `None` ([the domain](../src/domain.rs)).
Whatever an embedder knows of an open name stays outside the crate, so no
question the crate asks can be answered from it. Koan keeps an upper bound of
its own beside some names, and a lower bound beside none.

**Acceptance criteria.**

- A name is declared with a lower and an upper term over earlier names. What
  they mention counts towards what the name waits on, and towards
  [a recursion that grows](../README.md#refusing-a-recursion-that-grows).
- An ask hands the domain each name's content, or its two bounds with the
  binding written in, and never a bare `None`.
- An answered name is bounded by the arms still possible: the join of their
  upper bounds above, the meet of their lower ones below.
- An open name, a rigid and a name of an unresolved knot each keep both
  bounds, and a view tells two names apart that differ in a bound alone.
- Property tests hold three laws over the crate's toy domain: content lies
  between its name's bounds; binding more only narrows them; and an answer
  given from bounds is the answer for every content between them.

**Directions.**

- *What a bound is — decided.* A term over names, written as a mapping is, so
  a bound that reads a name narrows as that name is bound.
- *Which end an ask reads — decided.* Both. The domain picks the end its
  question wants, and answers only where the answer holds across the two.

## Dependencies

**Requires:** none.

**Unblocks:**

- [A graph built as it is asked](built-as-asked.md) — an answer given while a
  name is still open.
- [Every unknown type has two bounds](../../roadmap/one-build/two-bounds.md) —
  koan's bounds laid in the graph.
