# build

Where a program's text is decided: the load, the one pass it runs, what that
pass records for the run, and the [binding graph](../../design/binding-graph.md)
it writes as it goes. What a binding decides is a **`BoundInstance`** of that
graph, made by evaluating the questions the pass left in it, never by typing the
text again. The load makes every instance the program needs outside an `EVAL`,
and an `EVAL` makes its code's as it enters the code.

This module owns the load's store ([`LoadStore`](load.rs)), koan's names,
questions and calls as the graph holds them, and the instances made of them
([`lay`](lay.rs)). Its neighbours keep what they own:
[elaborate](../elaborate/README.md) the typing rules, one per expression shape,
each of which asks for the types it needs and returns a type;
[scope](../scope/README.md) the shapes and name resolution, and the facts'
vocabulary — a binding, the `Store` trait, the laid layer `BuildLayer`, a
composition's facts, the stored site question and the rigid answer, and the read
door `Facts`; [dispatch](../dispatch/README.md) selection, the evaluator reading
what the pass recorded, and koan's [fact domain](../dispatch/graph/README.md),
which holds what the load knows of a module's content;
[`bindgraph`](../../bindgraph/README.md) the graph itself, the order in which
names are typed, and where instances rest; [memory](../memory/README.md) program
storage, which holds the parse, the builtin table and what the load writes for
the written program; [program](../program/README.md) the load door, the
composition door and the frame's bind sites; the
[scheduler](../scheduler/README.md) the depot of compositions, its budget and
its eviction.

## Where facts are decided

- **The load** runs once, before the graph of cells stands, over the written
  program. It writes the shapes, its base layer — every unit record and every
  body's closing record — an index of every closed content tree it computes and
  the program's binding graph, all in program storage, and the **frozen
  load**'s types, laid in the owner's registry and read by everything after;
  the agent tier is laid beside it at the load's end. It then makes the graph's
  instances, frozen with the load. A refusal in the pass or in an instance
  refuses the load ([refusal](#refusal)).
- **A composition** is a depot slot holding the shape of code composed at
  run time, the facts that wait on nothing but its syntax and the binding
  graph written with them: a chain root in the one-chain sense of
  [quotes](../scope/README.md#quotes), built from the code alone over a copy
  of its syntax and keyed on the syntax digest
  ([`composed`](../program/compose.rs)). The drain finds it by digest at each
  `EVAL` of the code and each call of a callable born in it, rebuilding it on
  a miss.
- **An `EVAL`** evaluates its code's graph from the code's entry under the
  names it binds, following every call the code takes, before any of the code
  runs.

Each chain has one **base**: the load for a chain under the root, a
composition for one under it. Written code has one base, whose segments are
program-long; composed code adds one per distinct syntax, its segments
numbered per shape. Segments and sites compare within one base alone. No
depot slot rebuilds shapes: written code's shapes live in program storage,
composed code's in its composition. The raw parse stays in program storage.

**Lingo.** A **type fact** is a
[load-time type](../scope/README.md#load-time-types) or verdict. It is recorded
by the **unit** that fixes it, in that unit's record: in program storage for the
written program and in a composition's bump for composed code. A **depot slot**
holds a composition; a **run cell** is a cell of the graph of cells. An
unqualified "cell" or "node" is avoided.

## Type facts

A type fact is a static type as an interval, or a verdict, and the typing
rules are monotone: law 6 of the [lattice](../../lattice/src/types/laws.md)
makes every rule map both ends, so binding a name only narrows a fact. A fact is
asserted only where it holds at every content its names may have.

### The one pass

A [shape](../scope/README.md#units) is a function of the text, the builtin
table and the operator claims. Before any type is known it says how bodies nest
and in what order each body's **units** run — an **entry unit**, which binds
what the body holds before a statement runs, then one unit per statement or
component — and which binder each name reads and which candidates each
keyworded use has. Only the types are left to find.

One pass over the shapes finds them, and writes the binding graph as it goes.

- **A type is found when it is asked for.** A rule that needs an operand's
  type asks for it. One already known is handed back. Any other is elaborated
  there and then, and kept, so each expression's rule runs once.
- **A judgement is asked of the graph's builder.** Where one answer holds at
  every binding, the rule takes it and nothing is written. Where a binding may
  change it, the ask is kept for the question the rule is writing.
- **A question is left only where an ask is.** Where its answer decides a type,
  that type is a name of the graph, which later rules read like any other.
- **Nothing gathers what a question waits on.** Its reads are the names its asks
  and arms mention, and the builder takes them from there
  ([built as it is asked](../../bindgraph/README.md#built-as-it-is-asked)).

Under

```koan
EXPR #(SHOW n :Number) -> Str = #("number")
EXPR FOR ALL #[Item] #(SHOW x :Item) -> Str = #("other")
EXPR FOR ALL #{Elt: :(Number | Str)} #(DESCRIBE x :Elt) -> Str = #(SHOW x)
```

the use `SHOW x` asks for the type of `x`, then whether it fits each `SHOW`.
The second always does, so the use loads. The first may, depending on `Elt`, so
that ask is kept, as a question over `x`. Both
return `Str`, so the use is a `Str` whichever runs, and the check that the body
returns one holds at every binding and leaves nothing. The graph has one
question.

An **inline body** — an arm, a block, a `USING … SCOPE` body, a `MODULE` or
`GROUP` body — is typed inside the unit that runs it, whose unit record holds
its facts. A callable is a body of its own, and a quote's code is one too. Each
**owning body** — the program, a callable, a quote's code — ends in a
**closing record**: its return check, exits, class and recursion
flag, and for a quote's code its typing refusal. Written code's refusal stops
the pass; a quote's code that does not type keeps its refusal in its closing
record, and the `EVAL` running it reports it.

### Recursion

Finding types never runs in a circle within a body. Units are ordered by what
they read, and inside a component a fellow is read at its annotation, or as
unknown. Every callable declares its return and every `EVAL` its result, so
recursion through a call reads a declaration.

What a declared return leaves open, a call takes from the type of its callee's
body, so one body's type may be asked for while another's is being found. A
body asked for while its own type is being found is a **knot** of the graph. A
knot whose members only hand one type round has the type that enters it from
outside, once that type is bound. In any other, each member lies between what
its arms still possible declare, and within its own declared type
([instances](../../bindgraph/README.md#instances)). The answer does not depend
on which member was asked for first. A recursion whose calls compose a type
built over itself is refused ([refusal](#refusal)).

### The store

The pass writes what the run reads through one trait,
[`Store`](../scope/facts.rs): the unit record of a unit and the closing record
of a body, the derived names it meets and the wording of a refusal. It interns
through a chain its caller hands it. Every value a record keeps is laid where it
rests, through the store's `lay`, so nothing is relaid; transient work stays in
the pass's scratch. No record says what a fact waits on: that is the graph's.

[`LoadStore`](load.rs) is the load's, and a composition's. In tests it counts
each unit a pass types, by shape ([tests](tests.rs)), so a test can hold the
load to typing each unit once and no run to typing one again.

**One laid layer.** What the pass lays is one type wherever it rests,
`BuildLayer` ([load-time types](../scope/README.md#load-time-types)): its unit
records and closings, the held-fact index, the closed trees it computed, the
refusal it reached, and under a composition the terms its records name. The
load's **base layer** rests in program storage beside the shape and the graph,
freed with the program; a composition's rests in the composition's own storage.

**Facts in neither a question nor a closed type** are recorded too, each beside
its body or site: where a frame stores its types, as the
[class of its body](../../design/type-tiers.md#where-each-body-interns) says; a quote's own
refusal and its first overlap, which hold at every binding; which parts are held
in place; and what the pass settled that the run reads, such as the candidates
kept at a use.

### Stored questions

Every judgement over a name goes through a **door**
([`judge.rs`](../elaborate/judge.rs)). A door hands back a discrete answer — a
verdict, a bool, a kind, a stamp, the branch a rule takes — or a type written
over the names: the variable itself, a
[projection](../../lattice/src/types/vocabulary.md#the-node-vocabulary), or a
[derived name](#derived-names); never a type read off one of a name's bounds.
Each door answers by the **rigid answer** ([`rigid.rs`](../scope/rigid.rs)), one
rule per question kind: the closed door's answer where every type it judges
is closed, else an answer only where one holds for every content within the
names' bounds.

**Undecided is never recorded as "no".** A rule whose door gives no answer keeps
the ask, or takes the outcome that claims least and holds at every binding. That
covers facts that are not types, a pick or where a frame's types are stored
among them. Under

```koan
SIG Two FOR ALL #[Aa Bb] = #[
  (EXPR #(SHOW x :Aa) -> Str)
  (EXPR #(SHOW x :Bb) -> Str)
  (EXPR #(LAST x :Bb) -> Str)
]
```

whether the two `SHOW`s of `Two WITH {Aa = Elt, Bb = Number}` are one member
waits on `Elt`. So what a `USING … SCOPE` over it picks is a question, and no
pick is recorded by position until the question is answered.

A rule with a discrete door is laid whole as a **stored site question**
([`site.rs`](../scope/site.rs)): its **asks**, the questions it may ask, written
over names; a **decision function** from their answers to its outcome, a
`SiteAnswer` that holds no type; and one **payload** per outcome, what the
outcome writes, laid over names — a candidate's type and what its call passes,
an arm's, a refusal's template. Each rule has one **layout**, which places its
arms and its asks; each ask is laid beside what it is asked for (an arrival,
either half of an open end, a check, a rank) and the arm it refuses in, so no
decision function reads a question's shape to learn it. An ask whether a value
is opaque, where opacity alone refuses nothing, names instead the arm whose
words a later refusal takes: the same refusal, naming the read that made the
value opaque. The pass takes its outcome at a site from the decision function,
each ask answered rigidly, and an instance runs it with each ask answered under
its binding, so the load and an instance cannot drift. A refusal keeps the
types it was judged over the same way, and is worded by reading them, the
binding written in.

A stored kept set is a bit per candidate or arm, and a site answer holding one
is `Copy` and borrows nothing, so a use keeps at most sixty-four candidates and
a `MATCH` has at most sixty-four arms; past either, the load refuses in words
that name the limit ([selection](../dispatch/README.md#selection)).

### Names

Every type the text does not fix is a name of the graph, with a lower and an
upper [bound](../../design/binding-graph.md#every-name-has-two-bounds), each a
term over earlier names:

- **what a body's entry binds**: its `FOR ALL` group, its `:Type` parameters,
  what a parameter declared at a union or at a `FOR ALL` name carries, and the
  parts of a record or union parameter its body reads;
- **what a module binder holds**, as two names: the type its module carries and
  its content. A parameter declared at a signature carries an application of
  that signature with every head parameter pinned. One declared at a `FOR ALL`
  name is a module binder where the call binds the name to a module type;
- **what a statement binds**: a type name whose declaration the text does not
  close, a name a `USING … SCOPE` surfaces, a holder's value;
- **a quote's code's own**: its marks and `$` names, and the declared result of
  the `EVAL` running it. A quote's hole is no name: no frame binds it, since a
  `USING` fills new code it composes, whose fills are names that code's entry
  binds;
- **a [derived name](#derived-names)**, which binds where the last name its term
  mentions does, and **an answered name**, whose content an answer decides.

A site name is declared between the closed ends its readers' variable lies
between, and at `Never` and `Any` where no reader knows narrower ones; the
crate checks no content given a name declared so
([widest bounds](../../bindgraph/README.md#bounds)). A `FOR ALL` name whose
bound names an encloser's name is declared under that bound's term:
`FOR ALL #{Tee: Elt}` nested under `FOR ALL #[Elt]` is at most `Elt`'s name,
which a binding of `Elt` closes.

A module *fits* the signature it is passed at, but the order never looks at a
signature's members, so the module's type does not lie under that signature. So
the graph keeps a name declared at a signature under `Module`. A name declared
at any other type that a type minted at the run may fit, such as a record type
or a list of modules, it keeps under `Any`. A union is kept member by member.
The declared type still bounds what a reader sees of a name left open.

A name is told by its **lexical address**, the segment and the
coordinate the shape binds it at, never by its lattice node, which every body
numbering its chain alike shares. A mention of a fellow member of its own
component, itself included, in the component's own statements or in a block
or `MODULE` or `GROUP` body they run inline, is no read of a name: it reads the
fellow's annotation, the type its birth declares — at most `Module` for a
`MODULE` or `GROUP` body — or `[Never, Any]`, and so reads the same whatever
order the members are typed in. A callable body nested in a member reads the
fellow's own type.

### Derived names

A rule may need a type written over names that no lattice node
spells: a piece of a variable whose bound does not guarantee it; the result of
a read or a call whose case a binding decides; a meet, a solve's
meet over a name included; a nominal declared over a name; a solve a
run would not reproduce that no question decides; the type a module binder's
content carries; a type member read through a path. Such a type is a **derived
name**: a name of the graph whose content its **term** gives, the term being the
spelling or the closed rule it stands for, written over the names it mentions.
It is one name to the crate, answered once under a view however many sites read
it, and in the lattice a rigid variable of its own, named by its term's content.
Its two bounds are its term read at each end, so `[x]` over `x :Elt` is at most
`LIST OF Elt`, and a decided name lies above the meet of its arms' lower ends.
A check reads a derived name from above as a type still written over names
([`above`](../scope/derived.rs)): a value retyped to `Elt` is at most `Elt`, and
a decided name at most the union of the types on its answers. So a check that
holds at every binding is settled at load, and `[x]` satisfies `LIST OF Elt`.
A name whose two ends are one type is that type, and one whose closed ends cross
holds no type and is `Never`, as a call is under a binding where none of its
candidates runs. A variable's bound holds no opaque carrier, so a closed end
that would hold one is widened past it: the lower end to `Never`, the upper to
`Any`; the carrier stays in the term. Under

```koan
EXPR FOR ALL #{Elt: :(LIST OF Any)} #(AT xs :Elt) -> Str = #(PRINT (xs 0))
AT [5, 6]
```

the read's type is at most `Result` of `(ELEMENT OF Elt)`, so
`Elt := LIST OF Number` gives it `Number`.

A rule hands back the same type at load and under every binding: closed where
its operands are, else written over the names, or a derived name. A type that
depends on a question's answer is a **decided** name: the question,
beside one type per answer, each written over names, so a binding
gives it the type on the answer the closed door gives. A type no question
decides, a piece or a meet, is typed by the rule's closed function over its
operands. A solve that fails at load only on conditions
([its report](../../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind))
types each variable by a decided name on each condition's *fits* question. A
call that keeps several candidates under a binding is typed by one decided name
per candidate, joined, so it gives exactly the survivors' join, and above the
meet of their lower ends, each decided on whether its candidate runs.

A derived name is shown by its term's spelling, `(Elt & Number)` or
`(Boxed DECLARED OVER :{v :Elt})`, with each operand rendered as any type is,
so a message writes a part its operands share once
([rendering](../../lattice/src/types/README.md#writing-a-new-walk)). A binding
gives it what the rule gives its term with the binding written
in: a type where the binding closes the term, else the name of the term it
leaves.

**A path's class is a name.** Two paths read alike off identical content trees
share one ([paths](../dispatch/README.md#paths)). Its term reads the member off
the module its root names, or the part of the record or newtype its root holds,
and its bounds are the member's as the root's declared type says them. The term
mentions the names a pin written on that module is over, too: they decide only
whether the path has a type. Every path of the class is one type in a run, whichever root it is read off, so the
class is answered off any root a binding binds. A question that already reads
one of those binders reads the class by a name whose term reads it too, and no
question waits on a binder for the class alone.

**A content tree's parts are names.** What the load knows of a module is
[a tree](../../design/modules.md#the-load-and-the-run) whose parts the graph
names, each answered by the crate's evaluation. A callee's summary is its body's
last statement read so, and its parts are answered under the view a call
passes. A member of a body that captures is answered under what its captures
hold, so no capture is written into a tree. The load reads a tree with names
open and an instance reads it with them bound, by one function
([tree application](../dispatch/graph/README.md#the-domain)).

A `MODULE` binder is typed by one name: its signature where every member is
exact, and the type its module carries where one is not
([static types](../dispatch/README.md#static-types)). A type member read through a
parameter declared at an encloser's `FOR ALL` name, or a head's
[piece variable](../elaborate/README.md#a-head-reading-its-parameters)
read in its body, is the derived name of the rule `PathThrough`, whose operands
are the root's declared type and **through**: the name's bound where the bound
names the label a head parameter, and otherwise the empty signature. A binding
applies it through [`path_binding`](../elaborate/paths.rs), as a
[path](../elaborate/README.md#what-a-type-expression-is) through such a root
is read. It is displayed `(MEMBER Carrier OF Outer)`.

In the lattice a derived name is a rigid variable beside the lexical and
path variables, which every relation treats as a lexical one. The lattice
holds its term's digest, never its term.

## What a frame binds

- **At each bind site**, what its slots give the names bound there: the solved
  types its call passes, the types its arguments carry where a name asks, a
  statement's value as it lands.
- **The names a frame binds are those its questions and its closed types
  mention.** A type a frame must close — a retype's target, a quantified
  function's instance — is recorded in the graph with the body and unit that
  read it, and is no question. The site is where the type is read, since a
  closure closes its own types after the body around it is gone.
- **A captured module** is bound at a body's entry where the binder it comes
  from is bound by a frame, as the graph says, never by testing the value the
  capture holds, and each part of it the graph names is bound with it.
- **A body composes the types its solves name.** A callable's, a `MODULE`
  body's or a quote's code's captures hold each variable a contribution or a
  solution inside it names, marked as the solve is laid and known as the body
  closes ([layout](../scope/README.md#load-time-types)). No other mention
  counts, since a `MODULE`'s `OVER` is checked against them.
- **Code finishes building before it runs.** A body's call never precedes
  the binding of a variable it captures: the shape orders each unit after
  every unit that binds a slot it reads, a deferred mention waits on its
  binder, and a component with an eager mention of its own member is refused.
  So a frame never waits on a binding its own continuation would make.

## The binding graph's text

What koan describes to [the crate](../../bindgraph/README.md) as the pass runs,
beside the facts the graph needs kept (`GraphFacts`). A composition
does the same over its own code when it is composed.

- **Bodies** are the bodies that own units: the program, each callable and
  each quote's code, nested as their shapes are. A body's statements are its
  units in order, then one for its closing record. Before a unit's statement
  come those the run binds first: one for each part the unit holds in place,
  inner first then left to right, then the inline bodies the unit runs. An
  inline body — a block, a `MODULE` body — is laid in its encloser as an
  owning body is: a statement for its entry, then one per unit, each after
  the parts it holds. So no statement binds two units' names.
- **Site names** are the [names](#names) a body's entry and statements bind,
  each with its two bounds, beside the two names of each part a site of the
  text reads, bound where the value is: a part of a record or a newtype, or a
  member of a module whose type leaves the member's signature open. A module
  binder's content name is read only where a class or a question reads the
  binder's identity, under a view or another tree over the binder.
- **Answered names** are the decided names, one per segment reading each, with
  an `AnswersName` edge on each arm of its deciding question giving that arm's
  type, and the derived names and path classes, each typed on a site by its
  term. Those only a frame reads, closing a type of a record, are laid too, and
  no instance is filed under them.
- **Questions** are the stored site questions some binding may decide
  otherwise.
- **Calls.** Each candidate of a use's selection question passes its callee
  what its mapping says, on the candidate's arm; a call the text
  selects passes it at the call's site. A module parameter's carried and
  content names are mapped by two terms over the content tree the call
  passes
  ([edges](../../design/binding-graph.md#edges)), and the parts of a record, a
  union or a module parameter by one term each.
- **Holders** ([`held`](lay/held.rs)). A value whose type the text does not
  fix — an `EVAL`'s result, a call whose result an answer decides, a value
  followed no further
  ([which binders are names](../../design/binding-graph.md#which-bind-site-owns-a-question)) —
  lands at a **holder**: a bind site of its own, which owns the questions reading
  it, under a `LET` or held in place where it is written inline. Where
  the answer that selects the call's callee gives the holder its type, one
  decided name per candidate, that name is the holder's **arrival**, which an
  **onward call** on the holder's statement gives it, so the instance that
  follows the call makes the holder's too.
- **What a call leaves out** ([`calls`](lay/calls.rs)). Calls are gathered as
  they are met and laid last, once everything that gives a name its type is
  known. Where the calls of a recursion would give a name a type built over
  itself, an entry a frame can bind for itself is not laid: first a holder's
  arrival, which leaves the holder at its declared ends; then what a call passes
  over a path; then what it passes for a module, the module's type or its
  content, which leaves the name to its callee's entry. Each step runs only
  while something still grows. Once nothing does, a name the same call passes
  bare within that recursion is left out beside the entry, so the two are never
  bound apart. What still grows is laid, and [refused](#refusal).
- A body's entry is **open to callers** outside the text where its name
  escapes, where it is a quote's code, and where an `EVAL` offers it to the
  code it runs. A quote's code is **staged**: what it asks is owned no
  earlier than its entry, where an `EVAL` runs it. Composed code's own body is
  open to callers inside a root that binds nothing.

The answer function is the stored question's own decision function, each ask
a binding may change asked through the crate's doors and every other answered
as the pass answered it. An answer that leaves a selection or a `MATCH` to the
run leaves possible only the candidates or arms it kept, and any other arm,
such as a refusal's, so a decided name lies between those arms alone
(`may_take`). A **layout** places each node's handle in its body's
slab, the words a frame of the body holds.

## Instances at run

The load makes the program's instances, outside its quotes' code, from the root
and from every body and holder whose content the text cannot list, one for each
combination of answers the bounds allow
([instances](../../design/binding-graph.md#instances)). They are frozen with the
load, and no run cell makes one.

A frame holds one slab of handles, one per node owning a question in its body,
at the width the load fixed. A call whose instance the load knows hands its
callee's frame the handle. Where a value decides — a member of a union, an
element read out of a list, a module an `EVAL` gives — the frame tests the
value as it reaches the bind site ([`instanced`](../program/body.rs)) and
writes the handle laid for what it finds. Its readers read a discrete answer
through the handle, and close a type of a base record by writing the frame's
binding in, each derived name and path it is written over read through the
crate under what the frame's slots bind; what a binding closes a type to over
content that lasts as long as the load rests in the agent tier, so a loop
closes it once. A closure carries the handle words of each frame around it as
they stood at its birth, so a frame answers a question an encloser's node owns
through those words.

An `EVAL` makes its code's instances as it enters the code, each found by its
view or made by the evaluation the load runs. They are kept beside the base's
graph (`Instances`), in a bump lent it, within a budget: the agent's for
a written quote's code, and the depot slot's for a composition, dropped with it.
A step borrows them through its door for one call at a time (`BaseInstances`).

## Refusal

A program is refused where it loads, and only an `EVAL`'s code later, where the
`EVAL` enters it.

- **By the load:** a type that does not elaborate, a shape error, an
  overlap in written code, a check that does not hold at every binding and a use
  its candidates do not cover refuse before anything runs. A written
  quote's code is elaborated eagerly and its refusal, or its overlap,
  recorded, then reported where an `EVAL` runs it, save where the load traces an
  `EVAL` with no `EXCEPT` to it, which refuses the load, its declared result
  among what is refused
  ([the return check](../dispatch/README.md#static-types)). Finishing the
  graph refuses a recursion whose calls compose into a type built over itself,
  one in a quote's code no `EVAL` runs included, naming the name it grows and a
  written call on the recursion that passes it, and asking for a declared
  recursive type. An instance the load makes
  that answers a question with a refusal refuses the load: the refusal is worded
  under that instance's binding, then names the call that entered it on a line
  of its own, `in <call text> at <location>`, as a faulting call's frame line
  names its call. An instance answers for the whole of its body, so a call no
  candidate admits is refused in a `MATCH` arm the program never takes. An `EVAL`'s declared result is located at the `EVAL` and takes
  no such line.
- **By an `EVAL`:** a composition checks its syntax when it arrives, keeping its
  refusal so every frame born under it faults alike; and the entry refuses what
  the load would refuse of the same code, before any of it runs.
- **Which refusal.** Of the pass's, the one written first; within an instance,
  the same (`GraphFacts::refusal_order`); across the instances the load
  makes, an instance's own before its callees', and among callees the one
  whose call is written first.
- A refused written program's step stops at the refusal, which is rendered
  while its names and types still stand.

## Lifetimes

| holder | lives from | to | holds |
|---|---|---|---|
| program storage | the load | the program's end | the shapes, the base layer, the closed-tree index and the program's binding graph with its instances; the frozen load beside it holds the root tier |
| the agent's instances | the load | the program's end | the instances `EVAL`s make of written quotes' code, their answers within a budget, and the types a binding closed over lasting content |
| composition | the first `EVAL` or call missing on its syntax | its eviction, once no frame holds it | a copy of the code's syntax, its shapes, facts, terms, graph and instances |
| run root | the load | the program's end | top-level bindings |
| run cell | its birth | its disposal | its frame's slots and slab of handles, values, region branch, scratch |

## Properties

Each is a law in the dispatch suite's property tests, generated over programs
and bindings; a fresh load of the program with the binding declared is the
oracle.

- **The pass takes the stored question's decision.** Each ask's answer
  at the load is its question's rigid answer
  ([stored](../dispatch/tests/stored.rs)), and what the pass takes at the
  site, its route included, is the decision function's answer over them, by
  construction.
- **A stored question decides as a fresh load.** Under a binding, a stored
  question decides as the fresh load with the binding declared does at its
  site, and its taken arm's payload, applied, is what that load fixes there.
- **The rigid answer is every binding's.** A rigid answer holds under every
  binding within the names' bounds ([graph](../dispatch/graph/tests.rs)).
- **One owner.** Each question is owned at the latest bind site among the
  names its reads depend on, and inside a quote's code no earlier than the
  code's entry ([owners](../dispatch/tests/owners.rs)).
- **An instance answers as the stored question.** Each instance the load
  makes, from the root and through every call and onward call it follows
  ([made](../dispatch/tests/made.rs)), and each a frame takes at a bind site
  under a binding the law stages ([framed](../dispatch/tests/framed.rs)),
  answers every question its node owns as the stored question decides under
  the names the instance binds. The drawn programs include a view a binder
  holds at an application written over a `FOR ALL` name, and a module a call
  passes on through an alias, a capture, a retype, a member read and a name a
  `USING … SCOPE` surfaces.
- **A run's instance answers as the stored question.** Running a generated
  program that calls `SUBJECT` with values, each instance the run's frames
  take at `SUBJECT`'s bind sites answers every question it owns as the stored
  question decides under the type names the frame bound off its own slots,
  captures and held slots. The draws include a call passing a module where
  a `FOR ALL` name is declared, so the run binds that name to a signature
  type. A program the load refuses runs no frame; the stored laws hold its
  refusal.
- **A module handed down reads as itself.** A module a call passes bare, in a
  record, in a newtype or as a view, through however many functions hand it
  on, is read as itself, a view's hidden type kept hidden, and each reduction
  the domain makes gives what working every name out where it is met gives
  ([framed](../dispatch/tests/framed.rs)).
- **Monotone.** Binding more of a program's names, one at a time in any
  order, only narrows each ask of a stored question: an answer reached with a
  name open holds for every binding of it, with one carve-out: once a name is
  bound to a type no value carries, a verdict on an ask that reads that name
  may go from *always* to *never*, since no call over such a value ever runs.
- **Confluent.** Making a body's instances along a widening chain of
  bindings, its names in any order, reads at every step of the chain as a
  fresh store making them under that step's binding at once: nothing a store
  filed before a step changes the step's answers.
- **Asking in any order gives one graph.** The pass started at any body, or
  asked first for any name, writes the same graph and the same records, over
  the tutorial's programs, the example programs and generated ones.
- **No run makes an instance.** Outside an `EVAL`, no frame makes an instance,
  admits a candidate or ranks one, and no program faults for a type once it has
  started.
- **No unit is typed after the load.** The load types each unit it reaches
  once, and a run types none of the program's: only a composition's own load
  types units, of its own shapes ([graphs](../dispatch/tests/graphs.rs)).
- **Levels are the text's, and path names their content's.** No unit
  record changes a level the shape numbers: a spelled path keeps the level
  the shape numbers it at, and a derived name, a class and a path no type
  spells are named by their content, so every pass names them alike. Two
  builds of one text agree on every text fact.
- **A derived name holds its binding's type.** Its term, applied to a binding,
  gives a type within its ends: the type a load with that binding declared
  gives its site, or the name of the term the binding leaves open.
- **Order does not matter.** Reordering independent declarations, or
  independent statements of a callable's body, changes no fact but where each
  statement sits, and no question but its site. A run of the program prints
  alike in either order.
- **Termination.** The load's facts range over the types of bounded depth
  over the root's types, a finite set: join, meet and the solve never deepen
  a type, and each expression's rule runs once, a name asked for while its own
  type is being found closing as a knot. A path into a value enters a recursive
  type once, so a value has finitely many parts. Every `NameQuestion` has
  finitely many answers, so a node has finitely many instances whatever the
  run binds; a recursion that would make them without limit is refused. The
  depot's budget bounds the bytes of the compositions no frame holds.

## In the literature

The pass is demand-driven attribute evaluation (Jourdan, *An optimal-time
algorithm for evaluating absolutely noncircular attribute grammars*, 1984): an
attribute is computed when it is asked for and kept, so no order of visits is
fixed ahead. What a question leaves in the graph is a constraint the pass could
not discharge (Pottier and Rémy, *The essence of ML type inference*, 2005), and
the order the crate takes components in is Tarjan's (*Depth-first search and
linear graph algorithms*, 1972). The interval reading of a static type and the
sources behind it are in
[gradual typing](../../design/gradual-typing.md#in-the-literature).

## The import rule

Outside doc comments and `#[cfg(test)]`, `build` names `memory`, `scope`,
`type_lattice` and `values`, and `source::SourceRef` for where a call is
written, beside the `bindgraph` crate, and nothing else in the crate
([`tests::boundary`](tests/boundary.rs)). `program` names `build`: its load
runs the pass into a [`LoadStore`](load.rs) and finishes the binding graph, and
a composition does the same. Nothing in `scope`, `elaborate` or `dispatch` names
`build`: a typing rule asks and records through `scope`'s traits, and the
scheduler hands a step its door and no more.

## Open work

- [What the agent tier keeps](../../roadmap/one-build/agent-tier-keeps.md)
  — where a type a frame closes stays warm across hops, and a carried name a
  frame closes answered by the crate.
- [Elaboration builds the graph](../../roadmap/one-build/elaborate-into-the-graph.md)
  — the text typed and the graph built in one pass, and a call's result bounded
  by the order alone.
- [Every instance is made at load](../../roadmap/one-build/instances-at-load.md)
  — a start from every entry.
- [A module is followed through a value, to a bound](../../roadmap/module-tracing/followed-to-a-bound.md)
  — a module read out of a list literal, a `MATCH` or a record.
