# Elaborate

Type expressions and type declarations turned into
[type lattice](../../lattice/src/types/README.md) handles, where the program loads.
`elaborate` sits above [`scope`](../scope/README.md) and below
[`knot`](../knot/README.md):
[the type half of the load's pass](#the-type-channel-at-load) types every type expression, callable signature
and component of type binders in a loaded program, a component through
[one door](#declarations), and writes what names a type a run binds over that name,
or as a question an instance of the
[binding graph](../../design/binding-graph.md) answers, so the run elaborates no type.
Nothing below `scope` can read a name.

## What a type expression is

A type expression is syntax in program storage — a bare type name, or a
parenthesized or sigiled group of parts. Its type names are not searched for:
the shape builder already resolved each one to a coordinate and recorded it as
a mention ([Resolution](../scope/README.md#resolution)), so
[`type_expression`](expression.rs) looks the mention up by the name part's site
through `BodyShape::mention` and reads its coordinate through a **reader**
([`Reads`](reads.rs)). In production one reader exists, **the load-time
reader**, which reads no activation and answers from the builtin table and the
load-time types of the shapes enclosing the expression
([below](#the-type-channel-at-load)) — a type, a rigid variable standing for a
type a run binds, or *unknown*. The tests also read through an
activation's view, to hold the load's types to what reading the bound slots
gives.

A parameter and return type of a callable are eager mentions of the enclosing
shape, so a signature is read through the enclosing shape's reader: at load, the
shape the callable is written in. A read of one of the head's own parameters
is the one exception, and no mention ([below](#a-head-reading-its-parameters)).

A type expression elaborates to a
[parametric type](../../lattice/src/types/identity.md#typed-handles): a `FOR ALL` name
reads as its quantified variable, a head parameter as itself, and a run-bound
name at load as its lexical variable. A quantified callable's type is a
`Scheme`, and only a signature member's whole type may be one. Where a spelling
reads an operand concrete — an application's head, a `NEEDING` kind, a
`WITH`'s signature — an operand naming a `FOR ALL` variable or a head parameter
is unsupported, and a projection's owner naming one declares no member, save a
field projection of a head's own `FOR ALL` name whose bound guarantees the
field, which is a [piece variable](#a-head-reading-its-parameters). A
run-bound name there is licensed by its bound
([below](#the-type-channel-at-load)): a field projection off one is the
lattice's projection, and every other such spelling is refused.

Every composite is built from the handles its parts elaborate to, through the
registry's own doors:

- a bare name, `Number`, is the handle its binding holds, and a
  [marked](../scope/README.md#holes-and-marks) one in a quote's code, `$Alias`,
  the handle the binding its mark resolved to holds, past the definition's own
  quantifiers and names;
- `LIST OF Elem` and `MAP Key -> Val` are the list and dict nodes;
- `Left | Right` is the canonical union of its two members, and a longer
  union arrives as `| [Left Right …]` — the
  [chained form](../scope/README.md#operator-groups) the shape builder
  already rewrote it into, so nothing here walks a union part by part;
- `Left & Right` is the [meet](../../lattice/src/types/relations.md#the-relations) of its
  two members, and `& [Left Right …]` its chained form — a meet that comes out
  `Never` is a type like any other. The meet relates concrete types, so where
  an operand names a `FOR ALL` variable or a signature's head parameter and
  some operand is no signature type, the meet is refused as
  `MeetOverVariable`, located at the `&`: under
  `EXPR FOR ALL #[Elt] #(PICK x :(Elt & Number)) -> Elt`, each call solves
  `Elt`, so no meet can be taken where the program loads. A meet of signature
  types is a set of applications compared by their pins' handles, so
  `(Counter WITH {Carrier = Elt}) & Tally` stays symbolic, built whole through
  the lattice's signature meet;
- `:{x :Elem, …}` is the record type of its fields in written order;
- `FN :{x :Elem, …} -> Ret` is the function type over the schema's fields and
  the return, and `EXPR #(head) -> Ret` the expression shape over the keywords
  and typed slots of the head its quote holds, and the return. Either may write a
  `FOR ALL` group only as the whole type of a signature's `VAL` member or as a
  signature's keyworded head ([below](#what-a-signature-declares)): anywhere
  else a quantified type is refused as `Quantified`, one nested inside an
  admitted one included, since a quantified function is passed or stored only
  as a concrete [instance](../../design/quantified-types.md#where-a-quantified-function-is-instantiated);
- `Sig WITH {Param = Type, …}` is an **application** of a declared signature,
  pinning the head parameters it names, each a type expression; a key naming no
  parameter, or a head that is no declared signature, is `Unsupported`;
- `Kind NEEDING #[y …]` is the [code kind](../../lattice/src/types/vocabulary.md#the-code-family)
  `Kind` needing the names its one-name quotes spell; a kind that is no code
  kind, or an element that is no one-name quote, is unsupported;
- `Union.Tag` is the member of the union whose tag it names, read through
  every newtype layer above the union as a field is read through those above a
  record type: under `UNION Shape = #{Sized: Maybe, Flat: Null}`,
  `Shape.Sized.Some` is `Maybe`'s `Some`;
- `Record.field` is the type the record type under `Record` declares `field`
  with, read through every newtype layer above the record type — a `NEWTYPE`'s
  representation, a union variant's payload — so a field's type is reached the
  way its value is. The read chains where a field is itself record-shaped:
  `Outer.inner.x`, `Shape.Circle.r`. Over a union of record types that each
  declare the field it is the union of their types for it:
  `:((:{size :Number} | :{size :Str}).size)` is `Number | Str`;
- `m.Carrier`, `outer.inner.Carrier` and `(MAKESET ints).Set` — a **path**,
  whose owner is a value name holding a module, a chain of value members rooted
  at one, or such a chain rooted at an expression written in place — are the
  module's type member, as [paths.rs](paths.rs) reads it where it runs: off the
  root's carried signature, each step the member that step's signature
  declares, its application's pins substituted
  ([a signature's members](#a-signatures-members)). Where the root is a
  parameter or an annotated binder whose declared type names the label a head
  parameter, the path is what the module *fits* that type at, as the view door
  fits it: `p.Carrier` under `p :Mapper` is the type a plain module's members
  realize, whatever type member of that name it binds, and under
  `p :(Mapper WITH {Carrier = Number})` it is `Number`, the pin. Where the root
  is declared at a `FOR ALL` name, the path reads through the name's bound:
  where the bound names the label a head parameter, what the module fits the
  bound at, which is the pin where the bound pins it; where the bound declares
  the label a manifest member, the module's own member, which every binding
  has; and over a binding that is a union of modules, the union of each
  module's. So `LET z :(m.Carrier) = m.zero` under `m :Outer` and
  `Outer: Counter` reads the `Carrier` the module bound to `Outer` fits
  `Counter` at. Where that declared type or bound is a meet of signature types
  some part of which names the label a head parameter, the path is the meet's
  one member: the type at which the module fits every part declaring the
  label. A module fitting the meet may have no such type, so the load admits
  the path only where every module has one — one part declares the label, the
  parts declaring it fix it at one type, each a pin or a manifest member
  closed under its part's pins, or each leaves it open under one bound and
  reads it only covariantly. A manifest member is the module's own member,
  which *fits* checks for equality, so a closed one fixes the label for a
  manifest member over an open head parameter beside it: where `Fixed`
  declares `Carrier` as `Number` and `Boxed` as its own open `Inner`, a body
  path through `(Counter WITH {Carrier = Number}) & Fixed & Boxed` is
  `Number`. The lattice's
  [`meet_member`](../../lattice/src/types/typed.rs) classifies the meet off
  its parts, for this path and the [head read](#a-head-reading-its-parameters)
  alike. Parts fixing it apart refuse the path as
  `MemberDisagrees`, and any other meet as `MemberUnsure`, unless the root is a
  parameter whose own head reads that member, which makes a call whose module
  lacks it no match. Any other path
  reads the module's own member. In a head, a path rooted at one of the head's
  own parameters is a [head read](#a-head-reading-its-parameters). A member
  read is a path by its tokens
  ([`path_spelling`](../scope/spelling.rs)) and its root name's mention, never
  by what the root holds. At load a path is a
  [path variable](#the-type-channel-at-load). A path that reads no type is
  `NoSuchMember`, a path through a `FOR ALL` name whose bound declares the
  label neither a head parameter nor a manifest member among them. A path
  whose root is a module a binding gives, such as a `:Module` parameter, is
  `NoSuchMember` under a binding giving a module that lacks the label, which
  dispatch holds as a [stored question](../dispatch/README.md#paths);
- `TYPE OF x` is the type the value `x` carries, its operand a value name or
  a chain of member reads rooted at one, never a call. Over a parameter of the
  head it is written in it is a [head read](#a-head-reading-its-parameters),
  elaborated with that head's group. Over any other operand, an eager mention of
  the shape holding the type, it is the static type the load fixed for the
  operand, where that is one point — closed, or rigid where it names a type a
  run binds: a lexical variable, a derived name, or a
  [path variable](#the-type-channel-at-load) read through a path of its class
  the shape reaches, which a binding of the path's root closes. So under
  `MODULE int_order = …`, `m :(TYPE OF int_order)` admits what fits
  `int_order`'s signature; a body of
  `EXPR #(KEEP m :Counter) -> Number` reads `LET n :(TYPE OF m) = m` then
  `n.zero`, `m`'s static type written over its own paths; and after
  `LET r1 = (p :! Shaped)`, `:(TYPE OF r1)` is `r1`'s static type written over
  `p`'s paths, since a binder other names give is no name of its own. An
  operand holding a quantified function refuses as `Quantified`, since its type
  is a scheme. A module binder whose static type is not one point reads as the
  [derived name](../build/README.md#derived-names) of the type its module
  carries, the one name the load mints for the binder, which each binding of it
  answers. Any other operand the load does not know exactly refuses as
  `InexactOperand`, naming the operand, `TYPE OF x` over a body's parameter
  `x :Elt` among them, since no variable is read as its bound;
- `Pair {Key = Number}` is a declared type constructor applied to its arguments
  by the parameter names the family declares — every parameter named once and no
  name it does not declare — and `Number -> Wrap` is the same application spelled
  as arity-one sugar, reading the family's sole parameter name off the family. A
  union whose members all take one parameter set — a
  [parameterized union](#families)'s binder — applies member by member:
  `Result {Ok = Number, Error = Str}` is the union of both variants applied at
  those arguments.

**Quantifiers are positions, not mentions.** A name a `FOR ALL` group declares
is that group's quantifier at its written position, elaborated as
`quantified(index, bound)`, so two heads that differ only in what they call their
quantifiers intern to one shape. A group is a list of name quotes,
`FOR ALL #[Elt Key]`, or a dict of name quotes to bound quotes,
`FOR ALL #{Elt: Value, Key: Any}`. A bound is the one type part its quote holds —
a type name such as `Value`, or a sigiled `:(Number | Str)` — and a name in a
list is bounded by `Any`. An `EXPR` type nested in a quantified head opens a
group of its own, empty, and a name only the *outer* group declares, read under
it, is refused. A **bare** `FN` type opens no group at all, so a parameter or
return it spells inside a quantified head keeps reading that head's variables.

**A bound is closed and inhabited.** Every bound in a group is read under the
group with no bounds of its own, so a bound naming one of the group's names — or
a signature's head parameter, or anything else holding a rigid variable — is
refused as `Bound`, and so is a bound that elaborates to `Never`. The lattice's
order assumes nothing above a bound is itself a variable, and a variable bounded
by `Never` would lie both above and below it.

## A callable's type

[`callable_type`](signature.rs) reads a callable's type off the builtin shape
node its body sits in — `BodyShape::form` of the body shape the binder births —
walking the node's parts by the [roles](../parse/builtin_shapes/role.rs) its
cached `BUILTIN_SHAPES` entry gives them. Every callable is typed by a
function type, so a call through any of them is by name:

- a `FN` is the function type over its `:{…}` schema and its return, quantified
  over its `FOR ALL` names;
- an `EXPR` definition, bare or **combined** (`LET name = FN EXPR …`), is the
  function type over its head's slot names and its return, quantified over its
  `FOR ALL` names — so a bare definition and its combined twin are one type, and
  their bodies bind the same parameters. A definition's head names every slot,
  so one writing `_` is refused;
- a binary `OP` is `FN :{left :Operand, right :Operand} -> Result`, returning
  its declared result, or its operand when it declares none, since a chain of it
  folds;
- a `UNARY OP` is `FN :{operands :(LIST OF Operand)} -> Result`, since its body's
  one parameter takes the whole run.

The operator parameter names are the ones the shape builder binds in an
operator's body, read from the one table both sides share.

The function born for a definition's registration — every `EXPR` and
operator one — also carries its **registered shape**: the expression shape its
bucket holds, keyword and slot in the head's written order, each slot at the type
its function type gives that parameter, ranked by the classes the registration
carries ([keyworded uses](../scope/README.md#keyworded-uses)). It is built from the function type rather than re-read from the
head, so the two cannot disagree, and it is exactly the shape `:(EXPR …)` spells
for the same head: the shape door renumbers the group by first occurrence in
written order, where the function type numbers it by its sorted parameters.
Beside it rides the **parameter binding** a keyworded call builds its argument
record by: slot `i` to the head's `i`-th name, `left` and `right` for a binary
operator, or every slot packed into `operands` for a unary one. A `FN`
registers nothing, and neither does a combined statement's name, which is born
over the same body without the registration.

A function type numbers its group by
[first occurrence](../../lattice/src/types/relations.md#quantified-binders), which may
differ from the order the group was written in, so `callable_type` hands back a
**quantifier map** beside the handle: each `FOR ALL` name the declaration wrote
paired with its index in the group. The group keeps every name, so a call
solves each name. A hidden or piece variable
([below](#a-head-reading-its-parameters)) is no name and has no entry: a
frame fills a head read's hidden slot by its read, never from a solution, and
the body reads a piece through its base. The knot stores the map and the
registered shape with the function, and a call reads each type parameter's
solution through the map.

**The name is the key, not the position.** A callee's type-parameter slots reach
its frame in the [type channel's](../scope/README.md#three-channels) own symbol order, not
the order the group was written, so nothing positional survives the trip; and the
interned type's `quantifiers` cannot stand in for the declaration's names,
because alpha-variants intern to one node and it carries whichever spelling
interned first.

The load types every callable where the program loads and rests the
result in the unit record of the unit that births it, and each registration's
expression shape in that of the unit that binds it
([below](#the-type-channel-at-load)). A birth reads that type rather
than elaborating its signature: as it is when it is closed, and with its
variables substituted when it is rigid, a derived name's by its term applied.
[Dispatch's overlap check](../dispatch/README.md#the-overlap-check)
reads the registrations' shapes.

A module body has no callable type here, and neither has a `USING` body: its
type is its signature, below.

### A head reading its parameters

In the head of an `EXPR` definition or a `FN`, and in a `:(EXPR …)` or
`:(FN …)` type, a slot's or the return's type may read any parameter of that
head; an operator's head reads none. A **head read** is a member read,
`elem.Carrier`, or `TYPE OF elem`, and `elem` is its parameter. A head read is
no mention of the enclosing shape: the shape gives each distinct read one
**hidden slot** in the callable's body, a type-channel slot that takes no
argument, keyed by a `TypeSymbol` minted from a digest of the tagged parameter
and read, as a registration's key is, so no written name equals it
([visibility](../scope/README.md#visibility)). Two reads of one spelling share
it, and its display text is the read as written.

What a read is follows its parameter's declared type, which is elaborated
first. `elem.Carrier` is, by that type:

- **the pin**, where it pins `Carrier`: under
  `LET NumCounter = (Counter WITH {Carrier = Number})`, `elem.Carrier` over
  `elem :NumCounter` is `Number`;
- **that member's type**, where it declares `Carrier` a manifest member;
- a **hidden variable** of the head's own `FOR ALL` group, where it leaves
  `Carrier` an unpinned head parameter. The variable takes the bound the
  signature gives `Carrier`, which a view's carrier lies under too, and
  `elem`'s declared type becomes that type with
  `Carrier` pinned to the variable, beside any pins it writes. The solve keeps
  the pin within that bound
  ([pins](../../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind)), so a call
  whose other slots would solve it past the bound is no match. A call solves
  the variable like any other, the priority classes saying which slot solves
  it. So
  `EXPR #(ECHO elem :Counter) -> elem.Carrier` is
  `EXPR FOR ALL #[Carrier] #(ECHO elem :(Counter WITH {Carrier = Carrier})) -> Carrier`,
  each call solving the variable to what the module passed fits `Counter` at;
- where it is a meet of signature types, **the meet's one member**: the pin
  or manifest member's type at which the parts fixing `Carrier` fix it, those
  agreeing, and otherwise a hidden variable as above. Every part leaving
  `Carrier` open is pinned at that type, so a call whose module fits the parts
  at no one `Carrier` is no match. A manifest member over a head parameter its
  part leaves open is the module's own member, so a closed manifest member
  beside it fixes it: `elem.Carrier` over `elem :(Fixed & Boxed)`, with
  `Fixed` and `Boxed` as in [a path](#what-a-type-expression-is), is
  `Number`. Parts fixing it apart refuse the read as `MemberDisagrees`, and
  a manifest member over an open head parameter that no closed manifest member
  fixes is `Unsupported`, whatever a pin beside it says;
- where it is the head's own `FOR ALL` name, as in `m :Outer`, **read through
  the name's bound**, as a [path](#what-a-type-expression-is) through such a
  root is: the pin where the bound pins `Carrier`, the member's type where it
  declares `Carrier` a manifest member, and otherwise a **piece variable** of
  the head's group, the `Carrier` that `Outer`'s solution fits the bound at;
- where it is an encloser's `FOR ALL` name, which a run binds, the
  [derived name](../build/README.md#derived-names) `(MEMBER Carrier OF Outer)`,
  which reads the path through the name's bound at each binding and lies
  between `Never` and `Any` at load.

A declared type, or a bound, with no `Carrier` refuses the read as
`NoSuchMember`. Over an encloser's name the read adds no variable, so the
nested head below is not quantified, and the program prints `0`:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0))
EXPR FOR ALL #{Outer: Counter} #(WRAP m :Outer) -> Number = #(
  EXPR #(INNER elem :Outer) -> elem.Carrier = #(elem.zero)
  INNER m
)
PRINT (WRAP ints)
```

`TYPE OF elem` is a hidden variable bounded by `elem`'s declared type where
that type is closed, and `elem`'s declared type becomes the variable, so
`-> :(TYPE OF elem)` returns a value of the argument's own type. Where the
declared type is not closed — a `FOR ALL` name of the head or of an encloser,
spelled through an alias or not, a type holding one, or one reading another
parameter — `TYPE OF elem` is that declared type.

**Pieces.** A piece variable's binding is a piece of another variable of the
group, its **base**: the member `Carrier` its base's solution fits the base's
bound at, or a field of that solution. The scheme records the binding as part
of its identity
([the node vocabulary](../../lattice/src/types/vocabulary.md#the-node-vocabulary)).
A field projection of the head's own `FOR ALL` name, `Elt.size`, is a piece
variable where the name's bound guarantees the field; a piece of a piece,
`Elt.inner.size`, is `Unsupported`, and so is a piece read inside a function
type the head declares, `f :(FN :{} -> :(Elt.size))`, whatever that type's
parameters: a head reads a piece at a slot or its return alone. No priority class solves a piece: a call
pins it to the piece of its base's solution once the class fixing the base
fixes it, and admits each slot typed at it then, or in the slot's own class
where that comes later. So a slot typed at a piece alone may be written
before the slot typed at its base, and a call admits as it does with the
base's slot written first
([a piece of another variable](../../lattice/src/types/solving.md#a-piece-of-another-variable)).
This prints `5`:

```koan
EXPR FOR ALL #{Elt: :{size :Number}} #(SIZE n :(Elt.size) OF x :Elt) -> Number = #(n)
PRINT (SIZE 5 OF {size = 1, width = 2})
```

An argument that does not fit the pinned piece is a non-match, and the call
falls through to the next overload.

**In the body** a hidden variable is the lexical variable of its hidden slot,
and a piece variable is the piece of its base's lexical variable: the
[projection](../../lattice/src/types/vocabulary.md#the-node-vocabulary)
`(FIELD size OF Elt)`, or the derived name `(MEMBER Carrier OF Outer)`. So
under `-> m.Carrier` the body `#(m.zero)`'s result, `(VALUE zero OF Outer)`,
is checked against `(MEMBER Carrier OF Outer)` at each binding. This prints
`0`, and `LET n :Number` loads, since `ints`'s type is exact and the call pins
the piece at load:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = ((LET zero = 0))
EXPR FOR ALL #{Outer: Counter} #(WRAP m :Outer) -> m.Carrier = #(m.zero)
LET n :Number = (WRAP ints)
PRINT n
```

**One rule fills every hidden slot.** At each call the frame fills a hidden
slot with its read applied to its parameter's declared type at that call —
`TYPE OF elem` with the type it retyped `elem` to, `elem.Carrier` with the
member that type declares, or, over a `FOR ALL` name, what its module fits
the name's bound at — and never reads the call's solution for it
([the body runner](../program/README.md#the-body-runner)). Where the read is a
variable, that is the call's solution for it, and a pin, a manifest member's
type, a derived name or a declared type is filled the same way.

**Order and refusals.** Each parameter's declared type is elaborated before
any read of it, so a read of a parameter whose type is still being elaborated,
as under `#(BOTH a :(TYPE OF b) AND b :(TYPE OF a))`, refuses as
`ParameterCycle`, naming that parameter. A read through a member of the
parameter, `elem.inner.Carrier` or `TYPE OF elem.inner`, refuses as
`ParameterChain`.

**Names.** A hidden variable is never found by name — a `Carrier` written in
the body names whatever it names outside — and its name is render-only: the
label, or the parameter's name capitalized (`Elem`), with the smallest free
integer suffix where the group already holds that name (`Carrier2`). A piece
variable is listed under no `FOR ALL` and renders as its piece over its base's
name, `(FIELD size OF Elt)` or `(MEMBER Carrier OF Outer)`. Every message shows
a read as written in the head, `elem.Carrier` or `TYPE OF elem`.

**Quantified by its type.** A callable is quantified where its load-time type
is a scheme. A hidden or piece variable makes its head one; a pin, a manifest
member's type, a derived name or a declared type does not. So
`LET fixed = FN EXPR #(FIXED elem :NumCounter) -> elem.Carrier = #(elem.zero)`
binds no quantified function, and a list may hold it: `[fixed]` loads. A `FN`
whose reads make it a scheme is a quantified function
([quantified types](../../design/quantified-types.md#where-a-quantified-function-is-instantiated)),
a function type whose reads make it one is refused inside another type as
`Quantified`, and a scheme with a piece variable is read only at the head of a
call, as one with a variable a slot binds is
([limits](../../design/quantified-types.md#limits)).

**A `:Type` parameter the head's types read.** A slot's or the return's type
may name a `:Type` parameter of its own head:

```koan
EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(
  EVAL body -> Ty
  EVAL body -> Ty
)
```

The parameter is then also a variable of the head's own `FOR ALL` group, of
its own name and bounded by `Any`, and the parameter's slot **binds** it:
the scheme records the slot against the variable, as part of its identity
([the node vocabulary](../../lattice/src/types/vocabulary.md#the-node-vocabulary)),
and a call solves the variable to the type its argument names, by keyword,
by name or through a signature that declares the callable. So
`TWICE #(1 + 2) AS Number` is a `Number` at load. In the body, `Ty` is the
group's variable, a [lexical variable](#the-type-channel-at-load) as every
`FOR ALL` name is, and a frame binds it once, to the type value the call
passed. The head is quantified by its type, as a `FOR ALL` makes one: its
load-time type is a scheme. No wanted type fixes a variable a slot binds, so
the callable is read only at the head of a call
([quantified types](../../design/quantified-types.md#a-for-all-lives-on-a-declaration)),
and a function type naming its own `:Type` parameter is admitted only where
`:(FN FOR ALL …)` is. This is how a callable generic over its result is
spelled; a `FOR ALL` name only the return reads binds its bound
([solving](../../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind)).

## A module's self-signature

[`self_signature`](module.rs) reads a module's own type off the activation its
body ran in: **a value slot per value binder, at the type its value carries, and
a manifest member per type binder, at the handle it holds**. Two kinds of
value binder are the exceptions. One whose static type is a union has its slot
at that union, which re-stamps no value, so the module declares the member
where its text does while the value keeps its own variant. One the load holds
as an opaque value has its slot at the erased type, so a module built over
`box.p` with `box :{p :Any}` states `s` at `Any` whatever `box.p` holds
([erasing types](../../design/gradual-typing.md#erasing-types-and-opaque-values)).
Nothing walks a value — a slot's type is the memo the value already carries,
which the tie derived — and the one thing read besides is that static type, as
the load fixed it, so a module's type is a fact about what its body bound. One
predicate decides each exception for the run and for the load
([`born_at_annotation`](module.rs), [`born_opaque`](module.rs)), so the two
sign one handle.

A module's signature therefore declares no head parameter: a body binds every
name it declares. Its **operator channel** carries the
[groups its body's shape holds](../scope/README.md#operator-groups) — a `GROUP`
body's own group, and nothing for a `MODULE` — so how a module's operators chain
is part of what it is, and a signature stating that chaining is one it satisfies.
Its **keyworded channel** carries the registered shape of each registration
its body declares — a bare `EXPR` or `OP` statement's, and a combined one's
beside its named value slot — read off the functions born for them, which the
caller hands in, since elaborate names no knot; a bodiless bucket declaration,
`EXPR #(MOVE 2 TO 1)`, only ranks its bucket and declares no member.

Every slot is bound: the caller runs the body to completion and only then
ties the binder ([the tie](../knot/README.md#the-tie)), so the self-signature
is a type and never a refusal. The handle is interned like any other, so two modules binding the same
members in either order are one handle.

## A signature's members

[`members`](members.rs) answers where a member sits in a module of a signature
and what the signature declares it at — the one lookup the type reader above,
dispatch's [builtin rules and static types](../dispatch/README.md#static-types)
and the [module layout](../knot/module/README.md#layout-order) share. It lives
here because `elaborate` sits below `knot` and the reader needs it. Its order:

> **Value members, sorted by name; then type members, sorted by name**, a
> signature's head parameters and manifest members merged into one run; then a
> body-born module's registrations, in slot order.

`schema_member` gives a named member's index beside its declared type, so the
signature alone places a member, and nothing assumes a body's or a `USING`
block's slot order matches. `signature_member` reads a member of every module
under a type — a signature or an application of one, a variable read through
its bound, each pin substituted as it is (a variable in one kept, since a pin is
invariant and its variable has no bound to read it through), and naming the
first head parameter the application leaves unpinned; a union's value member is
the join of its members'. A meet's is the meet of what its parts declare, over
the parts that pin every head parameter their declaration names. Where no part
does, no one type is known from the type alone. A binder held at a meet leaves
no part so, since [dispatch](../dispatch/README.md#static-types) pins each at its
path through the binder.
A signature names a keyworded member by its shape, never by a slot, so the
registrations are the tail past every named member. The sort is by interned
symbol, not by the text of a name.

## Declarations

A component of type binders comes into being through one door,
[`type_declarations`](declaration.rs) — the type channel's analogue of
[the tie](../knot/README.md#the-tie), and the other of the two ways a
component of binders becomes values. It takes the component and the activation
its members are declared in, and hands back one handle per member, in member
order:

- `NEWTYPE Distance = Number` — a newtype over its representation;
- `NEWTYPE (Key Val -> Pair)` — a constructor family: a `TypeConstructor`
  member over its declared parameter names, so an application has a declared
  referent a koan program can write. A one-parameter family wraps a payload of
  its parameter's type; a wider one constructs nothing;
- `UNION Maybe = #{Some: Number, None: Null}` — the canonical union of one
  member per variant, the binder owning them all: each key quotes a tag, and each
  value the payload's type;
- `UNION (Elem -> Option) = #{Some: Elem, None: Null}` — the same, each variant a
  [family](#families) over the declarator's parameters;
- `SIG HasLabel = #[(VAL label :Str)]` — a signature;
- `LET Alias = Number` in the type channel — its right-hand side's type.

Which declaration a member is, and where its declared part sits, is read off the
node the shape recorded for it — [`BodyShape::declarations`](../scope/README.md#visibility),
by slot — and off that node's own
[builtin shape](../parse/README.md#the-builtin-shape-table-one-typed-entry-every-fact)
roles, so the table stays the one authority on what a form's parts are and a
`NEWTYPE (… -> …)`, which has no definition part, needs no case of its own.

**The caller binds.** The door takes no writer: it hands back `Copy` handles, and
minting each member's type value and naming the region it lives in are the layer
above's, exactly as they are for the tie.

### One window per component

Every member is read, and the whole member and binder list fixed, before any
schema elaborates — a schema naming a fellow must already have an index to name
it by. The component then opens one
[`RecursiveGroupWindow`](../../lattice/src/types/identity.md#recursive-groups-identity-is-the-scc-not-the-declaration):
one member per standalone declaration and one per union variant, each variant
owned by its `UNION` binder. A mention of a fellow elaborates to the relative
handle the still-open window minted — a member's own sibling, or a binder's
union of its variants' siblings — so `NEWTYPE Ring = :{next :Ring}` and a ring
of mutually recursive declarations seal with no placeholder, and identity is the
sealed SCC rather than the written group: two declarations of the same shape in
different programs are one handle. A projection off a fellow is
`NoSuchMember` — until the group seals, a union declares no tag and a newtype
no field.

**Only a nominal member can close a cycle.** A transparent alias and a signature
name no fresh identity, so a cycle through such members alone has no finite
type, and is refused as `CycleWithoutNominal` at the member it re-enters:
`SIG Chain = #[(VAL next :Chain)]` refuses at `Chain`. A cycle that passes through a nominal member is finite,
since the nominal mints the identity:

```koan
SIG Holder = #[(VAL n :Nat)]
NEWTYPE Nat = :{s :Holder}
```

A signature or alias is no window member. It elaborates **relative** where a
fellow names it — a mention of a nominal fellow reads that fellow's relative
handle, and a mention of another signature or alias reads that one's relative
type, elaborated first — so a nominal member's schema holds it with each
fellow still a `Sibling`. After the seal, its binder holds the type the sealed
group reads the relative one as
([`SealedGroup::absolute`](../../lattice/src/types/identity.md#recursive-groups-identity-is-the-scc-not-the-declaration)):
one handle with a declaration of the same members written after the group,
and the handle the nominal's sealed schema holds. A component of signatures
and aliases alone opens no window: cyclic, it is refused at the member written
first, and otherwise it is one member, answered alone. This is the type channel's
restatement of the nominal cut [the tie](../knot/README.md#the-tie) already
makes for values.

### Families

A family member's schema is the type a construction through it wraps — its
**representation** — written over one quantifier per parameter, the parameters
indexed in symbol order, which is the order the member stores them in. A
`NEWTYPE (Type -> Boxed)` family's representation is its one quantifier; a wider
`NEWTYPE` family has none, since a payload would have nothing to infer a second
argument from.

A parameterized `UNION` declares one family per variant, each over **all** of
the union's parameters, so `Result.Ok` takes `Error` too. Each payload is read
with the parameters as the innermost quantifier group, bounded by `Any`, so a
nested `EXPR` type's group shadows them like any other outer group.
Parameters take no bound. An application is covariant in its arguments
([the order](../../lattice/src/types/relations.md#the-relations)), so a payload placing a
parameter anywhere else — inside a function type's parameter list, or as the pin
of a signature application (`Stack WITH {Elt = Elem}`), which the order compares
by identity — is refused rather than given an unsound order.

A fellow carries the parameter names of the family it names, so a family
applies itself or a fellow family inside its own component while the window is
still open: `UNION (Elem -> Tree) = #{Leaf: Null, Node: :{value :Elem, left :(Elem -> Tree), right :(Elem -> Tree)}}`
and a `Tree`/`Forest` ring both declare. Applying a union binder per member is
the elaborator's alone: the lattice's own `constructor_param_names` answers
nothing for a union.

The builtin `Result` and `Error` lie in the
[builtin image](../builtin_image.rs), generated from two recipes here; a load reads the
image's handles and runs neither.
[`builtin_result`](builtin.rs) seals the builtin `Result` through the window
`UNION (Ok Error -> Result) = #{Ok: Ok, Error: Error}` seals through, so the
builtin and a declared `Result` are one handle.
[`builtin_fault`](builtin.rs) seals the builtin `Fault` alike, through the
window `NEWTYPE Fault = :{message :Str, kind :Str, file :Str, span :{…}}`
seals through ([catching](../dispatch/README.md#catching)), so the builtin and
that declared twin are one handle.

What a construction through a family carries is the construction rule's
([values](../values/README.md#what-a-value-is)).

### What a signature declares

A `SIG` declares a signature over an optional **head group**,
`SIG Stack FOR ALL #{Elt: Any} = #[…]`, and a body that is a list of member
quotes. Each name of the head group is a head parameter — a named rigid variable
([`Parameter`](../../lattice/src/types/vocabulary.md#the-node-vocabulary)) under its written
bound, which the closed-bound rule reads as it reads a `FOR ALL` name's — and a
repeated name is `Unsupported`. A parameter is one type per module: an
application `Stack WITH {Elt = Number}` pins it, or leaves it unpinned. Each
member quote's statement is a member, read in list order by its own builtin
shape's roles:

- `LET Elem = Number` — a manifest member, fixed to its type;
- `VAL x :Elem` — a value slot, named by its `Name` part, whose type may be a
  quantified function type, `(VAL identity :(FN FOR ALL #[Item] :{x :Item} -> Item))`;
- a bodyless `EXPR`, `OP` or `UNARY OP` head — a keyworded member, the shape
  the definition satisfying it registers. An operator head is built by the same
  door as that definition's registered shape; an `EXPR` head, which may write
  `_` for a slot's name, is read through its quote as the type expression
  `:(EXPR #(…) -> …)`, which spells the same shape. A head may write a
  `FOR ALL` of its own, `(EXPR FOR ALL #[Elt] #(BOX _ :Elt) -> :(LIST OF Elt))`,
  for a variable each use solves afresh, and reads the head parameters under it.

Every shape `BuiltinShapeId::declares_member` names is one of these, save the
reserved `TYPE`, which [the shape builder refuses](../scope/README.md#errors)
wherever it is written; a `LET` of a value name is a declaration by its code
kind but no member a signature can hold, and is refused.

A signature is closed content: two textually identical `SIG` declarations are
one type, wherever they are written. A signature's own names — its head
parameters and manifest members — are declared by the definition and are no
mention of the enclosing shape, so the door resolves them against what it has
already read. A member naming a *later* member of the same body is a forward
reference nothing has filled yet, and is refused. Beside the signature, the door
hands back each bodyless head's shape by the head's site and key
(`signature_heads`), which is how the load types a
[surfaced head](#the-type-channel-at-load).

A bodyless **`GROUP` head** is the signature's **operator channel**: one
[operator group](../scope/README.md#operator-groups) over the binary operator
heads its list of head quotes states, under the mode its own form id names and, for a pairwise
head, the combiner it quotes. Each of those heads is a keyworded member like any
other, so a group declares both what its operators are and how a run of them
chains; two signatures differing only in that chaining are two types. An
operator head *outside* a `GROUP` declares its bucket alone and says nothing
about chaining.

A group head is refused when it would give a symbol a second chaining — a member
an earlier group of the same body holds, or a member of a builtin group the
declared group is not — and when its heads are anything but binary operator heads,
when a member states a result of its own outside a pairwise group, or when it
names `==` or `!=`, which belong to no group. A binary head stating a result of
its own is admitted only where its symbol chains pairwise, read off the groups
this body declares, the builtin groups, and the frame the `SIG` is written in.

## Builtin shapes

A [`BUILTIN_SHAPES`](../parse/builtin_shapes.rs) entry states its bucket's
overloads as `static` data — a slot type per slot per overload, one return apiece
— because the parser probes that table before any registry exists.
[`builtin_shape_types`](builtin.rs) is the one door that turns such an entry into
[`ExpressionShape`](../../lattice/src/types/vocabulary.md#the-node-vocabulary) handles: one
per overload, in overload order. It is a recipe: the builtin image is generated
from it, and a load reads each overload's handle from the image. A reserved bucket interns nothing — its slot
types exist to keep its parts raw so its miss stays a miss, not to name a callable
anything can reach.

Every slot type and return already rests in the table as a `const` handle
naming a node of the lattice's seed ([the type lattice](../../lattice/src/types/README.md#the-boundary-and-why-the-build-holds-it)),
so the door interns no slot type: it assembles an overload's handles and keywords
into one `ExpressionShape`. Nothing here reads a name, so nothing here fails: an
entry is not a type expression, and a `NotAType` has no meaning over `static`
data.

Every handle the door interns erases to the entry's own bucket key, so the typed
shape and the untyped bucket a node probes with cannot drift apart.

## The type channel at load

[`unit`](unit.rs) holds the type half of
[the load's one pass](../build/README.md#the-one-pass): the rules that type a unit's type
channel — a component of type binders, each recorded type expression and guard,
each registration, each callable's type and its own group — run unit by unit,
where the program loads and before anything runs, **a quote's code included**.
Each entry point types one fact through the one load-time reader, `Reader`, over
a `TypeContext`, which it asks for each type and judgement it needs. The
fact rests in the unit record. A load-time type is one of three:

- **closed** — it names only builtins and closed type binders, so it is the same
  at every run, and the run reads it as it is;
- **rigid** — it names a type a run binds, and is a lattice handle over one
  lexical variable per such name, each beside the coordinate its value is read
  from. It serves comparisons where the shape is built, since a relation that
  holds over a rigid variable holds for every type the run can put there; where
  it runs it is the handle with each variable replaced by what its coordinate
  reads, one [substitution](../../lattice/src/types/solving.md#substitute-then-ask);
- **unknown** — what no binding of the names it reads decides, as the type
  behind an `EVAL`'s result is. A value typed so is held and passed, and a use
  of it as a type is refused
  ([how far a value is followed](../../design/modules.md#how-far-a-value-is-followed)).

**What a run binds.** A type-channel slot whose value only a run supplies: a
callable's `FOR ALL` parameter, a `:Type` parameter, a head read's hidden slot
([above](#a-head-reading-its-parameters)), a name
[`USING … SCOPE`](../scope/README.md#names-that-arrive-at-run-time) surfaces, and
a quote's hole, `\` mark or `$` name whose source is not closed. The load-time
reader answers each with a **lexical
variable**, a [rigid node](../../lattice/src/types/vocabulary.md#the-node-vocabulary) of its
own: positional by its **level**, named as the name is, and lying between
`Never` and its bound where it is a `FOR ALL` name or a hidden slot — a
`TYPE OF elem` over `elem :{size :Number}` lies under `{size :Number}`, so the
body reads `elem.size` — and `Any` otherwise. A
level is a text fact: the shape numbers every type-name slot of every body
along the lexical chain ([`Shapes::level`](../scope/README.md#load-time-types)),
a closed type binder included, which keeps a level it never uses — the names
of every enclosing body first, then the body's own — a callable's own
`FOR ALL` group first, in its written order, then its other names in slot
order, and at a chain root its type-named captures. So a name has one level in
every body that reads it — the body that declares it, a body nested in that one,
under a group a nested signature opens — and no binder captures it. The body
that declares a name lists its level beside the slot or capture its
activation holds the bound type at (its **homes**), so a use nested deeper can
find where a run reads the variable. Past every level the shape numbers, the
load numbers each [derived name](../build/README.md#derived-names) of the
chain by the content of its term.

A level is no identity beyond its chain. Two bodies neither of which encloses
the other number their names alike, and equal content is one node, so typing a
shape interns nothing that typing a shape like it has not.

**One chain.** A rigid load-time type is compared only along the lexical chain
it was typed in. A written quote's code lies on its encloser's chain, numbered
past its encloser's names, so a `$Elt` in it is the encloser's `Elt`, and a
type crossing into it, a `$` name's or a candidate's a use in the code reaches,
or leaving it, is written over the encloser's names. Code composed at run
roots a chain of its own.

**Whether an interval is one type.** A rule asks it one of three ways, kept
side by side in [`judge.rs`](judge.rs): its two ends are spelled as one handle
(`spelled_point`); that, and the type is closed (`closed_point`); or its ends
are judged the same type, marked where a binding decides it (`judged_point`).
Binding a name can make an interval one type, never the reverse. The first two
lay no question, so an instance keeps the arm the load took, and a rule
calling either owes that its arm for an interval not spelled as one claims no
more than its other arm: it widens, gives the value another name for the same
type, asks the question itself, or refuses the text by a language rule, as
`TYPE OF` refuses an inexact operand. A rule whose instances must take the
sharper arm asks the judged test. No code outside the three and the lattice
compares an interval's two ends.

A callable's function type binds its own group by position. Its body reads
each of those names as its lexical variable at the level the shape gives it,
so a parameter's type and the declared return are, in the body, the function
type's instantiated at those variables, and a written result compares with the
declared return like with like. Every `FOR ALL` name is such a variable, a name
only the return reads included: under
`EXPR FOR ALL #[Elt] #(KIND x :Elt) -> Type = #(Elt)` the body reads `Elt` as
rigid, and each call binds it. A `:Type` parameter the head's types read is
one of these names. A hidden variable is the lexical variable of its hidden
slot, and a piece variable the piece of its base's lexical variable
([a head reading its parameters](#a-head-reading-its-parameters)).

**Paths.** A [path](#what-a-type-expression-is) is typed as a **path
variable**: the variable of its class, a lattice variable of its own kind named
by the class's content — its label, its application and the identity of the
content tree its paths read — never by a level. A path's own identity is a
text fact — its root, the binder the owner's name lands at or the owner's own
site where it is written in place, its member chain and its label — so two
spellings of one path share it, and the shape numbers each spelled identity at
a level past every name level of its chain, in first-spelling order
([path spellings](../scope/README.md#load-time-types)). Where the root's
declared type names the label a head parameter, the entry records that
application, read off a parameter's type or an annotated binder's
([`declared_through`](paths.rs)). A root declared at a `FOR ALL` name is read
through the name's bound: the entry records the bound where it names the label
a head parameter, and nothing where it declares the label a manifest member,
which the module's own member answers at every binding; a bound declaring
neither refuses the path as `NoSuchMember`. Dispatch
[resolves](../dispatch/README.md#paths) every path a type spells, as
the type is asked for, to a closed type or a class off the module's content
tree, and the reader reads each through that resolution: closed as it is, and
in `Typing` mode a class as its class's variable. A path variable
is closed by its root's binding: a module binder's binding is written into the
variables of the classes its paths read
([module substitution](../build/README.md#derived-names)), each through
[`path_binding`](paths.rs), the one door the run reads a path through too,
which over a binding that is a union of modules gives the union of each
module's answer. A **type binder over
a path** reads through the path's resolution in `Declaring` mode: closed where
the resolution is closed, and its class's variable otherwise.

**A surfaced key.** A `USING … SCOPE` block's
[surfaced key](../scope/README.md#names-that-arrive-at-run-time) is typed by the
heads its operand declares there, each a candidate of a use at the key. Where a
binding may make two of them one member, which function answers is a question of
the binding graph. A signature's head is typed by the shape its `SIG` declares
for it: the load reads the ascription's type, takes it where it is a signature
or an application of one, re-reads the `SIG` where it is declared, and
substitutes each head parameter by its pin or, unpinned, by the block's own
type name for it — a lexical variable, so the registration is rigid. The shape
is ranked as the registration is. A `MODULE` or `GROUP` body's definition is
typed where the body is, so its closed registered shape is the entry. The
function the key's list holds where the block runs answers each call, so the
entry carries no quantifier map and binds no parameter.

**What a bound licenses.** A spelling that reads an operand concrete, over a
run-bound name, loads only where the name's bound guarantees it at every
binding, so no binding refuses a spelling
([what a body may ask of a `FOR ALL` name](../../design/quantified-types.md#what-a-body-may-ask-of-a-for-all-name)).
`Elt.size` is the
[projection](../../lattice/src/types/vocabulary.md#the-node-vocabulary)
`(FIELD size OF Elt)` where `Elt`'s bound lies under `:{size :Any}`, which is
exactly where the lattice's door builds one, and `Unlicensed`, worded over
the bound, elsewhere. Substituting a binding rebuilds it into the binding's
field, which is what the closed spelling gives a load with that binding
declared, a union of record types included. A variant read off a run-bound
name, and an application, a `WITH`, a `NEEDING` or an `UNBUILT` whose head is
one, are `Unlicensed` too, each naming the bound's own spelling where it has
one: a binding under a union may be a lone variant, and the type a value
carries is always applied. A `MATCH … UNDER` over a bare run-bound name is
`NotUnion`. A surfaced name its module's signature leaves abstract, and a path
over a head parameter its signature leaves unpinned, lie under the bound the
signature declares. A name with no declared bound — either of those where the
signature gives none, a `:Type` parameter, a quote's hole or `$` name — lies
under `Any`, which licenses nothing. A name a `USING … SCOPE` surfaces is the
type its module's
static signature declares it at, where it declares it exactly: a manifest
member, or a head parameter the signature's application pins. A type declared
in a body over a run-bound name — `UNION Chain = #{Link: :{v :Elt}, …}` — is
no run-bound name: its declaration licenses what it shows, `Chain.Link`, an
application, a `WITH` or a `MATCH … UNDER Chain`, each checked at load
against the declaration.

**What a binding is written into.** A spelling whose value over a rigid
variable can differ from substituting first and elaborating after elaborates
to a **derived name**: a meet (`Elt & Number` meets to `Never` over a rigid
`Elt`, but is `Number` where `Elt` is `Number`), and a `NEWTYPE` or
`UNION` over a run-bound name. A derived name is a
lexical variable of its own, between ends that hold every binding's value, and
its **term** is the spelling, written over the names it reads. A binding gives
it the type its term elaborates to with the binding written in, which is what a
load with that binding declared elaborates the spelling to
([derived names](../build/README.md#derived-names)). So a `NEWTYPE` over a
`FOR ALL` name is one rigid type at load: two calls at one binding build one
nominal, and calls at two bindings build two. A type binder is closed or rigid: an alias or a
`SIG` over a run-bound name is rigid as written, and any other spelling through
a derived name. An alias or `SIG` fellow of a nominal over a run-bound name
is read relative over that name and sealed with the group, so it is the
derived name of its sealed twin at each binding. The declaration door reads through the load-time reader in a
mode that answers a run-bound name rigid. A callable whose `FOR ALL` bound
names a run-bound name carries its scheme's **recipe**, the bound written over
names, beside its static type; its body is typed once with the quantifier
bounded by the upper end of that bound, which holds at every binding, and a
question over the recipe builds the scheme with the binding written in
([a bound over an encloser's name](../../design/binding-graph.md#what-a-bind-site-binds)).
A `FOR ALL` bound inside a type — a `SIG`'s `VAL` scheme or a `SIG`'s own
group — that names a run-bound name is refused, `BoundOverRunBound`.

**Order.** A type is elaborated when it is asked for, and a unit asks for its
own in this order, after the paths it spells:

1. a component of type binders, through [the declaration door](#declarations),
   so a component reads the binders of the units before it;
2. each type expression the unit records — a sigiled type in value position,
   and the owner of one that projects a variant at a construction's head, a
   type part of an expression shape that births no callable, a `MATCH … WITH`
   guard — then the guards' check and each `MATCH … UNDER`'s check against its
   union;
3. each registration the unit binds, through [`callable_type`](signature.rs)
   or through its signature for a surfaced head;
4. the type of each callable the unit births, through the enclosing shape's
   reader, and its own group's levels.

**Guards.** Two guards of one `MATCH … WITH` arm set that type to one handle —
`Number` and `:(Number)`, an alias and what it names, `:(Number | Str)` and
`:(Str | Number)`, a `FOR ALL` name spelled twice — refuse the shape as
`RepeatedGuard`, naming both. Of several repeats, the refusal names the first
in program order, against the first guard written of its type. Two `FOR ALL`
names a binding gives one type repeat under it: the check is a stored
question, which that binding's instance answers. A repeated label, value
guard or `_` is syntax, which [the scope builder](../scope/README.md#three-tiers)
refuses where it reads the arm set.

### A union's variants

A `MATCH … UNDER` clause's variants are the members of its `Union` type node, in
stored order ([`variants`](variants.rs)). A label names the member of its name: a
declared variant by its own name, and a variant applied to arguments,
`:(Number -> Option)`'s `Some`, by its constructor's. A structural member,
`Number` in `:(Maybe | Number)`, has no name, so no label names it and only `_`
covers it. [`arms_under`](variants.rs) checks each `MATCH … UNDER` where the
program loads, beside the guards, over the variants its clause's text shows: a
clause that is no `Union` type node refuses as `NotUnion`, a bare run-bound
name among them; a label naming no variant as `NoVariant`; and, where no `_`
arm is written, a variant no label names as `Uncovered`. A family applied at a
run-bound name shows its variants whatever the name is bound to, so
`MATCH x UNDER :(Elt -> Option) WITH #{Some: (it)}` is refused at load for want
of a `None` arm. The check runs once, before any arm is selected, and never
under a binding or where the `MATCH` runs.

A variant's identity is its name, kind and payload, not its union: it unifies
with its standalone twin ([identity](../../lattice/src/types/identity.md)). So a
one-variant `UNION` is the same type as its variant, and is refused where it is
declared, and a lone variant is no union. A construction is exactly what it
builds, whatever path spells its head: `(Maybe.Some 3)`, `(Shape.Sized.Some 3)`
where `Sized`'s payload is `Maybe`, and `(Sm 3)` after `LET Sm = Maybe.Some`
are each exactly `Some`, and a construction through a [family](#families)'s
variant is that variant applied at what the payload pins, each parameter the
payload says nothing about at `Never`: `(Option.Some 3)` is exactly
`Some {Elem = Number}`, the type the value carries
([static types](../dispatch/README.md#static-types)). A union enters a static
type only through a declared type — a slot, a return, an annotation, an
ascription, a container's or a signature member's type — or as the join of
several variants: `[(Maybe.Some 3) (Maybe.None null)]` is exactly
`LIST OF (None | Some)`. So a `FOR ALL` name a call binds at a construction is
bound to the variant, `PICK (Maybe.Some 3)` over `x :Un` binding `Un` to
`Some`, and to the union only where the argument is ascribed to it,
`PICK ((Maybe.Some 3) :! Maybe)`. Two variants at one name solved in written
order are refused, as two unrelated types are, unless the slots rank alike.

**Refusals.** A closed type that does not elaborate refuses the load as
`ShapeError::Type`, located at the part the refusal is about, else at the type
expression or declaration holding it. Inside a quote's code the refusal is kept
in the code's closing record instead, and the `EVAL` that runs the code
reports it, since a quote is checked where its code runs
([quotes](../scope/README.md#building-code)).

**What a fact waits on.** The reader reads every fact through its `TypeContext`
and never says what it read: a question's reads are the names its asks mention
([stored questions](../build/README.md#stored-questions)). A derived name reads
as the names its term reads, so a type binder declared over a run-bound name
reads it. The rules hold no writer and lay every fact through the context, which
[`tests::boundary`](tests/boundary.rs) holds them to.

## Refusals

A type expression that does not elaborate is an `Elaboration`,
the vocabulary `scope` holds so a shape error can carry one, never a panic and
never a guess:

- `NotAType` — a type name bound to something other than a type value;
- `NoSuchMember` — a projection naming a union tag or record field its owner
  does not declare, or off an owner with neither — `Number.z`, or a ring of
  newtypes with no record type under it — and a head read or a path whose
  parameter's declared type, or the bound of the `FOR ALL` name its root is
  declared at, declares no type member of its label: `m.Carrier` under
  `m :Outer` and `Outer: Module`;
- `Unlicensed` — a spelling over a run-bound name its bound does not license
  ([what a bound licenses](#the-type-channel-at-load)): a field projection the
  bound does not guarantee, a variant read, or an application, a `WITH`, a
  `NEEDING` or an `UNBUILT` whose head is the name, worded over the bound as
  written;
- `Bound` — a bound that names a type variable or is `Never`;
- `BoundOverRunBound` — a `FOR ALL` bound inside a type, a `SIG`'s `VAL`
  scheme or a `SIG`'s own group, that names a run-bound name;
- `Quantified` — a quantified function type or expression shape written
  anywhere but as the whole type of a signature's `VAL` member or a signature's
  keyworded head, and a `TYPE OF` whose operand holds a quantified function;
- `MeetOverVariable` — a meet one of whose operands names a `FOR ALL` variable
  or a signature's head parameter, and another of which is no signature type;
- `MemberDisagrees` — a head read or a path through a meet whose parts fix
  its label, by a pin or a manifest member closed under its part's pins, at
  different types, so no module has one such member. It names the meet;
- `MemberUnsure` — a path a body reads through a meet that a module fitting it
  may give no one member of its label: a part fixing the label beside a part
  leaving it open, open parts under different bounds or one reading it other
  than covariantly, or a manifest member over a head parameter its part leaves
  open beside a pin or a part leaving the label open, with no closed manifest
  member fixing it ([a path](#what-a-type-expression-is)). It names the meet.
  A path the load admits off a module held at a meet, such as one through a name
  bound to a parameter, reads the join of the types the parts fix the label at,
  where the module fits every part there and that join is each pin written on a
  part. A pin counts where it is written on what the path reads the module
  through: an annotation, a parameter's declared type, or the field of a record
  type, a newtype or a signature's `VAL` member. A run refuses any other as
  `MemberDisagrees`, or as `NoSuchMember` where no part declares the label;
- `PinOutsideBound` — a closed `WITH` pin outside the bound of the head
  parameter it pins, so no module fits the application:
  `Counter WITH {Carrier = (Number | Str)}`
  under `Counter FOR ALL #{Carrier: Number}`. It names the parameter, the pin
  and the bound;
- `CycleWithoutNominal` — a type declaration that names itself through
  signatures and aliases alone ([above](#one-window-per-component)), at the
  member the door refuses. It names that member;
- `TooWide` — a quantified function type or expression shape whose `FOR ALL`
  group holds 64 or more names, or with 64 or more parameters or slots: a call's
  stored solve names each slot and pinned variable by a bit
  ([static types](../dispatch/README.md#static-types));
- `ParameterChain` — a head's type reading its parameter through one of the
  parameter's members, `elem.inner.Carrier` or `TYPE OF elem.inner`. It names
  the read as written;
- `ParameterCycle` — a parameter whose type reads itself through its head's
  parameters, `a :(TYPE OF b)` beside `b :(TYPE OF a)`. It names the parameter;
- `InexactOperand` — a `TYPE OF` over a value that is no parameter of its head
  and whose static type the load knows neither exactly nor as a module
  binder's. It names the operand;
- `Unsupported` — any other spelling: a `_` field, a `TYPE OF` operand that is
  no name or member chain rooted at one, a piece of a piece of a head's own
  `FOR ALL` name, `Elt.inner.size`, an outer quantifier read
  under a nested group, a head that is a run-bound name, an application whose
  arguments are not exactly the
  parameters its constructor declares, a `WITH` over anything but a declared
  signature or pinning a name it does not declare as a parameter, a bound on a
  `NEWTYPE` family or a parameterized union, and every declaration the
  door refuses but a cycle — a repeated head parameter, union tag or family parameter, a union
  with no variant, a family parameter at a contravariant position or inside a pin, and a
  forward reference inside a `SIG` body. An operator
  declaration or head naming `!=`, and an `==` whose result is not `Bool`, are
  `Unsupported` for the same reason a group head that would chain a symbol twice
  is: [`!=` is rewritten, never declared](../scope/README.md#operator-groups).

A type the elaborator cannot know where no binding is written in is
`Unknown`, never reported. Over a run-bound name the load's elaborator gives a
type, a derived name or a refusal, so it leaves a type unknown only past its
chain, as in a quote's code over a name the quote leaves open. `OpenAtRun` is
an `EVAL`'s refusal, at its entry, for a type of its code that nothing it binds
closes.

Elaboration writes nothing to a region: its transient runs live in the scratch
arena it is handed, and every node it builds is interned in the registry. A
refusal from the door binds no slot for the same reason: its window and staged
runs are scratch, and the registry it interns into is content-addressed, so a
handle minted before the refusal is content no name reaches.

## The import rule

**Outside doc comments and `#[cfg(test)]`, `elaborate` names `crate::memory`,
`crate::parse`, `crate::scope`, `crate::source`, `crate::symbols`,
`crate::type_lattice` and `crate::values`, and nothing else in the crate.** It reads each part's role off `parse`'s own
builtin shape table and the pair reader `scope` exposes to the crate, so a type
expression's parts are walked by the same facts the shape builder walked them
by.
[`tests::boundary`](tests/boundary.rs) reads this module's own source and fails
on any other `crate::` path, on an owning heap type outside the tests, and on a
retired lifetime name.

## Testing

[`tests/examples.rs`](tests/examples.rs) elaborates each production, each
refusal, and a callable's type and registered shape off each builtin shape that
births one — a bare definition and its combined twin alike — over a program
shaped and activated on the load's chain, in program storage, with every slot
bound or left empty as the test asks; [`tests/projections.rs`](tests/projections.rs) reads a record
field's declared type and a union's variant through an alias, a newtype layer
and a chain, and each refusal. [`tests/declarations.rs`](tests/declarations.rs) runs the declaration
door over the same harness: each declaration it elaborates, each group it
seals — a ring, a union and a newtype in one component, a ring written in either
order interning equal, a signature, an applied signature and an alias a nominal
member names back, each bound to its standalone twin, an alias tree whose
composite right side lists its nominal, and a group of signatures, an alias and a
union sealing to the same handles in every written order — the chaining record a bodyless `GROUP` head declares and the
two handles two directions make of one signature, each bodyless head spelling
the shape its definition registers, a signature's head parameters, its members
reading them under a group of their own, a `WITH` application and the meet of
two, a quantified type spelled only as a signature member's, and each refusal,
a cycle through signatures and aliases alone refused at the member it
re-enters among them, asserting the refused component left its binders' slots
empty. [`tests/module.rs`](tests/module.rs) runs the self-signature
over a module body activated in a cell with its slots bound by hand: a slot per
value binder and a manifest member per type binder, the empty body as the empty
signature, two bodies binding the same members in either order interning equal,
a member carrying the type its value carries rather than one walked from its
contents, a `GROUP` body's self-signature carrying the group it declares and
fitting the signature stating it.
[`tests/families.rs`](tests/families.rs) declares parameterized unions: a
family per variant, the builtin `Result` and `Error` each equal to the declared one, a union head
applied per variant, constructions through a variant ordered against
applications and the bare family, a recursive family and a ring of two, and
each family refusal, and a payload union whose members tie binding both.
[`tests/builtin.rs`](tests/builtin.rs) holds the door's own laws: each
overload erases to the entry it came from, a bucket interns one handle per
overload and a reserved bucket none, and the one union a builtin slot names
interns as the union of its three members.
The type half runs only inside the load's pass, so its suite is dispatch's
[`tests/types.rs`](../dispatch/tests/types.rs): it loads whole
programs and reads back each type the load fixed — a closed binder, ring and
callable equal to what elaborating through an activation gives; a `FOR ALL`
name at one level, in its callable's body and in a callable nested in it;
sibling bodies numbering their own names alike; a nested `FOR ALL` callable
rigid over its enclosing names, and one whose bound names a run-bound name; a
`:Type` parameter, an outer quantifier inside an inner group, a quote's hole and
a `$` name crossing into code each as a lexical variable; a path through a
module name one variable past every name level, two spellings sharing it, and
one through a parameter reading through its declared application; each
non-commuting spelling as a derived name; a type binder over a closed path
declared closed; a nominal over a run-bound type and each reader of it rigid;
each repeated guard; a refusal refusing the load, or kept in its
quote's code's closing record. [`tests/variants.rs`](tests/variants.rs) reads a
union's variants and the member each label names, a family's application by its
constructor's name and a structural member by none.
[`tests::boundary`](tests/boundary.rs) also holds the type half to reading
every fact through its `TypeContext`.

## Open work

- [Elaboration builds the graph](../../roadmap/one-build/elaborate-into-the-graph.md)
  — every typing rule here, asking the graph's builder.
- [Families as parameters](../../roadmap/features/families-as-parameters.md) —
  higher-kinded head parameters, and a constructor application leaving a
  parameter unpinned.
- [A scheme inside a type over an encloser's names](../../roadmap/types/schemes-inside-types.md)
  — a `FOR ALL` bound inside a type naming a run-bound name, which
  `BoundOverRunBound` refuses.
- [A module member is born at its static union](../../roadmap/types/union-members-born-at-static-type.md)
  — a self-signature reading each member's static type, annotated or not.
- [Unplanned work](../../roadmap/types/README.md#unplanned-work) — a
  family's variance, which no declaration states; a scheme with a variable a
  slot binds or a piece variable, read only at the head of a call; and a
  generic callable inside another type, which `Quantified` refuses.
