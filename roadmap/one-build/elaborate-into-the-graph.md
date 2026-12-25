# Elaboration builds the graph

One pass that types the text and writes the binding graph as it goes.

**Problem.** The load types the whole text in
[the walk](../../src/dispatch/walk.rs), settles it in the folds,
and lays the graph from what both recorded. Laying a question needs types, so
the typing runs first, and it runs without the graph. The walk therefore
keeps its own copy of what [`bindgraph`](../../bindgraph/README.md) does:
the order names depend on each other, which bind site owns what, how a
recursion is typed, and memos of each. A fault in one copy is no fault in the
other, and a rule that meets an undecided answer has to record something for
the fold to read, where several record "no".

It also types some programs wrongly, and so refuses them, faults or panics in
them, or prints a wrong type. The programs are under the acceptance criteria.
Two of them fail because a generic call's result, where an argument may be
`Any` under a binding, is read between two ends
([`registered_return`](../../src/dispatch/walk.rs)): a function in it then
takes `Never`, and no quantified slot solves its name from that. Where the
return at `Never` *fits* the return at `Any`, the walk reads the result at
`Any` instead, pins included. *Fits* is no order, and a pin read at `Any` lies
above no other ([the law](../../lattice/src/types/laws.md)), so that reading is
no upper bound in the order. No program is known to go wrong by it.

**Acceptance criteria.**

- Each expression's typing rule runs once. It asks the graph's builder for
  each judgement, and only a judgement a binding may change is asked again.
- `src/dispatch/walk/`, `src/build/folds.rs`, the frontiers of the unit
  records, and the half of [`lay.rs`](../../src/build/lay.rs) that turns
  records into a text are gone, and with it the builder's `keep`, which
  keeps an ask without asking it. The typing rules are in
  [`src/elaborate/`](../../src/elaborate/README.md).
- No rule takes an undecided answer for "no". The candidates a
  `USING … SCOPE` header surfaces are a question the graph holds, and
  `header_picks` in [`layout.rs`](../../src/knot/module/layout.rs) no longer
  gives up where a binding may make two members one.
- A call whose callee recurs through it is typed by the crate's rule for a
  knot that carries one type.
- Where a frame stores each type, a quote's own refusal, which parts are held
  and which captures a solve names are facts the pass records of a body.
- A quantified slot solves its name from a function a generic call returns,
  whatever the call was given. This prints `eaten`:

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  MODULE ints = (LET zero = 0)
  EXPR FOR ALL #[Elt] #(LOSE x :(Counter WITH {Carrier = Elt})) -> :{it :Counter} = #({it = x})
  EXPR FOR ALL #[Elt] #(EATER x :Elt) -> :(FN :{v :Elt} -> Str) = #(
    (FN :{v :Elt} -> Str = #("eaten"))
  )
  EXPR FOR ALL #[Elt] #(APPLY f :(FN :{v :Elt} -> Str) TO y :Elt) -> Str = #(f {v = y})
  EXPR FOR ALL #{Wide: Counter} #(GO x :Wide) -> Str = #(
    (LET zero = (LOSE x).it.zero)
    (APPLY (EATER zero) TO zero)
  )
  PRINT (GO ints)
  ```

  This prints `any`:

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  MODULE ints = (LET zero = 0)
  EXPR FOR ALL #[Elt] #(LOSE x :(Counter WITH {Carrier = Elt})) -> :{it :Counter} = #({it = x})
  EXPR FOR ALL #[Elt] #(EATER x :Elt) -> :(FN :{v :(Counter WITH {Carrier = Elt})} -> Str) = #(
    (FN :{v :(Counter WITH {Carrier = Elt})} -> Str = #("eaten"))
  )
  EXPR #(TAKE f :(FN :{v :(Counter WITH {Carrier = Str})} -> Str)) -> Str = #("strs")
  EXPR FOR ALL #[Elt] #(TAKE f :(FN :{v :(Counter WITH {Carrier = Elt})} -> Str)) -> Str = #("any")
  EXPR FOR ALL #{Wide: Counter} #(GO x :Wide) -> Str = #(TAKE (EATER (LOSE x).it.zero))
  PRINT (GO ints)
  ```

- A pin holds through one annotation after another. This prints
  `:(LIST OF Number)` and `ok`, where today it prints `Any` and `ok`:

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]
  MODULE ints = (LET zero = 0)
  EXPR FOR ALL #[Elt] #(LIFT m :(Counter WITH {Carrier = Elt})) -> :(Stack WITH {Carrier = :(LIST OF Elt)}) = #(
    MODULE up OVER #[m] = ((LET zero = [m.zero]) (LET more = [m.zero]))
  )
  EXPR #(GO x :Counter) -> Str = #(
    (LET one :(Counter & Stack) = (LIFT x))
    (LET two :Stack = one)
    (PRINT :(two.Carrier))
    ("ok")
  )
  PRINT (GO ints)
  ```

- A body waits on what its own types read, and not on all that the statement
  around it does. Both programs print `ok`, where today the `FN`'s birth reads
  the module its own call is about to make, and the interpreter panics:

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  MODULE ints = (LET zero = 0)
  EXPR FOR ALL #[Elt] #(MAKE x :Elt) -> :Counter = #(MODULE built OVER #[x] = (LET zero = x))
  EXPR #(GO v :Counter) -> Str = #(
    (LET made = (MAKE [((FN :{p :(v.Carrier)} -> :(v.Carrier) = #(p)) {p = v.zero})]))
    ("ok")
  )
  PRINT (GO ints)
  ```

  ```koan
  SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
  MODULE ints = (LET zero = 0)
  EXPR FOR ALL #[Elt] #(MAKE x :Elt) -> :Counter = #(MODULE built OVER #[x] = (LET zero = x))
  EXPR #(SHOW c :Counter) -> Str = #("ok")
  EXPR #(GO v :Counter) -> Str = #(
    SHOW (MAKE [((FN :{p :(v.Carrier)} -> :(v.Carrier) = #(p)) {p = v.zero})])
  )
  PRINT (GO ints)
  ```

- A member is read at one type however the module it is read off is held: as the
  parameter, through a `LET`, a `MATCH` or a `MODULE` body, or as a record's
  field. Each program here is one its bound allows, and is refused today.

  A record holds no quantified function, so a call of one its field holds loads,
  whatever else the signature declares.
  This prints `4`, as `m.k.g.z {x = 3}` does, and so does the body
  `(LET q = m) (q.g.z {x = 3})` over `Elt: Has`, given `one`:

  ```koan
  SIG Has = #[
    (VAL f :(FN :{x :Number} -> Number))
    (VAL g :{z :(FN :{x :Number} -> Number)})
  ]
  SIG Outer FOR ALL #{Inner: Has} = #[(VAL k :Inner)]
  MODULE one = (
    (LET f = (FN :{x :Number} -> Number = #(x + 1)))
    (LET g = {z = (FN :{x :Number} -> Number = #(x + 1))})
  )
  MODULE outer = (LET k = one)
  EXPR FOR ALL #{Elt: Outer} #(GO m :Elt) -> Number = #(
    (LET q = m.k)
    (q.g.z {x = 3})
  )
  PRINT (GO outer)
  ```

  This prints `4`, as the body `(LET q = m) (q.f {x = 3})` does, and so does the
  body `(MODULE q OVER #[m] = (LET w = m)) (q.w.f {x = 3})`:

  ```koan
  SIG Has FOR ALL #{Held: :(FN :{x :Number} -> Number)} = #[(VAL f :Held)]
  MODULE one = (LET f = (FN :{x :Number} -> Number = #(x + 1)))
  EXPR #(GO m :Has) -> Number = #(
    (LET q = (MATCH 1 WITH #{0: m, _: m}))
    (q.f {x = 3})
  )
  PRINT (GO one)
  ```

  This prints `3` and `ok`, as it does with `Outer` declaring `(VAL k :Step)`:

  ```koan
  SIG Step FOR ALL #[Held] = #[(VAL c :Held) (VAL next :(FN :{x :Held} -> Held))]
  SIG Outer FOR ALL #{Inner: Step} = #[(VAL k :Inner)]
  MODULE one = ((LET c = 2) (LET next = (FN :{x :Number} -> Number = #(x + 1))))
  MODULE outer = (LET k = one)
  EXPR #(GO m :Outer) -> Str = #((PRINT (m.k.next {x = m.k.c})) ("ok"))
  PRINT (GO outer)
  ```

- A path reads a type member off a meet's part through a `LET` as it does
  directly. This prints `Number` and `ok`, as reading `:(m.k.Held)` does, where
  today it stops in the body with `SIG (c: Number) has no member Held`:

  ```koan
  SIG Leaf FOR ALL #[Held] = #[(VAL c :Held)]
  SIG Mid FOR ALL #{Inner: Leaf} = #[(VAL k :Inner)]
  SIG Extra = #[(VAL e :Number)]
  MODULE leaf = (LET c = 2)
  MODULE mid = ((LET k = leaf) (LET e = 1))
  EXPR #(GO m :(Mid & Extra)) -> Str = #((LET q = m.k) (PRINT :(q.Held)) ("ok"))
  PRINT (GO mid)
  ```

- A read of a name the value never has is refused where it is written, called or
  not. Each program below prints nothing, where today each prints `start` and
  stops in the body. A `Number` has no field `n`, read through `LET q = m.r`
  too:

  ```koan
  SIG Leaf = #[(VAL c :Number)]
  SIG Mid = #[(VAL r :{a :Leaf})]
  MODULE leaf = (LET c = 2)
  MODULE mid = (LET r = {a = leaf})
  EXPR FOR ALL #{Elt: Mid} #(GO m :Elt) -> Str = #((PRINT m.r.a.c.n) ("ok"))
  PRINT "start"
  PRINT (GO mid)
  ```

  `Module` declares no member `c`, read through `LET q = m` too:

  ```koan
  MODULE one = (LET c = 2)
  EXPR FOR ALL #{Elt: Module} #(GO m :Elt) -> Str = #(PRINT :(m.c.Missing))
  PRINT "start"
  PRINT (GO one)
  ```

  `Leaf` declares no `Missing`, read off a view made in a body too, and nor does
  what `m.t.k.c` holds:

  ```koan
  SIG Leaf FOR ALL #[Held] = #[(VAL c :Held)]
  SIG Mid FOR ALL #{Inner: Leaf} = #[(VAL k :Inner)]
  SIG Top FOR ALL #{Middle: Mid} = #[(VAL t :Middle)]
  MODULE leaf = (LET c = 2)
  MODULE mid = (LET k = leaf)
  MODULE top = (LET t = mid)
  LET m = (top :| Top)
  PRINT "start"
  PRINT :(m.t.k.Missing)
  ```

- No body stops on the type of a function member it reads: such a program either
  prints nothing, refused at load, or runs to its end. A module may declare the
  member quantified and still fit the signature, and each body below then prints
  `start` and stops with
  `member f is quantified, and no type was known to instantiate it at`, or with
  `this value is Any, which may not satisfy its annotation`. With

  ```koan
  SIG Has = #[(VAL f :(FN :{x :Number} -> Number))]
  SIG Outer FOR ALL #{Inner: Has} = #[(VAL k :Inner)]
  MODULE one = (LET f = (FN FOR ALL #[Que] :{x :Que} -> Que = #(x)))
  MODULE outer = (LET k = one)
  ```

  in front, a list or a record holding the member, `{z = m.f}` as `[m.f]`, and
  `[m.k.f]` over `m :Outer`:

  ```koan
  EXPR FOR ALL #{Elt: Has} #(GO m :Elt) -> Str = #((LET l = [m.f]) ("ok"))
  PRINT "start"
  PRINT (GO one)
  ```

  the member of a module a record holds, passed as an argument too:

  ```koan
  EXPR FOR ALL #{Elt: Outer} #(GO m :Elt) -> Number = #(
    (LET q = {w = m.k})
    (LET g :(FN :{x :Number} -> Number) = q.w.f)
    (g {x = 3})
  )
  PRINT "start"
  PRINT (GO outer)
  ```

  and of one a `MODULE` body holds, also where `Has` declares `f` at a head
  parameter bounded by that function type:

  ```koan
  EXPR #(GO m :Outer) -> Number = #(
    (MODULE q OVER #[m] = (LET w = m.k))
    (LET g :(FN :{x :Number} -> Number) = q.w.f)
    (g {x = 3})
  )
  PRINT "start"
  PRINT (GO outer)
  ```

- The upper end of what a call returns lies above, in the lattice's order, every
  type a binding gives it. No rule picks an end by a *fits* answer.
- Every other program prints what it printed, and every refusal reads as it did.

**Directions.**

- *Types on demand — decided.* A rule that needs the type of a name not yet
  typed has it typed then. No pass orders the text first.
- *What an ask leaves — decided.* Nothing where it is answered at every
  binding. Otherwise a question, whose reads are the names its asks and arms
  mention.
- *How the rules move — open.* All at once, or one expression shape at a time
  with the walk reading the builder meanwhile.
- *A name answered at another bind site — open.* Laid once per body reading it,
  at the body's closing site; or derived by the crate where an earlier binding
  node binds it. Recommended: the first, which no program yet shows to fall
  short.
- *A term no binding closes — open.* A name made for that call, as today; or the
  crate's rigid, under which two readers of one such term no longer relate.

## Dependencies

**Requires:** none — foundation.

**Unblocks:**

- [An `EVAL` types its code before it runs](eval-typed-at-entry.md) — the pass
  an entry runs over its code.
- [The run reads site answers](run-reads-site-answers.md) — where each
  expression shape's rule lives.
- [A small union split where it is bound](small-unions-split.md) — a body
  typed once per member.
- [Every instance is made at load](instances-at-load.md) — a stored question
  for each answer an instance takes.
- [A function member read off a `FOR ALL` name is one its signature declares](../types/function-members-at-their-bound.md)
  — one rule for a member read.
- [A field every member of a union bound has](../types/fields-every-member-has.md)
  — one rule for a field read.
