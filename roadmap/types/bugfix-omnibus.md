# Bugfix omnibus

Thirteen places where the types contradict a rule the language already states,
each fixed with no new capability.

## Wrong answers, panics and spurious refusals

### A member read through a view

A member chain through a view's nested module member, typed at load and read
where the program runs.

The load reads nothing through a view's tree. A path through a view's nested
module member resolves by class over a leaf on the view whose chain nothing
binds, so a rigid reaches the run. Over the `NESTED` prelude of
[`dispatch/tests/modules.rs`](../../src/dispatch/tests/modules.rs),
`PRINT v.inner.Extra` panics a debug build, "a rigid fact … reached the run"
([`records.rs`](../../src/scope/records.rs)), and faults a release build with
`` `Extra` names no binding visible here ``, where `LET i = v.inner` then
`i.Extra` names the member. `inner`'s declared type leaves `Extra` hidden;
only the nested view carries it.

A parameter bound to a view fails the same way, through its `LET` spelling
too. This prints `start` and then panics a debug build, or faults a release
build with `` `Carrier` names no binding visible here ``, though
`(VIA outer)` prints `0`:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0))
EXPR FOR ALL #[Cr] #(ECHO elem :(Counter WITH {Carrier = Cr})) -> Cr = #(elem.zero)
SIG Outer = #[(VAL inner :Counter)]
MODULE outer = ((LET inner = ints))

EXPR #(VIA o :Outer) -> Number = #(
  (LET i = o.inner)
  (ECHO i)
)

PRINT "start"
PRINT (VIA (outer :| Outer))
```

The run does not seal a nested member either: over the same prelude,
`PRINT (outer :| Outer).inner.zero` prints `0`, since `Outer` hides no
parameter of its own and the barrier carries `inner` as it is
([`coerce.rs`](../../src/knot/module/coerce.rs)). A module a view's function
member returns crosses out unsealed the same way:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Maker = #[(VAL make :(FN :{} -> Counter))]
MODULE ints = ((LET zero = 0))
MODULE mk = ((LET make = (FN :{} -> Counter = #(ints))))
LET v = (mk :| Maker)
PRINT (v.make {}).zero
```

prints `0`.

**Acceptance criteria.**

- A type path through a view's nested module member names the member the
  nested view hides: over the `NESTED` prelude, `PRINT v.inner.Extra` prints
  `Extra`, and `LET t :(v.inner.Extra) = v.inner.two` then `PRINT t` prints
  `Extra(s)`, as they do through `LET i = v.inner`. The test
  `a_path_through_a_nested_view_names_its_hidden_member` passes un-ignored.
- The `VIA` program above is refused where its call binds `o`, in a debug and
  a release build alike: `VIA` returns the nested view's carrier, which never
  satisfies its declared `Number`.
- With `VIA` declared at a return nothing sealed crosses, the call runs in
  both builds:

  ```koan
  EXPR #(VIA o :Outer) -> Str = #(
    (LET i = o.inner)
    (PRINT (ECHO i))
  )

  PRINT "start"
  VIA (outer :| Outer)
  ```

  prints `start`, then `Carrier(0)`, as `(PRINT (ECHO o.inner))` written in
  place prints.
- `PRINT (outer :| Outer).inner.zero` prints `Carrier(0)`, and the `Maker`
  program above prints `Carrier(0)`.
- A view that would unseal a nested member its operand's view seals is
  refused as revealing it:

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  SIG Outer = #[(VAL inner :Counter)]
  SIG Shown = #[(VAL inner :(Counter WITH {Carrier = Any}))]
  MODULE ints = ((LET zero = 0))
  MODULE outer = ((LET inner = ints))
  LET v = (outer :| Outer)
  LET w = (v :| Shown)
  PRINT w.inner.zero
  ```

- [Tree application](../../src/dispatch/graph/README.md#the-domain) reads a
  member chain through a view's tree, under a binding as at the load.

### A tail call keeps every retype

A declared return that yields the same value wherever its call is placed.

A frame's value is retyped to its declared return
([frames, contracts and tails](../../src/program/README.md#frames-contracts-and-tails)),
but two kinds of call skip a retype. A tail hop's
[`Contract`](../../src/program/record.rs) keeps one type to check, the
innermost callee's return, and one to retype to, the outermost's (`frame` in
[body.rs](../../src/program/body.rs)). Where the outermost return re-stamps
less than the inner one, a tail call yields a different value than the same
call bound first:

```koan
EXPR #(INNER) -> :{x :Number} = #({x = 1, y = 2})
EXPR #(OUTER AS Ty :Type) -> Ty = #(INNER)
EXPR #(KEEPS AS Ty :Type) -> Ty = #(
  LET v = (INNER)
  v
)
PRINT (OUTER AS Any)
PRINT (KEEPS AS Any)
```

prints `{x = 1, y = 2}`, then `{x = 1}`. A call through a function value seen
at a wider type checks the value against the function's own return but
retypes it only to the wider one:

```koan
EXPR #(APPLY f :(FN :{} -> Any)) -> Str = #(PRINT (f {}))
LET g = (FN :{} -> :{x :Number} = #({x = 1, y = 2}))
APPLY g
PRINT (g {})
```

prints `{x = 1, y = 2}`, then `{x = 1}`.

**Acceptance criteria.**

- A call in tail position yields the same value as the same call bound to a
  name and returned: `OUTER` and `KEEPS` above print the same record value.
- A call through a function value seen at a wider type yields the value its
  own declared return gives: the `APPLY` program prints `{x = 1}` twice, and
  so does a frame called so whose body tail-calls a callee of its own return.
- A tail recursion N deep still holds a constant number of cells.

### A carried union at a contravariant position

A solve over a union an argument carries where the order turns over, answered
by a rule blind to the union's member order.

A declared union's members are tried most specific first, and a tie is refused
where it is declared
([solving](../../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind)),
but a union the *argument* carries at a contravariant position is tried member
by member in the order the union stores them, and the first member that admits
keeps its contributions (`under_carried` in
[unify.rs](../../lattice/src/types/unify.rs)). Under
`EXPR FOR ALL #[Elt] #(KAA f :(FN :{x :(LIST OF Elt)} -> Null)) -> Str`, a
function over `(LIST OF Number) | (LIST OF Str)` solves `Elt` to `Number`, and
one over `(LIST OF Bool) | (LIST OF Str)` to `Bool`. Each answer is one the call
admits, but which one a program gets turns on handle order, by keyword and by
name alike — so on how the program is spelled: with two `NEWTYPE`s `Apple` and
`Pear`, a function over `(LIST OF Apple) | (LIST OF Pear)` solves `Elt` to
`Apple`, and the same union written `(LIST OF Pear) | (LIST OF Apple)` to
`Pear`.

A pin is solved from both sides, so a declared union inside one ties wherever
the pin sits, and a binder holding such a tie is refused as `TiedUnion` even
under a function's parameter list, where a union outside a pin is taken whole.
Under `SIG Holder FOR ALL #[Item] = #[(VAL v :Item)]`, neither of these
declares:

```koan
EXPR FOR ALL #[Elt Key] #(FF f :(FN :{x :(Holder WITH {Item = (Elt | Key)})} -> Null)) -> Str = #("ok")
EXPR FOR ALL #[Elt Key] #(GG h :(Holder WITH {Item = (Elt | Key)})) -> Str = #("ok")
```

**Acceptance criteria.**

- `KAA` over a function on `(LIST OF Apple) | (LIST OF Pear)` solves `Elt` to
  one type whichever order the union is written in, by keyword and by name.
- A law in the [property suite](../../lattice/src/types/tests/properties.rs)
  states that a solve's answer does not depend on the order a carried union's
  members were interned in.
- `FF` and `GG` above declare, and a call of each over `Holder` pinned at
  `Number` solves `Elt` and `Key` to `Number` whichever order the pin's union
  is written in.
- A union whose members tie declares outside a pin too:
  `EXPR FOR ALL #[Elt Key] #(KAA u :(Elt | Key)) -> :(LIST OF Type) = #([Elt, Key])`
  over `1` prints `[Number, Number]`, and over `(:{a :Elt} | :{b :Key})` with
  `{a = 1, b = "s"}` it prints `[Number, Str]`, by keyword and by name and
  whichever order each union is written in.

### A slot type no value inhabits

A record type with a `Never` field, read as the `Never` it is in the class
walk.

*Fits*' shape clause and the per-class ranking verdict walk a shape's
[priority classes](../../lattice/src/types/solving.md#priority-classes) with
the other shape's slot types as arguments, each standing for every type a call
carries under it. A slot type exactly `Never` stands for no call, and the walk
leaves its slot out (`ClassWalk::over_slot_types` in
[`ranking.rs`](../../lattice/src/types/ranking.rs)). A slot type no value
inhabits that is not the node `Never` — `{x :Never}`, which
`{x :Number} & {x :Str}` meets to — is read as a call: the class first
mentioning a variable fixes it at that type, and a later class refuses the
other side's rigid variable against it. So *fits* is not transitive through a
written-order shape with such a slot. A probe
(`probe_an_uninhabited_record_slot_in_a_solving_class`, kept out of the tree)
shows the break.

**Acceptance criteria.**

- *Fits* is transitive through a written-order shape whose slot type is a
  record type no value inhabits, bare or as a list's element or a dict's
  value, and a law over generated chains draws such a slot.
- `{x :Number} & {x :Str}` at a slot solves no variable, as `Never` there
  solves none.
- A record type with a field at `Never` keeps its shape: a lower end such as
  `{a :Never}` still refuses a call no binding of it admits
  (`a_slot_above_no_type_an_argument_can_carry_refuses_the_load`).

### A tagged value compared across related applications

`==` compares two tagged values by their payloads only where they carry one
type, though it compares two containers wherever one's type satisfies the
other's (`surface_gate` in
[`equality.rs`](../../src/values/equality.rs);
[equality and rendering](../../src/values/README.md#equality-and-rendering)).
A union's parameter is stamped on every variant
([`tutorial/12-functors.md`](../../tutorial/12-functors.md)), so a declared
return makes a value unequal to the same construction written bare:

```koan
LET half = (FN :{n :Number} -> :(Result {Ok = Number, Error = Str}) = #(Result.Ok (n / 2)))
PRINT ((half {n = 20}) == (Result.Ok 10))
```

prints `false`.

**Acceptance criteria.**

- Two tagged values whose types are related, one satisfying the other, compare
  by their payloads: the `half` line prints `true`, and
  `LET a :(Option {Elem = Number}) = (Option.Some [])` then
  `PRINT (a == (Option.Some []))` prints `true`.
- Two tagged values at unrelated types stay unequal, as two empty lists bound
  at `LIST OF Number` and `LIST OF Str` are: `(Option.Some [])` bound at
  `Elem = Number` and at `Elem = Str`, two heads over equal payloads, and a
  sealed value against its payload.

### A module pinned at its paths however it is held

A member read off a module binder the run retyped, typed as its `LET` spelling
is.

A value the run retypes by its fit to a signature type leaving a head
parameter unpinned is typed exactly at that type
[pinned at its paths](../../src/dispatch/README.md#static-types) only where a
module binder roots it. A member read off a binder the run retyped to a
signature is not pinned ([paths](../../src/dispatch/walk/paths.rs)): it stays
at most its signature, so a pin over a callable's own variable never solves
against it at load. Under

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR FOR ALL #[Cr] #(ECHO elem :(Counter WITH {Carrier = Cr})) -> Cr = #(elem.zero)
MODULE ints = ((LET zero = 0))
SIG Outer = #[(VAL inner :Counter)]
MODULE outer = ((LET inner = ints))
```

this is refused at load (`no overload of ECHO _ admits this argument`):

```koan
EXPR #(GO g :Module) -> Number = #(
  (LET o = (g :! Outer))
  (ECHO o.inner)
)
PRINT (GO outer)
```

and alike over `LET o :Outer = g`, and over `LET o = (MAKE g)` under
`EXPR #(MAKE g :Module) -> Outer = #(g)`. With `(LET i = o.inner)` first,
`ECHO i` prints `0`, as `ECHO o.inner` over a parameter `o :Outer` does.

Under `:!` and `MAKE`, a written path `:(o.inner.Carrier)` names a class of its
own beside the one `ECHO o.inner` would solve against, and neither class is
reachable, so this panics the load ("a path variable a static type names has a
root its shape reaches") under all three spellings of `o`:

```koan
EXPR FOR ALL #[Elt] #(SAME a :Elt AND b :Elt) -> Elt = #(a)
EXPR #(GO g :Module) -> Number = #(
  (LET o = (g :! Outer))
  (LET w :(o.inner.Carrier) = o.inner.zero)
  (SAME w AND w)
)
PRINT (GO outer)
```

**Acceptance criteria.**

- Each of the three `ECHO o.inner` programs above prints `0`, decided at
  load.
- The read loads inside a callable that captures `o`:
  `(LET f = (FN :{} -> Number = #(ECHO o.inner)))` then `(f {})` in place of
  `(ECHO o.inner)` prints `0`.
- The `SAME` program prints `0` under each of the three spellings of `o`.

### A `USING` header at a meet of signatures

A [`USING … SCOPE`](../../src/scope/README.md#names-that-arrive-at-run-time)
header whose ascription meets two signatures loads, but its run stops on a
refused step (`Step(Refused)`) instead of picking `PICK`'s overloads from the
meet:

```koan
SIG Pick FOR ALL #[Carrier] = #[(EXPR #(PICK x :Carrier) -> Str)]
SIG Named = #[(VAL name :Str)]
MODULE pk = (
  LET name = "pk"
  EXPR #(PICK x :Number) -> Str = #("n")
  EXPR #(PICK x :Str) -> Str = #("s")
)

PRINT (USING (pk :! ((Pick WITH {Carrier = Str}) & Named)) SCOPE (
  PICK "a"
))
```

It stalls alike where the meet is written over a run-bound name:

```koan
EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Str = #(
  USING (pk :! ((Pick WITH {Carrier = Elt}) & Named)) SCOPE (
    PICK x
  )
)
PRINT (SUBJECT "a")
PRINT (SUBJECT 1)
```

So the test of header picks over a meet
(`header_picks_over_a_carried_type_no_application_spells_are_a_fresh_load_s`)
compares two runs that both stall. The block-shape reader takes any connector
between two signatures for a pin (`type_names` in
[`surface.rs`](../../src/scope/shape/build/surface.rs)), so it surfaces only
the names of the meet's left side, and the run, counting the whole meet's,
finds one name too few. A union header,
`USING (pk :! (Named | (Pick WITH {Carrier = Str}))) SCOPE (…)`, stalls the
same way.

**Acceptance criteria.**

- The first program above prints `s`: the header picks `PICK`'s overloads
  from the meet.
- The second prints `s`, then `n`, each call picking what a fresh load with
  `Elt` declared at the call's type picks.
- The test above compares two runs that finish, and asserts what each
  prints.
- A meet whose two sides both declare one name, and a meet of three
  signatures, surface each name once.
- The union header above refuses the load: `USING` cannot tell which names
  it surfaces.

### A projection's base rebuilt outside its bound

A rebuild that replaces a projection's base by a type outside the base's bound
panics in `reassemble`
([`unary.rs`](../../lattice/src/types/walk/unary.rs)): the piece of such a
type does not exist, and the rebuild has no variance to pick an end. Today
only `substitute_levels` reaches it, with bindings under their bounds;
`read_through` reads a projection by its base and falls back to the
projection's own end
([reading through intervals](../../lattice/src/types/solving.md#substitute-then-ask)).
Nothing in a binding's type says it lies under its bound, so the arm's
`expect` is a check at run standing where the types should rule the case out.

**Acceptance criteria.**

- The projection arm of `reassemble` holds no check that can fail: a rebuild
  cannot be handed a base outside the base's bound.

### A recursive family retyped at other arguments

A value of a family that applies itself, retyped at arguments other than the
ones it carries, exhausts memory as the program runs. Whether a retype may
hide a stored field is asked by `hides_more`
([`fill.rs`](../../src/values/fill.rs)), which compares two applications by
unfolding their representations. Unfolding a self-applying family's
representation comes back to the pair it started from, and an argument that
grows never repeats one, so the walk does not end:

```koan
UNION (Elem -> Chain) = #{End: Null, Link: :{next :(Elem -> Chain)}}
LET c :(Chain {Elem = Number}) = (Chain.Link {next = (Chain.End null)})
PRINT c
```

The tutorial's `Tree` retyped at bare `:Tree` does the same, and so does any
restamp or hold across differing arguments: a slot typed
`:(Number -> Chain)`, a `:(LIST OF (Number -> Chain))`, a construction whose
elements differ in type, and `next :((LIST OF Elem) -> Nest)`.

**Acceptance criteria.**

- The `Chain` program above loads and runs, as the same program ascribed at
  bare `:Chain`, at `:(Chain.Link {Elem = Number})` and over a two-parameter
  `Chain` does; so do the tutorial's `Tree` at bare `:Tree` and at
  `Tree {Elem = Any}`, a `Link` passed to a `:(Number -> Chain)` slot or held
  in a `:(LIST OF (Number -> Chain))`, a `Seq` construction whose `value`s
  differ in type, and a `Nest` whose argument grows.
- A retype that makes a field typed by a parameter exactly `Null` still
  reports that it may hide the field.

## Holes in an existing check

### The overlap check over a parametric registration

A user overload a builtin always beats, refused at load whether its signature
is closed or quantified.

[The overlap check](../../src/dispatch/README.md#the-overlap-check) reads a
registration's load-time expression shape, and checks a closed or a rigid one:
a rigid one's check is a stored question each instance answers
([stored questions](../../src/build/README.md#stored-questions)). A quantified
one is never checked: `EXPR FOR ALL #[Elt] #(x :Elt + y :Elt) -> Str = #("mine")`
loads beside the builtin `+`, which wins every call the two share:
`PRINT (1 + 2)` prints `3`.

**Acceptance criteria.**

- The quantified `+` above refuses the load with `ShapeError::Overlaps`, as a
  closed overload meeting the builtin `+` does.
- A quantified registration no binding within its group's bounds makes
  overlap a builtin loads: `EXPR FOR ALL #{Elt: Str} #(x :Elt - y :Elt) -> Str`
  beside the builtin `-` over `Number`.

### A hold no binding can fit, refused at load

A `:!` over a module binder at a signature no instance of the binder's own
signature can fit, refused where it is written.

A member read or a call over a module binder that no instance of its declared
signature can satisfy is refused at load, called or not: under
`peek = (FN :{m :Counter} -> Str = #(m.extra))`, `peek` is refused uncalled
([`signature_outside`](../../src/scope/heads.rs)). A hold is not:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Extra = #[(VAL extra :Str)]
LET peek = (FN :{m :Counter} -> Extra = #(m :! Extra))
PRINT "start"
```

prints `start`, and `peek` is refused only where a call binds `m`, though no
module `m` may hold declares `extra`.

**Acceptance criteria.**

- `peek` above is refused at load, uncalled, naming `Extra`'s member
  `Counter` lacks.
- A hold at a signature some instance of the binder's signature can fit loads
  and is checked by the call, as today.

### A surfaced head reads only the parameters its shape names

A `USING … SCOPE` block's surfaced head is exactly its declared return under
the call's solve only where its registered shape is closed
([static types](../../src/dispatch/README.md#static-types)). The head's entry
binds every head parameter of its signature, including one its shape never
names (`head_entry` in [`unit.rs`](../../src/elaborate/unit.rs)), and an
unpinned one is read at the block's own type name, which a run binds, so any
such read makes the shape rigid. Over a module the load does not know, a
header or view leaving `Carrier` unpinned makes the call at most the head's
return, though `GET` names no `Carrier`:

```koan
SIG Viewed FOR ALL #[Carrier] = #[(VAL zero :Carrier) (EXPR FOR ALL #[Elt] #(GET x :Elt) -> :{x :Elt})]
MODULE m = (
  (LET zero = 0)
  (EXPR FOR ALL #[Elt] #(GET x :Elt) -> :{x :Elt, y :Str} = #({x = x, y = "leak"}))
)
EXPR #(TRY g :Module) -> Str = #(
  USING (g :! Viewed) SCOPE (ATTR (GET 1) y)
)
PRINT "start"
PRINT (TRY m)
```

prints `start`, then faults `:{x :Number} has no field y`, and alike with `:|`
in place of `:!`. Over `(g :! (Viewed WITH {Carrier = Number}))`, the same read
refuses the load.

**Acceptance criteria.**

- A surfaced head whose shape names no unpinned head parameter is closed: the
  program above refuses the load with `:{x :Number} has no field y`, over
  `:!` and over `:|`.
- A head whose shape names an unpinned head parameter is read as it is today.

### A view whose dict key names a hidden parameter

A `:|` view's barrier rebuilds a dict at `MAP <carrier> -> …` but leaves its
keys as the module's own scalars
([members are born coerced](../../src/knot/module/README.md#members-are-born-coerced);
the dict arm of [`coerce.rs`](../../src/knot/module/coerce.rs)), whose comment
assumes no dict's key type names a parameter a view hides. So a raw key reads
through the view:

```koan
SIG Table FOR ALL #[Carrier] = #[(VAL table :(MAP Carrier -> Number)) (VAL k :Carrier)]
MODULE m = (
  (LET Carrier = Number)
  (LET table = {1: 10, 2: 20})
  (LET k = 1)
)
LET v = (m :| Table)
LET peek = (FN :{d :(MAP Any -> Number)} -> Str = #(PRINT (d 1)))
PRINT v.table
peek {d = v.table}
PRINT (v.table v.k)
```

prints `{1: 10, 2: 20}`, then `:(Ok {Error = Never, Ok = Number})(10)`, then
faults with `Carrier cannot be a dict key`.

**Acceptance criteria.**

- `m :| Table` is refused where the view is built, as a cyclic data member and
  a family application over a hidden parameter are: `member table cannot take
  its view's type`.
- `m :! Table` and `m :| (Table WITH {Carrier = Number})` build and read as
  today.

## Directions

Each bullet names the bug it belongs to.

- *A tail call: which frame's retype a hop may drop — decided.* Each frame
  owes its own contract: its value is retyped to its own declared return,
  then, where it was called through a wider type, to that type's return. A
  call hops where the callee's return and the calling frame's are one type,
  or where the calling frame's return re-stamps nothing, so the hop drops
  nothing; a frame called through a type other than its own never tails, as a
  frame called through a barrier never does. A recursion's returns around the
  loop are one type, so it still runs in constant cells.
- *A slot type no value inhabits: how the walk sees an uninhabited type —
  decided.* The class walk leaves out a slot whose type no value inhabits —
  `Never`, a record type with such a field, a union of such types — as it
  leaves out `Never`. Canonicalizing such a type to `Never` was turned down: a
  lower end like `{a :Never}` says the binding is a record with field `a`, and
  load refusals read it.
- *A tagged value's equality: who owns a union's parameter — decided.* The
  union: each variant is a family over all of the union's parameters, and a
  binder stamps them, as the tutorial states. A parameter no payload names is
  a working brand (`UNION (Unit -> Length) = #{Exact: Number, Approx: Number}`
  under `:(Length {Unit = Meters})`), and dispatch reads the stamp. What the
  stamp broke was equality, which reads it as containers' equality does.
- *A barrier: a dict keyed by a hidden parameter — decided.* Refused where the
  view is built, a stopgap that
  [a view hides by type alone](views-hide-by-type.md) lifts, with the
  barrier's other two refused shapes.
- *A `USING` header at a meet: what the block-shape reader walks — decided.*
  Only `WITH` pins a signature; `&` walks both sides, a chained meet each, and
  the names it surfaces are deduplicated. Any other connector refuses the
  load, so a union header is refused there rather than stalling.
- *A projection's base: what says a binding lies under its bound — decided.*
  Nothing needs to: the run reads a load-time type over a scheme through point
  intervals, as it already does over a plain type, so a projection's base is
  read through the projection's own range and falls back to its end. A
  rebuild never rebuilds a projection's base, and `substitute_levels` and
  `substitute_derived` go.
- *A member read through a view: a path through a nested view — decided.* The
  load reads a member through a view's tree: a step through a `Tree::View`
  yields the nested member's view tree — the underlying's member viewed at
  its declared application with the outer view's hidden sides, as
  `nested_view` builds it — its digest the run's nested view's
  ([`graph/trees.rs`](../../src/dispatch/graph/trees.rs) `read_step`).
- *A member read through a view: what a view at a signature with no head
  parameter shows of a nested member — decided.* The run seals it, as
  [carriers and paths](../../design/modules.md#carriers-and-paths) says: a
  view's nested module member is a view of the underlying's in turn, with a
  carrier for each parameter of the nested signature its application leaves
  unpinned. Over `LET v = (outer :| Outer)`, `v.inner.zero` prints
  `Carrier(0)`, where the run reads `inner` unsealed and prints `0`. A module
  a view's function member returns is viewed as it crosses out, as the same
  section says.
- *A member read through a view: a nested member whose signature hides
  nothing — decided.* The run views a nested member only where its signature
  leaves a head parameter unpinned; one that hides nothing stays the
  underlying member retyped, which differs from a view only in its identity.
  [A view hides by type alone](views-hide-by-type.md) closes that gap, so the
  design doc keeps every nested module member a view.
- *A carried union: what one at a contravariant position contributes —
  decided.* The meet of every admitting member's contributions, so `Elt` is
  bounded by each and solves to `Never` above, as upper contributions from
  two functions already meet. The meet is order-free and sound, and refuses a
  call another slot pins above `Never`. It is a change to the type lattice's
  unifier.
- *A union's members: which keep their contributions — decided.* One rule
  wherever a solve tries a union's members: every most-specific member that
  admits keeps its contributions. No union's answer then turns on its member
  order, so `TiedUnion` goes: a union whose members tie declares inside a pin
  or out, and `FF` and `GG` both declare. An argument both tied members admit
  binds both, so a call whose other slots bound one of them below the argument
  is refused, though binding the other alone would admit it.
- *A module pinned at its paths: a retyped module's members — decided.* A
  member of a binder exact at a pinned application reads its class off that
  application, as a written path does. The member read is no bind site of its
  own: the load's reachability check steps into a retyped module's members,
  order-free, as it steps into a module body's.
- *A module pinned at its paths: a written path over a retyped binder —
  decided.* An unannotated binder exact at a pinned application is read
  through that application, as a parameter's or an annotation's declared type
  is, so `:(o.inner.Carrier)` and `ECHO o.inner` name one class under `:!` and
  `MAKE` too.
- *The overlap check: which bindings a quantified registration is checked at —
  decided.* Refused where some binding within its group's bounds makes every
  slot pair meet a builtin overload's above `Never`, the closed rule read over
  the bounds, since the builtin wins every call at that binding. The `+`
  criterion needs it: not every binding of `Elt` meets the builtin `+`.
- *A hold no binding can fit: where the check sits — decided.* In the hold's
  own never-satisfies check, through `signature_outside` as a member read's
  check reads it. A question its binding answers cannot refuse `peek`
  uncalled: the load makes no instance of a body no call reaches
  ([an exhaustive check](../one-build/exhaustive-check.md)).
- *A surfaced head: which parameters a head's entry reads — decided.* Only
  those its shape names, so a parameter it never reads leaves no rigid read
  behind.
- *A recursive family retyped: how `hides_more` compares two applications —
  decided.* By their arguments, as the order compares two applications of one
  family, never by unfolding their representations; a new argument exactly
  `Null` where the old one is not reports a possible hide, as a field typed by
  the parameter would.

## Dependencies

A module read through a record's field is
[a module read out of a nominal parameter](../one-build/nominal-parameters-traced.md)'s.
The fixes to a carried union, an uninhabited slot type and a projection's base
change `lattice/src/types`, which the user has approved. A cyclic data member
and a family application over a hidden parameter, which the barrier refuses,
are [a view hides by type alone](views-hide-by-type.md)'s.

**Requires:** none.

**Unblocks:**

- [A module passed through a member of a view or of a body that captures](../one-build/view-members-traced.md) — the step through a view's tree that a member read through a view lays.
- [A view hides by type alone](views-hide-by-type.md) — its dict refusal and the run's nested seal are what that item replaces.
