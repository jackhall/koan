# The node vocabulary

Part of [the type lattice](README.md)'s design.

A [`TypeNode`](node.rs) is one interned type's content: a variant tag, a scalar
payload, and **handles to its child types** — never owned substructure. Every run
a node holds is a slice laid in the node's tier, so a node is `Copy` and carries
no drop glue, and reading one out of a tier copies a few words rather than a
subtree.

- **Leaves** — `Number`, `Str`, `Bool`, `Null`, the two bounds `Any` (the top,
  and the default bound of a rigid variable) and `Never` (the uninhabited bottom,
  the identity element of both `join` and union canonicalization), and two of the
  three family tops, `AnyValue` (spelled `Value`) and `AnyCode` (spelled `Code`).
  See [three families](#three-families).
- **Code kinds** — what a piece of written code is: `Block`, `Expression`,
  `Declaration`, `Binder`, `Literal`, `Symbol`, `Name`, `Keyword`, and the four
  unspellable kinds `Identifier` (a value name), `TypeNameToken` (a type name),
  `SigiledTypeExpr` (a lone `:(…)`) and `RecordType` (a lone `:{…}`). A quote
  needing no name is typed by one, and a builtin slot read as written is typed
  by one or by a container of them. They are
  ordered among themselves by the code tree ([the code family](#the-code-family)) and all
  lie under `Code`.
- **`CodeNeeding`** — a code kind and the names its code needs where it is
  built, spelled `:(Expression NEEDING #[y])`: a quote's carried type, and a
  code parameter's. Its names are a symbol-sorted set and never empty, since a
  kind needing nothing is the bare kind.
- **`OfKind(KKind)`** — a type-accepting argument slot carrying the shallow
  [`KKind`](kind.rs) it admits. It is **type-channel only**: it admits a type
  *value*, never a runtime instance. A value is matched by a type, never by a
  kind.
- **Composites** — `List`, `Dict`, `Record` (structural, width- and
  depth-subtyped), `KFunction` (a named-parameter record plus a return),
  `Union` (canonical: deduplicated, no nesting, no member below the rest, two or
  more, in the order first written), and `ConstructorApply`.
- **`ExpressionShape`** — the type of a keyworded, positional definition reached
  by dispatch: the interleaved keyword/argument element sequence a call must
  spell, each slot's [priority class](solving.md#priority-classes), and the
  return. It is *representationally* distinct from `KFunction`: a lambda takes a
  record value of named arguments and is reached by name; a shape is reached by
  its keyword sequence and its argument *positions* are load-bearing, which a
  canonically ordered parameter record erases. So no shape is ever equal to,
  satisfies, or is satisfied by a lambda type. Neither binds a variable: a
  `Quantified` inside a function type or a shape reads the enclosing scheme's
  group, and one holding no variable is concrete.
- **`Scheme`** — a quantified callable's type, and the one **binder**: a
  quantifier group over a body, a `KFunction` or an `ExpressionShape` whose
  free `Quantified` positions read that group. The group is one reference into
  the region, holding each variable's name, its bound and its **binding**, in
  group order; the names are render-only. The body is the scheme's one child,
  and its node says whether the scheme is a function or a shape. Only the two
  scheme doors, `function_scheme` and `shape_scheme`, mint one, and only over
  a non-empty group: for an empty one they answer the plain body. Every walk
  asks [`binds_quantifiers`](node.rs), true of a scheme alone, rather than
  naming the arm.

  A variable's [`Binding`](node.rs) says how a call solves it:

  - `Solved` — the slots typed at it solve it, as they solve any `FOR ALL`
    name.
  - `Names(slot)` — that slot **binds** it: a call solves the variable to the
    type the slot's argument, a type value, names, as a `:Type` parameter its
    head's types read binds its own name
    ([solving](solving.md#a-slot-binding-a-variable)). A shape's slot is given
    by its position among the slots, a function's parameter by its index in
    symbol-sorted key order.
  - `Piece { of, step }` — it is a **piece variable**: a call solves it to the
    piece `step` of what it solves its **base**, the variable `of`, to
    ([solving](solving.md#a-piece-of-another-variable)). A `PieceStep` is
    `Step`, a structural piece as a `Projection` (below) reads it — a record
    type's field, a list's element, a dict's key or value — or
    `Member { through, label }`, the type member `label` that the base fits
    the signature or application `through` at, or, where `through` is a meet
    of them, the one type at which the base fits every part declaring
    `label`, which a base may lack
    ([a piece of another variable](solving.md#a-piece-of-another-variable)).
    A head has one where it reads
    a piece of its own `FOR ALL` name: a slot `n :(Elt.size)` under
    `Elt: :{size :Number}`, or a return `m.Carrier` over `m :Outer` under
    `Outer: Counter`.

  The bindings are identity, as the bounds are: the digest hashes each, and a
  piece's `of` is renumbered with the group, so two alpha-variants that number
  its base differently are one handle. A piece variable's bound is no input:
  the scheme doors compute it, as the piece of its base's bound for a `Step`
  and `Any` for a `Member`. They refuse a piece whose base is itself a piece, a
  `Step` its base's bound does not guarantee, and a `Member` whose `through`
  does not leave `label` an unpinned head parameter, or, as a meet, has no
  part that does. A piece variable is a
  `Quantified` position of the body like any other; it is not listed under
  `FOR ALL`, and renders where it occurs as its piece over its base,
  `(FIELD size OF Elt)` or `(MEMBER Carrier OF Outer)`. The order, `join` and
  `meet` read no binding. A solve reads both kinds; *fits* between two
  expression shapes and the overload ranking read a piece binding alone,
  through the class walk the solve shares
  ([priority classes](solving.md#priority-classes)).
- **Five rigid variables**, and the split is deliberate. `Quantified` is
  positional and bound by the enclosing scheme, so two schemes alpha-equivalent
  under a renaming intern to one node, and a free one in a declared slot is what
  a call solves. `Parameter` is *named*: a signature's head parameter, which its
  members read and `WITH` pins by name. A **lexical variable**
  (`Lexical`) is a name only a run binds, read where the program loads
  ([the type channel at load](../../../src/elaborate/README.md#the-type-channel-at-load)):
  it is positional by its level along the lexical chain that declares it, and
  carries its name, which renders it. A **path variable** (`Path`) is a path
  class's: the one type every path of a class is at every run
  ([module design](../../../design/modules.md#comparing-two-paths)). It is
  named by a `PathClass`, a digest of the class's content computed outside the
  lattice and held as identity alone, and carries the member's name, which
  renders it. A **derived name** (`Derived`) is a type a rule over lexical
  variables hands back that no other node spells
  ([derived names](../../../src/build/README.md#derived-names)): it is named
  by a `DerivedId`, a digest of its term computed outside the lattice, and
  carries the term's **spelling** as a template: pieces of text between its
  operands, each operand a type handle that is no child of the node. The id,
  the template (its text and its operands' digests) and the two ends are its
  identity. It renders by its template, each operand as any type renders, and
  has a lower end and a bound, and every relation treats it as a lexical variable. No scheme
  captures a lexical, a path or a derived variable and no solve binds one.
  The five share the rigid rule in
  *fits*, the substitution mechanism, and the role of the rigid side in a
  specificity check. Each is **bounded by** a closed type — a `KType` that holds
  no opaque carrier and is not `Never` — and lies under its bound and
  under everything above it, a union included: a variable bounded by
  `Number | Str` lies under `Number | Str | Bool`, though under neither member.
- **`Carrier`** — the carrier an opaque view hides a head parameter behind,
  keyed on a `ContentKey` the module layer computes from the view's content and
  the lattice never interprets
  ([module design](../../../design/modules.md#carriers-and-paths)): two views of
  equal content share one carrier, two of other content never unify. It is no
  variable: a value carries it, so it is concrete, and the order treats it as
  an **atom** — under itself, a union holding it and `Any`; above only itself
  and `Never`. It records `met`, the bound its view's source met, as payload
  rather than a child, and only a signature's fit reads it, where a solved head
  parameter is checked against the asked bound
  ([*fits* over signatures](relations.md#signature-types)).
  A lexical variable and a derived name have a **lower end** too, a closed type under its bound:
  below it lie itself and whatever lies under that end, where below
  `Quantified`, `Path` and `Parameter` lie only themselves and `Never`. A name a
  `FOR ALL` declares has the lower end `Never`; a later priority class reads an
  earlier one's variable as a lexical variable between two ends
  ([priority classes](solving.md#priority-classes)).
- **`Projection`** — one piece of whatever a lexical variable is bound to, at
  a [`Step`](node.rs): a record's field, a list's element, a dict's key or
  value, each a covariant child of its container. Its one child is its
  **base**, a `Lexical`, a `Derived` or another projection, so
  `(FIELD g OF (FIELD f OF Elt))` is a chain. It is a rigid variable of its
  own: it carries two ends, the
  piece of its base's lower end and the piece of its base's bound, and shares
  the rigid rule through them, so its identity is its base and step alone.
  [`TypeChain::projection`](chain.rs) is its one door, and builds one only
  where every binding has the piece — where the base's bound lies under the
  step's family, `:{f :Any}`, `LIST OF Any` or the dict top — answering `None`
  elsewhere. Its canonical shapes are part of identity: over a concrete base
  it answers the piece, over a union the union of the members' pieces, where
  its two ends meet that type, and where its bound's piece is `Never`, `Never`.
  A rebuild never descends to its base, though a visit does: only a reading
  through intervals replaces a base, and it reads the projection whole, as the
  door's piece of what the base reads as, or as the projection's own end where
  that type lacks the piece
  ([reading through intervals](solving.md#substitute-then-ask)). So a run
  reading its binding in reads the binding's piece. A type member is
  no step: a module's own type need not name one, which its fit against a
  declared signature supplies, so a member read is a
  [path](../../../src/dispatch/README.md#paths). It renders as
  `(FIELD f OF Elt)`, `(ELEMENT OF Ll)`, `(KEY OF Dd)` and `(VALUE OF Dd)`,
  words no parser reads.
- **Signature types** — three nodes, each read as a set of
  [applications](relations.md#signature-types). A `Signature` is owned interface content: a
  `SIG`-declared interface, a module's self-sig, a view's signature and the
  empty signature that `:Module` lowers to are all this one node, distinguished
  only by the schema. It carries no binder and no label: two textually identical
  declarations are one type. A `SignatureApply` is a declared signature with
  some of its head parameters pinned, `Stack WITH {Elt = Number}`, and a
  `SignatureMeet` is two or more applications, none lying above another, sorted
  by handle so the set's identity is order-blind.
- **`Sibling` and `SetMember`** — the pre-seal and post-seal forms of a
  co-declared nominal group. See [recursive groups](identity.md#recursive-groups-identity-is-the-scc-not-the-declaration). A member's schema
  is a newtype's representation, or a type-constructor family's: the type a
  construction through it wraps, written over one `Quantified` per parameter —
  indexed in the symbol order the member stores its parameter names in — or
  none, for a family that constructs nothing. A sealed member is a leaf to
  interning's probes and to every rebuild, so those quantifiers never reach a
  type outside it. A
  `ConstructorApply` applies a family to a symbol-keyed argument record.

## `KKind` is the order on the type channel

Kinds form one subsumption lattice —
`AnyType > { Signature, ProperType > { NewType, TypeConstructor } }` — and
`OfKind(x) ≤ OfKind(y)` iff `y.admits(x)`. The signature wall lives here: a
proper-type slot names what can type an ordinary value, which a signature is not.
`AnyType` is a *slot* expectation only, never a classification `kind_of` produces.
As `OfKind(AnyType)`, spelled `Type`, it is also the type family's top.

## Three families

Below `Any` lie three disjoint family tops: `Value`, `Type` (`OfKind(AnyType)`,
the kind order's top) and `Code`. A type lies under a family top by its own node
shape, per the table in [`family_top`](order.rs):

| Family top | Node variants |
|---|---|
| `Value` | `Number`, `Str`, `Bool`, `Null`, `List`, `Dict`, `Record`, `KFunction`, `ExpressionShape`, `Scheme`, `ConstructorApply`, the three signature types (a module is a value), `SetMember`, `Sibling` |
| `Code` | every code kind: `Block`, `Expression`, `Declaration`, `Binder`, `Literal`, `Symbol`, `Name`, `Keyword`, `Identifier`, `TypeNameToken`, `SigiledTypeExpr`, `RecordType` |
| `Type` | every `OfKind` |

The other nodes take their family from elsewhere. A union lies under a top when
every member does, and a rigid variable when its bound does. A variable bounded
by `Value` lies under `Value`, and one bounded by `Value | Type` under that
union. A variable bounded by `Any` — the default bound of a `FOR ALL` name and
of a signature's head parameter — lies under no family top: a value sealed behind
an unbounded parameter satisfies that parameter and `Any`, but not `Value`. A deferred return lies under
none, since its return is not known. So no type but `Never` lies under two tops.

A pair of tops is their union: `Value | Type` is the top of values and types
together, since a named node for it would be a second node for one type. A
union holding all three tops is canonicalized to `Any` by
[`union_of`](chain.rs), so the three families together are the whole
lattice. Left uncollapsed, that union would be a second top strictly below
`Any`, missing only the variables bounded by `Any`, which lie under no member.

## The code family

The code kinds form a tree under `Code`. A smaller syntax lies under a larger one
wherever it can stand in its place:

```text
Code
└─ Block                  statements; written, two or more
   └─ Expression          one statement
      ├─ Declaration      declares a name or a shape: VAL, a bodyless head
      │  └─ Binder        also installs where it is written: LET, an EXPR definition, …
      ├─ Literal          a lone scalar literal or nested quote
      ├─ Symbol           a lone token
      │  ├─ Name          a value or type name — what a declaration binds
      │  │  ├─ Identifier
      │  │  └─ TypeNameToken
      │  └─ Keyword
      ├─ SigiledTypeExpr  a lone :(…)
      └─ RecordType       a lone :{…}
```

A lone literal, name or keyword is an expression because dispatch evaluates it as
a statement in its own shape, and an expression is a block of one statement, so
a body slot typed `Block` takes `#(x)`. A block is no expression, since a slot
wanting one statement cannot take several. The tree is written once, as
[`KType::code_parent`](handle.rs) — the kind directly above a code kind — and
`within_code` walks it; both are `const` over handles, so the order's leaf arm
and a registry-free admission read the same edges. Join needs nothing of its
own: a union drops a member under another, so `Literal | Expression` is
`Expression`, and two kinds on different branches meet at `Never`.

**A code kind needing names** is `CodeNeeding`, built through
[`TypeChain::code_needing`](chain.rs), which sorts and deduplicates the
names and answers the bare kind for none. A bare kind is the kind needing
nothing, so one order covers both: a code type lies under a kind needing names
when its kind lies under that kind and every name it needs is among them. So
`:(Expression NEEDING #[y])` lies over `Expression`, over `Binder` needing `y`,
and under `Expression` needing `y` and `z`, and all of them lie under `Code`. A
parameter of that type therefore admits a quote whose needed names its list
covers. Two code types meet at their kinds' meet needing the names both need,
and at `Never` when the kinds do; the join is the ordinary union. A code kind
needing names holds no variable, so every walk treats it as ground.

**An unbuilt code kind** is `CodeUnbuilt`, spelled `:(UNBUILT Block)` and built
through `TypeChain::code_unbuilt`: code of that kind or under it, needing
whatever it needs — the type of composed code no build has classified, since
only building its shape can say which names it needs. It lies above every code
type whose kind lies within its kind, `NEEDING` lists and unbuilt kinds
included, and under `Code` and every unbuilt kind above its own; it lies under
no bare kind and no kind needing names, since it may need more. `Code` already
admits code whatever it needs, so `UNBUILT Code` is `Code`, one handle. An
unbuilt kind meets a code type at their kinds' meet, needing what the other
needs, and two unbuilt kinds meet unbuilt; join is the union, which drops a
member under another. It holds no variable either.

Which kind a written quote is belongs to `parse`
([`KExpression::code_kind`](../../../src/parse/ast.rs)); the lattice holds only the order.
Containers of code are ordinary value types — `List(Name)` lies under
`List(Code)` and so under `Value` — since a container is a value whatever its
elements are.
