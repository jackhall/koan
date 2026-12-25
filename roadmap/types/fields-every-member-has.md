# A field every member of a union bound has

A body reads a field through a `FOR ALL` name bounded by a union where every
member of the union has it.

**Problem.** A body may read `x.n` over `x :Elt` where `Elt`'s bound is a record
type, a newtype over one, or a union of record types. It is refused where the
bound is a union with a newtype among its members, though every type the bound
allows has the field:

```koan
NEWTYPE Pt = :{n :Number}
EXPR FOR ALL #{Elt: :(:{n :Number} | Pt)} #(GO x :Elt) -> Number = #(x.n)
PRINT (GO {n = 1})
PRINT (GO (Pt {n = 2}))
```

```text
error: <input>:2:69: Elt has no field n: its bound :(:{n :Number} | Pt) declares none; a body reads a field only some bindings have through `MATCH … WITH`
```

With `EXPR #(GO x :(:{n :Number} | Pt))` as its head it loads and prints `1`,
then `2`.

**Acceptance criteria.**

- The program above loads and prints `1`, then `2`.
- So does a body under `Elt: :(Pt | Qt)`, a union of two such newtypes.
- With `NEWTYPE Named = :{n :Str}` and `Elt: :(Pt | Named)`, a body returning
  `x.n` at `:(Number | Str)` loads, and one returning it at `Number` is refused
  at load, called or not.
- Under `Elt: :(:{n :Number} | Str)` the read is refused at load, called or
  not, naming `Str`, the member with no `n`.
- `x.n` is refused at load where one member is a record and another a module, as
  it is over a value declared at that union.
- `:(Elt.n)` is refused under a union bound with a newtype member, as
  [the table](../../design/quantified-types.md#what-a-body-may-ask-of-a-for-all-name)
  states: this item changes a value's read, not the spelling.

**Directions.**

- *Whether the read loads — decided.* It does, where every member has the field.
- *What the read's type is — open.* (1) The union of what the members declare
  the field at. (2) A name each binding narrows, as a record bound's
  `(FIELD n OF Elt)` does. Recommended: the first, since no spelling names the
  second while `:(Elt.n)` is refused.

## Dependencies

**Requires:**

- [Elaboration builds the graph](../one-build/elaborate-into-the-graph.md) —
  one rule for a field read, over a name and over a union alike.

**Unblocks:** none — a leaf.
