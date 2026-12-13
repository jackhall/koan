# The walk's indices, phases and sentinels as types

**Problem.** [The walk](../../src/dispatch/walk.rs) passes several kinds of
position as bare integers and several kinds of answer as one overloaded value,
so a wrong one compiles:

- **Index spaces.** A chain level, a lexical variable's level, a shape's
  address, a statement and a use are each a `usize` or a `u32`. `coordinate_of`
  takes a chain level beside a lexical level, and four memo tables are keyed
  by an address where others are keyed by a level.
- **A unit's tag.** `Tag` is one `u32` whose high bit picks one of two tables
  of units. Two sites test the bit; the rest index and rely on where the tag
  came from.
- **A unit's phase.** `UnitState.frontier` is `None` while the unit runs and
  `Some` once it ends, and an unwound unit is given the empty frontier, so it
  reads as ended with nothing. `unreached` reads `Some` as reached, and is
  right only because it runs before `unwound`.
- **One value, several meanings.** `Callee.body` is `None` for a builtin and
  for whatever `selected_body` could not resolve
  ([`trees.rs`](../../src/dispatch/walk/trees.rs)). A knot node's instance is the empty slice both for a callable born
  unquantified and for one that keeps its scheme. A closing's summary encodes
  recursion beside a `recursive` flag. `Typed.signature` is a decided name, a
  closed signature, or `Never` for a member the load does not know exactly.
- **Whether an interval is one type.** Asked three ways: the two ends are one
  handle; that, and the type is closed; or the judged question
  [`exact`](../../src/elaborate/judge.rs), which marks where a binding
  decides. Seventeen sites compare an interval's ends directly. Each is sound
  as read: it widens, renames, asks by hand or refuses the text where the
  ends differ. Nothing states that obligation.

**Acceptance criteria.**

- A chain level, a lexical level and a shape's address are three types: a
  call passing one where another is wanted does not compile.
- A unit's tag is an enum of a unit the walk ran and one it only read, and a
  unit's phase an enum of running, ended with its frontier, and unwound.
- A call candidate's body is a builtin, a body, or unresolved.
- A knot node's instance, a closing's summary and a body's signature each say
  which case they are, with no flag or constant read beside them.
- The tests of whether an interval is one type — its ends spelled as one,
  one closed type, judged one — are documented beside one another in
  [`judge.rs`](../../src/elaborate/judge.rs), each saying what it is for and
  what its caller owes; the spelled one is defined in `scope`, whose own
  sites call it, and re-exported there. No code outside them and the lattice
  compares an interval's two ends.

**Directions.**

- *Whether an interval is one type — decided.* Three tests kept apart, one
  per purpose, and kept beside one another so they stay in step. Binding a
  name can make a span one type and never the reverse. The spelled test lays
  no question, so an instance keeps the arm the load took: its caller owes
  that the span's arm claims no more than the other — a wider interval, or
  another name for the same type. A rule whose instances take the sharper arm
  asks through the judged test. A refusal of the text on a span is a language
  rule, as `TYPE OF` over an inexact operand is.
- *Each sentinel's enum — decided.* One small enum per case above, each
  shaped by what its readers match on: a body's signature is closed, written
  over names, or untied, which is what its readers read today.
- *Holding a new comparison of an interval's ends to the tests — decided.*
  Review holds it. A line scan would be a lint standing in for making an
  interval's ends private to the lattice, which is not practical.
- *What a call leaf holding an unresolved candidate does — deferred* to
  [one owner per group of the walk's tables](walk-state-owners.md), which
  owns the tree memos a provisional tree is kept out of.

## Dependencies

**Requires:** none.

**Unblocks:**

- [One owner per group of the walk's tables](walk-state-owners.md) — the index types its owners are keyed by.
