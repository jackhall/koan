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
  type.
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
- A check that holds at every binding only arm by arm is refused at load:

  ```koan
  EXPR #(DOUBLE n :Number) -> Number = #(n * 2)
  EXPR #(DOUBLE s :Str) -> Str = #(s)
  EXPR FOR ALL #{Elt: :(Number | Str)} #(TWICE x :Elt) -> Elt = #(DOUBLE x)
  ```

- Selection stays a binding's. Under
  `EXPR FOR ALL #{Elt: :{size :Any}} #(DESCRIBE x :Elt) -> Str = #(SHOW (x.size))`,
  with `SHOW` at `Number` and at `Str`, the declaration loads, and a binding
  that leaves `SHOW` no candidate is refused where it is bound.
- A check over a module binder or over a `:Type` parameter is decided where
  that name is bound. This loads:

  ```koan
  EXPR #(CAST y :(Number | Str) TO Ty :Type) -> :(Number | Str) = #(
    LET v :Ty = y
    v)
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
- A keyworded use over a union loads only where every member has a candidate
  that admits it. Under `EXPR #(SHOW n :Number) -> Str` alone,
  `EXPR #(DESCRIBE v :(Number | Str)) -> Str = #(SHOW v)` is refused at load,
  naming `Str`; with `EXPR #(SHOW s :Str) -> Str` beside it, `DESCRIBE` loads,
  and the call picks the candidate.
- An ascription that narrows a union, `v :! Number` over `v :(Number | Str)`,
  is refused at load.
- A check over a value whose static type is unknown is refused at load, a
  `MATCH … UNDER` scrutinee among them.
- A check only a wider value would pass is refused at load: `v :{x :Number}`
  handed to a slot `:{x :Number, y :Number}`, which `v` satisfies only where
  it carries a `y`.
- The graph lays no check question that only a `FOR ALL` name's binding
  decides: a test over the programs above counts none.
- The property laws' generated programs hold every check that reads a
  `FOR ALL` name or a value held at a union by construction, and still draw
  checks a module binder or a `:Type` parameter decides.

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
- *A keyworded use over a union — decided.* Covered member by member: each
  member has a candidate that admits it, and which one runs stays the call's.
- *Where a union's members are judged — decided.* At the site, one judgement
  per member of the static type, so the rule does not wait on
  [a small union split where it is bound](../one-build/small-unions-split.md),
  whose instances would leave a body past its limit of twelve unjudged.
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
  member alone, so that binding is refused, at load where the load makes its
  instance and as a fault where a run computes the type.
- *An instance wanted at a `FOR ALL` name — open.* This loads, and each
  binding decides whether an instance lies under `Elt`
  ([instance sites](../../src/dispatch/README.md#static-types)):

  ```koan
  EXPR FOR ALL #[Elt] #(GIVE x :Elt) -> Elt = #(
    (FN FOR ALL #[Que] :{n :Que} -> Que = #(n))
  )
  ```

  Read
  through its bound `Any`, the return check is unsettled, so this item's rule
  would refuse `GIVE` at its declaration; or the instance stays each binding's,
  as a selection is.
- *Selection — decided.* Left to each binding. A load-time coverage check is
  [unplanned work](README.md#unplanned-work).
- *A requirement no bound states — decided.* Refused. `FRESH` loads under
  [a bound from below](bounds-from-below.md).
- *A `:Type` parameter — decided.* The rule reads `FOR ALL` names alone. A
  `:Type` parameter declares no bound a message could ask for, so a check
  over one stays its binding's.
- *Which bound licenses applying a value — open.* Whether a bound that is a
  union of lists, dicts and function types licenses `(x 0)`, ruled with
  [what a group states of its names](group-constraints.md).
- *How the load reads a derived name from above — decided.* Each rule that
  types a derived name gives, beside its closed ends, an upper end written
  over names — `RETYPED TO Elt` at most `Elt`, a decided name at most the
  union of the types on its answers — and the rigid answer of a check reads
  it, which leaves each rule's closed function alone. Judging a check under
  each answer its questions can take would settle a check arm by arm, which
  is [a check settled arm by arm](checks-by-arm.md)'s.

## Dependencies

The rule over a union reads no `FOR ALL` name, so it needs neither a group's
constraints nor a solve's report; it ships with this item all the same, as one
rule about what a check may leave to a value.

**Requires:**

- [What a `FOR ALL` group states of its names](group-constraints.md) — the
  constraints a refusal here asks for.

**Unblocks:**

- [A check settled arm by arm](checks-by-arm.md) — a check this item refuses
  though it holds at every binding.
- [A `FOR ALL` name bounded from below](bounds-from-below.md) — a requirement
  this item refuses for want of a bound.
- [A view hides by type alone](views-hide-by-type.md) — a view's barrier made of its types alone.
