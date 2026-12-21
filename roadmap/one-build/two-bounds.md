# Every unknown type has two bounds

**Problem.** The [type lattice](../../lattice/src/types/README.md) gives a
variable a lower and an upper bound, and the load's typing works out both.
The graph declares both for every name, but the load works out a lower one
only for a decided name, the meet of its arms
([`lay.rs`](../../src/build/lay.rs)). Every site name is declared at `Never`
below, and a decided and a carried name read back `Never` as the lower through
their terms (`carried_ends` in [`derived.rs`](../../src/scope/derived.rs)). So a check
that fails for every binding is laid as one a binding may decide. Neither `PICK`
below returns a `LIST OF Str`, so `GO` works for no argument, yet this
prints `start` and then faults inside `GO`:

```koan
EXPR #(NEEDS xs :(LIST OF Str)) -> Str = #("strings")
EXPR #(PICK n :Number) -> :(LIST OF :(Number | Str)) = #([1 "a"])
EXPR #(PICK s :Str) -> :(LIST OF :(Number | Bool)) = #([1 true])
EXPR FOR ALL #{Elt: :(Number | Str)} #(GO x :Elt) -> Str = #(NEEDS (PICK x))
EXPR #(OUTER code :Block) -> Str = #(GO (EVAL code -> :(Number | Str)))
PRINT "start"
PRINT (OUTER #(1))
```

The load sees a result that is at most `LIST OF (Number | Str | Bool)`, under
which a `LIST OF Str` lies. Its lower bound, the meet of the two returns, is
`LIST OF Number`, which lies under no `LIST OF Str`.

**Acceptance criteria.**

- The program above refuses the load at `GO`'s definition and prints nothing.
- Every name koan declares in the graph has a lower and an upper bound, and no
  reader takes `Never` for a lower bound the load knew.
- A parameter `x :Elt` is a name of its own whose upper bound is `Elt`, and
  not the bound of `Elt`. Where one `FOR ALL` name lies under another, its
  bound names the other.
- [Every refusal's message](../../src/build/README.md#refusal) that gives a
  bound gives the one it was refused by.
- Each verdict the load gives today that changes from refused to loaded is a
  refusal no binding justifies, pinned by a test of that program, and the
  property laws hold unchanged
  ([properties](../../src/build/README.md#properties)).

**Directions.**

- *An expression whose two ends are worked out apart — decided.* It keeps
  both. A question or a call that reads it reads a name between the two. No
  rule has to give every expression one type.
- *The lower bound of `x :Elt` — open.* A value held at a list, record or
  nominal type carries exactly that type, and one held at a union need not.
  So the bound is `Elt` itself at a `LIST OF Number` and `Never` at
  `Number | Str`. Either it is a term that says so, and narrows as `Elt` is
  bound; or it is `Never`, and the question is asked again once `Elt` is.
  Recommended: the term, since the second loses a bound the first has.
- *The bounds check of a name declared widest — decided.* The crate keeps
  every content a name is given inside its declared bounds, reading them and
  comparing at both ends (`Known::within` in
  [`domain.rs`](../../bindgraph/src/domain.rs)), and koan declares many names
  at `Never` below and `Any` above, where no content can fall outside. The
  domain gains a way to say a name's bounds are widest, and the crate skips
  the check there, so only a name declared narrower pays for it.

## Dependencies

**Requires:** none.

**Unblocks:**

- [A check over a `FOR ALL` name holds at every binding](../types/checks-at-every-binding.md)
  — the bounds such a check is judged on.
- [One tree application](one-tree-application.md) — a part known by its
  bounds where its content is open.
