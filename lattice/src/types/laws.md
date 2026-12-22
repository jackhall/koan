# The laws

What the lattice promises, what rests on each promise, and what breaks without
it. Part of [the type lattice](README.md)'s design.

A broken law is rarely visible where it is broken. Nothing panics. Some later
reader — a union, an overload set, a static verdict — gets an answer that
depends on something it should not, and a program misbehaves far from the
change. Each law below therefore names the readers that rest on it and gives
the smallest case that goes wrong without it. The cases describe a lattice
with the law removed, not this one.

## A value's type is concrete

**The law.** A type is **concrete** or **parametric**. A parametric type holds
an unsolved variable: a `FOR ALL` name, a signature's head parameter, a lexical
variable or a projection of one, a path class's variable, or a quantified callable's whole type. Every value but a quantified
callable carries a concrete type, and the order, `join`, `meet` and a union's
canonical shape relate concrete types alone. An unsolved variable is a pair of
ends, `[lower, bound]`, or a solved type. It is never read as its bound.

**What rests on it.** Every law below. The order can be a partial order by
handle only because no variable reaches it.

**What breaks.**

- *A variable read as its bound.* Under
  `EXPR FOR ALL #[Elt] #(KIND x :Elt) -> Type = #(Elt)`, `KIND 1` answers
  `Number`, since the call solves `Elt`. Read `Elt` as its bound and the slot
  is `:Any`, nothing is left to solve, and `KIND 1` answers `Any`. The same
  reading puts `FOR ALL #[Elt] :{x :Elt} -> Null` and `:{x :Any} -> Null`
  under each other, which costs [antisymmetry](#the-order-is-a-partial-order).
- *A parametric type among concrete ones.* The concrete lattice promises more
  than *fits* does: antisymmetry by handle, and an exact `join` and `meet`.
  A scheme or a variable let into one concrete type does not stay there. The
  list that holds it, the union that names it and the record type with a field
  of it are each built by the order, so each now holds two handles that fit each
  other, or a join that is not least, and every reader of those inherits the
  weaker guarantee. This is why a program may name a quantified type only as a
  signature member's whole type: a signature is sealed content, a leaf every
  relation treats as one, so the scheme inside it never reaches the order
  ([quantified types](../../../design/quantified-types.md)).
- *A variable in a built type.* A list's type is the `join` of its cells'
  types. `join` reads the order, which has no rule for a variable, so a cell
  typed by one has no place in the result.

**What enforces it.** The typed handles
([identity](identity.md#typed-handles)). Only the lattice wraps a raw handle,
every door is generic over its children's handle, and a `KType` asked of a
parametric child is a compile error, pinned by a `compile_fail` doctest on
`TypeChain::list`. `TypeChain::concrete` is the one checked conversion, and
`TypeChain::concrete_declared`, its lift over a declared type, is built on it:
a scheme is closed only where no variable but its own group's is reachable
from it, its body included, so a member scheme over a module parameter's
path reads as open.

## The order is a partial order

**The law.** Over concrete types, [`is_subtype_of`](relations.md#the-relations)
is reflexive, transitive and antisymmetric **by handle**: two handles that lie
under each other are one handle. It holds no unification, so no variable is
instantiated to make an answer come out.

**What rests on it.** Everything that is *built*: a canonical union, `join`,
`meet`, a value's type memo, an overload set's subsumption, a verdict's cache
key.

**What breaks without antisymmetry.** Two handles then stand at one place in
the order. A union keeps the first of two members that lie under each other,
so `a | b` and `b | a` are two handles for one type, and every reader that
compares handles disagrees with every reader that asks the order:

- two `MATCH … WITH` guards naming the two spellings are not refused as
  repeated, and the second arm is dead;
- a module whose manifest member is the one spelling is refused by a signature
  that names the other, since a manifest member must be *equal*;
- a list's type depends on which cell came first.

**What breaks without transitivity.** The usual way to lose it is to compare a
concrete type with a parametric one by reading the variable as its upper
bound. Take `Left` and `Right`, each bounded by `Number | Str`. `Left` lies
under `Number | Str`, as the rigid rule says. Read `Right` as its bound and
`Number | Str` lies under `Right`. Yet `Left` does not lie under `Right`: they
are two variables, and a call may solve one to `Number` and the other to
`Str`. The approximation is unsound on its own account too, since it puts
`Str` under `Right` where a call binds `Right` to `Number`.

- A union drops each member that lies under another. `Left | Number | Str |
  Right` drops `Number` and `Str` under the approximated `Right` and keeps
  `Left | Right`, which admits neither a number nor a string to any reader
  holding the rigid rule. So [a union holding a variable keeps
  it](relations.md#the-relations), and reduces its concrete members among
  themselves alone.
- Ranking eliminates a candidate another strictly beats. Three candidates that
  beat each other in a cycle eliminate each other, and no candidate survives a
  call that all three admit.

An opaque carrier is a concrete type and no variable. It lies under itself,
under the bound its signature declares and whatever that bound lies under, and
above only itself and `Never`. It is never read *as* its bound: two carriers
bounded by `Number` are unordered, and `Number` lies under neither. Since its
bound may be a union, it may lie under a union and under no one member of it,
so a canonical union asks each carrier against its other members together:
`Carrier | Number | Str`, `Carrier` bounded by `Number | Str`, lies under
`Number | Str` and above it, and is that one handle.

**What enforces it.** `the_order_is_reflexive_and_bounded`,
`the_order_is_antisymmetric`, `the_order_is_transitive` and
`a_carrier_lies_under_any_alone` in
[tests/properties.rs](tests/properties.rs), over generated concrete types; the
`KType` parameters of `is_subtype_of`; and the one descent in `order.rs`, so no
second walk can drift from it.

## One type, one handle

**The law.** A type's handle is its content digest under two flags that are
not identity, and equal types have equal handles: comparing two types is
comparing two integers, with no structural fallback. So every canonical shape is part of identity — a union is flat,
deduplicated and holds no member under another; a record type's digest ignores
field order; a quantifier group is numbered by position, and a piece
variable's base renumbered with it, so two alpha-variants are one node; a
union of the three family tops is `Any`.

**What rests on it.** Handle equality stands for type equality everywhere: the
verdict table's key, a repeated-guard check, a manifest member, a pinned
application, an overload set's deduplication, and antisymmetry itself. A
piece variable's base is read by its index, so the solve also rests on the
index naming the base in group order.

**What breaks.** A door that interns a non-canonical node makes a second handle
for a type that already has one.

- `Value | Type | Code` left uncollapsed is a second top beside `Any`. It lies
  under `Any` and misses only what lies under no family top, such as a
  variable bounded by `Any`. A slot typed by it admits nearly what `:Any`
  admits and is a different type to every handle comparison.
- A union interned with a member under another, `Number | Number | Str`, is
  unequal to `Number | Str` and lies both under and over it: antisymmetry
  fails with no variable in sight.
- A group numbered by declaration order instead of first occurrence makes
  `FOR ALL #[Left Right] :{x :Right, y :Left}` and its renaming two types,
  which fit each other and share no handle.
- A piece's base left at the index its declaration gave it, while the door
  numbers the group by first occurrence, makes
  `FOR ALL #{Elt: :{size :Number}, Key: Any}` and
  `FOR ALL #{Key: Any, Elt: :{size :Number}}` over
  `#(SIZE n :(Elt.size) OF x :Elt AND k :Key)` two types, since the two
  declare `Elt` at different indices. They fit each other and share no handle,
  and in at least one of them the stored index, read in group order, names a
  variable other than `Elt`, so the piece is read off the wrong base.

**What enforces it.** Every composite is built through the chain's doors,
which canonicalize before they digest. `equal_content_interns_once`,
`union_of_is_canonical`, `a_union_holding_the_three_family_tops_is_any`,
`a_projection_is_canonical`, `alpha_variants_with_a_renumbered_base_intern_once`
and the two fixed-point laws over shapes and function types state it;
`a_handles_flags_are_not_its_identity` states that a handle's two flags never
reach its equality, hash or order, and `a_handles_flags_are_true` that each
names what its node is; [tests/golden.rs](tests/golden.rs) pins the builtin
vocabulary's digests, so an identity move shows in a diff.

## `join` and `meet` are exact

**The law.** `join` is the **least** upper bound and `meet` the **greatest**
lower bound. Both are commutative, associative and idempotent, each absorbs
the other, and `a ≤ b` exactly when `join(a, b)` is `b` and `meet(a, b)` is
`a` — all by handle. `Never` and `Any` are their identities.

**What rests on it.** `join` is the canonical union every container's type is
built from: a list's type is the union of its cells' types once
[`values`](../../../src/values/README.md#the-type-memo-and-satisfies) fills
their record values against each other, and nothing later descends into a
value to type it again.
A variable's least instance is the join of its lower contributions. `meet` is
the solve's upper end, the `&` a program writes, a retype's target, and the
test behind every *never* verdict and every refused return or ascription.

**What breaks.**

- *A `join` that is not an upper bound.* A list's memo then fails to cover one
  of its cells, and a slot `:(LIST OF Number)` admits a list holding a string,
  since admission reads the memo and never the cells.
- *A `join` that is not least.* A structural join would answer `LIST OF
  (Number | Str)` for `LIST OF Number` and `LIST OF Str`. That type also admits
  a list mixing numbers and strings, which neither operand does. The canonical
  union `(LIST OF Number) | (LIST OF Str)` lies strictly under it.
- *A `join` that is not associative.* The same structural join gives, over
  `LIST OF Number`, `LIST OF Str` and `Str`, either
  `(LIST OF (Number | Str)) | Str` or `(LIST OF Number) | (LIST OF Str) | Str`,
  by the order the three are folded in. A list literal's type then depends on
  the order of its elements, and so does every dispatch over it.
- *A `meet` that is too low.* Two types with a common refinement that meet at
  `Never` make a *never* verdict out of a call that would run, and refuse the
  load of a body whose result does satisfy its declared return.
- *A `meet` that is too high.* A list holding a
  `FN :{x :(Number | Str)} -> Null` and a `FN :{x :(Number | Bool)} -> Null`
  binds the `Elt` of `LIST OF (FN :{x :Elt} -> Null)` to `Number`, the meet of
  the two parameter types. A meet answering `Number | Str` lets the body pass
  a string to the second function.

**What enforces it.** `join_and_meet_are_commutative_and_idempotent`,
`join_and_meet_absorb_each_other`, `join_and_meet_are_associative`,
`never_and_any_are_the_identities` and `the_order_agrees_with_join_and_meet`.
`join` is the larger operand or the canonical union and never a walk, which is
what makes it associative.

## *Fits* is a preorder, and nothing is built from it

**The law.** [*Fits*](relations.md#the-relations) is reflexive and transitive,
and contains the order over concrete types. It is not antisymmetric: two
handles may fit each other. So every *question* reads it — admission, a static
verdict, ranking, an ascription, the view door — and no *construction* does.

**What rests on it.** Transitivity is what lets a program be read in steps: a
module that fits a signature can be passed wherever that signature fits.

**What breaks without transitivity.** A module with a `PUSH` at `Number` and
one at `Str` fits `(Stack WITH {Elt = Number}) & (Stack WITH {Elt = Str})`,
and that meet lies under `Stack`. If *fits* pooled the two overloads into one
solve of `Stack`'s `Elt`, the module would be refused at `Stack` directly:
`Number` and `Str` are no one type. The module could then be ascribed to the
meet and passed on as a `Stack`, but not ascribed to `Stack`. *Fits* instead
tries each overload in turn, and takes an ambiguity as a matter for the call.

Transitivity is lost too where a slot type no value inhabits is read as a call.
*Fits*' shape clause walks a shape's priority classes with the other shape's
slot types as arguments, each standing for every type a call carries under it.
`{x :Number} & {x :Str}` is `{x :Never}`, which no value inhabits. Read as a
call, it fixes a variable it reaches at that type, and a
later class refuses the other side's rigid variable against it, so where a
written-order shape `b` holds that slot, `a` may fit `b` and `b` fit `c` while
`a` does not fit `c`. So a slot type no value inhabits — `Never`, a record type
with such a field, a union of such types, a variable bounded by one — stands
for no call, and the walk solves no variable at it
([priority classes](solving.md#priority-classes)). Left out of the walk
entirely, it would break transitivity the other way: a scheme `b` would
admit it at any slot, where a ground shape `a` that fits `b` refuses it, so
`b` would fit `c` while `a` does not. So it must still fit its slot, read with
what the earlier classes fixed and every other variable free within its bound.
The type keeps its shape: canonicalized to `Never`, a lower end like `{a :Never}` could not tell the load
that the binding is a record type with field `a`.

Transitivity is lost a third way where the first class naming a variable fixes
it, reached or not. A reading that drops a union member naming the variable
moves its first mention to a later class, so narrowing one class widens the
next, and a type's reading above its variables then lies above no instance. So
a class fixes only what its admission reaches, and over slot types a variable
some calls reach and others do not is read as a lexical variable over
`[Never, bound]` ([priority classes](solving.md#priority-classes)).

**What breaks when something is built from it.**
`FOR ALL #[Elt] :{x :Elt, y :Elt} -> Elt` and
`FOR ALL #[Left Right] :{x :Left, y :Right} -> Left | Right` fit each other
and are two types. An overload set deduplicated by *fits* would keep whichever
was declared first and drop the other's registration; a union canonicalized by
*fits* would have a handle that depends on the order of its members.

**What breaks when a carrier and an offered unknown read a bound differently.**
A view of `SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]`
fits `Counter`, and `Counter`, whose own `Carrier` lies under `Number`, fits
`#[(VAL zero :Number)]`. Were the view's carrier to lie under `Any` alone, the
view would not: a module passed as a `Counter` would reach a slot its own
signature refuses. So both lie under the declared bound, everywhere, by the one
rigid rule. Were either read *as* its bound, a view offering
`k :(FN (x :Carrier) -> Null)` would fit a signature asking `k` at
`(FN (x :Number) -> Null)`, and a caller holding it as that signature would pass
a bare `5` to a function that accepts only values of the view's carrier.

**What breaks when a pin's bound is not read.** Under `Carrier: Number`, no
module fits `Counter WITH {Carrier = (Number | Str)}`: every module fitting
`Counter` has a `Carrier` within `Number`. Let *fits* compare members alone,
and a module whose `zero` is `0` fits it, so a function over that application
is handed a module whose `Carrier` its own signature says is a `Number`, and
reads it as `Number | Str`. Let the solve admit a pin by its occurrence alone,
and a call by name over `:{m :Counter, x :(m.Carrier)}` admits
`{m = ints, x = "s"}`, solving `Carrier` past its bound. So *fits* refuses an
asked pin outside its bound unless the offered side pins the parameter alike,
which keeps it reflexive, and the solve checks each pin it admitted over a
variable once every variable has its answer.

**What enforces it.** `fits_is_reflexive`, `fits_is_transitive`,
`fits_is_transitive_through_a_bounded_head_parameter`,
`fits_is_transitive_through_an_instance`,
`fits_is_transitive_through_an_uninhabited_slot`,
`fits_is_transitive_through_a_scheme_to_an_uninhabited_slot`,
`fits_contains_the_order`,
`a_fitting_shape_admits_every_call_the_other_does`,
`fits_bounds_the_signature_meet`,
`a_pin_outside_its_bound_fits_by_the_order_alone`,
`a_pin_at_a_carrier_reads_the_bound_it_was_sealed_under`, and, for
[`instance_under`](relations.md#quantified-binders),
`an_instance_exists_where_its_scheme_fits`,
`an_instance_fits_the_type_it_is_wanted_at`,
`a_call_by_name_solves_as_an_instance_is_taken`, which ties a call by name to
it, and, over a wanted type naming lexical variables bound as a run binds
them, `an_instance_over_lexical_variables_holds_at_every_binding`. Their generators,
and those of the specificity laws ranking rests on,
`specificity_flips_when_its_arguments_swap` and
`a_shape_below_another_admits_what_it_admits`, draw schemes whose groups hold
piece variables, function schemes' and shapes' alike, since *fits*' clause
for two shapes and the ranking pin a piece at its base's class
([priority classes](solving.md#priority-classes)) and its clause for two
function types, with `instance_under`, pins one off its base's solution
([quantified binders](relations.md#quantified-binders)). The typed handles keep a scheme out of every
construction: the order, `join` and `meet` take `KType`s.

## A solve does not depend on the order of its slots

**The law.** [The unifier](solving.md#the-unifier-collects-it-does-not-bind)
collects every contribution to a variable before it solves any. Each variable
is solved to a pair — the join of its lower contributions and the meet of its
upper ones with its bound — and the solve fails only where that pair denotes
no type. A call takes the pair's **least instance**; a relation asks only that
the pair denote some type. A
[piece variable](solving.md#a-piece-of-another-variable) is solved to the
piece of its base's solution, and no slot typed at it solves it, so a slot
typed at a piece admits the same calls written before its base's slot as
after it, but for the one case below where a union mentions the piece.

**What rests on it.** A call by name, whose argument record has no order;
*fits*' instantiation clause; a static solve, whose intervals must hold every
binding a call can reach. A head reading a piece of its own `FOR ALL` name
writes its slots in the order its sentence reads, so
`SIZE n :(Elt.size) OF x :Elt` reads the piece before its base, and its body
reads the piece off its base's lexical variable
([a head reading its parameters](../../../src/elaborate/README.md#a-head-reading-its-parameters)),
which a call's instance, writing in the piece variable's solution, must agree
with.

**What breaks.** Bind a variable to the first argument that reaches it, and
`FOR ALL #[Elt] :{x :Elt, y :Elt} -> Elt` over `{x = 1, y = "s"}` binds `Elt`
to `Number` and refuses `y`, or binds it to `Str` and refuses `x`, by which
field is read first. An argument record is read in symbol order, so renaming a
parameter changes which call is admitted. Collected, the call binds `Elt` to
`Number | Str` and both are admitted. Where a program wants one slot to fix a
variable for the next, it says so with a
[priority class](solving.md#priority-classes).

A union's members are another order the solve must not read. Wherever a solve
tries them, no member is chosen by its place: at a declared union at a
covariant position or a union inside a pin, every most specific member that
admits keeps its contributions, and at a carried union at a contravariant
position every admitting member does, so the union contributes the meet of
their contributions. Keep only the
first member that admits, and a function over `(LIST OF Apple) | (LIST OF Pear)`,
passed where `FN :{x :(LIST OF Elt)} -> Null` is wanted, solves `Elt` to
whichever member the union stores first: `Apple`, or `Pear` where the program
writes the union the other way round. Two members neither of which is more
specific that one argument both admits each keep theirs as well
([solving](solving.md#the-unifier-collects-it-does-not-bind)), so no union,
inside a pin or out, is refused for the order its members are stored in.

Where a slot typed at pieces alone is written, before its base's slot or
after, is another order the solve must not read. Let the first class typed at a piece
solve it, as it solves any variable. Under
`EXPR FOR ALL #{Elt: :{size :Any}} #(SIZE n :(Elt.size) OF x :Elt) -> :(Elt.size) = #(x.size)`,
`SIZE 5 OF {size = "s"}` solves the piece to `Number` and `Elt` to
`{size :Str}`: the call's instance returns `Number`, and the body returns
`"s"`. Check the base's piece against that solution, and the answer depends
on which slot is written first: under
`FOR ALL #{Elt: :{size :Any}} #(SIZE n :(Elt.size) AND m :(Elt.size) OF x :Elt)`,
`SIZE [1] AND [] OF {size = [1, 2]}` is admitted, while
`SIZE [] AND [1] OF {size = [1, 2]}`, which swaps only the arguments of `n`
and `m`, is refused, since `[]` solves the piece to `LIST OF Never`, under
which `[1]` does not lie. So no class solves a piece: each is pinned off its
base when the base's class fixes it, and every slot typed at it is admitted
against the pin, wherever it is written
([priority classes](solving.md#priority-classes)). Both calls over `n` and
`m` then admit, and `SIZE 5 OF {size = "s"}` does not, since the piece is
`Str`. A slot typed at both a piece and another variable solves that other
variable in its own class, as any slot does, so its place counts as any
solving slot's does; a union in it that mentions the piece can make the walk
miss an admission, never admit a wrong one.

A static solve over lexical variables is taken as the call's own only where the
collector reports it
[reproducible](solving.md#the-unifier-collects-it-does-not-bind): binding each
variable as a run does and then solving gives the static solution so bound, and
fails exactly where it fails. A solve that is not reproducible reports why, and
its report reads no order either: each condition is a pair sorted by handle,
and each meet's operands are listed in the handle order the solve folds them.
Where every condition holds at a binding, the conditional solution so bound is
the run's, each meet the meet of its operands so bound; where one fails, the
run fails.

**What enforces it.** `a_solution_is_the_least_instance_of_its_contributions`,
`admission_without_quantifiers_is_the_order`,
`a_solve_puts_every_type_under_any_and_over_never`,
`a_carried_variable_is_admitted_where_its_bound_is`,
`a_solution_reads_only_its_solving_slots`,
`a_reproducible_solve_commutes_with_binding`,
`a_conditional_solve_commutes_with_binding`,
`a_solve_over_a_carried_lexical_variable_contributes_its_projection`,
`a_pin_over_a_variable_solves_it_at_the_fit`,
`a_pin_over_a_variable_admits_every_type_its_fit_does`,
`a_union_admits_alike_in_any_order`,
`a_carried_union_solves_alike_in_either_interning_order`,
`a_piece_variable_solves_to_the_piece_of_its_base`, which reads each piece's
solution off its base's,
`a_meet_piece_is_the_least_type_its_base_fits_every_part_at` and
`a_meet_piece_survives_below_its_base_and_shrinks`, which read a member piece
through a meet, and `a_piece_slot_admits_as_it_does_after_its_base`,
which moves a slot typed at pieces alone to just after its base's slot, in its
base's class or a later one, and compares what the two shapes admit and solve.

## A load-time verdict holds at every binding

**The law.** A static type is an **interval** holding every type a run can
carry there, and may hold lexical and path variables, each standing for
whatever a run binds. A value the program erased, read at a type `Value` lies
under, is the one exception: its interval is the point at
the type the program holds it at, and the run judges it there alone, whatever
it carries beneath
([erasing types](../../../design/gradual-typing.md#erasing-types-and-opaque-values)).
Every rule over static types maps both ends. *Always*
means every call within the arguments' intervals is admitted, at every binding
of every lexical and path variable; *never* means none is. Anything else is
*maybe*, which a
binding or a value's type settles. A run is one binding: the types it binds,
read off what its values carry, lie within
the load's ends, so the binding graph's
[monotone law](../../../src/build/README.md#properties) — binding more names only narrows an
answer — carries every load verdict to it.

**What rests on it.** A candidate judged *never* is dropped, and a use left
with none refuses the load. A use whose winner the load selects runs it
[without admitting or ranking](../../../src/dispatch/README.md#selection). An
ascription retypes without checking. Each is sound only if the verdict was.

**What breaks.**

- *Reading only the upper end.* Under `EXPR #(WHICH x :Number) -> Str`, beside
  a `WHICH` at `Str`, the call `WHICH a` over a parameter `a :(Number | Str)`
  is *maybe*: `a` may
  carry `Number`. Treat the argument as exactly its upper end and the verdict
  is *never*, and the load drops a candidate that runs. Only where the call
  itself solves from that upper end — an argument's
  [contribution](../../../src/dispatch/README.md#static-types) at a slot that solves —
  may the judge read it as a point.
- *Reading a variable as its bound at a contravariant position.* A parameter
  `f :(FN :{x :Elt} -> Null)`, with `Elt` a lexical variable bounded by `Any`,
  read as `FN :{x :Any} -> Null`, is *always* at a slot of that type. Where a
  run binds `Elt` to `Number`, the function over numbers is handed on as one
  that takes anything. `bound_above` reads the lower end there and answers
  `FN :{x :Never} -> Null`, which lies above every instance.
- *A relation that holds only at some bindings.* `Elt & Number` is `Never`
  over a rigid `Elt` and `Number` where a run binds `Elt` to `Number`. A meet
  taken at load would refuse a program that runs, so it is a
  [derived name](../../../src/elaborate/README.md#the-type-channel-at-load), which
  each binding closes.
- *Reading a pin at its application's variance.* The order compares pins by
  identity, so `S WITH {Elt = Elt}` read from above as `S WITH {Elt = Any}`
  lies above no instance but the one at `Any`, and a judge reading it so calls
  *never* a call that runs. A pin's two reads must agree for it to stay; read
  from above, a pin they disagree on drops, and read from below, the
  application is `Never`.
- *A path through a meet a fitting module lacks the member of.* `odd`, whose
  `zero` is `0` and `count` is `"c"`, fits
  `(Counter WITH {Carrier = Number}) & Tally`, but at no one `Carrier`. A
  body path `m.Carrier` over `m` declared at that meet is then a type at load
  and nothing at that binding. So the load admits a path through a meet only
  where every module fitting it has the member
  ([paths](../../../src/elaborate/README.md#what-a-type-expression-is)), as
  [`meet_member`](typed.rs) decides it off the meet's parts.
- *A fit trusted over a meet a binding can lift.* `(Number | Str) & Lex` is
  `Never` by the rigid rule, which fits any value slot; at `Lex := Any` it is
  `Number | Str`, which does not fit `LIST OF Any`. So *fits* keeps each offer
  of a value slot rather than such a meet
  ([the solver's meet](relations.md#the-relations)).

**What enforces it.** `a_carried_solution_lies_in_its_static_interval`,
`a_verdict_holds_of_every_call_within_its_static_types`,
`a_reproducible_solve_commutes_with_binding`,
`a_conditional_judged_solve_commutes_with_binding`,
`a_projection_over_a_binding_is_its_piece`,
`a_projection_read_past_its_bound_is_its_own_end` and
`reading_through_bounds_brackets_every_instance`, which draw carried types within the
static ones and bind each lexical variable as a run does; and
`a_type_read_below_its_variables_fits_itself_read_above`, which reads one type,
a nested binder included, at both ends of its variables as the judge does; and
`a_piece_slot_judges_as_it_does_after_its_base`, which moves a slot typed at
pieces alone to just after its base's slot and judges the same static types,
permuted alike, to the same verdict; `a_fit_holds_at_every_binding`, which
binds both sides of a *fits* that holds over lexical variables; and
`a_guaranteed_meet_member_is_total`, which draws a base and checks it has the
piece through every meet it fits whose member `meet_member` calls guaranteed,
that a meet with a part reading the member contravariantly or both ways is
not called so, that a pin beside a manifest member over a parameter its part
leaves open is called varying and a base may fit that meet with no piece, and
that a closed manifest member beside a pin or a manifest member over an open
parameter, and manifest members over open parameters alone, are called
guaranteed, each fitted by a drawn base; and
`a_disagreeing_meet_member_is_absent`, which checks that meets whose parts
fix the member apart — two pins, and a pin beside a closed manifest member —
are called so, each fitted by a drawn base, and that no drawn base has the
piece through them. Debug builds check
it on every run: a finished value's carried type lies within its node's static
type, under its upper end alone where that type's lower end is an erasing type, and a call the load decided runs what selection over the full candidate
list would.

## Bypasses

Each of these keeps the suite green while removing what a law protects:

- wrapping a raw `Handle` into a typed one outside the doors that check it;
- narrowing through `TypeChain::concrete` without naming the invariant that
  makes the type concrete;
- reading a variable through `erase_rigid` where `bound_above` or an interval
  is meant;
- a structural descent beside the two [walk drivers](README.md#writing-a-new-walk),
  or a second copy of the order's guard set;
- a construction that asks *fits*;
- a law restated "up to equivalence", or a generator narrowed until a law
  passes;
- a rule over static types that maps one end.

## How the laws are tested

The lattice is tested by its laws, as properties over generated type trees
interned into a live chain of two tiers — a branch over a root seeded from the
same generators — so every law holds across the tier line
([tests/properties.rs](tests/properties.rs)).
The order's, `join`'s and `meet`'s laws hold by handle over every generated
concrete type (`arb_concrete`, a `KType` strategy, which builds no parametric
type into a concrete one), signature types included, and no law has a twin
stated up to equivalence. *Fits*' laws run over every generated type,
parametric ones and schemes included (`arb_any`). Laws about the lattice's
machinery — the unifier, ranking, substitution, interning — read their draws
raw. The generators draw signatures over head parameters, applications pinning
some of them and meets of two applications, plant pins over parameters read
contravariantly, bounded or read by no member, and put carried unions under
quantified positions, where a solve joins and meets; a drawn type re-laid with
each union's members interned in the other order lets a law compare two
storage orders. A drawn scheme's group holds piece variables, of every step
kind a drawn bound guarantees — a field of a record type, an element of a
list, a key or value of a dict, a type member through a signature — so the
laws over *fits*, ranking and the verdicts read pieces too. The interval and verdict
laws draw their carried types within the static ones, binding each lexical
variable as a run does. Three laws hold the crossing doors over any generated
type: an adopted type reads in a fresh branch at its source's digest, view,
flags and handle bits; a merge leaves every source entry found; and a chain linked to the
generating branch reads every generated handle alike and holds exactly what it
read.

A law draws a case that meets its precondition by construction rather than by
filtering, since a case that passes without reaching the law is invisible: an
ordered pair or chain is built by widening — a step up the order, read down it
at a contravariant child, so a function's parameter narrows and a record type
drops a field — two shapes share one key, an argument shape is mostly its
candidate's own instance, and a scheme comes with its own instance, widened half
the time so the solve has an interval to choose from. A binder's group has as
many variables as its positions hold two of, each planted at two — bare, in a
list or as a function's parameter — so a solve relates positions, caps a join
from above, and solves variables side by side. An instance's bindings are pool
types — grounds, composites and `Never` — or lexical variables over them, slot
by slot, so a solve lands on a rigid variable as often as on a type, and on both
at once. The laws over a solve's conditions draw each lexical variable from its
type up to `Any`, above its slot variable's bound, so the solve rests on whether
a binding fits that bound; as only a part of those draws still has a
conditional solution, they run under a looser rejection cap. A *fits* chain sets a lexical variable at its bottom, bounded by the
order chain's, or in its middle, between that chain's bottom and middle, so a
step through a bound composes with one through a lower end. Another, of
written-order shapes, holds a slot no value inhabits in its middle shape. What
still misses is
a counted rejection, capped per law, so a generator that drifts off a
precondition fails the suite.

Hand-written tests remain only where a law cannot express the shape
([tests/residue.rs](tests/residue.rs); a family's in
[tests/families.rs](tests/families.rs), an interval's in
[tests/intervals.rs](tests/intervals.rs) and a lexical variable's in
[tests/levels.rs](tests/levels.rs)), and each says which.

Beside them the suite pins two things a law would not catch: golden digests
for the builtin vocabulary ([tests/golden.rs](tests/golden.rs)), and the
heap-allocation bracket ([tests/heap.rs](tests/heap.rs)).
