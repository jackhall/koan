# A module passed through an alias, a capture, a retype or a member read

A call's `PassesName` mapping written as a content tree over the caller's
names, so the load makes the callee's instance where the text passes a module
on through a `LET` alias, a capture, a retype or a member read.

**Problem.** A call's mapping gives its callee's module names load content,
or a parameter of the caller's own body passed on bare at its own declared
type (`Passing::Fixed` in [`site.rs`](../../src/scope/site.rs),
`fixed_argument` in [`walk/trees.rs`](../../src/dispatch/walk/trees.rs),
`slots_mapped` in [`lay.rs`](../../src/build/lay.rs)). Anything else the text
builds from a parameter maps nothing. The callee's instance then waits for a
run cell, and a refusal the text decides under the caller's binding faults at
run where a bare pass refuses the load
([refusal](../../src/build/README.md#refusal)). Under

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0))
MODULE strs = ((LET zero = "a"))
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Any = #(NEEDS m.zero)
EXPR #(ID m :Counter) -> Counter = #(m)
PRINT "start"
```

`USE strs` refuses, since `strs.zero` is a `Str`. This refuses the load,
naming `(USE g)`:

```koan
EXPR #(VIA g :Counter) -> Any = #(USE g)
PRINT (VIA strs)
```

Each of these prints `start` and then faults:

```koan
EXPR #(VIA g :Counter) -> Any = #(
  (LET h = g)
  (USE h)
)
PRINT (VIA strs)
```

```koan
EXPR #(VIA g :Counter) -> Any = #(
  (LET f = (FN :{k :Number} -> Any = #(USE g)))
  (f {k = 1})
)
PRINT (VIA strs)
```

```koan
EXPR #(VIA g :Counter) -> Any = #(USE (g :! Counter))
PRINT (VIA strs)
```

```koan
EXPR #(VIA g :Module) -> Any = #(USE g)
PRINT (VIA strs)
```

```koan
SIG Outer = #[(VAL inner :Counter)]
MODULE outer = ((LET inner = strs))
EXPR #(VIA o :Outer) -> Any = #(USE o.inner)
PRINT (VIA outer)
```

```koan
EXPR #(VIA g :Counter) -> Any = #(
  (LET h = (ID g))
  (USE h)
)
PRINT (VIA strs)
```

At the top level, where it is load content, `LET alias = strs` then
`USE alias` refuses the load. This one prints `start` and then `5`, where the
same body over a captured `FOR ALL` name refuses the load:

```koan
EXPR #(VIA g :Counter) -> Any = #(
  (LET f = (FN :{k :Number} -> Any = #(USE g)))
  (5)
)
PRINT (VIA strs)
```

**Acceptance criteria.**

- A call's mapping gives a callee's module names a term over the caller's
  names, a **content tree**
  ([the load and the run](../../design/modules.md#the-load-and-the-run)).
  Every leaf is load content or a binder of a body on the site's lexical
  chain, read through a chain of members. Its tree nodes are a `LET` alias
  read through to its right side, a capture, and a retype at a closed type: a
  `:!`, an annotated binder, and the declared type of the callee's own
  parameter.
- Applying such a term to a binding
  ([tree application](../../src/dispatch/graph/README.md#the-domain))
  gives the content a run binding the callee's parameter would bind, digest
  for digest, so the instance the load makes is the one the run cell finds.
  A retype that *fits* refuses, and a member the value lacks, give no
  content: the run refuses before the call.
- Each of the six faulting programs above refuses the load and prints
  nothing, and so does the program whose closure is never called.
- Tests, each asserting the load makes the callee's instance: a nested body
  passing its encloser's module parameter; a parameter passed bare at a
  closed declared type other than its own; a `:!` over a parameter; a member
  read out of a parameter; and a `LET` bound to a call that unfolds to its
  argument.
- A body passing a member of its parameter back to itself, over a module
  nested two deep through an `Any` member, builds: laying the graph does not
  refuse it as a recursion that grows
  ([refusing a recursion that grows](../../bindgraph/README.md#refusing-a-recursion-that-grows)).
- The instance laws draw an alias, a capture, a retype and a member read
  passed to a callee, and hold unchanged
  ([properties](../../src/build/README.md#properties)).

**Directions.**

- *A content tree, not a path — decided.* The load reads every
  module-valued expression as a content tree, digested by the run's own
  recipe, and a path from one parameter is its one-leaf case. A retype is the
  last type over the bare digest, so the tree records no order of steps.
- *Which tree nodes are followed — decided.* The passing tree nodes and a
  retype at a closed type take finitely many values over a fixed leaf. A view
  is [its own item](views-traced.md), and so is
  [a record value or a variant](nominal-values-traced.md). A wrapping tree node, a
  body or knot over a parameter, is a code digest over the parameter's
  content, which grows round a cycle of the call graph: its content is
  [a callee read by a member path or a call's result](callees-read-by-path.md)'s
  and [partial evaluation](partial-evaluation.md)'s ground.
- *A member chain over a leaf followed — decided.* The load cannot see into
  a parameter, but tree application holds the binding's closed tree and
  reads the member's tree out of it, to any depth through bodies that
  capture nothing. A view or a body that captures ends it until
  [their item](view-members-traced.md) ships; a list or a dictionary, a
  wrapping tree node or a call the load does not unfold ends it.
- *What a tree mentions — decided.* A leaf under an alias, a capture, a
  retype or a member chain is mentioned bare
  ([refusing a recursion that grows](../../bindgraph/README.md#refusing-a-recursion-that-grows)):
  none of them deepens content.
- *Where the alias stops — decided.* A `LET` is followed where its right
  side is. One bound to a call that unfolds is followed through the tree the
  call unfolds to. One bound to a call that does not unfold is a leaf on its
  holder, which passes what an answer gives the holder's names
  ([the binding graph's text](../../src/build/README.md#the-binding-graphs-text)).
  One reading a `USING … SCOPE` surfaced name is not followed, since the load
  cannot type those from content
  ([frontiers and seams](../../src/build/README.md#frontiers-and-seams)).
- *A closure never called — decided.* A call inside a closure that reads
  only its encloser's names is owned by the encloser's entry
  ([which bind site owns a question](../../design/binding-graph.md#which-bind-site-owns-a-question)),
  so its refusal refuses the load whether or not the closure is called, as a
  captured `FOR ALL` name's does.
- *The carrier — open.* The tree takes `Fixed::Passed`'s place
  ([`records.rs`](../../src/scope/records.rs)), its one-leaf case the bare
  pass, each leaf addressed by its home body; the fold writes the callee's
  carried and content names as two terms over the one tree; the domain
  applies them through tree application; and `Traced.fixed`, which only the
  type enumeration reads, goes. Or a `Passing` variant beside `Fixed`.
  Recommended: the first, which generalizes the carrier the bare pass rides.

## Dependencies

A parameter declared `:Any` and held by a `:!` names no module binder until
[a module pinned at its paths however it is held](../types/module-binder-by-hold.md)
ships, so a pass through one maps nothing.

**Requires:**

- [A view and a content tree under a binding](views-and-trees-under-a-binding.md) — the suite's door reads a tree under a binding, the oracle for this item's trees.

**Unblocks:**

- [A module passed through a view](views-traced.md) — adds the view tree node to the term.
- [A module passed through a member of a view or of a body that captures](view-members-traced.md) — reads the member chain past both.
- [A module passed through a nominal value](nominal-values-traced.md) — adds the building and arm tree nodes.
