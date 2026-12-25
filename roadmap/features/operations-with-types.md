# Operations that travel with a nominal type

A keyworded definition declared with a `NEWTYPE` or a `UNION`, selected by a
use in another module wherever a value of that type arrives.

**Problem.** A keyworded use's candidates are the builtin overloads at its key
and the registrations visible where it is written
([keyworded uses](../../src/scope/README.md#keyworded-uses)), and the list is
fixed per site ([selection](../../src/dispatch/README.md#selection)). A use in
a quantified body is refused where it is written unless one of those candidates
takes all the name's bound allows. Inside one body that is enough: a callable's body sees a registration
written after it, so an overload added for a new type reaches every use beside
it. Across a module's boundary it is not. A module's generic body never sees
an overload its caller declares for the caller's own type:

```koan
MODULE lib = (
  (EXPR #(SHOW n :Number) -> Str = #("number"))
  (EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Str = #(SHOW x))
)
NEWTYPE Point = :{x :Number, y :Number}
EXPR #(SHOW p :Point) -> Str = #("point")
PRINT
  USING lib SCOPE (TELL (Point {x = 1, y = 2}))
```

```text
error: <input>:3:49: no overload of `SHOW _` admits this argument:
  Elt, which may not satisfy Number
```

A program instead writes `SHOW` into a module, declares a signature for it,
and passes the module through a slot of `TELL`, which opens it with
`USING … SCOPE` ([functors](../../tutorial/12-functors.md)): once in every
callable between the caller and the use.

Nor does a nominal type have one declaring body an operation could be found
from. A type is its content
([a module is its content](../../design/modules.md#a-module-is-its-content),
[recursive groups](../../lattice/src/types/identity.md#recursive-groups-identity-is-the-scc-not-the-declaration)),
so two modules that each write `NEWTYPE Point = :{x :Number}` declare one
type: a `Point` built in the first passes a slot typed at the second's.

**Acceptance criteria.**

- A program declares a keyworded definition with a nominal type, and a
  keyworded use in another module whose argument's type is that type selects
  among the use's own candidates and the type's operations at the use's key.
- The program above prints `point`. `lib` may state the bound its `TELL` needs,
  and is otherwise unchanged.
- Two declarations of one nominal content are one type where they declare the
  same operations and two types where they differ: a value of a `Point`
  declared with a `SHOW` does not pass a slot typed at a `Point` declared
  with none.
- Nothing rooted at the program or the run indexes operations by type: a use
  reaches an operation from the type alone.
- Where the program's text fixes the binding, a use neither its own candidates
  nor the type's operations admit is refused when the program loads, located
  in the body with the call beneath it.
- A structural type carries no operations. With the argument a plain record
  value, `TELL {x = 1, y = 2}`, and `SHOW` declared at
  `:{x :Number, y :Number}`, the program above is still refused.

**Directions.**

- *An operation travels with a nominal type — decided.* Over two
  alternatives. Explicit modules alone stay the language for a structural
  type and for a program that wants two orderings of one type, but their
  plumbing grows with the depth of the calls. A callee whose head states the
  keys it needs, each call site supplying what is visible there, as a
  [code parameter](../../src/scope/README.md#code-parameters) does with
  `NEEDING`, lets two call sites supply different operations for one type.
- *A type's operations are part of its identity — decided.* It keeps one
  answer per type, and matches a module, which is its content. The
  alternatives were every declaring module's operations travelling, which
  needs a table keyed by type rooted at the program, or values that remember
  the module that built them; and each declaration being a type of its own,
  which gives up identity by content. This changes the
  [type lattice](../../lattice/src/types/identity.md)'s identity recipe: the
  designer approved it.
- *What is declared with a type — open.* Every keyworded definition in the
  body that declares the type with a slot typed at it, which needs no new
  spelling but brings a helper written there into the type's identity; or
  only the definitions a spelling marks.
- *Which uses reach a type's operations — open.* Only a use at a slot typed
  at a `FOR ALL` name, where selection is already per binding and the name
  marks the use as open in the text; or every use, so a body holding a
  library's `Point` writes `SHOW p` with no `USING`, at the price that a
  use's candidates wait on its argument's static type, where the shape
  builder fixes them today and refuses a key with no candidate as it refuses
  an unbound name.
- *A nominal type inside a structural one — open.* Whether a use at
  `:(LIST OF Point)` reaches `Point`'s operations.
- *How the run reaches an operation — open.* An operation is a function with
  captures, born in the declaring body's activation. Either the type holds
  its operations as a module holds what it captures, or the call that solves
  a `FOR ALL` name hands them on beside the type parameter it already
  carries.
- *A tie with a visible registration — open.* Recommended: the one tie rule,
  an ambiguity where neither ranks first, since no scope shadows another's
  overload.

## Dependencies

[Libraries as modules](libraries.md) is where this pays most, since a
library's generic body then meets a client's type with no module passed;
neither item waits on the other.

**Requires:** none.

**Unblocks:** none — a leaf.
