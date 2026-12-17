# Every derived name is a name of the graph

One evaluator for derived names: each a name the crate's evaluation answers,
at the load and at a frame alike.

**Problem.** The graph's text lays two kinds of name: the site names, and the
decided derived names as answered names
([the binding graph's text](../../src/build/README.md#the-binding-graphs-text)).
Every other [derived name](../../src/build/README.md#derived-names) is read
through. A question reading one reads the names its term is written over, and
the crate's evaluation never answers it
([instances](../../bindgraph/README.md#instances)).

Koan's domain works such a name out instead, each time a question is asked
under a binding. It writes the binding into the name's term and into every
term that term reads (`rebound` in
[`question.rs`](../../src/scope/question.rs)). That is a second evaluator
beside the crate's, with its own store: a term n readers share is reached
along every path to it, so the domain keeps a memo of derived names for each
binding it is asked under
([the domain](../../src/dispatch/graph/README.md#the-domain)), and tree
application keeps another for the views and restamps of a content tree. A
third holds each use's selection and each `MATCH`'s arms decided whole, which
each of its questions reads one member of (`Decision` in
[`question.rs`](../../src/scope/question.rs)). Each structure shared this way
needs a memo of its own, and one without it is walked once per path.

A call passing a module maps its callee's carried and content names by two
terms over the one content tree, and each term applies the tree again
(`GraphDomain::apply`'s `GraphTerm::Tree` arm in
[`graph.rs`](../../src/dispatch/graph.rs) calls `passed` once per term). So
each time a run cell makes an instance, the domain substitutes the tree and
reads its operand twice, keeping one half each time.

A frame pays again. A frame making an instance, and a frame closing a record
type under what it has written (`instance` and `with_writes` in
[`graph.rs`](../../src/dispatch/graph.rs)), names afresh each rigid name,
each open name and each term its binding cannot close, in a table that lives
for that one call (`Minted`). Over the library suite about half of the names
so made are rigid or open names, each fixed by its address in the text.

**Acceptance criteria.**

- Every derived name the load lays whose term reads no path class is a name
  of the graph, answered by the crate's evaluation. A test over the example
  programs counts no such name read through.
- A derived name read from n sites under one binding is answered once: a
  test counts one answer at 8 sites and at 64.
- The domain's `ask` and `apply` reduce one rule over the contents they are
  handed, and write a binding into no operand's term. The domain keeps no
  memo of derived names per binding.
- A frame making an instance and a frame closing a record type under its
  writes take each derived name from the crate, as the load does.
- Every program prints what it printed before, every refusal reads as it
  did, and the property laws hold unchanged
  ([properties](../../src/build/README.md#properties)).

**Directions.**

- *Which names and which doors — decided.* Every derived name, at the load's
  door and at both of a frame's. A path class's variable is
  [the next item](path-classes-in-the-graph.md)'s.
- *What the graph is laid for — decided.* An instance is what a backend
  compiles ([unplanned work](../performance/README.md#unplanned-work)), and a
  program's text leaves no check to a value
  ([a check over a `FOR ALL` name](../types/checks-at-every-binding.md)). The
  one typing made as the program runs is an `EVAL`'s, of its code at its
  frame's entry ([an `EVAL` types its code](eval-typed-at-entry.md)). So no
  name's type waits on what a value carries.
- *A name answered at another bind site — open.* An evaluation waits only on
  the answered names its own binding node binds and reads any other off its
  view ([instances](../../bindgraph/README.md#instances)), and a frame's view
  holds site names alone. Each name is laid once per body reading it, at the
  body's closing site, as a decided name is; or the crate derives a name an
  earlier binding node binds; or a frame derives each such name before its
  lookup. No program yet shows that the first falls short.
- *The door that closes a record type under a frame's writes — open.* It is
  no instance call, and the crate keeps no content between calls, so through
  the crate each close derives its names again. Ruled with
  [what the agent tier keeps](agent-tier-keeps.md), which decides where a
  type a frame closes stays warm.
- *A term no binding closes — open.* A name made for that call, as today, or
  the crate's rigid, under which two readers of one such term no longer
  relate. Over the library suite and 219 small programs no name made at a
  call is ever written into again under a later binding, so either way the
  domain reduces one rule and never walks back into what it named.
- *A rigid or an open name — open.* Laid with the graph, one per name, since
  each is named by its address; or named per call as today. Recommended:
  laid with the graph.
- *A content tree's parts — decided.* They become names of the graph, each
  answered by the crate's evaluation, rather than trees interned as type
  nodes are.
- *A tree that tree application derives under a binding — open.* It does not
  exist when the text is laid, and a laid graph takes no name. Tree
  application becomes an evaluation: a callee's summary's parts are names of
  the callee's body, answered under the view a call passes, and an arm node
  is a question with an edge on each arm; or a derived tree stays the
  domain's, worked out once per application.
- *What a building node's name is bound to — open.* A record value or a
  variant over its parts is no module. Its digest alone, a content beside the
  three a binding gives
  ([names and content](../../src/dispatch/graph/README.md#names-and-content));
  or a building node is no name, and stays a part of the name that holds it.
- *A quote in a tree — open.* A knot holding a quote is a leaf
  ([the load and the run](../../design/modules.md#the-load-and-the-run)), and
  a code value's digest covers the values its `$` names bind, so a name bound
  to one reads plain values. It stays a leaf; or code becomes load content,
  with [code traced through a parameter](README.md#unplanned-work).
  Recommended: it stays a leaf.
- *A selection or a `MATCH`'s arms decided whole — open.* The domain's memo
  of them stays, one per binding; or the graph lays each decision once, for
  each member's question to read.

## Dependencies

Laying each rigid and open name with the graph needs neither prerequisite and
can ship ahead of them.

**Requires:**

- [What the agent tier keeps](agent-tier-keeps.md) — where a type a frame
  closes stays warm.
- [A module member is born at its static union](../types/union-members-born-at-static-type.md)
  — an inexact module binder leaves a frame types it cannot close.

**Unblocks:**

- [Every path class is a name of the graph](path-classes-in-the-graph.md) —
  a derived name written over a path class.
- [A module passed through a view](../module-tracing/views-traced.md) — the
  shape a view tree node's application takes.
- [A module passed through a member of a view or of a body that captures](../module-tracing/view-members-traced.md)
  — whether a member's captures are written into a tree.
- [A module read out of a nominal parameter](../module-tracing/nominal-parameters-traced.md)
  — what a building node's name is bound to.
