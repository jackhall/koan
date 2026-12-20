# Partial evaluation of the top level

What the run decides from known inputs alone, decided before it starts, by a
step of the image build that follows the load.

**Problem.** [The build image](build-image.md) holds what the text decides
and never a run cell: a constant top-level binding, a value folded from
literals and a fault no input can avert are all decided at the first step
that reaches them, in every run. A run cell whose inputs are all known — a
literal, a load-named binding, the result of such a cell — could be stepped
once at build time and its value kept, and only a cell that reads an input —
a file, the network, the clock — held for the run. Nothing of a run's value
has a form outside its process, so nothing can keep one.

**Acceptance criteria.**

- A build steps every top-level run cell whose inputs are known and holds
  every cell that reads an external input; the held kinds are enumerated,
  and a test names each.
- A value a build decided is in the image, and a run started from the image
  reads it without stepping its cell.
- A build that reaches a fault the run would end in refuses the program, words
  the refusal as the run words the fault, and writes no image. Nothing the
  program would have printed, written or sent before the fault happens: a
  program that prints `before` and then faults prints nothing.
- A program with no external input runs to its output at build time, and a
  run from its image prints the output and steps nothing.
- The output of every program the build does not refuse equals a cold run's.
- The load steps no run cell. A program is loaded, refused and typed the same
  whether or not a build then steps it, and only an image build does.

**Directions.**

- *A separate step after the load — decided.* A load reads the text; a load
  that ran the program would be interpreting it. Stepping known cells is
  running the program early, so it starts from a finished load and hands
  nothing back to it: no type, no bound and no verdict rests on a value it
  found.
- *A fault the build reaches — decided.* It is a
  [refusal](../../design/build-storage.md#what-a-build-refuses): a build that
  can tell the run will fault refuses it.
- *Which faults of an `EVAL` the build leaves to the run — open.* An exception
  is allowed only around an `EVAL`, and as few as possible. Each one kept is
  listed here with the program that needs it.
- *A run value outside its process — open.* A value laid in a region
  serialized by the image's relocation walk, which widens the walk from build
  storage to values, knots and modules; or a build-decided value re-laid at
  load from a plain-data form, as a composition keeps a type as a term. The
  first keeps one walk; the second keeps run cells out of the image's layout.
- *What counts as an input — open.* A file, the network and the clock are
  inputs; whether an action's result and an `EVAL` of composed code count is
  decided here.

## Dependencies

**Requires:**

- [The build image](build-image.md) — a value a build decided needs an image
  to be kept in.

**Unblocks:** none — a leaf.
