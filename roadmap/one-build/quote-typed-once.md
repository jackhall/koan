# A quote's code typed once

**Problem.** The load types a written quote's code twice
([`walk.rs`](../../src/dispatch/walk.rs)). The first typing writes the
code's unit records and reads each unmarked keyworded use's hole as a
candidate the load cannot read, since a `USING` may fill it, so after
`LET q = #(1 + 2)` the records type `1 + 2` at most `Any`. The second, which
the walk runs only where an `EVAL` traces the code, reads every hole as
holding nothing. It exists for one check: that the code can satisfy the
`EVAL`'s declared result. That check sits at the `EVAL`, outside the code.

No frame fills a quote's holes. A `USING` copies the quote's text into new
composed code, its fills marked, and the code a frame runs binds each hole of
its own to nothing ([`body.rs`](../../src/program/body.rs), the hole arm of
`code_closure`). In

```koan
MODULE m = (EXPR #(x :Str + y :Str) -> Str = #("cat"))
LET q = #(1 + 2)
LET filled = (q USING m)
PRINT (filled == q)
PRINT (EVAL q -> Number)
PRINT (EVAL filled -> Number)
```

it prints `false`, `3` and `3`. So the first typing's records describe a frame
nothing makes. The second typing shares the walk's tables and writes into
them: it overwrites what the first found of whether a `MODULE` body in the
code mints at run, and it fills the walk's memos with trees read under its
own reading of the holes.

Because the declared-result check sits outside the code, it cannot read a name
only the code binds. A build with debug assertions panics at load on

```koan
LET code = #(
  SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
  EXPR #(MK x :Number) -> Shaped = #(MODULE m OVER #[x] = (LET s = x))
  LET held = (MK 1)
  held.s)
PRINT (EVAL code -> Number)
```

and on

```koan
LET Num = :Number
LET code = #(
  EXPR #(MK x :Number) -> Num = #(x)
  MK 1)
PRINT (EVAL code -> Number)
```

The same statements as an `FN`'s body load and run.

**Acceptance criteria.**

- A quote's code is walked once. A test counts one walk of each quote's code
  over the memo corpus and the quote, composition and tutorial programs.
- After `LET q = #(1 + 2)`, the code's unit record types `1 + 2` at `Number`.
- The declared result of an `EVAL` is checked by the code it runs, as a body's
  return is checked by its body. The first `MK` program above prints `1`, and
  the second stops with `unbound name 'Num'`.
- An `EVAL` the load traces to a written quote, with no `EXCEPT`, refuses the
  load where its code can never satisfy its declared result. This refuses the
  load with ``this `EVAL`'s code returns Number, which can never satisfy its
  declared return Str``, and prints nothing:

  ```koan
  LET q = #(1 + 2)
  PRINT "loaded"
  PRINT (EVAL q -> Str)
  ```

- A `USING` fills code that its one typing refuses where the fill cures the
  refusal. This prints `loaded` and `mixed`:

  ```koan
  MODULE m = (EXPR #(x :Number + y :Str) -> Str = #("mixed"))
  LET q = #(4 + "one")
  PRINT "loaded"
  PRINT (EVAL (q USING m) -> Str)
  ```

- A required hole nothing fills is still the entry's `Unfilled` refusal. This
  prints `before`, `Unfilled`, `inside` and `3`:

  ```koan
  LET q = #((PRINT "inside") (1 JOINED 2))
  PRINT "before"
  PRINT (EVAL q -> Number EXCEPT #(it.kind))
  MODULE m = (EXPR #(x :Number JOINED y :Number) -> Number = #(x + y))
  PRINT (EVAL (q USING m) -> Number)
  ```

- The law that a stored question decides as a fresh load with its binding
  declared holds over generated quotes and declared results. That fresh walk is
  the only second typing of a quote's code, and only a test runs it.
- A program whose `EVAL`s all succeed, and whose code the load would accept
  written as the program's own text, prints what it printed before.

**Directions.**

- *What a hole is to the typing — decided.* It holds nothing, in every frame. A
  `USING` makes new code, whose fills are names its own entry binds. Neither a
  quote's hole nor a key's list of functions is an unknown of the binding
  graph.
- *Who owns the declared-result check — decided*, per
  [an `EVAL` types its code before it runs](eval-typed-at-entry.md): the
  code's entry. The declared result is a type name the code's entry binds,
  homed as an offered type name is. The check is the code's own return check,
  laid as a callable body's is and owned by the bind site of the latest name
  it reads.
- *Where a traced `EVAL` is refused — decided.* At load where the `EVAL` has no
  `EXCEPT`. At its entry where it has one, which
  [an `EVAL` types its code before it runs](eval-typed-at-entry.md) brings;
  until then that case refuses the load too.
- *Where a hole stops being a candidate — open.* In the code shape, which then
  lists no candidate at an unfilled key's hole, so neither the walk nor a frame
  reads one; or in the walk, which skips it. Recommended: the shape, if a
  `USING` can still find its fill sites without the candidate.
- *What a `USING` refuses to fill — decided.* Code written wrong. Code its one
  typing refuses is filled, since a fill may cure the refusal.

## Dependencies

**Requires:** none.

**Unblocks:**

- [An `EVAL` types its code before it runs](eval-typed-at-entry.md) — the names an entry binds are laid in the one typing.
- [One owner per group of the walk's tables](../module-tracing/walk-state-owners.md) — one typing, which may write every table.
