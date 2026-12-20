# Identity and storage

What a type handle is, what a typed handle promises, and where the lattice keeps
its nodes. Part of [the type lattice](README.md)'s design.

## Identity: a handle is a content digest under two flags

A [`Handle`](handle.rs) is a bare `u128` — no pointer, no index, no reference to
the registry that minted it. Its low 126 bits are the type's content digest,
and equality, hashing and ordering read those alone: **comparing two types is
comparing two integers**, and no structural descent exists to fall back to. The
width is chosen so an accidental collision is less likely than a hardware fault,
which is what makes digest equality *be* type equality with no repair path.

The word's top two bits are flags, not digest: **in-root**, whether the node
lies in the root — the frozen load or an image below it, or on the load's
chain, the root builder or an image — which is closed after the load, so the bit is fixed for the program's life; and **concrete**,
whether nothing parametric is reachable from the node. A digest is the low 126
bits of its hash by construction, so no flag reaches a recipe, a child digest
or a verdict key, and a type's identity is its content wherever it lies. A
node holds its handle, flags set as it is laid — in-root where it is laid into
the root builder — and the builtin constants bake both in, so a reader asks
either question of the handle alone, with no lookup: a chain skips the root
for a handle whose in-root bit is clear, adopts a root handle with a bit test,
and reads a verdict over two root handles from the root's table and the agent
tier's alone. A
handle therefore resolves against the root of the program that minted it: a
root handle read through a chain over another root that lacks it is a miss,
and a miss on a handle panics.

Three things follow, and each is load-bearing:

- **There is one recipe** ([digest.rs](digest.rs)). A node's digest is its tag
  byte, its own scalar payload, and its children's digests — which are already
  known, because each child is interned first. Nothing in the recipe walks a type: it is
  one layer deep. The only buffer it needs is the symbol sort an order-blind
  field list or union digests under.
- **Identity is interner-independent.** The digest is a pure function of
  content, so two independently built types with the same content are equal with
  no shared registry.
- **Nothing in the vocabulary is generative.** The one node keyed on something
  outside type content is an opaque view's carrier: a `Carrier` holding a
  `ContentKey`, an identity the module layer computes from the view's own
  content and the lattice never interprets, folded into the carrier's digest
  ahead of its name and its declared bound. Two views of equal content therefore
  share a carrier, and two of different content never unify
  ([module design](../../../design/modules.md#carriers-and-paths)).

The hasher lives in `digest.rs` and only there. Every payload begins with a
distinct domain tag byte so no two variants can share a digest, every text run is
length-prefixed so concatenation is unambiguous, and every child digest,
`ContentKey` and integer is fed little-endian.

A scheme's digest is its tag, its group's arity and each variable's bound in
group order, and its body's digest. The names are never fed, so two
alpha-variants are one handle and the group holds whichever spelling was
interned first. A function type's and a shape's digests take no group: a
variable inside one is a `Quantified` child, digested by its index and bound.

### Typed handles

A raw `Handle` is identity only. Every door and relation the rest of koan calls
takes a **typed handle** over it, which adds nothing at run time and says what
the type may hold:

- a [`KType`](handle.rs) is **concrete**: outside a sealed `Signature` or
  `SetMember` node it holds no free `Quantified`, no lexical or path variable,
  no head `Parameter` and no scheme. An opaque carrier is concrete, since a
  value carries it and dispatch reads it. Every value but a quantified callable
  carries one;
- a `Parametric` may hold a variable, but no scheme;
- a `Scheme` is a quantified callable's type: a `Scheme` node, a non-empty
  `FOR ALL` group over a function type or an expression shape. `Scheme::group`
  reads its group alone, and `DeclaredType::view` reads a declared type whole —
  its group, empty for a type, and its body's node, the positions read as
  `Parametric`;
- a `DeclaredType` is a type or a `Scheme` — what a callable, a registered
  shape, a signature member and a function value are typed by.

Only the lattice wraps a raw handle into a typed one: the wrapping trait is
sealed. So a `KType` is concrete because every door that yields one builds it
from concrete children or checks it. A `KType` converts into a `Parametric`; a
`Parametric` becomes a `KType` only by a substitution that answers every
variable, or through [`TypeChain::concrete`](chain.rs), the one checked
conversion, which reads the handle's concrete bit.
`TypeChain::concrete_declared` lifts it over a `DeclaredType` — a type
narrowed through `concrete`, a scheme kept as it is — and is built on it, so
`concrete` stays the one conversion; each caller names the invariant behind
the answer it expects. Every door that builds a type
from child types is generic over the handle, so it yields a `KType` from
`KType` children and a `Parametric` from parametric ones. A `KType` asked of a
parametric child is a compile error, which a `compile_fail` doctest on
`TypeChain::list` pins. A scheme is minted only by `function_scheme` and
`shape_scheme`, which intern the plain body and then bind the group over it,
and answer a `DeclaredType`: the plain type where the group is empty.

Inside the lattice every walk and relation runs over references to stored nodes
([storage](#storage-a-root-and-its-branches)), and [typed.rs](typed.rs) wraps
each relation for the rest of koan: it looks each operand up once, and says,
where it wraps a result, why the result keeps its handle's promise.

## Storage: a root and its branches

The registry is a root and its branches ([tiers.rs](tiers.rs)), in three
kinds of tier. The **frozen load**, the root, holds every type the load
builds, for the life of the program. While the load runs, a `RootBuilder`
grows it in a bump its owner keeps for it; the load's end freezes it into a
`Frozen`, laid in that bump, which interns nothing and records no verdict, so
the run reads it and never writes it. It holds no cell, so it is `Sync` and
every agent may read one load from its own thread. The root is a stack: the
frozen load, and its builder while the load runs, rest on **images**, frozen
tiers compiled into the binary ([image.rs](image.rs)) — the embedder's builtin image,
which rests in turn on the lattice's **seed**, the nodes its fixed handles
name. A `Frozen` names the tier below it, and a probe of the root reads each
table in turn, its own first, so the load holds only what its program adds,
and content an image holds interns as the image's node. An image is generated
Rust source, checked in: a `static` per node whose children are references to
other statics, its table a static run of slots, and the texts of the symbols it
names a static tier below the interner's own. The linker fills each reference
in, so nothing runs to stand an image up and nothing writes it. The **agent
tier**
(`Agent`) holds what one agent rests above the load: insert-only, each node
laid alone in the agent's bump, where it never moves, and released whole at
the agent's death. A **branch** holds the types the
run builds in one habitat half — a cell's region or a scratch habitat: a small
table in that half's bytes, laid by the first door that writes into the half,
whoever runs it, and released with the half. Every node a tier holds — with
every slice the node holds — lives where the tier does, and nothing the lattice
owns carries drop glue, so a bump or a half releases its tier and every node in
it whole. A type the
run builds lives in the habitat of the value it is laid down with, so a
run-built type lives exactly as long as the values that carry it, and every
handle a value carries resolves from the value's own habitat — in its branch,
in its region's branch for a scratch value, or in the agent tier or the frozen
load. An embedder may
lay a value's memo in a shorter tier than the value's — a region value's in
its scratch — where it proves no reader outlives that tier
([type tiers](../../../design/type-tiers.md#the-scratch-branch-as-a-cache));
the lattice does not check it, and a read after that tier's reset misses.
Each door interns
into the branch of the habitat its writer allocates into: a `Shares` tenant into
its host's, a result built into a home into the home's. A door reads and
interns through a [`TypeChain`](chain.rs) over the half it writes, a
`Habitat`. It reads its tiers longest-lived first, under
`'load: 'agent: 'here: 'scratch`: the frozen load, the agent tier, for a
scratch habitat its region's branch, then the tier it writes. A node
references nodes of its own tier or a longer-lived one by covariance alone, so
no tier is read at a brand unrelated to the chain's own. The agent tier is
read through the object-safe `AgentTier` at the chain's brand, since a tier
written through shared borrows is invariant in its lifetime; the region's
branch through an object-safe `Tier` that re-reads that half's slot on every
probe, so a branch laid there during the step is seen and the lattice needs no
`unsafe` for it. The chain holds that
half by value beside the one it writes (`Halves`, which `Habitat::region`
hands the chain), so building one lays nothing; no branch holds it, since a
half's door is valid for one step. A chain is built per step and never
stored. Two chains read fewer tiers: the load's, which writes the root builder
and reads nothing above it, and the **resting chain**
(`TypeChain::resting`), which writes the agent tier and reads the frozen load
alone above it, so a node laid there never references a branch's. Two
read-only doors let an embedder see where a type lands:
`TypeChain::half`, the half the chain writes, and `TypeChain::in_root`, whether
a type's node lies in the frozen load — on the load's chain, in the root
builder — which reads the handle's in-root bit.

How a value's types reach another habitat is the crossing's
([crossing](../../../src/values/README.md#crossing)), over three doors
([transfer.rs](transfer.rs)). Nothing bounds what a pinned value carries short
of walking it — a part keeps its own memo under `Any`, a union, a function type
or a carrier, and a closure's captures carry branch handles under a type that
is not porous — so neither pin door walks the value; both rest on a pinned home
outliving its destination.

- A **link** points the destination's branch at the home's: one pointer, laid
  at a pinned birth whatever the home holds. A spawned child links its
  spawner's; a hop's successor or what a root work leaves links its home's
  where the destination has laid no branch yet, as a new cell has not. A read
  by handle that misses every tier the chain reads walks the links and
  caches the hit in its own branch, so the walk is paid once per handle per
  cell; an intern probes no link, laying a duplicate of content an ancestor
  holds, which identity by digest allows. A home with no branch needs no link:
  its values carry load and agent handles alone. A link follows a pin rather
  than the call tree, and a branch links once, as it is laid, to a branch
  already laid, so links never cycle and a branch's depth never changes once
  another links it.
- A **merge** enters every node of the home's branch into the destination's by
  reference: at a pinned result or view, and at a pinned birth into a half
  that has already laid a branch — a tenant's, whose branch is its host's. A
  home's value may carry a part whose type the home reached only through its
  link, since a read caches the node it reads and not that node's children, so
  the merge goes on through the home's links, branch by branch, up to the
  first branch the destination already reaches. A branch records its link
  depth and a 32-bit tag of its chain's bottom's address as it is laid, so
  that check walks the destination's chain only as far as the depth of the
  branch it checks, and answers at once for a branch on a chain whose tag
  differs; a tag shared by two chains costs steps, never a wrong answer, since
  equal depths compare full addresses. A merge pays for how far above the
  destination the two chains meet, never for how deep they sit. A
  result merged into its spawner stops after the child's branch, and a result
  forwarded to an ancestor stops at once, since the reading cell's branch
  links it.
- An **adopt** re-lays a type the destination lacks, and everything under it,
  at the same digests and flags, children first, for a copy, whose home need
  not outlive its destination: the third conversion on stored content,
  `Content::transfer`, beside `Content::lay` and `StoredNode::view_as`. A handle
  a side table holds — a schema's, a group's bounds, a component's member
  schemas — is adopted after its node is laid, which closes every cycle by a
  hit, and a sealed component is re-laid once, its table already absolute.
  An adopt reads the type from the home's branch and the branches it links,
  or from a whole chain — every tier and link that chain reads — where a
  type's children lie in several of them, as a caching body's do when its
  value leaves it
  ([type tiers](../../../design/type-tiers.md#the-scratch-branch-as-a-cache)).
- A **term** carries a type past the chain that interned it. `TypeChain::export`
  writes a [`Term`](term.rs), a plain-data copy of the type nodes a type
  reaches that a named reader lacks — each keeping its source's handle and
  content, its children by reference to the term's own copies, and every type
  node the reader resolves itself a stub holding its handle alone — and
  `TypeChain::mint` lays it in any chain over the same root through the
  transfer an adopt takes, the term standing in as the source. So one descent
  re-lays a type wherever it goes, and a minted type keeps its handle. A term
  is `Copy`, covariant and drop-free, so it may rest where no type may: no
  chain resolves a handle through it.

Each node is a [`StoredNode`](stored.rs) laid alone in its tier: its handle —
the digest under its flags — then 32 B of content, 48 B in all. The content names each child — and each
bound, lower end, code kind, carrier's met bound and application signature — by
a reference to that child's node, so a walk or a relation steps from node to
node and never consults a table. A shape's element keeps its slot's priority
class, a `u16`, beside the slot's reference. A field no hot path reads sits
behind one reference laid on an intern miss: a carrier's key and name, a
lexical variable's name, a path variable's class and name, a signature's schema, a deferred return's surface, and
a sealed member's component.
[`TypeChain::node`](chain.rs) reads a stored node back as a `TypeNode`,
every field by value and each child as a handle, so no reader outside the
lattice sees this layout.

A tier's table holds a reference to each node and nothing else. The digest is
already uniformly distributed, so the table hashes it by its low word and finds
a node by comparing against the digest the node holds: the digest is stored
once, in the node. A handle is looked up once, where it enters the lattice — at
a typed door or a public reader, or where it is read out of a quantifier
group's bounds or a schema, which keep handles because koan reads them — and a
lookup is routed by the handle's in-root bit: a load handle's is one probe of
the frozen load, and any other's one probe of the agent tier and one per
branch the chain reads — one in a region, two in a scratch habitat — and, for
a handle those tiers lack, one per link walked, once per cell. The registry holds `Never` and
`Any` by reference, so producing either costs no lookup. Interning is
insert-if-absent along the chain, so building the same content twice in a half
yields one node and two equal handles. Identity is by digest, so two branches
holding one content hold one handle and two copies: two nodes compare, order
and hash by their digests, and a reference is an identity only within one
table.

The tiers keep different tables. A branch's is a
[`DigestTable`](../../../bumpstorage/src/digest_table.rs) in its region: 16 B slots, each the
digest's low word beside the node's reference, probed linearly at a load of at
most one half. A region's writer lays fixed runs and has no allocator, so the
table grows by laying a run of twice the length and re-placing each slot by
its stored word, reading no node. The root builder's is a hashbrown table in
the load's bump, where its grown build and its stranded bucket arrays are paid
once. The freeze lays one run for its nodes and places each into it as a
digest table would, a [`FrozenTable`](../../../bumpstorage/src/frozen_table.rs): the same slots,
probed the same way, but a plain slice filled while it is exclusively held and
never written after, so the frozen load holds no cell. An image's table is a
`FrozenTable` over a static run, its slots placed the same way when it is
generated. The
agent tier's is a hashbrown table over the agent's bump, whose miss is one
group probe of control bytes, since every intern that misses the frozen load
probes it next. An intern, which has a digest and no flags, probes the frozen
load first, then the agent tier, the region's branch and a scratch branch,
and skips a branch that holds nothing; a read by handle probes the frozen load
alone for a load handle, and for any other the agent tier, the region's
branch, then a scratch branch, then the links.

The lattice's [node-table benchmark](../../benches/node_table.rs) times both
tables over 48 B linked stand-in nodes, from 1,000 to 60,000 entries, each
grown from its smallest size and presized
(`cargo bench -p lattice --bench node_table`):

| | digest table | hashbrown |
|---|---|---|
| dependent hit, warm, 60k | 28–33 ns | 27–36 ns |
| dependent hit, cold, 60k | 258 ns | 348 ns |
| miss, 60k | 12 ns | 2.2 ns |
| dependent hit, branch of 8 | 3.5 ns | 8.5 ns |
| table bytes per entry, grown | 33–44 B | 12–20 B |
| build, grown over presized | 1.2–5.4× | 2.8–5.2× |

Warm, the two hit alike, since hashbrown's control bytes stay cached; cold, a
digest-table hit reads a slot line and the node, where hashbrown reads a
control group, a bucket and the node. Hashbrown's miss is one well-predicted
group probe, where linear probing takes a branch per occupied slot, which is
why the root builder and the agent tier keep hashbrown. The frozen load
probes as the digest table does, so an intern of a type the load lacks pays
the digest table's miss there before it reaches the agent tier. With a
hashbrown table of 16,000 ahead of a digest-table branch of 256, the long
table first costs a lookup stream drawing a tenth of its keys from the branch
23.2 ns per lookup against 27.0 ns branch first, and a stream drawn wholly
from the branch 6.5 ns against 6.1 ns.

Each node whose children decide them carries six flags computed off those
children at intern — whether a free quantifier, whether any rigid variable,
whether anything parametric, whether an opaque carrier is reachable, and
whether the type is porous or exposing
([porosity](../../../design/type-tiers.md#porosity)) — and
every other variant's are a constant of its kind, so each probe is one read of
the node. Two more see inside a signature: whether a sibling, and whether an
opaque carrier, is reachable from the node through any handle a signature or
an application holds too. A signature and a variable store these two beside
their kind's constant, since a variable's bound may hold a sibling or a
signature naming a carrier. A ninth sees inside a scheme: whether a lexical,
path or derived variable, a head parameter or a projection is reachable
outside sealed content, a scheme's body included — a variable no scheme
binds. The flags fill a `u16`. The probes are the lattice's own;
the rest of koan reads quantified-ness off a `DeclaredType`'s arm and
concreteness through `concrete` or `concrete_declared`.

The **verdict tables** ([verdicts.rs](verdicts.rs)), one per tier, are keyed
by `(subject, candidate, relation)`, and each keeps every verdict it is given.
A verdict over two load types is recorded at the load in the root builder's
table, which the freeze copies into a read-only `FrozenTable`, complete for
everything the load asked; the run writes no load table, so one the run
reaches is recorded in the agent tier's, as is one whose types are load or
agent types. Any other is recorded in the table of the shortest-lived branch
holding one of its two types — the branch a lookup finds it in — so a verdict
over a branch's type is released with the branch. A verdict over two load
types is therefore read from the frozen load's table, then the agent tier's,
and any other from the own branch's, the region's, then the agent tier's. An
image's type is a load type here, and an image carries no verdicts, so a
verdict is read from the load's own table, never an image's.
The root builder's and the agent tier's tables are
[`DigestTable`](../../../bumpstorage/src/digest_table.rs)s of verdict entries laid in their
bump at the first verdict, and a branch's laid in its half, each growing and
dropping nothing. A key's two digests fold into its word and a slot compares
the whole key, so a collision costs a probe and never a wrong answer. A
verdict over a digest pair is a pure function — once computed it never
changes — so **verdicts are never load-bearing**: where one is kept is
retention alone, and a verdict a table lacks costs a re-walk, never a wrong
answer. The registry therefore owns nothing on the global heap: the frozen
load and the agent tier rest in bumps their owner keeps for them — in a
loaded program, the [substrate's own](../../../src/program/README.md),
released whole with the rest — and each branch in its half.

### Downstream memos

The same tables keep a **memo** for a walk a downstream crate runs over type
nodes (`MemoKind`): a pure answer about types alone, which the lattice never
reads. An entry's answer is one word (`Answer`) — a verdict's bool or a
handle's bits — so an entry stays 64 bytes. Two shapes share the tables under
the relation `Memo(kind)`:

- a **flag** over two types (`memo_flag`, `record_memo_flag`), placed and read
  as a verdict is;
- a **type for one member of a group** (`memo_member`, `record_memo_member`),
  a group being a sorted, deduplicated set of types. The key is the group's
  digest (`group_digest`, its own domain, so it never names a node) beside the
  member's. The entry is placed in the shortest-lived tier holding any of the
  group's types or the answer, and read from every tier, longest-lived first.

Like a verdict, a memo entry is never load-bearing: one a table lacks costs a
re-walk. `values` keeps its [fill](../../../src/values/fill.rs) and its hides
walk here.

Every door that sorts, flattens or canonicalizes takes a **scratch allocator**
from its caller and builds its transient buffers there, and every door computes
its digest off the caller's own slices first, so content is laid in the half
only on a miss. Interning a type or running a relation touches the global
heap nowhere — a bracket the suite asserts directly ([tests/heap.rs](tests/heap.rs)).

## Field lists and schemas

A [`Record`](record.rs) is an ordered, symbol-keyed field list — the shape behind
a struct schema's fields, a function type's parameters, and a constructor
application's arguments. Keys are `BinderSymbol`s, never text: a field name is a
fixed-width content digest carried alongside the binding class its own parse
established, so a lookup is a `u128` compare and no field name is ever copied or
re-classified. Identity is the key's `Symbol` bits alone, so a schema's class
rides past the intern boundary without widening what makes two field lists the
same.

A field list is one `Copy` fat pointer into the run region, with no index table:
at field-list sizes a linear symbol compare beats hashing. Two invariants define
it — **declaration order is preserved** for rendering and positional
construction but **equality ignores it** (the digest agrees by feeding the
fields symbol-sorted), and **names are unique** within a field list.

A [`SigSchema`](schema.rs) is the normalized carrier of a signature's shape.
Its **origin** says whether a `SIG` declared it or a module carries it — a
module's self-signature, a view's, the empty one — and is part of its identity,
since *fits* reads the two differently on its asking side. A declared
signature's **head parameters** are a table of its own, each name to the
`Parameter` its members read; a manifest member fixes a concrete type. A schema
with no parameter and no member is always the empty signature, so `SIG E = #[]`
and `Module` are one handle. Every channel is a slice in the run region stored in one canonical
order — named tables symbol-sorted with each name once, the keyworded channel and
the operator channel each in their own canonical order — so **a reader walks a
table in that order and never sorts one**, and a lookup by name is a binary
search. The two unnamed channels' order is fixed in exactly one place, the door a
schema enters the lattice through.

Projecting a declaration into a schema needs the declaring scope and lives with
the elaborator; the lattice takes a finished draft.

## Recursive groups: identity is the SCC, not the declaration

A [`RecursiveGroupWindow`](window.rs) is the declarator-local pre-seal state a
group of co-declared nominal types elaborates against. It is **held state, not
registry state** — several can be open at once, which a registry-hosted stack
could not express — and it lives in the frame region of the node that declares
the group, never the run region and never the heap. Nothing on a window is
digestible and nothing on it survives the seal.

Inside the window, a reference to a co-declared member is a `Sibling` handle: a
bare relative index, ordinary interned content, meaningful only against the
window that minted it.

A window is opened over a whole component: its members in announcement order,
each carrying the binder that owns it — a `UNION`'s variants — or none for a
standalone declaration, beside the indices each declaring binder owns. A binder
is not itself a member; it denotes the union of the members it owns. So a
`NEWTYPE` and a `UNION` declared in one component seal on one digest. The
standalone group and the one-binder group are that constructor's two special
cases, and the binder list is fixed when the window opens — only the member
list fills.

At the last fill the window seals, and **identity is not the declared group**: it
is each member's strongly-connected component under the sibling-reference
relation, presented canonically in name-symbol order. `seal_group` extracts the
reference edges, runs the bump tier's
[Tarjan walk](../../../bumpstorage/README.md#strongly-connected-components), and digests the condensation in topological order —
every component after the components it references, so a cross-component
reference folds the referent's already-finished handle as ordinary external
content while an intra-component one stays relative.

The consequences are the point:

- A standalone declaration is a singleton component whose presentation is
  byte-identical to the whole-declaration recipe, so no existing single-type
  digest moves.
- Adding an unreferenced member to a group perturbs nobody else's identity.
- A non-recursive member declared inside a group unifies with its standalone twin.

A relative schema builds its unions through the ordinary canonicalizing door
while it still holds `Sibling` handles, and that is exact: the order relates a
`Sibling` as an atom with the same profile as the sealed member it stands for, and
distinct indices name distinct members, so a union canonical in relative form
is canonical absolute.

A relative schema may also hold a **signature over siblings** — a `SIG` a
member names and that names a member back, which the elaborator reads relative
because a signature mints no identity. Every relation still treats a
signature as a leaf. The seal's two sibling walks — the one that collects
a schema's reference edges and the one that rewrites its siblings — enter
one, as a carrier's read-back does, and skip a node no sibling is reachable
from. Each enters through the one door that does (`TypeChain::signature_mapped`): it maps
each handle a signature holds — its parameters, manifest members, value slots
and keyworded members — or an application's applied signature and pins, and
re-interns the result through the signature's canonicalizing door, which
re-sorts its keyworded channel by the renamed handles. So a sibling inside a
signature is an edge of the component, is digested at its canonical position,
and is absolute after the seal, like one anywhere else. The sealed group
answers a relative type's absolute twin (`SealedGroup::absolute`), read
through the same rewrite: what a signature a member names is bound to once
the group seals, and the handle a declaration of the same members written
after the group reaches.

A member's schema names types over the member — its own cyclic edges, its
siblings' — while the member must reach its schema: the region's one cycle.
[`Component::tie`](component.rs) closes it. The seal lays each component once,
in the region, as its digest read it: every member's name, kind and schema, with
each reference into the component still a relative `Sibling` and each
cross-component one the referent's member handle. Every member node shares that
component, so the seal interns the members first, then rewrites each schema
absolute, re-interning each union through the same canonicalizing door, and
repoints the component at the absolute table. The rename `Sibling(i) ↦ member_i`
preserves every subsumption verdict, so the union is the one the relative schema
held. Every reader after the seal reads the absolute schema with one field read,
[`TypeChain::member_schema`](chain.rs). The table sits behind a cell that
erases its lifetime, so nodes stay covariant; its read is the crate's one
`unsafe`, sound because `tie` alone writes it, once, before the component is
returned. The lattice's own walks and
relations never read a member's schema; only koan does, through that read.
