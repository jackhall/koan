# `Any` is opaque

Bare `Any` refused where it annotates a binder or a return, `-> Module`
refused with it, and a value typed `Any` inside another type held and handed
on, never read.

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
refused at load.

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

- Bare `Any` is refused at load as the type of a callable's slot, a callable's
  declared return, an `EVAL`'s declared result and a `LET`'s annotation, in an
  `EXPR`, a `FN` and a signature's keyworded head alike. The refusal names
  what to write: a `FOR ALL` name for a slot, the type returned for a return.
- `Any` stays writable inside a type: a record type's field, a container's
  element, a function type's parameter or return, a `FOR ALL` bound and a
  signature's `VAL` member.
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

  `TWICE #(1 + 2) AS Str` faults at its `EVAL`.
- An expression is **opaque** where its static type is `Any` and names
  nothing: a read of a field, an element or a `VAL` member declared `Any`, a
  call's result through a function type returning `Any`, and a name bound to
  one. An opaque value is bound by a `LET`, built into a container or a record
  value, passed to a slot declared at a `FOR ALL` name, and printed.
- Every other use of an opaque value is refused at load, naming the read that
  made it opaque: a field or member read off it, an application of it, a
  comparison, a `MATCH … WITH` guard over it, a `:!` over it, and passing,
  annotating or returning it at a type other than `Any` or a `FOR ALL` name.
- `GRAB` above is refused at load, naming `box.p`. The `Nest` program above
  refuses the load, naming `(USE o.inner)`, and prints nothing.
- A `FOR ALL` name an opaque argument solves is bound to `Any`, at load and
  at run alike, never to the type the value carries. A slot declared at a
  name bound so is opaque in the callee's body, and the callee's instance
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
  one.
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
  declares a bare `Any` slot, return, `EVAL` result or annotation, or a
  `Module` return, and the law generators draw none.
- [Gradual typing](../../design/gradual-typing.md),
  [quantified types](../../design/quantified-types.md),
  [the binding graph](../../design/binding-graph.md) and
  [modules](../../design/modules.md) state the rule, and the tutorial's
  chapters on functions, errors, quoting and functors teach the spellings
  above.

**Directions.**

- *Where bare `Any` is refused — decided.* On a binder and on a return: a
  slot, a declared return, an `EVAL`'s result and a `LET`'s annotation. Inside
  a type it stays, since a program may never need what it hides.
- *`EVAL` — decided.* No exemption. A code type states no result, since code
  exists at every stage of construction; the `EVAL` that runs it checks and
  stamps the result against its declared type, as a return is.
- *A callable generic over its result — decided.* It takes the type as a
  `:Type` parameter and returns it, `-> Ty`. A `FOR ALL` name only the return
  reads is not the spelling.
- *`Module` and `Code` — decided.* `-> Module` is refused. `-> Code` stays:
  `Code` is `UNBUILT Code`, the exact type of code of any kind under
  construction ([the code family](../../lattice/src/types/vocabulary.md#the-code-family)),
  which `BUILD` and a typed `EVAL` close. A `:Module` slot stays, a module
  binder.
- *Narrowing an opaque value — decided.* Refused, a `MATCH … WITH` guard and
  a `:!` alike. A value is at `Any` because the program erased its type, and
  a hold of a module read out of an `Any` field would be a module binder no
  name reaches. A closed set of types is a union, and an open one a module
  typed by a signature.
- *A `FOR ALL` name bound to `Any` — decided.* Opaque as `Any` itself is, so
  no instance is made for a type only a value carries.
- *Printing and building — decided.* Printing an opaque value and building a
  container or a record value over it are holding it, not reading it.
- *A signature's `VAL` member declared `Any` — decided.* Written inside a
  type, so it stays, and a read of it is opaque.
- *What a head's read of its `:Type` parameter is — open.* A hidden variable
  the type argument pins, as
  [a head's read of a parameter's type member](head-parameter-reads.md) is;
  or the name the parameter's bind site binds, the type a type value denotes.
- *How the suite's returns are respelled — open.* The tests declare `-> Any`
  about 1,100 times. Each written by hand; or each printed from the static
  type the load gives its body's last statement, then reviewed.

## Dependencies

A return reading a module parameter's type member, `-> counter.Carrier`, is
[a head reading its parameters' types](head-parameter-reads.md)'s; a pin over
the callable's own variable spells it meanwhile.
[A tail call keeps every retype](tail-retypes.md) shows its mismatch under an
`-> Any` return alone, and a union return does not reproduce it, so that
item's program is respelled here or the item closed.

**Requires:** none.

**Unblocks:**

- [A check over a `FOR ALL` name holds at every binding](checks-at-every-binding.md)
  — no name declared `Any` is left for a check to be decided by.
