# A module member is born at its static union

A `MODULE` or `GROUP` member whose static type is a union, born at that union
whether or not the member is annotated.

**Problem.** A member annotated at a union is born at it: the module's
signature declares the member at the union, while its value keeps its own
variant ([where a call runs](../../design/gradual-typing.md#where-a-call-runs)).
An unannotated member whose static type is the same union is born at what its
value carries, so two modules that differ by an annotation alone tie two
signatures:

```koan
EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)
MODULE ma = (LET s = (WIDE 1))
MODULE mb = (LET s :(Number | Str) = (WIDE 1))
PRINT ma
PRINT mb
```

```text
SIG (s: Number)
SIG (s: :(Number | Str))
```

`WIDE`'s declared return says what `mb`'s annotation says. The same holds
where the union is written on a binder the member reads, and where no
declaration writes it at all. The first of these prints `SIG (s: Number)`, the
second `SIG (s: Str)`:

```koan
LET v :(Number | Str) = 1
MODULE mv = (LET s = v)
PRINT mv
```

```koan
LET v :(Number | Str) = 1
MODULE mm = (LET s = (MATCH v WITH #{
  Number: ("a number")
  Str: (0)
}))
PRINT mm
```

A functor's result is pinned the same way. This prints a signature pinned
`WITH {Shape = Number}`:

```koan
SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(HOLD v :(Number | Str)) -> Shaped = #(
  MODULE made OVER #[v] = (LET s = v))
PRINT (HOLD 1)
```

The load knows such a member only up to its union, so the module's binder is
no longer the signature the load ties but exactly the type it carries
([static types](../../src/dispatch/README.md#static-types)), known when the
program runs. A frame that binds a `:Module` parameter to `ma` then leaves
types it cannot close. Under `SIG Shaped` and `WIDE` above, the frame of `GO`
names six such types afresh
([`Minted`](../../src/dispatch/graph.rs)), and none once `s` is annotated:

```koan
EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)
MODULE ma = (LET s = (WIDE 1))
EXPR #(GO p :Module) -> Null = #(
  PRINT (READ (p :| Shaped))
  null)
PRINT (GO ma)
```

**Acceptance criteria.**

- `PRINT ma` above prints `SIG (s: :(Number | Str))`, as `PRINT mb` does, and
  the member's value keeps its own variant, as an annotated member's does.
- `PRINT mv` prints `SIG (s: :(Number | Str))`, and `PRINT mm` prints a
  signature declaring `s` at the union of its arms' types, `Number` and `Str`.
- `PRINT (HOLD 1)` prints a signature that pins `Shape` at the union.
- A module whose every value member is at a closed point, a closed scheme or
  a closed union is a binder the load knows exactly, annotated or not. A test
  runs the `GO` program above and counts no type named at a frame.
- [Gradual typing](../../design/gradual-typing.md#where-a-call-runs) states
  the rule for a member's static type, with no mention of an annotation.

**Directions.**

- *Which members — decided.* Every member whose static type is a union,
  whoever wrote the union: a callee's declared return, the annotation of a
  binder or a field the member reads, or `MATCH` arms of different types,
  which no declaration writes. Anything less leaves a module binder the load
  does not know exactly.
- *Against a member bound to an opaque value — decided.* The two rules do not
  meet. An opaque member is born at what it carries, since an erasure is a
  fact of the site that read the value
  ([an opaque value a module holds](../module-tracing/opaque-module-members.md)).
  A union erases nothing, and a declared return stands as the member's
  annotation.

## Dependencies

**Requires:** none — the rule an annotated member follows has shipped.

**Unblocks:**

- [Every derived name is a name of the graph](../one-build/derived-names-in-the-graph.md)
  — an inexact module binder leaves a frame types it cannot close.
