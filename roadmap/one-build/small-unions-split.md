# A small union split where it is bound

**Optional.** A `MATCH` over the value says the same thing today. Judging a use
member by member may take a new kind of question in the graph, which nothing
else needs yet.

**Problem.** A name declared at a union is judged at that union, so a use of it
needs one candidate that takes every member
([selection](../../src/dispatch/README.md#selection)):

```text
EXPR #(SHOW n :Number) -> Str = #("number")
EXPR #(SHOW s :Str) -> Str = #("string")
EXPR #(DESCRIBE v :(Number | Str)) -> Str = #(SHOW v)
```

`DESCRIBE` is refused, though the text names both members and what each would
select, and the program writes a `MATCH` whose arms are alike. So is `SHOW x`
over `x :Elt` under `FOR ALL #{Elt: :(Number | Str)}`, since `Elt` may be bound
to the union itself.

**Acceptance criteria.**

- `DESCRIBE` above loads, and so does its body over `x :Elt` under
  `FOR ALL #{Elt: :(Number | Str)}`, called with a value held at the union.
- Two reads of one name are one choice. With a `PAIR` over two `Number`s and one
  over two `Str`s, `PAIR v v` over `v :(Number | Str)` loads, and `PAIR v w`
  over `v` and `w` both so declared is refused.
- A name declared at a union asks which member it carries, and its bind site
  has one `BoundInstance` per member
  ([what a bind site binds](../../design/binding-graph.md#what-a-bind-site-binds));
  `DESCRIBE` above has two, each with its `SHOW` selected at build.
- A frame picks its instance by one test of the carried type as it binds; a
  test counts admissions of `SHOW` across calls of `DESCRIBE` and counts
  none.
- A body is split while the combinations of its split names, across all of
  its bind sites, number at most twelve. A body past twelve has one instance,
  in which each use over a split name has its arms laid at load. The run tests
  the value and takes one arm, and admits and ranks no candidate.
- A program that loads unsplit prints what it printed.

**Directions.**

- *What asks which member a name carries — open.* For a name declared at a union,
  a `NameQuestion` with one answer per member, so its bind site has an
  `AnswerBranch` per member. A `FOR ALL` name bounded by a union may be bound to
  the union, and its value then carries a member the binding does not name, which
  may need a new kind of question in [`bindgraph`](../../bindgraph/README.md).
- *Which names split — open.* A parameter and a statement's binder, each a
  single value with one answer per frame. A union inside a list or a dict has
  an answer per element, so it splits where an element is bound to a name — a
  `MATCH` arm's `it`, a `LET` — and never at the container's bind site. A
  record value's field is a single value and could split at the record's
  bind site, or wait until the field is bound to a name. Recommended: names
  only, a field when it is bound.
- *What counts toward twelve — decided.* The product over every bind site
  of the body, a statement's split multiplying the entry's.
- *Past twelve — decided.* The body is not split and is not refused. Each use
  is judged once per member, and the run picks between the answers.

## Dependencies

**Requires:**

- [Elaboration builds the graph](elaborate-into-the-graph.md) — a body typed
  once per member.

**Unblocks:**

- [A check settled arm by arm](../types/checks-by-arm.md) — a use over a name
  bounded by a union judged member by member.
