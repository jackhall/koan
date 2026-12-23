# A closed overload outranks a generic one it ties with

Where a closed candidate and a quantified one both admit an argument and
neither is more specific by what it admits, the closed one is selected.

**Problem.** Two candidates rank by what each admits: one is at least as
specific as another where the other's slots admit its own
([`class_at_least`](../../lattice/src/types/ranking.rs),
[ranking](../../src/dispatch/README.md#selection)). A slot typed at a
`FOR ALL` name bounded by `Number` and a slot at `Number` admit each other, so
they tie, and a use both admit is an ambiguity:

```koan
EXPR FOR ALL #{Elt: Number} #(DESCRIBE x :Elt) -> Str = #("generic")
EXPR #(DESCRIBE x :Number) -> Str = #("number")
PRINT (DESCRIBE 1)
```

```text
ambiguous call of `DESCRIBE _`: 2 overloads admit (Number) and none ranks first
```

Under an unbounded `FOR ALL #[Elt]` the same program prints `number`, since a
rigid `Elt` bounded by `Any` does not fit `Number`. A bound over an
encloser's name ties the same way once the encloser's name is bound. The
example under
[a bound over an encloser's name](../../design/binding-graph.md#what-a-module-a-record-and-a-union-bind)
refuses `(OUTER 1)`, where `Elt` is `Number`:

```koan
EXPR #(INNER y :Number) -> Str = #("outer")
EXPR FOR ALL #[Elt] #(OUTER x :Elt) -> Str = #(
  EXPR FOR ALL #{Tee: Elt} #(INNER y :Tee) -> Str = #("inner")
  INNER 5
)
PRINT (OUTER 1)
PRINT (OUTER "a")
```

```text
ambiguous call of `INNER _`: 2 overloads admit (Number) and none ranks first
```

**Acceptance criteria.**

- The `DESCRIBE` program above prints `number`.
- The `OUTER` program above prints `outer`, then `outer`.
- A quantified candidate more specific than a closed one by what it admits
  still outranks it: beside `EXPR #(DESCRIBE x :(Number | Str)) -> Str`, the
  quantified `DESCRIBE` above is selected for `DESCRIBE 1`.
- The ranking's laws hold unchanged
  ([laws](../../lattice/src/types/laws.md)): no answer changes when two
  candidates swap places in a list, and a use's selection at load and at the
  run agree.

**Directions.**

- *Which candidate a tie selects — decided.* The more specific one, and a
  closed candidate is more specific than a quantified one it ties with by what
  it admits.
- *Where the tie-break lives — open.* (1) In the selection's
  [`winner`](../../src/dispatch/select.rs), beside the rule that a builtin
  among several survivors wins: among survivors, a closed candidate wins over
  quantified ones. The lattice is unchanged. (2) In `class_at_least`, a
  quantified slot counting as at least as specific as a closed one only where
  it is strictly so. The elimination table then carries the tie-break, but
  this changes the [type lattice](../../lattice/src/types/README.md) and its
  verdict tables. Recommended: (1).
- *A name of the encloser's at the slot — open.* `EXPR #(INNER y :Elt)`
  nested under `FOR ALL #{Elt: Number}`, beside `INNER y :Number`, quantifies
  nothing of its own. Its slot is `Number` wherever `Elt` is, and the two tie
  ([ranking](../../src/dispatch/README.md#selection)). Either the tie
  stays an ambiguity, since neither candidate is quantified at the call, or
  the closed one wins here too. Recommended: the ambiguity stays.

## Dependencies

**Requires:** none.
