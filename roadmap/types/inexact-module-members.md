# A module's type where a member is inexact

**Problem.** A `MODULE` body is born at the signature over what its members
carry, and the load knows that signature only where it knows every member
exactly ([static types](../../src/dispatch/README.md#static-types)). Where one
member's static type is an interval, the load holds the module at most at
`Module`. Four programs show the gap, each under

```koan
UNION Maybe = #{Some: Number, None: Null}
SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
```

- *An annotation at a union says nothing of the module.* A union annotation
  re-stamps nothing
  ([where a call runs](../../design/gradual-typing.md#where-a-call-runs)), so
  `m` below is `SIG (s: None)`, which the load does not know, and `m :! Shaped`
  pins `Shape` at `None`. The program is refused:
  `Shape has no member None: its bound Any declares none`.

  ```koan
  MODULE m = (LET s :Maybe = (Maybe.None null))
  PRINT (USING (m :! Shaped) SCOPE (
    LET x :(Shape.None) = (Maybe.None null)
    x))
  ```

  An author states a union-typed member only through a second signature and a
  retype: `SIG Has = #[(VAL s :Maybe)]` and `LET m = (raw :! Has)`.

- *A surfaced type name its signature leaves abstract, written bare.* A debug
  build panics in [`bound_graph`](../../src/program/substrate.rs),
  `the fold leaves no stored question to the run`; a release build prints `5`.

  ```koan
  MODULE m = (LET s = 5)
  EXPR #(OPEN n :Shaped) -> Number = #(
    USING (n :! Shaped) SCOPE (
      LET x :Shape = s
      x))
  PRINT (OPEN m)
  ```

- *A retyped inexact module at a slot that solves.* A debug build panics in
  [the load's facts](../../src/scope/records.rs),
  `a rigid fact … reached the run`; a release build faults,
  `` `Shape` names no binding visible here ``.

  ```koan
  EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)
  EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)
  MODULE ma = (LET s = (WIDE 1))
  PRINT (READ (ma :! Shaped))
  ```

- *A functor's module annotated at a type that is no signature.* Every build
  panics in [*fits*](../../lattice/src/types/sig_relations.rs),
  `fits offers a signature type`.

  ```koan
  EXPR FOR ALL #[Elem] #(MK x :Elem) -> Shaped = #(
    MODULE made OVER #[x] = ((LET s = x)))
  LET q :Str = (MK 5)
  ```

**Acceptance criteria.**

- A member of a `MODULE` or `GROUP` body annotated at a union is born at that
  union, at load and at run alike:
  `MODULE m = (LET s :Maybe = (Maybe.None null))` prints as
  `SIG (s: :(None | Some))`, the load knows `m` exactly, and the first program
  prints `None(null)`.
- A member left unannotated, or annotated at `Module` or `Code`, is born at
  what it carries: `MODULE m = (LET s = (Maybe.None null))` prints as
  `SIG (s: None)`.
- `MODULE k = (LET s :(Number | Str) = 5)` prints as
  `SIG (s: :(Number | Str))`, and `k :! (Shaped WITH {Shape = Number})` is
  refused at load.
- The second program prints `5` in a debug build.
- The third program prints `1` in a debug build.
- The fourth program is refused at load: its value can never satisfy its
  annotation `Str`.

**Directions.**

- *What a head parameter solves to over a module — decided.* The least
  instance over what the module's signature declares, never a variant widened
  to its union. A variant does not know its union
  ([a union's variants](../../src/elaborate/README.md#a-unions-variants)):
  `None` lies in every union declaring it. A module born at its members'
  static upper ends would refuse narrow fits that run today, and would be born
  unlike a record value or a list.
- *An inexact module's upper end — decided.* `Module`. Signature types are
  ordered by their pins, never by their members
  ([signature types](../../lattice/src/types/relations.md#signature-types)),
  and a self-signature is asked for by handle, so the signature over the
  members' upper ends neither lies above what the run ties nor is fitted by
  it.
- *Which annotations a member is born at — decided.* A union's alone. A
  `Module` or `Code` annotation re-stamps nothing either, but a plain binder
  so annotated keeps its value's exact static type, so `held.x` loads through
  it; a member `held` born at `Module` would lose `m.held.x`.

## Dependencies

**Requires:** none.

**Unblocks:** none — a leaf.
