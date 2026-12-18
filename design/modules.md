# Modules

What a module is, what its types are, and when two of its types are one.

A module is a value. A `MODULE` body or an ascription builds one, and it is
passed, stored and returned like any other value. A functor is an ordinary
function whose body returns a module, so no part of the module system is
confined to a static layer of the program. The pieces live in their own
modules: [the module layer](../src/knot/module/README.md) builds and reads a
module, [the type lattice](../lattice/src/types/identity.md) digests a type, and
[values](../src/values/README.md#the-type-memo-and-satisfies) carry what a value
is.

## A module is its content

A module's identity is a digest of its content: the code of its body and the
digest of each value and type it captures.

The code is the body as resolved, not its text. A keyworded use at a statement
sees only the definitions written above it
([keyworded uses](../src/scope/README.md#keyworded-uses)): after
`EXPR FOR ALL #[Elt] #(HELPER x :Elt)`, `(HELPER 1)` calls that definition,
and after a later `EXPR #(HELPER x :Number)` the same text calls the new one.
So two bodies of one text at two places in a program may differ. A read of a
top-level name contributes the binding it reads, and a keyworded use the
candidates it resolves to: each is bound once per program, so it stands for its value, and the load
knows it without running anything.

Values are immutable, so a value's digest is a fact about it. It is computed
on demand, when a view or a bind site binding the module asks for it, and composed
from its parts' digests, as a type's digest is composed from its children's;
one demand digests a part shared many times over once. A module's content is
computed where a view or a bind site first reaches the module and kept on the
module, which holds what it captures, as a closure does, so a module only
surfaced, read or passed on digests nothing. A slot a module captures keeps
its value's digest beside it where a view reaches the module in the slot's
own activation or a block inside it — the shape reads which slots off the
view at each `:|` — and a call passing that slot bare hands the digest to the
parameter it binds, so two views over modules capturing one value, or the hops
of a loop passing it on bare, digest it once
([memos](../src/scope/shapes/memos.rs)). The
digest covers what a value's type shows of it, as a copy of the value lays it
down, so a copy keeps its digest. A module, a function or a quote
retyped to a type other than its own digests as its own content beside that
type, so a signature that hides a member never hides the capture that brands
it. Values that reach
one another — closures that call one another, a ring of containers a knot ties —
digest as one strongly connected component, as a recursive type group does.
Where a value sits in memory, which frame it was copied into, and the name a
module is bound under play no part.

Two modules of equal content run the same code over the same captured values, so
they hold the same invariants, and their values may be mixed freely. Two modules
that differ anywhere — an ascending and a descending `compare` — are two
modules. Two abstract types from one implementation, `Meters` and `Feet` over
one body, are therefore two modules that differ in content on purpose: by a
distinguishing member, which the load can see, or by a captured value, which
the run compares.

## The capture contract

`MODULE <name> OVER #[<names>] = (<body>)` names every outer value and type the
body may read, and the load refuses a body that reads an outer name the list
leaves out. A `GROUP` body is a module body, and its list also follows the
name: `GROUP <name> OVER #[<names>] FOLD LEFT = (<body>)`. The list therefore
covers everything that can make two evaluations of one body differ, and a
reader sees it at the binder: changing what a module captures changes its
types, and the contract makes that change visible where the module is written.

An outer name is one the body reads that neither the body nor a top-level
statement binds: a callable's parameter or local, or a name an enclosing module
body, `USING … SCOPE` block or `MATCH` arm binds. In a quote's code, a hole the
code leaves open is no outer name: what fills it decides it, as a top-level
binding decides a top-level read, and the module's content composes the value
it is filled with. A top-level name or a builtin
is bound once per program, so it is read where it lives and need not be
listed. A registration is captured as a name is
([keyworded uses](../src/scope/README.md#keyworded-uses)), and the list names
one by its key with `_` in each slot, `OVER #[x (HELPER _)]`, as a code
parameter's `NEEDING` does. A type an enclosing callable binds — a `FOR ALL`
variable, which each call solves — is listed as a value is, `OVER #[x Elt]`,
and the digest composes the type it is bound to. The names an `EVAL` in the body
offers are reads at the `EVAL`'s statement, so they fall under the list like any
other read. A body with no list captures nothing.

Every entry is part of the module's content, whether or not the body reads it,
so a list can brand a module: `MODULE meters OVER #[metric]` and
`MODULE feet OVER #[imperial]` over one body that reads neither name are two
modules. A top-level entry counts by its binding, as a top-level read does: a
module's content takes the set of top-level bindings its body reads or lists, so
listing one the body already reads changes nothing.

## Carriers and paths

An opaque ascription, `m :| Counter`, hides each head parameter the application
leaves unpinned behind a **carrier**. A carrier is keyed on content — the
opaque view's own, which is its signature application over the content of its
**underlying** module and
[`from*`](../src/knot/module/README.md#the-view-door), what *fits* solves
each parameter to over the underlying's signature, under the parameter's name
— and never on when, how often or in how many steps the ascription is written.
Every module is a view. A body-born module, and a module a barrier re-views
inward, is a transparent view of itself at the signature it is born at: it
hides nothing and is its own underlying. A retype's underlying is its
operand's, and an opaque view's is the underlying of the module it is built
over. A view keeps a reference to its
underlying and is built over the underlying's members, so a view is the module
it hides and what it shows of it, and nothing else. The source as written,
header included, decides only whether the view is admitted.

`ints :| Counter` and `m :| Counter`, `m` being `ints` passed through a
parameter `m :Counter`, are one view with one carrier, and so is
`(ints :! (Counter WITH {Carrier = Any})) :| Counter`.
`(ints :| Counter) :| Counter` is that view: the door returns its source.
`(ints :| Counter) :| Small`, where *fits* admits `Small` over the view and
`Small` hides again everything `Counter` hides, is `ints :| Small`, its members
built over `ints` under one seal. A view of a view that shows a part its
source hides is refused: with `SIG Shown = #[(VAL zero :Any)]`,
`(ints :| Counter) :| Shown` is refused, since built over `ints` it would
unseal `zero`. So every view sits directly over a body-born module or a
re-view, and a chain of views over one module never grows. A view's nested
module member is a view of the underlying's nested member in turn, with a
carrier for each parameter of the nested signature its application leaves
unpinned, and so is a module a function member returns through the view's
barrier. A carrier lives in the
[branch](../lattice/src/types/identity.md#storage-a-root-and-its-branches) of
the region its view is tied in, so a view minted at each hop of a loop is
released with the hop. A transparent
ascription, `m :! Counter`, is no view but a retype: it shows what each
parameter solves to, and hides every member `Counter` does not declare.

A carrier hides the parameter's bound too. Under
`SIG Counter FOR ALL #{Carrier: Number}`, the bound decides which modules fit,
so a module whose `zero` is a string is refused, and nothing more: outside the
view `m.zero` is opaque, taken by no slot but one naming its carrier and equal
only to a value sealed under that carrier. Only the view's own functions, behind
their barriers, see the number it seals. A `WITH` pin is held to the bound as
well, since no module fits `Counter` outside it: the view's carrier is read
at the bound it was sealed under, so a function over
`m :(Counter WITH {Carrier = Cr})` and `FOR ALL #[Cr]` takes the view, while
one over `FOR ALL #{Cr: Number}`, whose body may treat `Cr` as a number, does
not.

A **path type** names a type member through a module-valued expression:
`m.Carrier` through a name, `p.Carrier` through a parameter, `(MAKESET ints).Set`
through a call. Nothing is refused for its spelling. Where the load sees what the
member is — a body's binding, what `:!` solves, a pin — the path is that type. A
carrier, or a member of a module the load cannot see into, stands for whatever
the module carries, so `m.zero` and `m.succ` read through
one path are known at load to share a type, and a call solving one variable from
both solves it the same way at every run. What the load can say of two paths is
[below](#the-load-and-the-run).

A head parameter read through a parameter, or a binder annotated with a type,
whose declared type leaves it unpinned is what the module fits that type at.
Under `SIG Mapper FOR ALL #[Carrier]`, a parameter
`p :Mapper` bound to an opaque view reads `p.Carrier` as the view's carrier, and
bound to a plain module as the type its members realize `Carrier` at, whether
or not the module binds a type member of that name. So a quantified member over
`Carrier` is instantiated at `p.Carrier` and agrees with what `p` holds at every
run. A type member the module binds is read through the module itself:
`raw.Carrier` is `raw`'s own binding, even where `raw` realizes `Mapper`'s
`Carrier` at another type. *Fits* reads no member of that name, since a
signature may leave out members, and a module fitting a narrower signature on
the way would lose it.

A path through a root declared at a `FOR ALL` name reads through the name's
bound: it is what the name's binding fits the bound at. Under
`EXPR FOR ALL #{Outer: Counter} #(WRAP m :Outer)`, `m.Carrier` is the pin
where the bound pins `Carrier`, the member's type where the bound declares
`Carrier` a manifest member, and otherwise what `m`'s module fits `Counter`
at; over a binding that is a union of modules, it is the union of each
module's. A bound that declares no `Carrier` refuses the load as
`NoSuchMember`. Where the bound leaves `Carrier` unpinned, the answer depends
on the binding. In `WRAP`'s body, and in a head nested there, `Outer` is a
name the run binds, so the path is a
[derived name](../src/build/README.md#derived-names) (`PathThrough`) each
binding of `Outer` answers, between `Never` and `Any` at load. In `WRAP`'s
own head, `-> m.Carrier` is a piece of `Outer`'s solution
([quantified types](quantified-types.md#what-a-body-may-ask-of-a-for-all-name)).
This loads and prints `1`:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0))
EXPR FOR ALL #{Outer: Counter} #(WRAP m :Outer) -> Number = #(
  LET z :(m.Carrier) = m.zero
  1
)
PRINT (WRAP ints)
```

A path through a root declared at a meet of signature types, or at a name
bounded by one, is the one type at which the module fits every part declaring
the member. A module may fit the meet with no such type: `odd`, whose `zero`
is `0` and `count` is `"c"`, fits `(Counter WITH {Carrier = Number}) & Tally`,
each part at its own `Carrier`. So the load takes such a path in a body only
where every module fitting the meet has the member — one part declares it, the
parts declaring it fix it alike, by a pin or a manifest member, or each leaves it open under one bound and
reads it only covariantly — or where the root is a parameter whose own head
reads the member, which makes a call over a module lacking it no match. Any
other is refused
([the elaborator](../src/elaborate/README.md#what-a-type-expression-is)).

## Declaring a module's type

A function that returns a module declares the signature the module fits.
`Module` is refused as a callable's declared return and as an `EVAL`'s
declared result, as an erasing type is
([gradual typing](gradual-typing.md#erasing-types-and-opaque-values)), so a
functor names its result's signature, pinned over its head's names where a
caller reads a member's type. This loads and prints `5`:

```koan
SIG Boxed FOR ALL #[Sample] = #[(VAL sample :Sample)]
EXPR FOR ALL #[Elem] #(BOX x :Elem) -> (Boxed WITH {Sample = Elem}) = #(
  MODULE made OVER #[x] = ((LET sample = x))
)
LET n :Number = (BOX 5).sample
PRINT n
```

A call's type is its function's declared return with the call's solution
written in, `Boxed WITH {Sample = Number}` here, and the module it builds is
read through the body ([a call unfolds](#a-call-unfolds)), so a type member
read through the call is one type wherever it is written.

A slot takes a module at a signature, at `Module` or at a `FOR ALL` name. A
slot declared at a signature or at `Module` is a module binder, and a
`:Module` slot takes any module, which the body narrows with `:!`. A slot
declared at a `FOR ALL` name is a module binder where the call's binding binds
the name to a module type, so a module passed through it is traced as one
passed through a signature slot is. This refuses the load and prints nothing,
since under the binding `VIA strs` gives, `USE` reads `strs.zero`, a `Str`,
where `NEEDS` takes a `Number`:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE strs = ((LET zero = "a"))
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
EXPR FOR ALL #[Elt] #(VIA o :Elt) -> Number = #(USE o)
PRINT "start"
PRINT (VIA strs)
```

A module read out of a field, an element or a `VAL` member declared `Any` is
opaque: the load holds it at `Any`, and refuses narrowing it with `:!` or a
`MATCH … WITH` guard, since the module so held would be a module binder no
name reaches. A program that holds one of a closed set of types declares their
union, and one that holds any of an open set declares a signature the modules
fit.

## Applicative by content, generative by effect

Koan has no switch between generative and applicative modules. A functor
applied twice to arguments of equal content builds modules of equal content, so
their types are one: `(MAKESET ints).Set` names one type wherever it is written.
Two applications differ in their types exactly where the modules they build
differ in content — a different argument, or a different captured value.

Every effect is a monadic value, so a fresh value comes only from an effect. A
functor that must mint new types at each use — a symbol table whose keys index
only its own table — draws a fresh value from an effect and captures it, and
each run of that action builds a module of new content. A functor that only
logs while it builds leaves its module's content, and its types, unchanged: the
log is an effect of the build, not a capture of the module. The load tells the
two apart by the function's effect row: a call whose row names no effect
[unfolds](#a-call-unfolds) into the content it builds, and one whose row
names an effect builds an action, so a module bound by running it is a leaf the
load cannot see into.

## The load and the run

A verdict the load reaches holds under every binding, a run's among them
([gradual typing](gradual-typing.md#the-load-and-the-run-agree)). The load
reads each module-valued expression as a **content tree** off the program text.
A tree's nodes are content, the same parts the run digests, and its leaves are
what the load cannot see:

| the expression | its tree |
|---|---|
| `MODULE n OVER #[x Elt] = (…)` | a **body**: its resolved code over the trees of what it captures |
| a closure, or closures tied into one knot | a **knot**: each closure's code and instance solution over the trees of what it captures, a closure reaching a fellow by its index |
| `e :\| Counter` | a **view**: the signature application and `from*`, what *fits* solves over `e`'s underlying, over the tree of that underlying — behind any retype and any view |
| `e :! Counter`, and wherever the run retypes a module — an annotated binder, an unfolded call's parameter or return, a member read | a **retype**: the signature application pinned at what *fits* solves, over the tree of `e` |
| a value the load can compute, such as a literal | its digest |
| a name bound by `LET m = e` or `MODULE m = …` | the tree of what it is bound to |
| a record `{inner = e}`, or a construction `(Next.More e)` | a **building** node: the record or variant over the trees of its parts |
| a member chain, `e.inner` | through a body, the tree of the member's binding; through a building node, the tree of the field's part |
| a value name `USING e SCOPE (…)` surfaces | the member it names, read as a member chain through the tree of `e` |
| `it` in an arm of `MATCH s …` | an **arm** node over the tree of `s`: the payload of the arm's variant under `UNDER`, `s` at the arm's guard under `WITH` |
| a call, `(MAKESET ints)` | the tree the function builds, [unfolded](#a-call-unfolds) |
| a parameter `p`, or a member chain through one, `p.inner` | a **leaf**, keyed on the binder and the chain |
| anything else | a leaf, keyed on the binder of the `LET` that names it |

A leaf no binder names — a `MATCH` written inline, a module read out of a list —
is unlike every tree, its own text written elsewhere included. A knot holding
anything but closures — a data node, a quote — is a leaf.

A building node is closed where its parts are, and digests as the run digests
the record or variant at the type it is built at. An arm node is never closed,
since the run picks the arm from the scrutinee's value; its identity is keyed
on the arm and the scrutinee's tree, as a leaf's is on its binder.
[Tree application](../src/dispatch/graph/README.md#the-domain) evaluates one over closed
content, and only where the run would take that arm: under `UNDER`, it is the
payload of the building node's variant; under `WITH`, the scrutinee retyped to
the guard.

A list or dictionary literal is no node, so a tree's **horizon** stops at a
list or a dictionary, a parameter and a call the load does not unfold. A module
past it — one read out of a list — is known only by the exact type the load
gives it, and where that type is a view's, the view's own members only as its
signature declares them. A member declared at an application that fixes each
parameter of its signature is read as a module of that application, at any
depth; one whose application leaves a parameter open the load cannot read
further. The load does not look into a list or a dictionary: what lies past
the horizon, the run reads off the values.

The load computes a node's digest through the run's own recipe for it, read
over the digests of the node's parts, so the load and the run cannot key one
content two ways.

### A read is read through its root

A member read `o.inner`, a field read `rr.c`, a callee read by a member
chain, `held.g`, and a call's result called in place are no bind sites of
their own. The load reads each through its **root**: the root's content
tree, as the table above reads a member chain and a call that unfolds, or the
root's static type pinned at its paths
([static types](../src/dispatch/README.md#static-types)). So a read written
in place is typed as its `LET` spelling is, two reads of one chain share a
class, and a question over the read is owned by the root's bind site. A call
whose callee is read this way passes its callee's names as a call by name
does ([edges](binding-graph.md#edges)), and a path steps through a record
value's field as it does through a module's member.

A **holder**, a bind site of its own that the run binds as the value lands
([the binding graph's text](../src/build/README.md#the-binding-graphs-text)),
stands only at the horizon: a call the load does not unfold, or an `EVAL`
typed at a module type. A `MODULE` binder whose signature the load cannot compute
keeps its body's tree, so the load reads what it knows of the content — which
members the body binds, the pins a retype over it shows — but is exactly the
type it carries, which the run binds at its statement, whatever tree the load
built.

### A call unfolds

A call is typed by the signature its function declares
([declaring a module's type](#declaring-a-modules-type)), and its tree is what
the body builds. The load summarizes each function by the tree of the module
its body returns, its parameters as leaves. At a call it substitutes the
arguments' trees for those leaves and the call's solution for the function's
type parameters, so
`(MAKESET ints)` is the tree `MAKESET` builds over `ints`. The load reads a
functor through its body, not its signature alone, as the run identifies a
module by its content. A tree's types may be written over the names a run
binds: a type name the body captures is the type value it names, into which
the call writes its solution, and a binding writes its types in as it
substitutes the tree's leaves.

A keyworded call whose text selects no one overload is a leaf keyed on the
call — its candidates and its arguments' trees — so two writes of one call are
one tree at load and under every binding, and a binding that selects one
overload unfolds it there as a load with that binding declared does. Two
`LET` binders holding the call hold one tree, so a binding of either gives
both that content: a path read through one is answered by whichever of the two
the run has bound. Any
other call that does not unfold is a leaf too: one of a function a parameter
holds, one of a recursive function, or one whose result is chosen by a `MATCH`
or read out of a list or a dictionary. Bound by a `LET`, it is keyed on that
binder, so after `LET s = (make p)` over a function parameter `make`, `s.zero`
and `s.succ` share a type; written inline, it is unlike every tree.

A leaf inside the function's body is bound once per call, so an unfolded tree
keys it on its binder and on what the call substitutes: the arguments' trees
and the solution. Under

```koan
EXPR #(BUILD elem :Ordered) -> Counter = #(
  (LET start = elem.compare)
  (MODULE built OVER #[start] = (LET zero = start))
  (built :| Counter)
)
```

`start` is a leaf, and `(BUILD one)` written twice is one tree, while
`(BUILD one)` and `(BUILD two)` are two: each call's `start` is a fact about
its argument.

### Comparing two paths

A path reads a member, so two paths are compared at their members. Where the
load sees what both members are, they compare as those types do. Otherwise one
rule reads the two trees:

| the two paths | at load |
|---|---|
| the same member of identical trees, each leaf keyed alike | *always* one type |
| two carriers over closed trees, where the trees differ or the carriers name two parameters of one view | *never* one type |
| otherwise | *maybe*, and the run compares carriers |

A tree with no leaf is a **closed** tree: the load computes the digest the run
keys the carrier on, so the load's type is the run's carrier. A tree with a leaf
gives a rigid type, a variable of the load's own that the run binds by reading
the member off the module the path's root names. The variable is the path's
**class**'s, named by the class's content — the member, the application it is
read through and the tree's identity — so two paths read alike off identical
trees share it, whatever order the load reads them in. It is read from outside
through its bound, `Any`, and no value carries it. Where the root lies outside
a callable, the callable keeps the variable only where a binder it reaches —
one of its own text's, or one it captures — holds a module of the class's
tree, itself or as a member ([paths](../src/dispatch/README.md#paths)). So two paths over
trees with leaves are *maybe* wherever their trees differ, even in content.
Every equality the load draws holds at the run, and a *maybe* the run settles
either way contradicts nothing the load said.

A type expression reads a path as a member read does, a call in it unfolded, so
`:((MAKESET ints).Set)` written at two sites is one type. One rooted at an
inline call whose tree holds a leaf is refused: the run builds no module there
to read the member from.

## In the literature

| Koan | Known as | Source |
|---|---|---|
| A functor's result types fixed by the functor and its argument | applicative functors | Leroy, *Applicative functors and fully transparent higher-order modules* (1995) |
| A pure application applicative, an effectful one generative | purity decides between applicative and generative functors | Rossberg, Russo and Dreyer, *F-ing modules* (2014); Dreyer, *Understanding and evolving the ML module system* (2005) |
| `m.Carrier` | path-dependent types | Leroy, *Manifest types, modules, and separate compilation* (1994); Amin, Rompf and Odersky, *Foundations of path-dependent types* (2014) |
| A fresh type only through an effect | the rank-2 state thread of `runST` | Launchbury and Peyton Jones, *Lazy functional state threads* (1994) |
| Identity by content digest | content-addressed definitions | the Unison language |

One departure matters when reading those sources. OCaml keys an applicative
functor's result on the argument's *path*, so two separately built modules of
equal content give two types; koan keys it on content, so they give one.

## Open work

- [Effects](../roadmap/features/effects.md) — effect rows, composite effects, and
  a module bound from an action as a leaf.
- [A callee read by a member path or a call's result](../roadmap/module-tracing/callees-read-by-path.md)
  — a callee read through its head's content tree.
- [A module read out of a nominal parameter](../roadmap/module-tracing/nominal-parameters-traced.md)
  — a path through a record's field.
- [A view hides by type alone](../roadmap/types/views-hide-by-type.md)
  — a view's barrier made of its types, and every nested module member a
  view, whether or not its signature hides a parameter.
