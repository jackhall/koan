# The relations

Part of [the type lattice](README.md)'s design.

Two relations, and the split is the point. [`is_subtype_of`](order.rs) is **the
order**: reflexive, transitive and antisymmetric, memoized through the
verdict tables, and it **never solves**. It relates **concrete types
and nothing else** — it takes `KType`s — and two signature types compare by
their applications' pins. It is what every construction reads: interning, a
canonical union, `join`, `meet`, an overload set's subsumption, a cache key.
[`fits`](order.rs) is what every **question** reads: admission, a static
verdict, ranking, a settled ascription, the return check, the view door. It
takes parametric types and schemes, and solves: a scheme fits
another when some instantiation of its group puts the instance under the other,
and a module's signature fits a declared one when its members do. It holds the
**rigid rule**: a variable lies under its bound and everything above it, and
above only itself, `Never` and its lower end. A
[projection](vocabulary.md#the-node-vocabulary) is such a variable, between the
piece of its base's lower end and the piece of its base's bound, so
`(FIELD f OF Elt)` with `Elt` bounded by `:{f :Number}` lies under `Number` and
over only itself and `Never`. An opaque carrier is no
variable but an atom: it reveals no bound outside its view, so above it lie
only itself, a union holding it, and `Any`, and below it only itself and
`Never`. *Fits* contains the order and is
reflexive and transitive, but two handles may fit each other, so nothing is
built from it. `satisfied_by` is *fits* read from a slot's side. Each relation
records its verdict under its own `Relation`, by handle pair, so a caller
compares no slot types of its own. *Fits*, the unifier, and the ranking and
judging relations are the only relations that read a parametric type.

There are no tie-break tiers: nothing ranks a token leaf against `Str`, a
nominal slot against a kind slot, or a constrained slot against an
unconstrained one. Those are not subtype facts, and a dispatch that must choose
between two unrelated slot types has an ambiguity, not a verdict.

**The guard set lives in `order.rs` and only there.** The two relations are one
descent, the `Order` lockstep, which differs between them at its leaf alone, and
a nested pair goes back through the entry point of the relation it was asked
under. Every reader of either — the unifier's leaf, the specificity verdict,
*fits*' value-slot rule — reaches it through `is_subtype_of` or `fits`, so there
is no second descent to keep in step with this one. The unifier's own walk,
over a declared type holding variables, keeps only the order's two extremes
([solving](solving.md#the-unifier-collects-it-does-not-bind)).

**An application lies under its family.** Two applications of one family are
ordered argument by argument, covariantly, and an application lies strictly
under the bare family it applies, which stands for every application of it.
Covariance is sound because a family's representation is covariant in its
parameters: the elaborator refuses one placing a parameter at a contravariant
position or inside a [pin](#signature-types), which
[`quantifies_noncovariantly`](chain.rs) finds.

[`join`](lattice.rs) **is not a walk.** It is the larger operand when the two are
ordered and their canonical union otherwise, which is what makes it associative —
a structural join stops being associative the moment `a ≤ a | b`. `meet`,
spelled `A & B`, is the binary driver's rebuilding instance and is total: a pair
with no common refinement meets at `Never`, which is always a sound lower bound.
Both take and return `KType`s. The four laws — commutativity, associativity,
idempotence and absorption — hold by handle over every concrete type, and that
is what fixes both operations. A meet over a `FOR ALL` variable or a head
parameter is refused where the program writes it, save a meet of signature
types ([the elaborator](../../../src/elaborate/README.md#what-a-type-expression-is)):
each call solves the variable, so the meet cannot be taken at load, and only a
signature meet, a set of applications, keeps it symbolic.

**A union holding a variable keeps it.** [`union_of`](chain.rs) reduces the
concrete members among themselves by the order and keeps every parametric
member beside them, even one whose bound lies under a concrete member:
`Elt | Number | Str` stays three members with `Elt` bounded by `Number | Str`,
and fits `Number | Str` both ways. `Any` absorbs a variable too, since that is
the top's definition rather than the order. An opaque carrier is concrete, but
it lies under no member but `Any`, so a union keeps it beside the members its
source's bound would have covered: `Carrier | Number` stays two members.

**The solver's meet** is private to the lattice. Where a solve meets two
parametric types — a variable's least instance over its upper contributions
alone, or the value slots *fits* pools from an offered signature — it relates a
variable by the rigid rule. A value slot several offered applications give
types holding a variable is pooled to that meet only where it is one of the
offers: `Elt & Number` is `Never` by the rigid rule and `Number` where a run
binds `Elt` to `Number`, so elsewhere the slot keeps every offer, read first
at the meet of the offers read above their variables, and it fits where some
offer does. A union meets member by member, each member against
the other side *whole*, so a variable whose bound spans several members
survives: with `Elt` bounded by `Number | Str`, `(Elt | Bool)` met with
`Number | Str` is `Elt`.

Because the order never solves, its laws hold **by handle over every concrete
type**, signature types included: two handles that lie under each other are one
handle. A scheme never reaches the order, and two that admit each
other do so in *fits* alone — `∀Elt :{x :Elt, y :Elt} -> Elt` fits
`∀A B :{x :A, y :B} -> A | B` at its instance over `A | B`. A union and an
overload set keep the first of two concrete members that lie under each other,
and [`unsubsumed`](order.rs) is where they do; an overload set keeps every
scheme it holds, deduplicated by handle.

## Signature types

A signature type reads as a **set of applications**
([signatures.rs](signatures.rs)), an application being a declared signature
with some of its head parameters pinned: a `Signature` is the one application
pinning nothing — the empty signature, `Module`, is the empty set — a
`SignatureApply` is itself, and a `SignatureMeet` is its members. In the order,
one application lies under another of the same signature when its pins include
the other's, each at an equal type, so `Stack WITH {Elt = Number}` lies under
`Stack`, and two different pins of one parameter are unordered, even `Number`
and `Number | Str`. A pin is compared by identity, so a pin holding a variable
is read through its bounds by a rule of its own
([read through intervals](solving.md#substitute-then-ask)), never at the
application's variance. A set lies under another when each application of the upper
lies above some application of the lower, so the empty set is the top. The meet
of two sets is their union less each application lying above another, which
makes it exact: `(Stack WITH {Elt = Number}) & (Stack WITH {Elt = Str})` holds
both applications and lies under each. **The module lattice has no join of its
own**, since two unordered signature types join to their union. Whether one
declared signature's members include another's is a question for *fits*, never
the order.

[`sig_fits`](sig_relations.rs) is *fits* over two signature types. The offered
side fits each asked application on its own, its members pooled across the
offered applications: each manifest member equal, each value slot under the
declared type, each keyworded member satisfied by some offered overload at its
key, and each operator group covered at an equal mode. An asked application's
unpinned head parameters are solved first, as a call solves its group — one
collector, to which each asked member contributes what the offer gives it, and
the [least instance](solving.md#the-unifier-collects-it-does-not-bind) taken — and then
every member is checked under that solution. A variable is read by its side:

| | offered side | asked side |
|---|---|---|
| a member's own `FOR ALL` variable | solved afresh for each member, as a call solves it | rigid |
| an unpinned head parameter | one rigid unknown per application, bounded by `Any` | one variable, solved and discarded |
| a pinned head parameter | the pin | the pin |

A head parameter's bound decides which modules fit and reveals nothing to a
reader, so what stands for one opaquely lies under `Any` alone: an opaque
carrier, and the offered side's rigid unknown for its own unpinned parameter.
Under `SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]`,
`Counter` offers no `Number`, and does not fit `#[(VAL zero :Number)]`. The
one place either reads a bound is the check of a type against an asked head
parameter's bound ([`within_head_bound`](unify.rs)) — a solved parameter's
([`Collector::heads`](unify.rs)), an asked application's pin, and a pin a solve
reaches — and there each reads
as an interval, from itself up to the bound it met — a carrier's its view's
source's, an offered unknown's the one it was declared under — taken from
above by variance: the met bound at a covariant position, the carrier or
unknown itself at a contravariant one. So a view fits the signature it was
ascribed to, `Counter` fits `SIG FOR ALL #{Width: Number} = #[(VAL zero :Width)]`,
and a view offering `k :(FN (x :Carrier) -> Null)`, which accepts only sealed
values, does not fit one asking `k` at a bound of `(FN (x :Number) -> Null)`. A
`FOR ALL` bound, which its body reads, takes neither. Reading the bound
anywhere else would break transitivity: a view of `Counter` fits `Counter`, but
its carrier lies under no `Number`.

No module fits a signature pinned outside a parameter's bound, so each pin of
an asked application must lie within its parameter's bound, read the same way,
unless the offered side pins that parameter alike. Under
`Counter FOR ALL #{Carrier: Number}`, `Counter WITH {Carrier = (Number | Str)}`
is fitted only by an application holding that very pin, as the order relates
it, and the load refuses a closed pin so written
([the elaborator](../../../src/elaborate/README.md#refusals)).

For each asked keyworded member, one offered overload at its key contributes,
each tried in turn: pooling a key's overloads would make *fits* not transitive.
A module with a `PUSH` at `Number` and one at `Str` fits the meet of `Stack`'s
two pinned applications, which lies under `Stack`, so it must fit `Stack` too,
and it does, at the first overload's `Elt`. An offered overload with a group of
its own contributes nothing and is checked after the solve. *Fits* asks only
that some overload satisfy each keyworded member, so a tie is an ambiguity where
a call meets it; refusing one would break transitivity the same way. A module's
self-signature stands on the offered side like any signature, and on the asked
side compares by handle. A member's variable may solve to any type, a signature
holding a quantified member included: containment by instantiation is
undecidable in general, so *fits* is what the collector answers, and a relation
it misses is refused at load and at run alike.
[`fits_application`](sig_relations.rs) hands back what one application solves
each parameter to — the pins, then the solution — which
[the view door](../../../src/knot/module/README.md#the-view-door) reads, and
so does a [member piece](solving.md#a-piece-of-another-variable). A keyworded
member whose offered bucket ranks its slots otherwise fails as
`RankingMismatch`. `shape_specificity` ranks two candidates under one bucket key
— and it reads shapes alone, since a function type ranks in no bucket. It
compares them class by class through the class walk the solve shares, which
pins a piece variable at its base's class, so
`FOR ALL #{Elt: :{size :Any}} #(SIZE n :(Elt.size) OF x :Elt)` outranks
`FOR ALL #[Av, Bv] #(SIZE n :Av OF x :Bv)`
([priority classes](solving.md#priority-classes)).

## Quantified binders

A scheme is the one quantified binder. It relates to another type only in
*fits*, and there by **instantiation**, not structurally: some instantiation of
the subject's variables, each under its bound, must put the instance below the
other with the other's variables rigid. So a pair holding a scheme never pairs
child by child. The binary walk takes a union on either side set-wise first,
which keeps *fits* transitive through a union — a scheme that fits a function
type fits a union holding that type — and hands every other pair holding a
scheme to the leaf, which reads both bodies, a plain type being its own. [`admits_shape`](sig_relations.rs) is the clause for two shapes,
position by position; [`admits_function`](sig_relations.rs) is its twin for two
function types, name by name — each parameter pair asking the candidate's
parameter to lie under the declared one and the return pair the reverse, then
one `solve`. A function and a shape never fit each other, a scheme over either
included. The order, `join` and `meet` never read a variable's
[binding](vocabulary.md#the-node-vocabulary). *Fits* reads a piece binding in
both its clauses. The clause for two shapes runs the class walk the solve
shares and so pins a piece variable at its base's class
([priority classes](solving.md#priority-classes)): a signature's head then
promises only calls its overload admits. The clause for two function types
solves as a call by name does
([a piece of another variable](solving.md#a-piece-of-another-variable)): one
solve over every pair with each piece free, whose answer for a piece it
drops; then each piece pinned to the piece of its base's solution; then,
with every variable pinned, each pair whose declared side mentions a piece
admitted again. A base solved to one of the candidate's rigid variables has a
piece only where the candidate's group has a piece variable over that
variable at the same step, which is the piece; otherwise the pair does not
fit. So a module member returning `m.Carrier` over `m :Outer`, under
`Outer: Counter`, fits no signature member over the same `m` that returns
`Number`, and a scheme with a piece fits itself. A variable a slot binds is
instantiated in either clause as any other is. The typed handles keep a scheme out of the order's doors, and the
order itself puts one under no callable type but itself, which the equality
guard answers, and under its family top, `Value`.

The solve asks only that each variable's pair of ends denote some type
([the unifier](solving.md#the-unifier-collects-it-does-not-bind)); it picks no instance.
[`instance_under`](sig_relations.rs) shares `admits_function`'s solve, pieces
pinned as there, and picks one: the least instance of a function scheme under
a function type it is wanted at, each variable bound to the least instance of
its pair and each piece to its pin, handed back
as a [solve record](solving.md#the-unifier-collects-it-does-not-bind) that
says whether a run reproduces the solve. It fails
where the scheme does not fit that type, and names each variable no
contribution reaches rather than read it as its bound. The instance fits the
wanted type, and need not lie under it in the order: a signature is ordered by
its applications, so an instance returning a signature fits a wanted
signature asking for no member without lying under it. Where the wanted type
names lexical variables, the instance fits it at every binding of them, each
entry of the solution so bound within its variable's bound.
Width is the order's own either way: a function subtype asks for no name its
supertype does not.

**Instantiating a scheme substitutes its body.** The body's positions read the
scheme's variables free, so one substitution of the body through a call's
solution, in group order, is the plain callable that call has, function or
shape alike.

**A scheme keeps every variable it declares.** Both doors that mint one —
[`shape_scheme`](chain.rs) and [`function_scheme`](chain.rs) — intern the
plain body first, its `Quantified` positions indexed in declaration order. Then
they number the group off the body alone ([numbering.rs](numbering.rs)), so
two schemes that differ only in their variables' names or declaration order
are one handle. A variable is numbered at its first occurrence in a walk that
reads only what is ordered: a shape's slots in element order, a function's
parameters in **symbol-sorted key order** — a parameter record's identity is
order-blind, so the numbering must be too — then the return, a record type's
fields and an application's arguments and pins by name; a slot binding a
variable is an occurrence of it there. A piece variable is numbered at its
first occurrence like any other, and its base, which the door takes by
declaration index, is renumbered into group order with the group. A union or a meet is a
set whose canonical order depends on the indices of the variables inside it,
so the walk defers each one; a deferred set's members are then ordered by a
key that reads no index, numbered variables at their numbers and every other
at one placeholder per bound, and walked in rounds while some key is unique.
Members a round leaves tied are settled by a search: each variable of the
first tie is numbered next in turn and the least result kept, one branch per
class of variables a swap leaves the scheme unchanged under, so a symmetric
tie takes one. A variable no position names comes last, by bound. The body is
substituted into that order, and the scheme interned over it. No variable is
dropped, so a call solves each one: under
`EXPR FOR ALL #[Elt] #(KIND x :Elt) -> Type = #(Elt)`, `KIND 1` binds `Elt` to
`Number`. The names are render-only, and the digest feeds the group's arity,
each variable's bound and its binding — which kind, then the slot binding it,
or a piece's base by group index and its step — so
two alpha-variants are one handle, a piece's base renumbered alike, while
`EXPR #(CAST x :Number FROM Src :Type TO Dst :Type) -> Dst` and the same head
returning `Src` are two. The door hands its
caller back the declaration-index → group-index map alongside the handle, which
is what a call needs to bind each type parameter to its solution. A rebuild
that reaches inside a scheme numbers its group again the same way, so a rebuilt
scheme is the one the doors would mint for it.
A variable no argument reaches binds its bound, the least instance of
`[Never, bound]`.
