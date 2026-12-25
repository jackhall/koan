# What the agent tier keeps

The tier between the frozen load and a region: what it holds measured, and
whether it keeps the types frames close ruled.

**Problem.** The agent tier holds the verdicts a run reaches over load or
agent types, which no run may write into the frozen table, beside the symbol
overlay of the names an agent's `EVAL`s parse; no run lays a type into it,
where [the agent tier](../../design/build-storage.md#the-agent-tier) is to
hold the load's remainder. How much of each a
program lays there is unmeasured, and so is whether a tier of types earns
its place between the frozen load and a region for verdicts alone.

No tier keeps a type a frame closes across frames, where
[the warm tier](../../design/type-tiers.md#the-warm-tier) is to keep those
closed over load content. A frame keeps
what its binding closes a type to only where the type, the binding's content
and the closed type all rest in the frozen load (`rebound_under` in
[`graph.rs`](../../src/dispatch/graph.rs)). Any other type a frame closes is
minted into its scratch, which a frame keeps warm across its own statements
alone
([the scratch branch as a cache](../../design/type-tiers.md#the-scratch-branch-as-a-cache)).
So a loop calling one callable under one binding closes such a type again
each hop, under the program and under a composition alike; a composition's
facts name types the frozen load does not hold more often, since its depot
slot holds no type
([instances and compositions](../../design/build-storage.md#instances-and-compositions)).

A frame closing such a type also works out part of it itself. What a binder's
carried name closes to, where the frame binds no module there and its declared
ends are written over other names, is worked out by `Framed::narrowed` in
[`graph.rs`](../../src/dispatch/graph.rs), where every other derived name is
answered by the crate. It reads each such binder's ends afresh, so modules each
built from the two before, none bound yet, would cost twice as much per step;
no program is known to reach that.

**Acceptance criteria.**

- A list of what the tier holds, measured over the example programs:
  verdicts and symbols, by what laid each.
- The measurement counts, for a loop calling one composed callable under
  one binding and for the same loop in written code, the types a frame
  closes per hop.
- A ruling, recorded in [build storage](../../design/build-storage.md), on
  whether the tier stays — as the warm tier for the types frames close, as a
  verdict overflow, or as the overlay alone — or folds into the frozen load
  and the region branch, with the tiers' order
  ([type tiers](../../design/type-tiers.md#the-tiers)) rewritten to it.
- Where the ruling keeps a type a frame closes warm, a loop calling one
  callable under one binding closes each such type once, not once per hop,
  and what it keeps warm lies under a budget.
- No depot slot holds a type.
- A frame reads what a binder's carried name closes to through the crate, as it
  reads every other derived name, and works none out itself. A test over the
  example programs counts none a frame worked out.
- Closing a type over modules each built from the two before, none bound yet,
  grows no faster than their number.
- [The build image](build-image.md) knows what to write: what the tier keeps
  is in the image's warm layer, merged by key, and never in its cold layer.

**Directions.**

- *What the tier holds — decided.* The load's remainder: what is a function
  of the text alone that a program run, not the load, computed. That is a
  verdict over two load types, a type a binding closes where its term and the
  binding's content are load content, and beside it the instances an `EVAL`'s
  code makes under a view whose every content the load names
  ([instances](../../design/build-storage.md#instances-and-compositions)).
  The frozen load takes no write while the program runs, so none of it folds
  there, and the remainder is finite per text, so the tier stays insert-only
  and its budget only stops admission. The measurement sizes it.
- *A type a frame closes over load content — decided.* It rests in the
  agent's insert-only tier, as part of the remainder, so a loop closes it
  once for the agent.
- *A type a frame closes over run content — open.* It cannot rest in a tier
  nothing leaves. A memo in the frame's activation keyed on its binding,
  which a hop's hand-off carries; or it rests in the frame's branch and a
  loop mints it per hop. The load's facts naming the closed term, so a frame
  mints it in O(1), still mints once per hop. Sized by the measurement of
  the composed loop.
- *How the crate answers a carried name a frame reads — open.* An answered name
  for each, laid at its body's closing and typed by the name's own rule; or the
  name's declared bounds, which the crate already works out and no frame can
  ask for. A trial of the first gave a frame the same types but for a few, and
  left three things to settle. A frame leaves an unbound name as itself, where
  the load and a run's instances read it as open, and both file answers in one
  store. An unbound name read so reaches a run as a type it asserts it never
  meets. And asking for one name finishes every answer bound at its site, 16
  where 10 were made. The second needs a door in `bindgraph`, and a rule for a
  `MODULE` statement's binder, which has none there.
- *The overlay — decided.* The symbol overlay stays beside the tier as a
  structure of the agent's own: it is run content, so no part of the
  remainder.

## Dependencies

**Requires:**

- [Every instance is made at load](instances-at-load.md) — what is measured is
  what an `EVAL` leaves.

**Unblocks:**

- [The build image](build-image.md) — which of the tier's content is the
  cold layer's and which the warm's.
