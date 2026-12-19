# A module read out of a nominal parameter

A module read out of a record or union parameter, typed at load as its `LET`
spelling is, and a call's mapping written past the parameter to it.

**Problem.** A content tree's leaf is load content or a name of a body
([the load and the run](../../design/modules.md#the-load-and-the-run)), and only a type
name or a module binder is a name of the graph
([what a bind site binds](../../design/binding-graph.md#what-a-bind-site-binds)):
a record or union parameter binds none, and a record value is not load
content. So a call that reads a module out of such a parameter maps nothing:
a run cell makes its callee's instance, and a refusal under it faults at run.
In this program, which prints `14`, `(CARRIER xs.head)` is such a call:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]
MODULE ints = ((LET zero = 0) (LET succ = (FN :{x :Number} -> Number = #(x + 1))))
NEWTYPE Chain = :{head :Counter, tail :(Chain | Null)}
EXPR #(CARRIER m :Counter) -> Number = #((LET v = (m :| Counter)) (7))
EXPR #(COUNT xs :Null) -> Number = #(0)
EXPR #(COUNT xs :Chain) -> Number = #((CARRIER xs.head) + (COUNT xs.tail))
LET two = (Chain {head = ints, tail = (Chain {head = ints, tail = null})})
PRINT (COUNT two)
```

And this one prints `start` before it refuses, though its text fixes the
module `USE` takes:

```koan
SIG Holder FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE strs = ((LET zero = "a"))
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Holder) -> Number = #(NEEDS m.zero)
EXPR #(GO rr :{c :Holder}) -> Number = #(USE rr.c)
PRINT "start"
PRINT (GO {c = strs})
```

A union parameter read through a `MATCH … UNDER` arm maps nothing either:
the load reduces an arm node only over a building node, so this prints
`start` before it refuses, under the family `Option` and under
`:(Option {Elem = Holder})` alike:

```koan
SIG Holder FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE strs = ((LET zero = "a"))
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Holder) -> Number = #(NEEDS m.zero)
UNION (Elem -> Option) = #{Some: Elem, None: Null}
EXPR #(GO o :(Option {Elem = Holder})) -> Number = #(
  MATCH o UNDER Option WITH #{Some: (USE it), None: (0)}
)
PRINT "start"
PRINT (GO (Option.Some strs))
```

A module read through a record's field is not typed exactly either. A field
read is not [pinned at its paths](../../src/dispatch/README.md#static-types)
(`module_chain` in [the walk's paths](../../src/dispatch/walk/paths.rs)), so
a pin over a callable's own variable never solves against it, and this is
refused at load (`no overload of ECHO _ admits this argument`):

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR FOR ALL #[Cr] #(ECHO elem :(Counter WITH {Carrier = Cr})) -> Cr = #(elem.zero)
MODULE ints = ((LET zero = 0))
EXPR #(GO rr :{c :Counter}) -> Number = #(ECHO rr.c)
PRINT (GO {c = ints})
```

A newtype parameter's field is read the same way: with
`NEWTYPE Hop = :{c :Counter}`, `EXPR #(GO h :Hop) -> Number = #(ECHO h.c)` is
refused at load too.

A path written through a newtype parameter's field does not bind at run. The
frame reads what a record's fields pin off the record value
(`Seen::path_type` in [surface.rs](../../src/values/surface.rs)), so a written
`:(rr.c.Carrier)` binds, but it does not read through a tagged value: with
`h :Hop`, a written `:(h.c.Carrier)` faults at run with
`` `Carrier` names no binding visible here ``, and a build with debug
assertions panics. With `(LET i = h.c)` first, `:(i.Carrier)` binds.

**Acceptance criteria.**

- In the first program, the load makes `CARRIER`'s instance for
  `(CARRIER xs.head)`, and the instances `CARRIER`'s other callers reach are
  unchanged.
- The second program refuses the load and prints nothing.
- The `MATCH … UNDER` program refuses the load and prints nothing, under
  `UNDER Option` and under `UNDER :(Option {Elem = Holder})`.
- `PRINT (GO {c = ints})` over `ECHO rr.c` above prints `0`, decided at load,
  as does `ECHO h.c` over a newtype parameter `h :Hop`, and a written
  `:(rr.c.Carrier)` and `:(h.c.Carrier)` each bind at run.
- The property laws hold unchanged
  ([properties](../../src/build/README.md#properties)).

**Directions.**

- *What the parameter binds — open.* A record or union parameter binds a
  name for the content of the module parts its sites read, a projection
  rather than its whole digest; or a record or union value built over load
  content becomes load content, named by its digest. Recommended: the
  projection, since a bind site then files a view only on what its
  questions read.
- *A path through a record's field — decided.* The run's path binding steps
  through a record's field as it does a module's member, as a path through a
  record value to a type it holds does
  ([types held in record values](../types/types-in-records.md)). The field
  read is no bind site of its own: it is rooted at what the parameter binds
  for that part.

## Dependencies

The edge below is for a decision that item makes: what a building node's name
is bound to, ruled with whether a derived tree is answered by an evaluation
([what the tracing items wait on](README.md#what-the-tracing-items-wait-on)).
What the parameter binds is that question asked of the same record value.
Where a derived tree stays the domain's, this item needs the ruling alone and
the edge goes.

**Requires:**

- [Every derived name is a name of the graph](../one-build/derived-names-in-the-graph.md)
  — rules whether a derived tree is answered by an evaluation.

**Unblocks:**

- [A view hides by type alone](../types/views-hide-by-type.md) — a view's barrier made of its types alone.
- [Every path class is a name of the graph](../one-build/path-classes-in-the-graph.md)
  — what a nominal parameter binds.
