# A `FOR ALL` name bounded from below

A bound a `FOR ALL` name lies above, so a body may return a value it builds at
the name, or hand one to a function typed at the name.

**Problem.** A `FOR ALL` bound caps its name from above alone
([bounds](../../src/elaborate/README.md#what-a-type-expression-is)). A body
that builds a value and returns it at the name needs the name to lie *above*
what it builds, which no bound states:

```koan
EXPR FOR ALL #{Elt: :{size :Number}} #(FRESH x :Elt) -> Elt = #({size = 1})
PRINT (FRESH {size = 5})
PRINT (FRESH {size = 5, width = 2})
```

The body returns a `:{size :Number}`, which lies under `Elt` only where `Elt`
is exactly that type. Under
[a check over a `FOR ALL` name](checks-at-every-binding.md) `FRESH` is refused
at load, and is written without the `FOR ALL`, returning `:{size :Number}`.
A body that hands a value it builds to a function typed at the name needs
the same:

```koan
EXPR FOR ALL #[Elt] #(CALLS f :(FN :{x :Elt} -> Elt)) -> Elt = #(f {x = 1})
PRINT (CALLS (FN :{x :Number} -> Number = #(x)))
PRINT (CALLS (FN :{x :Str} -> Str = #(x)))
```

The body's argument is a `:{x :Number}`, which `f` takes only where `Elt`
lies above `Number`, so the second call is refused inside `CALLS`, a body its
caller did not write. In a body the name already reads as a lexical variable
between two ends
([the node vocabulary](../../lattice/src/types/vocabulary.md#the-node-vocabulary));
a `FOR ALL` name's lower end is always `Never`, and a quantified variable
carries a bound alone.

**Acceptance criteria.**

- A `FOR ALL` group states a bound its name lies above. A call binds the name
  to a type between its two bounds, and a call whose solution lies outside
  them is not admitted.
- `FRESH` above, declaring `Elt` above `:{size :Number}` as well, loads, and
  `FRESH {size = 5}` prints `{size = 1}`.
- `CALLS` above, declaring `Elt` above `Number`, loads. The call at
  `(FN :{x :Number} -> Number = #(x))` prints `1`, and the call at
  `(FN :{x :Str} -> Str = #(x))` is not admitted: the refusal names the call
  and the bound, and no part of `CALLS`'s body.
- A body reads the name between its two bounds: a value of the lower bound's
  type satisfies the name at load.
- A lower bound is closed, names no type variable and lies under the upper
  bound; any other is refused where it is declared.

## Dependencies

How a lower bound is written and what carries it to a call are
[what a group states of its names](group-constraints.md)'s to rule; this item
reaches that ruling through the item below.

**Requires:**

- [A check over a `FOR ALL` name holds at every binding](checks-at-every-binding.md)
  — the refusal a lower bound lifts.

**Unblocks:** none — a leaf.
