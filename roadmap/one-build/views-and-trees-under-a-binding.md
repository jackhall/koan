# A view and a content tree under a binding

A `LET`-held view whose static type holds at every binding, and a test door
that reads a content tree with a binding written in.

**Problem.** Two gaps sit under every item that traces a module through a
call.

A `:|` held whole by a `LET`, at an application written over a name and
leaving a head parameter unpinned, is typed as a retype is: exactly its
application, the unpinned parameter pinned at the path through the binder
(`bound_at_its_paths`, where the view typing in
[`walk.rs`](../../src/dispatch/walk.rs) finds the application open). A view
is not stamped at that application: it carries the view's own signature
([static types](../../src/dispatch/README.md#static-types)). So the static
type does not hold the value:

```koan
SIG Pair FOR ALL #[Carrier Tag] = #[(VAL zero :Carrier) (VAL one :Tag)]
MODULE ints = ((LET zero = 0) (LET one = 1))

EXPR FOR ALL #[Elem] #(ONCE t :Elem) -> Any = #(
  (LET v = (ints :| (Pair WITH {Tag = Elem})))
  (v.zero)
)

PRINT (ONCE 1)
```

A debug build panics at the `:|`, "the carried type lies within the
load-time static type" ([`evaluate.rs`](../../src/dispatch/evaluate.rs)); a
release build prints `Carrier(0)`. It panics alike over a module parameter in
`ints`'s place, and inside a closure of `ONCE`. The same view written in
place, at a closed application, or with every parameter pinned, is typed by
the view rule or at most its application, and runs.

The dispatch suite's door (`Door::under` in
[`under.rs`](../../src/dispatch/tests/under.rs)) reads a frame's facts under
a binding, and writes the binding into types alone: `Facts::content` and
`Facts::view_tree` hand back what the load's unit record holds
([`records.rs`](../../src/scope/records.rs)). No run frame reads a content
tree under a binding, so nothing is wrong where a program runs, but the suite
cannot set a tree under a binding beside a fresh load's. Nine tests are
ignored for it, eight in
[`bound_modules.rs`](../../src/dispatch/tests/bound_modules.rs) and one in
[`bound_types.rs`](../../src/dispatch/tests/bound_types.rs). Six need the
binding written into the load's tree.
`a_binding_of_a_captured_module_binder_closes_its_capture_as_its_source`
reads a quote's records under its encloser's frame, which no run does.
`an_argument_retyped_to_a_name_is_retyped_as_the_binding_closes_it` compares
the door with the tree a fresh load records for a binder only because the
walk records one for every module binder, read or not; the load as written
records none, since nothing in the program reads the binder's content.
`a_type_member_a_binding_closes_is_read_off_a_body_with_a_member_left_open`
reads a member through a body that captures, which is
[another item](view-members-traced.md)'s.

**Acceptance criteria.**

- The program above prints `Carrier(0)` in a debug build, and so do its
  spellings over a module parameter and inside a closure of `ONCE`. A test
  runs each.
- The static type of a `LET`-held `:|` at an application written over a name
  holds the type its value carries under every binding, and the instance
  laws draw such a view
  ([properties](../../src/build/README.md#properties)).
- The door reads a content tree and a view's tree under a binding as a fresh
  load with the binding declared reads them, and the six tests pass
  un-ignored.
- `a_binding_of_a_captured_module_binder_closes_its_capture_as_its_source`
  and `an_argument_retyped_to_a_name_is_retyped_as_the_binding_closes_it` are
  deleted, and the suite ignores no test for what the door reads under a
  binding, but
  `a_type_member_a_binding_closes_is_read_off_a_body_with_a_member_left_open`.

**Directions.**

- *Which rule types the held view — decided.* The view rule over the shown
  application, a [derived name](../../src/build/README.md#derived-names) a
  binding closes to the view's signature, as the closed-application path
  beside it does; `Rule::View` already has its bounds and its spelling over
  names ([`rule.rs`](../../src/scope/rule.rs)). The held view is then exact
  at load and under every binding.
- *How the door reads a tree — decided.* The door calls tree application
  itself, through a test-only function beside `rebound_under`
  ([`graph.rs`](../../src/dispatch/graph.rs)) that shares what
  `rebound_under` builds of the binding. `Facts::content` stays the load's
  record, which a frame's seam logic reads
  ([`body.rs`](../../src/program/body.rs)), and no production reader needs a
  tree under a binding.
- *The two tests the door does not serve — decided.* Both are deleted: the
  `$` capture test restates
  `an_eval_frame_types_its_code_over_its_dollar_names_as_they_bind` under a
  frame no run builds, and the retyped-argument test checks a tree no fact of
  its program reads.

## Dependencies

**Requires:** none.

**Unblocks:**

- [A module passed through an alias, a capture, a retype or a member read](aliases-and-captures-traced.md) — the door is the oracle for its trees.
- [A module passed through a view](views-traced.md) — a held view's static type holds before a mapping carries one.
