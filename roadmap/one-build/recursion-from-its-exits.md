# A recursion followed from its exits

**Problem.** Where a recursion does more than hand one type round, each of its
names is known by what its arms declare
([instances](../../bindgraph/README.md#instances)), and every arm its declared
types allow counts, reached or not:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
MODULE strs = (LET zero = "a")
MODULE bools = (LET zero = true)
EXPR #(FLIP m :(Counter WITH {Carrier = Number})) -> :(Counter WITH {Carrier = Str}) = #(strs)
EXPR #(FLIP m :(Counter WITH {Carrier = Str})) -> :(Counter WITH {Carrier = Number}) = #(ints)
EXPR #(FLIP m :(Counter WITH {Carrier = Bool})) -> :(Counter WITH {Carrier = Bool}) = #(bools)
EXPR #(STEP n :Number) -> Counter = #(
  MATCH n WITH #{
    0: (ints)
    Number: (FLIP (STEP (n - 1)))
  }
)
EXPR #(SHOW n :Number) -> Str = #("a number")
EXPR #(SHOW s :Str) -> Str = #("a string")
LET two = (STEP 2)
PRINT (MATCH two.zero WITH #{Number: (SHOW it), Str: (SHOW it)})
```

`STEP` leaves its recursion only through `ints`. From there `FLIP` gives `strs`,
and from `strs` it gives `ints`, so `two.zero` is a `Number` or a `Str`. The
bounds also count the `FLIP` over `Bool`, which no call reaches, and no arm
takes a `Bool`.

**Acceptance criteria.**

- `two.zero` above is known to be at most `Number | Str`, and its `MATCH` has an
  arm for every type it may have.
- An arm of a recursion that no exit leads to adds nothing to the bounds of the
  recursion's names.
- Binding more only narrows a name's bounds, over the same generated texts as
  the crate's [law](../../bindgraph/README.md#laws).

**Directions.**

- *How the types are followed — open.* Starting each name of a knot at nothing
  and adding what its arms give until nothing changes finds the reachable types.
  Two such rules, tried on a small model, each let binding more widen a name:
  the names that happen to lie in a knot differ between bindings. Following the
  whole recursion the text lays, rather than the knot a binding closes, is
  untried.
- *Where it lives — open.* In the crate, for every domain, or in koan's. The
  crate holds the knots and the narrowing law. Recommended: the crate.

## Dependencies

**Requires:** none.

