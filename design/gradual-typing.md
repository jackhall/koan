# Gradual typing

A koan program is typed as far as its declarations reach, where it loads, and
checked by each call for the rest. A program that states its types is refused
early where they decide it; one that leaves them out still runs, and each call
checks what the load could not.

This doc tells that story across the modules that carry it. Each owns its own
part: [the type lattice](../lattice/src/types/README.md) holds the types and the
relations between them, [the elaborator](../src/elaborate/README.md) reads a
written type into a handle, [dispatch](../src/dispatch/README.md) types
expressions and selects candidates, [values](../src/values/README.md) carry
types, and [the body runner](../src/program/README.md#the-body-runner) binds
and retypes at a call.

## Two kinds of type

A type is **concrete** or **parametric**, and the difference is the root of
the design.

- A **concrete** type is one a value can carry: `Number`,
  `LIST OF (Number | Str)`, `:{x :Number}`, a newtype, a module's signature.
  Concrete types form a lattice: one order, with a least upper bound (`join`)
  and a greatest lower bound (`meet`) for every pair.
- A **parametric** type holds a variable no one has solved yet: the `Elt` of a
  `FOR ALL #[Elt]`, a signature's head parameter, or a name only a run binds.
  The type of a quantified callable is a **scheme**: a type over a `FOR ALL`
  group of its own.

A variable is not a type a value has. It stands for a concrete type that a
solve will supply, and until then it is known only by two ends: it lies at or
above a lower end and at or under its declared bound. It is never read as its
bound. Under

```koan
EXPR FOR ALL #[Elt] #(ONLY x :Elt) -> Elt = #(x)
```

`ONLY 1` is a `Number`, not an `Any`: the call solves `Elt` from what it is
given.

So parametric types never enter the lattice's order. They are related by
[*fits*](../lattice/src/types/relations.md#the-relations), which solves: a
scheme fits another type when some instance of it lies under that type. In
Rust the split is three handle types — `KType`, `Parametric` and `Scheme` —
and passing one for another is a compile error
([typed handles](../lattice/src/types/identity.md#typed-handles)).
[The laws](../lattice/src/types/laws.md) says what each side of the split
guarantees and what breaks when the two are mixed, and
[quantified types](quantified-types.md) says where a `FOR ALL` may be written
and what a program writes where it may not.

## Three moments

A type is settled at one of three moments, each solving what the one before
left open.

### Where a type is written

[The elaborator](../src/elaborate/README.md#what-a-type-expression-is) reads a
type expression into a handle. A `FOR ALL` name reads as its variable, so a
callable's declared type is parametric, or a scheme where it declares a group.
A spelling that needs a concrete operand — `&`, an application's head — and is
given a quantified variable is refused, since its value could differ at each
call. Over a name a run binds, a meet is taken where the name is bound, and
every other such spelling loads only where the name's bound guarantees it at
every binding, so a binding never decides whether a spelling is a type
([what a body may ask of a `FOR ALL` name](quantified-types.md#what-a-body-may-ask-of-a-for-all-name)).

### Where the program loads

[One walk](../src/build/README.md#the-one-walk) runs before anything else
does, unit by unit, each unit's type facts before its value facts.

[Its type half](../src/elaborate/README.md#the-type-channel-at-load) types
every written type. Each comes out **closed** (the same at every run),
**rigid** (it names a type a run binds, held as a lexical variable), or
**unknown** (left to the run).

[Its value half](../src/dispatch/README.md#static-types) gives every value
expression a **static type**: an *interval* of types within which
whatever a run carries there must lie. A literal is exact — its two ends meet.
A parameter declared `:(Number | Str)` is at most that. An expression nothing
ascribes is at most `Any`. A generic call is solved over its arguments'
intervals to an interval per variable, and its return is read through them.
An **opaque** value, one read at a type that erases what it holds, is the one
exception: the load holds it at exactly that type, whatever it carries
([erasing types](#erasing-types-and-opaque-values)).

Each candidate of each keyworded call then gets a verdict:

| Verdict | Means | The load |
|---|---|---|
| *never* | no call within the arguments' static types is admitted | drops the candidate; a use left with none is refused |
| *always* | every such call is admitted | may select the winner, which the call then runs without admitting or ranking |
| *maybe* | anything else | leaves the candidate to the call |

The same reading refuses a body that can never satisfy its declared return, an
ascription or an annotated binding that can never hold, and a call by name of an
exactly known function its argument can never satisfy, reading both ends of
the static type and naming the end that decides (`at least` the lower one); it
settles an ascription or annotation that always holds:

```text
no overload of `_ + _` admits these arguments:
  Str, which can never satisfy Number
this body returns Number, which can never satisfy its declared return Str
```

A quantified function written anywhere but the head of a call or a `MODULE` or
`GROUP` member's binding is an instance site, instantiated at the type it is
wanted at there — an annotation, an ascription, a declared return, a slot — or
refused where nothing fixes that type. The load makes the instance where the
text fixes the type, and a binding where the type names what a run binds. A
site whose solve would read the type an argument carries is refused, and an
opaque argument solves it to its erased type
([quantified types](quantified-types.md#where-a-quantified-function-is-instantiated)).

### Where a call runs

Every value carries a concrete type, memoized where the value is laid down
([the type memo](../src/values/README.md#the-type-memo-and-satisfies)). A call
reads its arguments' carried types and does whatever the load left:

1. it **admits** each remaining candidate, solving a quantified candidate's
   group ([the unifier](../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind))
   from what the load knows of each argument — the upper end of its static
   type, at a slot that solves, an opaque argument's erased type among them —
   and from the carried type only where the load knows nothing
   ([contributions](../src/dispatch/README.md#static-types));
2. it **ranks** the admitting candidates
   ([selection](../src/dispatch/README.md#selection));
3. it **binds** each variable to its least instance, a concrete type, and
   **retypes** each argument to its parameter's declared type and the result
   to the declared return.

A retype is what makes a declaration a contract at run time: after it, the
value's type is what the declaration says, at every depth a reader sees. Every
type that is one type re-stamps the value at itself — a list, dict or record
type, a nominal or a family's application, a function type or an expression
shape, a code kind, a kind, a signature type — so a member read through a
module and a call through a function see exactly the declared type, as a field
read through a record value does. A retype to a record type keeps at `Null`
each field the record value's own type lacks or has at exactly `Null`:
`{x = 1, y = null} :! :{x :Number, y :(Number | Null)}` carries
`{x :Number, y :Null}`. A signature type re-stamps a module at each of its
applications the module fits, pinned at what *fits* solves for each head
parameter left open; each run pins afresh, so the load calls such a retype
exact only where it computes the pins itself. A union keeps each variant's own
type, and `Any` and `Value` re-stamp nothing, nor do `Module` and `Code`, which
every module and every quote satisfies. A `MODULE` or `GROUP` member annotated
at a union is nonetheless born at it: the module's signature declares the
member at the union, while its value keeps its own variant, so after
`UNION Maybe = #{Some: Number, None: Null}`,
`MODULE m = (LET s :Maybe = (Maybe.None null))` is `SIG (s: :(None | Some))`,
and a retype of `m` to a signature declaring `(VAL s :Shape)` pins `Shape` at
the union. A member annotated at `Module` or `Code` is born at what it
carries, so a member read through it loads as through a plain binder. The load
closes a retype to an erasing type at that type itself, the value opaque
([below](#erasing-types-and-opaque-values)). A knot member — a function, a
module, a quote's code, a data node — takes the type as a header beside it, as
a record value carries its own
([the type memo](../src/values/README.md#the-type-memo-and-satisfies)), and a
member a cyclic component ties under an annotation is born at it, so a fellow
reaching it through the knot sees the declared type too. A callee seen at a
type other than the one its body declares is called at the type it shows: its
arguments are admitted and retyped there before it binds them, and its result
is retyped to the return it shows.

## Erasing types and opaque values

A type `Value` lies under — `Any`, `Value`, `Value | Type`, `Value | Code` —
**erases** what a value seen at it holds. It names no type the load can trace,
so the load types no binder by it and reads no value through it.

**On a binder or a return, an erasing type is refused.** Written bare as a
callable's slot type, its declared return, an `EVAL`'s declared result or a
`LET`'s annotation, in an `EXPR`, a `FN` and a signature's keyworded head
alike, it refuses the load, and the refusal names what to write: a `FOR ALL`
name for a slot, which each call solves, and for a return
the static type the load gives the body, where one can be written. An `EVAL`
declares its result as a return does: code states no result, since it exists
at every stage of construction, so the `EVAL` that runs it checks and stamps
the result. `Module` is refused as a declared return and an `EVAL`'s result
too, and a functor declares a signature
([modules](modules.md#declaring-a-modules-type)); a `:Module` slot and a
`-> Code` return load. Inside a type an erasing type stays — a record type's
field, a container's element, a function type's parameter or return, a
`FOR ALL` bound and a signature's `VAL` member — since a program may never
need what it hides.

A callable generic over its result takes the type as a `:Type` parameter and
returns it:

```koan
EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(
  EVAL body -> Ty
  EVAL body -> Ty
)
LET n :Number = (TWICE #(1 + 2) AS Number)
PRINT n
```

prints `3`, its `LET` settled at load. `Ty` is a variable of `TWICE`'s own
group, which its slot binds: every call solves it to the type that slot's
argument names, keyworded, by name, or through a signature that declares `TWICE`
([a head reading its parameters](../src/elaborate/README.md#a-head-reading-its-parameters)).
`TWICE #(1 + 2) AS Str` faults at its `EVAL`. Two rules keep every call's
type one the load reasons about. Such a callable is read only at the head of
a call, so a program passes it in a `FN` that writes the type,
`FN :{body :Expression} -> Number = #(TWICE body AS Number)`, or in a module
typed by a signature that declares it. And its type argument is written as a
type, as an `EVAL`'s declared result is, so no call's type waits on a type
value the run computes. A `FOR ALL` name only the return reads is not this
spelling: no argument solves it.

**A value read at an erasing type is opaque.** An expression is opaque where
its static type is exactly an erasing type: a read of a field, an element or a
`VAL` member declared at one, a call's result through a function type
returning one, a call whose `-> Ty` return is given one, a name bound to one,
and, in a callee's instance, a slot declared at a `FOR ALL` name bound to
one. The load holds an opaque value at the point of its erased type —
`[Any, Any]` at `Any`, never `[Never, Any]` — whatever it carries. Its static
type is the type the program holds it at, not a bound on the type it carries.
A value the load knows nothing of is another thing: it is unknown,
`[Never, Any]`, and the call decides it.

**An opaque value is held, never read.** It is held where a `LET` binds it, a
container or a record value is built over it, it is written into a template
or a `JOIN`, it is printed, and a call passes or returns it at a type that
erases under the call's binding: an erasing type, or a `FOR ALL` name bound to
one. A container or a record value built over it is exactly its type with the
erased type in the value's place, so `[box.p]` is exactly `LIST OF Any`. Every
other use reads it, and refuses the load, naming the read that made the value
opaque: a field or member read off it, an application of it, a comparison, a
`MATCH … WITH` guard or a `:!` over it, and passing, annotating or returning
it at any other type, among them a `FOR ALL` name an earlier priority class
solved to a type that does not erase, and a return whose name a binding
narrows. A use whose judgement the load would leave to the run is refused all
the same. Under

```koan
EXPR #(GRAB box :{p :Any}) -> Number = #(box.p.z)
```

`GRAB` refuses the load, naming `box.p`. Declared `box :{p :{z :Number}}`, it
loads, and the call `GRAB {p = {x = 1}}` refuses the load. A value built over
an opaque one hands on no more than it does, so this refuses the load, since
`[box.p]` is exactly `LIST OF Any`:

```koan
EXPR #(DOUBLE xs :(LIST OF Number)) -> :(LIST OF Number) = #(xs)
EXPR #(LAUNDER box :{p :Any}) -> :(LIST OF Number) = #(DOUBLE [box.p])
PRINT (LAUNDER {p = 1})
```

Since an opaque value is exact, the verdicts the load already reaches decide
its uses: its lower end lies outside every slot that does not erase, so such a
slot is *never*, and a slot that is a bare `FOR ALL` name is *always*, solved
to exactly the erased type. A callee's instance under that binding holds the
slot opaque and refuses what an opaque value is refused, in its body with the
call beneath it, and a selection keeps a generic candidate that admits the
value. A rule of its own refuses only where exactly `Any` is admitted: a
comparison, a `MATCH … WITH` guard, a `:!`, and a use the load would leave to
the run.
Under

```koan
EXPR #(SHOW n :Number) -> Str = #("number")
EXPR #(SHOW s :Str) -> Str = #("string")
EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Str = #(SHOW x)
EXPR #(RELAY box :{p :Any}) -> Str = #(TELL box.p)
```

`RELAY` refuses the load in `TELL`'s body: `TELL box.p` binds `Elt` to `Any`,
and no `SHOW` takes `x` there. With
`EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #("any")` beside the two,
`RELAY {p = 1}` loads and returns `"any"`.

**The run is unchanged.** A value keeps the type it carries, and a retype to
an erasing type re-stamps nothing. An opaque argument contributes its erased
type at a call as at the load, so a `FOR ALL` name it solves is bound to the
erased type at both: under `EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> Elt`,
`KEEP box.p` is one instance whether `box.p` holds a `Number` or a `Str`.
Printing an opaque value shows what it holds: `PRINT box.p` over `{p = 1}`
prints `1`. A field of an `Error` payload that holds the offending value, such
as `Returned`'s `value` and `NoArm`'s `scrutinee`, is declared `Any`, so a
handler prints it and reads nothing off it.

## The load and the run agree

Gradual typing is sound only under one rule: **a verdict the load reaches
holds under every binding of the names it leaves open.** The load decides
exactly what the declarations decide, and never guesses, and binding more of a
program's names only narrows an answer, never reverses it: the binding graph's
[monotone law](../src/build/README.md#properties). A run is one such binding.
It binds each name to a type read off what its values carry, which lies within
the ends the load gave the name, so every verdict the load reached holds there.
Where what a value carries would bind a name past those ends, the run is
designed to bind it within them, as a call solving from the upper end of an
argument's static type does ([where a call runs](#where-a-call-runs)).

- A static type is an interval, and every rule maps both ends. Reading only an
  upper end claims a value is exactly what it is at most.
- An opaque value is exact at its erased type whatever it carries, so the run,
  which leaves the carried type as it is, reproduces each verdict over it: an
  opaque argument contributes its erased type at a call, a call runs the
  winner the load selected, and a use the load would leave to the run is
  refused at load.
- A lexical variable stands for whatever a run binds, so a relation over one
  must hold for every binding. The load compares a rigid type only along the
  lexical chain it was typed in, and from outside reads it through its
  declared bound —
  [`bound_above`](../lattice/src/types/solving.md#substitute-then-ask) by
  variance, or the bound itself at a covariant position, as a field read
  does.
- Where a relation holds at some bindings and not others, the answer is
  *maybe* or *unknown*, and the call decides.
- A static solve naming a lexical variable is written over the variable where
  a run, binding each variable,
  [reproduces it](../lattice/src/types/solving.md#the-unifier-collects-it-does-not-bind),
  and otherwise as far as its report allows. A solve that fails only at
  conditions is written over the variable on each condition's *fits*
  question, and a meet over a name is a derived name. A solve that reads a
  variable through its bound is neither: it is stored whole and decided where
  the variable is bound
  ([where a solve is decided](binding-graph.md#where-a-solve-is-decided)).

Under `EXPR #(WHICH x :Number) -> Str`, `WHICH a` over a parameter
`a :(Number | Str)` is *maybe*: `a` may carry a `Number`. The load reads an
argument as exactly its upper end only where the call itself solves from it:
under `EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Str`, `PAIR a WITH b`
over parameters `a :(Number | Str)` and `b :(Number | Str)` binds `Elt` to
`Number | Str` at every run, so it is *always*.

**One judgment, one function.** Where the load and the run make the same
judgment — which survivor a call runs, whether a retype makes a type exact,
whether an argument's lower end lies outside a slot, whether an ascription is a
view — both call one function, so the two cannot drift and no check holds two
copies equal. Debug builds check the rule itself on every run: a finished
value's carried type lies within its node's static type, at both ends, a node's
whose static type's lower end is an erasing type under its upper end alone, and each
argument a call binds carries a type under its slot at the solution. A property
law holds a narrowed call to selection over the full candidate list
([testing](../src/dispatch/README.md#testing)).

## In the literature

| Koan | Known as | Source |
|---|---|---|
| A program typed where it states types and checked by the call elsewhere | gradual typing | Siek and Taha, *Gradual typing for functional languages* (2006) |
| The load refuses only what can never succeed (*never*), and guesses nothing | success typings | Lindahl and Sagonas, *Practical type inference based on success typings* (2006) |
| A static type as an interval of the types a run can carry | a gradual type read as the set of static types it stands for | Garcia, Clark and Tanter, *Abstracting gradual typing* (2016) |
| A variable solved from lower and upper contributions to its least instance | local type argument synthesis: collect bound constraints, pick the minimal solution | Pierce and Turner, *Local type inference* (2000) |
| A variable known by two ends; read from above or below by variance | polar types and bisubstitution | Dolan and Mycroft, *Polymorphism, subtyping, and type inference in MLsub* (2017) |
| Selection among overloads by the carried types, ranked by specificity | multiple dispatch over a subtype lattice with unions | Zappa Nardelli et al., *Julia subtyping: a rational reconstruction* (2018) |
| Polymorphism on declarations, modules for the rest | type schemes and the ML module system | [quantified types](quantified-types.md#in-the-literature) |

Koan differs from the gradual-typing sources in one respect that the rest of
the design follows from: `Any` is the lattice's top and a value always carries
a concrete type, so the run checks by the order and *fits*, never by a
consistency relation or a cast inserted at load. Nor is an opaque value the
sources' dynamic type `?`, which may be used at any type: the load holds it at
`Any` and refuses every read of it.

It also does not aim at the *gradual guarantee* (Siek, Vitousek, Cimini and
Boyland, *Refined criteria for gradual typing*, 2015), under which removing an
annotation changes no result. A koan annotation is a contract a value is
retyped to, and dispatch selects by the type a value carries, so an ascription
changes what a reader sees and which overload runs.

## Where each piece lives

| Piece | Owner |
|---|---|
| Concrete and parametric handles, the order, *fits*, `join`, `meet` | [type lattice: relations](../lattice/src/types/relations.md), [identity](../lattice/src/types/identity.md) |
| The laws and what breaks without them | [type lattice: laws](../lattice/src/types/laws.md) |
| The solve, intervals, priority classes, verdicts | [type lattice: solving](../lattice/src/types/solving.md) |
| A written type read into a handle; closed, rigid, unknown | [elaborator](../src/elaborate/README.md) |
| Static types, static selection, instance sites, the return, ascription and annotation checks, erasing types refused on a binder or a return, opaque values | [dispatch: static types](../src/dispatch/README.md#static-types) |
| Admission and ranking at a call | [dispatch: selection](../src/dispatch/README.md#selection) |
| A value's carried type, `satisfies`, retyping | [values: the type memo](../src/values/README.md#the-type-memo-and-satisfies) |
| Binding arguments and holding the return contract | [program: the body runner](../src/program/README.md#the-body-runner) |
| Where a load-time type is stored | [scope: load-time types](../src/scope/README.md#load-time-types) |
| Where a run-built type lives, and how it crosses with a value | [type lattice: storage](../lattice/src/types/identity.md#storage-a-root-and-its-branches), [values: crossing](../src/values/README.md#crossing) |
| A fact the load left open, decided by an instance of the binding graph | [the binding graph](binding-graph.md#instances), [build: instances at run](../src/build/README.md#instances-at-run) |

## Open work

- [Types](../roadmap/types/README.md) — the project's open
  items.
- [A nested projection](../roadmap/types/nested-projection.md)
- [A view hides by type alone](../roadmap/types/views-hide-by-type.md)
- [A check over a `FOR ALL` name holds at every binding](../roadmap/types/checks-at-every-binding.md)
  — a check a binding or a union's member decides, refused at load.
