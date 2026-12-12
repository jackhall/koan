# Design

The designs no single module owns, and the decisions that cross more than one
of them and are not yet made.

- [Gradual typing](gradual-typing.md) follows a type from its declaration,
  through the load, to a call.
- [Quantified types](quantified-types.md) says where a `FOR ALL` may be
  written and what a body may ask of its name.
- [Modules](modules.md) says what a module's types are, when two are one, and
  how the load reads a module off the text.
- [The binding graph](binding-graph.md) says which bind site owns each
  decision and how one is reached through a call.
- [Type tiers](type-tiers.md) says where a type the run builds lives.
- [Build storage](build-storage.md) says where the work of deciding a program
  rests, and what an image writes of it.

## Open cross-cutting decisions

A cross-cutting decision is one question that several
[roadmap](../roadmap/README.md) items ask in different words. Made once, it
closes a direction in each; made item by item, it risks two answers. Each
entry names the directions it closes, what bounds the answer, the options with
their consequences, and a recommendation. A decision that is made leaves this
list, and the design doc that owns it states it.

### How a `FOR ALL` group writes a constraint

**Asked by** [what a group states of its names](../roadmap/types/group-constraints.md)
(how a constraint is written),
[a name bounded from below](../roadmap/types/bounds-from-below.md) (how a
lower bound is written, which that item leaves to this decision) and
[families as parameters](../roadmap/features/families-as-parameters.md) (the
dict spelling).

A group declares its names in a list, `#[Elt Key]`, or maps each to one closed
upper bound in a dict:

```koan
EXPR FOR ALL #{Elt: :{size :Number}} #(GROW x :Elt) -> Elt = #(x)
```

**What the spelling has to carry.** The graph asks three kinds of question of
a name ([what a bind site binds](binding-graph.md#what-a-bind-site-binds)):
whether it lies under a type, whether it lies above one, and whether it shares
a value with one. Each is asked against a closed type or against another name
of the group, which gives the constraints a check could be refused for want
of:

| the name | against a closed type | against another name of the group |
|---|---|---|
| lies under | the bound a dict writes today | `Sub` under `Super` |
| lies above | a bound from below | the same relation, read from the other name |
| shares no value with | a name kept apart from what a builtin takes | `Elt` apart from `Key` |

Two more are no kind of question: a shape with its pieces left open, and a
closed set ([below](#a-closed-set-of-bindings)). A family variable is declared
in the group and takes no bound. A use some candidate admits is no constraint:
a program passes a signature as a module.

**What bounds the answer.**

- A dict keys on one name, so a relation between two names has no one key to
  sit under.
- A bound is closed ([limits](quantified-types.md#limits)). A constraint that
  names another name of the group changes that, and so does a second bound
  kept beside the first: either the
  [type lattice](../lattice/src/types/README.md) or what a scheme's identity
  is.
- A dict entry's key is a name. A family variable's entry would be keyed by
  its declarator, `(Type -> Wrap)`.

**Options.** The keywords are the designer's; what can be weighed first is
where a constraint sits.

1. *One entry per name, its value widened* from one bound to the clauses that
   constrain that name. A name is read in one place. A relation sits under
   one of its two names, and an entry may name a name declared after it.
2. *The dict stays name to upper bound, and every other constraint is a
   clause after the group.* No program written today changes. A name is read
   in two places.
3. *A list of statements about names*, the dict its shorthand for a group
   that states upper bounds alone, as the list is for a group that states
   none. One spelling carries every cell of the table.

**Recommendation.** Rule where a constraint sits, measured against the table,
before any keyword. Families as parameters needs only the list spelling,
`#[Elt (Type -> Wrap)]`, and is ready to start; it ships without a dict
spelling of its own and leaves the dict to this decision.

### A closed set of bindings

**Asked by** [what a group states of its names](../roadmap/types/group-constraints.md)
(a closed set) and [a check settled arm by arm](../roadmap/types/checks-by-arm.md)
(what taking an arm says of a name).

`Elt: :(Number | Str)` admits the union itself as a binding, so the load
cannot judge a body once per member:

```koan
EXPR #(DOUBLE n :Number) -> Number = #(n * 2)
EXPR #(DOUBLE s :Str) -> Str = #(s)
EXPR FOR ALL #{Elt: :(Number | Str)} #(TWICE x :Elt) -> Elt = #(DOUBLE x)
PRINT (TWICE 4)
PRINT (TWICE "ab")
```

`TWICE`'s return holds at every binding, but only arm by arm: on the arm
where `DOUBLE n` runs, its `Number` lies under `Elt` only because that arm is
taken only where `Elt` is `Number`.

**Options.**

1. *A closed-set constraint.* The group admits each member and never their
   union, and the body is judged once per member, an instance each, as
   [a small union split](../roadmap/one-build/small-unions-split.md) instances
   a name declared at a union. Which member a name is bound to has finitely
   many answers, so it is a question the graph can ask. A member may be a
   record type, and a binding is then exactly that type. The cost is in the
   type: a quantified variable carries a bound, every type under which is
   admitted, and a set that excludes its own union is no bound. It is a
   change to the [type lattice](../lattice/src/types/README.md) or to what a
   scheme's identity is, and a body over several such names multiplies its
   instances.
2. *The union bound kept, and the check narrowed arm by arm.* The load judges
   a check that reads a selection's result once per arm, the name narrowed by
   what taking the arm says of it. It lives downstream of the lattice. It
   settles an arm only where nothing but `Never` lies under the arm's slot,
   as under `Number` and not under a record type: a binding
   `:{size :Number, width :Number}` takes an arm declared at
   `:{size :Number}`, and the arm's result lacks `width`.

**What bounds the answer.** The roadmap already carries the second as an item
of its own, and [a check over a `FOR ALL` name](../roadmap/types/checks-at-every-binding.md)
says `TWICE` loads under it. Inside that item, settling an arm whose return
is written over its own argument's type reads that type through
[a head reading its parameters](../src/elaborate/README.md#a-head-reading-its-parameters).

**Recommendation.** The second: it needs nothing of the lattice, and the item
exists. The first is then ruled out with the spelling a program writes
instead, one overload per member, which is what a program writes today.

### What a record or union parameter binds

**Asked by** [a module read out of a nominal parameter](../roadmap/one-build/nominal-parameters-traced.md)
(what the parameter binds),
[types held in record values](../roadmap/types/types-in-records.md) (a type
read off a record parameter) and
[a small union split where it is bound](../roadmap/one-build/small-unions-split.md)
(a parameter declared at a union).

A record or union parameter binds no name of the graph, so nothing the load
knows of the value passes through one. Three reads want it to bind something:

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

`xs.head` reads a module, whose carried type and content are two names
([what a bind site binds](binding-graph.md#what-a-bind-site-binds)). A read
`:(r.Ty)` over `r :{Ty :Type}` reads the type a type value denotes. A
parameter declared at a union asks which member it carries. Each is an aspect
a question already reads of a name; the parameter has no name to read it of.

**Options.**

1. *A projection.* The parameter binds one name for each part its body's own
   sites read, of that part's aspect: the two names of `xs.head`, the type
   `r.Ty` denotes, the member a union carries with a part per member beneath
   it. A frame reads those parts off the value as it binds, and a bind site
   files a view only on what its questions read, so two record values that
   differ in a field no question reads share an instance. A part passed on
   whole, `xs.tail`, is no name of this body: the call's mapping is a term
   over the parameter, which tree application reads where the load holds the
   binding's tree, and the callee's own bind site reads its own parts.
2. *The record value as load content, named by its digest.* One name, and no
   schema of parts to derive. It files a view apart for every record value
   that differs anywhere, a field of data no question reads included, and a
   frame digests the whole value to find its instance. Over a chain that is
   one walk of the rest of the chain per hop, the cost
   [a digest memo on every value](../roadmap/performance/value-digest-memos.md)
   records as optional; `COUNT` above is that shape.

**What bounds the answer.** A path through a record's field is read through
its root ([modules](modules.md#a-read-is-read-through-its-root)), so whatever
the parameter binds is what a field read is rooted at. A read `:(r.Ty)` over
a parameter has no other route.

**Recommendation.** The projection, taken shallowly as above: it serves all
three reads with aspects the graph already has, and keeps the cost of a bind
at the parts a body reads.

### A member read through a body that captures

**Asked by** [a module passed through a member of a view or of a body that captures](../roadmap/one-build/view-members-traced.md)
(a member through a body that captures); shared by
[a callee read by a member path](../roadmap/one-build/callees-read-by-path.md),
whose functor-built callee is read the same way once its builder's argument
is a parameter.

A member's laid tree is written over its body's own captures, and tree
application gives it only where it is closed or the body captures nothing:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Outer = #[(VAL inner :Counter)]
MODULE strs = ((LET zero = "a"))
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
EXPR #(VIA o :Outer) -> Number = #(USE o.inner)
EXPR #(BUILD m :Counter) -> Outer = #(
  MODULE made OVER #[m] = ((LET inner = m))
)
LET built = (BUILD strs)
PRINT "start"
PRINT (VIA built)
```

**Options.**

1. *Tree application writes the captures in* as it reads the member, as a
   call's unfold writes its arguments into a summary. It works for every tree
   an application produces, one the text never writes closed among them, and
   lays nothing a binding does not ask for. Two terms over one tree apply it
   twice unless the instance keeps the application.
2. *The load lays, beside each closed tree of a capturing body, its members'
   trees with the captures written in.* A read finds the member laid. It
   covers only a tree the text writes closed: a builder's result under a
   binding, closed only once the binding is written in, has nothing laid
   beside it. And it lays every member of every such tree, read or not.

**Recommendation.** The first. The second serves the program above and not
the same program moved inside a callable, and the load does no work a run may
never use ([an exhaustive check](../roadmap/one-build/exhaustive-check.md)).

### Program storage apart from a graph

**Asked by** [a refused program stays loaded](../roadmap/one-build/refused-programs-stay-loaded.md)
(what `cellgraph` provides) and the edge by which
[the build image](../roadmap/one-build/build-image.md) requires that item,
"program storage held apart from a graph, which a run from an image stands up
before its graph".

**What bounds the answer.** Program storage is already apart from the graph.
The substrate's owner holds it
([`program_storage`](../src/memory/program.rs),
[`Owner`](../src/program/substrate.rs)), the parse is laid into it before any
graph stands, and the shapes are built over it and the load's type chain
alone. `cellgraph` calls `'graph` "the lifetime of storage the embedder owns
outside the graph" ([lifetimes](../cellgraph/README.md)). The
[frozen load](build-storage.md#the-frozen-load) has to be so: it rests in a
region the program owns above every agent, and each agent has a graph of its
own.

What a refused load loses is the owner. The load runs inside the builder of
the substrate's `self_cell`, and a builder that returns an error drops the
owner with it. Nothing in that is the graph's doing.

**Options.**

1. *The refused program holds no graph, and `cellgraph` adds no door.* The
   builder succeeds on a refusal and the dependent it builds is the refused
   program: its parse, its shapes as far as they were built, the refusal.
   The build image's edge then asks for nothing this item adds.
2. *The substrate stands a graph up for a refused program too.* One kind of
   dependent, at the price of a graph, a drain and a run root that run
   nothing.

**Recommendation.** The first, and drop the build image's edge: what it asks
for holds today.

### A fault the build reaches

**Asked by** [partial evaluation of the top level](../roadmap/one-build/partial-evaluation.md),
two of whose criteria the choice sets against each other.

A build that steps the program's known cells can reach a fault no input
averts. This program reads no input, prints `before` and then faults:

```koan
EXPR #(GRAB box :{p :(:{x :Number} | :{z :Number})}) -> Number = #(box.p.z)
PRINT "before"
PRINT (GRAB {p = {x = 1}})
```

**Options.**

1. *The fault is a refusal.* The build writes no image and the program is
   held loaded, as a traced layer's refusal holds it
   ([refusal](../src/build/README.md#refusal)). Nothing the program would
   have printed, written or sent before the fault happens.
2. *The fault rests in the image* and faults the program run's first step.
   The run prints `before` and then faults, as a cold run does.

**What bounds the answer.** The item's criteria ask that "every program's
output equals a cold run's", which is the second, and that "a fault a build
reached surfaces before the program runs", which is the first. Every other
item of [one build](../roadmap/one-build/README.md) that moves a fault to the
load states its criterion as the first does: a program that printed `start`
and then faulted refuses the load and prints nothing.

**Recommendation.** The first, with the output criterion read over the
programs the build does not refuse, as each tracing item's is. A build that
records a program's output to replay it has the output in hand when it meets
the fault, and replaying it only to fault is what the project's other items
exist to stop.

### What a view's barrier is at run

**Asked by** [a view hides by type alone](../roadmap/types/views-hide-by-type.md),
four of whose directions are this one question in different words: what a
union's tag tells of a carrier value, what `PRINT` shows of one, a dict keyed
by a carrier, and a carrier value and the load's ends.

A `:|` view seals each member declared at a parameter it hides
([members are born coerced](../src/knot/module/README.md#members-are-born-coerced)):

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0))
LET v = (ints :| Counter)
LET mixed = [v.zero, 1]
PRINT mixed
```

prints `[Carrier(0), 1]`. That item makes the view a header over its module:
the load holds each member read through it at its type under the view, and no
value is rebuilt or sealed. `v.zero` is then the raw `0`, and the question is
what, if anything, the run keeps of its carrier.

**What bounds the answer.**

- The run reads a type off a value only where the load leaves a judgement
  open. A value no open judgement reads needs nothing of its carrier.
- A value read at `Any` is already hidden by its type alone: it is held and
  never read, the run is unchanged, and it prints what it holds
  ([opaque values](gradual-typing.md#erasing-types-and-opaque-values)). It
  lies within the load's ends by an exemption of its own
  ([the load and the run agree](gradual-typing.md#the-load-and-the-run-agree)).
- A carrier lies under `Any` alone
  ([carriers and paths](modules.md#carriers-and-paths)), but `MAP` is
  covariant in its key, so `:(MAP Carrier -> Number)` passes a
  `:(MAP Any -> Number)` slot, where a raw key reads it.

**Options.**

1. *Nothing: a carrier value is held as a value read at `Any` is.* A carrier
   takes the exemption at the load's ends. The run cannot tell `v.zero` from
   `1` in `mixed`, so the load refuses whatever narrows a union with a carrier
   member, a `MATCH` over an element of `mixed` among them, and a lookup
   through a key type read at `Any`, as it refuses a comparison with an opaque
   value.
2. *A stamp of the carrier, laid as the program runs.* A carrier value tagged
   where it enters a union is told from `1` in `mixed` by its tag, so a
   `MATCH` over an element runs; the pick the tag serves among a union's
   members is [a small union split](../roadmap/one-build/small-unions-split.md)'s.
   A stamp that also holds every carrier value within the load's ends, with
   no exemption, is laid where the member is read: a seal, which the first
   criterion of [a view hides by type alone](../roadmap/types/views-hide-by-type.md)
   rules out.

Two directions have an answer outside the choice. `PRINT` shows what a carrier
value holds, `0`, or the type its site holds it at, `Carrier(0)` as the
tutorial shows, handed over as a site answer, under either option. And a dict
type invariant in its key, a change to the
[type lattice](../lattice/src/types/README.md), answers the dict direction
under either, in place of the load's refusal.

**Recommendation.** None yet.
