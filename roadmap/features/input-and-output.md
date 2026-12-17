# Input and output

The effects a program reaches the world through.

**Problem.** `PRINT` is a program's one effect: it writes a line to standard
output ([the builtin table](../../src/dispatch/README.md#the-builtin-table)).
The binary reads the program's source from a path or from standard input and
hands the program neither ([main.rs](../../src/main.rs)). No expression shape
reads a command-line argument, the environment, a line of input, a file or the
clock, or opens a socket, and a program's exit status says only whether a
fault ended it. So a program computes from its own text alone. A string is
read in code points, and no type holds bytes
([unplanned work](README.md#unplanned-work)).

**Acceptance criteria.**

- A program reads its command-line arguments and its environment, reads
  standard input, writes standard output and standard error, and sets its
  exit status.
- A program reads and writes a file, and lists a directory.
- A program reads the clock.
- A program listens on a network socket, accepts a connection, and reads and
  writes it.
- Each of these is an operation of an effect a function's row names, and a
  test handler stands in for it with no change to the program.

**Directions.**

- *The order — open.* Recommended: what a command-line tool needs first
  (arguments, the environment, the standard streams, the exit status, files),
  then the clock and the sockets a web backend needs. Those two are the first
  programs the language is meant for.
- *`PRINT` — open.* An operation of the standard-output effect, so every
  function that prints names it in its row; or outside the rows, as it is
  today.
- *How a resource is closed — open.* A region is released whole and runs no
  destructor
  ([drop-freeness](../../src/memory/README.md#drop-freeness-is-a-compile-time-fact)),
  so nothing closes a file when the last value naming it dies. A handler
  whose block opens the resource and closes it where the block ends, on a
  failure too, needs no destructor.
- *Bytes — open.* Whether a file and a socket are read as `Str` alone until a
  bytes type exists.
- *Waiting — open.* Whether a read that waits parks its cell so the
  [scheduler](../../src/scheduler/README.md)'s drain runs other work, or
  blocks its [agent](agents.md)'s thread.

## Dependencies

**Requires:**

- [Effects](effects.md) — each operation is an effect's, performed by a
  handler.

**Unblocks:** none — a leaf.
