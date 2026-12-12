# What a `FOR ALL` group states of its names

The constraints a `FOR ALL` group declares on a name, redesigned past one
upper bound.

**Problem.** A `FOR ALL` group maps each name to one closed upper bound
([bounds](../../src/elaborate/README.md#what-a-type-expression-is)), and a
body knows of the name what that bound declares and nothing more
([what a body may ask of a `FOR ALL` name](../../design/quantified-types.md#what-a-body-may-ask-of-a-for-all-name)).
Six things a body needs of a name have no bound that says them:

- **A type the name lies above.** A name at a contravariant position, or one
  a body builds a value at
  ([bounded from below](bounds-from-below.md)), needs a type under it. In

  ```koan
  EXPR FOR ALL #[Elt] #(CALLS f :(FN :{x :Elt} -> Elt)) -> Elt = #(f {x = 1})
  PRINT (CALLS (FN :{x :Str} -> Str = #(x)))
  ```

  the body needs `Number` under `Elt`, and the call is refused inside
  `CALLS`: "this argument is `:{x :Number}`, which can never satisfy the
  parameters `:{x :Str}`". In

  ```koan
  EXPR FOR ALL #{Elt: :{size :Number}} #(FRESH x :Elt) -> Elt = #({size = 1})
  PRINT (FRESH {size = 5, width = 2})
  ```

  the body needs `:{size :Number}` under `Elt`, and the call is refused
  inside `FRESH`: "this body returns `:{size :Number}`, which can never
  satisfy its declared return `:{size :Number width :Number}`".
- **A type the name shares no value with.** No bound says `Elt` is anything
  but `Number`. `EXPR FOR ALL #[Elt] #(x :Elt + y :Elt) -> Str = #("mine")`,
  written for what the builtin `+` does not take, meets it at `Number`, so
  [the overlap check](../../src/dispatch/README.md#the-overlap-check) refuses
  it.
- **A relation between two names of one group.** A bound names no variable
  ([limits](../../design/quantified-types.md#limits)), so a group says
  neither that `Sub` lies under `Super` nor that `Elt` and `Key` are apart:
  `EXPR FOR ALL #[Elt Key] #(EITHER x :(Elt | Key)) -> :(Elt | Key) = #(x)` binds both
  names to the argument's type, since nothing says which one it belongs to.
- **A shape with its pieces left open.** No type lies above every function
  type: `FOR ALL #{Fun: :(FN :{} -> Any)}` does not admit a function over
  `x`, and `:(FN :{x :Never} -> Any)` does not admit one over `y`. A bound
  that is a union of shapes admits each, and which one a binding is stays the
  binding's:

  ```koan
  EXPR FOR ALL #{Elt: :((LIST OF Any) | (MAP Number -> Any))} #(AT xs :Elt) -> Str = #(PRINT (xs 0))
  AT [5, 6]
  AT {0: "z"}
  ```

  loads, and each call reads its element, the read's rule chosen per binding.
- **One of a closed set.** `Elt: :(Number | Str)` admits the union itself as
  a binding, so a body cannot be judged once per member
  ([a check settled arm by arm](checks-by-arm.md)).
- **A use some candidate admits.** A keyworded use over the name is selected
  per binding, and no bound says a candidate admits every binding
  ([unplanned work](README.md#unplanned-work)).

**Acceptance criteria.**

- [Quantified types](../../design/quantified-types.md) states what a
  `FOR ALL` group declares of a name and how each constraint is written, and
  its table of what a body may ask of a name reads every constraint the
  group may declare.
- Each of the six needs above is ruled there: a constraint a group declares,
  with its spelling, or a refusal with the spelling a program writes
  instead.
- Each constraint ruled in has acceptance criteria in a roadmap item, a new
  one or [bounded from below](bounds-from-below.md), which admit the program
  above that needs it.
- [A check over a `FOR ALL` name](checks-at-every-binding.md) names, for each
  check it refuses, the constraint whose declaration admits it or says that
  none does, and states its criterion on applying a value typed by a
  `FOR ALL` name over the ruled constraints.
- Each change the ruling asks of the
  [type lattice](../../lattice/src/types/README.md) is listed beside the
  [laws](../../lattice/src/types/laws.md) it touches.

**Directions.**

- *What the constraints are measured against — open.* The questions the
  graph asks of a name, an order question from either side and a
  disjointness question
  ([question compression](../one-build/README.md#unplanned-work)), so every
  check the load refuses over a name has a declaration that admits it; or
  the six needs taken one by one. Recommended: the graph's questions.
- *How a constraint is written — open.* A group's dict maps each name to one
  bound quote today. The spelling is the designer's to rule, and none is
  proposed here.
- *What carries a bound from below to a call — open.* (1) A quantified
  variable gains a lower end beside its bound, as a lexical variable has
  ([the node vocabulary](../../lattice/src/types/vocabulary.md#the-node-vocabulary)),
  and the solve joins it into the variable's lower contributions. (2) The
  declaration keeps the lower bound beside its scheme, and admission checks
  the solution against it. Either changes the
  [type lattice](../../lattice/src/types/README.md) or what a scheme's
  identity is.
- *A shape — open.* A constraint on the name that names its family and
  leaves its pieces open; or the piece quantified in the slot,
  `xs :(LIST OF Elem)`, which re-stamps the argument at the slot's type.
- *A closed set — open.* A constraint admitting each member and never their
  union, the body judged once per member as
  [a small union split](../one-build/small-unions-split.md) instances it; or
  the union bound kept, and a check narrowed arm by arm.
- *A use some candidate admits — decided.* No constraint: a signature the
  caller passes as a module, as a program writes today. Selection stays each
  binding's ([a check over a `FOR ALL` name](checks-at-every-binding.md)), so
  no check is refused for want of one, and a load-time coverage check is
  [unplanned work](README.md#unplanned-work).
- *A predicate type — open.* A type of the values of a base type that pass a
  check, such as a `Length` no negative `Number` inhabits. It constrains
  values and not a name, so it is no group constraint, though once declared
  it is a bound like any other; `NEWTYPE Length = Number` is the nearest
  spelling today, and a `Number` slot does not admit its value. Admission
  trusts the carried type, so the check runs once, where a value is retyped
  to the predicate type; the order decides no implication between two
  predicates, so two predicate types are related only where declared; and
  arithmetic over one gives the base type. Recommended: an item of its own.

## Dependencies

[Bounded from below](bounds-from-below.md) leaves its spelling and what
carries its bound to a call to this ruling, and reaches it through the item
below.

**Requires:** none.

**Unblocks:**

- [A check over a `FOR ALL` name holds at every binding](checks-at-every-binding.md)
  — the constraints its refusals ask for.
