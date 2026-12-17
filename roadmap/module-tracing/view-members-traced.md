# A module passed through a member of a view or of a body that captures

A call's mapping read through a member chain past a view, and past a body
that captures.

**Problem.** A call's mapping reads a member chain over a parameter out of
the binding's closed tree through bodies that capture nothing
([the binding graph's text](../../src/build/README.md#the-binding-graphs-text)).
A binding to a module a capturing body built ends the chain, so the callee's
instance waits for a run cell. Under

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Outer = #[(VAL inner :Counter)]
MODULE strs = ((LET zero = "a"))
MODULE outer = ((LET inner = strs))
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
EXPR #(VIA o :Outer) -> Number = #(USE o.inner)
PRINT "start"
```

the first program below refuses the load and the other two print `start`
and then fault:

- **A parameter bound to a view.** Tree application reads a member through a
  view's tree as the run's view builds it, so the load sees `Carrier, which
  can never satisfy Number`:

  ```koan
  PRINT (VIA (outer :| Outer))
  ```

- **A parameter bound to a module a capturing body built.** A member's laid
  tree is written over its body's own captures, and tree application gives
  it only where it is closed or the body captures nothing (`member` in
  [`graph/modules.rs`](../../src/dispatch/graph/modules.rs)); elsewhere it is
  a leaf no binder names:

  ```koan
  EXPR #(BUILD m :Counter) -> Outer = #(
    MODULE made OVER #[m] = ((LET inner = m))
  )
  LET built = (BUILD strs)
  PRINT (VIA built)
  ```

- **A member bound to a record value or a construction in such a body.** A
  record literal or a construction read through a body's tree is a leaf, as
  a call is (`tree_read` in [the walk's trees](../../src/dispatch/walk/trees.rs)):

  ```koan
  SIG Boxed = #[(VAL inner :{c :Counter})]
  EXPR #(THROUGH o :Boxed) -> Number = #(USE o.inner.c)
  EXPR #(WRAP m :Counter) -> Boxed = #(
    MODULE made OVER #[m] = ((LET inner = {c = m}))
  )
  LET wrapped = (WRAP strs)
  PRINT (THROUGH wrapped)
  ```

The suite ignores
`a_type_member_a_binding_closes_is_read_off_a_body_with_a_member_left_open`
([`bound_modules.rs`](../../src/dispatch/tests/bound_modules.rs)) for the
second.

**Acceptance criteria.**

- The three programs above refuse the load and print nothing.
- Under a binding of `o` to a view or to a module a capturing body built,
  applying the mapping's term
  ([tree application](../../src/dispatch/graph/README.md#the-domain)) gives
  the member the run reads there, digest for digest, through a record value
  or a construction the body built as through a name.
- `a_type_member_a_binding_closes_is_read_off_a_body_with_a_member_left_open`
  passes un-ignored.
- The instance laws hold unchanged
  ([properties](../../src/build/README.md#properties)).

**Directions.**

- *A member through a body that captures — open.* Tree application writes
  the captures of the body's tree it reads through into the member's laid
  tree, as a call's unfold writes its arguments into a summary; or the load
  lays, beside each closed tree of a capturing body, its members' trees with
  the captures written in. Recommended: the first, which lays nothing a
  binding does not ask for.

## Dependencies

The edge below is for a decision that item makes: whether a tree that tree
application derives under a binding is answered by an evaluation or stays the
domain's
([what the tracing items wait on](README.md#what-the-tracing-items-wait-on)).
Both options of the open direction write captures into a tree, and under an
evaluation neither is written. Where a derived tree stays the domain's, this
item needs the ruling alone and the edge goes.

**Requires:**

- [Every derived name is a name of the graph](../one-build/derived-names-in-the-graph.md)
  — rules whether a derived tree is answered by an evaluation.

**Unblocks:**

- [A view hides by type alone](../types/views-hide-by-type.md) — a view's barrier made of its types alone.
- [Every path class is a name of the graph](../one-build/path-classes-in-the-graph.md)
  — a member chain a recipe reads.
