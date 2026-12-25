# Every instance is made at load

A program run that makes no instance and judges no type outside an `EVAL`.

**Problem.** The load makes
[instances](../../design/binding-graph.md#instances) from the root alone. A
body no chain of calls from the top level reaches has none until a run cell
binds it: a callable read out of a list, or one a library exports. The run
cell then admits and ranks its candidates, and may find there a refusal the
text already decides. It does the same wherever a call passes a value the
load knew only at a union, and a variable an earlier
[priority class](../../lattice/src/types/solving.md#priority-classes) leaves
unreached is solved by a later class from the type the run carries, which
[a solve that reads static types alone](../../design/binding-graph.md) does not
allow. In this program, which prints `list`, the load lists
no caller of the `FN`, since it is read out of a list:

```koan
EXPR #(SHOW n :Number) -> Str = #("number")
EXPR FOR ALL #[Elem] #(SHOW xs :(LIST OF Elem)) -> Str = #("list")
EXPR FOR ALL #[Elem] #(DESCRIBE v :Elem) -> Str = #(SHOW [v])
LET fs = [(FN :{v :Number} -> Str = #(DESCRIBE v))]
PRINT (MATCH (fs 0) UNDER Result WITH #{Ok: (it {v = 1}), _: ("none")})
```

A member of a `:Module` parameter is typed at the run too, once a call binds the
parameter. Where the slot it is passed at is open and the module's member is
quantified, the call faults after the program has started. This prints `start`
and then finds no overload of `MAP _ OVER _`:

```koan
MODULE nums = (
  (LET zero = 0)
  (LET step = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)))
)
EXPR FOR ALL #[Elt Oth] #(MAP f :(FN :{x :Elt} -> Oth) OVER y :Elt) -> Oth = #(f {x = y})
EXPR #(GO x :Module) -> Str = #(
  (MAP x.step OVER x.zero)
  ("ok")
)
PRINT "start"
PRINT (GO nums)
```

A frame that closes its types as the program runs pays for it at each call. One
call of a body holding 16 modules, each built over the last, takes about 3.6 s in
a release build, where loading the program takes under 0.1 s.

**Acceptance criteria.**

- Outside an `EVAL`, no frame makes an instance, admits a candidate or ranks
  one. A test over the example programs counts none.
- A callable whose callers the load cannot list has an instance for each
  combination of answers its names' bounds allow. The run picks among them by
  testing the values it binds.
- A refusal in such an instance refuses the load, whether or not the program
  ever calls the callable.
- Outside an `EVAL`, no program faults for a type once it has started.
- A module built over a parameter is judged where it is passed. Under

  ```koan
  SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
  SIG HasNumber = #[(VAL s :Number)]
  EXPR #(DOUBLE n :Number) -> Number = #(n)
  EXPR #(OPEN n :Module) -> Number = #(DOUBLE (n :! HasNumber).s)
  PRINT "start"
  ```

  each of these refuses the load and prints nothing. Today the third prints
  `start` and `1`, and each of the others prints `start` and then faults at
  the run: the first two at `(n :! HasNumber)`, the fourth at `(TAKE vb.s)`,
  where `(MK box.p)` states `s` at `Any`
  ([erasing types](../../design/gradual-typing.md#erasing-types-and-opaque-values)):

  ```koan
  EXPR #(LAUNDER y :Str) -> Number = #(
    MODULE m OVER #[y] = ((LET s = y))
    OPEN m)
  PRINT (LAUNDER "a")
  ```

  ```koan
  EXPR #(LAUNDER box :{p :Any}) -> Number = #(
    MODULE m OVER #[box] = ((LET s = box.p))
    OPEN m)
  PRINT (LAUNDER {p = 1})
  ```

  ```koan
  EXPR FOR ALL #[Elem] #(MK x :Elem) -> Shaped = #(
    MODULE made OVER #[x] = ((LET s = x)))
  EXPR #(LAUNDER box :{p :Any}) -> Number = #(DOUBLE (MK box.p).s)
  PRINT (LAUNDER {p = 1})
  ```

  ```koan
  EXPR FOR ALL #[Elem] #(MK x :Elem) -> Shaped = #(
    MODULE made OVER #[x] = ((LET s = x)))
  LET box :{p :Any} = {p = 5}
  LET va = ((MK 5) :| Shaped)
  LET vb = ((MK box.p) :| Shaped)
  EXPR #(TAKE v :(va.Shape)) -> Str = #("taken")
  PRINT (TAKE va.s)
  PRINT (TAKE vb.s)
  ```
- A call through a signature binds a member's `FOR ALL` name that no slot solves
  to the type the signature shows. This prints `start`, and then the `EVAL`
  refuses its code at its entry, where today the fault is at `TWICE`'s return:

  ```koan
  SIG Twicer = #[(EXPR #(TWICE body :Expression AS Ty :Type) -> Ty)]
  MODULE m = (
    EXPR FOR ALL #[Elt] #(TWICE body :Expression AS Ty :Type) -> Elt = #(EVAL body -> Elt)
  )
  PRINT "start"
  USING (m :! Twicer) SCOPE (PRINT (TWICE #(1 + 2) AS Str))
  ```
- A generic call over a union solves its name at the declared union, in every
  instance the union splits into. This prints `list`, where today it prints
  `nums`, since `ID`'s `Elt` is solved from the type `[x]` carries:

  ```koan
  EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)
  EXPR #(SHOW x :(LIST OF Number)) -> Str = #("nums")
  EXPR FOR ALL #[Elt] #(SHOW x :(LIST OF Elt)) -> Str = #("list")
  EXPR #(GO x :(Number | Str)) -> Str = #(SHOW (ID [x]))
  PRINT (GO 1)
  ```
- So does a generic call over a member read off a meet pinned in part, at the
  type the module declares the member at. This prints `list`, `list`, `nums` and
  `nums`, where today it prints `nums` four times:

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
  MODULE unis = (
    (LET zero :(Number | Str) = 0)
    (LET more :(Number | Str) = 1)
  )
  MODULE ints = ((LET zero = 0) (LET more = 1))
  EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)
  EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])
  EXPR #(SHOW xs :(LIST OF Number)) -> Str = #("nums")
  EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #("list")
  EXPR #(LOCAL x :Stack) -> Str = #(
    (LET y :((Counter WITH {Carrier = x.Carrier}) & Stack) = x)
    (SHOW [(ID y.zero)])
  )
  EXPR #(FIELD x :Stack) -> Str = #(
    (LET q :{it :((Counter WITH {Carrier = x.Carrier}) & Stack)} = {it = x})
    (SHOW (WRAP q.it.more))
  )
  PRINT (LOCAL unis)
  PRINT (FIELD unis)
  PRINT (LOCAL ints)
  PRINT (FIELD ints)
  ```
- The instances made and the load's time are recorded over the example
  programs, before and after.

**Directions.**

- *What is left to the run — decided.* Building and running an `EVAL`'s code.
  The run still branches on values, between ways the load has laid.
- *Opt-in or always — decided.* Always: the load prepares what a run may never
  use, since nothing else leaves only `EVAL` to the run.
- *Too many combinations — open.* A callable's answers may multiply past what
  is worth laying. The load refuses it and asks for a narrower declaration; or
  it lays each use's arms apart, and the run tests and takes one per use, as
  [a small union split](small-unions-split.md) does past its limit.
  Recommended: the second.

## Dependencies

**Requires:**

- [A small union split where it is bound](small-unions-split.md) — an instance
  per member, and the arms laid past its limit.
- [A module member is born at its static union](../types/union-members-born-at-static-type.md)
  — every module binder's type known at load.
- [A module is followed through a value, to a bound](../module-tracing/followed-to-a-bound.md)
  — a bound on how many instances one value gives.

**Unblocks:**

- [What the agent tier keeps](agent-tier-keeps.md) — the instances a run still
  makes are an `EVAL`'s.
- [A view hides by type alone](../types/views-hide-by-type.md) — no type read
  off a value as the program runs.
