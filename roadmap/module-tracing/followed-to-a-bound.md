# A module is followed through a value, to a bound

How far the load follows a module or a type through the values that hold it,
and what it knows past that.

**Problem.** The load follows a module through a record's fields, a newtype,
a call, a module a call builds and a view. It stops at a list, at what a
`MATCH` gives, and at a record inside a module a call builds. The run then
finds a fault the text decides. Under

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
MODULE strs = (LET zero = "a")
EXPR #(USE m :(Counter WITH {Carrier = Number})) -> Number = #(m.zero)
PRINT "start"
```

each of these prints `start` and then faults:

```koan
LET ms :(LIST OF Counter) = [strs strs]
PRINT (MATCH (ms 0) UNDER Result WITH #{Ok: (USE it), _: (0)})
```

```koan
UNION (Elem -> Option) = #{Some: Elem, None: Null}
EXPR #(UNWRAP o :(Option {Elem = Counter})) -> Counter = #(
  MATCH o UNDER Option WITH #{Some: (it), None: (ints)}
)
PRINT (USE (UNWRAP (Option.Some strs)))
```

```koan
SIG Boxed = #[(VAL inner :{c :Counter})]
EXPR #(WRAP m :Counter) -> Boxed = #(
  MODULE made OVER #[m] = (LET inner = {c = m})
)
LET wrapped = (WRAP strs)
PRINT (USE wrapped.inner.c)
```

So does an annotation at a `:Type` parameter:

```koan
EXPR #(CAST y :Number TO Ty :Type) -> :(Number | Str) = #(
  (LET v :Ty = y)
  (v)
)
LET ts = [:Str :Str]
PRINT (MATCH (ts 0) UNDER Result WITH #{Ok: (CAST 1 TO it), _: (0)})
```

A pin written on one part of a meet is lost at the same places. Where `k` fits
`Counter & Stack` at `Number | Str` only, the path `h.Carrier` is refused under
`(LET h :((Counter WITH {Carrier = g.Carrier}) & Stack) = k)`, with `g.Carrier`
a `Number` ([carriers and paths](../../design/modules.md#carriers-and-paths)).
Put `k` in a `LIST OF` that type and read the element's `Carrier`, or give `h`
back from every arm of a `MATCH`, and the path reads `Number | Str`. A
`NEWTYPE` declared inside a body over `g.Carrier` loses its field's pin alike.

Nothing says how far the load may follow, either. A function that recurs down
a chain would have an instance per link of a chain the text writes, once
[every instance is made at load](../one-build/instances-at-load.md).

A type only an `EVAL` knows is used as any other. Over
`EXPR #(GIVE code :Code) -> Type = #(EVAL code -> Type)`,
`(CAST 1 TO (GIVE #(:Number)))` prints `1`, and `LET Ty = (GIVE #(:Number))`
panics the load ([`sites.rs`](../../src/scope/shape/sites.rs)).

**Acceptance criteria.**

- Each of the four programs above refuses the load and prints nothing. The
  same program over `ints`, or at `:Number`, loads and runs.
- A pin written on one part of a meet holds through a `MATCH`, a list or dict
  element and a `NEWTYPE` declared in the body. This program is refused, as it
  is with `y` read in place of `h`; so is one that reads `h` out of a
  `LIST OF` the type `y` is declared at, or out of a field a body's `NEWTYPE`
  declares at it:

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
  MODULE ints = ((LET zero = 0) (LET more = 1))
  MODULE mixed = ((LET zero = 0) (LET more = "s"))
  EXPR #(GO g :Counter k :(Counter & Stack) n :Number) -> Str = #(
    (LET y :((Counter WITH {Carrier = g.Carrier}) & Stack) = k)
    (LET h = (MATCH n WITH #{0: y, _: y}))
    (PRINT :(h.Carrier))
    ("ok")
  )
  PRINT (GO ints mixed 0)
  ```

- A path enters a recursive type once. Over

  ```koan
  NEWTYPE Chain = :{head :Counter, tail :(Chain | Null)}
  LET two = (Chain {head = strs, tail = null})
  LET three = (Chain {head = ints, tail = (Chain {head = ints, tail = two})})
  ```

  `(USE three.head)` loads, and
  `(MATCH three.tail WITH #{Chain: (USE it.head), Null: (0)})` is refused,
  since every head below the first is one part that may be `ints` or `strs`.
- A function that recurs down a chain has the same number of instances over a
  chain written 4 links deep and one written 128 deep.
- The elements of a list literal are one part, and so are a dict literal's
  values. A list or dict built any other way, one with a splice among them,
  is known by its element type alone. Over `ms :(LIST OF Counter)` so built,
  `USE` of an element is refused; over
  `ms :(LIST OF (Counter WITH {Carrier = Number}))` it loads.
- A `MATCH` whose guards are types or a union's members gives what its arm
  gives, where the scrutinee's static type decides the arm. Any other `MATCH`,
  one over values among them, gives a module or a type only where every arm
  gives the same one. This is refused at `(GO 0)`, and loads where both arms
  give `:Number`:

  ```koan
  EXPR #(GO b :Number) -> :(Number | Str) = #(
    CAST 1 TO (MATCH b WITH #{0: (:Number), _: (:Str)})
  )
  PRINT (GO 0)
  ```

- A written list of names is followed to the `FROM` that reads it. Under

  ```koan
  EXPR #(CUT r :{a :Number} TO names :(LIST OF Name)) -> :{} = #(names FROM r)
  LET some = #[z]
  ```

  `(CUT {a = 1} TO #[a])` prints `{}`, and each of `(CUT {a = 1} TO #[z])`,
  `(CUT {a = 1} TO some)` and `(some FROM {a = 1})` is refused at load, saying
  that `:{a :Number}` has no field `z`. All three fault today once the program
  has started. A `FROM` over a list the load cannot follow to a written one is
  refused.
- Past what the load follows, a use is judged on the part's two bounds. It
  loads where they allow it, and is refused otherwise with a message saying
  that the load cannot tell which module or type this is.
- A type an `EVAL` gives is a value: it prints, is passed, and is bound in
  another `EVAL`'s code. Used as a type in the program, in an annotation say,
  it is refused at load unless its bounds allow the use.
  `(CAST 1 TO (GIVE #(:Number)))` is refused, and
  `LET Ty = (GIVE #(:Number))` no longer panics.

**Directions.**

- *How the depth is bounded — decided.* By type, with no number: where a path
  comes back to a type it has been through, what lies below is one part,
  between the meet and the join of what it stands for. A limit in steps would
  have a program stop loading as a chain gained a link.
- *What the load works out of a value — decided.* What the text writes. A load
  that ran the program to learn which element or arm a value picks would be
  interpreting it, so what depends on a value is left unknown, and judged on
  its bounds.
- *A list of names — decided.* Followed as a type is, whole: a written list
  passed to a parameter is still the one the text writes, with nothing done to
  it as the program runs.
- *A recursive function's result — decided.* One type, as the crate types a
  knot.
- *What following licenses — decided.* What a call is given, and never a body
  its declared types do not allow. `USE m :Counter`, which reads `m.zero` as a
  `Number` with `Carrier` left open, is refused where it is written
  ([what a body may ask of a `FOR ALL` name](../../design/quantified-types.md#what-a-body-may-ask-of-a-for-all-name)).
- *A type name passed a carrier read through a path over a view — open.* It
  passes nothing today, so its reader knows the type by its bounds. Recommended:
  leave it so, since followed it feeds one view's content into a later view's
  pin.

## Dependencies

**Requires:** none — the one evaluation that reads a content tree is built.

**Unblocks:**

- [Every instance is made at load](../one-build/instances-at-load.md) — a
  bound on how many instances one value gives.
- [Types held in record values](../types/types-in-records.md) — a type read
  out of a record parameter.
- [A view hides by type alone](../types/views-hide-by-type.md) — a view read
  back out of a record or a union.
