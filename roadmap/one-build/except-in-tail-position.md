# An `EXCEPT` block in tail position

**Problem.** An `EXCEPT` block is never in tail position
([catching](../../src/dispatch/README.md#catching)), so a recursion through
one holds a cell for each level:

```koan
EXPR #(RETRY code :Code TIMES n :Number) -> Number = #(
  EVAL code -> Number EXCEPT #(MATCH n WITH #{
    0: (0)
    _: (RETRY code TIMES (n - 1))
  }))
PRINT (RETRY #(missing) TIMES 1000)
```

It prints `0`, holding a cell per retry until the last returns.

**Acceptance criteria.**

- An `EXCEPT` block is in tail position where its `EVAL … EXCEPT` is, as a
  `MATCH` arm is: the `RETRY` program above prints `0`, and a test running it
  at 10 and at 1000 reads one peak of cells.

**Directions.**

- *The block's position — decided.* A tail where the `EVAL … EXCEPT` is one.
  The code's own frame is no tail of the handler: the `EVAL` waits on its
  entry, and hands on only once the entry refuses.

## Dependencies

**Requires:**

- [An `EVAL` types its code before it runs](eval-typed-at-entry.md) — every entry check made before the frame is spawned.

**Unblocks:** none — a leaf.
