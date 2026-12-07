# Errors

When something goes wrong while a program runs, Koan raises an **error**. An
error is not a value: nothing receives it and carries on. It leaves the
expression that raised it and every call that expression sits in, the parts of
an expression after the one that failed never run, and it stops the program.
It prints its message to standard error, and beneath it the **trace**: one
line per call the error came out of, innermost first, each naming the
function's type, the call as you wrote it, and where the call is. Here `box.p`, a record field declared at a union of
two record types, may hold either, so reading `z` off it is checked as the
program runs:

```koan
EXPR #(BOOM box :{p :(:{x :Number} | :{z :Number})}) -> Number = #(box.p.z + 1)
PRINT "before"
PRINT (BOOM {p = {x = 1}})
PRINT "after"
```

```text
before
error: :{x :Number} has no field z
  in :(FN :{box :{p :(:{x :Number} | :{z :Number})}} -> Number) (BOOM {p = {x = 1}}) at <input>:3:7
```

An error raised outside any call prints no trace line. A call that runs many
times from one place — a function looping through calls to itself — prints one
line with a count, such as `×1000`, rather than a line per call.

Some mistakes need no run to be found. A call that no overload can ever accept,
a field read the record value's type rules out, or a function body that can
never produce its declared return type, is refused when the program loads,
located at its line and column, before anything runs — so `before` is never
printed:

```koan
PRINT "before"
PRINT (1 + "one")
```

```text
error: <input>:2:7: no overload of `_ + _` admits these arguments:
  Str, which can never satisfy Number
```

A parameter declared at a `FOR ALL` name is checked the same way, once for each
call, against the argument the call hands it. Where the program's text fixes
that argument, a body that can never run on it is refused when the program
loads, located in the body, with the call beneath it:

```koan
EXPR #(SHOW n :Number) -> Str = #("number")
EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Str = #(SHOW x)
PRINT "before"
PRINT (TELL "hi")
PRINT "after"
```

```text
error: <input>:2:46: no overload of `SHOW _` admits this argument:
  Str, which can never satisfy Number
  in (TELL "hi") at <input>:4:7
```

A record field declared `Any` says nothing of what it holds, so the program
can hand its value on, print it or build it into a list, but never read it:
reading `z` off `box.p` here is refused when the program loads, and the message
names the read that hid the type:

```koan
EXPR #(GRAB box :{p :Any}) -> Number = #(box.p.z)
PRINT "before"
PRINT (GRAB {p = {x = 1}})
```

```text
error: <input>:1:41: no overload of `ATTR _ _` admits these arguments:
  Any, which can never satisfy Module
  (Any, Identifier), which can never satisfy (Any, Name)
  Any, which can never satisfy Type
  `box.p` at <input>:1:42 is read at a type that hides what it holds
```

So the errors a run raises come from values the program holds at a type wider
than what they are, such as a record field declared at a union. No expression
catches one. A failure your program expects — a read past a list's end, a key
a dict lacks — is no error: it answers a `Result`.

## Result

`Result` is a built-in union with two variants, `Ok` and `Error`, available
without declaring it. Like any union, you reach a variant by projecting it off
the union's name:

```koan
PRINT (Result.Ok 1)
PRINT (Result.Error "boom")
```

```text
:(Ok {Error = Never, Ok = Number})(1)
:(Error {Error = Str, Ok = Never})(boom)
```

And like any union, you take one apart with `MATCH … UNDER`. A read answers a
`Result` you take apart the same way. `UNDER Result` names the union alone, so
each arm's `it` is read off the value's own type: `xs 5` reads a list of
numbers, so the `Ok` arm's `it` is a `Number`:

```koan
LET xs = [1, 2]
PRINT (MATCH (xs 5) UNDER Result WITH #{
  Ok: (it + 1)
  Error: ("no element")
})
```

```text
no element
```

Next: [Quoting and evaluating](10-quoting.md).
