# A view hides by type alone

An opaque view whose barrier is its types, with no member rebuilt as the
program runs.

**Problem.** A `:|` view rebuilds each member declared at a hidden head
parameter where the view is built
([members are born coerced](../../src/knot/module/README.md#members-are-born-coerced);
`coerce` in [`coerce.rs`](../../src/knot/module/coerce.rs)). It seals a scalar
under the view's carrier (`Carrier(0)`), rebuilds a list element by element,
and puts a barrier node in front of a function member. The run needs the seal
only because it still reads types off values wherever the load leaves a
judgement open: a raw `0` where the load holds a carrier would read as
`Number`. A value read at `Any` is already hidden by its type alone: it is held
and never read, and the run is unchanged
([opaque values](../../design/gradual-typing.md)).

Six shapes reach no rebuilding arm, and the view refuses them where it is
built, though a header (`:!`) carries the first three:

```koan
NEWTYPE Node = :{value :Number, peers :(LIST OF Node)}
SIG Graph FOR ALL #[Carrier] = #[(VAL peers :(LIST OF Carrier))]
MODULE m = (
  (LET peers = [(Node {value = 1, peers = peers})])
)
PRINT (m :! Graph).peers
PRINT (m :| Graph).peers
```

prints `@0 = [Node({peers = @0, value = 1})]`, then refuses: `member peers
cannot take its view's type: nothing carries a value of its shape across the
view`. A list that is a knot's data node is a knot member, which the list arm
does not open (`a_cyclic_data_member_refuses_the_barrier`).

```koan
UNION (Elem -> Option) = #{Some: Elem, None: Null}
SIG Maybe FOR ALL #[Carrier] = #[(VAL found :(Option {Elem = Carrier}))]
MODULE m = (
  (LET found = (Option.Some 1))
)
PRINT (m :! Maybe).found
PRINT (m :| Maybe).found
```

prints `:(Some {Elem = Number})(1)`, then refuses the same way: no arm rebuilds
a family application over a hidden parameter.

The third is a dict whose key type names a hidden parameter. The view keeps a
dict's keys as the module's own scalars, so a raw key would read through it,
and it is refused instead:

```koan
SIG Table FOR ALL #[Carrier] = #[(VAL table :(MAP Carrier -> Number)) (VAL k :Carrier)]
MODULE m = (
  (LET Carrier = Number)
  (LET table = {1: 10, 2: 20})
  (LET k = 1)
)
PRINT (m :! Table).table
LET v = (m :| Table)
```

prints `{1: 10, 2: 20}`, then refuses the same way.

The last three hold a nested module whose signature leaves a head parameter
of its own unpinned, which the view views, where no arm reaches it: inside a
family application, a meet, or a quantified function's return:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0))
UNION (Elem -> Option) = #{Some: Elem, None: Null}
SIG Maybe = #[(VAL found :(Option {Elem = Counter}))]
MODULE m = ((LET found = (Option.Some ints)))
PRINT (m :| Maybe).found
```

refuses the same way, and so do a slot declared `(Counter & Named)` and one
declared `(FN FOR ALL #[Elt] :{x :Elt} -> :{got :Elt, c :Counter})`.

A view that hides nothing is not a view at all as the program runs: a view's
nested module member whose signature leaves no head parameter unpinned is the
underlying member retyped, where
[carriers and paths](../../design/modules.md#carriers-and-paths) makes every
nested module member a view. Two modules cross a view unsealed for that
reason. One sits inside a signature's members: under

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Outer = #[(VAL inner :Counter)]
SIG Top = #[(VAL o :Outer)]
MODULE ints = ((LET zero = 0))
MODULE outer = ((LET inner = ints))
MODULE top = ((LET o = outer))
PRINT (top :| Top).o.inner.zero
PRINT (outer :| Outer).inner.zero
```

`Outer` hides nothing, so `o` is `outer` retyped and the first line prints
`0`, where the second prints `Carrier(0)`. Viewing `o` needs a rule that
enters a signature's members to find `inner`; three rules enter a signature
today ([unary walks](../../lattice/src/types/README.md)). The other is a module
a view's function member hands to a callback's parameter:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Feeder = #[(VAL feed :(FN :{sink :(FN :{c :Counter} -> Str)} -> Str))]
MODULE ints = ((LET zero = 0))
MODULE f = ((LET feed = (FN :{sink :(FN :{c :Counter} -> Str)} -> Str = #(sink {c = ints}))))
LET v = (f :| Feeder)
v.feed {sink = (FN :{c :Counter} -> Str = #(PRINT c.zero))}
```

prints `0`: `c` crosses the barrier inward, as a parameter does, where a
module a function member returns crosses outward and is viewed.

**Acceptance criteria.**

- No value is rebuilt or sealed where a view is built or a member is read
  through one: a view is a header over its module, carrying the view's
  signature with a carrier at each hidden parameter, and the load holds each
  member read through it at the member's type under the view.
- The six shapes build their views. `(m :| Graph).peers` is typed
  `:(LIST OF <carrier>)`, and no slot but one naming the carrier takes an
  element of it; `(m :| Maybe).found`, the dict and the three nested modules
  alike.
- A view's nested module member is a view of the underlying's member, whether
  or not its signature leaves a head parameter unpinned, and so is a module
  inside a signature's members or handed to a callback's parameter: over the
  `Top` and `Feeder` programs above, the load holds `zero` at a carrier.
- A frame called through a view's function member tails as any frame does.
- A program that faults at run today only because of a seal is refused at
  load. This prints `start` and then faults with `Carrier, which can never
  satisfy Number`:

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  MODULE ints = ((LET zero = 0))
  EXPR #(USE m :Counter) -> Number = #(m.zero + 1)
  EXPR #(VIA g :Counter) -> Number = #(USE (g :| Counter))
  PRINT "start"
  PRINT (VIA ints)
  ```

  and so does an `EVAL` whose code adds `1` to a name bound to `v.zero` over
  `LET v = (ints :| Counter)`.

**Directions.**

- *What a union's tag tells of a carrier value — open.* A value held at a
  carrier keeps its own representation, so a union holding a carrier member
  and its source's type tells them apart only by a tag
  (`LET mixed = [v.zero, 1]`, read through `MATCH`). Either the load refuses
  whatever narrows a union with a carrier member, or a carrier value is tagged
  where it enters a union.
- *What `PRINT` shows of a carrier value — open.* What the value holds (`0`),
  as a value read at `Any` prints, or the type its site holds it at
  (`Carrier(0)`), handed over as a site answer. The tutorial shows
  `Carrier(5)`.
- *A dict keyed by a carrier — open.* `MAP` is covariant in its key, so
  `:(MAP Carrier -> Number)` passes a `:(MAP Any -> Number)` slot, where a raw
  key reads it. Either a lookup through a key type read at `Any` is refused at
  load, as a comparison with an opaque value is, or a dict type is invariant
  in its key, which changes `lattice/src/types`.
- *A carrier value and the load's ends — open.* A value held at a carrier is
  the source's raw value, which lies within the load's ends only by the
  exemption a value read at `Any` takes. Either a carrier takes that
  exemption, or the run keeps a stamp of the carrier on the value.

## Dependencies

The pick among a union's members is
[splitting a small union](../one-build/small-unions-split.md)'s, which the
union's-tag direction touches. The coerced members this removes are one of the
sources
[a view nested at load](../one-build/opaque-views-nested-at-load.md) counts.

**Requires:**

- [A module passed through a view](../one-build/views-traced.md) — a view's
  judgement made at load.
- [A module passed through a member of a view or of a body that captures](../one-build/view-members-traced.md)
  — a member read past a view, typed at load.
- [A callee read by a member path or a call's result](../one-build/callees-read-by-path.md)
  — a view's function member followed at load.
- [A module passed through a nominal value](../one-build/nominal-values-traced.md)
  — a view's value held in a record or variant, typed at load.
- [A module read out of a nominal parameter](../one-build/nominal-parameters-traced.md)
  — a view read back out of a record or union parameter.
- [An `EVAL` types its code before it runs](../one-build/eval-typed-at-entry.md)
  — the one typing left as the program runs.
- [A check over a `FOR ALL` name holds at every binding](checks-at-every-binding.md)
  — no check left to a value.

**Unblocks:** none — a leaf.
