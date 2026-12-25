# Errors

Koan finds a mistake in a program's types before the program runs, and refuses
the program: it prints one message, located at its line and column, and nothing
in the program happens. Here `before` is never printed:

```koan
PRINT "before"
PRINT (1 + "one")
```

```text
error: <input>:2:7: no overload of `_ + _` admits these arguments:
  Str, which can never satisfy Number
```

## A body is checked for everything it may be given

A function is checked where it is defined, against every value its parameters'
types allow, and not only against the calls the program makes. Here `box.p` may
hold either of two record types, and one of them has no field `z`, so `GRAB` is
refused, called or not:

```koan
EXPR #(GRAB box :{p :(:{x :Number} | :{z :Number})}) -> Number = #(box.p.z)
```

```text
error: <input>:1:67: :(:{x :Number} | :{z :Number}) may have no field z; read it through a `MATCH`
```

A [`MATCH`](06-pattern-matching.md) tells the two apart:

```koan
EXPR #(GRAB box :{p :(:{x :Number} | :{z :Number})}) -> Number = #(
  MATCH box.p WITH #{
    :(:{x :Number}): (it.x),
    :(:{z :Number}): (it.z)
  }
)
PRINT (GRAB {p = {x = 1}})
PRINT (GRAB {p = {z = 2}})
```

```text
1
2
```

A parameter declared at a `FOR ALL` name may be given anything, so a body may
only do with it what works for anything. `SHOW` below takes a `Number`, and
`TELL` promises to take any value, so `TELL` is refused:

```koan
EXPR #(SHOW n :Number) -> Str = #("number")
EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Str = #(SHOW x)
```

```text
error: <input>:2:46: no overload of `SHOW _` admits this argument:
  Elt, which may not satisfy Number
```

A bound on the name says what the body needs. `TELL` then loads, and a call
that breaks the bound is the one refused:

```koan
EXPR #(SHOW n :Number) -> Str = #("number")
EXPR FOR ALL #{Elt: Number} #(TELL x :Elt) -> Str = #(SHOW x)
PRINT "before"
PRINT (TELL "hi")
```

```text
error: <input>:4:7: no overload of `TELL _` admits this argument:
  Str, which can never satisfy :(EXPR FOR ALL #{Elt: Number} #(TELL _ :Elt) -> Str)
```

A record field declared `Any` says nothing of what it holds, so the program
can hand its value on, print it or build it into a list, but never read it:
reading `z` off `box.p` here is refused, and the message names the read that hid
the type:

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

## Errors while a program runs

What koan cannot check ahead is code a program is only handed as it runs. An
[`EVAL`](10-quoting.md) checks the code it is given as it enters it, and code it
refuses is an **error**. An error is not a value: nothing receives it and
carries on. It leaves the expression that raised it and every call that
expression sits in, the parts of an expression after the one that failed never
run, and it stops the program. It prints its message to standard error, and
beneath it the **trace**: one line per call the error came out of, innermost
first, each naming the function's type, the call as you wrote it, and where the
call is:

```koan
EXPR #(RUN code :Expression) -> Number = #(EVAL code -> Number)
PRINT "before"
PRINT (RUN #(LENGTH 5))
PRINT "after"
```

```text
before
error: <input>:3:13: no overload of `LENGTH _` admits this argument:
  Number, which can never satisfy :(LIST OF Any)
  Number, which can never satisfy :(MAP Any -> Any)
  Number, which can never satisfy Str
  Number, which can never satisfy Code
  in :(FN :{code :Expression} -> Number) (RUN #(LENGTH 5)) at <input>:3:7
```

A call that runs many times from one place — a function looping through calls to
itself — prints one line with a count, such as `×1000`, rather than a line per
call. An `EVAL` can take the refusal of its own code with
[`EXCEPT`](10-quoting.md#when-code-is-refused); nothing else catches an error.

A failure your program expects — a read past a list's end, a key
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
