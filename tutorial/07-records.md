# Records

A record value holds named, typed fields; its record type is the product type
to the tagged union's sum type. You declare a named record type with
`NEWTYPE`, giving it a record representation:

```koan
NEWTYPE Point = :{x :Number, y :Number}
LET p = (Point {x = 3, y = 4})
PRINT p
```

```text
Point({x = 3, y = 4})
```

`NEWTYPE <Name> = :{<fields>}` declares the type; each field is `name :Type`
inside the `:{...}` schema. You construct a value by calling the type with a
**record literal** — braces with `field = value` pairs (note the `=`, which is
what distinguishes a record literal from a [dictionary](02-values-and-types.md#dictionaries)
literal's `:`). Fields are matched by name, so their order is free:

```koan
NEWTYPE Point = :{x :Number, y :Number}
PRINT (Point {y = 4, x = 3})
```

```text
Point({x = 3, y = 4})
```

Notice the printed order: a record value's fields are stored and rendered
**sorted by field name**, whatever order you wrote them in. Nothing in the
language reads field position, so this only ever shows up in output — two record
values with the same fields print the same way, and comparing them ignores order
either way.

Bare identifiers on the value side resolve through scope like anywhere else, so
you can build a record value from existing names:

```koan
NEWTYPE Point = :{x :Number, y :Number}
LET vx = 7
LET vy = 11
PRINT (Point {x = vx, y = vy})
```

```text
Point({x = 7, y = 11})
```

## Reading fields

The `.` operator reads a field off a record value, and chains:

```koan
NEWTYPE Point = :{x :Number, y :Number}
NEWTYPE Segment = :{start :Point, finish :Point}
LET a = (Point {x = 1, y = 2})
LET b = (Point {x = 3, y = 4})
LET seg = (Segment {start = a, finish = b})
PRINT seg.finish.x
```

```text
3
```

`.` must read off a name or a sub-expression result, not directly off a literal
— write `LET n = 5` then `n.x` rather than `(5).x`, which is a parse error.
Reading a field a record value doesn't have is an error that names the type,
found before the program runs:

```koan
NEWTYPE Point = :{x :Number, y :Number}
LET p = (Point {x = 3, y = 4})
p.w
```

```text
error: <input>:3:1: Point has no field w
```

## Reading a field named at runtime

`.` needs the field name spelled out. When the name is only known at runtime,
write the read out longhand as `ATTR <value> <name>` and give it the name as
code — a [quoted](10-quoting.md) name:

```koan
NEWTYPE Point = :{x :Number, y :Number}
LET p = (Point {x = 3, y = 4})
LET which = #(y)
PRINT (ATTR p (which))
```

```text
4
```

A quoted name works the same way — `ATTR p #(x)` reads the same field `p.x`
does. A bare name in that position is always the *field's* name, never a
variable holding one, even when both spellings exist:

```koan
NEWTYPE Point = :{x :Number, y :Number}
LET p = (Point {x = 3, y = 4})
LET x = #(y)
PRINT p.x
```

```text
3
```

`p.x` reads the field `x` and ignores the binding `x` entirely; to go through
the binding you have to ask for it, with `ATTR p (x)`. Modules answer a computed
name too, out of their own bindings:

```koan
MODULE m = (LET x = 7)
LET which = #(x)
PRINT (ATTR m (which))
```

```text
7
```

## Required fields and extra fields

A record type names the fields a value must have. Leaving one out is an error at
construction, as is giving a field the wrong type — and the message shows the
whole expected and actual record shape:

```koan
NEWTYPE Point = :{x :Number, y :Number}
Point {x = 3}
```

```text
error: <input>:2:1: Point cannot wrap :{x :Number}: its representation is :{x :Number y :Number}
```

```koan
NEWTYPE Point = :{x :Number, y :Number}
Point {x = "oops", y = 4}
```

```text
error: <input>:2:1: Point cannot wrap :{x :Str y :Number}: its representation is :{x :Number y :Number}
```

The required fields are a *minimum*, though — a record value with **more**
fields than the representation names still constructs a `Point`. This is *width
subtyping*: a wider record value (more fields) stands in wherever a narrower one
is expected. The `Point` shows only the fields its representation names, so the
extra one is out of reach, both when printed and when read:

```koan
NEWTYPE Point = :{x :Number, y :Number}
LET p = (Point {x = 3, y = 4, z = 5})
PRINT p
```

```text
Point({x = 3, y = 4})
```

```koan
NEWTYPE Point = :{x :Number, y :Number}
LET p = (Point {x = 3, y = 4, z = 5})
PRINT p.z
```

```text
error: <input>:3:7: Point has no field z
```

## Record values in a container

A list or dict can hold record values of different widths. Each keeps every
field it was written with, and a record value that lacks a field another one
there has reads that field as `null`:

```koan
PRINT [{x = 1, y = 2}, {x = 3}]
PRINT ([{x = 1, y = 2}, {x = 3}] == [{x = 1, y = 2}, {x = 3, y = null}])
```

```text
[{x = 1, y = 2}, {x = 3, y = null}]
true
```

The list's element type keeps both shapes,
`:({x :Number, y :Number} | {x :Number, y :Null})`, so a parameter typed
`:(LIST OF :{x :Number})` still takes the list, and reads each element at
`:{x :Number}`.

## Record types and dispatch

A function parameter can be typed with a record schema `:{...}` directly, and it
matches any record value that has at least those fields. A record literal also
stands on its own as an anonymous record value, which prints with its fields:

```koan
LET person = {name = "ada", age = 36}
PRINT person
```

```text
{age = 36, name = ada}
```

`.` reads a field off any record value, anonymous ones included — no `NEWTYPE`
declaration required:

```koan
LET person = {name = "ada", age = 36}
PRINT person.name
PRINT person.age
```

```text
ada
36
```

Naming a field the record value's type doesn't carry refuses the program when
it loads, naming the field and that type:

```koan
LET person = {name = "ada", age = 36}
PRINT person.email
```

```text
error: <input>:2:7: :{name :Str age :Number} has no field email
```

Width subtyping has a cost in dispatch: a wide record value can satisfy two
different field-subset schemas at once, with neither more specific, so a call is
ambiguous. Here the ambiguity is certain from the types alone, so the program
refuses to load, naming where the call is written:

```koan
EXPR #(PICK r :{x :Number, y :Str}) -> Str = #("got xy")
EXPR #(PICK r :{x :Number, z :Str}) -> Str = #("got xz")
LET both = {x = 1, y = "a", z = "b"}
PICK both
```

```text
error: <input>:4:1: ambiguous call of `PICK _`: 2 overloads admit (:{x :Number y :Str z :Str}) and none ranks first
```

`#[<fields>] FROM <record>` resolves this by *projecting* a record value to
exactly the named fields — a list of quoted names, so `#[x y]` — narrowing the
type the dispatcher sees so just one overload matches:

```koan
EXPR #(PICK r :{x :Number, y :Str}) -> Str = #("got xy")
EXPR #(PICK r :{x :Number, z :Str}) -> Str = #("got xz")
LET both = {x = 1, y = "a", z = "b"}
PRINT (PICK (#[x y] FROM both))
```

```text
got xy
```

The projection narrows the *type*, not the stored value — the other fields are
still physically there, just invisible through the projected view. The narrowed
type is the whole surface of the view, so a dropped field is out of reach of
printing and field reads as well as of dispatch:

```koan
LET both = {x = 1, y = "a", z = "b"}
LET view = (#[x y] FROM both)
PRINT view
PRINT view.y
```

```text
{x = 1, y = a}
a
```

Reading `view.z` refuses the program when it loads, just as `person.email` did:

```koan
LET both = {x = 1, y = "a", z = "b"}
LET view = (#[x y] FROM both)
PRINT view.z
```

```text
error: <input>:3:7: :{x :Number y :Str} has no field z
```

When you bind a projection, wrap the whole right-hand side:
`LET v = (#[x y] FROM both)`.

Next: [Newtypes](08-newtypes.md).
