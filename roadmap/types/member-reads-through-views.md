# A member read through a view

A member chain through a view's nested module member, typed at load and read
where the program runs.

**Problem.** The load reads nothing through a view's tree. A path through a
view's nested module member resolves by class over a leaf on the view whose
chain nothing binds, so a rigid reaches the run. Over the `NESTED` prelude of
[`dispatch/tests/modules.rs`](../../src/dispatch/tests/modules.rs),
`PRINT v.inner.Extra` panics a debug build, "a rigid fact … reached the run"
([`records.rs`](../../src/scope/records.rs)), and faults a release build with
`` `Extra` names no binding visible here ``, where `LET i = v.inner` then
`i.Extra` names the member. `inner`'s declared type leaves `Extra` hidden;
only the nested view carries it.

A parameter bound to a view fails the same way, through its `LET` spelling
too. This prints `start` and then panics a debug build, or faults a release
build with `` `Carrier` names no binding visible here ``, though
`(VIA outer)` prints `0`:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0))
EXPR FOR ALL #[Cr] #(ECHO elem :(Counter WITH {Carrier = Cr})) -> Cr = #(elem.zero)
SIG Outer = #[(VAL inner :Counter)]
MODULE outer = ((LET inner = ints))

EXPR #(VIA o :Outer) -> Number = #(
  (LET i = o.inner)
  (ECHO i)
)

PRINT "start"
PRINT (VIA (outer :| Outer))
```

**Acceptance criteria.**

- A type path through a view's nested module member names the member the
  nested view hides: over the `NESTED` prelude, `PRINT v.inner.Extra` prints
  `Extra`, and `LET t :(v.inner.Extra) = v.inner.two` then `PRINT t` prints
  `Extra(s)`, as they do through `LET i = v.inner`. The test
  `a_path_through_a_nested_view_names_its_hidden_member` passes un-ignored.
- The program above runs in a debug and a release build, and prints what
  `(ECHO o.inner)` written in place prints.
- [Tree application](../../src/dispatch/graph/README.md#the-domain) reads a
  member chain through a view's tree, under a binding as at the load.

**Directions.**

- *A path through a nested view — decided.* The load reads a member through
  a view's tree: a step through a `Tree::View` yields the nested member's
  view tree — the underlying's member viewed at its declared application
  with the outer view's hidden sides, as `nested_view` builds it — its
  digest the run's nested view's
  ([`graph/trees.rs`](../../src/dispatch/graph/trees.rs) `read_step`).
- *What a view at a signature with no head parameter shows of a nested
  member — open.* [Carriers and paths](../../design/modules.md#carriers-and-paths)
  says a view's nested module member is a view of the underlying's in turn,
  with a carrier for each parameter its application leaves unpinned. Through
  `(outer :| Outer)` above, the run reads `inner` unsealed: over a `strs`
  whose `zero` is `"a"`, `v.inner.zero` prints `a`. Either the run seals the
  nested member, and the program above prints `Carrier(0)`, or the design
  says a view seals a nested member only under a carrier of its own, and it
  prints `0`.

## Dependencies

**Requires:** none.

**Unblocks:**

- [A module passed through a member of a view or of a body that captures](../one-build/view-members-traced.md) — the step a call's mapping reads through.
