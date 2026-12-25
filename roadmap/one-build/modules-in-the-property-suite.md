# Module programs in the property suite

The dispatch property laws draw the programs that have found faults in how the
load types a module.

**Problem.** The one-tree-application work was checked by
throwaway Python scripts that write koan programs, run them on two builds and
print where the builds differ. They found most of its faults, and no test
draws what they draw. The strategies in
[`generate.rs`](../../src/dispatch/tests/generate.rs) draw a module parameter, a
view, a nested signature and a meet of two signatures one of which has no head
parameter. They draw no two callables that recur through each other, no meet
with one part pinned and another not, and no generic call whose result holds a
module or takes what the call solved.

The scripts sit in one checkout, in the untracked folder
`scratch/one-tree-application-generators`, whose `README.md` says what each
draws. They cannot move over as they are: their oracle is a build of `master`,
and a property test has one build. Each family needs a law that says what its
programs should do.

**Acceptance criteria.**

- `cargo test` draws programs of each family, as proptest strategies that
  shrink a failure to a small program:

  | Family | Drawn over | Scripts |
  |---|---|---|
  | two callables that recur through each other | a module made, viewed, annotated or passed on at each turn | `shep10/rx.py`, `shep11/nw.py`, `shep12/gr.py` |
  | a member read off a meet | up to three signatures, each part pinned or not | `shep12/mt.py`, `my12/nest.py` |
  | a member of a nested module | one and two modules deep, each member's variance | `shep13/hs.py`, `shep13/mb.py` |
  | what a generic call returns | the solved name in each position: a field, an element, a pin, a function's parameter | `shep14/ret.py`, `shep14/contra.py`, `shep13/rt.py` |
  | a module built from a member | where the member is read, what builds it, how it is held | `my13/chain.py` |
  | a module captured or passed through | closures, nested functions, `MODULE` bodies, `MATCH` arms | `shep10/gx.py`, `shep9/mp.py`, `shep9/fa.py`, `shep14/arms.py` |

- Each family varies how `GO` declares its module: at a signature, at a `FOR ALL`
  name bounded by one, at a pin over a `FOR ALL` name, at `:Module`, and in a
  record's field. Each also draws a module whose member is declared at a union
  and holds one member of it.
- No drawn program panics or overflows the stack, at the load or at the run, and
  every value lies within the static type the load gave it.
- Each drawn program is held to at least one law that says what it prints or
  that it is refused, and [the build's properties](../../src/build/README.md#properties)
  or [the dispatch suite's](../../src/dispatch/README.md#testing) state that law.
- The existing instance laws run over the new families: an instance answers as
  a fresh load with its binding declared does.
- A drawn recursion that builds a type over itself is refused within a bound on
  memory the test sets.
- Every fault the scripts found that a drawn program can show is a checked-in
  regression seed or a unit test.
- The routine tier's test time is recorded before and after, and
  [TEST.md](../../TEST.md#dispatch-property-laws) describes the new laws.
- The scripts are deleted.

**Directions.**

- *What replaces the build of `master` — open.* Four laws are candidates, and a
  family may take several:
  - the generator works out the overload each `SHOW` picks from the static types
    it drew, and the program prints that;
  - pinning a part at the type its module already has changes no answer, where
    every member is declared at the type it holds;
  - binding an expression with a `LET` before its use changes no answer;
  - removing the overload that takes any type changes no answer that did not
    pick it.

  Recommended: the first wherever the static type is known by construction,
  since it alone says which answer is right, and the others beside it. The third
  holds only where the design says a module read in place and one a `LET` holds
  are typed alike, so that is settled first.
- *When it lands — open.* Before
  [elaboration builds the graph](elaborate-into-the-graph.md), as the check that
  replacing the walk changes no program; or after it, since faults in the walk
  wait for that item and some of these laws fail until then. Recommended:
  before, with each family whose law the walk breaks landing ignored and naming
  the item that fixes it, never with its draws narrowed until it passes.
- *Strategies or seeded generators — decided.* Strategies. The scripts are
  the guide to what to draw, and their text is not carried over.

## Dependencies

It waits on no item. Its order against
[elaboration builds the graph](elaborate-into-the-graph.md) is an open direction
above.

**Requires:** none.

**Unblocks:** none.
