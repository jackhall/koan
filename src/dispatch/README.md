# Dispatch

The [`Language`](../program/README.md#the-program-record) koan's programs run
under: the builtin table a program loads over, the step every evaluation runs,
and the checks a loaded shape must pass, which type it statically as they go. [`Koan`](../dispatch.rs) is the one
implementation; the [program](../program/README.md) layer below it knows
nothing of what a node means, and the [binary](../main.rs) loads every program
under it.

What a keyworded use may select is fixed where its shape is built
([keyworded uses](../scope/README.md#keyworded-uses)); how two candidates rank
is a relation of the type lattice
([priority classes](../../lattice/src/types/solving.md#priority-classes)). Dispatch is
what lies between the two: where the program loads it admits and ranks a use's
candidates by the arguments' static types, and as the program runs it evaluates
the call's slots and runs the one that won.

## What dispatch runs

Literals, names, containers, record access, construction, reads of a list, a
dict, a string or code, functions, keyword dispatch, the builtin library,
quotes, splices composed where a quote is born, `EVAL`, `USING` and `BUILD`
over code — the last two, over composed code, in a one-step frame under its
composition, where its shape lies — modules —
a `MODULE` or `GROUP` binder, `:!` and `:|`, a member read and
`USING … SCOPE` — `MATCH`, and faults, which stop the program, save the
refusal an `EVAL … EXCEPT` hands its block ([catching](#catching)). A node
dispatch has no reading for is refused.

## What a node is

The [evaluator](evaluate.rs) reads a node off the shape that holds it — the
statements the shape owns, [rewritten](../scope/README.md#the-four-rewrites),
never the parse — as one of:

- a **leaf**: a literal, lowered, its strings sharing the program's text where
  the code is as the program wrote it and copied into the region in composed
  code; a name, read through its mention's
  coordinate — at an [instance site](#static-types) the load recorded, made
  into the instance through the knot's
  [instance door](../knot/README.md#an-instance); a quote, born through the [quote door](../knot/README.md#a-quote);
  a type expression, the type value of its
  [load-time type](../scope/README.md#load-time-types) — as it is when closed,
  its variables substituted with what their coordinates read when rigid; a
  list, dict or record
  literal, lowered whole when every part is a literal and otherwise built from
  its parts' values — a list or dict literal the load types exactly built at
  that type, so the run fills nothing the load filled, and a list literal with
  a spread item, `..xs`, built as a [view](../values/README.md#views)
  concatenating each spread list and the runs of items between them; a
  [template](../parse/README.md#templates), lowered when it has no brace and
  otherwise built from its braces' values: its text with each rendered brace's
  value spliced in as `PRINT` renders it, a string [view](../values/README.md#views)
  over its pieces and those texts, or, where a brace keeps its value, the record
  value of the n + 1 strings around the kept values and those values;
- a **block** a pairwise operator run hoisted an operand into, run on the
  cell's [evaluation stack](../program/README.md#the-evaluation-stack), whose
  value is its last statement's — which is how the
  shared operand evaluates once;
- a `FN`, born through the [lambda door](../knot/README.md#a-lambda), so a
  callable no binder names is born where it is evaluated, with the captures it
  reads there — a `FN FOR ALL` the load instantiated born as its instance, and
  one whose body is [untraced code](../scope/README.md#building-code) born over
  the value its body part evaluates to, gathered first;
- an **ascription** `<value> :! <Type>` or `<module> :| <Sig>`, its operator read
  with the node, so the load reads it as the run does: the operand, evaluated and
  [retyped](../values/README.md#the-type-memo-and-satisfies) to the type its type
  part denotes — read as a type expression leaf's is — which the load
  [checked](#static-types) the operand against, so what
  follows dispatches on the ascribed type: after
  `LET Loose = :((LIST OF Any) | Null)`, `[1] :! Loose` carries `LIST OF Any`,
  and a module ascribed a signature type is re-stamped at the application it
  fits. An operand under `:|` goes through the
  [view door](../knot/module/README.md#the-view-door) instead, as the load
  reads it too, which builds the view. The load refuses `:|` over a value that
  is no module, a type naming no one application of a signature, a module that
  does not fit it, and a member that cannot take the view's type;
- an **`EVAL`** `<code> -> <Type>`: the operand, evaluated, run as code
  ([below](#running-code)) in a frame owing the type its type part denotes —
  read as an ascription's is — as a called frame owes its return. An operand
  that may be no code refuses the load. Written
  `EVAL <code> -> <Type> EXCEPT #(<block>)`,
  it runs the block in its place where the frame's entry refuses the code,
  entered on the refusal's `Fault` value ([catching](#catching));
- a **`USING <module> SCOPE <body>`**: the operand, evaluated, and the body run
  as a block [entered on the module](../knot/module/README.md#entering-a-using--scope-block),
  each surfaced name bound to the member it names and each surfaced key to the
  list of the functions the module offers there; its value is the body's last
  statement's;
- a **`MATCH`**, `MATCH <scrutinee> WITH <arms>` or
  `MATCH <scrutinee> UNDER <union> WITH <arms>`: the scrutinee, evaluated,
  selecting one arm, which runs as a block entered on its `it`
  ([matching](#matching)); its value is the arm's;
- a **bucket declaration**, whose value is `null`;
- a **keyworded call**: a node the shape holds a candidate list for;
- an **application** `(head argument)`: a construction when the head is a type —
  a newtype, a family or a union variant, through `Tagged::construct`, the one
  construction rule — a **read** when the head is a list, a dict, a string or code
  ([lookup.rs](lookup.rs)), and otherwise a call by name of the head over the
  argument record. A read answers the builtin `Result`: a list or a string
  applied to a `Number` reads the element or code point at that zero-based
  index, and applied to a slice record — one naming `from` or `to`, whatever
  else it names — slices it as a [view](../values/README.md#views); a dict
  applied to a key looks it up. `Result.Error` holds the index, the first bound
  or the key that failed. A slice is half-open, and runs backward where `to`
  lies below `from` or is -1, -1 ≤ `to` ≤ `from` ≤ len - 1, and forward
  otherwise, 0 ≤ `from` ≤ `to` ≤ len; an open end defaults `from` to 0 and
  `to` to the length. Its bounds are checked each an integer, `from` first,
  then the direction read off both, then `from`'s range, then `to`'s, and
  `Error` holds the first that fails. Code reads as a list of its root's parts
  ([splicing](../scope/README.md#splicing)): an index reads one part as code, a
  group part as the node it wraps, and a slice the node of exactly those parts,
  each an unbuilt code view. A slice record naming `path`, a list of indices,
  reads code at each index in turn, outermost first, and slices what it
  reaches, so a `Fault`'s `span` reads the code it locates
  ([catching](#catching)); `Error` holds a `path` index the code lacks.

A part a node needs is read in place when it is a literal, a name or a quote,
and otherwise asked for: evaluated above the node on the cell's
[evaluation stack](../program/README.md#the-evaluation-stack), in the same
step, one part at a time in source order, and kept where a child asked with
its `Use` would have delivered it. The evaluator never ends a step: it answers
each turn with what the node needs next, and parks the cell only for a frame
it spawns — a call's, an `EVAL`'s, or a `USING` or `BUILD` over composed code.
**A fault is passed through**: an evaluation that receives one from a part
finishes with it, unchanged, before doing anything else, and the parts after
that one are never asked for.

**A value is held beside where it rests.** Each operand is a
[`Held`](../scheduler/README.md#kept-and-held-values): the value, and the kept
part it is where it has one — a name its frame
[keeps](../program/README.md#frames-contracts-and-tails) a carrier of, a
capture of the frame's callee as that part of its kept callee, a child's
pinned result, and a builtin `ATTR` field or module member read or a
projection over any of them, the field's label or the member's slot appended
to the path. A value finished with a kept part crosses on from its true home,
so an evaluation that hands back a parameter, a top-level name, or a member
of either, places nothing new. A keyworded call's selection reports where it
read its callee, so the callee is held as any name read is, and every call
hands its callee and arguments on through their kept parts. **A construction is built
in its home**: a list, dict or record literal, a type's application and a
read, is built in the evaluation's home over its parts, which it asks for forwarded —
kept in a caching body — so it is never built in the evaluation only to be
crossed whole, and the contract is applied there too. A caching body's
construction that stays inside the body is built on the body's chain instead.

## The builtin table

[`builtins::table`](builtins.rs) binds no value name. Its type names are the
lattice's builtin types, `Error` and `Result`, which every read answers. Its **overloads** are function values —
each a [builtin node](../knot/README.md#a-builtin-overload) over the expression
shape it is registered at, whose `id` names its native — grouped by bucket key,
so every keyworded use at a key lists them first among its candidates. Every
overload ranks its slots in written order. `Error`, `Result` and every
overload's shape type are the [builtin image](../builtin_image.rs)'s, read from
the constants it names, so laying the table interns no type.

- `PRINT` over `Any` renders its operand, hands the text to the program's
  `print` sink, and returns the string it printed. It holds an
  [opaque](#erasing-types) operand, and shows what that operand holds.
- `+ - * /` over `Number`, in IEEE arithmetic, and `< <= > >=` over `Number`,
  returning `Bool`.
- `AND` over `Bool` and `NOT` over `Bool`. There is no builtin `OR` and no unary
  minus.
- `==` over `Any`, structural; operands that cannot be compared refuse the
  load. It admits `Any` as `PRINT` does, but a comparison reads
  its operands, so an opaque operand refuses the load. `!=` has no bucket: the
  shape rewrites `a != b` to `NOT (a == b)`.
- `|` and `&` over types, the infix pair and the unary list form an operator run
  of them is rewritten to, each returning a type value.
- `LENGTH` over a list, a dict, a string or code, returning a `Number`: a
  list's or a dict's count, its memo, a string's code points, or the parts of
  code's root.
- `BUILD` over code, which lays an unbuilt [code view](../knot/README.md#a-code-view)
  flat and answers it at the exact type its composition's shape gives it, and
  answers code already built unchanged ([building code](../scope/README.md#building-code)).
  Its rule answers `[Never, upper]` of its operand's interval, since built code
  lies under the code it was built from.
- `JOIN` over a list, returning a `Str`: its elements, each rendered as `PRINT`
  renders it, spliced into one string [view](../values/README.md#views), and
  `JOIN … BY` over a list and a `Str`, the separator spliced between them. A
  list built over an opaque value holds it, so `JOIN` holds it as `PRINT` does.
- The overloads of the [builtin expression shapes](../parse/README.md#the-builtin-shape-table-one-typed-entry-every-fact)
  whose slots dispatch evaluates, typed as their entries type them: `ATTR` over a
  record value or a tagged value over one, reading through every tagged layer at
  the representation its identity names to the field, which it hands back at the
  type the record value's type names it at; over a type, giving the type its
  record type declares the field with, so
  `Point.y` is `Str` and `v :Point.y` is a slot; over a union type labelled by a
  type name, giving the variant; and over a module, the member at its
  [layout](../knot/module/README.md#layout-order) index, a quantified member
  made into the instance the load solved at the read — a member the module
  lacks refuses the load, and so does a quantified one read where nothing gives
  a type to instantiate it at. `FROM` restamps a record value
  at the projection of its carried type onto the fields it names, each once,
  sharing the record value's runs; a name that type does not name refuses the
  load, as it does under `ATTR`. `USING` fills a code's holes through the
  [`USING` door](../knot/README.md#a-quote), and answers composed code whose
  filled holes are filled marks.

**Each native has a [type rule](rules.rs).** From its arguments' static types,
read at both ends, and each name operand as written, the rule gives the type
each argument needs and the call's return interval. The load types every call
of a builtin through its rule and judges the candidate against the needed
types. The run reads no rule and retypes no native's value: a native reads its
operands through [the door](../values/README.md#the-type-memo-and-satisfies),
so what `ATTR` and `FROM` return already carries the type their rules give over
the carried types, and the evaluator checks the carried type against the static
one in debug builds. A native
with no rule of its own takes its declared slots and a return at most its
declared one. `FROM`'s rule is the [projection](#static-types) of its record
value's static type, and `ATTR`'s over a record value the named field's type
there. A property law pins every rule: over argument intervals within others, its return
lies within theirs; handed no names, its return lies around its return over
any; and over its declared slots, its
return lies under its declared return. A return whose upper end is `Never` lies
within every interval, and a rule over an argument whose lower end lies outside
its need returns `Never`. "Outside" is the judge's own lower-end test, the
lattice's `lower_end_outside`, and the rule names what the argument lacks from
the names it narrowed the need by: the first field, in the order written, a
record type lacks, or the member a module read names.

**A shadowable builtin is derived, not listed.** A builtin whose operands are
all `Any` — `==` and `PRINT` — admits every argument, so any user overload
narrower than `Any` beats it at the first class, and is selected in its place for
its type. Every other builtin wins what it ties with, and the
[overlap check](#the-overlap-check) keeps a user overload from tying with it.

## Selection

Which candidate a use runs is decided where the program loads, and for an
`EVAL`'s code at its entry: by the text, or by an
[instance](../../design/binding-graph.md#instances) where a binding changes the
answer. No frame admits or ranks a candidate. A call evaluates its slots — an `ATTR` label written bare is read as the
name it is, not evaluated — and hands them to that candidate. To decide,
[`select`](select.rs):

1. **admits** each candidate whose registered shape — a builtin's own type, or
   the shape a registration's function carries — admits the arguments' types
   class by class, solving a quantified candidate's group as it goes, each
   slot that solves reading its argument's [contribution](#static-types)
   where the load recorded one; a spread
   candidate, a list a `USING` or an `EVAL` supplied, contributes each function
   in it;
2. **ranks** the admitting candidates by elimination class by class: off the
   elimination table the load recorded for a list of closed candidates, which
   keeps each pair's answer at each class, or, for a list the load left open —
   a rigid or a spread candidate — off a table its instance builds from the
   lattice's per-class verdicts, which the registry records the first time a
   pair meets, so dispatch compares no slot types of its own;
3. runs a **lone survivor**; where several survive, a **builtin** among them
   wins, and otherwise the call is an **ambiguity** error, whichever scopes the
   survivors were declared in — no scope shadows another's overload. No
   admitting candidate is a **no-overload** error naming the arguments' types.
   That tie rule is one function, [`winner`](select.rs), which the load's
   selection ends in too. An `EVAL`'s refusals and the load's ambiguity are worded
   by one formatter, [`selection_refused`](../scope/shape.rs); the load words a
   no-overload refusal candidate by candidate ([verdicts](#static-types)).

A typed argument a candidate does not admit is a non-match that falls through to
the others, never a bind-time error. The candidate list is fixed per site.

**Static selection** gives each candidate a verdict where the shape is built, by
the arguments' [static types](#static-types): *never*, *always* or *maybe*. A
*never* candidate can never admit what the call passes, and is dropped; a use
left with none refuses the load, as a statically typed language refuses it. So
does a use with no *always* candidate: one candidate must take everything the
arguments' static types allow, a union whole. Under a `SHOW` at `Number` and one
at `Str`, `EXPR #(DESCRIBE v :(Number | Str)) -> Str = #(SHOW v)` is refused,
and a `MATCH` over `v` that calls `SHOW it` in an arm for each member loads. A
candidate that takes only some members of a union is dropped beside one that
takes them all, so the type a value carries never selects. A *maybe* candidate an
*always* one strictly outranks at the first class, both closed, is dropped too:
whenever it admits, elimination drops it at that class (the selection's
decision, [`site.rs`](../scope/site.rs), asks the lattice's `outranks`, the
strict win `select_by_class` eliminates by). A use left with no *maybe*
candidate is ranked there when it holds one candidate or every one is closed.
Its winner is selected, and the call runs it without admitting or ranking
([`chosen`](select.rs)), a quantified candidate reading the **points** the load
solved its group to — closed, or written over names — rather than
solving again. A use none of whose candidates ranks first refuses the load as an
ambiguity. A use keeps at most sixty-four candidates, and its selection asks at
most 65,535 questions, since its
[stored question](../build/README.md#stored-questions) keeps a bit per kept
candidate: past either, the use refuses the load in words that name the limit.
A call whose candidate a binding selects is typed by a decided name per
candidate, and each name holds the selection: the types its candidates rank by,
a pair's question built as it is read. A binding decides the selection once,
for every candidate, and each of those names reads that decision; a `MATCH`'s
arms are decided the same way. The binding takes each *always* candidate as
admitted, its points read as a selected one's are, asks of each *maybe* one,
ranks as above, and chooses what selection over the full list would: a law
holds every subset of a recorded table to the lattice's own elimination.
Several rigid candidates are ranked under each binding: a relation between
shapes over a lexical variable holds at every run, but its absence need not —
`INNER y :Elt` strictly outranks `INNER y :Number` over a rigid `Elt` bounded by
`Number`, and ties with it where `Elt` is `Number`.

**A keyworded call binds by the registration.** The argument record binds each
slot to the parameter the registration names for it — or packs every slot into
`operands` for a unary operator — and carries each type parameter the use's
answer solved, by name, as a type value, which the frame binds. A builtin's
native runs in the evaluation's own step. A call by name
binds each parameter to the field of its argument record the parameter names,
by name — `null` for a field a fill gave the argument record, which it does
not store — whatever fields the argument record's type hides, and carries each
type parameter as a keyworded call does. Its [check](#static-types) admits the
arguments and solves the callee's group against them jointly, so naming the
callee may admit what a keyworded call of the same function refuses. Either
way the [frame](../program/README.md#the-body-runner) admits nothing and solves
nothing. A function a view carries behind a
[barrier](../knot/module/README.md#members-are-born-coerced) registers at the
shape the barrier shows its caller and binds its slots under the names the
function behind it registers; the [frame](../program/README.md#the-body-runner)
crosses the barrier and calls that function by name.

## Static types

The value half of [the load's one pass](../build/README.md#the-one-pass) types
every unit of the program's shape and every shape nested in it, a quote's code
included. It gives every value expression and value binder a **static type**: an
[interval](../../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind)
within which every type the run carries there lies — its upper end `Any` where
the load cannot bound it from above, its lower end `Never` where it cannot bound
it from below — save where it holds an [opaque](#erasing-types) value at its
erased type, the type the program holds that value at. A static type is
**exact** where its ends meet: the run carries that very type, each lexical
variable in it bound as the run binds it, save where it holds an opaque value.
The load reads each node through the evaluator's own reading of
it, so the load types a node as it evaluates, and it builds on what
[its type half](../elaborate/README.md#the-type-channel-at-load)
fixed:

- a literal, a quote, a `FN` and a type expression the load knows are exact, at
  their own type, their code type, their function type, and the type of the type
  value they denote; a record literal has the ends its parts' ends build, and a
  construction the ends its payload's build. A list, dict or record literal
  built over an opaque value is exactly its type with the erased type in that
  value's place, so `[box.p]` over `box :{p :Any}` is exactly `LIST OF Any`,
  whatever the run fills its cells to. Any other list or dict literal whose
  elements are each exactly a concrete type is exactly the type the run
  [fills](../values/README.md#the-type-memo-and-satisfies) its cells to. The
  fill is not monotone in its members, so otherwise neither end maps through it:
  the upper end holds the plain union of its elements' upper ends, which the
  fill only narrows, and the lower end the plain union of their lower ends, each
  one that may hold a record type read as `Never`; a dict's keys are the union
  of its keys' ends either way. A [template](../parse/README.md#templates) with
  no kept brace is exactly `Str`, whatever its rendered braces hold, an opaque
  value among them, and one with
  a kept brace the record type `{strings :(LIST OF Str), values :(LIST OF …)}`, its
  `values` list typed from the kept braces as a list literal's from its
  elements;
- a name has its binder's static type: a parameter is exactly its declared type
  where the retype makes it so — a list or dict type, a record type with no
  field `Null` lies strictly under (one with such a field is at least itself
  with that field at `Null`, since a record value keeps its own `Null`s), a
  family or its application, a newtype or a union's variant, a function type
  or an expression shape, a code kind below `Code`, a kind, or a signature
  type pinning every head parameter — since its frame
  [retypes](../program/README.md#the-body-runner) the argument to it, and at
  most its declared type otherwise, a union keeping each variant's own type. One
  declared at a bare `FOR ALL` name or at a union has for its lower end the name
  of the type its argument carries, so `x :Elt` and `y :Elt` are typed apart,
  and a union parameter is judged at its declared union in every call. A
  signature type leaving a head parameter unpinned is exactly itself pinned at
  the paths through the value, as below. A
  local has its right-hand side's, an annotated local, `LET n :T = v`, what
  the ascription `v :! T` would have — a member of a cyclic component included,
  since the tie births it at its annotation — a
  registration is exactly its function type, and a type name its type value's; a quote's hole
  is at most `Any`, an arm's `it` is the scrutinee retyped to its guard
  ([matching](#matching)), and a name a `USING` surfaces is at
  most the member read of its operand it names;
- a block has its last statement's type, each type name the block binds — a
  name its `USING … SCOPE` surfaces — read through its bound as the type leaves
  it, above at the upper end and below at the lower, since outside the block
  only its bound holds at every run; and a bucket declaration is `Null`;
- an ascription `e :! T` is, like a parameter, exactly `T` where the retype
  makes it so and at most `T` otherwise. A module operand exact at its own
  signature, at a closed `T`, is exactly the application the run re-stamps it
  at, which the load computes with the run's own `pinned_at_fit`, and the
  ascription refuses the load where it fits a signature type `T` not at all. An
  operand whose static type is `Never`
  never arrives, and the ascription is `Never`; a type the load cannot tell
  refuses it;
- a keyworded call is its selected candidate's return — a builtin's as its
  [rule](#the-builtin-table) gives it, and a registration's exactly its return
  where the retype makes it so and the group is unquantified or solved to
  points, since the frame retypes its value to it, and at most it otherwise —
  or at most the join of every kept candidate's return: `Any` where one of them
  is a candidate the load cannot read, a spread or a registration of unknown
  shape. A solve is not the call's own where a binding makes the upper end of an
  argument it reads `Any` in place of a type: the call then solves from the type
  the argument carries, so the load gives only an upper bound. That bound is the
  return with each name read between `Never` and its upper end, since a function
  in it takes what the solve names: `:(FN :{v :Elt} -> Str)` is at most
  `:(FN :{v :Never} -> Str)`, never `:(FN :{v :Any} -> Str)`. Where the return at
  `Never` *fits* the return at `Any`, as `:(LIST OF Elt)` does, it is the return
  at those upper ends, whose pins a reader still sees. A module returned, or one at a meet,
  has one signature as its upper end whatever the answers: at the pins the solve
  gives, or at none where an argument's two ends differ and its upper end is a
  [derived name](../build/README.md#derived-names) or a union with one as a
  member. A
  binder holding that result pins it again at its paths (below). The use's lower
  end is at least the meet of the lower ends of the candidates
  that may run, each one a binding may drop read as `Any` under that binding,
  so a binding meets the rest alone, as a fresh load does. Under a binding
  where none runs the two ends cross, and a type named over them is `Never`
  there ([derived names](../build/README.md#derived-names)): the use gives no
  value. A use in a quote's code only its key's hole could answer is at most
  `Any`. A registration with a slot binding a variable, as
  `EXPR #(TWICE body :Expression AS Ty :Type) -> Ty`'s `AS` slot binds `Ty`
  ([a head reading its parameters](../elaborate/README.md#a-head-reading-its-parameters)),
  solves that variable to the type its argument there denotes, a point, so
  `TWICE #(1 + 2) AS Number` is exactly `Number`, and a call given an erasing
  type is opaque. That argument is written as a type, a type name or a
  sigiled type, or the use refuses the load as `ComputedType`: a type value a
  call computes would leave the call's type, and everything that reads it,
  unknown. A `USING … SCOPE` block's
  [surfaced head](../scope/README.md#names-that-arrive-at-run-time) is a
  registration whose return is at most the head's whatever the solve, since the
  module's own definition answers the call — save a lone closed head of the
  signature a header or a view carries: every function it offers there is
  retyped to it, and the call's frame retypes its value to the head's return
  under the selection's own solution, so the call is exactly that return where
  the retype makes it so and every interval is a point, and its verdict may be
  *never*. Under
  `SIG Boxes = #[(EXPR FOR ALL #[Elt] #(BOX _ :Elt) -> :(LIST OF Elt))]`, in
  `USING (m :! Boxes) SCOPE (…)`, `BOX 1` is exactly `LIST OF Number` and
  `BOX "s"` exactly `LIST OF Str`, each use solving the head's `Elt` afresh.
  The head's entry reads only the head parameters its registered shape names,
  each at its pin or, unpinned, at the block's own type name, which a run
  binds. So a head is closed where its shape names no head parameter the
  header or view leaves unpinned: under
  `SIG Viewed FOR ALL #[Carrier] = #[(VAL zero :Carrier) (EXPR FOR ALL #[Elt] #(GET x :Elt) -> :{x :Elt})]`,
  `ATTR (GET 1) y` in `USING (g :! Viewed) SCOPE (…)` refuses the load as
  `:{x :Number} has no field y`, over `:|` as over `:!`. Where the shape names
  an unpinned head parameter, the call is at most the head's return, though
  the run retypes it there too.
  A surfaced key is a spread over every function the module offers there, so
  a candidate at it is *always* or *never* only where the heads the operand
  declares at the key decide it for every one;
- a list literal with a spread item types each spread by its list's element
  type, read at each end of the spread's static type — `Never` below and `Any`
  above where that end is no list — and refuses the load where the lower end
  lies outside every list;
- an application whose head's static type is a list, a dict or a string at
  either end — a variable, a union or `Any` is none — is a read: at most
  `Result {Ok = O, Error = E}`, `O` the element (`Str` for a string) for an
  index, the head's own type for a slice record, and their union for an
  argument that may be either, `E` a `Number`; a lookup reads the value type,
  `E` the key type where the key's upper end lies under it and their union
  otherwise. It refuses the load where the argument's lower end lies outside
  `Number | {}`, is a record type naming neither bound or a bound outside
  `Number`, or, for a dict, lies outside its key type or every scalar. A list,
  a dict or a string satisfies no function type. A head typed by a lexical
  variable is read as the container its bound is, its element, key and value
  the variable's [projections](../../lattice/src/types/vocabulary.md#the-node-vocabulary):
  `(xs 0)` over `xs :Ll`, `Ll` bounded by `LIST OF Number`, is at most
  `Result {Ok = (ELEMENT OF Ll), Error = Number}`, and an argument that
  container refuses refuses the load, worded as over `LIST OF Number`. A head
  typed by a signature's head parameter, a path or a carrier is read so too,
  through the bound the signature declares;
- an application is the identity its construction builds when its head is a
  type the load knows, and its callee's return when the head is a function —
  exact by the same rule where the callee's static type is exact, a parameter
  of function type included, since its frame retypes the function to the
  parameter's type and a call through it retypes its value to the return it
  shows, and at most that return otherwise. A return at an erasing type,
  `:(FN :{x :Number} -> Any)`'s, makes the call exactly that type, opaque,
  whatever the load knows of the callee. A construction is exactly what it
  builds, whatever path spells its head — `(Maybe.Some 3)` is `Some` and
  `(Option.Some 3)` is `Some {Elem = Number}`, the type the value carries —
  and a payload that does not satisfy the head's representation refuses the load
  ([a union's variants](../elaborate/README.md#a-unions-variants));
- `ATTR` over a record value is the named field's type in the record value's
  static type, read at each end: exactly that type where both ends name the field at one type
  the retype makes exact, since the run reads the field's value at it, and at
  most the upper end's otherwise — `Any` where the upper end names no such
  field. A field the upper end declares at an erasing type is read exactly at
  that type, whatever the lower end names there, so `box.p` over
  `box :{p :Any}` is opaque. One declared at a `FOR ALL` name is read so
  where a binding makes the name erasing: `r.f` over `r :{f :Elt}` is opaque
  under `Elt = Any`, as `r :{f :Any}` reads it. Over a tagged value — a newtype, a variant's
  payload, a family's application — the field is read off the record its
  layers peel to, as the run reads it: after `NEWTYPE Point = :{x :Number,
  y :Number}` and `NEWTYPE Boxed = Point`, `b.x` over `b = (Boxed p)` is
  exactly `Number`, a field declared there at an erasing type is opaque, and
  `b.z` is refused at load with the run's wording, `Boxed has no field z`.
  A lexical variable's field is its projection there, at either end:
  `x.f` over `x :Elt`, `Elt` bounded by `:{f :Number}`, is at most
  `(FIELD f OF Elt)`, and exact under a binding whose retype makes the piece
  exact. The rule asks no judgement over the variable, so where the bound rules
  out a module member and a variant, the read's unit names `Elt` and a binding
  reads it with the binding written in. A read through a callable's `FOR ALL`
  name whose bound declares no such field or member is refused at load: a
  body reads a field only some bindings have through a `MATCH … WITH` guard
  naming the record type
  ([what a body may ask of a `FOR ALL` name](../../design/quantified-types.md#what-a-body-may-ask-of-a-for-all-name)).
  A newtype bound declares its record's fields to such a read: under
  `Elt: Box`, with `NEWTYPE Box = :{c :Number}`, `x.c` over `x :Elt` loads.
  Any other variable's field is read through its declared bound.
  A field's value keeps its own variant of a union, so an `ATTR` over an exact
  record value is exact only where its field's type is. A lower end lacking the
  field makes the candidate *never*, since every record type the run can carry
  lacks it too;
- a `MODULE` or `GROUP` binder is exactly the signature the run ties where the
  load knows every member exactly — each value binder at a closed point, a
  closed scheme or a closed union, at which it is born
  ([where a call runs](../../design/gradual-typing.md#where-a-call-runs)), each
  type binder and registration closed — and exactly the type it carries
  otherwise: one decided name, that signature on a binding making every member
  exact and the binder's carried name on any other, so a binding and a fresh
  load type it alike. The run binds such a binder at its statement, whatever
  content tree the load built for it, as it binds a holder. A member typed over
  a name the body binds, such as a nested module binder's carried name, or over
  a path off a module no name outside the body shows, is read through its ends,
  so a nested module the load cannot sign leaves its encloser unsigned too. A body's members are its text's, whatever they carry: a value
  member read through a module body that binds no such member, or through a
  module whose computed signature declares none, refuses the load, so

  ```koan
  EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)
  MODULE ma = (LET s = (WIDE 1))
  PRINT ma.t
  ```

  refuses the load as `SIG (s: :(Number | Str)) has no member t`. A
  member aliasing a quantified function, `LET also = pick` or
  `LET also = other.pick`, is signed at the scheme of the function it reads,
  through any chain of such aliases, so `m.also` is an instance site as
  `m.pick` is, and the `also` a `USING m SCOPE` body surfaces
  is read only at the head of a call (below). Its body runs inline, so it is
  typed where its binder is;
- a `:|` ascription is a view, as the run reads it. A view refuses the
  load where the view door would refuse it at some type its operand may carry:
  an operand that may be no module (`ShapeError::NotAModule`,
  `Number is no module to ascribe` for
  `1 :| Any`), a closed type that is no one application of a signature
  (`ShapeError::NotASignature`, for `m :| Any` or `m :| (A & B)`), a view of a
  view showing a part its source hides (`ShapeError::ViewReveals`), and an exact
  operand whose signature does not fit the ascribed one, which the meet test
  cannot say, since signatures meet to a set and never to `Never`. It is
  exactly the view's signature over an operand whose [content tree](#paths) is
  closed at a closed application, since the load computes the carriers the run
  keys on that content. A view a binder holds whole, at a closed application or
  one written over names, and a `:|` written in place at a closed application,
  are otherwise exactly the **view rule** over the view's **shown
  application**: the ascribed application with each head parameter it leaves
  unpinned pinned at the path through the binder, or through the `:|`'s own
  site. The rule's type is a
  [derived name](../build/README.md#derived-names), `(VIEW OF …)`, which a
  binding closes to the signature the view carries, so it holds at the load
  and under every binding. Where no shown application can be built, a view is
  at most its application. A call or member read whose tree is a view is typed
  alike, and one whose tree is a closed retype is exactly the type the load
  computed for it;
- a member read `m.f` is the member's type in its operand's upper end, a
  signature, an application of one or a meet of those, each pin substituted,
  the meet of what each declares under a meet. The run reads the member through
  the signature its module carries and retypes it to its declared type there,
  so over an operand exact at a signature type — that type itself, never a
  variable's bound — the read is exactly the declared type where the retype
  makes it so; otherwise it is at most the member's declared type. A `VAL`
  member the upper end declares at an erasing type is read exactly at that
  type, whether or not the operand is exact, so the read is opaque. A type
  member is its kind where its type is concrete, and the read is unknown where
  the upper end declares no such member. Where the member names a
  head parameter the application leaves unpinned and the operand is a name or a
  chain of member reads rooted at one, that parameter is read as the
  [path](#paths) through the operand, so `m.zero` and `m.succ` share one type;
  through any other operand the read is unknown. Under a meet the member is read
  off the parts that pin such a parameter. A binder held at a meet has every
  part [pinned at its paths](#static-types), so each part declaring the member
  counts, and through any other operand a member only unpinned parts declare is
  unknown. A lower end that is a
  signature lacking the member makes the candidate *never*, so `geometry.tau`
  refuses the load as `SIG (pi: Number) has no member tau`;
- a `MATCH` spans the static types of the arms the load keeps
  ([matching](#matching)), and is `Never` over a scrutinee that is `Never`;
- a call in tail position is typed as any other call: its node never finishes,
  since the frame it tails into returns in place of the frame holding it, so
  no carried type is read against it;
- `FROM` over a list of names is the projection of its record value's
  static type at the names the load follows the list to, read at each end: the
  record type of the listed fields at the
  upper end's types, `Any` where it names none, above, and the same over the
  lower end's below, so a call over an exact record value is exactly its
  projection. A lower end lacking a listed field makes the candidate *never*, so
  `EXPR #(GET r :{a :Number}) -> :{} = #(#[b] FROM r)` refuses the load. A
  written list is
  [followed](../../design/modules.md#how-far-a-value-is-followed) through a
  `LET` or a call to the `FROM` that reads it, as the type a `:Type` parameter
  is given is. So a body may project by a parameter, each call judged at the
  list it passes:

  ```koan
  EXPR #(CUT r :{a :Number} TO names :(LIST OF Name)) -> :{} = #(names FROM r)
  PRINT (CUT {a = 1} TO #[a])
  ```

  prints `{}`, and `CUT {a = 1} TO #[z]` refuses the load, since
  `:{a :Number}` has no field `z`. Where the load cannot follow the list to a
  written one, as where a splice builds it, the `FROM` is refused;
- an `EVAL <code> -> <Type> EXCEPT #(<block>)` spans the static type the `EVAL`
  has without its block and the block's, as a `MATCH` spans its arms', the
  block typed as a block entered with `it` exactly at `Fault`
  ([catching](#catching));
- an `EVAL <code> -> <Type>` is its declared return as a registration's call
  is: exactly `<Type>` where the retype makes it so, since the run retypes its
  value to it, and at most `<Type>` otherwise. An operand whose static type is
  `Never` never arrives, and the `EVAL` is `Never`; a declared type the load
  cannot tell refuses it. An erasing type or `Module` written as the
  declared result refuses the load ([erasing types](#erasing-types)). The code
  checks its own result against the declared return, as the return check below
  checks a body's. A quote's code is
  typed once, and an unmarked keyworded use's hole holds nothing in it, since
  no frame fills one: a `USING` composes new code, whose fills its own entry
  binds. So after `LET q = #(1 + 2)` the code's unit records type `1 + 2` at
  `Number`, and where the load traces an `EVAL` with no `EXCEPT` to a written
  quote — its operand, or a name `LET` binds to one — it records the `EVAL` as
  a call of the code, passing its declared return to the code's entry.

**Pinned at its paths.** Wherever the run
retypes a value by its fit to a signature type leaving a head parameter
unpinned, and a binder roots the value — a parameter, an annotated local, a
local a `LET` binds whole to a `:!`, a call, an ascription or an `EVAL`, a
module member read through a chain of module members, an arm's `it` under a
type or label guard — the value is exactly that type with each such parameter
pinned at the [path](#paths) through the binder, since the run pins the parameter at what the
module fits, which is what the path binds. So over `h :Counter`, `h` is exactly
`Counter WITH {Carrier = h.Carrier}`, `h.zero` is at most `h.Carrier` (exactly,
where its own retype makes it so), and `ECHO h` under
`EXPR FOR ALL #[Cr] #(ECHO elem :(Counter WITH {Carrier = Cr})) -> Cr` is
`h.Carrier` too; over `LET m = (g :! Counter)`, `m.zero`, `ECHO m` and a
written `:(m.Carrier)` are one type. A member read off a binder exact at a
pinned application — a `:!` hold, an annotated `LET`, a call's result at a
signature — reads its class off that application, as a written path does, and
is no bind site of its own: under `SIG Outer = #[(VAL inner :Counter)]`, over
`LET o = (g :! Outer)`, `ECHO o.inner` and a written `:(o.inner.Carrier)` are
one type, as over a parameter `o :Outer`, and so they are inside a callable
that captures `o`. A binder the binding binds is exactly the
module it carries, so its paths pin nothing. A value retyped in place has no
binder through which its path's class is reached, so it stays at most
the signature type, and `ECHO (rr.c :! Counter)` over a parameter
`rr :{c :Module}` is refused at load. A path through a binder whose content
tree and declared application are closed but whose module the load does not
know exactly is read
through that binder, as a parameter's is: the run binds it at its statement,
and the path is read off the module it carries. A module exact over names
held at `Module`, as `LET q :Module = ma`, keeps its own type, since a retype
to `Module` restamps every module at the type it carries: `q` is the type `ma`
carries. A `:|` typed at a module type written in place is held as
a part, as a call is, so a path the view's rule reads through it has a binder too. An
annotated local is pinned by its annotation's hold alone, never through its
right-hand side, which it binds retyped.
A read through a record's field stays at most its type too, since the run
reads a path through module members alone. A meet a binder holds, whether its
pins are closed or written over names, is exactly the meet of its parts, each
pinned so, as the run's fit pins each. So every body that reads the binder reads
a member at one type. It stays at most itself where the path of some part is out
of reach.

"At most" leaves the lower end at `Never`. A static type whose upper end is
`Number`, `Str`, `Bool` or `Null` is exact, since no value carries a type
strictly under one. "Where the retype makes it so" is one predicate, read by the
load's `retyped_to` and by the retype itself
([the type memo](../values/README.md#the-type-memo-and-satisfies)), so a type
the load calls exact is the one the run stamps — save an erasing type, to
which a retype closes at load and re-stamps nothing at run
([erasing types](#erasing-types)).

Every refusal for a value that "can never satisfy" a type — a return, an
ascription, an annotation, an `EVAL`'s code or operand, a view's operand, an
instance site's other argument — is one test, `never_satisfies`, which reads
both ends of the value's static type: its upper end meets the type at `Never`,
both read through their bounds, or else its lower end lies outside the type,
since every type the run carries there lies above that end. The refusal names
the end that decides, the lower one as `at least` it, and an exact type bare:
after `UNION Maybe = #{Some: Number, None: Null}`,
`LET x :(Maybe.None) = (Maybe.Some 3)` is refused with

```text
this value is Some, which can never satisfy its annotation None
```

A `MATCH` arm the same test judges *never* is dropped rather than refused
([matching](#matching)).

A check that some values of the static type would pass and others fail is
refused as one that `may not satisfy` the type
([`satisfies_decided`](../elaborate/judge.rs)). Where a `FOR ALL` name's bound
says too little, the refusal says so (`ShapeError::Unstated`): it gives the
bound to write where the value is read off the name, and says that none can
where the check is at the name itself, since a bound says only what the name is
at most. A refusal spells each type over names the program writes
([`wording.rs`](walk/wording.rs)).

A static type's ends are
[parametric](../../lattice/src/types/identity.md#typed-handles), since they may hold
lexical variables, and are compared by *fits*; what a call reads at run time
is concrete. A callable is **quantified** where its load-time type is a
scheme — a `FOR ALL` group, a `:Type` parameter its head's types read, or a
head read its group solves
([a head reading its parameters](../elaborate/README.md#a-head-reading-its-parameters))
— so its type decides it, never its syntax: under
`LET NumCounter = (Counter WITH {Carrier = Number})`, the head
`#(FIXED elem :NumCounter) -> elem.Carrier` reads the pin and quantifies
nothing, so a `LET fixed = FN EXPR …` over it binds no scheme, and `[fixed]`
loads. A binder holding a quantified callable — a name a keyworded
definition binds, a plain `LET` of the callable or of a read of it,
`LET also = pick` or `LET also = m.pick`, whose value its body does not
return, and a name a `USING … SCOPE` surfaces — is typed by its scheme, which
a call's head reads and solves, and the statement binding it is at most `Any`.
A part's or a statement's static type is never a scheme. A statement written
in parentheses, `((LET pick = …))`, is read as the statement it wraps.

**Where a quantified callable is read.** The typing rules are the one home of
every rule about where a quantified callable may be read, each keyed on the
binder's type and, for the call-only rule, on the binder's kind;
[scope](../scope/README.md#resolution) records each read's coordinate and
whether it is a call's head or a fellow member's, and decides nothing. A call's
head reads a scheme freely. A name read anywhere else that lands at a binder
holding a scheme is refused

- as `QuantifiedRead` where the binder is **call-only**: its statement, read
  through any parentheses around it, is a keyworded `LET … = FN EXPR …`, or it
  has no statement, which for a value binder holding a scheme makes it a name
  a `USING … SCOPE` body surfaces, since a parameter's declared type is never
  a scheme;
- otherwise as `FellowInstance` where the read is a fellow member's of its own
  component, with no callable between: the component is born as one knot, so
  the instance would be made before the binding it reads exists.

```text
`pick` is quantified, so it is read only at the head of a call; wrap it in an unquantified `FN` to pass it
`pick` is generic, and a binding in the same cycle reads it as a value before any instance of it exists; call it inside a `FN` that writes its types instead
```

So this program refuses the load at `[pick]` with the second, as it does inside
a callable's or a module's body:

```koan
LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(
  LET h = holder
  x
))
LET holder :(LIST OF (FN :{x :Number} -> Number)) = [pick]
PRINT ((pick {x = 3}))
```

Any other read of a scheme is an instance site (below): a plain `LET`'s name
among them, read by a module member written before it or through `$` in a
quote's code. A `$` name reads where its quote is written, so a `$` read of a
call-only name refuses the body that writes the quote, not the quote's code:
it is the program's error, or, where that body is itself a quote's code, that
quote's refusal. This refuses the load and never prints `1`:

```koan
LET pick = FN EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Elt = #(x)
LET q = #([$pick])
PRINT 1
```

A splice reads its operand's value, and an offer passes a name's value into
the code, so no instance is wanted at either: `$..pick` over a name holding a
scheme, and an `EVAL` offering one — a name its operand's `NEEDING` list
names, or one an untraced callable body is offered
([building code](../scope/README.md#building-code)) — refuse the load as
`QuantifiedRead`, whichever binder holds it. A body whose value is read — a
callable's, a block's, a quote's code — takes its last statement's, so where
that statement, read through any parentheses, binds a quantified function by a
keyworded definition — a `LET … = FN EXPR …`, or a bare `EXPR …` whose callable
is quantified — the body's value would be a call-only function, and the load
refuses it as `QuantifiedValue`. A plain `LET` there is an instance site.

A member read, `m.pick`, is no name. Call-only is a fact about how a name
resolves, so a member read instantiates a keyworded function as it does any
other, and this prints `3`:

```koan
MODULE m = (
  LET pick = FN EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Elt = #(x)
)
LET also :(FN :{x :Number} -> Number) = m.pick
PRINT (also {x = 3})
```

**Instance sites.** A quantified function anywhere else — a name bound to one,
read where the rules above let it be, or a quantified `FN` literal — is an
**instance site**, typed with the type it is **wanted** at:

- an annotated binder's right-hand side, at its annotation;
- an ascription's operand, at its type;
- a callable body's last statement, at the declared return — a `LET` there
  hands it to its right-hand side;
- a call by name's argument, at the callee's parameter record, which a record
  literal hands each field — a quantified callee's field at its slot, as a
  keyworded argument is wanted at its candidate's;
- a list, dict or record literal's parts, at its element, value or field type,
  only where the wanted type is that container's own;
- a keyworded argument that is itself an instance site, at the slot of each
  candidate, typed per candidate.

A callable whose group holds a variable a slot binds, as `TWICE`'s `AS` slot
binds `Ty` ([above](#static-types)), or a piece of another variable, as
`-> m.Carrier` over `m :Outer` under `#{Outer: Counter}` is the `Carrier`
that `Outer`'s solution fits `Counter` at
([a head reading its parameters](../elaborate/README.md#a-head-reading-its-parameters)),
is never an instance site: no wanted type fixes such a variable on its own.
Read anywhere but the head of a call — a `FN` literal, a plain `LET`'s name, a
member read `m.twice` — it refuses the load as `BindingRead`, a call-only name
as `QuantifiedRead` first, and a program passes it in a `FN` that writes the
type, `FN :{body :Expression} -> Number = #(TWICE body AS Number)`, or in a
module typed by a signature that declares it.

A member read `m.f` of a quantified member is an instance site too, where its
operand is a name or a chain of member reads rooted at one, so the load sees
the member's scheme without typing the operand. One whose scheme names a head
parameter its signature leaves unpinned reads that parameter as the
[path](#paths) through the operand, and is instantiated there like any other:
with `m :Mapper` declaring
`VAL apply :(FN FOR ALL #[Elt] :{x :Carrier, y :Elt} -> Elt)`,
`LET go :(FN :{x :(m.Carrier), y :Number} -> Number) = m.apply` loads. Behind an
opaque view's barrier the run builds the instance as a barrier of its own
around the same function (`barrier_instance`). Only where no path through the
operand is reachable — a name read across a quote's code — does the read refuse
the load as `UnpinnedMember`. A read off an operand whose type declares no such
member is refused as any read is.

A member read off a `:Module` parameter, whose declaration the load does not
see, is typed once a call binds the parameter. Where the other arguments leave
its slot open it is wanted at `Any`: a member the module declares at a type is
passed as it is, and a quantified one has no instance there.

A wanted type is never split: a union or `Any` fixes nothing. The site is
instantiated at the least instance of its scheme under the wanted type
([`instance_under`](../../lattice/src/types/relations.md#quantified-binders)), its
static type exactly that instance. An annotated `LET` of a quantified `FN`,
and one whose value its body returns, is an instance site whether or not its
name is read, wanted at its annotation or at the body's declared return; a
plain one ending a body that declares no return refuses the load as `Unfixed`.
A name's solution is recorded by its site, and a literal's in its body's birth
record. A solution may name a lexical
variable: in the body of
`EXPR FOR ALL #[Outer] #(WRAP a :Outer) -> :(FN :{x :Outer} -> Outer)`, `pick`
as the last statement solves `Elt` to `Outer`, its static type exactly the
instance over `Outer`. The unit or birth record then keeps where the site
reads each variable it names, as a contribution's does (below), and the run
substitutes the type it binds there where the name is read or the literal is
born, so `WRAP 1` returns a `FN :{x :Number} -> Number` and nothing is solved
at run time. Each refusal
names the group's variables in group order:

```text
nothing fixes `Elt` here: a quantified function is read only at the head of a call, held by a `LET` whose value its body does not return, or where the type it is wanted at solves its group
Number does not fix `Elt`
:(FN FOR ALL #[Elt] :{x :Elt} -> Elt) has no instance under :(FN :{x :Number} -> Str)
```

— `ShapeError::Unfixed` with no wanted type or one that is no function type,
and `NoInstance` where the scheme does not fit the wanted type or the wanted
type reaches some variable with nothing, so
`:(FN FOR ALL #[Elt] :{x :Number} -> Number)` has no instance under
`:(FN :{x :Number} -> Number)`. Whether a type a binding writes is a function
type is no body's to assume: a site wanted at a bare `FOR ALL` name is refused
as `NoInstance`, since nothing the bound says puts the function under it. A
quantified callee's slot is read through its group solved from its **other**
arguments first, each read as the call's solve reads it: one at a slot that
solves, whose argument contributes, exactly at its upper end. So under
`EXPR #(PAIR 1 WITH 1)` and
`EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH f :(FN :{x :Elt} -> Elt)) -> Elt`,
`PAIR b WITH pick` over a parameter `b :(Number | Str)` instantiates `pick` at
`Elt = Number | Str`, the type the call solves from `b`'s contribution, and so
does `h {x = b, f = pick}` by name under the same `FN FOR ALL`. A variable that a class before the slot's
[reaches and solves](../../lattice/src/types/solving.md#priority-classes) is taken as the call
solves it: class by class through the lattice's door that admits one class,
from each class's solving slots at their arguments'
contributions, each class pinned to what the classes before it solved. A
variable no class before the slot's reaches is left to the slot. Under
`EXPR #(APPLY 2 TO 1)` and
`EXPR FOR ALL #[Elt] #(APPLY f :(FN :{x :Elt} -> Elt) TO y :Elt) -> Elt`,
`APPLY pick TO b` over a parameter `b :(Number | Str)` instantiates `pick` at
`Elt = Number | Str`. A contribution holding a lexical variable fixes the
variable too. Where a run
[reproduces the solve](../../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind),
the solution is written over the variable:
in the body of `EXPR FOR ALL #[Outer] #(WRAP xs :(LIST OF Outer)) -> :(LIST OF Outer)`,
`APPLY pick TO xs` instantiates `pick` at `Elt = LIST OF Outer`, a solution
naming a lexical variable as above, and so does one under
`#{Outer: :(LIST OF Number)}` with `xs :Outer` and `y :(LIST OF Elt)`, at
`Elt = (ELEMENT OF Outer)`, the projection a run binding `Outer` reduces to
that binding's element. Where a run does not, the load reads the solve's
[report](../../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind).
A solve that fails only at conditions asks each condition's `Fits` question at
the bind site that owns it, and its solution is written over the variable on
those answers. So with `APPLY`'s `Elt` bounded by `Number`, `APPLY pick TO a`
over `a :Outer` asks whether `Outer` fits `Number` and instantiates `pick` at
`Elt = Outer`. A variable answered by a meet over a name is the
[derived name](../build/README.md#derived-names) of that meet. Any other such
solve is stored whole at the bind site that owns it — a stored solve names each slot and pinned variable
by a bit, so a quantified type holds at most 63 of each
([`TooWide`](../elaborate/README.md#refusals)) — and `Elt` is a
[derived name](../build/README.md#derived-names) whose term is that solve
([where a solve is decided](../../design/binding-graph.md#where-a-solve-is-decided)):
under `#{Outer: :(FN :{x :Number} -> Number)}` with `g :Outer` and
`y :(FN :{x :Number} -> Elt)`, `APPLY pick TO g` instantiates `pick` at the
return type each binding of `Outer` has. A slot typed at a
[piece variable](../../lattice/src/types/solving.md#a-piece-of-another-variable)
wants its instance at the piece of the point its base is chosen at, whichever
class solves the base, and no point where the base's solve is stored whole:
the piece of a derived name is opaque, so the site refuses as `Unfixed`. An [opaque](#erasing-types)
argument fixes each variable it solves at its erased type, as it contributes
(below), so `APPLY pick TO box.p` over `box :{p :Any}` instantiates `pick` at
`Elt = Any`. An argument whose static type is unknown, at most `Any`, among
those that solve the slot's variables refuses the site: it fixes no point.
So does an argument the slot's solve reads at its static type, from a later
priority class, where that type is not one type: it fixes no point at any
binding. A solving argument that is itself an instance site fixes nothing.
Any other variable the slot shares with the other arguments must come out one
point — a closed one, one written over a lexical variable, or a derived name —
and
one only the slot names is read through `[Never, bound]`, so under
`EXPR FOR ALL #[Elt Out] #(MAP f :(FN :{x :Elt} -> Out) AT y :Elt) -> Out`,
`MAP pick AT 1` instantiates `pick` at `Elt = Number` and is `Number`, while
`MAP pick AT y` over a parameter `y :(Number | Str)` refuses — and loads under
`EXPR #(MAP 2 AT 1)`, `Elt` taken from `y`. An other argument
that does not admit its slot fixes nothing either, so it refuses the load as
`Unfixed` too — save one whose admission turns on a lexical variable, which is
part of the stored solve and asked where the variable is bound, and one that
can never fit its slot, as `never_satisfies`
reads it: at a keyworded use that
candidate is dropped and left to the judge's own refusal, and a call by name is
refused `CallNeverSatisfied`. A candidate whose
slot gives no instance is *never*. The rest are judged with the instance as an
exact argument, and must agree on it once the use's overloads are picked
(`AmbiguousInstance`): at the load where its kept set is final, else at each
binding, which refuses at the use beneath the call making it. A lone candidate
dropped this way reports its own refusal, and several `NoInstanceAtCandidates`.

**Generic calls.** A quantified callee's group is solved from the arguments'
static types to an
[interval](../../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind) per
variable, which holds every solution a call can reach, and its return is
[read through the intervals](../../lattice/src/types/solving.md#substitute-then-ask): a
variable's upper end at a covariant position, its lower end at a contravariant
one. So under `EXPR FOR ALL #[Elt] #(ONLY x :Elt) -> Elt = #(x)`, `ONLY 1` is
`Number`. Where every argument at a slot that solves is exact or contributes
its static type (below), and a run
[reproduces](../../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind)
the solve over them, that solve is the call's own, and each variable is solved
to a point. A parameter exact at a container type is such an argument: under
`EXPR FOR ALL #[Elt] #(FLAT rows :(LIST OF (LIST OF Elt))) -> :(LIST OF Elt)`,
`FLAT rows` over a parameter `rows :(LIST OF (LIST OF (Number | Str)))` is
selected at load, and solves `Elt` to `Number | Str` whatever the argument's
contents. An exact argument over a lexical variable is one too where the
solve hands it whole to a variable, so a point may name it: `BOTH m WITH m`
over `m :(LIST OF Outer)`, under
`EXPR FOR ALL #[Elt] #(BOTH x :(LIST OF Elt) WITH y :(LIST OF Elt))`, solves
`Elt` to `Outer` and is selected. A solve that reads the variable through its
bound is not: the load stores it whole at the bind site that owns it, each
variable a [derived name](../build/README.md#derived-names) whose term is the
solve, and the candidate's verdict is asked there
([where a solve is decided](../../design/binding-graph.md#where-a-solve-is-decided)). A
call binds each variable to one
type, the
[least instance](../../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind)
of the pair its arguments solve it to.

**Contributions.** A call solves a quantified candidate's group from what the
load knows of each argument, never from the type a value carries. At a slot that
[solves](../../lattice/src/types/solving.md#priority-classes) — one typed at a variable
its own class is the first to be typed at — an argument **contributes** the upper end
of its static type. One whose static type is unknown refuses the use,
since it constrains nothing. An [opaque](#erasing-types) argument contributes
its erased type, exactly, so a `FOR ALL` name it solves is bound to that type.
Every other slot admits its argument at both ends, as an unquantified slot does.
So under `EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Str`,
`PAIR a WITH b` over parameters `a :(Number | Str)` and `b :(Number | Str)`
binds `Elt` to `Number | Str` whatever they hold, and `PAIR box.p WITH a` over
`box :{p :Any}` binds it to `Any` whatever `box.p` carries. Under
`EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> Elt = #(x)`, `KEEP box.p` is one
instance of `KEEP` whatever `box.p` carries, and is itself opaque. A
static type that cannot fit its slot contributes all the same, so the solve
fails and the load refuses the use: under
`EXPR FOR ALL #[Elt] #(FIRST xs :(LIST OF Elt)) -> Elt`, `FIRST m` over a
parameter `m :((LIST OF Number) | Null)` refuses the load.

A contribution holding a lexical variable is closed by each binding, at the
type it gives the variable. The use records where it reads each
variable — a hop per block, and a
[type capture](../scope/README.md#load-time-types) in each callable or module
between the use and the body declaring the variable — so a callable nested in a
generic body solves as that body itself would, and a closure's digest and
equality compose a type capture only where one of its calls or instance sites
reads it. The load computes a contribution only at a position some candidate's
slot solves, whether or not the load keeps that candidate, since a candidate
judged *never* from a contribution must stay *never* under every binding.

**Lexical variables.** A static type may hold the
[lexical variables](../elaborate/README.md#the-type-channel-at-load) of the
names a run binds. A body runs under one call of each body enclosing it, so a
variable is one type wherever that body reads it, a capture included: `Elt` lies
under `Elt`, and a parameter `x :Elt` fills a slot `:Elt` with nothing to solve.
Against any other type a variable lies under what its bound lies under, and a
meet reads both sides through `bound_above` where the rule's answer holds at
every binding; a meet a binding decides is a
[derived name](../build/README.md#derived-names). A written quote's code lies
on its encloser's chain: a `$Elt` in it is the encloser's `Elt`, and a static
type crossing into it, a `$` name's, or leaving it, an `EVAL`'s, is written
over the encloser's names. The code value carries the type each name its
content reads is bound to where the quote is born, and an `EVAL` binds them at
the code's entry, so the code keeps the binding it was born under wherever it
runs. A read crosses into code where, following its capture by the shapes' one
rule ([`follow`](../scope/README.md#load-time-types)), it takes a capture of
the code through to a shape outside it; one through a module binder's capture
is written over that capture. A candidate a use in the code reaches across its
root, a `$(…)` use's, keeps its registered shape, rigid over the chain's
names, so `#(GREET x :Outer) -> Outer` admits `x` at the binding the code was
born under.

**Verdicts.** Each keyworded use gives each candidate one of three, as
[`judge_by_class`](../../lattice/src/types/solving.md#priority-classes) judges it:

- *never* — some slot meets its argument's upper end at `Never`, or its
  argument's lower end does not fit it, since the carried type lies above that
  end: beside `EXPR #(WHICH x :(LIST OF Number))`, `WHICH x` over a parameter
  `x :(LIST OF Any)` is *never*;
- *always* — every class admits whatever the call carries within its
  arguments' static types: a slot that is a variable of its own class alone
  admits under the variable's bound, and a class whose arguments naming its own
  variables are exact, and whose static solve over them a run reproduces,
  admits when that solve does — where it fails, the candidate is *never*. A
  contributing
  argument is read as exactly its upper end, since the call solves from that
  type. Each admission reads
  [*fits*](../../lattice/src/types/relations.md#the-relations), so a module argument at
  most a signature declaring all of `Boxes`'s members and more is *always* at a
  slot `:Boxes`;
- *maybe* — any other. Which types it takes is a binding's or a value's to
  pick, so it is kept only beside candidates that take the rest
  ([selection](#selection)).

A slot typed at a variable an earlier
[class](../../lattice/src/types/solving.md#priority-classes) solved is read through that
variable's interval: at its least instance for *always*, at its greatest for
*never*. So under `EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Str`,
`PAIR 1 WITH 2` is *always*, and so is `PAIR a WITH b` over parameters
`a :(Number | Str)` and `b :(Number | Str)`, since `a` contributes
`Number | Str` and `b` lies under it. `PAIR a WITH box.p` is *never*: `box.p` is
exactly `Any`, which lies outside the `Number | Str` `a` solves `Elt` to, so the
use refuses the load, naming `box.p`. An argument whose static type is `Never`
never arrives, so its use drops and ranks nothing and its own static type is
`Never`. Otherwise each argument is judged where it arrives: read through an
arrival guard whose operand, never arriving, makes the argument's upper end
`Never`, since the use's own type is guarded on those upper ends. A use left
with no candidate refuses the load (`ShapeError::NoAdmittingCandidate`), one
line for each candidate with a shape. A line names a lone argument beside its
slot where that argument alone refuses the candidate, else every argument
beside every slot, each by the end that decides as `never_satisfies` names it;
a quantified candidate's slots read its group, so its line names its arguments
beside its whole shape. For `"a" + 1`:

```text
no overload of `_ + _` admits these arguments:
  Str, which can never satisfy Number
```

An `EVAL`'s refusal of a use it finds no candidate for lists the arguments'
types instead ([errors](#errors)).

A use whose last candidate a builtin's need dropped refuses it in the native's
own words (`ShapeError::NoField`):

```text
:{a :Number} has no field b
```

A field or member read through a run-bound name, `x.size` over `x :Elt`, is
licensed by `Elt`'s bound: it loads where the bound guarantees the field or,
for a signature bound, declares the member, and is refused at load otherwise,
`NoField` worded over the bound as written (`its bound Ord declares none`).

A field or member read over a union loads only where every member of the union
shows the name, and a type member read through a value held at one likewise. What
overloads return, where each call selects one as a `:Type` parameter does, is no
such union: only the selected one runs, so a read off `(PICK x)` loads where one
of them shows the name, and is refused at a call that selects another. A read off
a value that may be a module and may be a record is refused though both show the
name, since one read does not do both. A read off a value whose static type is
unknown, such as `m.zero.a` over `m :Module`, shows nothing. A list, dict, record,
function or tagged value shows its fields whatever its parts are, so `r.zz` over
`LET r = [x]` and `x :Elt` is refused with no binding of `Elt`. A read off a `$`
name in quoted code is left to the code's entry, unless the name's type is
closed. Each is refused with

```text
:(:{x :Number} | :{z :Number}) may have no field z; read it through a `MATCH`
```

A read off a value typed at one signature, a `MATCH` arm's `it` included, is
refused as `NoMember` where the signature declares no such member, whether the
name is a value member's or a type member's. `Module` declares no members, so a
read off a value held there, such as `r.m.zero` over `r :{m :Module}`, is refused
whatever modules the program passes:

```text
Module declares no member zero; read it through a `MATCH … WITH` guard naming a signature that does
```

A read at `Module` loads only where a call or the text gives the module, which
its static type shows: the type is exactly what a `:Module` parameter, or a name
a code's entry gives, carries (`Shapes::given`); it is the signature of a module
the text writes; or it is a choice the call decides, whose every arm is one of
these. Each call then checks the read, a value member's or a type member's,
against the module it passes, and names that module's signature where it lacks
the member. A union, which may hold either of two modules, names no one module.
So the parameter is read through a `LET` alias, a capture, `(ID m)`, the field
`m` of `{m = m}`, `(Result.Ok m)` once matched, and a `MODULE` body that binds
it. Refused are a value declared at `Module`, a `:Module` guard's `it`, even over
a parameter, and the element of `[m]`, whose type is one the list gives its
elements together. Refused too is a read off a value at a `FOR ALL` name bounded
by `Module`, since a body relies on the bound alone.

A module held at a `FOR ALL` name or at a carrier only *fits* the bound, and its
members are read at the types the bound declares, through a member of a member
and through a `LET` alias alike: over `m :Mid` and
`SIG Mid FOR ALL #{Md: Leaf} = #[(VAL k :Md)]`, `m.k.c` is read as `Leaf`
declares `c`. A member declared at a function's type is the exception, since a
module that declares it quantified fits the bound too and a scheme lies under no
function type. Off a carrier, `LET g :(FN :{x :Number} -> Number) = m.k.f` is
judged at each call, on the module it passes. Off a `FOR ALL` name no call
judges it, so the same annotation is refused where it is written.

A use left with no *maybe* candidate, holding one candidate or only closed
ones, is ranked as a call ranks. A lone survivor, or a builtin among several, is
selected; several survivors with no builtin among them refuse the load
(`ShapeError::Ambiguous`):

```text
ambiguous call of `PICK _`: 2 overloads admit (Number) and none ranks first
```

An instance argument is listed at its scheme, since no instance of it is made.
The unit record keeps the candidate selected with its points, or each
candidate kept beside its verdict and points with the list's elimination
table, in one entry per use, which the call reads by its expression node's site
(`Facts::use_statics`). An instance site's type is recorded too, closed or rigid
over the run's variables, and the run reads it rather than instantiating.

**A check holds at every type its operand may carry.** A declared return, an
annotation, an ascription, an argument a call by name passes, a read's argument,
a spread, a comparison, and an `EVAL`'s operand and result are each checked over
the whole of the operand's static type: every member of a union, and every type
a `FOR ALL` name's or a module carrier's bound allows. One that fails at any of
them refuses the load, whether or not the body is ever called, and so does one
over a value whose static type is unknown. So is a construction's payload,
checked against the newtype's representation (`ShapeError::PayloadNeverFits`),
a dict literal's key, against the scalars (`ShapeError::KeyNeverScalar`), and
the arms of a `MATCH`, against [its scrutinee](#matching). Where a call or a
code's entry decides a payload's or a key's check, over a `:Type` parameter or
an opaque view, the check is a [stored question](../build/README.md#stored-questions) the call answers,
and the call is refused at load. A value declared at a union is read
through a `MATCH … WITH`, the one place a body narrows
([what a body may ask](../../design/quantified-types.md#what-a-body-may-ask-of-a-for-all-name)). A
check over a `:Type` parameter, which declares no bound, is judged under each
type a call gives it.

**The return check.** A callable body whose static type — its last statement's
— does not satisfy its declared return refuses the load
(`ShapeError::ReturnNeverSatisfied` where it never can):

```text
this body returns Number, which can never satisfy its declared return Str
```

A body whose static type is `Never` never arrives, and is not checked. A
callable declared to return `Never` is checked like any other, so its body must
itself be `Never`-typed — every other body meets `Never` at `Never`, and refuses
the load. A quote's code is checked against the declared return of the `EVAL`
running it the same way, as its own return check: the declared return is a type
name the code's entry binds (`BodyShape::returned`), and the check is decided
there, before any of the code runs. It so reads each name a statement of the
code binds, and each path off a module one does, through its ends, above at the
upper and below at the lower. Where the load traces the `EVAL` to a written
quote and the `EVAL` has no `EXCEPT`, the check refuses the load, located at
the `EVAL` (`ShapeError::EvalNeverSatisfied`): after `LET q = #("a")`,
`EVAL q -> Number` is refused with

```text
this `EVAL`'s code returns Str, which can never satisfy its declared return Number
```

Any other `EVAL`'s check — one with an `EXCEPT`, one over code the load does not
trace, or one in a quote's code no traced `EVAL` runs — refuses at the code's
entry.

An `EVAL` whose operand may be no code refuses the load too
(`ShapeError::NotCode`):

```text
this value is Number, which can never be code for `EVAL` to run
```

**The ascription check.** An ascription is checked the same way: one whose
operand does not satisfy its type refuses the load
(`ShapeError::AscriptionNeverSatisfied` where it never can), located at the
ascription node, both read through `bound_above`:

```text
this value is Str, which can never satisfy its ascription Number
```

It loads where its operand's upper end
[fits](../../lattice/src/types/relations.md#the-relations) its type: every value
the run carries there satisfies it, so the run retypes without checking. *Fits*
is rigid-aware, so an operand typed by a lexical variable may be ascribed to
that variable. An ascription never narrows: `v :! Number` over
`v :(Number | Str)` is refused.

**Retypes.** Where the load closes a retype's declared type — at a `:!`, an
annotated binder, a knot annotation, a member read over an exact module, each
closed parameter and the return of a callable — it records what the retype
re-stamps a value at (`values::Retype`): the declared type itself, the value's
own type, or, for a union's members or a module's fit, the declared type the
re-stamp computes against, since that target turns on the type the value
carries. A retype to an erasing type records the value's own type: the load
holds the value at the erasing type, and the run re-stamps nothing. The run
re-stamps by what the load recorded; debug builds check it against the
computed target.

An annotated binder, `LET <name> <type> = <value>`, is held to its type the same
way, refused `ShapeError::AnnotationNeverSatisfied` at its statement:

```text
this value is Str, which can never satisfy its annotation Number
```

**The call-by-name check.** A call by name of a callee the load knows exactly —
an unquantified function at a point, or a quantified one by its scheme — is
judged as a keyworded use of its lone candidate: an expression shape over the
callee's parameters, one slot each in symbol order, every slot in one class,
returning the callee's return, judged through the lattice's `judge_by_class`
over the argument's static type laid onto the slots. The lay-out reads the
argument at both ends: each slot takes the field of its name from the lower
end, or `Never` where that end is no record type, and from the upper end, or
`Any`. Record types are width-superset, so a lower end that is a record type
lacking a parameter, or an upper end that is a record type naming a field no
parameter declares, can never name the parameters exactly, and refuses the load
(`ShapeError::CallNeverSatisfied`), as does a judgement of *never*:

```text
this argument is :{x :Str}, which can never satisfy the parameters :{x :Number} of :(FN :{x :Number} -> Str)
```

A quantified callee's rendering names its parameters itself, so its refusal
names only the callee: `… which can never satisfy the parameters of
:(FN FOR ALL #[Elt] :{x :Elt y :Elt} -> Str)`.

So under `LET which = FN EXPR #(WHICH x :(LIST OF Number)) -> Str`, `which {x = x}`
over a parameter `x :(LIST OF Any)` refuses the load as `WHICH x` does, and
under `LET f = FN :{x :Number, y :Str} -> Str`, so does `f (g {})` over a
parameter `g :(FN :{} -> :{y :Str})`: nothing says the record value `g` returns
names `x`. A field whose static type is `Never` never arrives, so the call is
`Never`. A callee the load knows only at most, such as a parameter of function
type, may bind a function admitting more. Its call is judged against the
function type it is declared at, and is at most its return. A callee whose
function type returns an erasing type makes the call [opaque](#erasing-types),
whatever the load knows of it. A callable with a slot binding a variable,
`TWICE` above, solves that variable from the field a record literal writes
there, which is written as a type as a keyworded argument there is, so under
`LET twice = FN EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = …`,
`twice {body = #(1 + 2), Ty = Number}` is exactly `Number`.

A quantified callee's group is solved as a keyworded use's is, each field
contributing as an argument does, so `pair {x = a, y = b}` under
`FN FOR ALL #[Elt] :{x :Elt, y :Elt} -> :(LIST OF Elt)` is exactly
`LIST OF (Number | Str)` over the parameters above. The unit record keeps the
solution by the argument's site, a type per type parameter in symbol order,
closed or written over names, and the call hands it to the frame. The judge
refuses the load where a contribution the load knows —
closed, or holding a lexical variable — does not fit its parameter, or where
the solve over them has no solution, each where a run reproduces the solve:
under `FN FOR ALL #{Elt: Number} :{x :Elt} -> Elt`, `only {x = a}` over
`a :(Number | Str)` refuses the load, and so does `first {y = m}` under
`FN FOR ALL #[Elt] :{y :(LIST OF Elt)} -> Type` over
`m :((LIST OF Outer) | Null)`, whose member `Null` fails at every binding. A
record literal's field that is an instance site is wanted at its slot, read
through the group the other fields solve, as an [instance site](#static-types)
is. The call is exact at its return where its callee is unquantified, or where
the solve is reproducible over exact contributions, as a keyworded one is. A
call by name and
its keyworded twin over one class therefore load, refuse or return alike, and a
call by name is blind to the order its argument record's fields are written in.

**A component.** The members of a component of value binders are typed against
one another's seeds, so no member's static type depends on the order they are
typed in. A callable member is its declared type first, which reads no fellow.
Every other member is then seeded — at its annotation as a retype to it reads,
at most `Module` for a `MODULE` or `GROUP` body, else `[Never, Any]` — and a
fellow mentioned while the component is typed, in its own statements or a block
or `MODULE` or `GROUP` body they run inline, reads that seed and waits on
nothing the fellow reads; each member's type is written once every member is
typed. A callable body nested in a member is typed after the component and
reads the fellow's own type. So in `LET a = {next = b, v = x}` and
`LET b = {next = a, v = 1}`, `b` is typed over `a`'s seed alone.

**What a rule asks and records.** A rule types its operands by asking for their
types, asks each judgement through one door
([`judge`](../elaborate/judge.rs)), and returns its own type. A judgement that
holds at every binding leaves nothing. A check over `FOR ALL` names alone that
does not hold at every binding refuses the load, so none is left to a binding.
Any other judgement, such as which candidate a use runs or a check over a
`:Type` parameter, is kept in the
[question](../build/README.md#stored-questions) the rule leaves in the graph,
which takes its reads from what its asks mention, so no rule says what a fact
waits on. A rule holds no writer and never asks which store it runs over
([`tests::boundary`](tests/boundary.rs)).

A run-bound type name is the [derived name](../build/README.md#derived-names)
decided on the kind its binding has, a type value of that kind, so it is one
type at load and under every binding; a module binder is the binder itself,
every read of which is a read of its content. A read that crosses a capture into
a quote's code is a read of the capture as its giver says, and one ending at a
hole reads no name, since no frame binds it
([the giver](../../design/binding-graph.md#which-bind-site-owns-a-question)). A path
class is a name of the graph, whose content the reader's own path gives it, so
reordering a body's independent statements changes no question.

What the pass fixes rests in the unit records off the shape, which the call
reads through [`LoadFacts`](../scope/README.md#load-time-types).
Inside a quote's code a refusal is kept in the code's closing record, and the
`EVAL` running it reports it. Debug builds check the load's
verdicts on every run: a finished value's carried type lies within its node's
static type — under its upper end read above its variables, and over its lower
end read below them, by the judge's own `lower_end_outside`, save that a
static type holding an opaque value states the type the program holds it at,
and is read at its upper end alone — and each argument
a call binds carries a type under its slot or parameter at the solution. Where
the load and the run make one judgment they call one function, so no net holds
two copies equal; the [narrowing law](#testing) holds a narrowed call to
selection over the full list.

### Erasing types

An **erasing** type is one `Value` lies under: `Any`, `Value`, `Value | Type`
and `Value | Code`. Written bare as a callable's slot type, its declared
return, an `EVAL`'s declared result or a `LET`'s annotation — in an `EXPR`, a
`FN` and a signature's keyworded head alike — it refuses the load, and so does
`Module` as a declared return or an `EVAL`'s result. The refusal names what to
write: a `FOR ALL` name for a slot, and for a return the static type the load
gives the body, where one can be written. A functor declares the signature its
module fits, pinned over its head's names: under
`SIG Boxed FOR ALL #[Sample] = #[(VAL sample :Sample)]`,
`EXPR FOR ALL #[Elem] #(BOX x :Elem) -> (Boxed WITH {Sample = Elem})`. A
callable generic over its result takes the type as a `:Type` parameter and
returns it, as `TWICE` does ([above](#static-types)), and is read only at the
head of a call. Inside a type an erasing type
stays — a record type's field, a container's element, a function type's
parameter or return, a `FOR ALL` bound and a signature's `VAL` member — and so
do a `:Module` slot and a `-> Code` return.

**Opaque values.** A retype to an erasing type closes to that type itself at
load, so an expression is **opaque** where its static type is exactly an
erasing type, its **erased type**: the point `[Any, Any]` for `Any`, never
`[Never, Any]`. That point is the type the program holds the value at, not a
bound on the type the value carries, which the run leaves as it is: a retype to
an erasing type re-stamps nothing, and `PRINT` shows what an opaque value
holds. A value the load knows nothing of is **unknown**, `[Never, Any]`, and is
not opaque. An expression is opaque where it is

- a read of a field, an element or a `VAL` member declared at an erasing type,
  as `box.p` over `box :{p :Any}` is;
- a call through a function type returning an erasing type, or a call whose
  `-> Ty` return is given one;
- a name bound to an opaque value; or,
- in a callee's instance, a slot or a field declared at a `FOR ALL` name the
  binding binds to an erasing type.

The load's static type for a part carries a mark naming the read that made it
opaque, `box.p` here, and each refusal below names that read.

**Held, never read.** An opaque value is held: bound by a `LET`; built into a
list, dict or record value, exactly its type with the erased type in the
value's place, so `[box.p]` is exactly `LIST OF Any`; written into a template's
brace or a list `JOIN` joins; printed; and passed or returned at a type that is
erasing under the call's binding — an erasing type, or a `FOR ALL` name bound
to one. Every other use refuses the load: a field or member read off it, an
application of it, an `==` over it, a `MATCH … WITH` guard over it, a `:!` over
it, and passing, annotating or returning it at any other type — a `FOR ALL`
name an earlier priority class solved to a type that is not erasing, and a
return whose name a binding narrows, among them. A module read out of an `Any`
field is opaque as any value is, so narrowing it to a signature is refused.

**How the load decides.** An opaque value is exact at its erased type, so
the doors the load already uses decide most uses.
A slot at `Number` is *never* over it, since its lower end `Any` lies
outside `Number`: a keyworded use left with no candidate refuses as
`ShapeError::NoAdmittingCandidate`, a call by name as
`ShapeError::CallNeverSatisfied`, and a return and an annotation as
`ShapeError::ReturnNeverSatisfied` and `ShapeError::AnnotationNeverSatisfied`.
A slot that is a bare `FOR ALL` name is *always* over it, its name solved to
exactly the erased type, so a selection keeps a generic candidate that admits
it. Four uses are refused outright, as a read of an opaque value naming the
read: an application and a `:!`, whose opacity is asked before their other
checks, an `==`, which admits `Any` as `PRINT` does, and a `MATCH … WITH` guard.
Where a binding may make a value opaque, its site's stored question
asks whether it is, so an annotation, a return and a use no candidate admits
name the read under that binding as a fresh load with it declared does.

**An instance under an erasing binding.** A callee's instance under a binding
that binds a `FOR ALL` name to an erasing type re-decides its stored site
questions with that binding written in, and refuses where they refuse, located
in the body with the call beneath it. Under

```koan
EXPR FOR ALL #[Elt] #(SIZEOR x :Elt) -> Number = #(
  MATCH x WITH #{Number: (it), _: (0)}
)
EXPR #(RELAY box :{p :Any}) -> Number = #(SIZEOR box.p)
```

`RELAY` is refused at load in `SIZEOR`'s body: under `Elt = Any`, the guard
would read what the program chose to hide. A name with a bound takes no opaque
value in the first place, since `Any` lies outside the bound: under
`EXPR FOR ALL #{Elt: Number} #(TOTAL x :Elt) -> Number`, `TOTAL box.p` is
refused at the call.

### Paths

A **path** reads a type member through a module-valued expression —
`m.Carrier`, `p.inner.Carrier`, `(MAKESET ints).Set` — as the
[module design](../../design/modules.md#carriers-and-paths) has it. The type
half types each path a shape spells as a
[path variable](../elaborate/README.md#the-type-channel-at-load), and the pass
resolves each one when a rule asks for it, refusing one met while it is itself
being resolved. Each path resolves off the **content tree** of the module its
root names, walked through its member chain:

- **closed**, where the load knows that module's signature exactly — the
  root's exact static type, or a closed opaque view's — and reads the path off
  it as the run does (`elaborate::path_binding`), where the root's declared
  application pins the label, or where the member is a type a body binds
  closed. The path is that type — under a pin, the pin, which *fits* solves the
  label to at every run;
- the **pin** of the root's static type, where that type is exactly an
  application pinning the label (through the member chain) at a closed type or
  a path variable: that type, or that variable's class, since every run binds
  the root to that very application. So a path written over `LET m = (g :! Counter)` is the class `m`
  is [pinned at](#static-types), one type with `m.zero`;
- otherwise a **class**: the paths read at the same label, through the same
  declared application, off trees
  [`same_as`](../scope/README.md#load-time-types) its own. The declared
  application is the root's declared type walked through the member chain: a
  parameter's, an annotated binder's, or the pinned application an
  unannotated binder is exact at, so over `LET o = (g :! Outer)` a written
  `:(o.inner.Carrier)` is the class `ECHO o.inner` solves against; where that
  type is a `FOR ALL` name, it is the name's bound (below). A class's variable
  is a lattice variable of its own kind, named by a digest of that content, so
  every pass names a class alike whatever it resolved before; a path whose tree
  holds a leaf no binder names is read through its root binder, in the class
  of the path through that binder, as a parameter's path is, and written in
  place it is alone in its class. A path whose tree reads no name at all, off a
  module the load does not know, as a functor's view of a closed module is, is
  read through its root binder too, since no binding of names would close it.
  Paths of one class are
  one type, so a call solving one variable from two of them is *always*; paths
  of two classes are *maybe*; carriers over two different closed trees are
  *never*.

**A root declared at a `FOR ALL` name.** A path whose root is declared at a
`FOR ALL` name, `m.Carrier` over `m :Outer` under `#{Outer: Counter}`, is read
through the name's bound: it is what the module a binding passes fits the bound
at, as [the module design](../../design/modules.md#carriers-and-paths) has it.
A bound pinning the label gives the pin, closed at load. A bound declaring the
label a manifest member gives that member's type, which the path reads off the
module's own member, since every module fitting the bound binds it so. A bound
leaving the label an unpinned head parameter gives a class read through the
bound, which each binding closes to what *fits* solves the label to
(`elaborate::path_binding`), and where the binding is a union of module types,
to the union of what each gives. A bound declaring the label neither way
refuses the load as `NoSuchMember`, naming the label, since no binding's module
has it. So this prints `0`:

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
LET NumCounter = (Counter WITH {Carrier = Number})
MODULE ints = ((LET zero = 0))
EXPR FOR ALL #{Outer: NumCounter} #(WRAP m :Outer) -> Number = #(
  LET z :(m.Carrier) = m.zero
  z
)
PRINT (WRAP ints)
```

and under `#{Outer: Module}` a body's `LET z :(m.Carrier) = 1` refuses the
load. A head's read of a parameter declared at an enclosing body's `FOR ALL`
name, `-> elem.Carrier` under `INNER elem :Outer` in `WRAP`'s body, is no path:
it is the [derived name](../build/README.md#derived-names) of the rule
`PathThrough` over `Outer` and its bound, `(MEMBER Carrier OF Outer)`, which
reads that path through the bound under each binding of `Outer`, its ends
`[Never, Any]` at load, so the nested head is not quantified
([a head reading its parameters](../elaborate/README.md#a-head-reading-its-parameters)).

A path entry is named along its chain by its spelling or its content: a path
a type spells by the level the shape numbers it at, and one the pass mints —
to pin a module's type, or to root a class's variable — by a digest of its
root, member chain, label and application. So a chain's path table opens
empty.

Every fact the type half fixes reads a path through its resolution, a type
binder over a path among them: closed where the resolution is closed. A path in
a type expression through a module built in place that does not resolve closed
refuses the load as `ShapeError::OpenPathInType`:

```text
this type reads a member of a module built by a call written in place, and a call in a type is never made; bind the call with `LET` to name its type
```

**Content trees.** The load reads a module-valued expression's tree as the
[module design](../../design/modules.md#the-load-and-the-run) tables it. A
tree's parts are names of the binding graph, each answered once under a view
however many sites read it, so a module binder read from many sites lays its
body once. No module is in a [cycle](../scope/README.md#visibility). A part held
in place reads as one tree whoever reads it: its holder is read off the text —
the `LET` binder binding it whole, else the part itself. A call **unfolds**
where the load knows its callee: a keyworded use selected at one registration,
or a call by name of a closure. Its tree is the callee's **summary** — the tree
of its body's last statement, its parameters, its type parameters and its
captures names — read under the view the call passes
([a call unfolds](../../design/modules.md#a-call-unfolds)). A callee that recurs through
the call gives the one type its recursion hands round, or its declared type
([recursion](../build/README.md#recursion)), so what a call gives does
not turn on declaration order. Wherever the run retypes a knot
member — a `:!`, an annotated binder, an unfolded call's parameter or return, a
member read — the tree is a **retype** of the member's tree at the type the
run stamps, digested as the run digests a header; where the load cannot say
what the run stamps, the retype keys the source at the declared type. Each `:|`
site at a closed signature records its view's tree in its unit record, keyed
on its underlying's tree and `from*`, what the fit solves over the
underlying, which `LoadFacts::view_tree` reads back; a view of a view the
load sees whose source it shows a part of is refused at load.

**Where the run reads a path.** No value carries a path variable, and the run
resolves none: a path a frame reads is decided closed at the load, or is a
class whose variable the frame's binding closes, by
[module substitution](graph/README.md#the-domain) over the class's recipe,
once its root's binding is known. A law holds the run's read door never to
yield a rigid fact: every fact a frame reads is closed at the load or under
the frame's binding
([what a frame binds](../build/README.md#what-a-frame-binds)). A class's **recipe** is the path
of the class that its own application and tree name; a path reading the class
off a pin of its root's application is an alias of it, whose application may
name the class itself, and is never its recipe. Module substitution tries
each path of the class rooted at a binder, off its root and then off the part
its chain reads, then any binder the binding binds whose content tree is the
class's tree, read at an empty chain: holders of one open tree are one module.
All give one type in a run, so the first the binding answers stands, and which
path of a class the lay keeps as its recipe changes no answer. An alias read
through an application is tried through the signature alone, its pins dropped,
or through the meet of its parts' signatures, since a pin may name the class;
the type its binder carries holds the pins already. Module substitution closes a
class off the module the recipe's tree shows: a bound leaf's module by the type
its binder carries under the binding, read through the leaf's chain; a retype's
restamp target over what its source shows, so a header hiding a pin,
`(mb :! Outer)` under `SIG Outer = #[(VAL inner :Shaped)]`, shows the pin `mb`'s
member carries. A retype to a meet with a part leaving a head parameter open
shows no type where its source shows none: a path read through such a meet is
the parameter's bound, and the module may carry less. A closed tree shows its
own signature, which the load reads too, so a path through a closed tree is
closed at load. The load keeps a closed retype at a
header pinning every head parameter, and reads a retype of a body whose binder
is typed as the type it carries through a leaf on that binder, which the run
binds at its statement. Where no binding of names shows the signature of the
module a path reads — under any number of retypes, a `MODULE` body typed over
what it captures, a member of what a binder holds, whose signature the binder's
type may leave open, or a tree not closed that is neither a body nor a leaf on a
binder — the path names its root binder: the frame binds the root and its
parts at its statement, and the path is read off what it holds.

A path through a value that is neither a module nor a type value, such as
`:(b.Kind)` over `b :Number`, refuses the load where it is written:
`Number has no member Kind`.

A path whose root holds, at every run, a signature declaring no such member
refuses the load as `NoSuchMember`. Where that signature is written over the
names a binding gives, its bound is what the body may read: this is refused
where it is written, since a `Module` declares no members, and loads where
`Elt` is bounded by a signature with a head parameter `Missing`. Declared
`m :Module`, it loads, and each call passing a module without a `Missing` is
refused:

```koan
EXPR FOR ALL #{Elt: Module} #(MISSING m :Elt) -> Number = #(
  LET Ks = :(m.Missing)
  1)
```

A path adds no capture to the body spelling it. A class is **reachable** from a
shape by its content alone: where any shape on the chain the reading shape sits
on resolved a path of the class, since a binding gives the class one type for
them all. Which binder holds the module changes no question. A use records the
class's variable by the class alone. A path through a record's field is rooted at the binder holding the
record value, and is read through the field as through a module's member. A
static type read across a callable or module boundary reads each path variable
whose class is not reachable through its bounds, its upper end from above and
its lower end from below.

**Pins are stored.** A value the run retypes by its fit is typed at its
application [pinned at its paths](#static-types), and a member read over an
operand still at most an unpinned application, a name chain or one written in
place, pins it the same way while it reads the member (`elaborate::applied_member`), so the
two read one class. The lattice reads a pin over a variable through its bounds
by [a rule of its own](../../lattice/src/types/solving.md#substitute-then-ask),
so such a type read through its bounds is still an upper end.

**Closed views at load.** At a `:|` site over a closed tree the load calls the
view door's type half,
[`exposure`](../knot/module/README.md#the-view-door), into the root's
registry: each carrier and the view's signature, `from*` over the underlying,
each member's declared type under either side and the types of each nested
module's view, at any depth. A view's members are its underlying's, so what a
module carries is read off the underlying's tree: a `MODULE` body's exact
signature; a closed retype's, the type the load computed for it; and a module a
frame binds, by the signature its frame recorded beside its digest. A list's or
dict's cells of several signatures are read one by one. A view is built over a
module that is no view itself, so the load never reads a member a view rebuilt.
It lays nothing for a view over an open tree, since its source or its fit is
unknown, so a chain of views, open or closed, reads each link once. A `:|` fits
its source once, and two sources of one content share a fit but not a tree. The
one fit that keys the tree also gives what a closed view binds. Where no tree
shows a member — one written in a container literal, bound to a parameter or
returned by a call the load does not unfold — its exact type stands for it
([how far a value is followed](../../design/modules.md#how-far-a-value-is-followed)).
A member declared at an application fixing each parameter of its signature is
read as if it carried that application, its own members at their declared
types under the pins. A type says neither whether a module is a view nor what
its content is, but a nested slot whose application pins every parameter views
any module alike: there the load lays the nested view of a module it knows by
its type alone (`pinned_view`). A slot leaving a parameter unpinned, or one
whose sides read alike but that hands out a module at a signature leaving a
parameter of its own unpinned, is laid over a module whose tree the load sees
through the nested view tree a member read builds (`nested_view_tree`); over
any other module it is viewed at run, since its carrier is keyed on content
the load does not see. A member read through a closed view's tree is the
member as the run's view builds it: the underlying's member retyped where the
run carries it, else that nested view tree retyped to the slot's type, its
digest the run's nested view's ([`trees.rs`](graph/trees.rs) `view_member`). An exact `:!` of a module lays each declared
type a member read through it reads (`lay_carried`). The run's view door then
interns none of the types of a view the load laid, and asserts in debug builds
that the closed tree's digest is the view's; the load asserts that what the
tree shows the operand carries is its exact static type, where it has both.

### Body classes

The load classes every frame body — the program, a callable, a quote's code,
counted with the blocks and module bodies it runs — **sealed** or **porous**
([type tiers](../../design/type-tiers.md#two-classes-of-body)): porous where a
porous value leaves it at a porous slot, at its return or as an argument of a
call into a frame. A value that holds nothing the body minted is no exit there:
one at a site that is not porous; one the body received — a parameter, a
capture or a `LET` bound bare to one, named bare, or a member of one read
through the builtin `ATTR`; a record
literal written in place whose every field holds nothing minted; or a module
whose content tree ([paths](#paths)) reaches no view, no closure, no module body
holding a minting site and no leaf but a value the body received
(`holds_nothing_minted`). A sealed callable or quote's code that mints at run
**caches**: its types live in a scratch tier
([where each body interns](../../design/type-tiers.md#where-each-body-interns)).
A `:|` over a closed content tree mints nothing at run, since the load laid its
types in the root.

Each body's closing record says whether its frame caches, as its class says
([the store](../build/README.md#the-store)). Whether a body escapes is a text
fact of its shape, read off the shape table
([`tails`](../scope/shapes/tails.rs)): a callable whose name is read as a value,
or which is born in a `MODULE` or `GROUP` body or written in place, **escapes**,
since a frame of it may be born from anywhere.

**Digest memos.** The shape places the memos a content digest is kept in
([`memos`](../scope/shapes/memos.rs)), off the text. At a `:|` over a module
binder read bare, each capture the module's content composes that its body
read from a slot of the view's activation chain marks that slot **digested**,
and the shape records the capture beside the slot's coordinate from the view;
the run's `:|` fills the module's content from those slots' memos, filling an
empty one from the capture. A call by name or a keyworded use that passes a
digested slot bare records the hand-off, by field or by position, and the run
hands the filled memo to the callee's parameter at the frame's birth. Every
hand-off is found, whatever order the calls and views are written in.

## Matching

A `MATCH`'s arms are a dict of quotes, guards to blocks, so their written order
says nothing: the run takes the unique most specific arm whose guard admits the
scrutinee, as [selection](#selection) takes a candidate. A guard
([`Guard`](../scope/shape.rs)) is a type or a scalar literal under
`MATCH … WITH`, a variant's label under `MATCH … UNDER`, or `_`. A type guard
admits a value its type satisfies; a value guard — a number, a string, `true`,
`false` or `null` — a value `==` to it, so a tagged value matches none; a label
a value of the variant it names of the union clause
([a union's variants](../elaborate/README.md#a-unions-variants)); and `_`
anything under `WITH`, and under `UNDER` any value under the union. A value
guard outranks every type guard, a type guard outranks another it lies
strictly under, labels never outrank, since their variants are disjoint, and
`_` ranks below every guarded arm: [`guard_outranks`](select.rs), which the
load's ranking and the run's both read.

**`it` is the scrutinee retyped to its guard**, as a parameter is to its
declared type: at a type guard's type, at a value guard's scalar type, which
the scrutinee already carries, and under a label the variant's payload retyped
to the variant's representation. A clause that is a family with nothing
applied, as `UNDER Option` is, names the family alone, and the representation
is read off the application the label reads in the upper end of the
scrutinee's static type: that end itself, or its member the label names where
it is a union of applications. `it` is exact only where the lower end is that
same application, since a lower end bounds the application a scrutinee carries
and not its payload: over `o` from `LET o = (Option.Some 2)`, exactly
`Some {Elem = Number}`, `Some`'s `it` is exactly `Number`, and over
`r :(Result {Ok = Okay, Error = Bad})` under `FOR ALL` names, `Ok`'s is at
most `Okay`. A scrutinee whose static type erased the
payload, as a slot `r :Result` does, or one the load knows nothing of, reads
it at the family's bounds, [opaque](#erasing-types). A clause written as an
application types `it` at the application's payload. Under `_` it is the
scrutinee unchanged —
under `UNDER`, its payload — at most the union of the representations of the
variants no label names. The load types each arm as a block entered with its
`it` at that interval, which it also keeps at the arm's site, and the run
re-stamps `it` at the type the load closed: under a bare family clause read
off an application, at the representation of the application the scrutinee
carries.

**The load narrows the arms** against the scrutinee's static type, as
[static selection](#selection) narrows a keyworded use's candidates. Each arm's verdict
is *never* where its guard can admit no value of that type — it meets the upper
end at `Never`, or the lower end, which every type the scrutinee carries lies
above, lies outside it — *always* where it admits every one — a value guard
never does — and *maybe* otherwise. A *never* arm is dropped, not refused, since
coverage forces arms a narrow scrutinee never reaches; a *maybe* arm an
*always* guarded one outranks is dropped where every guard is closed, and `_`
beside an *always* guarded arm. The arms **cover** the scrutinee: each member of
its static type has an arm that admits it, or a `MATCH … WITH` has `_`, and one
that does not is refused, naming the member left over. Under `UNDER` the labels
and `_` cover the clause's union alone, so the scrutinee's static type lies under
that union, or the `MATCH` is refused. Arms that all always admit
with none ranking first refuse the load too. A `MATCH … WITH` guard over an
[opaque](#erasing-types) scrutinee refuses the load, naming the read that made
it opaque, since a guard would narrow what the program erased. Where every arm left always
admits, the one they rank first is recorded as the arm the run takes. A `MATCH`
has at most sixty-four arms, its `_` among them, since its stored question keeps
a bit per arm: one with more refuses the load in words that name the limit.
Where every guard is closed, the ranking is laid as an elimination table. A
guard over a `FOR ALL` name ranks in each binding's instance, off the guards
themselves ([`first_ranked`](select.rs)), since its relation to another guard need not
hold under every binding. The unit
record's entry, [`Arms`](../scope/typed.rs), is keyed by the `MATCH`'s site.

**A `MATCH`'s static type** spans its kept arms': the chosen arm's where the
load chose one, and otherwise the plain union of their upper ends over the
lattice meet of their lower ends where every one is closed, `Never` below
otherwise. A `MATCH` declares no result; a
reader who wants one checked ascribes it, `(MATCH …) :! Str`.

**At the run** ([`matched`](evaluate.rs)) the scrutinee is evaluated and
[`select::arm`](select.rs) picks the arm the load or the frame's instance chose,
else tests the value and takes the arm laid for what it finds: of the kept arms
that admit it, the one ranked first, else `_`. Coverage leaves no value without
an arm. The load's refusal and
an `EVAL`'s are worded by one formatter, [`arm_refused`](../scope/shape.rs).
**`it` is held where its scrutinee rests**: as a restamp of the scrutinee's kept
part, or, under a label, that part with a payload segment appended
([kept and held values](../scheduler/README.md#kept-and-held-values)). The
arm's block keeps it in a chain beside the arms around it,
[`ArmKept`](../program/bundle.rs), so a name read of `it` is held as a frame's
binder is. An arm whose `MATCH` is in tail position — at the root of its body's
last statement, which binds nothing, in a tail body — runs as a block in tail
position, owing the frame's contract, so a recursion through tail arms holds a
constant number of cells ([tails](#tails-under-a-contract)); any other arm's
value finishes the `MATCH`'s evaluation.

## Tails under a contract

An evaluation in a frame's [tail position](../program/README.md#frames-contracts-and-tails)
owes the frame's [`Contract`](../program/record.rs). When it selects a
registration whose declared return, substituted by the call's solution,
satisfies the contract and drops no retype — it is one type with the frame's
return, or the frame's return re-stamps nothing — or calls a
function by name whose return does so, the one answer
[`Contract::kept_by`](../program/record.rs) gives both, the frame's cell tails
into the callee's frame rather than spawning it, handing it the hop table that
counts the frame this hop replaces, for the trace a fault prints
([`Owed`](../program/README.md#frames-contracts-and-tails)). The callee's
frame owes its own contract, so a call in tail position yields what the same
call bound to a name and returned yields, and since the returns around a
recursion's loop are one type, a keyworded self-call in tail position holds a
constant number of cells however deep it recurses. A frame called through a
type showing a return other than its own never tails, since it owes that
return's retype at its end. A tail `MATCH` arm's last
statement is one of its callable's tail statements: the arm's block runs in
tail position, owing the frame's contract, and the arm's tail call hops as the
callable's own would, its route recorded and its return read off the callable that owns it.
The load records each
callable's tail call's **route**: per candidate, whether it keeps the frame's
contract, where the frame's return and the candidate are closed and the load's
static types decide each part of the rule — the return's fit (`Fits`), the two
returns one type (`Same`), and the frame's return re-stamping nothing, read off
its recorded restamp — and whether
the call hops into the frame's own body, a self tail edge of a body whose name
does not escape. Where a binding decides a part of the rule, the route is part
of the use's question, and each instance answers it. The run reads the route
only in a frame that may tail at all.

Every call lays a [skeleton](../program/README.md#frames-contracts-and-tails)
beside its birth, naming each argument held beside a kept part and the callee
through the kept part it was read through — a spread candidate's function
stays bare — so the callee's frame keeps each value where it rests, and a
hop's successor builds its own argument record over values crossed from
there. A call by name gathers a record literal's fields as parts of the call
itself, so each field is handed on through its own kept part. The evaluation
asks each argument part of the frame body's
[threaded set](../scope/README.md#the-threaded-set) with `Use::Threads`, so
what the frame built and hands on is built in the loop's cell, and a tail
marks those arguments threaded in the skeleton. Any other value it finishes
with is delivered to the frame's runner, which holds it to the contract at the
frame's end: retyped to the callee's own return, which the load checked the body
against, then, where the frame was called through a wider type than its
own, retyped to the return that type shows. A call through
a view's barrier never tails: its value crosses the barrier where its frame
ends.

## Running code

`EVAL <code> -> <Type>` asks the program's `EVAL` door for a frame running the
code over what the `EVAL` offers: each name its operand's `NEEDING` list
names, read where the `EVAL` is written, and each bucket key as the list of
functions a use at the key written there would list, builtins included. A
written quote's types and its overlap check were fixed where the program
loaded, the quote's code included; code composed at run time has them in its
composition, found by the code's syntax digest; and the facts waiting on a
`$` name or a `\` mark are decided at the frame's entry, in its activation,
an overlap among them included. A refusal — an overlap, the code shape's own
error or its typing refusal, an unbound name or a required keyworded hole, a
result that does not satisfy `<Type>` — is a fault, raised before any of the
code runs, or, under `EXCEPT`, the value its block is entered on
([catching](#catching)).

**Which refusal the entry makes.** Where the load or the composition already
knows several — a typing refusal, an overlap, a name nothing binds — the entry
refuses for the one the code's own syntax writes first (`BodyShape::place`): a
part spliced in from another quote counts where it was spliced, and a bare name
among a list, dict or record literal's items where the literal starts. Of
several typing refusals, or several overlaps, the one among them is the one
written first, as for a program's own text. A refusal only a binding decides —
of a `$` name's value, or the declared result — comes after all of those,
wherever it is written. Code that cannot be built reports the error in how it
is written alone, since none of its names are resolved.

The frame owes `<Type>` — the type the type part denotes, read as an
ascription's is — as a called frame owes its return: its value is retyped to
it, and a tail in the code hops as a called frame's
does ([tails](#tails-under-a-contract)). Code whose result does not satisfy
`<Type>` is refused at the entry, before any of it runs. Where no `EXCEPT` takes
a refusal, it is the load's where the load traces the `EVAL` to a written quote,
and otherwise a fault.

## Errors

A refusal while a program runs is a [fault](../program/README.md#faults-and-output):
one of a closed set of kinds, each carrying the fields its message renders
from, and it ends the program with `error: <message>` and its trace: no
expression shape catches a fault raised as code runs
([catching](#catching)). The kinds and their wording are
[`scope`'s](../scope/README.md#faults), beside the load's refusals. Each is a
refusal the load makes of the program's own text, located at `path:line:col`,
and one an `EVAL`'s entry makes of its code, where it is a fault unless an
`EXCEPT` takes it:

| Situation | Message |
|---|---|
| no admitting candidate | ``no overload of `_ + _` admits (Str, Number)`` |
| an ambiguity | ``ambiguous call of `PICK _`: 2 overloads admit (Number) and none ranks first`` |
| a missing field | `:{x :Number y :Str} has no field z` |
| a missing union member | `:(Some \| None) has no member Many` |
| an incomparable `==` | `<T> and <U> cannot be compared` |
| `ATTR` over a module lacking the member | `SIG (pi: Number) has no member tau` |
| a quantified member read with no instance, at a read no selection owns | `member pick is quantified, and no type was known to instantiate it at` |
| a quantified member behind a barrier read off a call's head | `member pick is quantified behind its view's barrier, and is read only at a call's head` |
| `:!` over a value that misses its type | `:(LIST OF :(Number \| Str)) does not satisfy its ascription :(LIST OF Number)` |
| a module that does not fit its signature | `SIG (other: Number) does not satisfy its ascription SIG (label: Str)` |
| `:\|` over a value that is no module | `Number is no module to ascribe` |
| a module ascribed what is no signature | `Number is no signature` |
| a member that cannot take its view's type | `member zero cannot take its view's type: its value does not satisfy Number` |
| `EVAL` over a value that is no code | `` Number is not code for `EVAL` to run `` |
| a `USING` ranking | `MOVE _ TO _ is ranked two ways` |
| a dict key that is no scalar | `:(LIST OF Number) cannot be a dict key` |
| a spread of what is no list | `` `..` spreads a list, and Number is none `` |
| a read by what is neither an index nor a slice record | ``:(LIST OF Number) is read by a `Number` or by a slice record naming `from` or `to` as `Number`s, not by :{x :Number}`` |
| no `MATCH` arm admitting | ``no arm of `MATCH … UNDER Maybe` admits Number`` |
| two `MATCH` arms admitting, none ranking first | ``ambiguous `MATCH`: 2 arms admit Number and none ranks first`` |
| a node with no reading | `nothing evaluates <node>` |

A refusal a layer below renders keeps its own wording: a construction misfit
(`Some cannot wrap Str: its representation is Number`), a return miss, misnamed
arguments, an argument a call by name does not fit
(`:(FN :{x :Number} -> Str) cannot be called with :{x :Str}`), an unsolvable
group, a callee that is no function, a type expression that does not
elaborate, and an `EVAL`'s refusal.

Outside an `EVAL` no type is left to the run, so a program that loads raises
none of these. A refused selection and a refused view are worded by one
formatter each, `selection_refused` and `view_refused` in
[`scope`](../scope/shape.rs), the load naming a no-overload miss candidate by
candidate ([static types](#static-types)).

## Catching

`EVAL <code> -> <Type> EXCEPT #(<block>)` is the one place a refusal becomes a
koan value. What its block takes is the refusal the frame's entry makes of the
code itself ([running code](#running-code)): an unbound name or a `\` name the
`EVAL` does not offer, a required keyworded hole left unfilled, an overlap,
the code shape's own error, its typing refusal or a result that does not
satisfy the `EVAL`'s `<Type>`. The entry decides it before
any of the code runs, so a block that runs knows the code printed, bound and
called nothing. Where the entry refuses nothing, the `EVAL` runs as one
written without `EXCEPT` does, and a fault raised once its code runs — in the
code or in a call beneath it — is not the block's: it stops the program as
any fault does.

**The value is a `Fault`**, a builtin nominal over the record type
`:{message :Str, kind :Str, file :Str, span :{path :(LIST OF Number), from :Number, to :Number}}`,
its fields read as any nominal's over a record type are. `message` is the text
the refusal prints after `error: ` where no block takes it, less the source
position some refusals lead with, and `file` is the path of the source file
the refused part was written in, as that position spells it. `kind` is a `Str`
naming the refusal's class, one of a small closed set:

| `kind` | The entry refused |
|---|---|
| `Unbound` | a name nothing binds, or a `\` name the `EVAL` does not offer |
| `Unfilled` | a required keyworded hole no `USING` filled |
| `Overlap` | registrations the entry brings together that overlap |
| `Shape` | code written wrong: the code shape's own error |
| `Type` | code that does not type: any typing refusal but the next |
| `Returned` | a result that does not satisfy the declared return |

`span` locates the refusal in the code the `EVAL` was handed, addressed as a
read addresses code ([what dispatch runs](#what-dispatch-runs)): `path` lists
the zero-based index to read at each level, outermost first, a group part read
as the node it wraps, and `from` and `to` slice the code reached, `to`
excluded. It is a slice record, so the code applied to it reads the code it
locates: in `#((PRINT "inside") (PRINT (4 + missing)))` the unbound `missing`
lies at `{path = [1, 1], from = 2, to = 3}`. A read descends groups alone, not
a list, dict or record literal, a nested quote, a type expression, a marked use
or a template, so a refusal inside one is located at that part. Where composed
code splices one code value at two places, `span` names the copy written first
(for a rebind or a repeated guard, the second). A `Fault` holds no value the refusal met and no trace, since nothing
ran between the refusal and the `EVAL`.

**The block runs in the `EVAL`'s place**, as a block entered on `it`, a name
bound in it local to it, and its value is the expression's.

**At load** the block is typed as a block entered with `it` exactly at
`Fault`, and the expression's static type spans the `EVAL`'s and the block's,
as a `MATCH`'s spans its arms'. An `EVAL … EXCEPT` declares no result of its
own beyond the `EVAL`'s `<Type>`; a reader who wants the whole held to one
type ascribes it.

## The overlap check

A user overload may not take operands a builtin overload at its key already
takes, since the builtin would win every such call and the overload would be
dead there. [`check::overlap`](check.rs) runs where a registration is typed:
at load, as a fact of the unit binding the registration — a stored question each
instance answers where the shape is rigid — over every body short of a quote's
code, and over a quote's code once its units close, recorded for the `EVAL`
that runs it to report; composed code's is its composition's, and one a `$`
name's binding closes is checked in the `EVAL` frame's activation. It reads each
registration's
[load-time](../elaborate/README.md#the-type-channel-at-load) expression shape: a
closed one at a key with builtin overloads — whatever declared
types its signature names, so an alias of `Number` is checked as `Number` is —
overlaps a builtin overload whose operands are not all `Any` when every slot pair
meets above `Never`, which refuses the shape (`ShapeError::Overlaps`). A
quantified one is checked too, instantiated at its group's bounds, a binding
within them at which the builtin would win every call the two share: beside
the builtin `+`, `EXPR FOR ALL #[Elt] #(x :Elt + y :Elt) -> Str` refuses the
load, while `EXPR FOR ALL #{Elt: Str} #(x :Elt - y :Elt) -> Str` loads beside
the builtin `-` over `Number`. A registration that still holds a lexical
variable there stores its question as a rigid one does. A registration whose
shape is unknown is never checked, nor is a
`USING … SCOPE` block's surfaced head, which births no callable: the definition
answering it is the module's own, checked where the module is built. A
registration a builtin beats at some operand type is simply never selected there — nothing reports it, since
koan has no warning channel ([unplanned work](../../roadmap/features/README.md#unplanned-work)).

## The import rule

Outside `#[cfg(test)]` this module names `crate::builtin_image`,
`crate::elaborate`, `crate::knot`, `crate::memory`, `crate::parse`,
`crate::program`, `crate::scheduler`,
`crate::scope`, `crate::symbols`, `crate::type_lattice` and `crate::values`;
[`tests::boundary`](tests/boundary.rs) reads the source to hold it there,
and holds the typing rules to asking a judgement only through a door and to
reaching no store.

## Testing

The suites load whole programs under `Koan` and read back what they wrote to
either sink, one line per write ([tests.rs](tests.rs)):
[reads](tests/reads.rs) — the builtin `Result`, an index, a slice forward and
backward with each bound's `Error` in order, a dict lookup, the load's typing
from both ends of a head and its refusals, a head typed by a variable bounded
by a list or a dict, or by a field of one, read through its projections, and
one no bound makes a container routing by name at run, `LENGTH`, a list read through
its knot, a flat string read in one scan of its bytes, and code read by its
parts as unbuilt code, typed as code at load and crossing its frame flat;
[splicing](tests/splicing.rs) — `$..` at statement and part level, one line or
several, each element keeping its bindings, a quote part beside a splice bound
where it is written, the load's and the birth's refusals, the depth limit,
a loop growing code in O(n log n) region bytes, `BUILD` and the unbuilt type,
`USING`'s filled marks surviving a splice and never rebound, and a `USING`
filling code that does not type and leaving code written wrong;
[literal splices](tests/literal_splices.rs) — a splice in a group a list, dict
or record literal's element or a template's brace holds, or in a written arm in
`#{…}`, composing as in a paren group at its level, with its bindings, under
the load's and the birth's refusals and the depth limit, and refused anywhere
under a marked use; [spreads](tests/spreads.rs) — a spread literal's elements and static
type, a spread refused at load and faulting at run, a quote spreading a
list unequal to one holding it, a recursive list spreading lists from outside
its group and fellow members, a spread cycle and a spread of no list refusing
the group, and a recursive list's view crossing out of its frame;
[templates](tests/templates.rs) — rendered and kept braces, a consumer selecting
on the kept values' types, the load typing a template as `Str` or its record
type, a brace's names read where the template is, a quoted template filled by
`USING`, a template read and keyed as its string, and `JOIN` with and without
`BY`; [selection](tests/selection.rs) — every ranking example, ambiguity within and
across scopes at load and at run, the no-overload miss at load and at run, fall-through, builtin
tie-wins, shadowed `==` and `PRINT`, the overlap refusal at load and at `EVAL`,
and a quantified candidate that may admit whose carried solve fails;
[statics](tests/statics.rs) — the static type of each kind of node and binder,
a capture along a chain, a generic call by keyword, verdicts leaving one,
several and no candidate, the load refusals in a program, an uncalled body and
a quote's code, an `EVAL` whose traced code can never meet its declared return,
an argument that never arrives, each call of a quantified function typed by its
own arguments, a `USING … SCOPE` block's surfaced heads typed through the
ascription's pins, a wider signature *always* at a narrower one's slot and
outranking it, a component's members typed alike whatever their order —
an annotated fellow read at its annotation, a fellow's callable body reading
the fellow's own type — a lexical variable's field and `FROM` at its
projection, checked at its bound, and the laws that reordering independent declarations,
or independent statements of a callable's body, changes no fact and no
frontier, its names and marks alike, over draws reading two paths of one class; [constructions](tests/constructions.rs) — a
construction's static type: a newtype's, a family's applied at its payload, and
a union variant's exactly what it builds however its head is spelled, a tag
projection through a variant's payload, an annotation at the union settled at
load, a generic call binding its name to the variant built and to a union only
through a declared type, variants at one name in written order refused, a list
of variants their join, and the laws that a construction is exact and a list of
constructions exact and order-blind; [types](tests/types.rs) — the walk's
[type half](../elaborate/README.md#testing);
[generic](tests/generic.rs) — generic code at load: a nested callable
substituted by level and agreeing with its load-time type where it is born, a
quote's code typing a use whose hole holds nothing at its builtin, a nested
group's parameters and return check, exact static types, crossings into and out of code read over
the encloser's names, a candidate over a variable outside code rigid in it, an
`EVAL`'s declared type, a
quantified candidate selected where its static solve is the call's, a
*maybe* an *always* outranks dropped, a use ranked at load and one ranked at the
call, returns read through a group's intervals, by keyword and by name, a
union in a group's parameter tried most specific member first, two tied members
both binding,
a solve over a list-bounded variable reading its element, and a bare slot
after the class that fixes its variable pointing nothing;
[rankings](tests/rankings.rs) — declarations, their idempotence, each
disagreement site, a ranking as part of the shape type, and a written-order
module failing a ranked signature member; [programs](tests/programs.rs) — the
builtin library, combined definitions, lambdas, type parameters, a module's
quantified function run through a call, a call by name refused at load,
modules fitting a signature's quantified head
and each application their overloads answer, contracts,
record access, construction, faults, and a program nested to the
[syntax depth limit](../parse/README.md#the-syntax-depth-limit) in each nesting
shape run on a [`STACK_BYTES`](../program/README.md#the-stack) thread, one
level more refused at load; [quotes](tests/quotes.rs) —
an `EVAL` run to its declared return, a bare return spelling and an `EVAL`
declaring none, unmarked uses, `USING` fills, both marks and `NEEDING` keys, a
`\(…)` use selecting among its code's registrations and the offered ones, a
refused code handing nothing to the next body drafted, a traced `EVAL` whose
result can never fit refusing the load and one under `EXCEPT` running its
block, a result over a name the code binds read through its ends, and code with
several faults, a spliced part and an overlap among them, or a body handed as
code, refused for the first it writes;
[ascription](tests/ascription.rs) — `:!` retyping member by member, a tagged
value, a cyclic value, a miss and a module operand at run, a declared parameter
retyping by keyword and by name with the solution substituted, a call in tail
position retyped to its callee's return and then to its frame's, an `EVAL`'s
value held to its declared
return — retyped, a miss, a tail out of its code, a non-code operand and a
`FOR ALL` name's return — and at load an ascription's and a
container or nominal parameter's exact type, a union's kept at most, a settled
ascription, a refused one, a generic use over an exact parameter selected, a
candidate *never* over an argument's lower end, a call exact at its callee's
return — by keyword, by name, in tail position — and one the load cannot solve
exactly, and `FROM`'s projection over an exact record value;
[annotation](tests/annotation.rs) — an annotated binder retyped to its type,
refused, settled at load and missed at run, a function recursing through its
annotated name, and a `USING` over an annotated binder;
[instances](tests/instances.rs) — each instance site and its refusals: a
quantified binding outside a module, an annotation, an ascription, a declared
return, a container's element type, a keyworded slot solved from the other
arguments first, candidates disagreeing, a call by name's argument record, an
instance argument or field sharing its class with a contribution made at it, a
call by name whose other fields never fit refused, a closed
solution, a solution over a type each run binds — at each kind of site, through
nested callables and a block, and its equality under one binding and two — a
keyworded slot's variables an earlier class solves, ranked, in written order
and solved class by class over two earlier classes, a later one checking what
an earlier one solved, fixed at each binding over a lexical
earlier argument, a rigid candidate and a shared variable a reproducible solve
fixes, and refused over an unknown earlier argument or one read through a
lexical bound, an instance's body reading
its solution and calling its siblings, its equality, and one made in a frame and called where it lands, which is on the
[Miri slate](../../observe/miri_slate.md);
[contributions](tests/contributions.rs) — a call solved from its arguments'
contributions: a declared argument's static type, an unknown argument's
carried one at a slot that solves and at one that does not, a static type that cannot fit its
slot refused at load, a contribution over a lexical variable read in its body,
through nested callables and through a block, a closure capturing a type only
where a call in it contributes it, which is on the
[Miri slate](../../observe/miri_slate.md), and a call by name solved from its
argument record's static type, exact at its return, refused at load, reading a
rigid contribution, solving from a rigid field the load cannot admit, refused
over its argument's lower end as its keyworded twin is, its argument read at
both ends, `Never` where a field never arrives, and judged by a
reproducible solve over a lexical variable — refused, exact at its return — as
a keyworded call over one is: refused where it fails, selected where it admits,
and a later slot reading an earlier lexical solution at its ends; and a solve
over a lexical variable that its report writes over names — a condition asked
as a `Fits` question at the solve and at an instance, a meet as its derived
name, a check or instance its ends refute refused at load, and a union member
dropped over a lexical variable chosen where the call runs;
[rules](tests/rules.rs) — the law every native's type rule obeys over drawn
argument intervals and names, and what `FROM`'s and `ATTR`'s rules make
the load type and refuse and the run carry, a field read through a newtype
typed as over its record, a field its record lacks refused, and a newtype
bound licensing its record's fields;
[narrowing](tests/narrowing.rs) — the law that static narrowing is
transparent: a drawn program the load accepts runs as it does loaded under the
test-only `unnarrowed` switch, which leaves every use whole and refuses none,
and a use the load refuses faults there; [spellings](tests/spellings.rs) — the
laws that a call by name of a one-class registration runs as its keyworded call
and is blind to its argument record's field order; [lexical](tests/lexical.rs) — the law that a
lexical variable reads the same through any context, a site naming one by a
type run inside drawn functions, closures, hoisting blocks, modules and a
quote's code and without them; [retypes](tests/retypes.rs) — the law that a
value retyped to a drawn type, a dict or a nominal type among them, and a
quote's code or a type value retyped to a drawn code kind or kind, lies within
the static type the load gives it at each retype site: an ascription, an
annotation, a parameter, an `EVAL` and a registration's return, the
evaluator's debug net its oracle, beside a quote and a type value dispatching
at the kind their slot declares and a retyped data node rendering its cycle;
[functions](tests/functions.rs) — a function retyped at its slot: a hidden
field of its return refused at load, a call through it exactly its declared
return, an overload over the hidden field never selected, the function equal
to itself through the slot and one header through two, a function declaring
fewer parameters than its slot shows, a function of a cycle born at its
annotation, and a tail chain through one;
[signatures](tests/signatures.rs) — a module retyped at a signature-typed
parameter, a declared return, an annotation, a record field and `:!`: a hidden
field of a member refused at load, a member read exactly its declared type,
one at an unpinned parameter read at what the module fits, an overload over a
hidden field never selected, `USING` surfacing what the signature names, a
nested module's pinned parameter read through a header, a brand the signature
hides kept, a view through a header the view of its member, a barrier's value
retyped to its return, quantified members read at a plain function type and at
another scheme, a keyworded member's covering overload picked through a
header, ambiguous where two rank alike, and a quantified keyworded member
returning what its declared shape returns through a header and a view; [generate](tests/generate.rs) holds the types,
values and programs these laws and `rules` draw;
[frontiers](tests/frontiers.rs) — what a unit waits on: a call over a
`FOR ALL` name against closed overloads, a path through a module parameter, a
fact in an inner body over an outer name, an `EVAL`'s declared type fixed
however wide, a knot's fellow read at its seed, a `$` name in a quote waiting
on its outer binder's type, a name `USING` surfaces from a parameter waiting on
the parameter, and a callable born in a `USING` block waiting on the name it
surfaces; a read of a path class waiting on no name only another path's reader
reads, and a module holding a callable waiting alike, name and mark, whichever
of two statements composing one type capture is written first; and where each
unit seams — at its body's entry for its own `FOR ALL` name, at the unit
binding an unknown type binder or a local module, an inner body's where its
last member binds, a quote's hole and `\` mark at its code's entry;
[memos](tests/memos.rs) — the cold law, each program's frontiers alike with
every memo of the walk cleared and with them warm, over the tutorial's
programs, the caching programs, a named corpus and generated ones, and that
corpus reading each memo from a unit other than the one that filled it, and
each quote's code walked once, as every program a suite runs also asserts;
[repeats](tests/repeats.rs) — the load reading each candidate of a keyworded
use once, its registered shape and its solving slots alike, and peeking each
member read's operand of a chain once;
[under](tests/under.rs) — the test door ([`Door`](tests/under.rs))
a frame's facts are read through under a binding, the load's records answered
by the instances its bind sites make, and a content tree or a view's tree read
under a binding by tree application, beside a registration whose bound misses
the builtins asking nothing, views over two parameters refusing nothing at the
load, a scheme over two layers' names reaching the run closed, and the law
that a callable bounded over an encloser's name prints as a fresh load with
that name declared;
[bound types](tests/bound_types.rs) and [bound modules](tests/bound_modules.rs)
— a frame's facts under a binding of its type names, and of a module binder or
a name its paths, views, content trees and headers are written over, each set
beside what a fresh load with the binding declared reads;
[stored](tests/stored.rs) — the stored-question laws, over the
[generated](tests/generate.rs) programs and bindings: each laid ask's
answer at the load is its question's rigid answer, a stored question decides
as a fresh load with its binding declared does under it, a traced quote's
return check among them with the declared result written in, and its asks only
narrow as more of the binding is written in,
save that a verdict on an ask reading a name bound to a type no value
carries, nor is held at, may go from *always* to *never*, since no call over
such a value ever runs;
[made](tests/made.rs) — each instance the load makes, from the root and
through every call and onward call it follows, answering as the stored
question decides; [framed](tests/framed.rs) — each instance a frame makes
answering alike, each instance a run of `SUBJECT` called with values makes
answering as the stored question under the type names its frame bound, a
name bound to a signature type among them; a `FOR ALL` name bound to a
signature reading as a fresh load with it declared does; a module handed down
bare, held or viewed read as itself; and
the instances made along a widening chain of bindings, in any order, reading
at every step as a fresh store's;
[owners](tests/owners.rs) — each question owned at the latest bind site its
reads depend on, and inside a quote's code no earlier than the code's entry;
[graphs](tests/graphs.rs) — the bind sites `REPORT` lays and what each owns,
`KEEP`'s instance made at the load, the recursions refused for growing a name
over itself and those that build, two modules of one carried type sharing a
handle and a second evaluating no question, a holder the text types answered
at the load and one the run types shared, a functor's member selected by a
`FOR ALL` name answered at the load, through a chain of calls and around a
recursion, a refusal raised at each bind site, a loop alternating its module
binder holding one instance per carrier, a loop through a new type each hop
making no instance once its answers repeat, and the load typing each unit
once, the load's count of the units each walk types unchanged across a run
whose compositions' loads are counted, and a recursion over a union declared
over itself holding one instance at every depth;
[passes](tests/passes.rs) — a module a call passes on through an alias, a
capture, a retype, a member read, a surfaced name or a view, and one whose
binding gives its carried type alone, refusing the load where the text decides a
refusal and instanced at the load where it does not, and a recursion passing a
member of its parameter to itself building;
[checks](tests/checks.rs) — a check over a `FOR ALL` name, a module's carrier or
a value held at a union refusing the load wherever some binding or member fails
it, and loading where all pass, with no check question laid over names alone;
[parts](tests/parts.rs) — a path through a field of a record or a newtype a body
is handed, read through relays, captures, nesting and a recursion down a chain;
[held modules](tests/held_modules.rs) — a path through a module a body is handed
or builds, by every way there to make it, to hold it and to read it, over two
modules carrying different types;
[nominal](tests/nominal.rs) — a module a call passes through a record value,
a variant or a `MATCH` arm's `it`, under `UNDER` and under `WITH`, refusing
the load where the text decides a refusal, an arm the value misses passing
nothing, and a closed building node's identity the digest its value computes;
[held](tests/held.rs) — a part held in place answering as its `LET`
spelling does, by a law over drawn pairs; [licensed](tests/licensed.rs) — a
spelling over a run-bound name licensed by its bound at load;
[perf](tests/perf.rs), under the `perf` feature — the `NameQuestion`s and stored
questions each tutorial snippet's instances asked and evaluated;
[surface](tests/surface.rs) — printing, `==`, `ATTR`, `FROM` and a field read
through a newtype or a family seeing only what the carried type names, one node
seen at two types, every container filling its record values at each position,
a hidden field never showing again, and `FROM` sharing its record value's
runs; [modules](tests/modules.rs) — each ascription operator, a retype at a
signature and at a meet of two, a member read
by name, through a chain and by a quoted label, a type member read through a
module name and through a view's nested member, a module binder exactly the
signature the run ties, the load refusals — a view every run's door refuses
among them — and the run faults, a quantified member instantiated where it is
wanted and one over an unpinned parameter instantiated at its path, a path
through a parameter read as the module fits its declared application, the pin
where it pins the label, `USING`
blocks opening names and spreading every overload at a key, calls through a
barrier both ways — two of them on the [Miri slate](../../observe/miri_slate.md) —
the union rule, the capture contract over each kind of outer name, and carriers
keyed on content; [digests](tests/digests.rs) — content digests over programs
that run: equal values alike, a closure and a module as their code over what
they capture, a top-level read named by its binding, a ring as one knot, one
text resolving apart digesting apart, and a view as its operator and
application over its source, apart from a retype of it, and headers over
modules branded apart digesting apart; [trees](tests/trees.rs) — the content tree
each `:|` site reads back over a parameter, a capture, a local, an expression
no binder names, a `MODULE` body over literals and a call that unfolds, a
closed tree's digest against the run's, a functor ignoring its argument, a leaf
keyed on a call's arguments or a body's captures, recursive functors never
unfolding, a closure retyped at a parameter closed at the run's digest, views
of two bodies of one content each over its own body, and the load's work held
linear — a type path through a parameter and a substituted leaf each laying
its chain once, and a module binder read from many sites, by name or through
the module around it, laying its captures once; [paths](tests/paths.rs) — two member reads through one path sharing a
type, two paths compared by their trees, a path through a call the carrier
the run computes, a type through an inline call over a leaf refused, after an
unknown too, a path through a name a quote leaves open left for its
`EVAL`, each open
path's tree read back, a quantified member read through a call instanced or
refused, a functor body written on one line unfolding, a class reaching a
callable through a binder it captures in any order and through a member
chain of a module it captures, one or two bodies down, and the law that a load
verdict on two paths through drawn modules, views and functor calls holds at
every run;
[views](tests/views.rs) — a view of a body over literals laying no type at run,
and views laying every nested module's view at load: in a slot, an empty list,
two deep, under a header or an opaque view or a chain of them, and at a slot
leaving a nested parameter unset, and, where the slot pins every parameter, of
a nested module the load knows by its type alone — in a record field, a list
of modules of two signatures, a container under a header, a list or dict of
modules of two signatures viewed twice, and inside a record literal past the
tree's horizon; a lone `:!`
laying its types; a view inside a record literal over a slot leaving a parameter open,
running; a chain of views over a module the load types at most, re-viewing
at run no more than its first view does; and the load reading each of a chain
of open views once, and fitting a `:|` over a closed tree once;
[classes](tests/classes.rs) — each body's class, a value holding nothing minted
— received, a record literal written in place, a module built over received or
literal content — passed on or returned as no exit, which bodies cache, a
closed view minting nothing at run, the run finding each minting site the
load recorded, a keyworded tail loop passing its module on caching, and the
tutorial's classes (an ignored measurement);
[caching](tests/caching.rs) — caching bodies at run: `Str`- and
`Number`-returning, helper and mixed loops holding their tiers flat across hops, warm verdicts,
a parking loop's scratch bytes flat, the scratch reset after a delivery,
each shape's segment, a table of what a loop hop's adoptions cost, counter by counter,
over the suite's programs, every count held flat across three evenly spaced
depths, and each exit — a retyped value, a closure, a quote, a knot
member, a held frame's tail call, a received list passed on without being
entered, a loop passing on a member of a received chain adopting a hop at a
time, a member of a received value reached through a call's result not entered
whatever its length, and a loop handing a callee a module built over its link
each hop, caching and flat, a `Number`-returning callee viewing it
included, a `Number`- and a `Str`-returning loop excepting an entry refusal
over new content each hop with its ends flat, and, on the Miri slate, an `EXCEPT`'s `Fault` read after its
frame's exit, and what the instances over the example programs ask and which
solves the load stores whole there, by reason (ignored measurements);
[tail](tests/tail.rs), a keyworded tail
recursion holding its cells constant, which is on the
[Miri slate](../../observe/miri_slate.md), a tail call reading its route, and
the same through tail `MATCH` arms: a recursion holding its cells constant, an
arm owing its frame's contract whether or not it tails, a tail arm's call
reading its route, and an arm under a barrier running as a child;
[matching](tests/matching.rs) — an arm's `it` and a `MATCH` typed at load, a
bare family clause's arms read off the scrutinee's static type — exact,
under `FOR ALL` names, a read's `Result`, erased and unknown — the
arms the load keeps and chooses, its refusals, a union clause checked where it
closes and the arm a run
takes, a value guard and a rigid guard among them, and arms past a table's
bound ranked at load and at run;
[loops](tests/loops.rs) — a tail loop's memory at 16, 64
and 256 hops: a chain walk and a record value rebuilt whole each hop holding every
region flat, a walk copying no part of its chain, a hop handing on its
received arguments uncopied, no hop pledged, a cons loop copying a constant
per hop, amortized, holding a constant times what it threads and delivering
its whole list, the host's region, scratch and memo flat, a value passed on
unchanged riding the loop cell through its compactions, a call returning a
part of its argument placing nothing new, a view of a large list homed
above the loop, extended each hop, copying none of its source, and the same
loops through `MATCH` arms — a walk and a cons loop, a walk down a union, tutorial
06's `DOUBLE` holding what the same loop holds without a `MATCH`, a helper
handing back its arm's `it` where it rests, and a `MATCH` over a scrutinee its
frame builds threading it;
[door](tests/door.rs) — facts over no instances answering as the load does;
[activation](tests/activation.rs) — a frame bound to run content: what its
instances answer at its entry, at each bind site a fact waits on, a block's
entry and an `EVAL`'s captures, read through the outputs and faults a run
gives, a callable reading its encloser's handles, and no type expression
elaborated at the run;
[compositions](tests/compositions.rs) — an `EVAL` of composed code running as
its written quote does, a second hitting
its composition, a loop composing code each hop holding O(1) compositions, an
evicted composition rebuilt with its functions' identity kept, and by a
`BUILD`, a derived type
minted once per binding event and no term probed unread, a refusal worded as
the load words it, nothing rested in the agent tier, a composition's own
binding graph, and a quote whose own callable's recursion builds a type over
itself refusing the load, run or not;
[bounds](tests/bounds.rs) — build memory no frame holds within the budget; and
[faults](tests/faults.rs) — no expression shape catching and no builtin
`Error` type, `?` no suffix, a fault anywhere stopping the program with its
trace, a part or a
tie's eager part that faults stopping the parts after it, an uncaught fault's
frames kept until its outcome drops (on the Miri slate), the values a fault
names kept where they lie, and exact traces: two calls deep, outside
any call, a frame's last statement, a tail arm, an `EVAL` frame, a return
miss, a tail loop counted at its tail site in constant cells, mutual tail
recursion and a recursion outside tail position;
[catching](tests/catching.rs) — an `EVAL … EXCEPT`'s block taking its code's
entry refusal as a `Fault`, printed, guarded and naming its file, each kind
taken and located, its `span` reading back the refused code, a refusal in a
nested quote, a literal or composed code located at its part, a fault raised
once the code runs, a nested `EVAL`'s refusal and a fault in the block passing
on uncaught, the block's binder local to it, the expression spanning the
`EVAL` and its block at each site the walk treats an `EVAL` specially, per
instance in a generic callable, and the handled code tailing in constant cells;
[opaque](tests/opaque.rs) — a value read at an erasing type held and never
read: each use refused at load naming the read that made it opaque, through a
name and through an instance with the call beneath, each hold printing what it
carries, a container built over it, a `FOR ALL` candidate taking it, a call
whose `:Type` parameter is given `Any`, a use left to the call refused at the
`EVAL`'s entry, and every erasing type opaque inside a type and refused on a
binder; and
[type parameters](tests/type_parameters.rs) — a head's return reading its own
`:Type` parameter, the call typed at the type its argument names by keyword, by
name and through a signature, a member returning at a name no slot solves
faulting at its return, such a callable read only at the head of a call, its
type argument written as a type, and the binding slot part of the scheme.
Every runnable
tutorial snippet is checked against its shown output by
`tools/verify_snippets.py` through the binary.

## Open work

- [An `EVAL` types its code before it runs](../../roadmap/one-build/eval-typed-at-entry.md)
  — each name an entry binds typed there, the code's own calls followed, and a
  typing refusal's `kind` apart from `Shape`.
- [The features project's unplanned work](../../roadmap/features/README.md#unplanned-work) — a
  warning for an overload never selected.
- [A small union split where it is bound](../../roadmap/one-build/small-unions-split.md)
  — a use over a union judged member by member.
- [Every instance is made at load](../../roadmap/one-build/instances-at-load.md)
  — no argument admitted, group solved or program stopped for a type by a frame
  outside an `EVAL`.
- [A module member is born at its static union](../../roadmap/types/union-members-born-at-static-type.md)
  — a module binder known exactly, its members annotated or not.
- [A carrier lies under its declared bound](../../roadmap/types/carriers-show-their-bound.md)
  — a member of a view read through its signature's bound.
- [Elaboration builds the graph](../../roadmap/one-build/elaborate-into-the-graph.md)
  — the typing rules asking the graph, in
  [`elaborate`](../elaborate/README.md), what a generic call returns bounded by
  the order alone, and each read of a module's members at one type however the
  module is held.
- [A function member read off a `FOR ALL` name is one its signature declares](../../roadmap/types/function-members-at-their-bound.md)
  — a function-type annotation on such a read, admitted.
- [The types project's unplanned work](../../roadmap/types/README.md#unplanned-work)
  — the call-only split and the `FellowInstance` refusal lifted once every
  instance is made at load; a scheme with a slot-bound or piece variable as an
  instance site; and a generic callable inside another type.
