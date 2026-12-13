# One layout per site rule

**Problem.** The walk lays a
[stored site question](../../src/build/README.md#stored-questions) as a list
of asks and a list of arms, and [`site.rs`](../../src/scope/site.rs) decides
it under a binding. The two agree on each rule's layout by convention:

- **Arms by position.** A call by name's arms are its contributions, `Never`,
  a refusal, its checks, then one refusal per check, written in `lay_by_name`
  ([`walk.rs`](../../src/dispatch/walk.rs)) and read back by index in
  `contributed`. A selection's arms are offset by one at four sites. A
  `MATCH`'s refusal arms are computed in
  [`arms.rs`](../../src/dispatch/walk/arms.rs) by arithmetic that must match
  `ArmsLayout`, which only the reader calls.
- **Asks recognised by their shape.** `contributed`, `held`, `viewed` and
  `first_refusal` read a `Same` against `Never` as "does it arrive", a `Same`
  against `Any` as the first of a pair and the next ask as its second, and a
  `Kind` followed by a `Same` as "an exact module". A new ask of one of those
  shapes is read as one.
- **Built twice.** `lay_contributions` and `lay_by_name` each build the same
  asks and the same outcome rule.
- **Decided twice.** The walk computes what it takes at a site, and the
  decision function computes it again from the asks; `lay_taken` hands both
  to [the law](../../src/build/README.md#properties) that compares them.
- **Contributions.** A laid contribution is `Static::Unknown` where its slot
  solves nothing, where the load reads nothing of its argument's type, and
  where the argument contributes the type it carries. The walk's readers take
  it as the last only because the list they scan holds contributing slots.
- **Candidate sets.** Kept and always-admitting candidates are bits of a
  `u64` with no check on how many a use keeps, each bit at the candidate's
  position among the candidates asked. A candidate is also numbered by its
  position in its list, and both numberings are bare integers, so one passed
  for the other compiles.

**Acceptance criteria.**

- Each site rule has one layout type that places its arms and its asks, and
  the walk's writer and the rule's decision function both read the question
  through it: no arm index or offset is written at either.
- Each ask states what it is asked for — an arrival, either half of an open
  end, a check, a rank — and no decision function matches a question's shape
  to learn it.
- The walk computes no outcome of its own: what it takes at a site is the
  decision function's answer over each ask's rigid answer.
- A call by name's and a keyworded use's contributions are laid by one
  builder, and each laid contribution says which case it is: its slot solves
  nothing, the load reads nothing of its argument's type, the argument
  contributes the type it carries, or it contributes a type the load knows.
- A candidate's position in its list and its position among the candidates
  asked are two types, and a candidate set is keyed by one of them.
- A use keeping more than sixty-four candidates loads, or is refused in
  words that name the limit.

**Directions.**

- *Where an ask's role lives — open.* A tag laid beside each ask, or its
  position in the rule's layout. Recommended: the tag, since a decider then
  reads one ask alone.
- *Past sixty-four candidates — open.* A set type of any width, or a refusal
  beside [the shape too wide for a stored solve](../one-build/README.md#unplanned-work).

## Dependencies

[The run reads site answers](../one-build/run-reads-site-answers.md) has a run cell
perform a site's answer; with one computation of it, the answer the run
performs is the one the walk took.

**Requires:** none.

**Unblocks:**

- [One owner per group of the walk's tables](walk-state-owners.md) — the site tables as one type.
