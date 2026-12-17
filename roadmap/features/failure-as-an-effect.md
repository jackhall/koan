# Failure as an effect

One channel for a failure, handed to a caller without a `MATCH` at each step.

**Problem.** A program meets failure through two channels that share nothing.
A read of a list, a dict or a string answers a `Result`
([reads](../../src/dispatch/README.md#what-a-node-is)), a value the program
must `MATCH` before it goes on: no shorthand hands a `Result.Error` to the
caller, so a chain of reads nests a `MATCH` per read. A
[fault](../../src/scope/README.md#faults) is no value. It leaves every call it
sits in and ends the program, and the one expression shape that takes a
refusal, `EVAL … EXCEPT`, takes only what its entry refuses of the code before
any of it runs ([catching](../../src/dispatch/README.md#catching)). So a
program that must keep running, a server answering its next request, has no
way past a fault raised beneath it.

**Acceptance criteria.**

- A function whose body may fail names that in its effect row, and the load
  refuses a body that may fail under a row that leaves it out.
- A chain of reads is written without a `MATCH` per read: a read that fails
  ends the body with its failure.
- A handler takes a failure raised at any depth of call beneath it as a value,
  and the program goes on.
- A failure no handler takes ends the program with the message and the trace
  a fault prints.

**Directions.**

- *Failure is an effect — open.* Or a propagation shorthand over `Result`
  alone, with faults left as they are: smaller, and it leaves the two channels
  apart. Recommended: an effect.
- *What becomes of `Result` — open.* A read keeps answering a `Result` and
  the shorthand turns its `Error` into a failure; or a read fails outright and
  a handler gives a `Result` back to a program that wants the value.
- *The run's own refusals — open.* Whether a fault the run raises, no
  admitting overload or a missing field, is the same effect a handler takes.
  Every function may raise one, so it would sit in every row or in none.
- *`EVAL … EXCEPT` — open.* Whether its block is a handler of this effect, or
  stays the entry's own.
- *The shorthand's spelling — open.* A mark at the failing part, or nothing
  written, the row alone saying the body may end there.

## Dependencies

**Requires:**

- [Effects](effects.md) — the row a failing function names, and the handler
  that takes a failure.

**Unblocks:** none — a leaf.
