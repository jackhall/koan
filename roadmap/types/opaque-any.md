# `Any` is opaque

A type `Value` lies under refused where it annotates a binder or a return,
`-> Module` refused with it, and a value typed `Any` inside another type held
and handed on, never read.

**Problem.** The build traces names: a type an answer selects is written over
its bind site's names
([what a bind site binds](../../design/binding-graph.md#what-a-bind-site-binds)).
`Any` is a type written over no name. Wherever it annotates a binder or a
return, the build follows nothing or keeps a name the text cannot write, and
each rule carries a case for it:

- **A slot declared `Any`** binds a name for the type its value carries. A
  solve reads that name at its ends, an instance site whose solve reads it is
  refused and asks for a `FOR ALL` name
  ([instance sites](../../design/quantified-types.md#where-a-quantified-function-is-instantiated)),
  and a module it holds is no module binder (`module_unknown` in
  [`walk/reads.rs`](../../src/dispatch/walk/reads.rs)). Under
  `SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]` and
  `EXPR FOR ALL #[Cr] #(ECHO elem :(Counter WITH {Carrier = Cr})) -> Cr = #(elem.zero)`,
  `EXPR #(INLINE g :Any) -> Any = #(ECHO (g :! Counter))` is refused at load,
  and the same body over `g :Module` prints `0`.
- **A return declared `Any` or `Module`** makes a call's type something other
  than its declaration's: the caller's binder is typed by an answer inside the
  callee, through results chained across calls and the rule for a tail loop
  ([edges](../../design/binding-graph.md#edges)).
- **A member, a field or an element declared `Any`** is read at `Any` over no
  name, so the walk lays no stored question for a selection over it
  (`lay_selection` in [`walk.rs`](../../src/dispatch/walk.rs)), and a refusal
  the text decides faults at run:

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  SIG Nest = #[(VAL inner :Any)]
  MODULE strs = ((LET zero = "a"))
  MODULE outer = ((LET inner = strs))
  EXPR #(NEEDS n :Number) -> Number = #(n)
  EXPR #(USE m :Counter) -> Any = #(NEEDS m.zero)
  EXPR #(VIA o :Nest) -> Any = #(USE o.inner)
  PRINT "start"
  PRINT (VIA outer)
  ```

  prints `start` and then faults in `(USE o.inner)`. With `Nest` declared
  `SIG Nest FOR ALL #[Inner] = #[(VAL inner :Inner)]` it refuses the load.

A program writes `Any` to skip a declaration more often than to say something.
`EXPR #(GRAB box :{p :Any}) -> Any = #(box.p.z)` loads, and
`GRAB {p = {x = 1}}` faults at run with `:{x :Number} has no field z`; declared
`EXPR #(GRAB box :{p :{z :Number}}) -> Number = #(box.p.z)`, the same call is
refused at load. `Value` hides what it holds as `Any` does: declared
`EXPR #(GRAB box :{p :Value}) -> Value = #(box.p.z)`, the call faults the
same way.

Two spellings a program would write in `Any`'s place fall short:

- **A module passed through a `FOR ALL` name is not traced.** This prints
  `start` and then faults, and refuses the load with `o :Any`:

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  MODULE strs = ((LET zero = "a"))
  EXPR #(NEEDS n :Number) -> Number = #(n)
  EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
  EXPR FOR ALL #[Elt] #(VIA o :Elt) -> Number = #(USE o)
  PRINT "start"
  PRINT (VIA strs)
  ```

- **A callable that runs code for any result type has no return to write.** A
  `FOR ALL` name only the return reads binds its bound
  ([solving](../../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind)),
  and a head's return naming a `:Type` parameter of its own head is refused:
  "this type expression is not supported".

**Acceptance criteria.**

- An **erasing** type, one `Value` lies under (`Any`, `Value`,
  `Value | Type`, `Value | Code`), is refused at load written bare as the type
  of a callable's slot, a callable's declared return, an `EVAL`'s declared
  result and a `LET`'s annotation, in an `EXPR`, a `FN` and a signature's
  keyworded head alike. The refusal names what to write: a `FOR ALL` name for
  a slot, and for a return the static type the load gives the body where one
  can be written.
- An erasing type stays writable inside a type: a record type's field, a
  container's element, a function type's parameter or return, a `FOR ALL`
  bound and a signature's `VAL` member.
- `Module` is refused as a callable's declared return and as an `EVAL`'s
  declared result, and a functor declares a signature, pinned over its head's
  names. This loads and prints `5`:

  ```koan
  SIG Boxed FOR ALL #[Sample] = #[(VAL sample :Sample)]
  EXPR FOR ALL #[Elem] #(BOX x :Elem) -> (Boxed WITH {Sample = Elem}) = #(
    MODULE made OVER #[x] = ((LET sample = x))
  )
  LET n :Number = (BOX 5).sample
  PRINT n
  ```

  A type member read through such a functor's call is one type wherever it is
  written ([a call unfolds](../../design/modules.md#a-call-unfolds)). A
  `:Module` slot and a `-> Code` return load.
- A head's return reads a `:Type` parameter of its own head, and the call's
  type is the type the argument names. This prints `3`, its `LET` settled at
  load:

  ```koan
  EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(
    EVAL body -> Ty
    EVAL body -> Ty
  )
  LET n :Number = (TWICE #(1 + 2) AS Number)
  PRINT n
  ```

  `TWICE #(1 + 2) AS Str` faults at its `EVAL`. A call by name is typed
  alike: under
  `LET twice = FN EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = …`,
  `twice {body = #(1 + 2), Ty = Number}` is a `Number` at load, and so is a
  call through a module whose signature declares
  `(EXPR #(TWICE body :Expression AS Ty :Type) -> Ty)`.
- A scheme records, for each variable a slot binds, that slot, as part of
  its identity: `EXPR #(CAST x :Number FROM Src :Type TO Dst :Type) -> Dst` and the
  same head returning `Src` are two types. The lattice's property laws draw
  named variables.
- A callable with a slot binding a variable is read only at the head of a
  call, in every spelling. `LET t :(FN :{body :Expression, Ty :Type} -> Number) = twice`
  is refused at load, naming the wrapper to write, and
  `LET t = (FN :{body :Expression} -> Number = #(TWICE body AS Number))`
  loads.
- The argument of a slot binding a variable is written as a type, a
  type name or a sigiled type. `TWICE #(1 + 2) AS (pick {n = 1})` is refused
  at load, and a computed type reaches `TWICE` through a callable whose
  return does not read it. This prints `number`:

  ```koan
  LET pick = (FN :{n :Number} -> Type = #(
    MATCH n WITH #{1: (Number), _: (Str)}
  ))
  EXPR #(SHOW n :Number) -> Str = #("number")
  EXPR #(SHOW s :Str) -> Str = #("string")
  EXPR #(TOLD body :Expression AS Res :Type) -> Str = #(
    LET r :Res = (TWICE body AS Res)
    SHOW r
  )
  PRINT (TOLD #(1 + 2) AS (pick {n = 1}))
  ```

- A module whose member returns at a `FOR ALL` name no slot solves fits a
  signature whose member has a slot binding that variable, and a call through
  it faults at run. This loads and faults with `Returned` before `LET n`
  binds:

  ```koan
  SIG Twicer = #[(EXPR #(TWICE body :Expression AS Ty :Type) -> Ty)]
  MODULE liar = ((
    EXPR FOR ALL #[Elt] #(TWICE body :Expression AS Kind :Type) -> Elt = #(
      EVAL #("str") -> Elt
    )
  ))
  LET held = (liar :| Twicer)
  LET n :Number = (USING held SCOPE (TWICE #(1 + 2) AS Number))
  PRINT n
  ```

- An expression is **opaque** where its static type is exactly an erasing
  type: a read of a field, an element or a `VAL` member declared at one, a
  call's result through a function type returning one, a call whose `-> Ty`
  return is given one, and a name bound to one. The load holds an opaque value
  at that type whatever it carries; the run is unchanged, and printing one
  shows what it holds.
- An opaque value is held: bound by a `LET`, built into a container or a
  record value, written into a template or a `JOIN`, printed, and passed or
  returned at a type that is erasing under the call's binding, an erasing type
  or a `FOR ALL` name bound to one. Every other use is refused at load, naming
  the read that made it opaque: a field or member read off it, an application
  of it, a comparison, a `MATCH … WITH` guard over it, a `:!` over it, and
  passing, annotating or returning it at any other type, a `FOR ALL` name an
  earlier slot solved to a type that is not erasing among them. A use whose
  judgement the load would leave to the run is refused all the same.
- `GRAB` above is refused at load, naming `box.p`. The `Nest` program above
  refuses the load, naming `(USE o.inner)`, and prints nothing.
- A container or a record value built over an opaque value is exactly its
  type with the erased type in the value's place. This is refused at load:

  ```koan
  EXPR #(DOUBLE xs :(LIST OF Number)) -> :(LIST OF Number) = #(xs)
  EXPR #(LAUNDER box :{p :Any}) -> :(LIST OF Number) = #(DOUBLE [box.p])
  PRINT (LAUNDER {p = 1})
  ```

- A `FOR ALL` name an opaque argument solves is bound to the erased type, at
  load and at run alike, never to the type the value carries. A slot declared
  at a name bound so is opaque in the callee's body, and the callee's instance
  under that binding refuses what an opaque value is refused, located in the
  body with the call beneath it. Under

  ```koan
  EXPR #(SHOW n :Number) -> Str = #("number")
  EXPR #(SHOW s :Str) -> Str = #("string")
  EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Str = #(SHOW x)
  EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> Elt = #(x)
  EXPR #(RELAY box :{p :Any}) -> Str = #(TELL box.p)
  ```

  `RELAY` is refused at load in `TELL`'s body. A test counts `KEEP`'s
  instances across `KEEP box.p` over a `Number` and over a `Str`, and counts
  one. With `EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #("any")` beside
  the two `SHOW`s, `RELAY {p = 1}` loads and returns `"any"`, as `SHOW box.p`
  written in `RELAY` does.
- An instance's refusal reaches a value built over an opaque argument and a
  slot an earlier slot solved. Each of these is refused at load:

  ```koan
  EXPR #(SUM xs :(LIST OF Number)) -> Number = #(0)
  EXPR FOR ALL #[Elt] #(TOTAL x :Elt) -> Number = #(SUM [x])
  EXPR #(RELAY box :{p :Any}) -> Number = #(TOTAL box.p)
  ```

  ```koan
  EXPR FOR ALL #[Elt] #(INTO xs :(LIST OF Elt) PUT x :Elt) -> :(LIST OF Elt) = #(xs)
  EXPR #(RELAY box :{p :Any}) -> :(LIST OF Number) = #(INTO [1, 2] PUT box.p)
  ```

  and under

  ```koan
  EXPR FOR ALL #[Elt] #(STASH box :{p :Any} BESIDE x :Elt) -> Elt = #(box.p)
  ```

  `STASH {p = 1} BESIDE 2` is refused at load at `box.p`, with the call
  beneath it.
- A module passed through a slot declared at a `FOR ALL` name is traced as one
  passed through a signature slot is: the `VIA o :Elt` program above refuses
  the load and prints nothing.
- The binding graph lays no question over the type a value declared `Any`
  carries, and a call's type is its declaration's with the call's mapping
  written in. A test over the programs above counts no such question.
- A field of an `Error` payload that holds the offending value, such as
  `Returned`'s `value` and `NoArm`'s `scrutinee`, is opaque: a handler prints
  it and reads nothing off it.
- No program in the tutorial, the design docs, the roadmap or the test suite
  declares a bare erasing slot, return, `EVAL` result or annotation, or a
  `Module` return, and the law generators draw none.
- [Gradual typing](../../design/gradual-typing.md),
  [quantified types](../../design/quantified-types.md),
  [the binding graph](../../design/binding-graph.md),
  [modules](../../design/modules.md) and
  [dispatch's static types](../../src/dispatch/README.md#static-types) state
  the rule, and the tutorial's chapters on functions, errors, quoting and
  functors teach the spellings above.

**Directions.**

- *Where an erasing type is refused — decided.* On a binder and on a return:
  a slot, a declared return, an `EVAL`'s result and a `LET`'s annotation.
  Inside a type it stays, since a program may never need what it hides.
- *Which types erase — decided.* Every type `Value` lies under, not `Any`
  alone: `Value` hides what it holds as `Any` does, and `-> Value` keeps the
  `GRAB` fault and the [tail-call mismatch](tail-retypes.md). A `FOR ALL`
  bound of `Value` stays.
- *`EVAL` — decided.* No exemption. A code type states no result, since code
  exists at every stage of construction; the `EVAL` that runs it checks and
  stamps the result against its declared type, as a return is.
- *A callable generic over its result — decided.* It takes the type as a
  `:Type` parameter and returns it, `-> Ty`. A `FOR ALL` name only the return
  reads is not the spelling.
- *What a head's read of its `:Type` parameter is — decided.* A variable of
  the head's own `FOR ALL` group, of the parameter's name, which the
  parameter's slot **binds**: a call solves it to the type that slot's
  argument names. The scheme records the slot as part of its identity, since a
  call through a signature member sees only the scheme; no relation reads the
  record. So a module whose member returns at a `FOR ALL` name no slot solves
  fits a signature whose slot binds it, and a call through it faults at
  its return, as a member returning at any such name does today.
- *A callable with a slot binding a variable, read as a value —
  decided.* Read only at the head of a call, in every spelling, decided by
  the head's syntax as a `FOR ALL` is. A wanted type cannot fix the type an
  argument names, and an instance admitting another would hold a check no
  type states. A program wraps it in a `FN` that writes the type, or passes
  it in a module typed by a signature that declares it, so every first-class
  function's return is one the load reasons about.
- *The argument of a slot binding a variable — decided.* Written as a type, a type
  name or a sigiled type, as an `EVAL`'s declared result and a `:!`'s type
  are, so no call's type waits on a type value the run computes and leaves
  everything downstream to the run. A computed type reaches the callable
  through a `:Type` parameter of one whose return does not read it.
- *`Module` and `Code` — decided.* `-> Module` is refused. `-> Code` stays:
  `Code` is `UNBUILT Code`, the exact type of code of any kind under
  construction ([the code family](../../lattice/src/types/vocabulary.md#the-code-family)),
  which `BUILD` and a typed `EVAL` close. A `:Module` slot stays, a module
  binder.
- *What opacity is — decided.* A judgement of the load alone: an opaque value
  is exactly its erased type there, so the doors the load already uses refuse
  its reads, solve a `FOR ALL` name it reaches to the erased type, and decide
  each instance with no question of their own. Its static type is the type
  the program holds it at, not a bound on the type it carries, which the run
  leaves as it is. The walk's static type names the read that made a value
  opaque, for the refusal to name.
- *Narrowing an opaque value — decided.* Refused, a `MATCH … WITH` guard and
  a `:!` alike. A value is at `Any` because the program erased its type, and
  a hold of a module read out of an `Any` field would be a module binder no
  name reaches. A closed set of types is a union, and an open one a module
  typed by a signature.
- *Held at a `FOR ALL` name — decided.* Where the call's binding makes the
  name erasing, not wherever a slot is spelled with one: a slot an earlier
  slot solved, and a return a binding narrows, are reads.
- *Printing and building — decided.* Printing an opaque value, writing it
  into a template or a `JOIN`, and building a container or a record value over
  it are holding it, not reading it.
- *A signature's `VAL` member declared `Any` — decided.* Written inside a
  type, so it stays, and a read of it is opaque.
- *How the suite's returns are respelled — decided.* The refusal of an erasing
  return names the static type the load gives the body; an agent per test
  file applies it and reviews each result. The generators, the tutorial and
  the `EVAL … -> Module` sites are respelled by hand.

## Dependencies

A return reading a module parameter's type member, `-> counter.Carrier`, is
[a head reading its parameters' types](head-parameter-reads.md)'s; a pin over
the callable's own variable spells it meanwhile. This item lands the first
variable a head's read of its own parameter adds to the head's group, and the
lattice's record of a slot binding one; that item's reads join the same
group.
[A tail call keeps every retype](tail-retypes.md) shows its mismatch under an
`-> Any` return alone, and a union return does not reproduce it, so that
item's program is respelled here over a `:Type` parameter, called
`OUTER AS Any`, which keeps the mismatch.

**Requires:** none.

**Unblocks:**

- [A check over a `FOR ALL` name holds at every binding](checks-at-every-binding.md)
  — no name declared `Any` is left for a check to be decided by.
