# An `EVAL` types its code before it runs

The code an `EVAL` is handed, typed in full at the frame's entry as the load
types a program, and refused there.

**Problem.** An `EVAL` refuses its code at the frame's entry for what the
code's names and shape decide: an unbound name, a required hole left unfilled,
an overlap, the code shape's own error
([running code](../../src/dispatch/README.md#running-code)). Of what the
code's types decide, the entry refuses only what the load already judged of
the code's text alone: a use no candidate admits, a field a record literal
lacks, an annotation or a declared result its value can never satisfy. The
load does not refuse such code where it traces the `EVAL` to a written quote,
save for the declared result. This prints `before` and then stops, where the
same statements written as a program refuse the load:

```koan
LET code = #((PRINT "inside") (PRINT (4 + "one")))
PRINT "before"
EVAL code -> Str
```

```text
before
error: <input>:1:38: no overload of `_ + _` admits these arguments:
  Str, which can never satisfy Number
```

What a type the entry does not know decides is found as the code runs,
statement by statement, written quote and composed code alike.

A value the entry binds has no type there. A `\` name an `EVAL` offers, a `$`
name in composed code and a name a `USING` fills are each read at
`[Never, Any]`, so a use over one is decided by the type its value carries as
the code runs. This prints `before` and `inside`, then faults on `$v + 1`,
where `$v` was written at `Str`:

```koan
EXPR #(RUN v :Str) -> Number = #(
  LET parts = [#(PRINT "inside"), #($v + 1)]
  LET code = #($..parts)
  EVAL code -> Number EXCEPT #(0))
PRINT "before"
PRINT (RUN "a")
```

So does this, where `\it` is offered at `Str`:

```koan
EXPR #(WITH_SEVEN body :(Block NEEDING #[it])) -> Number = #(
  LET it = "seven"
  EVAL body -> Number EXCEPT #(0)
)
PRINT "before"
PRINT (WITH_SEVEN #((PRINT "inside") (LET n :Number = \it) (n)))
```

The entry decides only the questions its own bind site owns, and follows none
of the code's calls. This prints `before` and `inside`, then refuses the
annotation inside `MK`, which the same statements written as a program refuse
at load:

```koan
LET code = #(
  PRINT "inside"
  EXPR FOR ALL #[Elt] #(MK x :Elt) -> Number = #(
    LET n :Str = x
    1)
  MK 1)
PRINT "before"
PRINT (EVAL code -> Number EXCEPT #(it.kind))
```

So `EXCEPT`, which hands a handler the refusal an entry makes
([catching](../../src/dispatch/README.md#catching)), sees only the typing
refusals the load already made of the code's text, and under the `kind`
`Shape`, which tells a handler nothing of types. An `EVAL` nested in the code
is refused at its own entry, once the code around it runs, where the `EXCEPT`
on the outer `EVAL` does not take it. This prints `before` and `inside`, then
stops:

```koan
LET code = #((PRINT "inside") (EVAL #(1 + 2) -> Str))
PRINT "before"
PRINT (EVAL code -> Str EXCEPT #(it.kind))
```

A refusal the code's own text decides halts a program that has already
printed, written or sent.

**Acceptance criteria.**

- An `EVAL` types its code in full at the frame's entry, each name the `EVAL`
  offers, each `$` name and each fill typed as the entry binds it, and refuses
  there whatever the load refuses of a program's text: a keyworded use no
  candidate admits, a check that can never hold, a `$` name's value the code
  misuses. A use at a key the entry binds is
  [typed by its functions](entry-keys-typed.md) apart.
- The first program above refuses the load, naming `4 + "one"`, and prints
  nothing.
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
  the entry, with `kind` `Returned`. This prints `Returned`, and neither
  `inside` nor `two`:

  ```koan
  LET parts = [#(PRINT "inside"), #(PRINT "two")]
  LET code = #($..parts)
  PRINT (EVAL code -> Number EXCEPT #(it.kind))
  ```

  Over `LET q = #(1 + 2)`, `PRINT "loaded"` then
  `PRINT (EVAL q -> Str EXCEPT #(it.kind))` prints `loaded` and `Returned`.
- A check the code owns reads a name only the code binds. This prints
  `Returned` and never `inside`:

  ```koan
  LET code = #(
    SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
    EXPR #(MK x :Number) -> Shaped = #(MODULE m OVER #[x] = (LET s = x))
    LET held = (MK 1)
    PRINT "inside"
    held.s)
  PRINT (EVAL code -> Str EXCEPT #(it.kind))
  ```

- The entry follows the code's own calls: the `MK` program above prints
  `before`, then `Type`, and never `inside`.
- A name the entry binds has the static type it was written at: the `RUN` and
  `WITH_SEVEN` programs above each print `before`, then `0`, and never
  `inside`.
- A read off a `$` name is judged at that type too, a `FOR ALL` name's at its
  bound. This is refused where the program loads and prints nothing, as the
  body `v.n` is, where today it prints `start` and stops with the message
  `:{n :Number} has no field n`:

  ```koan
  EXPR FOR ALL #[Elt] #(GO v :Elt) -> Number = #(EVAL #($v.n) -> Number)
  PRINT "start"
  PRINT (GO {n = 1})
  ```

- A `$` name's written type counts in code equality. This prints `false`:

  ```koan
  EXPR #(NARROW v :Number) -> Code = #(#($v + 1))
  EXPR #(WIDE v :(Number | Str)) -> Code = #(#($v + 1))
  PRINT ((NARROW 1) == (WIDE 1))
  ```

- A fill is typed at the static type its field has where the `USING` is
  written. This prints `0` and never `inside`, since `name + 1` does not hold
  on every member of `Number | Str`:

  ```koan
  EXPR #(FILL who :(Number | Str)) -> Number = #(
    LET q = #((PRINT "inside") (name + 1))
    EVAL (q USING {name = who}) -> Number EXCEPT #(0))
  PRINT (FILL "bob")
  ```

- The tutorial's list of kinds holds `Type` and `Returned` beside the kinds
  an entry already raises.
- Code composed once is typed once for each list of types its entry binds: a
  test runs one `EVAL` in a loop and counts one typing.
- A program whose `EVAL`s all succeed, and whose code the load would accept
  written as the program's own text, prints what it printed before. Code that
  holds `4 + "one"` in a `MATCH` arm never taken is refused, as the same
  `MATCH` written in a program is.

**Directions.**

- *Where the typing happens — decided.* At the frame's entry, before any of
  the code runs, so a handler knows nothing ran.
- *How strictly — decided.* As the load judges the program's own text,
  under the rule that
  [a check holds at every binding](../../design/quantified-types.md#what-a-body-may-ask-of-a-for-all-name),
  by the same pass.
- *A refusal's `kind` — decided.* `Returned` for the declared-result check,
  `Type` for every other refusal the typing makes, those the entry made before
  this item among them, and `Shape` only for code written wrong.
- *What type an offered name has at the entry — decided.* The static type of
  the value where the `EVAL` is written, so one typing serves every run of
  that `EVAL`, and the load can make the same typing where it traces the code
  to a written quote.
- *What type a `$` name has at the entry — decided.* The static type its
  name has where the quote is written, in a written quote's code and in
  composed code alike, and never the type its value carries. In `RUN` above
  `$v` is typed `Str` at the entry of every call, and `$v + 1` is judged as
  the same use over the parameter `v` is.
- *What carries a `$` name's type to the entry — decided.* The code value,
  which keeps beside each `$` name's binding both ends of the static type its
  name was written at, closed under the binding the quote is born under. That
  type is part of the code value, so it counts in code equality.
- *A hole a `USING` fills — decided.* Typed at the static type its field or
  member has where the `USING` is written, as a `$` name is, never by the
  value the fill binds.
- *A written quote the load traces to its `EVAL` — decided.* Typed where the
  program loads, and refused there where the `EVAL` has no `EXCEPT`. With an
  `EXCEPT` on it, the code is refused at its entry, where the handler takes
  the refusal.
- *Who owns a written quote's declared-result check — decided.* The code's
  entry, as a body's return check is its body's
  ([the return check](../../src/dispatch/README.md#static-types)).
- *Where a composition's typing is kept — decided.* Beside the composition's
  other facts, found by the code's digest and walked once. Its answers for one
  list of types are kept in the instance the entry makes
  ([instances](../../design/binding-graph.md#instances)), found by its view.
- *How the entry answers — decided.* One evaluation that starts at the code's
  entry under the names the `EVAL` binds and follows every call the code
  takes, as the load's evaluation starts at the root and follows every call.
  The first refusal in text order is the entry's.
- *How a value name's static type reaches the entry — decided.* As a name of
  the graph with two bounds, the ends of the static type it was written at.

## Dependencies

**Requires:**

- [Elaboration builds the graph](elaborate-into-the-graph.md) — the pass an
  entry runs over its code.

**Unblocks:**

- [A view hides by type alone](../types/views-hide-by-type.md) — a view's barrier made of its types alone.
- [An `EXCEPT` block in tail position](except-in-tail-position.md) — every entry check made before the frame is spawned.
- [A key an entry binds typed by its functions](entry-keys-typed.md) — the entry's evaluation over the names it binds.
