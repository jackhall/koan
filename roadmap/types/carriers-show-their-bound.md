# A carrier lies under its declared bound

An opaque view whose members may be used as its signature's bound allows.

**Problem.** A body over `m :Counter` may use `m.zero` as the bound `Counter`
puts on `Carrier` allows, and an opaque view is refused there, because its
carrier lies under `Any` alone
([`order.rs`](../../lattice/src/types/order.rs)):

```koan
SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
PRINT (USE ints)
PRINT (USE (ints :| Counter))
```

```text
error: <input>:4:37: no overload of `NEEDS _` admits this argument:
  Carrier, which can never satisfy Number
  in (USE (ints :| Counter)) at <input>:6:7
```

Under a `FOR ALL` name the program starts and stops later, since the body is
judged at the bound and the view given for the name lies outside it:

```koan
SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #{Elt: Counter} #(NEXT m :Elt) -> Number = #(m.zero + 1)
PRINT "start"
PRINT (NEXT (ints :| Counter))
```

```text
start
error: no overload of `_ + _` admits (Carrier, Number)
```

The caller passed a module that fits `Counter`, and is refused inside a body it
did not write. The lattice reads a carrier's bound in one place, where a type is
checked against an asked head parameter's bound (`within_head_bound` in
[`unify.rs`](../../lattice/src/types/unify.rs)).

**Acceptance criteria.**

- The program above loads and prints `0` twice. Without the bound on `Carrier`,
  `USE` is refused where it is written.
- The program over `Elt: Counter` above prints `start`, then `1`. So it does
  with the body `(LET q = m) (q.zero + 1)`, and with the body `m.zero` it prints
  `start`, then `0`.
- `(ints :| Counter).zero + 1` is `1`. A view's member declared
  `(VAL succ :(FN :{x :Carrier} -> Carrier))` still refuses `{x = 5}`.
- `EXPR FOR ALL #{Cr: Number} #(STEP m :(Counter WITH {Carrier = Cr})) -> Number = #(m.zero)`
  takes an opaque view of `Counter`.
- A carrier lies under its declared bound and everything above it, and above
  only itself and `Never`. An offered signature's unpinned parameter takes the
  same rule, and `within_head_bound` is gone.
- `Carrier | Number | Str` and `Number | Str` are one handle where `Carrier` is
  bounded by `Number | Str`, and `Carrier & (Number | Str)` is `Carrier`.
- The order's, `join`'s, `meet`'s and *fits*' laws hold over generated carriers
  whose bounds are drawn, unions among them. A law stating the rule above stands
  in place of `a_carrier_lies_under_any_alone`.
- The [tutorial](../../tutorial/12-functors.md)'s bounded view prints its output
  there, and `tools/verify_snippets.py` checks it.

**Directions.**

- *Whether a view shows its signature's bound — decided.* It does. A signature
  that means to hide the bound declares none.
- *Whether a carrier is read as its bound — decided.* Never: it lies under the
  bound, and the bound does not lie under it.
- *What a `MATCH` learns under a union bound — open.* With `Carrier` bounded by
  `Number | Str`, `MATCH m.zero WITH #{Number: (it), Str: (LENGTH it)}` covers
  its scrutinee, and tells a reader which of the two the view hides. Either it
  loads, as it does over a `FOR ALL` name so bounded, or a carrier is never
  narrowed. Recommended: it loads, since a body over `m :Counter` is written
  without knowing whether it is handed a view.
- *A carrier's value under a union — open.* A value passed to a place at the
  bound is retyped there, which leaves no carrier in its type. Under a union a
  value keeps its own variant, so a list typed over a carrier may keep that type
  under a union whose type names none, and
  [porosity](../../design/type-tiers.md#porosity) would miss it. Either the
  retype restamps at the member it lies under, or such a union is porous.

## Dependencies

**Requires:**

- [A view hides by type alone](views-hide-by-type.md) — a carrier's value that
  is the source's own, with no seal to take off.

**Unblocks:** none — a leaf.
