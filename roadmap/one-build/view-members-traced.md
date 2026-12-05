# A module passed through a member of a view or of a body that captures

A call's mapping read through a member chain past a view, and past a body
that captures.

**Problem.** Under
[a module passed through an alias, a capture, a retype or a member read](aliases-and-captures-traced.md)
a member chain over a parameter is read out of the binding's closed tree
through bodies that capture nothing. Two bindings end the chain, so the
callee's instance waits for a run cell. Under

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Outer = #[(VAL inner :Counter)]
MODULE strs = ((LET zero = "a"))
MODULE outer = ((LET inner = strs))
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Any = #(NEEDS m.zero)
EXPR #(VIA o :Outer) -> Any = #(USE o.inner)
PRINT "start"
```

each of these prints `start` and then faults:

- **A parameter bound to a view.** Tree application reads no member through
  a view's tree:

  ```koan
  PRINT (VIA (outer :| Outer))
  ```

- **A parameter bound to a module a capturing body built.** A member's laid
  tree is written over its body's own captures, and tree application gives
  it only where it is closed or the body captures nothing (`member` in
  [`graph/modules.rs`](../../src/dispatch/graph/modules.rs)); elsewhere it is
  a leaf no binder names:

  ```koan
  EXPR #(BUILD m :Counter) -> Module = #(
    MODULE made OVER #[m] = ((LET inner = m))
  )
  LET built = (BUILD strs)
  PRINT (VIA built)
  ```

The suite ignores
`a_type_member_a_binding_closes_is_read_off_a_body_with_a_member_left_open`
([`bound_modules.rs`](../../src/dispatch/tests/bound_modules.rs)) for the
second.

**Acceptance criteria.**

- Both programs above refuse the load and print nothing.
- Under a binding of `o` to a view or to a module a capturing body built,
  applying the mapping's term
  ([tree application](../../src/dispatch/graph/README.md#the-domain)) gives
  the member the run reads there, digest for digest.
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

**Requires:**

- [A module passed through an alias, a capture, a retype or a member read](aliases-and-captures-traced.md) — the member chain this reads further.
- [A member read through a view](../types/member-reads-through-views.md) — tree application's step through a view's tree.

**Unblocks:** none — a leaf.
