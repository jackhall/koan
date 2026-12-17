# Every path class is a name of the graph

A path class's variable as a name the crate's evaluation answers, so the
domain evaluates nothing of its own.

**Problem.** A [path class](../../src/dispatch/README.md#paths)'s variable is
no name of the graph. A question reading one reads the names its recipe
reads ([the binding graph's text](../../src/build/README.md#the-binding-graphs-text)),
and koan's domain works out what a binding makes the class, by module
substitution over the class's recipe tree, once per binding it is asked under
([the domain](../../src/dispatch/graph/README.md#the-domain)).

Two things follow from the class being no name. A decided derived name with
an arm written over a path class is not answered: it is read through its
question and arms (`answered` in [`lay.rs`](../../src/build/lay.rs)). And a
class a binding renames another to is filed nowhere, since it never leaves
the asks made under that binding
([`modules.rs`](../../src/dispatch/graph/modules.rs)).

**Acceptance criteria.**

- Every path class's variable the load lays is a name of the graph, answered
  by the crate's evaluation. A test over the example programs counts none
  read through its recipe.
- No decided derived name is read through its question and arms: one with an
  arm written over a path class is an answered name.
- The domain keeps no memo of path classes per binding.
- Every program prints what it printed before, every refusal reads as it
  did, and the property laws hold unchanged
  ([properties](../../src/build/README.md#properties)).

**Directions.**

- *A renamed class's recipe — open.* As a name's content a renamed class
  crosses an edge, so its recipe must be found outside the ask that made it:
  in a table that lives for the call, as a term no binding closes is named;
  or laid with the graph, where the renamings a text allows are finite.
- *What a nominal parameter's class reads — deferred.* To
  [a module read out of a nominal parameter](../module-tracing/nominal-parameters-traced.md),
  whose open direction decides what such a parameter binds, and so which
  names its class's term mentions.
- *A class read through a view or a member chain — deferred.* To
  [a module passed through a view](../module-tracing/views-traced.md) and
  [a module passed through a member of a view](../module-tracing/view-members-traced.md),
  which add the tree nodes a recipe is written over.

## Dependencies

**Requires:**

- [Every derived name is a name of the graph](derived-names-in-the-graph.md)
  — a derived name written over a path class.
- [A module read out of a nominal parameter](../module-tracing/nominal-parameters-traced.md)
  — what a nominal parameter binds.
- [A module passed through a view](../module-tracing/views-traced.md) — the
  view tree node a recipe reads.
- [A module passed through a member of a view or of a body that captures](../module-tracing/view-members-traced.md)
  — a member chain a recipe reads.

**Unblocks:** none — a leaf.
