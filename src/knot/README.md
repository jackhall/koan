# Knots

Functions, quotes, modules and circular data as values: the layer that closes
[`Value`](../values.rs)'s knot-member parameter with a node that is a function,
a quote's code, a data node, a module or a barrier over a function, ties a component of value
binders as one [knot](../memory/README.md#the-knot), and copies a member by
re-tying its knot.
It sits above [`values`](../values/README.md), [`scope`](../scope/README.md)
and [`elaborate`](../elaborate/README.md), and neither `values` nor `scope`
names it. It is the top of the value stack.

## What sits where

[`knot.rs`](../knot.rs) is the vocabulary every node kind shares: the member,
the node, the value and activation spelled at it, and the `Supplied` and
`Untieable` a birth answers with. Each node kind owns its payload and its doors
beside it:

- [`function.rs`](function.rs) — a function node, the staging a tie does for a
  function node, and [the lambda door](#a-lambda).
- [`builtin.rs`](builtin.rs) — a [builtin overload's](#a-builtin-overload)
  node and the door that lays one down.
- [`code.rs`](code.rs) — a code node, the staging a tie does for one, and
  [the quote and `USING` doors](#a-quote).
- [`view.rs`](view.rs) — [a code view](#a-code-view), the composer that
  splices one where a quote is born, and the materializer that lays one flat.
- [`data.rs`](data.rs) — a data node: staging, the memo derivation below, and
  the lay-down.
- [`module/`](module/README.md) — a module node and a barrier node, and
  everything that reads a module by name.

[`tie.rs`](tie.rs) births a component over them, and [`copy.rs`](copy.rs) re-ties
a whole knot. A node kind reaches the shared vocabulary through the facade and
never a sibling, so `function`, `code` and `module` do not name one another.

## What a knot member is

`values` does not define a knot member. Its `Value<'cell, X>` has one
arm, `Knotted(X)`, over a parameter it asks two things of
([What a value is](../values/README.md#what-a-value-is)), and `scope` threads
the same parameter through closure bindings, the builtin table and the
activation. This module closes it:

- [`Knotted`](../knot.rs) is one member of a knot — the `(knot, index)`
  pair, sixteen bytes — so a value holding one stays a twenty-four-byte word.
  Its equality is node identity.
- The knot's payload is a `Node`, of six arms. A `Function` node holds the
  function's memoized type — a concrete type, or a quantified function's
  [scheme](../../lattice/src/types/identity.md#typed-handles) — the body shape it runs (in program storage),
  its closure bindings, the weight of the whole knot it sits in, and its
  **typing record**: its quantifier map, its registered shape, for an
  [instance](#an-instance) the solution its group was instantiated at, and,
  for a member [born at its annotation](#the-tie), the signature its body was
  checked against, and, for a function whose body is
  [untraced code](#a-lambda), what its call finds that code's composition by.
  The
  **registered shape** is the expression shape a function born for a
  definition's registration puts in its bucket — beside how a keyworded call
  binds that shape's slots to the function's parameters — which the
  [elaborator builds](../elaborate/README.md#a-callables-type) from the
  function's type over its head. The **quantifier map**, where the function's
  type binds a `FOR ALL` group, pairs each
  `FOR ALL` name the declaration wrote with that name's index in the group —
  a permutation, since the group keeps every name
  ([the elaborator hands it back](../elaborate/README.md#a-callables-type)) —
  and a call reads it to bind each type parameter to what the group solved to.
  It is keyed by the **name** because a frame walks its callee's slots in the
  type channel's symbol order, so nothing positional survives the trip. The
  typing record is homed out of line for the reason a barrier's fields are,
  below: the node holds one nullable pointer, eight bytes, where a second type
  handle inline would widen every node from 64 to 80 bytes. An unquantified `FN` — which is
  almost every function — has none of them, stores `None` and allocates nothing. A `Data`
  node holds a [`Circular`](../values/circular.rs) — a list, dict, record or
  tagged resident whose cells are links — and the same knot weight. A `Module`
  node holds its self-signature, its members in
  [layout order](module/README.md#layout-order), the same knot weight and,
  beside the node, its content digest — not an activation, since a view has no body to activate and a shape built per
  application would grow program storage without bound. A `Coerced` node is a
  **barrier** over a function member of an opaque view
  ([members are born coerced](module/README.md#members-are-born-coerced)):
  the function it stands before, the type a caller sees, the slot type the
  view's signature declares, and the two substitutions it coerces between. A
  `Code` node is a quote's code, homed beside the node as a barrier is: its
  **syntax** — a written quote's body in program storage beside the segment of
  the shape the load built for it, composed code's flat syntax in a region
  beside the root that finds its composition, or an unbuilt
  [code view](#a-code-view) — its carried type, its **bound** run — each `$`
  name's, `$(…)` registration's and filled hole's binding, keyed by
  [scope](../scope/README.md#splicing) and name and sorted so, empty for a view;
  a root reads a pinned mark's binding at its scope's number, so only a quote
  born inside composed code keys its pinned marks apart —
  and the same knot weight. A `Builtin` node points at a builtin overload's
  [`BuiltinFunction`](builtin.rs) in program storage. `values::Knotted::resolve` says which arm a node is, and
  `Knotted::function`, `::builtin`, `::code`, `::module` and `::coerced` each
  answer only for their own arm.
- `KValue`, `KValueFamily`, `KValueCarrier` and `KActivation` spell the value,
  its family, its carrier and the activation at this parameter.

**A node is sixty-four bytes**, pinned by a `const` assertion, because every
node in the program pays for the widest arm. The module arm sets that width; a
barrier's six fields would widen every node, so `Coerced` points at a resident
struct beside the node instead, at the price of one pointer hop to read a
barrier and one extra resident write per barrier born, and `Code` does the
same. The next arm has to justify itself against the same pin.

Every function is a knot node, and so is every quote and every module. A
function or a quote that names no fellow is a one-node knot, and a module
always is: a mention reached from a
module binder's root is eager whatever body it sits in, so a module is never in
a cycle — with a fellow binder, which the shape refuses as an eager cycle, nor
with itself, which is refused a step earlier, since an eager read at the
binder's own position does not see that binder. So there is one representation
and one copy per kind of node, and a function is staged and laid down the same
way whichever door births it. A node is region-resident and `Drop`-free, which
a `const` assertion pins, and a node's fields are private to this module: a node exists only
because the tie, the lambda door, the view door one layer up, or a copy of a
tied knot, laid it down.

## The tie

[`tie`](tie.rs) births one deferred-only component of a body's bindings
([Visibility](../scope/README.md#visibility)) as one knot in the writer's
region, and hands the knot back. **The caller binds**: member `i` of the
component is the knot's node `i`, and the caller binds each member's slot to
`Knotted::of(knot, i)`. A component is therefore one unit of work that binds
several slots. The caller ties a component of value binders when it is cyclic
(`Component::cyclic`) or when every member births a callable; a lone data
binder that reads nothing of its own is an ordinary value.

**Members.** A member is a *function member* when its binder births a callable:
its right-hand side is a callable form at its root, through transparent groups
(`LET f = (FN …)`), or its form is a combined one (`LET f = FN EXPR …`,
`LET f = OP …`). It is a *data member* when it is a `LET` whose right-hand side
(`Shape::rhs`), through one-part groups, is a list, dict or record literal —
a list literal's items may spread lists, `[..xs 1]` — a nominal construction
`(Head payload)`, or a quote whose `$` name reads a fellow member. It is a *module member* when it is a
`MODULE` or `GROUP` binder — a member class of its own rather than `Opaque`.
Anything else is `Opaque` and refuses the tie before a member is read. A
callable form anywhere else is no member. A `FN` a data member holds that
captures a fellow member is a *function node* of the knot, below; any other —
a body's last statement, the head of a call, an argument, a list item that
captures no fellow — is born through [the lambda door](#a-lambda) where the
evaluator meets it.

**A module member is born body-first, and alone**, on the module layer's own
path ([Birth](module/README.md#birth)): its binder's body has already run in an
activation the caller built through `body_activation` — a module shape's
activation, which carries no callable, because a module's captures are never
edges — and hands to the tie by site, with every slot bound. `tie_member` asks
[`elaborate`](../elaborate/README.md#a-modules-self-signature) for the
self-signature over that activation and reads its slots out in slot order, which
is [layout order](module/README.md#layout-order), so a module's type and weight
are facts about the members its body bound and the node is written once. No
body supplied refuses `Eager` at the body's own site. Because a module is alone in its component, it
shares nothing with the staging below.

**Stage, with no writer in reach.** Everything a member needs is read into
scratch first.

- A function member: the body shape it births (`Shape::births`), the
  function's type — the [load-time type](../scope/README.md#load-time-types) its
  body's shape carries, and its registration's shape beside the registration: as
  it is when closed, with its variables substituted through the enclosing
  activation when rigid, and elaborated from the expression shape its body sits
  in ([A callable's type](../elaborate/README.md#a-callables-type)) only where
  the load left it unknown — and its captures, read from the enclosing activation
  (`ClosureBindings::read_captures`).
- A data member ([data.rs](data.rs)): its right-hand side walked part by part.
  A literal waits to be lowered; a mention of a fellow member is an edge; any
  other mention is the word the activation reads there. A part the walk cannot
  build itself — a call, a keyword form, a `FN` that captures no fellow
  member — is asked of the caller's evaluator by its `Site`, handed the part
  itself, so the caller evaluates the eager parts and ties again with their
  values; a dict key is a scalar literal
  or such a part. The walk asks for **every** such part in one attempt: a part
  the caller has no value for is staged as a placeholder and the walk goes on,
  and the staging is refused at its end, naming the first. A placeholder can
  mislead what follows it, so an unevaluated part outranks every later refusal.
  A caller refused on several parts therefore learns them all at once, asks for
  them all at one park, and ties again once.
- **A deferred mention below a nested constructor is written into the knot.**
  Every constructor on the path from a member's root to a fellow mention, or to
  a `FN` that captures one, is an *anonymous* data node of the same knot,
  indexed after the members in the order the walk meets it, and the cell that
  held it holds an edge to it. So in
  `LET a = {inner = [f], plain = [1 2]}` with `f` in `a`'s component, `inner`
  is an edge to an anonymous list node whose cell is an edge to `f`, while
  `plain`, which names no fellow, stays an ordinary value.
- **A `FN` a data member holds that captures a fellow member is a function node
  of the knot**, indexed after the members like an anonymous node, and the cell
  that held it holds an edge to it. Its body is the one the shape keys at its
  form's body site (`Site::of_body`), and it is staged as a function member is,
  its captures of fellows minted by the same plan. So
  `LET a = [(FN :{} -> :(LIST OF Any) = #(a))]` ties two nodes: `a`, a list whose cell is an
  edge to the function, whose capture is an edge back to `a`.
- **A quote whose `$` name reads a fellow member is a code node of the knot**:
  the member's own node at its root, else an anonymous node reached by an edge,
  as such a `FN` is. Its bound run is read through the activation, each `$`
  name of a fellow an edge. So `LET echo = #(PRINT $echo)` is a one-node knot
  whose one binding is an edge to itself. A quote reading no fellow is an eager
  part the caller's evaluator supplies, born through [the quote door](#a-quote).
- **A list item `..x` is staged as a spread of its source**: an edge where the
  source is a fellow member or an anonymous node, else the list value the walk
  reads. A source that is no list refuses the tie as `NotAList`: a value or a
  constructor of another kind as it is staged, and an edge whose target is no
  list node — a function, a quote, a dict — once every member is staged. So in
  `LET xs = [..ys (FN :{} -> Number = #(LENGTH xs))]` with `ys` a list outside
  the group, the spread is of `ys`'s value, and in `LET xs = [..zs 1]` with
  `zs` a fellow list member, it is an edge to `zs`.

Every mention of a fellow member becomes the edge the knot's plan mints for
that node's index.

**A member is born at its annotation.** An edge names a node, so a fellow's
mention reaches the node and never the slot. The tie therefore reads each
member's `LET <name> <type> = …` annotation as its slot resolves it and births
the member at the type a retype to it stamps
([`retype_target`](../values/README.md#the-type-memo-and-satisfies)), where its
value satisfies it: a function member takes it as its type and keeps the
signature its body was checked against in its typing record, which its frame
reads ([two types per callee](../program/README.md#the-body-runner)); a code
member takes it as its carried type; and a data member's memo is its derived
memo retyped to it as soon as it is derived, before any fellow derives its own.
The slot then binds the bare member, and every mention sees the annotation. A
member whose value misses its annotation is tied at its own memo, and its slot
faults as an unannotated miss does. The tie hands each annotation it resolved
back beside the knot (`Tied`), so the caller holds each slot to it without
resolving it again.

**Derive memos: the nominal cut.** A function node's memo is its signature
type, a code node's its carried type and a tagged node's the head it names; all
are declared, and
exist before the knot does. A *derived* node's memo is read off its cells, with
an edge contributing its target's memo. A container's is derived by the rule the plain door of
its kind uses (`values::list_type`, `dict_type`, `record_type`) — the union of its cells' filled types for a list, its
keys' union beside its values' filled union for a dict, the record type of its fields. A list's or dict's value cell
is held at its view under that memo, copied without a field it hides that the view would show ([hiding](../values/README.md#weight)). A tagged node whose head is a
family with a representation is derived too, and is no cut: its memo is the
application the [construction rule](../values/README.md#what-a-value-is)
solves from its payload's memo. So the tie derives memos over the strongly
connected components of the edges between derived nodes, referents first,
reading a declared memo at every cut. A cycle of derived nodes alone has no
finite type and refuses the tie as `TypeCycle`, naming the members whose
right-hand sides hold it: `LET a = (Boxed [a])` over `NEWTYPE (Type -> Boxed)`
refuses, while `LET a = (Boxed [f])` with `f` a function capturing `a` ties
with `a : :(Boxed {Type = LIST OF <f's type>})`. A spread contributes its
source's element type to its list's memo, and its edge is an edge between
derived nodes, so `LET xs = [..zs 1]` beside `LET zs = [..xs 2]` refuses as
`TypeCycle`, as `LET xs = [..xs 1]` does. A construction the rule
refuses while a memo is derived refuses the tie as `Construction`. An ascription is no cut, since a retype stamps a
structural type and no structural type names itself: `LET a = [1 a]` refuses,
while `LET a = (Ring {next = a})` over `NEWTYPE Ring = :{next :Ring}` ties as a
tagged node over an anonymous record node `{next: Ring}`, and `LET a = [f]`
with `f` a function capturing `a` ties with `a : List` of `f`'s type. A
function node a data member holds is a cut the same way.

**Check constructions.** Every construction a data member holds is checked by
[`values::construction`](../values/README.md#what-a-value-is), the one rule an
ordinary construction goes through too: a tagged node against its derived
payload memo, and a construction that is no node against its staged payload's
type, so its later `Tagged::construct` cannot fail.

Every read the staging makes — a capture, a type name in a signature, a data
member's mention, a construction's head — finds its slot bound, because the
body runner performs a body's [units](../scope/README.md#units) in the shape's
order and a component follows every unit it reads.

**Write.** Only then are the closure runs, the bound runs and each data node's
resident laid down, the knot's weight summed, and the nodes tied: member `i` is node `i`,
and the anonymous nodes follow. A list node that spreads is laid after every
fellow it spreads — the spreads are acyclic, since a cycle of them is refused — as
a [view](../values/README.md#views) over its own cells, the runs of the lists it
spreads and those fellows' own runs, sharing their cells rather than copying
them.

Because nothing is written before every read and check has finished, **a
refusal writes nothing**. The refusal is an `Untieable`:

- `Opaque` — a member that is none of a function, module or data member.
- `Eager` — a part of a data member at a site the evaluator has no value for,
  or a module member whose body the caller has not run. The caller supplies it
  and ties again; what it supplies is a value or a run body, the two arms of
  `Supplied`.
- `Key` — a dict key in a data member that evaluated to something no key can
  be.
- `Construction` — a construction the rule refuses, with its site.
- `TypeCycle` — a cycle of derived nodes, with the members holding it.
- `NotAList` — a spread in a data member of what is no list, with its site.
- `Type` — a member's signature the load left unknown did not elaborate.

## A lambda

[`lambda`](function.rs) births a callable no binder names — a `FN` written as a
body's last statement, at the head of a call, as an argument, or as a data
member's part that captures no fellow — as a one-node knot in the region its
caller's writer names. It is keyed by the `Site` of the callable's body part,
which a caller finds from the form node with `Site::of_body`, since that is
what the enclosing shape keys the nested body by; its signature is read off the
form the body sits in. The evaluator calls it where it meets such a `FN`, and
the value it hands back is that one member.

Its captures are read through the activation view the evaluator reads in, and
each finds its slot bound for the reason a tie's reads do: a mention inside a
nested callable is a read of its statement, and the body runner performs a
statement after every unit it reads — so a `FN` that captures a name declared
after it is born once that name is bound. The door shares the tie's staging and
lay-down for a function node, so a door-born function weighs exactly what the
tie gives the same function in a one-node knot. The tie and the door are each
handed the depot slot the birth runs under, which every function they lay
records on its closure bindings beside the handle words of each frame around
it, and an instance keeps its function's: a call of it runs its frame under
that depot slot ([the build depot](../scheduler/README.md#the-build-depot)),
or under the root where it is gone. No capture it reads is an edge:
a callable that captures a fellow member is a node of its binder's knot, which
the tie never asks the evaluator for. Its type is read as the tie's is, and a
signature the load left unknown that does not elaborate refuses `Type` and
writes nothing.

**An untraced body.** A callable whose body is code the load could not follow
to a written quote ([building code](../scope/README.md#building-code)) is born
over the value its body part evaluates to: the evaluator gathers the part
before it calls the door, and the tie asks `eager` for it beside its data
members' parts. A value that is no code refuses `NotCode`. The function's
closure is that code, laid flat, then the record value of the names and keys
its declaring scope offers it, as an `EVAL` of a code parameter is offered them;
its typing record holds the digest of the code's syntax and the callable's
parameter names, which its call finds the code's composition by. Its body
shape holds no statements and captures nothing, so it is never a node of a
data member's knot.

## An instance

A quantified function the load instantiated at an
[instance site](../dispatch/README.md#static-types) is a function node like any
other, typed by the concrete instance of its scheme, with the solution in group
order in its typing record. Where the load's solution names a lexical
variable, each door reads the type the run binds it to where the site runs and
substitutes it, so the typing record holds the solution so bound. A frame calling it
binds its `FOR ALL` names from that solution and solves nothing. Two doors make
one:

- a `FN FOR ALL` the load instantiated where it is written, or as a binder's
  right-hand side, is **born** as its instance: staging reads the solution off
  its body shape's born-instance cell, so the tie and the lambda door both
  birth it typed by the instance;
- a name read at an instance site goes through [`instance`](function.rs), a
  one-node knot in the reader's region over the member's body and captures,
  typed by the instance. An edge in the member's closure is relative to the
  member's own knot, so each is **rehomed** as the value of the sibling it
  names.

A quantified member read through a header at another scheme — a module member
whose signature declares it so — is read at an instance site as a header over
the same node at that scheme's instance ([`header_instance`](function.rs)): no
knot is made, and a call through it solves the node's own group, as a call by
name past a header does.

## A builtin overload

A builtin overload is a function value like any other, so a keyworded use's
candidates are one kind of thing whichever table or scope they come from.
[`builtin`](builtin.rs) lays one down as a one-node knot in program storage,
beside the builtin table that holds it: a `Builtin` node pointing at a
[`BuiltinFunction`](builtin.rs) that holds the expression shape the overload is
registered at, which is the type it carries, and an `id` naming its native in
the embedder's table. The knot layer never runs one — only
[dispatch](../dispatch/README.md#the-builtin-table) knows what an `id` means.
It has no captures, it equals only itself by its `BuiltinFunction`'s address,
and a copy carries the node as it is, since the `BuiltinFunction` outlives
every cell.

## A quote

[`quote`](code.rs) births a quote value the evaluator meets as a one-node knot,
as the lambda door births a callable: keyed by the quote part's `Site`, which is
what the enclosing shape keys its code shape by, and reading each `$` name's
binding through the activation view the evaluator reads in. The code shape was
built where the program loaded, so the door refuses nothing: an error in the
code is the shape's refusal, which the [`EVAL` door](../program/README.md#the-body-runner)
reports. No binding it reads is an edge, since a quote that reads a fellow
member is a node of its binder's knot, which the tie never asks the evaluator
for. A hole or a `\` mark names no binding, so neither is held.

A quote holding a splice is a **composing** quote: its shape, built at the
load, holds no statements, only the reads of its `$` names and splice operands
where it is written, and the door births a [code view](#a-code-view) over its
written syntax and the elements its operands hold, refusing a non-list or a
non-code element and syntax past the depth limit with an error the evaluator
raises.

[`using`](code.rs) is `code USING src`: a new one-node knot whose holes a field
of `src` names — a record value's field its type shows, read through
[the door](../values/README.md#the-type-memo-and-satisfies) at the type the
record value's type names it at, or a module's member — are filled, and whose
other holes stay holes. It reads the code's shape — the load's for written
code, its composition's for composed code, a view laid flat first — to find
where each filled hole is read, and lays flat composed syntax with a filled
mark there, in a scope of the fills' own, its fills in the one bound run. A keyworded hole takes the list of a module's
registrations at its key, each key read off a function's registered shape, and
stays open where the module has none; a module whose registrations at a hole's
key rank their slots otherwise than the code's own candidates there is refused
(`UsingRefused::Ranking`), since a candidate list carries one ranking. A field naming no hole is ignored, and a hole an
earlier `USING` filled is no hole, so it is never rebound. Every binding the
code carries that is an edge is resolved to the member it names, so the new
knot's run holds value words only. Code written wrong comes back unchanged,
since which names are its holes is unknown. Code that only does not type is
filled, since a fill may cure the refusal.

## A code view

[`view.rs`](view.rs) holds unbuilt composed code as a **view**: a node of code as
an AVL tree of items, on [the tree list views use](../values/README.md#views),
each item a stretch of a flat node's parts, read forward or backward, beside
the **env** its root-owned marks resolve through — the code value it came from,
or a composing quote's own run — or one group or builtin-read quote part whose
node is itself a view, or one literal part of a flat node beside a view for
each of its elements that composed. Every tree node memoizes its subtree's count of parts,
count of parts that are no group, deepest part and weight, so a splice, a read,
`LENGTH`, the view's kind and its depth each cost the logarithm of the code's
size, and a stretch is priced from a prefix of its parts' stored weights, laid
once per flat node a view reads. Nothing in a view is copied, renumbered or
digested.

The **materializer** lays a view flat: every node fresh through one writer, so a
flat syntax lies wholly in one region. Each mark its env's root owned is given
its canonical scope, the env and its own scope numbered by first appearance,
and is [pinned](../scope/README.md#splicing) where it now lies inside a quote
value nested in the code, by the builtin shape of each node laid around it; a
mark a nested quote value owned keeps scope 0. One bound run is gathered from
each env's bindings at each scope first met, each edge resolved through the
env's member and each `$(…)` registration kept as it is, since only an `EVAL`
holds the type chain that groups them by key. Each gathered binding also records
where its value stands among the view's **listed** values: every binding of
each env, envs in the pre-order their stretches first appear, read without
laying the view flat. A crossing copies each listed value once, then lays the
view flat once into its destination, each flat binding taking its copy by that
position; the content digest likewise digests the listed values, then lays the
view flat once into storage of its own. Both cover every binding of each env,
a superset of those the marks read, which the view's weight already prices.
`BUILD` materializes into the value's region, `EVAL` and `USING` for
themselves, and printing and equality into storage of their own, so a view
equals, prints and digests as its flat form.

The **composer** a composing quote is born through visits each part of the
written quote once: a node none of whose owned parts splices answers nothing
and stays a stretch of its parent, and a node that does becomes a view whose
stretches are its own parts between the parts that compose. It descends a list,
dict or record literal or a template as each owned part's walk does: a literal
part composes where a group one of its elements holds does, or a quote there a
builtin reads as written, a nested literal's elements included, and the
materializer lays the literal as written with each such element laid from its
view.

## Closure bindings and edges

A function's captured environment is the scope layer's
[closure bindings](../scope/README.md#three-tiers): one run, in capture-slot
order, of [links](../values/README.md#what-a-value-is) — value words and knot
edges, the same cell type a data node holds — the builder's captures first,
then the type captures of its [layout](../scope/README.md#load-time-types). A value word is the enclosing
binding's word, shallow, so capturing a string shares its bytes. An edge names
a fellow node by index.

No reader sees a bare edge. An activation of a function holds the member it
runs, and a read of a capture that is an edge resolves through it
(`Knotted::sibling`) to the sibling member — a function or a data node. A data
node's links resolve through the member holding them the same way. A block
inside a function's body inherits its member, so a nested function capturing
an enclosing member reads it as that sibling's value word, and captures a value,
not an edge.

## Weight and copy

A member's weight is its knot's: the run header, one `Node` per node, each
function's closure run and typing record, each code node's resident, its
bound run and its region syntax — a view priced as its flat copy, its bindings
as the whole knot of each env it reads, once per stretch, which may over-price
and never under-prices, since the copy resolves an edge to its member's value — each data node's resident, each module's member run
and each barrier's resident, with everything their value
words point at. A member
that is itself a knot member contributes its *whole* knot's weight, since a
crossing rebuilds that knot whole. It is summed at the tie and memoized on every node, so a
crossing prices a member by reading one field, under the ordinary
[verdict](../values/README.md#crossing).

The root node's weight also carries the knot's
[memo bits](../values/README.md#weight), in a `Cell`, and every member reads
and sets them there; every other node's stay clear. Every birth door — the
tie, the lambda and instance doors, a module's or a barrier's tie and a
quote's — stamps them through the chain it was born through, from the types
the knot carries and the values it holds, and a builtin's member answers both
bits, its root's `BuiltinFunction` holding no weight to keep them in.

**Every knot member copies.** The copy is two walks over the knot, in
[copy.rs](copy.rs). `held` lists every value the knot holds — each node in
index order, and within a node exactly the values its rebuild asks for — and
the value family's deep copy copies each of them over its own
[explicit stack](../values/README.md#crossing). `copy_into` then re-ties the
whole knot in the destination's region, answered each value it asks for with
that finished copy: every node rebuilt in index order — a function's closure
run through `ClosureBindings::copied` and its typing record re-homed beside it
through the destination's writer, a code node's bound run and its composed
syntax laid again, a view materialized there and keeping its type, a data
node through `Circular::copied`, a module's member run, an opaque view's
underlying and a barrier's underlying function — each edge carried verbatim, since an edge names a node by
index and so means the same node in the copy, anonymous nodes included, and
the types, body and code shapes, quote bodies and knot weight's bytes carried
over, and the crossing stamps the copy's memo bits where it lands. The
copied member is the one at the source's own index. A copy never shares a node
with its source, so a copied knot outlives the region it was copied from.

A module's content digest rides over with it, since the copy keeps every
member. A module's member that is itself a knot member brings its whole knot with it,
and one placement copies each knot once, so two members of one foreign knot
arrive as members of one copy of it and still capture each other. A barrier's
underlying function goes the same way, as the value word a member holding it
would be, and so does an opaque view's underlying; a view's record and a
barrier's `hidden` carriers are laid again in the destination's region.

## Equality and rendering

A function compares by its body's code digest, its type, its instance and its
captures: two functions are equal when their bodies digest alike under one base
— the load, or one composition — at one type, with the same instance solution,
empty for anything no instance, their closures laid out alike, and their
closure bindings compare equal as a bisimulation, under the pair set circular
data uses. A code digest is a body's code as resolved, not as written, and it
names no parameter's type, so the type is the identity's too. Bindings are
immutable and no shape retains a defining scope
([quotes](../scope/README.md#quotes)), so a function's code, type and captures
fix what it does. A closure's equality reads a
[type capture](../scope/README.md#resolution) — an enclosing call's binding of
a type name — only where its contract composes it: where a call in its body
reads it for a solve, or an
instance site in it is made at it: at a slot that solves in one of the call's
candidates, including one the load judged *never* and dropped, since the call
runs what selection over the full list would. So a function born under two
bindings of a type name compares equal wherever nothing in it reads that name.
The same text written at two sites is one function where it resolves alike, at
one type, over equal captures, so an `FN` written in code
[named as the body](../scope/README.md#building-code) of two callables is one
function across them; a builtin compares by its table identity. `values`
compares by an identity rather than a shape, since it names none:
`Knotted::resolve` hands it the body's base and code digest and its type's
digest, which compare across programs as a handle would not. A quote's code
compares as its syntax and the values its names bind
([quotes](../scope/README.md#equality-and-knots)), so
`LET echo = #(PRINT $echo)` equals its copy. A module and a barrier
have no structural equality: a comparison that reaches one is `Incomparable`
([Equality](../values/README.md#equality-and-rendering)), which the `==`
builtin reports rather than answering `false`. A member under a
[header](../values/README.md#the-type-memo-and-satisfies) compares as its bare
member, so a function passed through a function-typed slot equals the function
it was. A function renders as the name of the type it is seen at,
`:(FN :{x :Number} -> Number)`, a header's included; its closure bindings are
program state and never print. A quote renders as its body as written, marks included,
and never what a name binds. A module renders as its signature's name, and a
barrier as the function type a caller sees. A data node compares as a bisimulation and
renders with `@n` labels where a cycle closes, both in `values`.

## Content

A member's [content digest](../values/README.md#content-digests) is computed
on demand: its knot's, beside its index there. A knot digests its node count
and each node's content in index order, an edge to a sibling hashed as its
index, so values that reach one another digest as the one knot they are tied
into and a copy digests as its source. The member lists the values its knot
holds (`held`) and hashes the knot over their digests (`digest_held`); `values`
walks the listed values on its own stack, so a chain of knots never nests a
call per knot. A node's content is what it is:

- a **function**: its body's [code digest](../scope/README.md#resolution), the
  solution it is an instance at, and the digest of each capture the code digest
  does not name — every one but a read of the program's top level, and every
  type capture its contract composes;
- a **module**: the content it keeps ([birth](module/README.md#birth)) — a
  view's application over its underlying's content and `from*`, what *fits*
  solved over the underlying, computed where the view is built, and a body-born module's
  code over each capture the code digest does not name, computed where a
  demand first reaches it, its captures listed as a function's are until then;
- a **barrier**: the digest of the function it stands before, the type a caller
  sees, the declared type and both substitutions;
- a **code** node: its written quote's code digest or its composed syntax's
  syntax digest — a view's read off its flat form — its carried type, and each
  binding's scope and name beside its value's digest;
- a **data** node: read through [the door](../values/README.md#views) at its
  memo — its memo, its kind and each part the memo shows, a value link by its
  digest and an edge by its index.

A builtin's member digests as its overload, its native and its shape. A member
under a header digests as the header's type over the bare member's digest, so a
type that hides a capture never hides it from the digest.

## The import rule

**Outside doc comments and `#[cfg(test)]`, `knot` names `crate::elaborate`,
`crate::memory`, `crate::parse`, `crate::scope`, `crate::symbols`,
`crate::type_lattice` and `crate::values`, and nothing else in the crate** — no
scheduler, no builtins.
[`tests::boundary`](tests/boundary.rs) reads this module's own source and fails
on any other `crate::` path, on an owning heap type outside the tests, and on a
retired lifetime name. `values`' and `scope`'s own boundary tests hold them
below this module, and nothing above names it but the scheduler.

The direction *inside* `knot` is spelled in `super`-relative paths, which that
scanner does not read: a node kind names the facade and never a sibling. It is
held by review.

## Testing

The suites run programs through a fixture that shapes a program in the load —
before the first cell freezes the root — then activates it in a cell and brings each binding into being — a component of type binders through
[the declaration door](../elaborate/README.md#declarations), a cyclic component
of value binders or a component of callable binders through the tie with an
evaluator that supplies nothing, a module binder body-first (its body's
activation laid down, every component of that body brought in, then the binder
tied with the finished activation), and a lone data binder whose right-hand side
lowers. The module suites read the same fixture, since it is the only thing that
can build a module to look at. A test that constructs a nominal writes its `NEWTYPE` in the program
source and reads the handle back off the slot the door bound; the builtin table
carries the scalar types alone.

- [`tests/birth.rs`](tests/birth.rs) — a lone function, a function born for a
  registration carrying its shape, a captured value word,
  mutual and self recursion read back through their edges, a nested capture of
  an enclosing edge; a tagged self-reference and a two-member tagged ring, a
  container sharing a knot with the function that captures it, an anonymous
  node on a sibling path, a nested construction built through the checked
  door, an eager part supplied by site; and each refusal.
- [`tests/families.rs`](tests/families.rs) — a construction through a family:
  a nested one built through the checked door at its solved application, a
  tagged node deriving its memo from its payload, a cycle of such nodes alone
  refusing `TypeCycle`, and the refusals the rule gives.
- [`module/tests/birth.rs`](module/tests/birth.rs) — a module node's signature
  and its members in layout order, a `GROUP` binder birthing one the same way, a module
  capturing an outer value and holding a module of its own, a body that ties a
  knot, two modules incomparable and rendering as their signature, and each
  refusal.
- [`module/tests/coerced.rs`](module/tests/coerced.rs) — what a barrier holds, and `values`
  seeing it as the function it stands for.
- [`tests/lambda.rs`](tests/lambda.rs) — the door: a one-node knot capturing
  the enclosing word, a later binding read at birth, the weight parity with a
  tied function, and a quantified lambda's quantifier map; a `FN` capturing its
  binder, a fellow function, or its binder below a nested constructor tied as a
  function node of the knot; and a `FN` capturing no fellow asked of the caller.
- [`tests/copy.rs`](tests/copy.rs) — a two-node knot crossed under a copy is the
  same knot rebuilt and its function equal to the source's, and so is a tagged ring beside a function capturing it
  (`a_copied_ring_is_the_same_graph_rebuilt`) and a module whose members are
  themselves knot members (`a_copied_module_is_the_same_members_rebuilt`); and
  two members of one knot copied together through `copy_severed` share one copy
  of it (`values_copied_in_one_placement_share_one_copy_of_a_knot`).
- [`tests/bits.rs`](tests/bits.rs) — a knot's memo bits set through any
  member and read back off its root node; a knot born through a step's own
  chain stamped settled, and one born through a chain that does not intern
  where it lays left unsettled; an exit of a header over a settled member
  handing over the header's own memo and not entering the member; and a copy
  re-stamped at its destination.
- [`tests/code.rs`](tests/code.rs) — the quote door binding `$` names where the
  quote is written and printing its marks, code compared by its text and the
  values its names bind, a quote reading its own binder as a one-node knot, and
  `USING` over a record value and a module, extra fields and refused code
  included.
- [`tests/view.rs`](tests/view.rs) — code views: a read's part and slice,
  either way; a fragment equal to the quote written of its parts, a hole again
  and its `$` bindings kept; a mark a read moves into a quote value pinned; a
  fragment of a knot's quote holding its member as a value; a filled hole kept
  through a slice; and a law that a chain of slices lays flat as its memos say
  — length, depth, kind and a weight that never under-prices, a composed
  view's included, linear along a chain of splices.
- [`tests/equality.rs`](tests/equality.rs) — comparison and rendering: rings
  from two programs are equal, a function by its code, its type and its
  captures, a list node holding a function equal to itself, a module
  incomparable, and a ring renders with a label where it closes.
- [`tests/properties.rs`](tests/properties.rs) — over `scope`'s generated shape
  plans ([TEST.md](../../TEST.md#scope-property-laws)), written with no quote
  value: a component of value
  binders that is cyclic or all callable ties iff the reads among its data
  members are acyclic, and refuses with `TypeCycle` naming data members
  otherwise; a tied data node holds one link per planned read, a lambda item
  capturing a fellow member an edge to a function node past the members; a tied
  function's closure, a member's or such a node's, follows its capture layout;
  an annotated data member is born at its annotation; and every tied knot
  copies whole with each link's kind kept.

Six tests join the koan [Miri slate](../../observe/miri_slate.md), the paths
only `knot` drives: `a_copied_knot_outlives_its_home` — a knot's node run
filled while closure runs are written into the same region, read through its
edges after the region it was copied from is released —
`a_copied_ring_outlives_its_home`, the same for a tagged ring whose record node
holds a string cell and an anonymous list node,
`a_copied_list_view_outlives_its_home`, the same for a list node that spreads a
fellow list node and a list from outside its knot, laid flat by the copy,
`a_copied_module_outlives_its_home`, the same for a module whose member run is
laid down over its members' copies, one copy of the function knot behind two
of them, and
`a_copied_barrier_outlives_its_home`, for a barrier's resident written beside
the node while the copy's node run is still being filled, and
`a_copied_quote_outlives_its_home`, the same for a code node's resident and its
bound run, one binding an edge to itself.

## Open work

- [The features project's unplanned work](../../roadmap/features/README.md#unplanned-work) —
  union-variant construction in a cycle, and a cycle through a family
  construction, which has no cut.
