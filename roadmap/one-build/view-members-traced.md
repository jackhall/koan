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

the first program below refuses the load and the second prints `start` and
then faults:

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

**Requires:** none.

**Unblocks:**

- [A view hides by type alone](../types/views-hide-by-type.md) — a view's barrier made of its types alone.
