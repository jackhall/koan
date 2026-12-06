# A module pinned at its paths however it is held

A member read off a module binder the run retyped, typed as its `LET` spelling
is.

**Problem.** A value the run retypes by its fit to a signature type leaving a
head parameter unpinned is typed exactly at that type
[pinned at its paths](../../src/dispatch/README.md#static-types) only where a
module binder roots it. A member read off a binder the run retyped to a
signature is not pinned ([paths](../../src/dispatch/walk/paths.rs)): it stays
at most its signature, so a pin over a callable's own variable never solves
against it at load. Under

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR FOR ALL #[Cr] #(ECHO elem :(Counter WITH {Carrier = Cr})) -> Cr = #(elem.zero)
MODULE ints = ((LET zero = 0))
SIG Outer = #[(VAL inner :Counter)]
MODULE outer = ((LET inner = ints))
```

this is refused at load (`no overload of ECHO _ admits this argument`):

```koan
EXPR #(GO g :Module) -> Number = #(
  (LET o = (g :! Outer))
  (ECHO o.inner)
)
PRINT (GO outer)
```

and alike over `LET o :Outer = g`, and over `LET o = (MAKE g)` under
`EXPR #(MAKE g :Module) -> Outer = #(g)`. With `(LET i = o.inner)` first,
`ECHO i` prints `0`, as `ECHO o.inner` over a parameter `o :Outer` does.

**Acceptance criteria.**

- Each of the three `ECHO o.inner` programs above prints `0`, decided at
  load.

**Directions.**

- *A retyped module's members — open.* Alternatives: a member of a binder
  exact at a pinned application reads its class off that application, as a
  written path does; or the member read is a holder of its own, as its `LET`
  spelling is.

## Dependencies

A module read through a record's field is
[a module read out of a nominal parameter](../one-build/nominal-parameters-traced.md)'s.

**Requires:** none.

**Unblocks:** none — a leaf.
