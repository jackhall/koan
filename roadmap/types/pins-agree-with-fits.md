# A pin over a variable solves as *fits* answers

A slot at a pin over a variable admits a call exactly where a signature view
of its callable admits it.

**Problem.** A slot declared at a pin over a variable,
`elem :(Counter WITH {Carrier = Cr})`, solves `Cr` in `Admits::fills`
([`unify.rs`](../../lattice/src/types/unify.rs)): at the pin the carried
type's applications of `Counter` agree on, where they pin every parameter, and
otherwise at the module's least fit, `fits_at_open`
([`sig_relations.rs`](../../lattice/src/types/sig_relations.rs)), refusing
where that fit names a type the carried signature hides
([signature pins](../../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind)).
*Fits* answers otherwise in two cases, so a callable fitting a declared member
refuses calls the member admits, and the law
`a_fitting_shape_admits_every_call_the_other_does` fails at
`PROPTEST_CASES=16384`, and on some seeds at 2048:

- *A meet beside agreeing applications.* The applications' pin wins, though
  another part of the meet lets the module fit lower. The law's counterexample,
  as the lattice renders it: a shape `a` over `FOR ALL #{Elt: Number}` whose
  slot is `(SIG FOR ALL #{Elt: Any} (a: Elt) WITH {Elt = Elt}) & (SIG FOR ALL #{Elt: Any} (b: Elt) WITH {Elt = Elt})`
  fits the same shape pinned at `Elt = Number`, which admits a call carrying
  `(SIG … (b: Elt) WITH {Elt = :(Number | Str)}) & (SIG … (a: Elt) WITH {Elt = :(Number | Str)}) & SIG (b: Number, a: Number)`.
  `a` solves `Elt = Number | Str`, outside its bound, and refuses. The retype
  that stamps a pin on a bound value (`pinned_at_fit` in
  [`surface.rs`](../../src/values/surface.rs)) pins it at what *fits* solves
  instead, and in a meet each part at its own.
- *A signature that leaves the parameter unnamed.* A module read out of a
  record parameter's field is known only at its signature. Under

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  MODULE ints = ((LET zero = 0))
  SIG Counts = #[(EXPR #(COUNT _ :(Counter WITH {Carrier = Any})) -> Number)]
  MODULE counting = (
    EXPR FOR ALL #[Cr] #(COUNT elem :(Counter WITH {Carrier = Cr})) -> Number =
      #(1))
  LET view = (counting :! Counts)
  EXPR #(GO rr :{c :Counter}) -> Number = #(USING view SCOPE (COUNT rr.c))
  PRINT (GO {c = ints})
  ```

  the program prints `1`. With `USING counting` in place of `USING view`, it
  is refused: ``no overload of `COUNT _` admits this argument``.

`fits_application` is no least-pin solve to call instead: it solves a
parameter no member reads to its bound rather than `Never`, and pools value
slots across a meet's signatures, so `a: Type & (Number | Str)` gives `Never`.

**Acceptance criteria.**

- `a_fitting_shape_admits_every_call_the_other_does` passes at
  `PROPTEST_CASES=16384`, with the seeds `1546e36f…`, `c988c243…` and
  `e70b11d76a5b5e7a29ed4152fbfd41a71eb08756d1f2fb894b2a80cf0576b6ef` in
  `lattice/proptest-regressions/types/tests/properties.txt`.
- The program above is refused, at `COUNT rr.c`, through `view` as through
  `counting`.
- A slot at a pin over a variable solves it at the pin the bound value is
  retyped to.

**Directions.**

- *Whether `COUNT rr.c` loads through `counting` — decided.* It is refused: a
  binding never enters sealed content, so a signature that leaves a parameter
  unnamed fits no pin over a variable.
- *How the view comes to refuse it — open.* Either *fits* refuses a quantified
  member at a declared one whose pin admits a module the quantified member's
  pin cannot name, or a call through a view is judged against the member the
  view stands for. Recommended: *fits* refuses, since a view's caller is judged
  against the signature alone.
- *Which pin a carried meet solves at — open.* The least pin the module fits
  at, which needs a solve answering it: a parameter no member reads at
  `Never`, and each signature's value slots read apart. Or the applications'
  agreed pin, with *fits* reading a meet the same way. Recommended: the least
  pin, which the retype already means.

## Dependencies

**Requires:** none — the lattice's own solve.

**Unblocks:** none — a leaf.
