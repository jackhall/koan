# Quantified types

Where a `FOR ALL` may be written, why it may be written nowhere else, and what
a program writes instead. Koan's polymorphism is on declarations: a quantified
function is called, and each call solves its group, or it is instantiated where
the type it is wanted at solves its group once. Anything that needs a
polymorphic function *as a value* — a higher-ranked slot, a polymorphic payload
— takes a module typed by a signature ([modules](modules.md)).

The rule exists because a parametric type is contagious. A quantified type let
into a concrete one weakens every type built over it
([the laws](../lattice/src/types/laws.md#a-values-type-is-concrete)), so the
design keeps one out of every type a value carries and gives it exactly one
sealed home.

## A `FOR ALL` lives on a declaration

Three declarations write one: a callable (`FN FOR ALL`, `EXPR FOR ALL`), a
signature's head (`SIG Stack FOR ALL #{Elt: Any}`), and a signature's member.
Everything else is refused. A callable is quantified where its type is a
scheme, and the load decides every refusal about where one is read from
that type ([static types](../src/dispatch/README.md#static-types)). The
binder's kind decides which names of a quantified callable are **call-only**,
read only at the head of a call: a name a keyworded expression shape binds,
`LET pick = FN EXPR FOR ALL …`, and a quantified member's name a
`USING … SCOPE` body surfaces. A name a plain `LET` binds to a quantified `FN`
is an instance site wherever it is read as a value
([below](#where-a-quantified-function-is-instantiated)).

A callable's head may also read its own parameters' types, `elem.Carrier` or
`:(TYPE OF elem)`
([a head reading its parameters](../src/elaborate/README.md#a-head-reading-its-parameters)).
Whether a read quantifies the head follows the parameter's declared type, here
under `SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]`:

- `elem.Carrier` over `elem :Counter`, which leaves `Carrier` unpinned, is a
  **hidden variable** of the head's group, which every call solves from the
  argument, and so is `TYPE OF elem` over an `elem` whose declared type is
  closed, bounded by that type. Either quantifies the head.
- `elem.Carrier` over a declared type that pins `Carrier`,
  `elem :(Counter WITH {Carrier = Number})`, is the pin, and over one that
  declares `Carrier` a manifest member it is that member's type. Neither
  quantifies the head.
- `elem.Carrier` over a meet of signature types is the type the parts fixing
  `Carrier` agree on, and otherwise a hidden variable; either pins every part
  leaving `Carrier` open, so only the hidden variable quantifies the head.
- `m.Carrier` over `m :Outer`, where `Outer` is the head's own `FOR ALL` name,
  is read through `Outer`'s bound as above, and is a piece variable where
  the bound leaves `Carrier` unpinned: the `Carrier` each call's `Outer` fits
  the bound at ([below](#what-a-body-may-ask-of-a-for-all-name)). The head's
  `FOR ALL` already quantifies it.
- `elem.Carrier` over `elem :Outer` in a head nested in a body, where `Outer`
  is the enclosing callable's `FOR ALL` name, is a
  [derived name](../src/build/README.md#derived-names) each binding of `Outer`
  answers ([paths](modules.md#carriers-and-paths)), and does not quantify the
  nested head.
- `TYPE OF elem` over a declared type that is not closed — one holding a
  `FOR ALL` name, the head's or an encloser's, or reading another parameter —
  is that declared type, and adds no variable.

A head with a hidden or piece variable is quantified under every rule below,
so a `FN` reading its parameters through one is a quantified function, and a
function type with one inside another type is refused as `Quantified`. A head
that writes no `FOR ALL` and whose reads add no variable is not quantified,
and its function is held like any other. This loads and prints `0`:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
LET NumCounter = (Counter WITH {Carrier = Number})
MODULE ints = ((LET zero = 0))
LET fixed = FN EXPR #(FIXED elem :NumCounter) -> elem.Carrier = #(elem.zero)
LET held = [fixed]
PRINT (FIXED ints)
```

Over `elem :Counter` the head is quantified, `fixed` is call-only, and
`[fixed]` refuses the load as `QuantifiedRead`.

A head's read of its own `:Type` parameter is a variable of its group too,
of the parameter's own name, and the parameter's slot **binds** it: a call
solves it to the type that slot's argument names. A callable generic over its result
takes the type as a `:Type` parameter and returns it:

```koan
EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(
  EVAL body -> Ty
  EVAL body -> Ty
)
LET n :Number = (TWICE #(1 + 2) AS Number)
PRINT n
```

`LET n :Number` is settled at load, and `TWICE #(1 + 2) AS Str` faults at its
`EVAL`. A call by name, `twice {body = #(1 + 2), Ty = Number}` under
`LET twice = FN EXPR #(TWICE …) -> Ty = …`, and a call through a signature
that declares `TWICE` are typed alike, since the scheme records, as part of
its identity, the slot binding each such variable
([the node vocabulary](../lattice/src/types/vocabulary.md#the-node-vocabulary)).

No wanted type fixes the type an argument names, so such a callable is never
an instance site. Read anywhere but the head of a call it refuses the load,
as `QuantifiedRead` by a call-only name and as `BindingRead` otherwise, and a
program passes it in a `FN` that writes the type,

```koan
LET t = (FN :{body :Expression} -> Number = #(TWICE body AS Number))
```

or in a module typed by a signature that declares it. Its type argument is
written as a type, a type name or a sigiled type, as an `EVAL`'s declared
result is, and anything else refuses as `ComputedType`, so no call's type
waits on a type value the run computes. A computed type reaches `TWICE`
through a `:Type` parameter of a callable whose return does not read it,
here with a `SHOW` over `Number` and one over `Str`:

```koan
EXPR #(TOLD body :Expression AS Res :Type) -> Str = #(
  LET r :Res = (TWICE body AS Res)
  SHOW r
)
```

A `FOR ALL` name only the return reads is not this spelling: no argument
contributes to it, so a call binds it to its bound
([solving](../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind)).

| Refusal | What it refuses | Owner |
|---|---|---|
| `QuantifiedRead` | a call-only name read anywhere but the head of a call, a `$` read in a quote's code included, as the program's error rather than the quote's; a quantified function spliced, `$..pick`, or offered by an `EVAL` to its code | [dispatch](../src/dispatch/README.md#static-types) |
| `QuantifiedValue` | a body whose last statement binds a quantified function by a keyworded expression shape, which would be the body's value | [dispatch](../src/dispatch/README.md#static-types) |
| `BindingRead` | a callable whose group holds a variable a slot binds, as `TWICE`'s `AS` slot binds `Ty`, or a piece variable, read anywhere but the head of a call other than by a call-only name: a `FN` literal, a plain `LET`'s name, a member read `m.twice` | [dispatch](../src/dispatch/README.md#static-types) |
| `FellowInstance` | a quantified function read as a value by a binding in its own cycle ([below](#limits)) | [dispatch](../src/dispatch/README.md#static-types) |
| `ComputedType` | the argument of a slot binding a variable, written as anything but a type name or a sigiled type | [dispatch](../src/dispatch/README.md#static-types) |
| `Quantified` | a type expression `:(FN FOR ALL …)` or `:(EXPR FOR ALL …)` anywhere but as the whole type of a signature's `VAL` member or a signature's keyworded head, one nested inside an admitted one included | [elaborator](../src/elaborate/README.md#what-a-type-expression-is) |
| `MeetOverVariable` | `&` with an operand naming a `FOR ALL` variable or a head parameter, and one that is no signature type | [elaborator](../src/elaborate/README.md#what-a-type-expression-is) |
| `Bound` | a bound that names a type variable, or is `Never` | [elaborator](../src/elaborate/README.md#what-a-type-expression-is) |

So a quantified function's type enters no other type. A binder keeps the
scheme — a plain `LET pick = (FN FOR ALL …)` in any body, a name a keyworded
expression shape binds, or a quantified member's name `USING … SCOPE`
surfaces — and anywhere else a quantified function is made concrete
([below](#where-a-quantified-function-is-instantiated)), or refused.

In Rust the same rule is the handle types
([typed handles](../lattice/src/types/identity.md#typed-handles)). A quantified
callable's type is a `Scheme`, which is no child handle: no door that builds a
list, union, record or function type takes one. `Value::ktype` answers a
`DeclaredType`, a scheme for a quantified callable and a `KType` for every
other value, and every reader but a call's head takes `Value::concrete_ktype`.

## What a body may ask of a `FOR ALL` name

A body knows of its `FOR ALL` name what the bound declares, and nothing more.
The load judges the body once, where it is written, and holds it to that: it
loads where it would run at every type the bound allows, and is refused
otherwise, called or not.

A spelling over the name — a projection off it, an application with it as
head, a `MATCH … UNDER` clause naming it — loads only where the bound
guarantees it at every binding. A binding then writes a type in. It never
decides whether a spelling is a type, so no call is refused for a spelling
inside a body its caller did not write.

| Spelling in a body | `Elt`'s bound | The load |
|---|---|---|
| `Elt.size` | a record type declaring `size` | reads the [projection](../lattice/src/types/vocabulary.md#the-node-vocabulary) `(FIELD size OF Elt)`: each binding's `size`, and the union of the members' where a binding is a union |
| `Elt.size` | any other | refuses: the bound declares no `size` |
| `Elt.None` | any | refuses; under `Elt: Maybe` the variant is spelled `Maybe.None` |
| `MATCH x UNDER Elt` | any | refuses; under `Elt: Maybe` the clause is spelled `UNDER Maybe` |
| `Number -> Elt`, `Elt {…}`, `Elt WITH {…}`, `Elt NEEDING #[…]`, `UNBUILT Elt` | any | refuses |

A variant read and an `UNDER` clause have no reading that holds at every
binding. A binding under `Maybe` may be the lone variant `Some`, which has no
`None` and is no union, and a variant does not know its union
([a union's variants](../src/elaborate/README.md#a-unions-variants)). The
bound's own spelling says the same thing at every binding. No bound licenses a
head, since the type a value carries is always applied.

A projection is the one spelling that keeps a record value whole and names a
field's type:

```koan
EXPR FOR ALL #{Elt: :{size :Any}} #(RESIZER x :Elt) -> :(FN :{n :(Elt.size)} -> Elt) = #(
  (FN :{n :(Elt.size)} -> Elt = #(x)))
LET grow = (RESIZER {size = 5, width = 2})
PRINT (grow {n = 6})
```

```text
{size = 5, width = 2}
```

Quantifying the field instead, `x :{size :Size}`, re-stamps the argument at
`:{size :Size}`, and no bound may name `Size`.

The value side agrees. `x.size` over `x :Elt` is typed by the same projection,
so `LET n :(Elt.size) = (x.size)` holds at load, and a read of a field the
bound does not declare is refused at load
([static types](../src/dispatch/README.md#static-types)). A newtype bound
declares its record's fields to a value read, since every binding carries the
newtype: under `Elt: Box`, with `NEWTYPE Box = :{c :Number}`, `x.c` loads. The
type spelling `Elt.c` is still refused, as the table above refuses a projection
under any bound but a record type; since a newtype bound's one binding is the
newtype itself, a head spells the field's type `:(Box.c)`. A body that reads a
field only where the value has one tests the value:

```koan
EXPR FOR ALL #[Elt] #(SIZEOR x :Elt) -> Number = #(
  MATCH x WITH #{:(:{size :Number}): (it.size), _: (0)})
PRINT (SIZEOR {size = 5, width = 2})
PRINT (SIZEOR 7)
```

```text
5
0
```

A head asks the same of its own `FOR ALL` name, and reads a **piece
variable**: a variable of the head's group that each call pins to a piece of
the name's solution. `-> :(Elt.size)` under `Elt: :{size :Number}` is the
field's type, which the body reads as the projection `(FIELD size OF Elt)`.
`-> m.Carrier` over `m :Outer`, under an `Outer: Counter` that leaves
`Carrier` unpinned, is the `Carrier` the solution fits `Counter` at, which the
body reads as a [derived name](../src/build/README.md#derived-names) each
binding of `Outer` answers. This loads and prints `0`, the load pinning the
piece from the exact type of `ints`:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0))
EXPR FOR ALL #{Outer: Counter} #(WRAP m :Outer) -> m.Carrier = #(m.zero)
LET n :Number = (WRAP ints)
PRINT n
```

No priority class solves a piece
([priority classes](../lattice/src/types/solving.md#priority-classes)). A call
pins it when the class that fixes its base fixes the base, and admits every
slot typed at it once it is pinned, so a slot typed at the piece alone may be
written before the slot typed at the name, and a call admits exactly as it
does with the name's slot written first:

```koan
EXPR FOR ALL #{Elt: :{size :Number}} #(SIZE n :(Elt.size) OF x :Elt) -> Number = #(n)
PRINT (SIZE 5 OF {size = 1, width = 2})
```

```text
5
```

An argument that does not fit the pinned piece is a non-match, which falls
through to the next overload. *Fits* between two expression shapes and the
overload ranking read a piece as the solve does, so a signature's head
promises only the calls its overload admits. *Fits* between two function types
reads one as a call by name does, so a module's generic member fits a
signature's member only where the piece it returns is what the signature
promises. This refuses the load at the ascription, since `wrap` would return
`"s"` where `Wraps` promises a `Number`:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Wraps = #[(VAL wrap :(FN FOR ALL #{Outer: Counter} :{m :Outer} -> Number))]
MODULE strs = ((LET zero = "s"))
MODULE w = (
  LET wrap = (FN FOR ALL #{Outer: Counter} :{m :Outer} -> m.Carrier = #(m.zero))
)
LET v = (w :| Wraps)
PRINT (v.wrap {m = strs})
```

Under `LET StrCounter = (Counter WITH {Carrier = Str})` and
`SIG Wraps = #[(VAL wrap :(FN :{m :StrCounter} -> Str))]` the same `w` fits,
the piece pinned at `Str`, and the program prints `s`.

A head reads one step off its own
name: a piece of a piece, `-> :(Elt.inner.size)`, is refused as unsupported.

A name with no declared bound licenses nothing: a `:Type` parameter, a name
`USING … SCOPE` surfaces that its module's signature leaves abstract, a
quote's hole or `$` name, and a path over a head parameter its signature
leaves unpinned. A surfaced name its module's static signature declares
exactly — a manifest member, or a head parameter the signature's application
pins — is that closed type. A type declared in a body over a `FOR ALL` name,
`UNION Chain = #{Link: :{v :Elt}, …}`, is no run-bound name: its declaration
licenses what it shows, each spelling checked at load against it.

A check over the name is held to the bound as a spelling is: a declared
return, an annotation, an ascription, an argument, a read. Under
`#{Elt: :{size :Any}}` this is refused, and the refusal asks for the bound
`:{size :Number}`, under which it loads:

```koan
EXPR FOR ALL #{Elt: :{size :Any}} #(GROW x :Elt) -> Elt = #(
  LET n :Number = (x.size)
  x)
```

| Body | The load |
|---|---|
| `EXPR FOR ALL #[Elt] #(BAD x :Elt) -> Number = #(x)` | refuses: `Elt` may be more than `Number` |
| `EXPR FOR ALL #{Elt: :{size :Number}} #(FRESH x :Elt) -> Elt = #({size = 1})` | refuses: a bound caps a name from above, so nothing says a value built here lies under `Elt` |
| `EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])` | loads: `[x]` is at most `LIST OF Elt`, whatever `Elt` is |

A keyworded use over the name needs one candidate that takes everything the
bound allows. A union bound allows the union itself, so `SHOW x` at a `SHOW`
over `Number` and one over `Str` is refused under `#{Elt: :(Number | Str)}`, as
it is under `#[Elt]`, and loads under `#{Elt: Number}`. A body that wants to
handle each member tests the value, as `SIZEOR` does above.

Applying a value typed by the name, `(x 0)` or `x {a = 1}`, needs a bound that
is a list, a dict or a function type, or a union whose every member takes the
argument.

Every unknown type has two bounds, and a check reads both. What `x :Elt`
carries is a name of its own, at most `Elt`, and narrows as `Elt` is bound;
where one `FOR ALL` name lies under another, its bound names the other
([bounds](binding-graph.md#every-name-has-two-bounds)).

**A module's carrier is held to the same rule.** A parameter `m :Counter` whose
signature leaves `Carrier` open says nothing of `Carrier` but its bound. Under

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
```

`USE` is refused where it is written. It loads where the parameter pins the
carrier, `m :(Counter WITH {Carrier = Number})`, where it names it under a
bound, `FOR ALL #{Cr: Number}` over `m :(Counter WITH {Carrier = Cr})`, and
where `Counter` itself declares `#{Carrier: Number}`, which an opaque view
passed to it shows as well
([carriers](modules.md#carriers-and-paths)). A body that uses the
carrier only as itself needs none of these:
`EXPR #(SAME m :Counter) -> Counter = #(m)` loads as written.

**A `:Type` parameter has no bound.** A check or a keyworded use over `Ty` is
judged where a call gives `Ty` its type, and refused there where it does not
hold. The type is
followed to the call as a module is
([how far a value is followed](modules.md#how-far-a-value-is-followed)), and a call whose type the
load cannot tell is refused.

## A `FOR ALL` name bound to an erasing type

An expression whose static type is exactly an erasing type, one `Value` lies
under, is **opaque**: `box.p` over `box :{p :Any}` is one, a read of a field
declared at `Any` ([static types](../src/dispatch/README.md#static-types)).
The load holds it at that type whatever it carries, so as an argument it
contributes that type, exact. A `FOR ALL` name it solves is bound to the
erased type, at load and at run alike, never to the type the value carries.
Under

```koan
EXPR FOR ALL #[Elt] #(SIZEOR x :Elt) -> Number = #(
  MATCH x WITH #{Number: (it), _: (0)}
)
EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> Elt = #(x)
EXPR #(RELAY box :{p :Any}) -> Number = #(SIZEOR box.p)
```

`KEEP box.p` binds `Elt` to `Any` whether `box.p` holds a `Number` or a `Str`,
so one instance of `KEEP` serves both.

A slot declared at a name bound so is opaque in the callee's instance, and the
instance refuses what an opaque value is refused, located in the body with the
call beneath it. `RELAY` is refused at load in `SIZEOR`'s body: under
`Elt := Any`, a guard would read what `box` chose to hide. A name with a bound
takes no opaque value at all, since `Any` lies outside the bound.

A slot or a return spelled at a `FOR ALL` name holds an opaque value only
where the call's binding makes the name erasing. Where an earlier class
solves the name to a type that is not erasing, the slot reads the value, so
this is refused at load, naming `box.p`:

```koan
EXPR FOR ALL #[Elt] #(INTO xs :(LIST OF Elt) PUT x :Elt) -> :(LIST OF Elt) = #(xs)
EXPR #(RELAY box :{p :Any}) -> :(LIST OF Number) = #(INTO [1, 2] PUT box.p)
```

A return whose name a binding narrows reads its value too. Under

```koan
EXPR FOR ALL #[Elt] #(STASH box :{p :Any} BESIDE x :Elt) -> Elt = #(box.p)
```

`STASH {p = 1} BESIDE 2` binds `Elt` to `Number`, and is refused at load at
`box.p`, with the call beneath it.

## Where a scheme is held

- **A callable's own type**: a function value's memo, and a registered shape.
  A call's head reads it, and the call solves its group; an instance site reads
  it, and the load solves its group.
- **A signature member**: a keyworded head with a `FOR ALL` of its own, or a
  `VAL` member whose whole type is a quantified function type.
- **Lists the interpreter holds and no name reaches**: a registration bucket,
  and the candidates a `USING` hole or an `EVAL` offer gathers at one key. A
  candidate list is laid down typed `List<Any>` without reading its functions'
  types ([values](../src/values/README.md#the-type-memo-and-satisfies)), and
  the load reads it as unknown. A container a program can read holds concrete
  types only.

## Where a quantified function is instantiated

An **instance site** is a quantified function — a name a plain `LET` binds
to one, a module's quantified member read through the module, `m.pick`, or a
`FN FOR ALL` literal — written anywhere but the head of a call or a plain
`LET`'s right-hand side. Its group is solved there from the type it is **wanted**
at, and the value read there is the **instance**: a function stamped with the
concrete type its group was solved at, which is stored, passed, returned and
dispatched on like any unquantified function. A type is wanted at:

- an annotated binding's right-hand side, `LET inc :(FN :{x :Number} -> Number) = pick`;
- an ascription's operand, `pick :! :(FN :{x :Str} -> Str)`;
- a callable body's last statement, at the body's declared return;
- a call by name's argument, at the callee's parameters;
- a keyworded argument, at the slot of each candidate the use keeps;
- a list, dict or record literal's parts, at that container's own type.

A plain `LET` holds a generic value, in any body: `LET pick = (FN FOR ALL …)`
binds the scheme, and each call of `pick` by name solves its group at the
call. A `LET` whose value its body returns — a callable body's, an arm's or a
quote's last statement — is an instance site wanted at the body's declared
return, and an annotated `LET` one wanted at its annotation, so
`LET inc :(FN :{x :Number} -> Number) = (FN FOR ALL …)` binds the instance.

A `$pick` in a quote's code reads `pick` where the quote is written. Where a
plain `LET` binds `pick`, the read is an instance site inside the code, wanted
where the code wants it. This prints `[:(FN :{x :Number} -> Number)]`:

```koan
LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))
LET q = #(
  LET keep :(LIST OF (FN :{x :Number} -> Number)) = [$pick]
  keep
)
PRINT (EVAL q -> :(LIST OF (FN :{x :Number} -> Number)))
```

A `$` read of a call-only name refuses the load, as the program's error
rather than the quote's. A splice, `$..pick`, and an `EVAL`'s offer of `pick`
to its code each pass the function's own value, where no type is wanted, so
either refuses the load as `QuantifiedRead`, whatever binds `pick`.

A member read `m.pick` is an instance site where the load sees that the
member is quantified: its operand is a name, or a chain of member reads rooted
at one, whose static type is a signature declaring the member with a scheme.
A scheme naming a head parameter that signature leaves unpinned reads that
parameter as the [path](modules.md#carriers-and-paths) through the operand,
`m.Carrier`, and is instantiated there like any other: with `m :Mapper`
declaring `VAL apply :(FN FOR ALL #[Elt] :{x :Carrier, y :Elt} -> Elt)`,
`LET go :(FN :{x :(m.Carrier), y :Number} -> Number) = m.apply` loads. Only a
read whose path the load cannot name — one reaching across a quote's code — is
refused anywhere but a call's head, where the entry of the `EVAL` running the
code solves the call. A member the
module's bounds do not declare is refused as any such read is.

Call-only is a fact about how a name resolves, so a member read instantiates
a function a keyworded expression shape binds like any other. This prints
`3`, while a read of the name `pick` anywhere but a call's head refuses the
load as `QuantifiedRead`:

```koan
MODULE m = (
  LET pick = FN EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Elt = #(x)
)
LET also :(FN :{x :Number} -> Number) = m.pick
PRINT (also {x = 3})
```

The solve is the least instance of the scheme under the wanted type
([`instance_under`](../lattice/src/types/relations.md#quantified-binders)). A
variable no contribution from the wanted type reaches is refused and named,
never read as its bound; one some contribution reaches binds its least
instance, so `:(FN :{x :Number} -> Any)` fixes `Elt` to `Number`. A
quantified callee's other arguments solve its group first, a variable a class
ranked before the slot's solves taken as the call solves it, and the slot is
read through that solve. The candidates a keyworded use keeps must agree on
each instance once its overloads are picked, under every binding the bounds
allow: where the overloads kept want the instance at different types, the load
refuses.

The instance is made where the solve that fixes it is decided
([where a solve is decided](binding-graph.md#where-a-solve-is-decided)):

- at one closed type, where the wanted type is closed;
- at a type written over names, where the wanted type names one a binding gives,
  such as an enclosing `EXPR FOR ALL #[Outer]`'s `Outer`, whether the lattice
  spells the solution over `Outer` or each binding of `Outer` solves it.

A site nothing wants at a type, one wanted at a union or `Any`, one whose
solving argument is itself an instance site, and one with an argument the
load knows nothing of among those that solve its variables are refused at the
load. An opaque argument among those that solve the wanted type contributes
its erased type, a closed type, so the load makes the instance
([above](#a-for-all-name-bound-to-an-erasing-type)).
[Dispatch](../src/dispatch/README.md#static-types) owns the rule and its
refusals.

## How a signature keeps a scheme safe

A signature is the one type that holds a scheme, and it is concrete. Four
rules make that sound.

**A signature is sealed.** It is a leaf to every walk, probe and substitution,
so nothing reads the scheme inside it as part of the type around it. A head
parameter is reached through an application's pins, never by entering the
signature.

**The order never looks at members.** A signature type is a set of
[applications](../lattice/src/types/relations.md#signature-types), ordered by
their pins alone, each pin at an *equal* type. `Stack WITH {Elt = Number}`
lies under `Stack`; two different pins are unordered, even `Number` and
`Number | Str`, since a head parameter may sit at both variances across
members. Whether one signature's members cover another's is never an order
question, so the order stays a partial order by handle with schemes inside.

**Members are compared by *fits*, which reads a variable by its side.**

| | offered side | asked side |
|---|---|---|
| a member's own `FOR ALL` variable | solved afresh for each member, as a call solves it | rigid |
| an unpinned head parameter | one rigid unknown per application, under its declared bound | one variable, solved and discarded |
| a pinned head parameter | the pin | the pin |

An offered head parameter lies under its declared bound, and so does an opaque
view's carrier
([relations](../lattice/src/types/relations.md#signature-types)): a reader may
use either as the bound allows, and learns nothing more of it. An asked
pin lies within its parameter's bound: no module fits a signature pinned
outside it. So under `SIG Counter FOR ALL #{Carrier: Number}`,
`EXPR #(STEP m :(Counter WITH {Carrier = Cr}))` takes an opaque view of
`Counter` under `FOR ALL #[Cr]` and under `FOR ALL #{Cr: Number}` alike, and a
closed pin outside the bound refuses the load as `PinOutsideBound`.

So a module defining `EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :(LIST OF Elt)`
fits `SIG Boxes = #[(EXPR FOR ALL #[Elt] #(BOX _ :Elt) -> :(LIST OF Elt))]`,
and one defining `BOX` only at `Number` does not: `Number` is not the rigid
`Elt`. The asked side is the promise a reader of the slot relies on, and it
must hold at every instance.

A variable a slot binds is compared as any of a member's own variables is:
the record of its binding slot is identity, and *fits* never reads it. So a
module whose `TWICE` returns at a `FOR ALL` name no slot solves fits a
signature declaring `(EXPR #(TWICE body :Expression AS Ty :Type) -> Ty)`, by
the instance whose name is `Ty`. A call through the signature runs that
instance: it binds the member's name to the type the call was shown. After

```koan
SIG Twicer = #[(EXPR #(TWICE body :Expression AS Ty :Type) -> Ty)]
MODULE m = (
  EXPR FOR ALL #[Elt] #(TWICE body :Expression AS Ty :Type) -> Elt = #(EVAL body -> Elt)
)
```

the call `TWICE #(1 + 2) AS Str`, surfaced from `m :! Twicer`, binds `Elt` to
`Str`, and the `EVAL` refuses its code at its entry. A call of the member
itself shows no such type, and binds `Elt` to its bound.

**Three choices keep *fits* transitive.**

- For each asked keyworded member, one offered overload contributes to the
  head parameters' solve, each tried in turn. Pooling a key's overloads would
  refuse a module at `Stack` that fits the meet of `Stack`'s two pinned
  applications, which lies under `Stack`.
- A tie between two offered overloads is not refused. It is an ambiguity where
  a call meets it.
- An offered member with a group of its own contributes nothing to the head's
  solve and is checked after it.

A module's self-signature stands on the offered side like any signature. On
the asked side it compares by handle: asking for one is asking for that
module's exact content.

## What a program writes instead

| Wanted | Written |
|---|---|
| A generic function passed or stored at one type | the function where a type is wanted that solves its group: `LET inc :(FN :{x :Number} -> Number) = pick`, `[pick] :! :(LIST OF (FN :{x :Number} -> Number))`, a slot typed `:(FN :{x :Number} -> Number)` |
| A generic function bound outside a module | the binding under a type that solves its group: `LET inc :(FN :{x :Number} -> Number) = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))` |
| A slot taking a function usable at several types (a rank-2 parameter) | a slot typed by a signature with a quantified member, `m :Boxes`, taking a module |
| Several instances used in one body | `USING (m :! Boxes) SCOPE (…)`: each keyworded use of a surfaced head solves the member's variables afresh, so `BOX 1` is at most `LIST OF Number` and `BOX "s"` at most `LIST OF Str` through the one `m` |
| A polymorphic function held in data | a module held in data, typed by its signature |
| One type per module, hidden or shown | a head parameter: `Stack WITH {Elt = Number}` pins it, `:\|` hides it behind a carrier |
| A variable each use solves | a `FOR ALL` on the member, not the head; position says which, so a per-use variable takes no pin |
| A polymorphic member called by name | a `VAL` member typed by a quantified function type: each call through the module solves its group, and a read of it as a value is an instance site |
| A callable generic over its result | a `:Type` parameter its return reads, `-> Ty` ([above](#a-for-all-lives-on-a-declaration)), never a `FOR ALL` name only the return reads |
| A callable generic over its result, passed as a value | a `FN` that writes the type, or a module typed by a signature that declares the callable |

## Limits

- **A member's variable solves to anything**, a signature holding a quantified
  member included. Containment by instantiation is undecidable in general, so
  *fits* is what the unifier's collector answers. It terminates, and it is
  incomplete: a relation it misses is refused, at load and at run alike, so a
  miss is never unsound.
- **The search is a product.** With a head parameter unpinned, *fits* tries
  one offered overload per asked keyworded member, so the worst case is the
  product of the overload counts at each asked key. Fully pinned, nothing is
  searched.
- **Nesting is shallow.** An `EXPR` type nested in a quantified head opens an
  empty group of its own, and a name only the outer group declares is refused
  under it. A bare `FN` type opens no group and keeps reading the enclosing
  head's variables.
- **A bound is closed.** In the lattice it names no variable and no head
  parameter, so no variable is bounded by another, and an opaque carrier
  bounds none. A callable's own `FOR ALL` group may name an encloser's name:
  its static type carries the scheme's recipe, the bound written over names,
  and the scheme is built with the bound closed where the callable is born
  ([the binding graph](binding-graph.md#what-a-bind-site-binds)). A bound
  inside a type, a `SIG`'s `VAL` scheme or its own group, names no
  encloser's name, and is refused at the load.
- **No meet over a variable but of signature types.** Each call solves the
  variable, so the meet cannot be taken at load, and no intersection type keeps
  it symbolic. A meet of signature types is a set of applications, so
  `(Counter WITH {Carrier = Elt}) & Tally` stays symbolic.
- **A body asks only what the bound declares.** A check holds at every type the
  bound allows, a projection off a `FOR ALL` name, in a body or a head, needs a
  bound declaring the field, and no bound licenses a variant read, an `UNDER`
  clause or a head ([above](#what-a-body-may-ask-of-a-for-all-name)).
- **A union binds every member that admits.** A union in a declaration's
  parameter, slot or variant is admitted through its most specific member, so
  `(Elt | (LIST OF Key))` over `[1]` binds `Key`. Where two members neither of
  which is more specific both admit one argument — `(Elt | Key)` with equal
  bounds, `(:{a :Elt} | :{b :Key})` — each keeps its contributions, so
  `(Elt | Key)` over `1` binds both `Elt` and `Key` to `Number`, however the
  union is written. A call whose other slots bound one of them below the
  argument is refused, though binding the other alone would admit it.
- **A nominal type is never generic over a run-bound name.** A `NEWTYPE` over
  a `FOR ALL` name is a different type each call, since substitution never
  enters a sealed nominal.
- **A `USING … SCOPE` operand states its members.** A block's uses are judged
  against the heads its module's signature declares, each head parameter at its
  pin or under its bound. Where a binding may make two of those members one,
  which function answers a use is a question of
  [the binding graph](binding-graph.md#instances).
- **An instance is made only where the program loads.** A site whose wanted
  type the load does not know is refused; nothing is solved at run time but in
  the code an `EVAL` runs.
- **A wanted type is a function type itself.** A union, `Any` or anything else
  fixes nothing, and is never split. A container literal passes a type to its
  parts only where that type is the container's own, and a keyworded argument
  takes one only where it is itself an instance site: `KEEP [pick]` is refused,
  and `KEEP ([pick] :! :(LIST OF (FN :{x :Number} -> Number)))` loads.
- **A keyworded expression shape's function is call-only by name.** The name
  `LET pick = FN EXPR FOR ALL …` binds, and a quantified member's name
  `USING … SCOPE` surfaces, are read only at the head of a call, a `$pick` in
  a quote's code included, while a member read `m.pick` instantiates the same
  function ([above](#where-a-quantified-function-is-instantiated)). A name a
  plain `LET` binds to a quantified `FN` is an instance site.
- **A quantified function read in its own cycle is refused.** Where `pick`'s
  body reads `holder` and
  `LET holder :(LIST OF (FN :{x :Number} -> Number)) = [pick]`, the instance
  at `[pick]` would be made before the binding it reads exists, so the load
  refuses it as `FellowInstance`, at the top level, in a callable body and in
  a module alike.
- **A scheme with a slot-bound or piece variable is read only at a call's
  head.** No wanted type fixes such a variable on its own, neither `TWICE`'s
  `Ty` nor a piece, so under
  `LET wrap = (FN FOR ALL #{Outer: Counter} :{m :Outer} -> m.Carrier = #(m.zero))`,
  `[wrap]` refuses the load as `BindingRead` whatever type it is wanted at.

## In the literature

Each rule above is a known one, and the source says what it buys and costs.

| Koan | Known as | Source |
|---|---|---|
| `KType` and `Scheme`; a `FOR ALL` on a declaration, solved at each use | types and type schemes; let-polymorphism | Damas and Milner, *Principal type-schemes for functional programs* (1982) |
| A call solving its group, and an instance site | a scheme is instantiated at each use and is no first-class value | the same |
| An instance site's type read from the type it is wanted at | checking mode: type arguments propagated from the expected type | Pierce and Turner, *Local type inference* (2000) |
| A rank-2 slot spelled as a signature with a quantified member | higher-rank polymorphism packaged in a module or a record value with a polymorphic field | Russo, *First-class structures for Standard ML* (2000); Rossberg, *1ML* (2015) |
| *Fits*' table: the offered side solved afresh, the asked side rigid | subsumption between polymorphic types: instantiate the offered type, skolemize the asked one | Mitchell, *Polymorphic type inference and containment* (1988); Peyton Jones, Vytiniotis, Weirich and Shields, *Practical type inference for arbitrary-rank types* (2007) |
| A sealed signature; a variable that never leaves its binder | the skolem escape check | the same |
| *Fits* answered by a terminating, incomplete solve | containment by instantiation is undecidable | Tiuryn and Urzyczyn, *The subtyping problem for second-order types is undecidable* (1996) |
| A variable under a declared bound | bounded quantification, whose subtyping is undecidable in its full generality | Pierce, *Bounded quantification is undecidable* (1992) |
| A head parameter; `WITH`; a manifest member | abstract and manifest type components; `with type` | Harper and Lillibridge, *A type-theoretic approach to higher-order modules with sharing* (1994); Leroy, *Manifest types, modules, and separate compilation* (1994) |
| `:\|` and its carrier, keyed on content; `:!` | opaque (generative) and transparent ascription; sealing as an existential | Rossberg, Russo and Dreyer, *F-ing modules* (2014) |
| An unpinned head parameter: one rigid unknown offered, one solved variable asked | an existential type, packed on one side and opened on the other | the same |

Two departures matter when reading those sources. Koan solves a group at the
call, from the upper end of each argument's static type, read at the types the
caller's names are bound to, so a solve always has concrete types to read and
never infers a scheme. And its `Any` is the top of a lattice, not an unknown
type, so nothing here is checked by consistency.

## Open work

- [A check settled arm by arm](../roadmap/types/checks-by-arm.md) — a check
  that holds on every arm of the selection it reads.
- [A carrier lies under its declared bound](../roadmap/types/carriers-show-their-bound.md)
  — a view passed where a body uses its signature's bound.
- [Every instance is made at load](../roadmap/one-build/instances-at-load.md) —
  a member's name no slot solves, bound to the type a signature shows.
- [A `FOR ALL` name bounded from below](../roadmap/types/bounds-from-below.md)
  — a body returning a value it builds at the name.
- [A function member read off a `FOR ALL` name is one its signature declares](../roadmap/types/function-members-at-their-bound.md)
  — a body calling `m.f` whichever kind of function the module holds.
- [A field every member of a union bound has](../roadmap/types/fields-every-member-has.md)
  — `x.n` where a newtype is among the members.
- [What a `FOR ALL` group states of its names](../roadmap/types/group-constraints.md)
  — the constraints a group declares, past one upper bound.
- [Unplanned work](../roadmap/types/README.md#unplanned-work) — the call-only
  split and the fellow refusal, both lifted once every binding is made at load;
  a scheme with a slot-bound or piece variable as an instance site; and a
  generic callable inside another type.
