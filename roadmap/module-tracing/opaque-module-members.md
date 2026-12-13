# An opaque value a module holds

**Problem.** A value built over an opaque one hands on no more than it does: a
list or a record value is born with the erased type in the value's place, so
`[box.p]` over `box :{p :Any}` is `LIST OF Any` at load and at run
([erasing types](../../design/gradual-typing.md#erasing-types-and-opaque-values)).
A module is not. Its signature is tied over what each member carries
([`self_signature`](../../src/elaborate/module.rs)), and a retype to an erasing
type re-stamps nothing, so a module shows the type under the `Any`. Three
programs show the gap, each under

```koan
SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
SIG HasNumber = #[(VAL s :Number)]
EXPR #(DOUBLE n :Number) -> Number = #(n)
```

- *Through a `:Module` slot.* The program loads and prints `1`.

  ```koan
  EXPR #(OPEN n :Module) -> Number = #(DOUBLE (n :! HasNumber).s)
  EXPR #(LAUNDER box :{p :Any}) -> Number = #(
    MODULE m OVER #[box] = ((LET s = box.p))
    OPEN m)
  PRINT (LAUNDER {p = 1})
  ```

- *Through a functor whose return leaves the parameter unpinned.* The program
  loads and prints `1`.

  ```koan
  EXPR FOR ALL #[Elem] #(MK x :Elem) -> Shaped = #(
    MODULE made OVER #[x] = ((LET s = x)))
  EXPR #(LAUNDER box :{p :Any}) -> Number = #(DOUBLE (MK box.p).s)
  PRINT (LAUNDER {p = 1})
  ```

- *Where the load sees the module whole.* The load holds `m` at exactly
  `SIG (s: Any)` and pins `Shape` at `Any`; the run ties `SIG (s: Number)`,
  which `PRINT m` shows, and computes the pin at `Number`. A debug build
  panics in [the surface door](../../src/values/surface.rs),
  `a recorded retype re-stamps where the target is`; a release build prints
  the pin at `Any`.

  ```koan
  LET box :{p :Any} = {p = 5}
  MODULE m = (LET s = box.p)
  PRINT m
  PRINT (m :! Shaped)
  ```

**Acceptance criteria.**

- The first and second programs refuse the load, each naming `box.p` as the
  read that made the value opaque.
- The third program runs in a debug build, and `PRINT (m :! Shaped)` prints
  `SIG FOR ALL #{Shape: Any} (s: Shape) WITH {Shape = Any}`.
- A member read `m.s` in the third program stays opaque: `DOUBLE m.s` refuses
  the load, as it does today.

**Directions.**

- *What a member bound to an opaque value is born at — decided.* What it
  carries. A module is its content
  ([modules](../../design/modules.md#a-module-is-its-content)), and the erasure
  is a fact of the site that read the value, not of the value: over the second
  program's `MK`, `(MK 5) :| Shaped` and `(MK box.p) :| Shaped` are one view
  with one carrier. Born at `Any`, the second module would be equal content at
  another type.
- *How a module over an opaque value is kept from handing it on — open.* The
  load refuses such a module wherever it passes at a type that does not state
  the member at its erased type — a `:Module` slot, a signature return leaving
  the parameter unpinned — so it travels only under a header that pins `Any`;
  or the design's rule narrows to lists and record values, and both programs
  load as they do today. Recommended: the first.
- *What a `:!` pins over such a module — open.* `Any`, the erased type, as an
  opaque argument contributes it at load and at run alike; or what the run's
  *fits* solves over the carried signature, with the load holding the module
  inexact. Recommended: `Any`.

## Dependencies

**Requires:**

- [What the load decided of a binder](binder-facts.md) — the fact a new way of tracing a module writes.

**Unblocks:** none — a leaf.
