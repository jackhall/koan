# A module passed through a nominal value

A call's mapping written through a record value or a variant built over
content, a field read and a `MATCH` arm's `it`, so a recursion over a nominal recursive
type is traced.

**Problem.** A recursion over a nominal recursive type reaches its next
module through a field or a variant's payload, since only a nominal member
closes a type cycle. The load's content tree
([`tree.rs`](../../src/scope/tree.rs)) has no tree node for a record or
variant value, for a field read or for an arm's `it`, so a module read back
out of one is a leaf no binding substitutes and its call maps nothing. This
prints `start` and then faults:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE strs = ((LET zero = "a"))
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
UNION Link = #{More: Counter, End: Null}
SIG Node = #[(VAL next :Link)]
MODULE node = ((LET next = (Link.More strs)))

EXPR #(VIA n :Node) -> Number = #(
  MATCH n.next UNDER Link WITH #{More: (USE it), End: (0)}
)

PRINT "start"
PRINT (VIA node)
```

So does every hop of `WALK` in
`a_signature_in_a_recursive_group_types_a_list_of_modules`
([`dispatch/tests/modules.rs`](../../src/dispatch/tests/modules.rs)), whose
`(WALK it)` passes the module a member's union holds.

A `:|` over such a tree, `(it :| Counter)` over a parameter's part, has no
root to pin a path through, so the view rule does not type it. It is
narrowed through the meet rule to an interval
([`walk.rs`](../../src/dispatch/walk.rs)), which no binding closes to the
view a fresh load builds.

**Acceptance criteria.**

- A content tree
  ([the load and the run](../../design/modules.md#the-load-and-the-run))
  takes a **building** tree node, a record value or a variant built over
  content; a
  field read, read back through a building tree node; and an **arm** tree
  node, a `MATCH` arm's `it` read through to its scrutinee. A call's mapping
  follows each.
- Applying such a term to a binding
  ([tree application](../../src/dispatch/graph/README.md#the-domain)) gives
  the content a run binding the callee's parameter would bind, digest for
  digest. A field the value lacks and an arm the value misses give no
  content: the run refuses, or takes another arm, before the call.
- The program above refuses the load and prints nothing.
- In `a_signature_in_a_recursive_group_types_a_list_of_modules`, the load
  makes `WALK`'s instance under `first` and under `last`.
- A `:|` the view rule does not type, over a tree no binder roots, is typed
  by a derived name, and under a binding that closes its operand it is the
  view a fresh load with the binding declared builds. A test checks both at
  a meet no shown application spells.
- The instance laws draw a module passed through a record value, a variant
  and an arm, and hold unchanged
  ([properties](../../src/build/README.md#properties)).

**Directions.**

- *Modules in nominal values followed — decided.* A field read, an arm's
  `it` and the record value or variant built over content are tree nodes of
  every
  tree, not of the mapping alone. A building tree node is closed where its
  parts are and digests by the run's recipe for the record value or the
  variant; an
  arm tree node is never closed, and is keyed on its arm and its scrutinee's
  tree. A module read out of a record or union *parameter* is
  [its own item](nominal-parameters-traced.md): such a parameter binds no
  name.
- *What a tree mentions — decided.* A leaf under a field read or an arm is
  mentioned bare
  ([refusing a recursion that grows](../../bindgraph/README.md#refusing-a-recursion-that-grows)):
  each descends content, so a recursion over nominal data ends where the
  data ends.
- *A `:|` the view rule does not type — decided.* A derived-name term
  `DerivedTerm::View { tree, application, names }`: the view at the closed
  `application` of the module whose content tree is the source of the view
  tree of identity `tree`, which reads through `names`, the unknowns a mark
  on it marks. Its ends are `Never` up to the empty signature, and
  `each_type` visits the application. The walk types such a `:|` by laying
  that name, except over a tree no binding can substitute (an `Unnamed`
  leaf), where the meet-rule narrowing stays. A binding closes it through a
  `Binds::view`: the tree the binding substitutes for `tree`; where that
  tree is closed, the view a fresh load builds over it, and where it stays
  open, the name of the view over the tree it leaves. `bound_derived` hands
  a `View` term to `Binds::view` rather than substituting its types.

## Dependencies

**Requires:** none — the tree term these tree nodes join is laid.

**Unblocks:**

- [A module read out of a nominal parameter](nominal-parameters-traced.md) — follows the tree past a record or union parameter.
- [Types held in record values](../types/types-in-records.md) — a path through a record value, read by content.
- [A view hides by type alone](../types/views-hide-by-type.md) — a view's barrier made of its types alone.
