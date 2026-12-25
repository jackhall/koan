# A check over a `FOR ALL` name holds at every binding

A body's check that reads a `FOR ALL` name or a value held at a union, settled
where the program loads or refused there.

**Problem.** A check in a quantified body — a declared return, an annotation,
an ascription, a call by name's argument, an `EVAL`'s operand and result — is
refused at load only where no binding can pass it. Where some bindings pass
and others do not, the load lays it as a question each binding answers
([static types](../../src/dispatch/README.md#static-types)). So a body that
needs more of its name than its bound declares loads, and fails where a call
binds it:

```koan
EXPR FOR ALL #{Elt: :{size :Any}} #(GROW x :Elt) -> Elt = #(
  LET n :Number = (x.size)
  x)
PRINT (GROW {size = "big", width = 2})
```

```text
error: <input>:2:3: this value is Str, which can never satisfy its annotation Number
  in (GROW {size = "big", width = 2}) at <input>:4:7
```

The bound says `size :Any`, the body needs `size :Number`, and the caller is
refused inside a body it did not write. Under the bound `:{size :Number}` the
same call is refused at its own site. Three more bodies load the same way:

- `EXPR FOR ALL #[Elt] #(BAD x :Elt) -> Number = #(x)` passes only where
  `Elt` is `Number`.
- `EXPR FOR ALL #{Elt: :{size :Number}} #(FRESH x :Elt) -> Elt = #({size = 1})`
  passes only where `Elt` is exactly `:{size :Number}`, which no bound says: a
  bound caps a name from above alone.
- `EXPR FOR ALL #{Elt: :{size :Number}, Src: Any} #(REFRESH x :Elt FROM y :Src) -> Elt = #(y)`
  passes only where `Src` lies under `Elt`, a relation between two names that
  no bound says.

The load cannot yet tell such a body from one that holds at every binding. A
parameter declared at a `FOR ALL` name, a list built from it and a `MATCH`
over it are typed through
[derived names](../../src/build/README.md#derived-names), which the load
compares with nothing until a binding closes them. The return check of

```koan
EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])
```

is a question every binding answers yes: `[x]` is typed
`LIST OF (UPPER FILL OF (RETYPED TO Elt) .. Elt)`. At `ae6bd4018`, refusing
every check the load leaves undecided over a `FOR ALL` name refuses `WRAP`,
and fails 74 of the suite's 2,597 tests and one tutorial snippet. Refusing
only where no derived name is involved fails 50 tests and no snippet, 21 of
them property laws whose generated programs hold checks a binding decides.

A use in such a body is left to a binding too, though no candidate takes what
the body may hand it. This loads, and faults once a call binds `Elt` badly:

```koan
EXPR #(SHOW n :Number) -> Str = #("number")
EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Str = #(SHOW x)
```

So is a check over a module's carrier that the module's declared type leaves
open. This loads, though nothing says `m.zero` is a `Number`:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
```

A `FOR ALL` name bounded by an encloser's is read as its own bound's ends,
not through the encloser's name. Nested under `FOR ALL #[Elt]` over
`x :Elt`, `EXPR FOR ALL #{Tee: Elt} #(INNER y :Tee) -> Tee = #(x)` loads,
though `x` lies under `Tee` only where `Tee` is bound to `Elt` itself.

A check over a value held at a union is left to the value the same way, with
no `FOR ALL` name in sight. `box.p` may hold either record type, so the read
of `z` loads and is decided as the program runs:

```koan
EXPR #(GRAB box :{p :(:{x :Number} | :{z :Number})}) -> Number = #(box.p.z)
PRINT "before"
PRINT (GRAB {p = {x = 1}})
```

```text
before
error: :{x :Number} has no field z
  in :(FN :{box :{p :(:{x :Number} | :{z :Number})}} -> Number) (GRAB {p = {x = 1}}) at <input>:3:7
```

Each of these loads, prints `before` and faults alike: a return of `box.n`
over `box :{n :(Number | Str)}` declared `-> Number`; `SHOW v` over
`v :(Number | Str)` with `SHOW` declared at `Number` alone; a
`MATCH v WITH #{Number: (it), Str: (LENGTH it)}` over
`v :(Number | Str | Bool)`; and `v :! Number` over `v :(Number | Str)`. A
fault stops the program, and nothing catches one
([catching](../../src/dispatch/README.md#catching)), so a program learns that
a member is unhandled from the run that meets it.

**Acceptance criteria.**

- A check that reads a callable's `FOR ALL` name loads only where the load
  settles it with the name read through its bound. Otherwise the declaration
  is refused at load, called or not. The checks are a declared return, an
  annotation, an ascription, a call by name's argument, a view's operand, an
  `EVAL`'s operand and result, a body that must be code, a read's argument, a
  splice and a spread.
- `GROW` above is refused at load, and the message asks for the bound
  `:{size :Number}`. Under that bound it loads.
- `BAD`, `FRESH` and `REFRESH` above are refused at load, and so is
  `f {x = 1}` over a parameter `f :(FN :{x :Elt} -> Elt)`.
- An ascription is a check like any other: `y :! Elt` over `y :Src` is
  refused at load.
- Applying a value typed by a `FOR ALL` name, `(x 0)` or `x {a = 1}` over
  `x :Elt`, loads only where `Elt`'s bound is a list, a dict or a function
  type, or a union whose every member takes the argument.
- The load reads a derived name from above as a type written over names, so a
  check through one is settled where it holds at every binding. `WRAP` above
  loads. So does

  ```koan
  EXPR FOR ALL #{Elt: :{size :Number}, Src: Any} #(REFRESH x :Elt FROM y :Src) -> Elt = #(
    MATCH y WITH #{Elt: (it), _: (x)})
  PRINT (REFRESH {size = 5} FROM {size = 6})
  PRINT (REFRESH {size = 5} FROM 7)
  ```

  which prints `{size = 6}`, then `{size = 5}`.
- Every check reads the lower end of its value's static type, as a call's
  argument check does: one whose lower end can never satisfy the check passes
  at no binding and is refused at load, called or not. `GO` is refused at its
  `LET`, the message says the value is at least `:(LIST OF Number)`, which
  can never satisfy `:(LIST OF Str)`, and nothing is printed:

  ```koan
  EXPR #(PICK n :Number) -> :(LIST OF :(Number | Str)) = #([1 "a"])
  EXPR #(PICK s :Str) -> :(LIST OF :(Number | Bool)) = #([1 true])
  EXPR FOR ALL #{Elt: :(Number | Str)} #(GO x :Elt) -> Str = #(
    LET ys :(LIST OF Str) = (PICK x)
    "done"
  )
  PRINT "start"
  ```

- A check that holds at every binding only arm by arm is refused at load:

  ```koan
  EXPR #(DOUBLE n :Number) -> Number = #(n * 2)
  EXPR FOR ALL #[Item] #(DOUBLE x :Item) -> Item = #(x)
  EXPR FOR ALL #{Elt: :(Number | Str)} #(TWICE x :Elt) -> Elt = #(DOUBLE x)
  ```

- A keyworded use over a `FOR ALL` name loads only where one candidate takes
  everything the name's bound allows. `TELL` above is refused at load, and loads
  at `FOR ALL #{Elt: Number}`. Under `Elt: :(Number | Str)` it is refused with a
  `SHOW` at each member, since `Elt` may be the union itself, and loads with one
  `SHOW` at `Number | Str`.
- A check over a module's carrier is judged where the body is written, with
  the carrier between its bounds. `USE` above is refused at load, called or
  not. It loads at `m :(Counter WITH {Carrier = Number})`, and where `Counter`
  bounds `Carrier` by `Number`; that call over an opaque view is
  [a later item](carriers-show-their-bound.md)'s.
  `EXPR #(SAME m :Counter) -> Counter = #(m)`
  loads as written, and over `MODULE ints = (LET zero = 0)` the call
  `(USE (SAME ints))`, with that pin on `USE`, loads: what a declared return
  leaves open, a call takes from the callee's body.
- So is a check over a module pinned at another parameter's member, such as
  `g.Carrier`. This is refused at load, and prints nothing:

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
  SIG Third FOR ALL #[Carrier] = #[(VAL last :Carrier)]
  MODULE ints = ((LET zero = 0) (LET more = 1) (LET last = 2))

  EXPR #(GO g :Counter k :((Stack WITH {Carrier = g.Carrier}) & (Third WITH {Carrier = g.Carrier})) n :Number) -> Str = #(
    (LET h :(Counter & Stack) = k)
    (MATCH n WITH #{0: "ok", _: (GO g h (n - 1))})
  )

  PRINT "start"
  PRINT (GO ints ints 2)
  ```

- Each of these is refused at load and prints nothing, as it is where the pin
  is `Number`. The first reads a member its view leaves out, and the second
  hands on a `v` that `y.Carrier`, a list, never takes:

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
  MODULE ints = ((LET zero = 0) (LET more = 1))
  EXPR #(GO g :Counter k :Stack n :Number) -> Str = #(
    (LET h = (k :| (Counter WITH {Carrier = g.Carrier})))
    (MATCH n WITH #{9: ((PRINT h.more) ("more")), _: "skip"})
  )
  PRINT "start"
  PRINT (GO ints ints 0)
  ```

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
  MODULE ints = ((LET zero = 0) (LET more = 1))
  EXPR FOR ALL #[Elt] #(LIFT m :(Counter WITH {Carrier = Elt})) -> :(Stack WITH {Carrier = :(LIST OF Elt)}) = #(
    MODULE up OVER #[m] = ((LET zero = [m.zero]) (LET more = [m.zero m.zero]))
  )
  EXPR #(AA x :Counter v :(LIST OF x.Carrier) n :Number) -> Str = #(
    (LET y :(Counter & Stack) = (LIFT x))
    (MATCH n WITH #{0: "ok", _: (AA y v (n - 1))})
  )
  PRINT "start"
  PRINT (AA ints [ints.zero] 1)
  ```

- `GIVE`, which returns a quantified function at a name it does not lie under,
  is refused at load:

  ```koan
  EXPR FOR ALL #[Elt] #(GIVE x :Elt) -> Elt = #(
    (FN FOR ALL #[Que] :{n :Que} -> Que = #(n))
  )
  ```
- A check over a value whose static type is a union loads only where it
  holds on every member: a field or member read, a declared return, an
  annotation, an ascription, a call by name's argument, a read's argument, a
  spread and an `==`. `GRAB` above is refused at load, naming the member that
  lacks `z`, and prints nothing.
- A body narrows a union with a `MATCH … WITH` guard and nothing else.
  `EXPR #(HALF box :{n :(Number | Str)}) -> Number = #(box.n)` is refused at
  load, and this loads and prints `3`:

  ```koan
  EXPR #(HALF box :{n :(Number | Str)}) -> Number = #(
    MATCH box.n WITH #{
      Number: (it)
      Str: (LENGTH it)
    })
  PRINT (HALF {n = "two"})
  ```

- A `MATCH … WITH` covers its scrutinee: an arm admits every member of the
  scrutinee's static type, or the `MATCH` has a `_` arm.
  `MATCH v WITH #{Number: (it), Str: (LENGTH it)}` over
  `v :(Number | Str | Bool)` is refused at load, naming `Bool`.
- A keyworded use over a union loads only where one candidate takes the whole
  union. With a `SHOW` at `Number` and one at `Str`, the first `DESCRIBE` is
  refused at load, called or not, and the second loads:

  ```koan
  EXPR #(DESCRIBE v :(Number | Str)) -> Str = #(SHOW v)
  ```

  ```koan
  EXPR #(DESCRIBE v :(Number | Str)) -> Str = #(
    MATCH v WITH #{Number: (SHOW it), Str: (SHOW it)})
  ```

- A candidate that takes only some members of a union never runs over it. This
  prints `anything`, where today it prints `number`:

  ```koan
  EXPR #(KIND n :Number) -> Str = #("number")
  EXPR FOR ALL #[Elt] #(KIND x :Elt) -> Str = #("anything")
  EXPR #(GO v :(Number | Str)) -> Str = #(KIND v)
  PRINT (GO 1)
  ```
- An ascription that narrows a union, `v :! Number` over `v :(Number | Str)`,
  is refused at load.
- A check of a value held at a union against a `:Type` parameter loads only
  where the type the parameter is bound to admits every member. The first call
  is refused at load, naming `Str`, and the second loads and prints `1`:

  ```koan
  EXPR #(CAST y :(Number | Str) TO Ty :Type) -> :(Number | Str) = #(
    (LET v :Ty = y)
    (v)
  )
  PRINT (CAST 1 TO :Number)
  PRINT (CAST 1 TO :(Number | Str))
  ```

- A check over a value whose static type is unknown is refused at load, a
  `MATCH … UNDER` scrutinee among them.
- A construction's payload is a check like any other. After
  `NEWTYPE Distance = Number`, `Distance "far"` is refused at load, and so is
  `Distance v` over `v :(Number | Str)`. Both load today and fault as the
  program runs.
- What a [tie](../../src/knot/README.md#the-tie) or a dict literal refuses for a
  type is refused at load. `LET xs = [..xs 1]`, which has no finite type, and
  `{k: 1}` after `LET k = [1]`, whose key is no scalar, each refuse the load.
  Both fault today once the program runs.
- Each program the [tutorial](../../tutorial/README.md) shows as refused prints
  its refusal there, and `tools/verify_snippets.py` checks it: in
  [functions](../../tutorial/04-functions.md),
  [pattern matching](../../tutorial/06-pattern-matching.md) and
  [errors](../../tutorial/09-errors.md) the programs this item refuses are shown
  with no output yet.
- A `FOR ALL` name whose bound names an encloser's name is read through that
  bound: nested under `FOR ALL #[Elt]`,
  `EXPR FOR ALL #{Tee: Elt} #(INNER y :Tee) -> Elt = #(y)` loads, and
  `-> Tee = #(x)` over the encloser's `x :Elt` is refused.
- A check only a wider value would pass is refused at load: `v :{x :Number}`
  handed to a slot `:{x :Number, y :Number}`, which `v` satisfies only where
  it carries a `y`.
- The graph lays no check question that only a `FOR ALL` name's binding
  decides: a test over the programs above counts none.
- The property laws' generated programs hold every check that reads a
  `FOR ALL` name, a module's carrier or a value held at a union by
  construction, and still draw checks a `:Type` parameter decides.

**Directions.**

- *What "holds at every binding" reads — decided.* The name read through its
  bound, as the rigid rule reads it, with no search over bindings. A check
  that holds at every binding only arm by arm is refused here, and loads under
  [a check settled arm by arm](checks-by-arm.md).
- *A check a value decides — decided.* Refused, where it reads a `FOR ALL`
  name and where it reads a value held at a union alike: a check holds on
  every member or the declaration is refused. The body tests the value with a
  `MATCH … WITH` guard naming the type, the one place a program narrows.
- *An ascription — decided.* No exemption as the written request for a check,
  over a `FOR ALL` name or over a union.
- *A keyworded use over a union — decided.* Judged at the static type: one
  candidate takes the whole union, or the body tests the value with a `MATCH`.
  Judging it member by member is
  [a small union split](../one-build/small-unions-split.md)'s.
- *A more specific candidate over a union — decided.* The static type selects:
  a candidate that takes only some members is dropped, whatever type the value
  carries.
- *Where a union's members are judged — decided.* At the site, one judgement
  per member of the static type. A keyworded use is the exception, judged at the
  whole union.
- *A check a wider value would pass — decided.* Refused, as a union's is, so
  that no check is left to a value: `v :{x :Number}` handed to a slot
  `:{x :Number, y :Number}` is decided by the value with no union in sight,
  since `v` may carry a `y`.
- *A value the load knows nothing of — decided.* Refused: a scrutinee of
  `MATCH … UNDER` or a check's operand whose static type is unknown, a
  `MATCH … WITH` guard being what tells the load its type. The one typing
  made as the program runs is an `EVAL`'s, of its code at its frame's entry
  ([an `EVAL` types its code before it runs](../one-build/eval-typed-at-entry.md)).
- *A `:Type` parameter's check over a union — decided.* Judged where `Ty` is
  bound, on every member, and never left to the value there. `CAST` above
  checks `y :(Number | Str)` against `Ty`: at `Ty = Number` it holds on one
  member alone, so that binding is refused at load. How far the load
  follows the type, and what becomes of one it cannot, is
  [a module followed to a bound](../module-tracing/followed-to-a-bound.md)'s.
- *An instance wanted at a `FOR ALL` name — decided.* Refused, as `GIVE` is: a
  body uses a name only as its bound allows at every binding.
- *Selection — decided.* One candidate takes all the name's bound allows, the
  union itself under a union bound. Which candidate runs stays a binding's. Two candidates
  that tie at some binding are refused where that binding is made, since no
  bound rules a tie out.
- *A module's carrier — decided.* Judged as a `FOR ALL` name is. Otherwise a
  body would avoid the rule by naming the carrier with an unbounded name.
- *A requirement no bound states — decided.* Refused. `FRESH` loads under
  [a bound from below](bounds-from-below.md).
- *A `:Type` parameter — decided.* The rule reads `FOR ALL` names alone. A
  `:Type` parameter declares no bound a message could ask for, so a check
  over one stays its binding's.
- *Which bound licenses applying a value — decided.* A list, a dict or a
  function type, and a union of them where each member takes the argument, as a
  union's check is judged.
- *How the load reads a derived name from above — decided.* Each rule that
  types a derived name gives, beside its closed ends, an upper end written
  over names — `RETYPED TO Elt` at most `Elt`, a decided name at most the
  union of the types on its answers — and the rigid answer of a check reads
  it, which leaves each rule's closed function alone. Judging a check under
  each answer its questions can take would settle a check arm by arm, which
  is [a check settled arm by arm](checks-by-arm.md)'s.

## Dependencies

A body refused here for want of a constraint no group can state yet stays
refused until [what a group states of its names](group-constraints.md) and
[a bound from below](bounds-from-below.md) give it one.

**Requires:**


**Unblocks:**

- [Elaboration builds the graph](../one-build/elaborate-into-the-graph.md) —
  fewer judgements left open.
- [A check settled arm by arm](checks-by-arm.md) — a check this item refuses
  though it holds at every binding.
- [A `FOR ALL` name bounded from below](bounds-from-below.md) — a requirement
  this item refuses for want of a bound.
- [A view hides by type alone](views-hide-by-type.md) — a view's barrier made of its types alone.
- [A carrier lies under its declared bound](carriers-show-their-bound.md) — a
  body that may rely on its signature's bound.
