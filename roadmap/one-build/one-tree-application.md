# One tree application

One evaluation of what the load knows of a module's content, with every name
it reads a name of the graph.

**Problem.** [Tree application](../../src/dispatch/graph/README.md#the-domain)
is written twice. The walk applies a content tree as it types the text
(`TreeFacts` in [the walk's trees](../../src/dispatch/walk/trees.rs)), and the
domain applies one under a binding (`Applying` in
[`graph/modules.rs`](../../src/dispatch/graph/modules.rs)).

The domain's copy is also a second evaluator beside the crate's. A
[derived name](../../src/build/README.md#derived-names) that no question
decides and the variable of a [path class](../../src/dispatch/README.md#paths)
are no names of the graph. The domain works each out again for every binding
it is asked under (`rebound` in
[`question.rs`](../../src/scope/question.rs)), behind memos of its own.

Where a path's root is no module, neither copy reads it. This prints `start`
and then faults with "`Carrier` names no binding visible here":

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
NEWTYPE Hop = :{c :Counter}
EXPR #(GO h :Hop) -> Str = #(
  (LET z :(h.c.Carrier) = h.c.zero)
  ("ok")
)
PRINT "start"
PRINT (GO (Hop {c = ints}))
```

A parameter declared at a `FOR ALL` name or at a union carries no name of the
graph. Only a binder holding a module carries one (`beside` in
[the walk's binders](../../src/dispatch/walk/binders.rs)), so `x :Elt` and
`y :Elt` are both typed by the one derived name `RETYPED TO Elt`.

**Acceptance criteria.**

- One evaluation over names serves the load, where names are open, and an
  instance, where they are bound. `TreeFacts` and `Applying` are one.
- Every derived name and every path class's variable is a name of the graph,
  answered by the crate. A test over the example programs counts none worked
  out otherwise, and one read from 8 sites and from 64 is answered once.
- The domain's `ask` and `apply` reduce one rule over the contents they are
  handed. The domain keeps no memo of derived names or path classes.
- The `Hop` program above prints `start`, then `ok`. A path through a field of
  a record or a newtype is a name with two bounds at load, bound as the value
  is.
- `a_type_member_a_binding_closes_is_read_off_a_body_with_a_member_left_open`
  ([`bound_modules.rs`](../../src/dispatch/tests/bound_modules.rs)) passes
  un-ignored.
- A `:|` view passed to a callee has a tree of its own: the application and
  `from*` over the tree of what it views. Under a binding it gives the view
  the run builds, digest for digest.
- A view whose application reads a module's path passes nothing. This prints
  `0`, and the load makes no instance of `SPIN` under a view:

  ```koan
  SIG Tagged FOR ALL #[Carrier Tag] = #[(VAL zero :Carrier)]
  MODULE ints = (LET zero = 0)
  EXPR #(SPIN g :Tagged n :Number) -> Number = #(
    MATCH n WITH #{
      0: (0),
      Number: (SPIN (g :| (Tagged WITH {Tag = g.Carrier})) (n - 1))
    }
  )
  PRINT (SPIN ints 3)
  ```

- What a parameter declared at a `FOR ALL` name or at a union carries is a
  name of the graph, laid at its binder as a module binder's carried name is,
  between `RETYPED TO Elt` and `Elt` written over names. Every question over a
  read of the parameter reads it, `x :Elt` and `y :Elt` are two names, and a
  name whose bounds a binding closes to one type is that type.
- Every other program prints what it printed, and the property laws hold
  unchanged ([properties](../../src/build/README.md#properties)).

**Directions.**

- *A content tree's parts — decided.* They are names of the graph, each
  answered by the crate's evaluation.
- *A callee's summary — decided.* Its parts are names of the callee's body,
  answered under the view a call passes. No tree is derived and kept apart.
- *A member of a body that captures — decided.* A name answered under the view
  its captures give. No capture is written into a tree.
- *What a parameter at a `FOR ALL` name or a union carries — decided.* A
  carried name of its binder, the mechanism a module parameter's carried type
  already has, never keyed by the static type's content.
- *What a record or union parameter binds — decided.* One name for each part
  its body's own sites read.
- *A view is its exposure — decided.* A view is canonical by its application
  and its underlying
  ([carriers and paths](../../design/modules.md#carriers-and-paths)), so a
  chain of views over one module takes finitely many values.
- *A pin over a module's path — decided.* Not followed: each turn of a loop
  would build its module over the last, and no declaration bounds that.
- *A pin over a type name — decided.* Followed, the name mentioned as built
  ([refusing a recursion that grows](../../bindgraph/README.md#refusing-a-recursion-that-grows)).
- *A type name passed a carrier read through a path over a view — open.* It
  passes nothing today. Recommended: leave it so, since mapped it feeds one
  view's content into a later view's pin.
- *A name answered at another bind site — open.* Laid once per body reading
  it, at the body's closing site; or derived by the crate where an earlier
  binding node binds it. Recommended: the first, which no program yet shows
  to fall short.
- *A term no binding closes — open.* A name made for that call, as today; or
  the crate's rigid, under which two readers of one such term no longer
  relate.
- *A quote in a tree — open.* It stays a leaf; or code becomes load content
  ([unplanned work](README.md#unplanned-work)). Recommended: a leaf.
- *The door that closes a record type under a frame's writes — deferred.* To
  [what the agent tier keeps](agent-tier-keeps.md), which rules where a type a
  frame closes stays warm.

## Dependencies

**Requires:**


**Unblocks:**

- [A module is followed through a value, to a bound](../module-tracing/followed-to-a-bound.md)
  — the one evaluation that follows it.
- [An opaque view nested in a module, laid at load](../module-tracing/opaque-views-nested-at-load.md)
  — the one door a nested view is built through.
- [Elaboration builds the graph](elaborate-into-the-graph.md) — content read
  without the walk.
