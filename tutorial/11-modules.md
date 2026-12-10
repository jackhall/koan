# Modules

A module groups related bindings under a name. Modules are how Koan organizes
larger programs, and — paired with signatures and [functors](12-functors.md) —
how it supports generic, reusable components.

## Declaring and reading a module

`MODULE <name> = (<body>)` declares a module. A module is a *value*, so its name
is a plain lowercase identifier — `geometry`, not `Geometry`. The body is a
sequence of `LET` bindings; read a member back with the `.` operator:

```koan
MODULE geometry = (LET pi = 3.14159)
PRINT geometry.pi
```

```text
3.14159
```

A module body with more than one binding wraps its members in a single pair of
parentheses, one member per indented line. The outer parentheses keep the
members as separate statements — without them, the indented lines would flatten
into a single expression:

```koan
MODULE origin = (
  LET x = 0
  LET y = 0
)
PRINT origin.x
PRINT origin.y
```

```text
0
0
```

Modules nest, and `.` chains through them:

```koan
MODULE outer =
  MODULE inner =
    LET value = 7
PRINT outer.inner.value
```

```text
7
```

Reading a member that doesn't exist is an error, reported before the program
runs. The message names the module by its type, a
[signature](#signatures):

```koan
MODULE geometry = (LET pi = 3.14159)
geometry.tau
```

```text
error: <input>:2:1: SIG (pi: Number) has no member tau
```

Naming a module with a capitalized token is an error: capitalized names are
reserved for *types*, and a module is a value.

```koan
MODULE Geometry = (LET pi = 3.14159)
```

```text
error: <input>:1:8: `Module` takes Identifier as its part 1
```

## Signatures

A signature is the *type* of a module — it describes the members a module must
provide, without supplying them. `SIG <Name> = #[(<member>) …]` declares one:
its members are a list of [quoted](10-quoting.md#quoting-each-element-of-a-list-or-dict)
declarations, with `VAL <name> :<Type>` for each required value member:

```koan
SIG HasLabel = #[(VAL label :Str)]
```

`VAL` names a member you reach by name. The other half of a module's surface is
the shapes it defines, and those are declared with a **bodyless `EXPR` head** —
the definition form from [chapter 4](04-functions.md) with the `= #(<body>)`
dropped. Write `_` where a declaration has no use for a parameter name:

```koan
SIG Doubler = #[(EXPR #(DOUBLE _ :Number) -> Number)]
MODULE doubling = (EXPR #(DOUBLE x :Number) -> Number = #(x * 2))
LET doubles = (doubling :| Doubler)
PRINT
  USING doubles SCOPE (DOUBLE 21)
```

```text
42
```

The names are the definition's business, not the signature's: any module defining
`DOUBLE` over a `Number` and returning a `Number` satisfies `Doubler`, whatever it
calls the parameter. Chapter 12 covers the `FOR ALL` form, which declares a member
that holds at *every* type rather than one.

A signature on its own produces no output; it's a description. You connect a
module to a signature by **ascribing** it.

## Ascription

Ascribing a module to a signature checks that the module provides the
signature's members and gives back the module seen through that signature:
only the members the signature declares, at the types it declares them. There
are two forms, written with the `:!` and `:|` operators:

```koan
SIG HasLabel = #[(VAL label :Str)]
MODULE widget = (LET label = "button")
LET named = (widget :! HasLabel)
PRINT named.label
```

```text
button
```

`:!` is **transparent** ascription and `:|` is **opaque**. Both check the
module against the signature and expose the value members it declares. The
difference is in how they treat the types a signature leaves for each module to
choose — its
[head parameters](12-functors.md#signatures-over-a-type-sig--for-all-and-with):
transparent ascription leaves each one visible as the type the module chose,
while opaque ascription hides it behind the signature, so callers can only use
it through the operations the signature provides. For a signature with no head
parameters, the two behave the same. A module passed to a parameter typed by a
signature, returned from a function declaring one, or bound by
`LET <name> :<Sig> = …` is seen as `:!` sees it.

If the module is missing a required member, ascription fails:

```koan
SIG HasLabel = #[(VAL label :Str)]
MODULE plain = (LET other = 1)
plain :! HasLabel
```

```text
error: <input>:3:1: this value is SIG (other: Number), which can never satisfy its ascription SIG (label: Str): SIG (other: Number) has no member label
```

The result of an ascription is itself a module, so it binds under a lowercase
name (`named` above) like every other module. A *signature* name, by contrast, is
capitalized (`HasLabel`) — a signature is a type.

## A recursive structure of modules

A signature may name a union that names the signature back, as
[mutually recursive types](08-newtypes.md#mutually-recursive-types) do. Here
each `Node` module holds a count and a link to the next node, and `TOTAL` sums
the counts along the list:

```koan
SIG Node = #[(VAL count :Number) (VAL next :Link)]
UNION Link = #{More: Node, End: Null}
EXPR #(TOTAL n :Node) -> Number = #(n.count + (MATCH n.next UNDER Link WITH #{More: (TOTAL it), End: (0)}))
MODULE last = ((LET count = 4) (LET next = (Link.End null)))
MODULE first = ((LET count = 3) (LET next = (Link.More last)))
PRINT (TOTAL first)
```

```text
7
```

The union is what lets the ring close: a signature declares no new type of its
own, so a signature that names itself, `SIG Chain = #[(VAL next :Chain)]`, is
refused.

## Opening a module with `USING`

`USING <module> SCOPE (<body>)` runs the body with the module's members brought
directly into scope, so you can name them without the `<module>.` prefix:

```koan
MODULE greetings = (LET hello = "hi there")
PRINT
  USING greetings SCOPE (hello)
```

```text
hi there
```

Functions defined in the module come into scope too, so their shapes dispatch
inside the block:

```koan
MODULE doubling =
  LET dbl = ,
    FN EXPR #(DOUBLE x :Number) -> Number = #(x)
PRINT
  USING doubling SCOPE (DOUBLE 21)
```

```text
21
```

Types declared in the module come into scope the same way, so you can name them
without the prefix wherever a type is expected — an argument's `:Type`
annotation, a return type, or the right-hand side of a type alias:

```koan
MODULE palette =
  UNION Color = #{Red: Null, Blue: Null}
PRINT
  USING palette SCOPE (
    (EXPR #(DESCRIBE c :Color) -> Str = #("a color"))
    (DESCRIBE (Color.Red null)))
```

```text
a color
```

This works for a module sealed behind a signature too, and it is where opening
one pays off: the block names the signature's head parameters, and they stay
hidden there — `Elem` is the sealed module's own type, never the concrete type
it was built from. Each use of a shape the signature declares is checked where
the block is written, against the signature's head for it.

Names you declare inside the block belong to the block. They are visible to the
block's later statements, they shadow a module member of the same name from the
next statement on — values and types alike, just like any inner scope — and they
are gone once the block ends. Only the block's last statement produces a value,
so that is what carries out of it:

```koan
MODULE counter =
  LET step = 2
PRINT
  USING counter SCOPE (
    (LET half = step)
    (half + step))
```

```text
4
```

To build a batch of definitions against an opened module, return them as a
module from the block's last statement, or open the module inside the one
function definition that needs it.

Next: [Functors](12-functors.md).
