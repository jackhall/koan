# Quoting and evaluating

Normally an argument is evaluated before the expression around it runs. The
`#` sigil overrides that: it captures an expression as a value without running
it, and `EVAL` runs such a captured expression later.

## Quoting with `#`

`#(<expr>)` *quotes*: it captures the parenthesized expression as a value
without evaluating it. The captured expression is a value like any other — you
can bind it, pass it, and store it — and nothing inside it runs until you ask:

```koan
LET action = #(PRINT "hi")
PRINT "nothing ran yet"
```

```text
nothing ran yet
```

The `PRINT "hi"` never executed; `action` just holds it as data.

## Running code with `EVAL`

`EVAL <code> -> <Type>` runs a quote's code. Pairing the two, the captured
action runs only when evaluated:

```koan
LET action = #(PRINT "hi")
PRINT "about to run it"
EVAL action -> Str
```

```text
about to run it
hi
```

The type after `->` is what the code returns, written as a function's return
is — `Str` here, since `PRINT` returns the string it printed. It works like a
function's return too: the value the code returns is checked against it and
carries it, so the rest of the program knows what the `EVAL` produces, and code
whose type can never match it is refused before the program runs:

```koan
LET sum = #(1 + 2)
PRINT (EVAL sum -> Str)
```

```text
error: <input>:2:7: this `EVAL`'s code returns Number, which can never satisfy its declared return Str
```

Code states no result of its own, so an `EVAL` always declares one: `-> Any`
is refused, as it is on a function. The `->` is required, as a function's is.

Together, `#` and `EVAL` let you move a piece of unevaluated code through
positions that would otherwise run it eagerly, and run it where you choose.
Evaluating a value that isn't code is an error.

## Where a quote's names bind

A quote carries its code somewhere else to run, so a name in it does not
silently pick up whatever that name means where the code ends up. A name
written plainly in a quote is a **hole**: it binds only to a builtin, to a
binder in the quote's own code, or to a name you supply with `USING` (below).
So this is an unbound-name error when `EVAL` runs it, although `x` is bound
right beside it:

```koan
LET x = 7
EVAL #(PRINT x) -> Str
```

To take a name from where the quote is written, mark it with `$`. `$x` binds
`x` when the quote is made, and the code keeps that binding wherever it goes:

```koan
LET x = 7
LET show = #(PRINT $x)
EVAL show -> Str
```

```text
7
```

`$` binds a name; it never runs anything. A computed value enters a quote by
binding it first — `LET v = (…)`, then `#(… $v …)`. A `$` on a word marks the
name the word starts with, so `$point.x` reads the field `x` of the `point`
where the quote is written. Glued to a parenthesized group, `$(…)` marks one
keyworded use, such as `$(GREET "bob")`, so that `GREET` resolves where the
quote is written rather than being a hole.

`code USING <record>` fills a quote's holes by name, from the record value's
fields or a module's members, and leaves any hole the record value does not
name a hole. A field that names no hole is ignored, so one record value can
serve several quotes:

```koan
LET greet = #(PRINT name)
EVAL (greet USING {name = "bob"}) -> Str
```

```text
bob
```

A [template](02-values-and-types.md#building-strings)'s braces follow the same
rules, so a quoted template is one you fill in later: its plain names are
holes `USING` fills, a `$` name binds where the quote is written, and the
`EVAL` that runs it gives back the string:

```koan
LET x = 7
LET greet = #(%"Hi {name}, from {$x}")
PRINT (EVAL (greet USING {name = "bob"}) -> Str)
```

```text
Hi bob, from 7
```

The third mark, `\`, lets the code that runs a quote supply a name; see
[code parameters](#asking-for-names-a-quote-needs) below. A `$` or `\` means
something only inside a quote, and one written anywhere else is refused before
the program runs. Printing a quote shows it as written, marks included, never
the values its names are bound to.

## Passing code to a function you wrote

Every argument evaluates before the call it belongs to. That is the whole rule,
and it holds for the functions you define as much as for the built-in ones. So
a function that wants *code* rather than a result declares a parameter typed
by a [kind of code](#what-kind-of-code-a-quote-is) — `:Expression` takes one
statement — and is called with a quote:

```koan
EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(
  EVAL body -> Ty
  EVAL body -> Ty
)
TWICE #(PRINT "hi") AS Str
```

```text
hi
hi
```

`body` receives the quoted expression as a value; each `EVAL body -> Ty` runs
it, and checks what it returns against the type the call names after `AS`, the
type `TWICE` returns. Any
expression that produces a quoted-expression value fills the slot just as well
— a name bound to a quote, or a call that returns one — because the slot takes
a value, not a spelling.

Because `TWICE` returns the type its call names, each call is typed where it
is written: `LET n :Number = (TWICE #(1 + 2) AS Number)` is known to be a
`Number` before the program runs, and `TWICE #(1 + 2) AS Str` fails at its
`EVAL`. So the type after `AS` is written as a type — a type name or a `:(…)` —
never computed by a call, and a function like `TWICE` is only ever called,
never handed on as a value. To hand it on, wrap it in an `FN` that writes the
type:

```koan
EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(
  EVAL body -> Ty
  EVAL body -> Ty
)
LET numbered = (FN :{body :Expression} -> Number = #(TWICE body AS Number))
PRINT (numbered {body = #(1 + 2)})
```

```text
3
```

Forget the `#` and the argument is an ordinary group, which would run before
`TWICE` is ever chosen — and what it produces is the `Str` the print returns,
not code. Koan sees that when the program loads, and refuses the call before
anything runs, so `hi` is never printed:

```koan
EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(
  EVAL body -> Ty
  EVAL body -> Ty
)
TWICE (PRINT "hi") AS Str
```

```text
error: <input>:5:1: no overload of `TWICE _ AS _` admits these arguments:
  Str, which can never satisfy Expression
```

The same happens to a name — its value, not its code, reaches the slot:

```koan
EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(
  EVAL body -> Ty
  EVAL body -> Ty
)
LET greeting = "hi"
TWICE greeting AS Str
```

```text
error: <input>:6:1: no overload of `TWICE _ AS _` admits these arguments:
  Str, which can never satisfy Expression
```

The message names the argument by its *type*, not by its spelling, beside the
slot it can never satisfy — `greeting` holds a `Str`, and a `Str` can never
match an `:Expression` slot. Write `#(…)` to pass the code itself.

Hence the rule for calling a form that takes code: **quote what must not run.**

`TWICE`'s own names never reach the code it receives. `TWICE #(PRINT x) AS Str` is an
unbound-name error whatever `TWICE`'s scope, parameters or body declare, and
`TWICE #(PRINT $x)` prints the caller's `x`.

## Asking for names a quote needs

A function that runs code may offer that code names of its own. The code asks
for one with `\`: `\it` binds where the code is run. The parameter says which
names it offers in its type, `:(Expression NEEDING #[it])`, and an `EVAL` of
that parameter supplies each of them as it stands where the `EVAL` is written:

```koan
EXPR #(WITH_FIVE body :(Expression NEEDING #[it])) -> Str = #(
  LET it = 5
  EVAL body -> Str
)
WITH_FIVE #(PRINT \it)
```

```text
5
```

A quote's type records the `\` names its own code does not bind, so
`#(PRINT \it)` is an `:(Expression NEEDING #[it])`, and a quote with none is
its plain kind. A parameter accepts a quote whose needed names its list covers,
and `:Code` accepts every quote. A name listed that is not bound where the
`EVAL` is written is refused before the program runs.

## Naming code as a function's body

A function's body is usually a quote written in place, but it can also be code
you named elsewhere: any expression whose value is code, read where the
function is defined, as an argument is. One piece of code can then be the body
of several functions:

```koan
LET area = #(w * h)
EXPR #(AREA w :Number h :Number) -> Number = area
LET rect = (FN :{w :Number, h :Number} -> Number = area)
PRINT (AREA 2 3)
PRINT (rect {w = 4, h = 5})
```

```text
6
20
```

The code becomes the function's own body, so its holes bind to the function's
parameters, after any binder in the code itself. A `\` name binds to a
parameter too, or else to a name where the function is written, and a `$` name
binds where the quote is written, as always:

```koan
LET factor = 3
LET scaled = #(x * \factor)
EXPR #(SCALE x :Number) -> Number = scaled
PRINT (SCALE 2)
```

```text
6
```

The scope the function is written in never fills a hole, so a hole that no
parameter fills is an unbound name:

```koan
LET factor = 3
LET scaled = #(x * factor)
EXPR #(SCALE x :Number) -> Number = scaled
```

```text
error: <input>:2:20: `factor` names no binding visible here
```

When the body is a name a `LET` binds to a quote written out, as `scaled`
is, the body is checked before the program runs, like a body written in place.
Any other body — a code parameter, a call that returns code, a module's member —
is checked when the function is first called, and the scope it is written in
supplies only the `\` names its code parameter's type lists, as an
[`EVAL`](#asking-for-names-a-quote-needs) of that parameter would. That is how
a function can build functions from code it is given:

```koan
EXPR #(LIFT code :Expression) -> :(FN :{x :Number} -> Number) = #(
  FN :{x :Number} -> Number = code
)
LET inc = (LIFT #(x + 1))
PRINT (inc {x = 4})
```

```text
5
```

A value that is not code is an error where the function is defined. A body
that reads the function's parameters is still written as a quote: bare, as in
`FN :{x :Number} -> Number = (x + 1)`, it would run where the function is
defined, where no parameter is bound, so it is refused before the program
runs.

## What is quoted and what is bare

The built-in forms follow the same rule, so a reader can tell from any call
which of its parts run there:

- A part that runs later, conditionally or never is **quoted**: a function's
  body (`FN :{x :Number} -> Number = #(x)`), unless it
  [names code](#naming-code-as-a-functions-body), an `EXPR` head, an
  operator's symbol (`OP #(+) OVER …`), and an `EVAL`'s
  [`EXCEPT` block](#when-code-is-refused).
- A part that declares, or runs once where it is written, is **bare**: the name
  a `LET` binds, a type expression, and the body of a `MODULE`, a `GROUP` or a
  `USING … SCOPE`.
- A part that names things as data is a **container of quotes**: the arms of a
  [`MATCH`](06-pattern-matching.md), the variants of a
  [`UNION`](05-tagged-unions.md), a `FOR ALL` group, the fields `FROM` projects
  and the members of a [`SIG`](11-modules.md).
- Every other part is an ordinary argument, evaluated before the form runs.

Writing a part the wrong way — an `EXPR` head without its `#`, a `MATCH` whose
arms are not a `#{…}` — is refused before the program runs, with a message
saying how the part is written.

## Quoting each element of a list or dict

Glued to a list or dict literal, `#` quotes every element rather than the
literal as a whole. A parenthesized element is quoted as that group, and any
other element becomes a quote of itself:

```koan
LET names = #[x y]
LET arms = #{Some: (PRINT "got"), None: (PRINT "none")}
```

`names` is the list `[#(x) #(y)]`, and `arms` the dict
`{#(Some): #(PRINT "got"), #(None): #(PRINT "none")}`. A `_` key stays bare, and
in a `MATCH`'s arms it names the default arm. The result is an ordinary list or dict whose
elements happen to be code, which is exactly what the built-in forms above take
where they name things as data.

## What kind of code a quote is

A quote's type says what its body is, as written. The kinds form a tree, each
kind standing in for the one above it:

```text
Code
└─ Block               two or more statements
   └─ Expression       one statement
      ├─ Declaration   #(VAL x :Str), a bodyless head
      │  └─ Binder     #(LET x = 1): a declaration that also binds where it is written
      ├─ Literal       #(42), #("y"), #(#(x))
      ├─ Symbol        one token
      │  ├─ Name       #(y), #(Carrier)
      │  └─ Keyword    #(+), #(NOOP)
      ├─ #(:(LIST OF Number))   a lone type expression
      └─ #(:{x :Number})        a lone record type
```

Every name in the tree but the last two is a type you can write in a slot, so
a parameter typed `:Block` takes any quote of code that could be a body, while
one typed `:Name` takes only a lone name. A kind [needing names](#asking-for-names-a-quote-needs),
such as `:(Block NEEDING #[it])`, lies under the same kind needing more. A parenthesis you write is kept:
`#(y)` is a `Name`, but `#((y))` is an `Expression` whose one part is the group
`(y)`, and `#((LET x = 1))` is an `Expression` rather than a `Binder`.

## Putting code together

`$..xs` inside a quote splices in the code held by the list `xs`. Like `$x`,
it reads `xs` where the quote is written, so a list you compute enters by `LET`
first. Placed among statements, each element adds its statements:

```koan
LET greeting = #(PRINT "hello")
LET farewell = #(PRINT "bye")
LET steps = [greeting, farewell]
LET both = #($..steps)
PRINT both
EVAL both -> Str
```

```text
(PRINT "hello") (PRINT "bye")
hello
bye
```

Beside parts that are not statements, each element becomes one part, wrapped
in parentheses when it holds more than one:

```koan
LET args = [#(1 + 2), #(3)]
PRINT #(f $..args)
```

```text
f (1 + 2) 3
```

Each piece keeps the `$` bindings its own quote gave it, and a binder in one
piece fills a hole in another, as if they had been written together. A
parenthesized group splices the same way wherever it is written, even as a list
literal's element or as a template's brace:

```koan
LET parts = [#(1 + 2)]
PRINT (EVAL #(%"sum {$..parts}") -> Str)
```

```text
sum 3
```

A splice stands only among a quote's parts: an element that is not code is an
error, and so is a splice written straight into a list literal, or anywhere in a
type or a `$(…)`. To spread a list's *value* when the code runs, write `..$xs`
in a list literal inside the quote:

```koan
LET xs = [1 2]
LET q = #([0 ..$xs])
PRINT (EVAL q -> :(LIST OF Number))
```

```text
[0, 1, 2]
```

A hole that `USING` filled keeps its fill wherever the code goes, so no binder
spliced beside it can rebind it:

```koan
LET filled = [(#(PRINT x) USING {x = 1})]
EVAL #((LET x = 2) $..filled) -> Str
```

```text
1
```

## Taking code apart

Code reads like a list of its parts. `code i` is part `i` — a parenthesized
part as the code inside it — `code {from, to}` the code of those parts, and
`LENGTH code` counts them. A read answers a `Result`, as a list's does:

```koan
LET q = #((LET x = 4) (PRINT x) (PRINT 7))
PRINT (LENGTH q)
PRINT (q 1)
PRINT (q {from = 1})
```

```text
3
:(Ok {Error = Never, Ok = :(UNBUILT Expression)})(PRINT x)
:(Ok {Error = Never, Ok = :(UNBUILT Block)})((PRINT x) (PRINT 7))
```

A fragment keeps its `$` bindings, but a name its own code filled is a hole
again once the binder is left behind: the `x` in `PRINT x` above is a hole.

## Building composed code

Spliced and sliced code is **unbuilt**. Its type, such as `:(UNBUILT Block)`,
says its kind but not which `\` names it needs, since only building it can tell
which of them its own binders fill. `EVAL` runs it as it is, but a parameter
that [asks for names](#asking-for-names-a-quote-needs) takes only code known to
need no others. `BUILD` gives the code its exact type as the program runs, and
a `MATCH` then tests for the type the parameter asks for:

```koan
LET stmts = [#(LET x = 4), #(PRINT (x + \y))]
LET s = #($..stmts)
LET take = (FN :{c :(Block NEEDING #[y])} -> Str = #((LET y = 2) (EVAL c -> Str)))
MATCH (BUILD s) WITH #{
  :(Block NEEDING #[y]): (take {c = it})
  _: (PRINT "other")
}
```

```text
6
```

Passing `s` or `BUILD s` straight to `take` is refused before the program runs,
since nothing yet says the code needs only `y`. Without the `BUILD`, `s` takes
the `_` arm, being unbuilt. A written quote is built where the program loads, so `BUILD` of
it, or of code already built, returns it unchanged, and code `USING` returns is
built too. Building code that has an error in it is not an error: the `EVAL`
that runs it reports the error.

## When code is refused

An `EVAL` checks its code as it enters it, before any of the code runs. Code
it refuses there — a name nothing binds, say — stops the program like any
error. Write `EXCEPT #(<block>)` after the `EVAL`'s type, and the block runs in
the `EVAL`'s place instead, its `it` the refusal: a value of the built-in
`Fault`, whose fields you read as any record's:

```koan
LET code = #((PRINT "inside") (PRINT (4 + missing)))
PRINT (EVAL code -> Str EXCEPT #(it.message))
PRINT (EVAL code -> Str EXCEPT #(it.kind))
PRINT (EVAL code -> Str EXCEPT #(it.span))
```

```text
unbound name 'missing'
Unbound
{from = 2, path = [1, 1], to = 3}
```

`inside` is never printed: the block runs only where none of the code has. A
`Fault` holds four fields:

- `message` — what the refusal prints after `error: ` where nothing takes it,
  less the position some refusals lead with;
- `kind` — the refusal's class, one of:
  - `Unbound` — a name nothing binds, or a `\` name the `EVAL` does not offer;
  - `Unfilled` — a keyworded hole the code needs that `USING` did not fill;
  - `Overlap` — definitions in the code that overlap;
  - `Shape` — code written the wrong way, typed wrong where the program
    loaded it, or whose type can never match the `EVAL`'s;
- `file` — the source file the refused part was written in;
- `span` — where the refused part lies in the code: `path` lists the part to
  read at each level, outermost first and counted from `0`, and `from` and
  `to` slice the code reached there, `to` excluded.

`span` is a slice record, so the code read by it gives back the part it
locates, as a `Result`:

```koan
LET code = #((PRINT "inside") (PRINT (4 + missing)))
PRINT (EVAL code -> Str EXCEPT #(MATCH (code it.span) UNDER Result WITH #{
  Ok: (it)
  Error: (#(none))
}))
```

```text
missing
```

The `EVAL … EXCEPT` is either what the code returns or what the block does,
so its type spans both. Once the code starts running, `EXCEPT` takes nothing:
an error raised as it runs stops the program, as any other does. Here the code
is fine, but it runs a second `EVAL`, whose code is not:

```koan
EXPR #(RUN inner :Expression) -> Number = #(EVAL inner -> Number)
LET code = #(
  PRINT "inside"
  $(RUN #("one")))
PRINT (EVAL code -> Number EXCEPT #(0))
```

```text
inside
error: <input>:4:10: this `EVAL`'s code returns Str, which can never satisfy its declared return Number
  in `EVAL` (EVAL inner -> Number) at <input>:1:44
  in :(FN :{inner :Expression} -> Number) (RUN #("one")) at <input>:4:4
  in `EVAL` (EVAL code -> Number EXCEPT #(0)) at <input>:5:7
```

## The sigil must be glued

Each sigil and its opening bracket are a single unit — the `(`, or the `[` or
`{` after a `#`, must come immediately after the sigil, with no space:

```koan
LET action = # (1)
```

```text
error: parse error: expected '(', '[' or '{' after '#', found ' '
```

Next: [Modules](11-modules.md).
