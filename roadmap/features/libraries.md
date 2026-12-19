# Libraries as modules

A program over several files, each library a module value.

**Problem.** The `koan` binary reads one source, a file or standard input
([main.rs](../../src/main.rs)), and a loaded program is that one text
([the program](../../src/program/README.md)). No expression shape names
another file. So every definition a program uses is written in its one file,
and nothing written once is used by two programs. A module is already a value
a program binds, passes and ascribes ([modules](../../design/modules.md)), but
its body is always written where it is bound.

**Acceptance criteria.**

- A program names a library written in another file and binds it, and what it
  binds is read, passed, ascribed and opened as any module is.
- A library names libraries of its own.
- Two files naming one library hold one module, and its types are one type in
  both, as two modules of equal content are.
- A refusal or a fault inside a library is located by the library's file, line
  and column.

**Directions.**

- *What a library is to the program naming it — open.* A module value, or the
  library's statements read into the naming file's scope. Read in, a client's
  overloads reach the library's bodies as they do within one body today, but
  every name of the library lands in the client's scope and two clients build
  it twice. Recommended: a module value.
- *How a file names a library — open.* By a path, by a name resolved through
  a search path, or by its content digest.
- *How a file opens a library — open.* `USING … SCOPE` opens a module for one
  block
  ([names that arrive at run time](../../src/scope/README.md#names-that-arrive-at-run-time)),
  so a file using three libraries' expression shapes nests its body in three
  blocks. A statement that opens a library for the rest of its body would
  flatten that.
- *A library's build image — open.* Whether each library's text is decided
  once and written out, as [the build image](../one-build/build-image.md)
  writes a program's, or a library is decided again in every program naming
  it.
- *A cycle of files — open.* Refused, as a cycle of modules in one body is, or
  tied as one component, which puts a module in a
  [cycle](../../src/scope/README.md#visibility), though the load's walk types a
  module's body before anything reads it.

## Dependencies

With [operations that travel with a nominal type](operations-with-types.md),
a library's generic body meets a client's type with no module passed; neither
item waits on the other.

**Requires:** none.

**Unblocks:** none — a leaf.
