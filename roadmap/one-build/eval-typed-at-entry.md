# An `EVAL` types its code before it runs

The code an `EVAL` is handed, typed in full at the frame's entry as the load
types a program, and refused there; and an `EXCEPT` block in tail position.

**Problem.** An `EVAL` refuses its code at the frame's entry for what the
code's names and shape decide: an unbound name, a required hole left unfilled,
an overlap, the code shape's own error
([running code](../../src/dispatch/README.md#running-code)). Of what the
code's types decide, the entry refuses only what the load already judged of
the code's text alone: a field a record literal lacks, a `MATCH` no arm of
which admits, an annotation its value can never satisfy. The rest is found as
the code runs, statement by statement, written quote and composed code alike:

```koan
LET code = #((PRINT "inside") (PRINT (4 + "one")))
PRINT "before"
EVAL code -> Str
```

```text
before
inside
error: no overload of `_ + _` admits (Number, Str)
  in `EVAL` (EVAL code -> Str) at <input>:3:1
```

A miss of the declared result is refused at load where the load traces the
code to a written quote. Over composed code it is found later still, once the
code has run to its end. This prints `inside`, then `two`, and then faults:

```koan
LET parts = [#(PRINT "inside"), #(PRINT "two")]
LET code = #($..parts)
EVAL code -> Number
```

A use over a `$` name is decided by the type its value carries, in a written
quote's code and in composed code alike. This prints `2`, then faults inside
the `EVAL`:

```koan
EXPR #(RUN v :(Number | Str)) -> Number = #(
  LET parts = [#($v + 1)]
  LET code = #($..parts)
  EVAL code -> Number)
PRINT (RUN 1)
PRINT (RUN "a")
```

```text
2
error: no overload of `_ + _` admits (Str, Number)
  in `EVAL` (EVAL code -> Number) at <input>:4:3
  in :(FN :{v :(Number | Str)} -> Number) (RUN "a") at <input>:6:7
```

The load checks a written quote's declared result at the `EVAL`, outside the
code. Where the last statement's type is written over a name only the code's
frame binds, no bind site owns that check
([which bind site owns a question](../../design/binding-graph.md#which-bind-site-owns-a-question)),
and a build with debug assertions panics at load. This panics, and should
print `1`:

```koan
LET code = #(
  SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
  EXPR #(MK x :Number) -> Shaped = #(MODULE m OVER #[x] = (LET s = x))
  LET held = (MK 1)
  held.s)
PRINT (EVAL code -> Number)
```

So does code reading a name its `EVAL` never offers:

```koan
LET Num = :Number
LET code = #(
  EXPR #(MK x :Number) -> Num = #(x)
  MK 1)
PRINT (EVAL code -> Number)
```

So `EXCEPT`, which hands a handler the refusal an entry makes
([catching](../../src/dispatch/README.md#catching)), sees only the typing
refusals the load already made of the code's text, and under the `kind`
`Shape`, which tells a handler nothing of types: the first program above under
`EVAL code -> Str EXCEPT #("refused")` prints `inside` and stops. A refusal the
code's own text decides halts a program that has already printed, written or
sent.

An `EXCEPT` block is never in tail position, so a recursion through one holds
a cell for each level:

```koan
EXPR #(RETRY code :Code TIMES n :Number) -> Number = #(
  EVAL code -> Number EXCEPT #(MATCH n WITH #{
    0: (0)
    _: (RETRY code TIMES (n - 1))
  }))
PRINT (RETRY #(missing) TIMES 1000)
```

**Acceptance criteria.**

- An `EVAL` types its code in full at the frame's entry, each name the `EVAL`
  offers and each `$` name typed as the entry binds it, and refuses there
  whatever the load refuses of a program's text: a keyworded use no candidate
  admits, a check that can never hold, a `$` name's value the code misuses.
- The program above prints `before` and stops with its refusal, and never
  prints `inside`.
- A refusal the entry makes reaches `EXCEPT`. This prints `before`, then
  `Type`, and never `inside`:

  ```koan
  LET code = #((PRINT "inside") (PRINT (4 + "one")))
  PRINT "before"
  PRINT (EVAL code -> Str EXCEPT #(it.kind))
  ```

  and its `span` reads the code `4 + "one"`.
- A typing refusal the entry already makes has `kind` `Type` too: over
  `#((PRINT "inside") (LET r = {a = 1}) (PRINT r.b))`,
  `EVAL code -> Str EXCEPT #(it.kind)` yields `Type`, and `Shape` names only
  an error in how the code is written.
- A declared result the code's last statement can never satisfy is refused at
  the entry, with `kind` `Returned`: over the composed `code` above,
  `EVAL code -> Number EXCEPT #(it.kind)` yields `Returned` and prints neither
  `inside` nor `two`.
- A written quote's declared-result check is owned by a bind site of the code.
  The first `MK` program above prints `1`; with `PRINT "inside"` before
  `held.s`, `EVAL code -> Str EXCEPT #(it.kind)` yields `Returned` and never
  prints `inside`. The second stops with `unbound name 'Num'`.
- The tutorial's list of kinds holds `Type` and `Returned` beside the kinds
  an entry already raises.
- Code composed once is typed once for each list of types its entry binds: a
  test runs one `EVAL` in a loop and counts one typing.
- A program whose `EVAL`s all succeed prints what it printed before.
- An `EXCEPT` block is in tail position where its `EVAL … EXCEPT` is, as a
  `MATCH` arm is: the `RETRY` program above prints `0`, and a test running it
  at 10 and at 1000 reads one peak of cells.

**Directions.**

- *Where the typing happens — decided.* At the frame's entry, before any of
  the code runs, so a handler knows nothing ran.
- *How strictly — decided.* As the load judges the program's own text,
  whatever that rule is where this item ships: a check left to a value in a
  program is left to one in an `EVAL`'s code, and refused in both under
  [a check over a `FOR ALL` name](../types/checks-at-every-binding.md).
- *A typing refusal's `kind` — decided.* `Type`, for every refusal the
  typing makes, those the entry made before this item among them.
- *The `EXCEPT` block's position — decided.* A tail where the
  `EVAL … EXCEPT` is one. The code's own frame is no tail of the handler: the
  `EVAL` waits on its entry, and hands on only once the entry refuses.
- *What type an offered name has at the entry — decided.* The static type of
  the value where the `EVAL` is written, so one typing serves every run of
  that `EVAL`, and the load can make the same typing where it traces the code
  to a written quote.
- *What type a `$` name has at the entry — decided.* The static type its
  name has where the quote is written, in a written quote's code and in
  composed code alike, and never the type its value carries. In `RUN` above
  `$v` is typed `Number | Str` at the entry of every call, so `(RUN 1)` and
  `(RUN "a")` share one typing of `code`, and `$v + 1` is judged as the same
  use over the parameter `v` is.
- *What carries a `$` name's type to the entry — open.* The code value,
  beside the name's binding, closed under the binding the quote is born
  under, as a written quote's code carries the type value of each run-bound
  name around it ([`code.rs`](../../src/knot/code.rs)); or the composition's
  key, widened from the code's syntax digest to the types its `$` names were
  written at. Composed code carries a value for each `$` name and no type.
- *A hole a `USING` fills — open.* Typed at the static type its field or
  member has where the `USING` is written, as a `$` name is; or by the value
  the fill binds.
- *A written quote the load traces to its `EVAL` — open.* Typed where the
  program loads, its refusal refusing the load as a declared result's miss
  already does; or typed at the entry like composed code, so that only an
  `EVAL` that runs is refused. With an `EXCEPT` written on the `EVAL`, the
  first refuses a program whose handler would have run.
- *Who owns a written quote's declared-result check — decided.* The code's
  entry, as a body's return check is its body's.
- *Where a composition's typing is kept — open.* Beside the composition's
  other facts, found by the code's digest, keyed by the types its entry
  binds; or in the instance the entry makes
  ([instances](../../design/binding-graph.md#instances)).

## Dependencies

**Requires:** none — `EXCEPT` and the `Fault` value it builds have shipped.

**Unblocks:**

- [A view hides by type alone](../types/views-hide-by-type.md) — a view's barrier made of its types alone.
