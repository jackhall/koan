# A function member read off a `FOR ALL` name is one its signature declares

A body reads a module's function at the type the name's bound declares it at,
whatever function the module holds.

**Problem.** A module fits a signature with a more general function than the
signature asks for, so over `Elt: Has` the load does not know which kind `m.f`
is. It refuses the body:

```koan
SIG Has = #[(VAL f :(FN :{x :Number} -> Number))]
MODULE plain = (LET f = (FN :{x :Number} -> Number = #(x + 1)))
MODULE generic = (LET f = (FN FOR ALL #[Same] :{x :Same} -> Same = #(x)))
EXPR FOR ALL #{Elt: Has} #(GO m :Elt) -> Number = #(m.f {x = 3})
PRINT (GO plain)
PRINT (GO generic)
```

```text
error: <input>:4:52: Any may not be read by :{x :Number}
```

With `m :Has` in place of `m :Elt` the program loads and prints `4`, then `3`,
since a call types its argument at `Has`, which makes the quantified `f` the
function `Has` declares. A module passed at `Elt` keeps its own type, and its
own `f`.

**Acceptance criteria.**

- The program above loads and prints `4`, then `3`.
- So does each body that uses `m.f` as a value: `LET g :(FN :{x :Number} -> Number) = m.f`
  before `g {x = 3}`, `m.f` handed to a slot of that type, and
  `EXPR FOR ALL #{Elt: Has} #(TAKE m :Elt) -> :(FN :{x :Number} -> Number) = #(m.f)`.
- So does a body that reads `f` off a member the bound declares, `m.k.f` over
  `SIG Outer FOR ALL #{Inner: Has} = #[(VAL k :Inner)]`, and one that holds the
  module in a `LET`, a record, a `MATCH` or a `MODULE` body first.
- So does a body over a signature that declares `f` at a head parameter
  bounded by the function type, `SIG Held FOR ALL #{Car: :(FN :{x :Number} -> Number)} = #[(VAL f :Car)]`.
- `m.f {x = "a"}` is refused at load, called or not, over either module.
- A body returning `m` hands back the caller's module: `(ID generic).f {x = "a"}`
  over `EXPR FOR ALL #{Elt: Has} #(ID m :Elt) -> Elt = #(m)` gives `"a"`.
- No call decides whether such a read has an instance: the graph lays no
  question for one.

**Directions.**

- *What the read's type is — decided.* The type the bound declares the member
  at, for every module the bound allows.
- *Where the instance is made — open.* (1) At the read, as a quantified
  function is made one wherever a function type is wanted of it: the read asks
  for the bound's type, which every module fitting the bound has an instance
  at. (2) At the call, by typing the argument at the bound. That changes what
  `ID` hands back, which the criterion above rules out. Recommended: the first.

## Dependencies

**Requires:**

- [Elaboration builds the graph](../one-build/elaborate-into-the-graph.md) —
  one rule for a member read, however the module is held.

**Unblocks:** none — a leaf.
