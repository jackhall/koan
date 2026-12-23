# Functors

A functor is a module parameterized by another module — a function from modules
to modules. In koan a functor is not a separate construct: it is just a function
whose body builds and returns a module. Functors are how you write a component
once and specialize it to many implementations: anything that supplies the
required signature can be plugged in.

## Defining and applying

`EXPR #(<keyword> <param> :<Signature>) -> <ReturnType> = #(<body>)` — the ordinary
expression-shape binder from [chapter 4](04-functions.md). The parameter is a module
constrained by a signature, and the body builds and returns a new module. You
apply it by calling its keyword with a module that satisfies the parameter's
signature, exactly as you would call any other function:

```koan
SIG Ordered = #[(VAL compare :Number)]
SIG Sampled = #[(VAL sample :Number)]
MODULE int_order = (LET compare = 7)
LET int_order_view = (int_order :! Ordered)
EXPR #(MAKESET elem :Ordered) -> Sampled = #(
  MODULE built OVER #[elem] =
    LET sample = (elem.compare)
)
LET number_set = (MAKESET int_order_view)
PRINT number_set.sample
```

```text
7
```

`MAKESET` takes any module satisfying `Ordered` and builds a module around it,
reading the argument's members with `.` just like any module. `OVER #[elem]`
lists what the module reads from the function around it — here, the parameter
`elem` — as [below](#what-a-module-captures) explains. A signature slot is
**structural**: any module whose own members satisfy `Ordered` is admitted, so
`(MAKESET int_order)` on the raw module works too — ascription (`:!` / `:|`) is a
way to *narrow* what the argument exposes, never a prerequisite for passing it.
Two applications to modules with the same content build modules with the same
content, and so with the same types; applications to different modules build
different ones.

A functor declares what it returns as any function does, and a module's type
is a signature: `-> Sampled` here. `-> Module` names no module's type, so the
load refuses it. "Functor" names how you are *reading* the function, not a kind
the language tracks.

Where what the module holds depends on the argument, pin the signature's head
parameters over the functor's own `FOR ALL` names, and each call's module is
typed by what that call passes:

```koan
SIG Boxed FOR ALL #[Sample] = #[(VAL sample :Sample)]
EXPR FOR ALL #[Elem] #(BOX x :Elem) -> (Boxed WITH {Sample = Elem}) = #(
  MODULE made OVER #[x] = ((LET sample = x))
)
LET n :Number = (BOX 5).sample
PRINT n
```

```text
5
```

## The function is an ordinary value

Because a functor is an ordinary function, the combined
`LET <name> = FN EXPR …` statement from
[chapter 4](04-functions.md#two-kinds-of-function) binds it like any other function
— under a snake_case (value-class) name — and the value-side call form works
alongside the keyworded one:

```koan
SIG Ordered = #[(VAL compare :Number)]
SIG Sampled = #[(VAL sample :Number)]
MODULE int_order = (LET compare = 7)
LET make_set = FN EXPR #(MAKESET elem :Ordered) -> Sampled = #(MODULE built OVER #[elem] = (LET sample = (elem.compare)))
LET a = (MAKESET int_order)
LET b = (make_set {elem = int_order})
PRINT a.sample
PRINT b.sample
```

```text
7
7
```

`(MAKESET int_order)` is the keyworded call; `(make_set {elem = int_order})` fills
the parameters by name through the bound function value. Binding it under a
Type-class (capitalized) name is an error — a function is a value, not a type:

```koan
SIG Ordered = #[(VAL compare :Number)]
SIG Sampled = #[(VAL sample :Number)]
LET MakeSet = FN EXPR #(MAKESET elem :Ordered) -> Sampled = #(MODULE built = (LET sample = 1))
```

```text
error: <input>:3:5: `CombinedExpression` takes Identifier as its part 1
```

## What a module captures

A module built at the top level reads any top-level name. A module built inside
a function lists, after its name, every name it reads from the function around
it, as `OVER #[<names>]`. Reading one it does not list is refused before the
program runs:

```koan
SIG Scale = #[(VAL apply :(FN :{x :Number} -> Number))]
EXPR #(SCALED factor :Number) -> Scale = #(
  MODULE scale =
    LET apply = (FN :{x :Number} -> Number = #(x * factor))
)
LET triple = (SCALED 3)
```

```text
error: <input>:2:43: `factor` is read from outside this module; list it under its `OVER`, as `OVER #[factor]`
```

```koan
SIG Scale = #[(VAL apply :(FN :{x :Number} -> Number))]
EXPR #(SCALED factor :Number) -> Scale = #(
  MODULE scale OVER #[factor] =
    LET apply = (FN :{x :Number} -> Number = #(x * factor))
)
LET triple = (SCALED 3)
PRINT (triple.apply {x = 5})
```

```text
15
```

A name read by a function nested in the module counts, as `factor` does here. A
keyworded definition is listed by its key, written as its use is, with `_` in
each slot; what that definition itself reads needs no listing:

```koan
SIG Tens = #[(VAL ten :Number)]
EXPR #(SCALED factor :Number) -> Tens = #(
  (EXPR #(SCALE x :Number) -> Number = #(x * factor))
  MODULE scale OVER #[(SCALE _)] =
    LET ten = (SCALE 10)
)
LET triple = (SCALED 3)
PRINT triple.ten
```

```text
30
```

Without the list, the program is refused, and the message names the key:

```koan
SIG Tens = #[(VAL ten :Number)]
EXPR #(SCALED factor :Number) -> Tens = #(
  (EXPR #(SCALE x :Number) -> Number = #(x * factor))
  MODULE scale =
    LET ten = (SCALE 10)
)
LET triple = (SCALED 3)
```

```text
error: <input>:4:3: `SCALE _` is read from outside this module; list it under its `OVER`, as `OVER #[(SCALE _)]`
```

Why the list? A module is its code and what it captures, so two modules built
from the same code over the same captured values are the same module, with the
same types. That is why two applications of a functor to modules with the same
content build modules with the same types. The list shows what a module
captures where the module is written. A `GROUP` body lists what it reads from
around it the same way, after the group's name.

## Modules in type position

A module is a value, so a module name never names a type on its own. A module's
type is a **signature**, and a signature is written wherever a type is: in a
slot, to admit any module with that interface, and in a return type, to promise
one:

```koan
SIG Ordered = #[(VAL compare :Number)]
MODULE int_order = (LET compare = 7)
EXPR #(MAKESET elem :Ordered) -> Ordered = #(
  MODULE built =
    LET compare = 3
)
LET number_set = (MAKESET int_order)
EXPR #(ECHO elem :Ordered) -> Ordered = #(elem)
LET same = (ECHO number_set)
PRINT same.compare
```

```text
3
```

`ECHO` returns whichever module it was handed, and the returned module stays
live after the call: `same.compare` reads `3` out of the module `MAKESET`
built. Both slots are structural, as above.

A **type member** of a module is read through the module's name, as a value
member is: `:(view.Carrier)` is the type `view` holds for `Carrier`, a type the
signature leaves for each module to choose
([below](#signatures-over-a-type-sig--for-all-and-with)). Under an opaque view
that type is hidden, so only the view's own values have it, and a plain number
does not:

```koan
SIG Ordered FOR ALL #[Carrier] = #[(VAL compare :Carrier)]
MODULE ints = (LET compare = 5)
LET view = (ints :| Ordered)
LET kept :(view.Carrier) = view.compare
PRINT kept
```

```text
Carrier(5)
```

```koan
SIG Ordered FOR ALL #[Carrier] = #[(VAL compare :Carrier)]
MODULE ints = (LET compare = 5)
LET view = (ints :| Ordered)
LET kept :(view.Carrier) = 5
```

```text
error: <input>:4:1: this value is Number, which can never satisfy its annotation Carrier
```

A view is the module it hides and what it shows of it, however many steps it
took to write. Viewing `view` again at `Ordered` shows the same of `ints`, so
it is `view` itself, with the same `Carrier`. A view of a view must hide again
everything its source hides: `Shown` shows `compare` at `Any`, which `view`
hides, so viewing `view` at `Shown` is refused, though viewing `ints` at
`Shown` is not:

```koan
SIG Ordered FOR ALL #[Carrier] = #[(VAL compare :Carrier)]
MODULE ints = (LET compare = 5)
LET view = (ints :| Ordered)
LET again = (view :| Ordered)
LET kept :(view.Carrier) = again.compare
PRINT kept
```

```text
Carrier(5)
```

```koan
SIG Ordered FOR ALL #[Carrier] = #[(VAL compare :Carrier)]
SIG Shown = #[(VAL compare :Any)]
MODULE ints = (LET compare = 5)
LET view = (ints :| Ordered)
LET shown = (view :| Shown)
```

```text
error: <input>:5:13: this view shows `compare` where its source hides it: a view of a view must hide again everything its source hides
```

A member can be read through any expression that gives a module, a functor's
call included. Put the call in parentheses and write the `.` straight after
them, with no space: `(MAKESET up).empty` reads a value member, and
`:((MAKESET up).Set)` a type member. Koan works out what the call builds before
the program runs, so `:((MAKESET up).Set)` is one type wherever it is written,
and it is the type the call's values carry:

```koan
SIG Ordered = #[(VAL compare :Number)]
SIG Collection FOR ALL #[Set] = #[(VAL empty :Set)]
MODULE up = (LET compare = 1)
MODULE down = (LET compare = 2)
EXPR #(MAKESET elem :Ordered) -> Collection = #(
  (MODULE built OVER #[elem] = (LET empty = [elem.compare]))
  (built :| Collection)
)
LET kept :((MAKESET up).Set) = (MAKESET up).empty
PRINT kept
```

```text
Set([1])
```

Applications to modules of different content build different modules, so
their types are different too, though both are called `Set`. A value of
`(MAKESET down)`'s `Set` is refused where `(MAKESET up)`'s is wanted, and the
refusal says the two `Set`s are different types:

```koan
SIG Ordered = #[(VAL compare :Number)]
SIG Collection FOR ALL #[Set] = #[(VAL empty :Set)]
MODULE up = (LET compare = 1)
MODULE down = (LET compare = 2)
EXPR #(MAKESET elem :Ordered) -> Collection = #(
  (MODULE built OVER #[elem] = (LET empty = [elem.compare]))
  (built :| Collection)
)
LET mixed :((MAKESET up).Set) = (MAKESET down).empty
```

```text
error: <input>:9:1: this value is Set, which can never satisfy its annotation Set
  these are two different carriers, both named `Set`
```

Inside a functor, a call over the functor's own parameter builds a module that
depends on the argument, so a type read through that call written in place is
refused. Bind the call with `LET`, and read the type through the name:

```koan
SIG Ordered = #[(VAL compare :Number)]
SIG Collection FOR ALL #[Set] = #[(VAL empty :Set)]
MODULE up = (LET compare = 1)
EXPR #(MAKESET elem :Ordered) -> Collection = #(
  (MODULE built OVER #[elem] = (LET empty = [elem.compare]))
  (built :| Collection)
)
EXPR #(FRESH elem :Ordered) -> Str = #(LET kept :((MAKESET elem).Set) = (MAKESET elem).empty)
```

```text
error: <input>:8:51: this type reads a member of a module built by a call written in place, and a call in a type is never made; bind the call with `LET` to name its type
```

```koan
SIG Ordered = #[(VAL compare :Number)]
SIG Collection FOR ALL #[Set] = #[(VAL empty :Set)]
MODULE up = (LET compare = 1)
EXPR #(MAKESET elem :Ordered) -> Collection = #(
  (MODULE built OVER #[elem] = (LET empty = [elem.compare]))
  (built :| Collection)
)
EXPR #(FRESH elem :Ordered) -> Str = #(
  (LET made = (MAKESET elem))
  (LET kept :(made.Set) = made.empty)
  (PRINT kept)
)
FRESH up
```

```text
Set([1])
```

Through a functor's parameter, a type member is the type the module passed in
gives the signature's head parameter. In `TWICE`, `counter.zero`,
`counter.succ` and `:(counter.Carrier)` all name that one type, so koan knows
before the program runs that `once` is a value `counter.succ` takes. `TWICE`
returns that type, named by a `FOR ALL` name its parameter's signature pins:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]
MODULE ints = ((LET zero = 0) (LET succ = (FN :{x :Number} -> Number = #(x + 1))))
EXPR FOR ALL #[Cr] #(TWICE counter :(Counter WITH {Carrier = Cr})) -> Cr = #(
  (LET once :(counter.Carrier) = (counter.succ {x = counter.zero}))
  (counter.succ {x = once})
)
PRINT (TWICE ints)
PRINT (TWICE (ints :| Counter))
```

```text
2
Carrier(2)
```

Passed a plain module, `counter.Carrier` is the type that module's members
give it, here `Number`; passed an opaque view, it is the view's hidden type. A
module's own type member of the same name does not change this: `words` names
`Str` as its `Carrier`, but its `zero` is a number, so it fits `Counter` with
`Carrier` standing for `Number`, and that is what the parameter reads:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
MODULE words = ((LET Carrier = Str) (LET zero = 0))
EXPR #(CARRIER counter :Counter) -> Type = #(:(counter.Carrier))
PRINT (CARRIER ints)
PRINT (CARRIER (ints :| Counter))
PRINT (CARRIER words)
PRINT words.Carrier
```

```text
Number
Carrier
Number
Str
```

A head can read that type member too: a slot's or the return's type may name a
type member of any value parameter of the same head. So `TWICE` needs no
`FOR ALL` name of its own:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]
MODULE ints = ((LET zero = 0) (LET succ = (FN :{x :Number} -> Number = #(x + 1))))
MODULE words = ((LET zero = "a") (LET succ = (FN :{x :Str} -> Str = #(x))))
EXPR #(TWICE counter :Counter) -> :(counter.Carrier) = #(
  (LET once :(counter.Carrier) = (counter.succ {x = counter.zero}))
  (counter.succ {x = once})
)
LET n :Number = (TWICE ints)
PRINT n
PRINT (TWICE words)
```

```text
2
a
```

At each call, `:(counter.Carrier)` is the type the module passed fits `Counter`
at, so koan knows before the program runs that `TWICE ints` is a `Number`.
Where the parameter's type pins the member, as
`counter :(Counter WITH {Carrier = Number})` does, the read is that pinned
type, and the function is no more generic than any other.

## Signatures over a type: `SIG … FOR ALL` and `WITH`

A signature can leave a type for each module to choose. Write a `FOR ALL` group
after the signature's name, and its members can name each type the group lists —
a **head parameter**:

```koan
SIG Ordered FOR ALL #[Carrier] = #[(VAL compare :Carrier)]
```

A module fits `Ordered` when one type for `Carrier` makes every member fit, and
koan works that type out from what the module defines, as a call works out a
`FOR ALL` name from its arguments: a module whose `compare` is a number fits
`Ordered` with `Carrier` standing for `Number`. A head parameter is one type per
module. A type a member needs anew at each use is written on the member instead,
as [below](#one-definition-at-every-type-for-all) shows.

`WITH` pins a head parameter to a type, producing an **application** of the
signature:

```koan
SIG Ordered FOR ALL #[Carrier] = #[(VAL compare :Carrier)]
LET IntOrdered = :(Ordered WITH {Carrier = Number})
MODULE ints = (LET compare = 5)
LET view = (ints :! IntOrdered)
PRINT view.compare
```

```text
5
```

An application may pin some of a signature's parameters and leave the rest to
the module. A module fitting `Ordered WITH {Carrier = Number}` fits `Ordered`
too, but two different pins of one parameter are unrelated types, even `Number`
and `Number | Str`. Pinning a name that is not one of the signature's head
parameters is an error.

Two applications meet with `&`, and a module fits the meet when it fits both.
A module defining `PUSH` once at `Number` and again at `Str` fits each pinned
`Stack`, their meet, and the bare `Stack`:

```koan
SIG Stack FOR ALL #[Elt] = #[(EXPR #(PUSH _ :Elt) -> :(LIST OF Elt))]
MODULE two = (
  (EXPR #(PUSH x :Number) -> :(LIST OF Number) = #([x]))
  (EXPR #(PUSH x :Str) -> :(LIST OF Str) = #([x]))
)
EXPR #(BOTH m :((Stack WITH {Elt = Number}) & (Stack WITH {Elt = Str}))) -> Str = #("both")
PRINT (BOTH two)
```

```text
both
```

A module defining `PUSH` only at `Number` fits `Stack` and
`Stack WITH {Elt = Number}`, but not `Stack WITH {Elt = Str}`.

## Declaring a type constructor: `NEWTYPE (Type -> Wrap)`

A type that takes a type is a **type constructor**: `NEWTYPE (Type -> Wrapper)`
declares one named `Wrapper`. It reads like the application `:(Number -> Wrapper)` with the
concrete type replaced by the placeholder `Type`.

Once declared, `Wrapper` wraps a value of any type, and the result carries the
*applied* type `:(<value's type> -> Wrapper)` — so you can dispatch on what's inside
the box:

```koan
NEWTYPE (Type -> Boxed)
EXPR #(OPEN b :(Number -> Boxed)) -> Str = #("a boxed number")
EXPR #(OPEN b :(Str -> Boxed)) -> Str = #("a boxed string")
PRINT (OPEN (Boxed (7)))
PRINT (OPEN (Boxed ("hi")))
```

```text
a boxed number
a boxed string
```

`Boxed (7)` builds a value whose type is `:(Number -> Boxed)`, and `Boxed ("hi")`
one of type `:(Str -> Boxed)`, so the two `OPEN` overloads dispatch on the boxed
type exactly as ordinary overloads dispatch on a plain argument type.

## More than one parameter: `:(Ctor {Name = Type, …})`

A constructor can take several parameters — list them all before the `->`. Applying
one binds each parameter by name, in a brace literal:

```koan
NEWTYPE (Key Val -> Pair)
LET NumToStr = :(Pair {Key = Number, Val = Str})
PRINT NumToStr
```

```text
:(Pair {Key = Number, Val = Str})
```

The names are what matter, not the order — writing `{Val = Str, Key = Number}` gives
the same type. Supplying a key the constructor doesn't declare, or leaving one out,
is an error that names the offending keys. The built-in `Result` is applied the same
way: `:(Result {Ok = Number, Error = Str})`.

`:(Number -> Boxed)` is shorthand for the one-parameter case — it fills the
constructor's only parameter, so it means exactly `:(Boxed {Type = Number})`. A
constructor with two or more parameters has to use the brace form, and it can only be
used in *type* position: `Boxed (7)` wraps one value and infers one type argument, so
there is nothing for a second parameter to be inferred from.

A bare `->` in a type is always this application: a function type starts with `FN`,
as in `:(FN :{x :Number} -> Str)`. An argument that is itself a function or map type
goes in parentheses of its own — `:((MAP Str -> Number) -> Boxed)`.

## Unions over type parameters: `UNION (Elem -> Option)`

A union can take type parameters too. List them before the `->`, as for
`NEWTYPE`, and name them in the variants' payload types:

```koan
UNION (Elem -> Option) = #{Some: Elem, None: Null}
UNION (Elem -> Tree) = #{Leaf: Null, Node: :{value :Elem, left :(Elem -> Tree), right :(Elem -> Tree)}}
```

Each variant is a type constructor over *all* of the union's parameters, and a
payload may apply the union itself, as `Tree`'s `Node` does. Applying the union
applies every variant at once: `:(Number -> Option)` admits a `Some` holding a
number and a `None`, and `:(Result {Ok = Number, Error = Str})` either variant of
the built-in `Result`, which is declared this way:
`UNION (Ok Error -> Result) = #{Ok: Ok, Error: Error}`.

A value built through a variant infers each parameter from its payload, and a
parameter the payload says nothing about is `Never`. `Option.Some 1` has type
`:(Option.Some {Elem = Number})`, and `Option.None null` has type
`:(Option.None {Elem = Never})`. An applied constructor accepts anything built at
narrower arguments, so that `None` fits `:(Number -> Option)` and
`:(Str -> Option)` alike, and every one of these values fits the bare `Option`.
A payload that can't be read as the variant's type — a `Tree.Node` whose record
value has no `left` field, or whose `value` is a number while its `left` holds
strings — is an error naming the variant and the payload's type.

A [`MATCH … UNDER`](06-pattern-matching.md) may name the union alone, with
nothing applied. Each arm's `it` is then read off the type of the value you
match: `o` is a `Some` holding a number, so the `Some` arm's `it` is a
`Number`:

```koan
UNION (Elem -> Option) = #{Some: Elem, None: Null}
LET o = (Option.Some 2)
PRINT (MATCH o UNDER Option WITH #{
  Some: (it + 1)
  None: (0)
})
```

```text
3
```

Where the value's type says nothing of its payload — a parameter declared at
the bare `:Option`, say — `it` is read at the parameter's bound, `Any`, and so
is held but never read: `Some: (it + 1)` there is refused when the program
loads. Write the clause as an application, `UNDER (Number -> Option)`, and
`it` is read at that application's payload.

Two things a parameterized union can't do: bound a parameter with `UNDER`, and
use a parameter inside a function type's parameter list — a variant
`Take: :(FN :{x :Elem} -> Null)` is an error, while a function *returning* an
`Elem` is fine.

## One definition at every type: `FOR ALL`

The `OPEN` overloads above name one boxed type each. When an operation works the
same way at *every* type, write it once and quantify over the type instead. A
`FOR ALL #[<names>]` group — a list of quoted names — sits between `EXPR` and the
head, and the names it lists can be used by the slots and the return:

```koan
NEWTYPE (Type -> Boxed)
EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :(Elt -> Boxed) = #(Boxed (x))
PRINT (BOX 7)
PRINT (BOX "hi")
```

```text
:(Boxed {Type = Number})(7)
:(Boxed {Type = Str})(hi)
```

One definition answered both calls. Each call works out what `Elt` stands for from
the type of the argument you passed — `BOX 7` reads `Elt = Number` and returns a
`:(Number -> Boxed)`, `BOX "hi"` reads `Elt = Str`. Nothing is written at the call
site to say so, and the body can use `Elt` as an ordinary type name. A name your
arguments never mention has nothing to be worked out from, so it stands for its
[bound](#bounding-a-type-parameter) — `Any`, unless you give it another.

An argument built through a union's variant reads as that variant, however you
spell its head: with the `Maybe` of [Tagged unions](05-tagged-unions.md),
`BOX (Maybe.Some 3)` reads `Elt = Some`. To read it as the union, say so:
`BOX ((Maybe.Some 3) :! Maybe)` reads `Elt = Maybe`.

Two arguments at one type parameter need not share a type: `Elt` becomes the
smallest type holding both. A head's slots are read in **priority classes**,
though — one class per slot, in written order, unless a declaration such as
`EXPR #(BOTH 1 AND 1)` ranks them — and the first class that mentions `Elt`
fixes it for the later ones. So a head in written order asks for one type
across its slots, and ranking the slots alike lets them differ:

```koan
EXPR #(BOTH 1 AND 1)
EXPR FOR ALL #[Elt] #(BOTH x :Elt AND y :Elt) -> Str = #(PRINT Elt)
BOTH 1 AND "x"
BOTH 1 AND 2
```

```text
:(Number | Str)
Number
```

Without the first line, `BOTH 1 AND "x"` is refused: `1` fixes `Elt` to
`Number`, and `"x"` does not lie under it.

A quantified `FN` works the same way, called by name. Bound with a plain `LET`,
here in a module, each call works out `Elt` afresh:

```koan
MODULE lib = (
  LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))
  PRINT (pick {x = 1})
  PRINT (pick {x = "s"})
)
```

```text
1
s
```

Anywhere but the head of a call, a quantified function is used at **one** type,
the type it is wanted at there: a `LET`'s stated type, a `:!`, a slot's type, a
function's declared return, or the element type of a list that is itself
wanted at a type. Koan works out `Elt` from that type when the program loads,
and what you get is an ordinary function at that type, which you can store,
pass and return like any other:

```koan
EXPR #(TWICE f :(FN :{x :Number} -> Number) AT y :Number) -> Number = #(f {x = (f {x = y})})
MODULE lib = (
  LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))
  LET inc :(FN :{x :Number} -> Number) = pick
  LET keep = ([pick] :! :(LIST OF (FN :{x :Str} -> Str)))
  PRINT inc
  PRINT keep
  PRINT (TWICE pick AT 3)
)
```

```text
:(FN :{x :Number} -> Number)
[:(FN :{x :Str} -> Str)]
3
```

Where nothing says which type is wanted, as in `LET keep = [pick]`, the program
is refused before it runs, naming the type parameter left open:

```text
error: <input>:3:14: nothing fixes `Elt` here: a quantified function is read only at the head of a call, held by a `LET` whose value its body does not return, or where the type it is wanted at solves its group
```

A plain `LET pick = (FN FOR ALL …)` keeps the function generic in any body,
and each call by name works out `Elt` afresh. A `LET` whose value its body
returns — a function's last statement, a `MATCH` arm's, a quote's — is used
at the type the body returns, as is one with a stated type,
`LET inc :(FN :{x :Number} -> Number) = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))`.
A quantified
type such as `:(FN FOR ALL #[Elt] :{x :Elt} -> Elt)` is written only as a
signature member's type, below; a slot that wants a function usable at several
types takes a module instead.

A signature can declare a quantified member the same way, and a module satisfies it
with a single implementation:

```koan
SIG Boxes = #[(EXPR FOR ALL #[Elt] #(BOX _ :Elt) -> :(LIST OF Elt))]
MODULE boxing = (EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :(LIST OF Elt) = #([x]))
LET boxes = (boxing :| Boxes)
PRINT (USING boxes SCOPE (BOX 7))
PRINT (USING boxes SCOPE (BOX "hi"))
```

```text
[7]
[hi]
```

The module ascribes **once**, not once per element type, and each use inside the
block works out `Elt` afresh. A module offering only
`(EXPR #(BOX x :Number) -> :(LIST OF Number) = #([x]))` does not fit `Boxes`: one
implementation has to hold at every `Elt`. A `VAL` member may be quantified too,
`(VAL identity :(FN FOR ALL #[Item] :{x :Item} -> Item))`, and a block opening a
module through that signature calls `identity` by name.

Note that `_` in the signature's head. A declaration has no body, so it has no use
for a parameter name — write `_` and give the slot its type. A definition names its
parameters because its body reads them, and two definitions that differ only in what
they call their parameters satisfy the same declaration.

A quantifier is not the same thing as a `:Type` parameter. `EXPR #(MAKESET Elt :Type) …`
takes the type as an *argument*, written at the call (`MAKESET Number`).
`EXPR FOR ALL #[Elt] …` takes no such argument: the type is worked out from what the
other arguments carry.

## Bounding a type parameter

A `FOR ALL` name in a list stands for any type at all — an ordinary value's, a
type's, or code's. To keep a parameter to one part of that, give it a **bound**:
write the group as a dict of quotes, each name to the type it lies under:

```koan
EXPR FOR ALL #{Elt: Value} #(KEEP x :Elt) -> Elt = #(x)
LET pick = (FN FOR ALL #{Elt: Number, Key: Any} :{x :Elt y :Key} -> Elt = #(x))
```

`KEEP` takes any ordinary value — a number, a string, a list, a module — but not a
quote: `#(1)` is code, and code does not lie under `Value`. `pick` works out `Elt`
from `x` as before, and a call whose `x` is not a number, such as
`pick {x = "a", y = 1}`, is refused just as a call that leaves `Elt` with no
answer is. `Key` is bounded by `Any`, so it takes anything — every name in a
dict has a bound, and `Any` is what a name in a list is bounded by.

A bound is one type, written as a type name or sigiled, so a union is
`#{Elt: :(Number | Str)}`. It may not name another type parameter, and it may
not be `Never`, which no value could ever satisfy.

A signature's head parameter takes a bound the same way:

```koan
SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]
MODULE ints = (
  (LET Carrier = Number)
  (LET zero = 0)
)
LET counter = (ints :| Counter)
```

A module fits `Counter` only when its `Carrier` works out to a type under
`Number`, so one whose `zero` is a string is refused:

```koan
SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]
MODULE words = (LET zero = "none")
LET counter = (words :| Counter)
```

```text
error: <input>:3:15: this value is SIG (zero: Str), which can never satisfy its ascription SIG FOR ALL #{Carrier: Number} (zero: Carrier)
```

A `WITH` pin must lie under the bound too, since no module could fit
`Counter` pinned anywhere else:

```koan
SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]
LET Words = (Counter WITH {Carrier = Str})
```

```text
error: <input>:2:13: Carrier is pinned at Str, outside its bound Number, so no module fits
```

An opaque view shows the bound, since anyone can read it in the signature. Code
using `counter` may treat `counter.zero` as a number, so this prints `1`:

```koan
SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]
MODULE ints = (
  (LET Carrier = Number)
  (LET zero = 0)
)
LET counter = (ints :| Counter)
PRINT (counter.zero + 1)
```

The view still hides *which* type under `Number` its `Carrier` is. A slot
declared at `Carrier` takes the view's own values and no other number:

```koan
SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]
MODULE ints = (
  (LET zero = 0)
  (LET succ = (FN :{x :Number} -> Number = #(x + 1)))
)
LET counter = (ints :| Counter)
PRINT (counter.succ {x = 5})
```

```text
error: <input>:7:7: this argument is :{x :Number}, which can never satisfy the parameters :{x :Carrier} of :(FN :{x :Carrier} -> Carrier)
```

To keep it a secret that the carrier is a number at all, leave the bound off. A
`NEWTYPE` constructor's parameters take no bound.

A bound also lets a head read a piece of whatever type its `FOR ALL` name
stands for. Under `Elt: :{size :Number}`, every `Elt` has a `size` field, so
`:(Elt.size)` names that field's type at each call:

```koan
EXPR FOR ALL #{Elt: :{size :Number}} #(SIZE n :(Elt.size) OF x :Elt) -> :(Elt.size) = #(n)
PRINT (SIZE 5 OF {size = 1, width = 2})
```

```text
5
```

The slot reading the piece may come before the slot it reads, as `n` does here,
and a call whose `n` does not fit `x`'s `size` is refused. A head reads only a
piece the bound guarantees. A parameter declared at a `FOR ALL` name bounded by
a signature reads a type member the same way: under `#{Outer: Counter}`, a
parameter `m :Outer` gives `-> :(m.Carrier)`, the `Carrier` the module passed
fits `Counter` at.

## Both at once: `&`

`A | B` admits a value of *either* type; `A & B` admits only a value of *both*,
and a longer run chains as `|` does:

```koan
LET Text = :((Number | Str) & (Str | Bool))
LET Named = :(:{x :Number} & :{y :Str})
```

`Text` is `Str`, the one type the two unions share, and `Named` is the record type
`:{x :Number y :Str}`, which has both fields. Two types with nothing in common meet
at `Never`. Koan has no operator precedence, so `|` and `&` mix only through
parentheses: `Number | Str & Bool` is an error, and `:((Number | Str) & Bool)` says
which one you mean.

A meet must know both of its sides when the program loads, so neither may name a
`FOR ALL` variable or a signature's head parameter: in
`EXPR FOR ALL #[Elt] #(PICK x :(Elt & Number)) -> Elt`, each call picks its own
`Elt`, and the program is refused at the `&`. Bound the variable instead, with
`FOR ALL #{Elt: Number}`.

Signatures are the exception: a meet of signatures is a module that fits each
of them, so either side may pin a head parameter at a `FOR ALL` variable. A
type member read through such a meet is the one type the module fits every
part at:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Tally FOR ALL #[Carrier] = #[(VAL count :Carrier)]
MODULE odd = ((LET zero = 0) (LET count = "c"))
LET both :(Counter & Tally) = odd
PRINT :(both.Carrier)
```

```text
:(Number | Str)
```

Where one part pins the member and another leaves it open, a module can fit
both parts with no one type for it, as `odd` fits
`(Counter WITH {Carrier = Number}) & Tally`. So a function body may not read
the member through that meet:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Tally FOR ALL #[Carrier] = #[(VAL count :Carrier)]
EXPR #(KEEP m :((Counter WITH {Carrier = Number}) & Tally)) -> Number = #(
  LET z :(m.Carrier) = m.zero
  1
)
```

```text
error: <input>:4:9: a module fitting (SIG FOR ALL #{Carrier: Any} (zero: Carrier) WITH {Carrier = Number}) & SIG FOR ALL #{Carrier: Any} (count: Carrier) may give its member Carrier no one type; pin Carrier at one `FOR ALL` name in every part, or read it in the head
```

Reading it in the head instead, `-> m.Carrier`, pins every part at that one
type, so a module that has none, such as `odd`, is no match for `KEEP`.

---

That completes the tour of the language as it stands. For the shape of what's
not built yet — loops and user-declared traits — see the project's roadmap.
Back to the [README](README.md) for the full chapter list.
