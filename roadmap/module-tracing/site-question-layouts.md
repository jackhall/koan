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
  for the other compiles. A use keeping 65 candidates panics the load.
- **Decided otherwise under a binding.** At four sites the stored question
  decides otherwise than a fresh load with the binding declared: a `:!` over
  an opaque value, an opaque argument of a use left to the call, overloads
  wanting a quantified function argument at different instances, and an
  instance wanted at a type a binding makes a function type, which the load
  refuses as though no binding could.

**Acceptance criteria.**

- Each site rule has one layout type that places its arms and its asks, and
  the walk's writer and the rule's decision function both read the question
  through it: no arm index or offset is written at either.
- Each ask states what it is asked for — an arrival, either half of an open
  end, a check, a rank — and no decision function matches a question's shape
  to learn it.
- The walk computes no outcome of its own: what it takes at a site is the
  decision function's answer over each ask's rigid answer.
- At each of the four sites above, the stored question under a binding
  decides as a fresh load with the binding declared, and each has a test.
- A call by name's and a keyworded use's contributions are laid by one
  builder, and each laid contribution says which case it is: its slot solves
  nothing, the load reads nothing of its argument's type, the argument
  contributes the type it carries, or it contributes a type the load knows.
- A candidate's position in its list, among the candidates asked, and in a
  list a table ranks are three types, and each candidate set is keyed by one
  of them.
- A use keeping sixty-four candidates and a `MATCH` of sixty-four arms load.
  A use keeping more candidates, a selection of more than 65,535 asks and a
  `MATCH` of more arms are refused in words that name the limit.

**Directions.**

- *Where an ask's role lives — decided.* A tag beside each ask of a rule
  decided in order; a selection's, a `MATCH`'s and a tail route's asks are
  placed by their layouts' typed fields.
- *Past sixty-four candidates — decided.* Refused, beside
  [the shape too wide for a stored solve](../one-build/README.md#unplanned-work):
  the end state leaves no selection to the run.
- *Rules no site lays — decided.* Deleted, and listed in
  [the build's design doc](../../src/build/README.md#stored-questions) so the
  item that first lays one rebuilds it from the list.
- *An opaque value under `:!` — decided.* The load and a binding refuse in
  one order, "never satisfies" first, its words naming the value opaque where
  it is.
- *Overloads wanting different instances — decided.* Refused once the use's
  overloads are picked: at the load where its kept set is final, else at each
  binding.
- *An instance wanted at a `FOR ALL` name — decided.* Each binding decides,
  at a selection and at a check alike; whether a check site is refused at its
  declaration instead is
  [checks at every binding](../types/checks-at-every-binding.md)'s.

## Dependencies

[The run reads site answers](../one-build/run-reads-site-answers.md) has a run cell
perform a site's answer; with one computation of it, the answer the run
performs is the one the walk took.

**Requires:** none.

**Unblocks:**

- [One owner per group of the walk's tables](walk-state-owners.md) — the site tables as one type.
