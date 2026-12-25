# The binding graph

The build's intermediate program: what a program's text asks, grouped by where
each question's inputs arrive. A `BindingNode` is a block of that program. Its
parameters are the names bound at one place in the text, and its body is the
questions waiting on them. A `PassesName` edge is its call, an `AnswerBranch`
its branch, and a `BoundInstance` one block's result. The load writes the
program and executes all of it: from its root, and from every body whose callers
the text cannot list. Content arriving as the program runs picks among the
results. Only an `EVAL` adds to them, as it enters the code it runs. A block
boundary sits exactly where content can arrive separately, and follows neither a
body nor an expression. The story across [the build](../src/build/README.md),
which types the text and writes the graph in one pass,
[build storage](build-storage.md), which says what each tier holds, and
[gradual typing](gradual-typing.md), which says what an answer may claim.

## Vocabulary

| Name | Is |
|---|---|
| **bind site** | a place in the text where names receive their content: a body's entry, or a place inside a body whose type the text does not fix — the run gives it, or an answer does where one can |
| **`BindingNode`** | one bind site in the graph: the names bound there and the `SiteQuestion`s it owns |
| **bounds** | the two terms every name lies between, a lower and an upper, each written over earlier names |
| **answered name** | a name only an answer types: a callee's result, a solve's solution, a holder's arrival; it is bound at the `BindingNode` whose answer types it, and has no bind site of its own |
| **holder** | a bind site inside a body: the place a value whose type the text does not fix lands, a `LET` binder or the expression's own position |
| **arrival** | the answered name carrying what an answer gives a holder; an onward call gives it to the holder's names |
| **`SiteQuestion`** | what the text asks at one site and a binding answers: which candidate runs, which arm is taken, what type a retype stamps |
| **`SiteAnswer`** | one `SiteQuestion` answered under a binding: the candidate, the arm, the type, settled, or a refusal |
| **`NameQuestion`** | one judgement about a bound name, or relating a few, with finitely many answers, asked while answering a `SiteQuestion`: does `Elem` fit `Number`? |
| **`BindsAfter`** edge | this bind site binds later than that one |
| **`PassesName`** edge | a call gives a callee's bound name its content: the caller's name itself, a type built over the caller's names, content the text fixes, or a module's content tree over the caller's names; an **onward call** gives a holder's names their arrival, into the holder's own `BindingNode` |
| **`AnswersName`** edge | an answer gives an answered name its type: on the arm of the question that decides it, through a call, from the callee's result, or on a site, as a `MATCH` on a value gives the union of its arms |
| **`AnswerBranch`** edge | an answer chooses which `BindingNode`s follow |
| **`OpenCaller`** | a mark on a `BindingNode` whose callers the text cannot list: a callable that escapes, one offered to code an `EVAL` runs, a callee reached through a value; it has an instance for every combination of answers its names' bounds allow |
| **`BoundInstance`** | a `BindingNode` with its names given content, holding a `SiteAnswer` for each `SiteQuestion` the node owns |
| **rigid** | what an answered name is where no answer types it: a rigid variable named by the name, between the name's bounds |
| **knot** | answers that wait on each other around a recursion; its names share one type where the recursion only hands it round, and each is its own rigid, between its bounds, otherwise |

The graph is two things kept apart. **Nodes, questions and edges are a
function of the text**: which `BindingNode` owns a `SiteQuestion` never
depends on a binding. **Instances and answers are made under bindings**: a
`BindingNode` has one `BoundInstance` per distinct binding that changes an
answer.

## One program

```koan
SIG Boxed FOR ALL #{Sample: :(Number | Str)} = #[(VAL sample :Sample)]
EXPR #(SHOW n :Number) -> Str = #("number")
EXPR #(SHOW s :Str) -> Str = #("string")
EXPR FOR ALL #{Elem: :(Number | Str)} #(REPORT x :Elem code :Block) -> Str = #(
  (LET first = (SHOW x))
  (LET built = (EVAL code -> Boxed))
  (SHOW built.sample)
)
PRINT (REPORT 5 #(
  (PRINT "building")
  (MODULE made = (LET sample = "hi"))
))
```

- `REPORT 5 …` is selected by the text alone, so it is no question. It
  carries a `PassesName` edge giving `Elem` the content `Number`.
- `SHOW x` waits on `Elem`, so `REPORT`'s entry owns it. The load makes that
  instance under `Elem := Number`.
- `built` receives its module from the `EVAL` as the program runs, and
  `Boxed` says only that the type of its `sample` lies under `Number | Str`. So
  `LET built = …` is a bind site, and it owns `SHOW (built.sample)`. The bound
  leaves the question two answers, a `SHOW` for each, so the load makes both
  instances, and the run picks one by the type the module carries.
- `first` is a `Str` by `SHOW`'s declaration, so `LET first = …` is no bind
  site.

`REPORT`'s body is split across two `BindingNode`s, and the load reaches the
first through a call without waiting for the second. Were either bound left out,
nothing would say that a `SHOW` takes the value, and the load would refuse
`REPORT` where it is written
([what a body may ask](quantified-types.md#what-a-body-may-ask-of-a-for-all-name)).

## Which bind site owns a question

A `SiteQuestion` reads names, and every name it reads is bound on the lexical
chain of the body it sits in. Its owner is the latest bind site among them,
reading an answered name as the bind sites its type depends on.

**What holds at every binding is no question.** The pass asks each judgement as
it types the text. One whose answer is the same at every binding is taken then
and leaves nothing in the graph: a call whose candidate the text selects, a type
the text fixes, and every check, since a check that some binding fails refuses
the load. A `SiteQuestion` exists only where an ask is left for a binding. It
reads the names its asks and its arms mention. The root `BindingNode` of a base
binds no name of a site. It owns only the questions that read nothing but what
the text's own calls return. It follows the calls with no input and binds what
they return.

**Which binders are names.** A body's entry binds its parameters, its
`FOR ALL` names and its `:Type` parameters. Inside a body, a value whose type
the text does not fix lands at a **holder**, a bind site of its own, with a
`LET` or without one: an `EVAL`'s result, a `USING`'s surfaced names, a call
whose result an answer decides, a value
[the load follows no further](modules.md#how-far-a-value-is-followed). A module
whose type the text does not fix lands at one as any such value does, and one
whose type the text fixes lands at none. A holder owns
the questions that read it. Where an answer through
the call gives the type, the evaluation that follows the call makes the holder's
instance under it, as it makes a callee's. Where none does, the load makes one
for each combination of answers the holder's bounds allow, and the run picks as
the value lands. A `LET` is transparent: the holder is the same bind site
written either way. A part held in place binds before the unit
holding it, inner first then left to right, and a block's or a `MODULE`
body's units each bind at a statement of their own in the encloser, in the
order the run reaches them, so no two holders share a statement. Written in a
`MODULE` body, the two spellings agree on output, refusal, selection and
instances, though not on the module's type: a `LET` there is a member. A `LET` whose type the text writes over earlier names is no name
at all, and a question reading it reads the names behind it.

So each module binder — a slot, a part held in place, a quote's code's
capture — has one **giver**, who gives it its content: the text, which built
it closed; the other names its tree reads through; its body's entry; or its
statement. The load decides it once and records it
([load-time types](../src/scope/README.md#load-time-types)), and a frame binds a binder at
its statement, or a captured module at its entry, only where the load names that
bind site, never by testing the value it holds
([what a frame binds](../src/build/README.md#what-a-frame-binds)).

Along one chain the order is `BindsAfter`'s: an outer body's entry before an
inner body's, a body's entry before the bind sites inside it in order, and an
inner body's entry after each bind site whose name it captures. A quote's code
is **staged**: a frame enters it only where an `EVAL` runs it, so what it asks
is owned no earlier than its entry, the last of its inputs being the `EVAL`.

So a `BindingNode` is not a body. An inner body's question that waits only on
an outer body's name is owned by the outer body's entry, and one body's
questions may be split across its entry and several bind sites inside it.
Every question still names its site and body, so the text's structure is kept
beside the grouping.

**A type a frame closes is no question.** A retype's target or a quantified
function's instance may be written over names, and the frame writes its own
content in. The graph records each with the body and unit that read it. That
tells the graph which names the frame binds, and moves no owner: a call is
placed by what its callee asks, never by what its callee closes.

## What a bind site binds

A `BindingNode` binds names and never holds a value. A `NameQuestion` reads
one aspect of what a name is bound to:

- the solution of a `FOR ALL` name;
- the type a type value denotes;
- the type a module carries, and a module's content;
- which member of its declared union a named value carries.

A judgement relating two bound names, such as whether one fits the other, is
one `NameQuestion` reading both.

**Every `NameQuestion` has finitely many answers**: yes or no, an arm, a
kind, a member of a union. No answer is a type, and no `SiteAnswer` holds
one. A type an answer selects is laid with its question, written over the
`BindingNode`'s names, and a frame writes its own content in as it reads. So
an instance names no type of any binding, and a `BindingNode` has at most one
instance per combination of answers, a number the text fixes whatever the
run binds.

A `BoundInstance` is found by those answers alone, so two bindings that
answer every `NameQuestion` alike share one instance, and the value itself
stays in its slot. A `BoundInstance` is not a frame: two calls with one
binding share an instance, and a frame reads the instances of every
`BindingNode` that owns a question in its body. Nor is it a copy of a body
per type: a body whose questions read nothing of a name has one instance
whatever the name is bound to.

### Every name has two bounds

A name with no content is known by its bounds, and a question about it is
answered from them wherever one answer holds for every type between. There are
two sorts of name:

- what a call binds: a `FOR ALL` name, a `:Type` parameter, the type a module
  carries;
- what a value carries, where the text does not fix it: a parameter declared
  at a union or at a `FOR ALL` name, an element read out of a list, an
  `EVAL`'s result.

**A bound is a term over earlier names.** Under
`FOR ALL #{Elt: :(Number | Str)}`, what a parameter `x :Elt` carries is a name
of its own, whose upper bound is `Elt`. It is not `Elt` itself, since a call may
bind `Elt` to the union and pass a `Number`, and it is not bounded by
`Number | Str`, since its bound narrows as `Elt` is bound.

**An answered name lies between its arms**: under the join of those still
possible, above their meet, and never outside its declared type. While a call is
undecided, each callee it may select gives its declared return type, and its body
is not read. A question reads both bounds. Under

```koan
EXPR #(NEEDS xs :(LIST OF Str)) -> Str = #("strings")
EXPR #(PICK n :Number) -> :(LIST OF :(Number | Str)) = #([1 "a"])
EXPR #(PICK s :Str) -> :(LIST OF :(Number | Bool)) = #([1 true])
EXPR FOR ALL #{Elt: :(Number | Str)} #(GO x :Elt) -> Str = #(NEEDS (PICK x))
```

the result of `PICK x` is at most `LIST OF (Number | Str | Bool)`, under which
a `LIST OF Str` lies, and at least `LIST OF Number`, which lies under no
`LIST OF Str`. So `NEEDS` is *never* admitted, whatever `Elt` is, and `GO` is
refused where it is written.

**An expression keeps two ends where its rule works them out apart.** Where
both ends are one type over names, that type is the expression's. Where they
are not, a question or a call that reads the expression reads a name between
them.

### What a module, a record and a union bind

**A module binder is two names.** One is bound to the type its module
carries, the other to its content: the value's digest beside its bare
signature and its sealing. A question reads the content only where it reads
a view's carrier or a tree's identity over the binder, since a view over a
module keys the carriers it hides on the module's content. So a
`BindingNode` whose questions read only what a module carries files two
modules of one carried type as one view: in [the program above](#one-program)
every module whose `sample` is a `Str` has one instance of `LET built`. A
`BindingNode` with a question over a view's carrier files each module apart,
since two modules of one carried type hide their carriers behind two types.

**A record or union parameter binds one name for each part its body reads**, of
that part's aspect: the two names of `xs.head`, the type `r.Ty` denotes, the
member a union carries. Two record values that differ in a field no question
reads share an instance. A module binder names a part so where its type leaves
open a parameter of the signature it declares that member at, since the module
a run holds there may pin it. A part passed on whole, `xs.tail`, is no name of
this body: the call's mapping is a term over the parameter, and the callee's own
bind site reads its own parts. The parts are as many as the type has paths, each
recursive type entered once
([how far a value is followed](modules.md#how-far-a-value-is-followed)), so a
function that recurs down a chain has the same instances however long the chain.

**A bound over an encloser's name.** A `FOR ALL` bound may name a name of
the encloser:

```text
EXPR #(INNER y :Number) -> Str = #("outer")
EXPR FOR ALL #[Elt] #(OUTER x :Elt) -> Str = #(
  EXPR FOR ALL #{Tee: Elt} #(INNER y :Tee) -> Str = #("inner")
  INNER 5
)
PRINT (OUTER 1)
PRINT (OUTER "a")
```

`INNER`'s static type carries its scheme's **recipe**: the scheme with the
quantifier's bound written over names, `Tee: Elt`. Its body is typed once at
the load, `Tee` bounded by `Elt` itself, so a `Tee` is taken wherever an `Elt`
is. Every rule that reads a callable's static type reads the recipe, a
selection's verdicts and ranking and a call by name's solve among
them. A question over it holds the scheme and its bounds over names, and its
ask writes the binding's content into the bound and builds the scheme before
it judges. So a question reading `INNER` is owned by the bind site of `Elt`,
and `(OUTER "a")`'s call of `INNER 5` falls through to the outer overload, as
any argument that fits no slot does. Since a tighter bound gives a narrower
scheme, an ask over a recipe has an answer at every binding only where it is
*never* under the loosest bound. The value carries the closed scheme, built
where the callable is born, with the encloser's content written into its
bound.

**A scheme a binding changes carries its recipe.** A value member declared
at a scheme written over the name its module binder carries is typed
alike: its type is a [derived name](../src/build/README.md#derived-names), the
member read off that name, which closes to the scheme where the binder is bound.
Holding either value needs no instance. A scheme inside a type is a lattice
node, whose bounds are closed types, so no recipe stands beside it: a `FOR ALL`
bound inside a type, a `SIG`'s `VAL` scheme or a `SIG`'s own group, that names
an encloser's name is refused at the load.

**A small union is split where it is bound.** A name declared at a union
asks which member it carries, a `NameQuestion` with one answer per member, so
its bind site has an `AnswerBranch` per member and the frame picks its
instance by one test as it binds. A body is split while its combinations,
across all of its bind sites, number at most twelve. Past that it has one
instance, in which each use over the union has an arm laid per member, and the
run tests the value and takes one. No run admits or ranks a candidate.

**A name bound to an erasing type is opaque.** A `FOR ALL` name an opaque
argument solves is bound to the erased type itself, and a slot declared at it
is opaque in the callee's instance
([quantified types](quantified-types.md#a-for-all-name-bound-to-an-erasing-type)).
The instance asks no question of its own for it: an opaque value's static
type is exactly its erased type, so the `NameQuestion`s the body's stored
questions already ask answer it through the doors the load uses, and refuse
where an opaque value is refused.

Stepping a statement at build time to keep its value is a separate step over a
finished graph, which takes nothing back from it
([partial evaluation](../roadmap/one-build/partial-evaluation.md)).

## Where a solve is decided

A generic call solves its callee's group from its arguments'
[contributions](../src/dispatch/README.md#static-types), each a type written
over names. The solve is a closed rule like any other the graph stores, and
it is decided in one of two places:

- **By the text.** Where the load writes the solution over the names its
  contributions read, the solve is laid with the graph and is no question.
  The solution is the mapping on the call's `PassesName` edge, and a frame
  writes its own content in. `KEEP [y]` over `y :Item` solves `Elem` to
  `LIST OF Item`. An opaque argument contributes its erased type, exact, so
  `KEEP box.p` over `box :{p :Any}` solves `Elem` to `Any` whatever `box.p`
  holds.
- **At the bind site that owns it.** Where the load cannot take the solve as
  the call's own, the solve's
  [report](../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind)
  says why, and the bind site where the last name it reads is bound owns it.
  - *Conditions.* A solve whose join over names could not be shown to fit a
    ceiling asks one `Fits` question per such ceiling there. Each variable is
    its conditional solution, written over names, decided on those questions:
    where one answers no, the solve fails at that binding. Under

    ```koan
    EXPR FOR ALL #{Elt: Number} #(ONLY x :Elt) -> Str = #("number")
    EXPR #(ONLY x :Str) -> Str = #("string")
    EXPR FOR ALL #{Outer: :(Number | Str)} #(WRAP a :Outer) -> Str = #(ONLY a)
    ```

    `ONLY a` asks whether `Outer` fits `Number` and types `Elt` as `Outer`, so
    a call of `WRAP` solves nothing again. Without the second `ONLY`, `WRAP` is
    refused where it is written, since `Outer` may be a `Str`.
  - *Meets.* A variable answered by a meet over a name is the derived name of
    that meet, whose term is the meet of its operands.
  - *The rest is stored whole*: a solve that reads a name through its bound,
    chooses a declared union's member by it, or fails a fit over it while
    admitting, and a variable a later priority class solves from one answered
    by a condition or a meet. Whether it solves is a `NameQuestion`, and each
    variable's solution is an answered name typed by the solve as its term.
    An instance of the bind site answers the question, and a frame applies the
    term: the closed solve, run with its content written in.

  A ceiling the join's lower end lies outside, whatever is bound, fails at every
  binding, so the load refuses there, as it refuses a closed solve that fails. A
  solve reads static types alone, never the type a value carries, so none is
  left to a call, and none is refused for want of a spelling. One
  over names is closed where its owner is bound, and a closed solve is the
  call's own. A value whose static type is unknown solves nothing, and a use of
  it is refused. An
  [instance of a quantified function](quantified-types.md#where-a-quantified-function-is-instantiated)
  is made where the solve that fixes it is decided. Under

```text
EXPR #(APPLY 2 TO 1)
EXPR FOR ALL #[Elt] #(APPLY f :(FN :{x :Elt} -> Elt) TO y :(FN :{x :Number} -> Elt)) -> Elt = #(
  y {x = 1}
)
MODULE lib = (
  LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))
  EXPR FOR ALL #{Outer: :(FN :{x :Number} -> Number)} #(WRAP g :Outer) -> Number = #(
    APPLY pick TO g
  )
)
```

`g` at `y` solves `Elt` from `Outer`'s return type, which no lattice type
spells over `Outer`. `WRAP`'s entry owns that solve, and with it the instance
of `pick` wanted at `FN :{x :Elt} -> Elt`: a call binding `Outer` to
`FN :{x :Number} -> Never` makes `pick` at `Elt = Never`.

## Edges

**`BindsAfter`** orders the bind sites of one lexical chain.

**`PassesName`** is how an answer is reached through a call. It moves no
ownership: the callee's own bind site owns its questions. It says what the
callee's names are bound to at that call, so the load makes the callee's
`BoundInstance` when the caller's is made. It sits on the arm of the
`SiteQuestion` that selects its call, or on the call's site where the text
selects the callee. It is followed where the last of its inputs arrives: the
names its mapping mentions, the reads of the question that selects it, and the
names its callee reads from its lexical chain. So a closure called with fixed
arguments still receives its encloser's names. Under

```text
EXPR FOR ALL #[Elem] #(KEEP x :Elem) -> Elem = #(x)
EXPR FOR ALL #[Item] #(PASS y :Item) -> Item = #(KEEP y)
EXPR FOR ALL #[Item] #(WRAP y :Item) -> :(LIST OF Item) = #(KEEP [y])
PRINT (WRAP 5)
```

`PASS` gives `Elem` the name `Item` itself, `WRAP` gives it `LIST OF Item`,
and the last line gives `WRAP`'s `Item` the fixed content `Number`. An
instance may be made at a type still open over the caller's names: `KEEP`'s
instance at `LIST OF Item` answers whatever holds for every `Item`, and a
refusal that holds for every `Item` is found there.

A module argument passes as the **content tree** its callee's parameter binds
([the load and the run](modules.md#the-load-and-the-run)): the argument's tree,
read through a `LET` alias, a capture, a member read and a name a
`USING … SCOPE` surfaces, retyped to the parameter's closed declared type. A
slot declared at a `FOR ALL` name is such a parameter wherever the call's
binding binds the name to a module's type, which closes its declared type, so
a module passes through it as through a slot declared at a signature. The
tree's leaves are binders of the bodies on the call's lexical chain, or holders.
The edge applies the tree under the caller's binding, so the callee's carried
and content names are what a frame of the run binds, digest for digest. Where
the binding does not close the tree, as over a holder, what passes is a name
between the bounds of what the tree may be, retyped as the run retypes it. Under

```koan
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE strs = ((LET zero = "a"))
EXPR #(USE m :(Counter WITH {Carrier = Number})) -> Number = #(m.zero)
EXPR #(SAME m :Counter) -> Counter = #(m)
PRINT (USE (SAME strs))
```

`SAME`'s call gives `m` the tree of `strs`, so the call's result is a `Counter`
at `Str`, which `USE` does not take, and the load refuses the last line.
Declared `EXPR FOR ALL #{Elt: Counter} #(SAME m :Elt) -> Elt`, it passes
`strs` on and is refused alike.

A view passes as the view of what it views, a tree of its own. Where a pin of
its application is written over a type name, the name counts as built
([refusing a recursion that grows](../bindgraph/README.md#refusing-a-recursion-that-grows)).
Where one reads a module's path, the view passes nothing: each turn of a
recursion would build its module over the last, and no declaration bounds that.

**`AnswersName`** is how a type reaches an answered name. A caller reads its
callee's result through the name its statement binds, and never through the
callee's instance:

- **The type a call returns** is the callee's declared return type with the
  call's mapping written in: `-> Elem` under `Elem := Number` is `Number`, and
  `-> Ty` over a `:Type` parameter is the type the argument denotes.
- **What a declared return leaves open** is taken from the type of the callee's
  body, the call's arguments written in: `SAME ints` above is a `Counter` at
  `Number`, and the module a functor returns is its last statement read as a
  description with the parameters left open.
- **The type a `MATCH` on a value gives** is the union of its arms' types. An
  `AnswersName` edge on the `MATCH`'s site, with no question, gives an
  answered name that union, written over the names the arms' types are.

Where the text fixes the result, the caller's `LET` is no name. A callee the
text cannot name gives what its declared type says, and the holder lies between
that type's bounds. A result nothing types is a **rigid** between its bounds. In
a knot, where answers wait on each other around a recursion, every name has the
one type that enters from outside where the recursion only hands it round, once
that type is bound. Otherwise each is its own rigid, between what its arms
declare, so binding more never loses what was known
([the crate's knots](../bindgraph/README.md#instances)). The same edge carries an earlier
answer of one body to a later question of it: an arm that decides a type binds
the name later questions read, and no question reads another's answer. Only a
type crosses the edge, never a value.

**`AnswerBranch`** records that an answer changes which questions exist
after it: which callee a call keeps, and so which body's bind sites follow;
whether a binder holds a module, and so whether its content is a name later
questions wait on; which member of a union a name carries. Every branch the
text allows is laid with the graph, each candidate a call could select among
them, and an answer takes one, or none while it is undecided. The graph's
control flow is over bind sites and answers, never over statements.

**`OpenCaller`** marks a body whose callers the text cannot list. What arrives
there is known by its names' bounds, and the load makes an instance for each
combination of answers those bounds allow.

## Instances

**Made by evaluating stored questions.** The pass types the text once and leaves
each `SiteQuestion` in the graph with what answering it needs: the types it
judges, written over names, the `NameQuestion`s it asks, and its arms. An
instance is made by asking those `NameQuestion`s of a binding. No statement is
typed again under a binding, at load or at an `EVAL`.

Each rule that asks is stored as its operands written over names, the
`NameQuestion`s it may ask, a **decision function** from their answers to its
outcome, and a payload per outcome. The pass runs the same decision function as
it types the text, each ask answered as it holds at every binding within the
names' bounds, so the outcome it takes and an instance's are one function of
their answers. Evaluating a stored question reads no binding and builds no type:
it combines answers, and every type an outcome needs is a payload.

A run cell reads three kinds of fact. What the text fixes, it reads off the
load's records. A discrete answer it reads as a `SiteAnswer` through its handle.
A type or a content tree written over names it closes by writing its own content
in.

**Every instance is made at load.** No answer is a type and every ask has a
fixed number of answers, so a `BindingNode` has finitely many instances
whatever its names are bound to, and the load can make them all:

- from the root, it follows each edge of a call the text selects, then each arm
  an answer takes, gives each answered name its type as its answer is made, and
  follows each onward call whose holder's names arrive;
- from each `OpenCaller` and each holder whose content only the run gives, it
  makes one for each combination of answers the bounds allow.

A refusal in any of them refuses the load, whether or not the program ever
calls the body. Under

```koan
EXPR #(SHOW n :Number) -> Str = #("number")
EXPR #(SHOW s :Str) -> Str = #("string")
EXPR FOR ALL #{Elt: :(Number | Str)} #(DESCRIBE x :Elt) -> Str = #(SHOW x)
EXPR #(FIRST xs :(LIST OF :(Number | Str))) -> Str = #(
  MATCH (xs 0) UNDER Result WITH #{Ok: (DESCRIBE it), _: ("none")}
)
PRINT (FIRST [1 "a"])
PRINT (FIRST ["a" 1])
```

`DESCRIBE` has two instances, both made at load, and the call in `FIRST` picks
one by looking at `it`. The program prints `number`, then `string`. A body asks
of a `FOR ALL` name only what its bound allows, so the one question left over
such a name is which of several candidates runs, and the combinations stay few.

**An `EVAL` makes its code's instances as it enters the code.** It evaluates the
code's graph from the code's entry under the names it binds, follows every call
the code takes, and refuses the code there if any answer refuses. The crate
files each instance under its `BindingNode` and its **view**: the digests of the
content the names that `BindingNode` reads are bound to. A repeated `EVAL` of
one code under one binding takes its instances by one lookup. A view whose every
content the load names is kept for the agent's life. Any other rests in a small
table of its `BindingNode`'s own, where a newer view may take its place, so the
views a program adds as it runs stay bounded.

**Held by handle.** A frame holds one handle per `BindingNode` that owns a
question in its body, taken as it reaches that bind site, and reaches its
enclosers' handles through its closure. A handle is its instance's admission:
one small field per `NameQuestion` its `BindingNode`'s questions can ask,
holding the answer taken or that it was not asked, and one bit per question it
owns, set where a name the question reads has no content and the question has
no answer. The load sizes it per
`BindingNode`. It names no storage, so nothing a frame holds can dangle. A call
whose instance the load knows is entered with its handle, and where a value
picks, the frame tests the value and takes the handle laid for what it finds.

**Dropped and rebuilt.** Instances rest inside the crate. Those the load
makes are frozen with the load, shared by every agent and never freed. Those
an `EVAL` makes rest in one bump its agent lends, under a budget. Past the
budget nothing more rests until the agent resets the bump, dropping them all
at once ([where answers rest](../bindgraph/README.md#instances)). An instance is a function of its
`BindingNode` and its admission, so a read through a handle whose answers
were dropped evaluates the stored questions again, served the handle's own
answers, and no reader can tell. Nothing of the build rests in a run region
but a frame's handles, and the crate keeps no type of a binding: a view holds
digests, and an answered name's type lives for one evaluation. A term
applied to a binding that leaves some of its names open hands back a name for
the term it leaves, named by that term's content, so every evaluation under
that binding names it alike; it is derived again each evaluation and never
kept. A type with a
frame's content written in is a lattice type, and rests in
[the lattice's tiers](type-tiers.md).

**One graph per base.** The program has one graph, laid at the load. Code
composed as the program runs is a base of its own
([where facts are decided](../src/build/README.md#where-facts-are-decided)),
with a graph laid when it is composed, resting in the composition and dropped
with it.

## Refusal

Most refusals are no answer at all: the pass refuses a check that does not hold
at every binding, where the check is written. A refusal only some binding gives
— two candidates that tie there, a check over a `:Type` parameter — is a
`SiteAnswer`, found in the `BoundInstance` of the bind site that owns its
question. A refusal in an instance the load makes refuses the load, worded under
that instance's binding as a frame words it, and placed at the call that entered
the instance. Of an instance's refusals the one reported is the one written
first; across the instances the load makes, an instance's own comes before its
callees', and among callees the one whose call comes first in the text.

**The build refuses what it cannot bound.** Where the build can see that a
piece of text asks for instances without limit, it refuses the text and names
the declaration that would bound them; it does not leave them to the run.
Nothing else limits how many instances a body is given.

**A recursion that grows its type.** Around a closed walk of `PassesName`
and `AnswersName` edges the mappings compose. A result returns only to the
call that asked for it, so a callee called from two places joins no two
callers. Where the composition gives a
`FOR ALL` name a type built over itself, each turn binds the name one level
deeper, and the walk has no last `BoundInstance`:

```text
EXPR FOR ALL #[Item] #(DEEPEN y :Item) -> Number = #(DEEPEN [y])
```

The walk need not be a simple cycle. Under

```text
EXPR FOR ALL #[Left Right] #(MIX a :Left b :Right) -> Number = #(
  LET swapped = (MIX b a)
  MIX a [a]
)
```

each call alone repeats, the first after two turns and the second after one,
but the swap followed by the wrap binds `Right` to `LIST OF Right`. The walks
run over every call the text lays, whichever candidate a binding would select,
so a growing walk is found before anything is bound. A recursion that dispatch
alone would stop at a deeper type is refused too.

The build refuses such a walk, names the name it grows, and asks for a
declared recursive type. A parameter of that type is one type at every depth,
and one instance serves the whole recursion. A walk that only passes names on,
renames them, or passes fixed content somewhere around it repeats after
finitely many turns, and is built. A call through a value lays no edge, so a
cycle that closes through an `OpenCaller`'s callers draws no such walk: the
body's instances are those its bounds allow, and they are finitely many.

## The crate

The graph is its own crate, [`bindgraph`](../bindgraph/README.md), beside
[cellgraph](../cellgraph/README.md) and [lattice](../lattice/README.md). It
names nothing of koan. It is generic over a **fact domain**, which says:

- what a `SiteAnswer` and a `NameQuestion` are, how many answers a
  `NameQuestion` has, and which one a binding gives;
- a content's digest, and whether the load names it;
- the join and the meet of contents, and what an ask answers from a name's
  bounds alone;
- how the term a `PassesName` mapping or an `AnswersName` edge carries is
  applied to a binding;
- which names a term mentions, each bare or inside a type it builds;
- the rigid type of an answered name no answer types.

The embedder also supplies the function that answers one `SiteQuestion` under
a binding, asking only the `NameQuestion`s the text declares for it. Koan's
domain is static types and verdicts over the
[type lattice](../lattice/src/types/README.md), and its function evaluates
one stored question. A koan term is a type written over names, or a closed
rule deferred over them — a piece, a meet, a nominal's declaration, a solve —
which applying runs with the binding written in, as a load with that binding
declared runs it, or a content tree. Applying a tree — a call's unfold, a
view's fit, a retype's collapse — is a closed function of the trees the load
lays and the binding's content. The pass that types the text applies the same
function with names open. Koan names a rigid, and a caller's name left open
inside content it passes, by the name's address in its base, as a derived name
is named by its term, so no two bodies' names meet; and an ask gives each
position bound to open content or a rigid an unknown of its own. A type no
lattice node spells is typed by its term, as a
[derived name](../src/build/README.md#derived-names), which is a name of the graph like
any other.

The crate owns the order in which names are typed, the builder the pass asks,
which bind site owns a question and binds an answered name, the edges, the
knots, the refusal of a walk that grows, and how a `BoundInstance` is found,
made, dropped and rebuilt. It lays what it keeps through `bumpstorage`, the bump
tier the lattice's tables rest on too, and depends on nothing else. It holds
that a name's bounds only narrow as more is bound, for a domain whose own
judgements do. That koan's do is koan's law
([properties](../src/build/README.md#properties)), held by its rules over the
lattice.

Its laws are property tests over generated graphs and bindings. The oracle
is a reference that evaluates the same graph from scratch.

- **One owner.** Every `SiteQuestion` is owned by exactly one `BindingNode`,
  whatever is bound.
- **Bound equals declared.** A `BoundInstance`'s answers equal the oracle's.
- **Order does not matter.** Binding the sites of a chain one at a time, or
  all at once, reaches the same answers.
- **A passed name binds alike.** An instance made through a `PassesName` or
  an `AnswersName` edge equals its `BindingNode`'s own under the binding the
  edge gives.
- **Reuse is exact.** Two bindings share a handle exactly where their
  admissions are equal, and the instance a handle reads equals one made from
  scratch for either.
- **Rebuilt is exact.** A read through a handle equals the read with nothing
  dropped, whatever the budget.
- **Asked early is asked late.** An answer the builder gives while the graph is
  being written is the one the finished graph gives at every binding, and the
  graph does not depend on the order in which names were asked for.
- **Bounds hold.** A name's content lies between its bounds, binding more only
  narrows them, and an answer given from bounds is the answer for every content
  between them.
- **Finite.** A graph in which every name is bound through the text — no
  `OpenCaller`, no name the run binds — reaches finitely many bindings, or is
  refused. A `BindingNode` has finitely many `BoundInstance`s whatever is
  bound.
- **Start anywhere.** An evaluation started at any `BindingNode` and binding
  that another start reached gives the same answers, knots included.
- **A repeated call walks nothing.** Asking again for an instance whose view
  is filed walks no edge.

## In the literature

| Koan | Known as | Source |
|---|---|---|
| A question owned by the bind site where its last input arrives | binding-time analysis | Jones, Gomard and Sestoft, *Partial evaluation and automatic program generation* (1993) |
| Bind sites in a partial order, not two stages | multi-level binding-time analysis | Glück and Jørgensen, *Efficient multi-level generating extensions for program specialization* (1995) |
| A recursion that grows its type, refused | polymorphic recursion, whose inference is undecidable and whose instantiation is unbounded | Henglein, *Type inference with polymorphic recursion* (1993) |

## Open work

- [Elaboration builds the graph](../roadmap/one-build/elaborate-into-the-graph.md)
  — the text typed and the graph built in one pass.
- [Every instance is made at load](../roadmap/one-build/instances-at-load.md)
  — a start from every entry, and no instance made by a run cell outside an
  `EVAL`.
- [A small union split where it is bound](../roadmap/one-build/small-unions-split.md)
- [A module is followed through a value, to a bound](../roadmap/module-tracing/followed-to-a-bound.md)
  — the parts a record or a union parameter binds.
- [The run reads site answers](../roadmap/one-build/run-reads-site-answers.md)
  — the run performing a `SiteAnswer` where it now reads a node's syntax.
- [A scheme inside a type over an encloser's names](../roadmap/types/schemes-inside-types.md)
  — a `FOR ALL` bound inside a type that names an encloser's name.
- [Partial evaluation of the top level](../roadmap/one-build/partial-evaluation.md)
  — values decided at build, over this graph.
