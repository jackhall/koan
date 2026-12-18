# A key an entry binds typed by its functions

**Problem.** A keyworded use in an `EVAL`'s code whose key the entry binds — a
`\` key the `EVAL` offers, a key a `USING` fills, a `$(…)` key — holds a
candidate the load cannot read, so the use may admit any argument until the
code runs. This prints `before` and `inside`, then faults, though `m` holds no
`JOINED` that admits `"two"`:

```koan
LET q = #((PRINT "inside") (1 JOINED "two"))
MODULE m = (EXPR #(x :Number JOINED y :Number) -> Number = #(x + y))
PRINT "before"
PRINT (EVAL (q USING m) -> Number EXCEPT #(it.kind))
```

The entry holds that key's functions when it binds it, but the code's typing
has no name for them: a key's list of functions is no unknown of the binding
graph.

**Acceptance criteria.**

- A use at a key the entry binds is decided at the entry by the functions the
  entry binds there. The program above prints `before`, then `Type`, and never
  `inside`.
- Over `MODULE m = (EXPR #(x :Str + y :Str) -> Str = #("cat"))` and
  `LET q = #(1 + 2)`, `PRINT "loaded"` then
  `PRINT (EVAL (q USING m) -> Str EXCEPT #(it.kind))` prints `loaded`, then
  `Returned`, before the code runs.
- A law: filled code whose fills are bound to nothing decides at each site as
  the unfilled quote's one typing does, and binding a fill only narrows each
  answer.

**Directions.**

- *What names a key's functions — open.* A new sort of unknown, a key's list of
  functions, bound at an entry; or the fill's static type at each candidate it
  adds, laid as a candidate the load can read. Recommended: settle it when the
  item is planned, against the binding graph's laws.

## Dependencies

**Requires:**

- [An `EVAL` types its code before it runs](eval-typed-at-entry.md) — the entry's evaluation over the names it binds.

**Unblocks:** none — a leaf.
