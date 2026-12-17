# A module passed through a view

A call's mapping written through a `:|` view over the caller's names, so the
load makes the callee's instance.

**Problem.** A call's mapping follows a passing tree node and a retype
([the binding graph's text](../../src/build/README.md#the-binding-graphs-text)).
A `:|` over a parameter maps nothing, so its callee's instance waits for a run cell
and a refusal the text decides faults at run
([refusal](../../src/build/README.md#refusal)). Under

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE strs = ((LET zero = "a"))
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
PRINT "start"
```

this prints `start` and then faults, though `USE (strs :| Counter)` at the
top level refuses the load:

```koan
EXPR #(VIA g :Counter) -> Number = #(USE (g :| Counter))
PRINT (VIA strs)
```

It faults alike with the view held by a `LET`, and over a view of a view.

**Acceptance criteria.**

- The mapping's content tree
  ([the load and the run](../../design/modules.md#the-load-and-the-run))
  takes a **view** tree node: the application and `from*` over the tree of
  the operand's underlying. Applying it to a binding gives the view a fresh
  load with the binding declared builds, digest for digest. A view whose fit
  refuses gives no content: the run refuses before the call.
- The program above refuses the load and prints nothing.
- Tests, each asserting the load makes the callee's instance: a body passing
  `(items :| Counter)` over its parameter `items`; a lambda passing its
  encloser's `view`, bound by `LET view = (items :| Counter)`; a view of a
  view; and a view pinned at a `FOR ALL` name of the body.
- A view or a retype whose application reads a module's path passes
  nothing. This program loads and prints `0`, and the load makes no instance
  of `SPIN` under a view:

  ```koan
  SIG Tagged FOR ALL #[Carrier Tag] = #[(VAL zero :Carrier)]
  MODULE ints = ((LET zero = 0))

  EXPR #(SPIN g :Tagged n :Number) -> Number = #(
    MATCH n WITH #{
      0: (0),
      Number: (SPIN (g :| (Tagged WITH {Tag = g.Carrier})) (n - 1))
    }
  )

  PRINT (SPIN ints 3)
  ```

- The instance laws draw a view passed to a callee, and hold unchanged
  ([properties](../../src/build/README.md#properties)).

**Directions.**

- *A view is its exposure — decided.* A view is canonical by its
  application and its underlying
  ([carriers and paths](../../design/modules.md#carriers-and-paths)), so a
  chain of views over one leaf takes finitely many values, the leaf is
  mentioned bare, and a retype under a view decides only whether the view is
  admitted.
- *A pin over a module's path — decided.* A view or a retype whose
  application reads a module's path is not followed. A view's content
  digests its application, so such a pin builds each turn's module over the
  last. No declaration bounds that, as a recursive type bounds
  [a recursion that grows its type](../../design/binding-graph.md#refusal),
  and a view minted at each hop of a loop is the run's to make.
- *A pin over a type name — decided.* A view or a retype at an application
  written over a `FOR ALL` name is followed, and the name is mentioned as
  built
  ([refusing a recursion that grows](../../bindgraph/README.md#refusing-a-recursion-that-grows)),
  since the application is a type the term builds.
- *A type name passed a carrier — open.* A type name whose argument's type
  is a carrier read through a path over a view passes nothing today. Leave
  it so, or map it. Recommended: leave it, since mapped it feeds one view's
  content into a later view's pin through the type name.

## Dependencies

The edge below is for a decision that item makes: whether a tree that tree
application derives under a binding is answered by an evaluation or stays the
domain's
([what the tracing items wait on](README.md#what-the-tracing-items-wait-on)).
The view tree node and its application to a binding are written in the shape
that decision gives. Where a derived tree stays the domain's, this item needs
the ruling alone and the edge goes.

**Requires:**

- [Every derived name is a name of the graph](../one-build/derived-names-in-the-graph.md)
  — rules whether a derived tree is answered by an evaluation.

**Unblocks:**

- [A view hides by type alone](../types/views-hide-by-type.md) — a view's barrier made of its types alone.
- [Every path class is a name of the graph](../one-build/path-classes-in-the-graph.md)
  — the view tree node a recipe reads.
