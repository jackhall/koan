# Functions

A function adds a new *shape* to the language: a pattern of keywords and typed
slots that, once defined, any later expression can match. Defining functions is
the main way you extend Koan.

## Defining and calling

`EXPR #(<head>) -> <ReturnType> = #(<body>)` registers a function. The head is a
quoted mix of fixed keywords and typed parameter slots; the body is a quoted
expression evaluated each time the function is called. Both are quoted with
`#(…)` because neither runs where it is written — see
[Quoting and evaluating](10-quoting.md#what-is-quoted-and-what-is-bare). A body
can also be [code named elsewhere](10-quoting.md#naming-code-as-a-functions-body),
shared by several functions. (`EXPR` is
one of koan's two function words — the other, `FN`, writes an anonymous lambda;
[Two kinds of function](#two-kinds-of-function) below covers the split.)

```koan
EXPR #(ECHO x :Number) -> Number = #(x)
PRINT (ECHO 21)
```

```text
21
```

You call a function by writing its shape with values in the slots — here,
the `ECHO` keyword followed by a number. Every slot is filled with a *value*:
each argument evaluates before the call it belongs to, so a shape you define
cannot leave one of its arguments unrun. A shape that wants code takes it as a
quoted value — see [Quoting and evaluating](10-quoting.md#passing-code-to-a-function-you-wrote). A parameter slot is always
`name :Type`, with the `:` glued to the type (see
[the `:` sigil](02-values-and-types.md#writing-a-type-the--sigil)). Both the
parameter types and the return type are required; a bare `x` with no `:Type` is
an error.

### Keywords can sit anywhere

The keyword doesn't have to come first. Putting it between two slots gives an
infix shape:

```koan
EXPR #(a :Str OR b :Str) -> Str = #(a)
PRINT ("first" OR "second")
```

```text
first
```

Functions can take several parameters, and commas between slots are optional:

```koan
EXPR #(BETWEEN a :Number AND b :Number) -> Number = #(a)
PRINT (BETWEEN 3 AND 9)
```

```text
3
```

Remember that keywords are fixed words with two or more capitals and no
lowercase (`ECHO`, `OR`, `BETWEEN`, `AND`), while parameter names are lowercase
identifiers. A signature must contain at least one keyword — there has to be a
fixed word for the shape to dispatch on:

```koan
EXPR #(x :Number) -> Number = #(x)
```

```text
error: <input>:1:1: a definition's head must spell at least one keyword
```

## Return types are enforced

The declared return type is checked against the body. A body that can never
produce the declared type is refused when the program loads, before anything
runs:

```koan
EXPR #(WRONG x :Number) -> Str = #(x)
WRONG 5
```

```text
error: <input>:1:35: this body returns Number, which can never satisfy its declared return Str
```

A body is checked against everything its parameters may hold, whether or not
anything calls it. Here `box.x`, a record field declared `Number | Str`, may
hold either, so a body that returns it as a `Str` is refused:

```koan
EXPR #(LOOSE box :{x :(Number | Str)}) -> Str = #(box.x)
```

```text
error: <input>:1:50: this body returns :(Number | Str), which may not satisfy its declared return Str
```

A [`MATCH`](06-pattern-matching.md) tells the two apart, and gives each an
answer:

```koan
EXPR #(LABEL box :{x :(Number | Str)}) -> Str = #(
  MATCH box.x WITH #{Number: ("a number"), Str: (it)}
)
PRINT (LABEL {x = 5})
PRINT (LABEL {x = "five"})
```

```text
a number
five
```

A parameter declared at a `FOR ALL` name takes any value at all, so its body may
not assume what it was given. This is refused even if every call passes a `Str`:

```koan
EXPR FOR ALL #[Elt] #(LOOSE x :Elt) -> Str = #(x)
```

```text
error: <input>:1:47: this body returns Elt, which may not satisfy its declared return Str
  `Elt`'s bound does not say so; `FOR ALL #{Elt: Str}` would
```

Returned as `-> Elt`, it loads, and each call gives back the type it was passed.
A bound says more of the name, and the message gives the one to write: under
`FOR ALL #{Elt: Str}` every `Elt` is a `Str`, and the body above loads.

This has one consequence worth internalizing early: **`PRINT` evaluates to the
string it printed**, not to null. So a function whose body is a `PRINT` returns
a `Str`:

```koan
EXPR #(ANNOUNCE msg :Str) -> Str = #(PRINT msg)
ANNOUNCE "starting up"
```

```text
starting up
```

If you annotated `ANNOUNCE` as `-> Null` it would fail the return check. A
function that genuinely produces nothing returns the `null` literal and is
annotated `-> Null`. A return is never declared `Any`: the load refuses it
and names the type the body returns.

### Return types built from several words

A return type is not always one word. `LIST OF Str`, `MAP Str -> Number` and
`FN :{x :Number} -> Number` are all types, and after `->` you write them in
parentheses:

```koan
EXPR #(WORDS text :Str) -> (LIST OF Str) = #([text])
PRINT (WORDS "hi")
```

```text
[hi]
```

You will also see these written `-> :(LIST OF Str)`, with a leading `:`. In a
definition's type positions — a return type, and an operator's `OVER` and `->`
types — the two spellings mean exactly the same thing, so pick whichever reads
better. The `:` is only *required* where a type would otherwise be read as
ordinary code, which is why it shows up in a slot annotation like
`x :(LIST OF Str)`.

## Overloading by specificity

Because dispatch matches on slot *type*, several functions can share a keyword
as long as their slots differ. The most specific match wins, and a more precise
container type beats a looser one:

```koan
EXPR #(SIZE xs :(LIST OF Number)) -> Str = #("numbers")
EXPR FOR ALL #[Elt] #(SIZE xs :Elt) -> Str = #("something else")
PRINT (SIZE [1, 2, 3])
PRINT (SIZE "hi")
```

```text
numbers
something else
```

`:(LIST OF Number)` is more specific than a bare `FOR ALL` name, so the list
routes to the first definition and everything else falls through to the
second.

### Inside a body, a parameter has its declared type

A parameter's declared type is a contract, like a return type: inside the body
the argument is viewed at the type the parameter declares, as a
[`:!` ascription](02-values-and-types.md#ascribing-a-type-with-) views it, so the
body dispatches on what it declared rather than on what the caller happened to
pass:

```koan
EXPR #(DESCRIBE xs :(LIST OF Number)) -> Str = #("numbers")
EXPR #(DESCRIBE xs :(LIST OF Any)) -> Str = #("anything")
EXPR #(SHOW xs :(LIST OF Any)) -> Str = #(DESCRIBE xs)
PRINT (DESCRIBE [1, 2])
PRINT (SHOW [1, 2])
```

```text
numbers
anything
```

A returned value is viewed at the declared return type the same way. A
parameter declared at a `FOR ALL` name keeps the value's own type, and so does
a return typed `:(TYPE OF x)` over a parameter `x` of the same head: it is the
type of the argument each call passes, so after
`EXPR #(SAME x :{size :Number}) -> :(TYPE OF x) = #(x)`, the result of
`SAME {size = 1, width = 2}` still has its `width`. No parameter
or return is declared `Any` or `Value`, which would hide the value's type: the
load refuses it and names what to write instead, a `FOR ALL` name for a
parameter and the type the body returns for a return.

## Two kinds of function

Koan has two callables, and they are spelled apart because they are reached in
different ways.

`EXPR` writes an **expression shape**: a fixed run of keywords and typed slots,
reached by writing that run (`ECHO 21`). Its arguments are positional — the call
supplies them in the order the head spells them, and the parameter names are for
the body's use only.

`FN` writes a **lambda**: no keywords, so nothing to dispatch on. It is reached by
name, and its arguments are a record value of named fields (`inc {x = 41}`).

Every `EXPR` head carries at least one keyword and no `FN` does, so the two never
compete — a call either spells a shape or names a value.

There are three forms, and which one you write is the choice of how the function
can be reached:

- **`EXPR #(<head>) -> <Type> = #(<body>)`** — the bare shape definition above. It
  registers a shape, so it is reached by writing that shape (`ECHO 21`). It binds
  no name.
- **`FN :{<fields>} -> <Type> = #(<body>)`** — the lambda. No keyword, so no shape
  is registered; the function is only the value the expression produces, and you
  bind that value with `LET`.
- **`LET <name> = FN EXPR #(<head>) -> <Type> = #(<body>)`** — the combined form.
  One statement, one definition, reached *both* ways: the shape dispatches and
  the name holds the same function. It spells both words because it installs both
  channels — `FN` for the name, which is lambda-typed, and `EXPR` for the shape.

`LET <name> = OP …` (and the `UNARY OP` twin) does the same for operators.

Writing `LET <name> = FN EXPR …` as one statement binds a name to the function
*and* registers its shape — one declaration reaching both. To break it across
lines, end the line with `,`: a bare indented continuation is read as a nested
expression, which puts the definition back in a value slot. A function bound
this way is called with **named arguments**: one record literal
`{name = value}`, with each argument introduced by its parameter name. Argument
order is independent of the declaration:

```koan
LET pick = ,
  FN EXPR #(a :Str OR b :Str) -> Str = #(a)
PRINT (pick {a = "first", b = "second"})
PRINT (pick {b = "second", a = "first"})
```

```text
first
first
```

Leaving out a required name is an error, found before the program runs:

```koan
LET pick = ,
  FN EXPR #(a :Str OR b :Str) -> Str = #(a)
pick {a = "only"}
```

```text
error: <input>:3:1: this argument is :{a :Str}, which can never satisfy the parameters :{a :Str b :Str} of :(FN :{a :Str b :Str} -> Str)
```

### Anonymous functions

A function whose signature is just a record schema — `FN :{<fields>} -> Type`
— has no keyword, so it registers no shape. The value `FN` returns is the only
way to call it, always with a record value of named arguments:

```koan
LET label = (FN :{text :Str} -> Str = #(text))
PRINT (label {text = "hi"})
```

```text
hi
```

### Closures

A function body can refer to names from where the function was *defined*,
including a parameter of an enclosing function. The inner function carries those
captures with it:

```koan
EXPR #(CONSTANTLY value :Str) -> :(FN :{} -> Str) = #(
  FN :{} -> Str = #(value)
)
LET always_hi = (CONSTANTLY "hi")
PRINT (always_hi {})
```

```text
hi
```

`CONSTANTLY` returns a fresh zero-argument function that closes over `value`. Its
return type, `:(FN :{} -> Str)`, is the type of that function — a function that
returns a function declares the function type it produces, and the returned
function is checked against it. As everywhere else after `->`, the sigil is
optional: `-> (FN :{} -> Str)` declares the same thing.

### Severing captures with `CLOSE OVER`

A closure holds on to the call it was defined inside — that is what makes
`value` readable after `CONSTANTLY` has returned. When the returned function
outlives that call by a long way, holding the whole call is more than you
asked for. `CLOSE OVER` runs a block over a workspace of its own and *copies*
the values you name into it, so what escapes carries copies rather than a
handle on the call that built it:

```koan
EXPR #(GREETER text :Str) -> :(FN :{} -> Str) = #(
  CLOSE OVER (text) (
    FN :{} -> Str = #(text)
  )
)
LET hi = (GREETER "hi")
PRINT (hi {})
```

```text
hi
```

The parentheses after `CLOSE OVER` are the **capture list**: the names copied
in, one per name, and `CLOSE OVER ()` names none. Inside the block you can see
the captures, anything the block itself binds, and every top-level and
built-in definition — but *not* the rest of the enclosing call, so a value
from the enclosing function that you did not capture is unbound there.
Definitions are the exception: shapes defined with `EXPR`, operators declared
with `OP`, and modules all come along on their own, so the block can still
call them.

A shape is not a value, so a capture list names one by its call pattern with
`_` in each slot: `CLOSE OVER ((HELPER _)) (...)` names the `HELPER x`
function, spelling out what the block leans on. Only the block's last
expression escapes; anything it binds along the way stays inside.

### Letting koan work out the capture list

Writing the list out is often re-typing what the block already says. `CLOSE`
with no list infers one: koan reads the block and captures exactly the names it
uses from the enclosing call.

```koan
EXPR #(GREETER text :Str) -> :(FN :{} -> Str) = #(
  CLOSE (
    FN :{} -> Str = #(text)
  )
)
LET hi = (GREETER "hi")
PRINT (hi {})
```

```text
hi
```

The rules are the ones you would apply by hand. A name the block binds itself is
not captured, and neither is a nested function's parameter. A name that lives at
the top level or in the built-ins is read where it lives rather than copied. A
name that is bound nowhere at all is an error at the `CLOSE`, just as naming it
in a capture list would be. `CLOSE OVER ()` is still the way to say "capture
nothing" — an empty list is a list, not an omitted one.

Two forms are refused inside an inferred block:

```koan
MODULE m = (LET v = 1)
LET x = (CLOSE (USING m SCOPE (v)))
```

```text
error: CLOSE: `USING ... SCOPE` at <input>:2:16 surfaces module members dynamically, so the block's capture list cannot be inferred — name the captures with `CLOSE OVER (<names>) (<block>)`
  in LET x = <staged> (<bind>) at <input>:2:1
```

`$(...)` (see [Quoting](10-quoting.md)) and `USING … SCOPE` (see
[Modules](11-modules.md)) both work out which names they mean while the program
runs, so reading the block's text cannot tell which names the enclosing call has
to supply. Write the captures out with `CLOSE OVER` when you need either.

## There are no loops

Koan has no loop constructs, and no arithmetic or comparison operators either.
Iteration is expressed with **recursion**: a function that calls itself, with a
base case selected by dispatch. The natural way to write the base case is to
match on a [tagged union](05-tagged-unions.md), so the full recursion idiom
comes together in [Pattern matching](06-pattern-matching.md).

Next: [Tagged unions](05-tagged-unions.md).
