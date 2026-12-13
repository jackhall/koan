# An unfilled typing that writes nothing

**Problem.** The walk types a quote's code a second time as a traced `EVAL`
runs it, unfilled, and that typing fixes nothing
([`walk.rs`](../../src/dispatch/walk.rs)). One flag says so, and each write
site checks it for itself:

- `fixing()` honours the flag. `innermost()` does not, and the `record_*`
  writers of [`reads.rs`](../../src/dispatch/walk/reads.rs) go through
  `innermost()`.
- `module_mints`, `walked`, a use's narrowing, a restamp and the minting tally
  are written under it. An unfilled typing of a body overwrites what the
  filled one found of its minting.
- A written quote's code roots no chain where it is walked filled and roots
  one where it is walked unfilled, so the two typings read different path
  tables.
- A seed's writes reach its entry unit by three routes: `owner_of`, a move of
  its paths by hand, and `set_born` writing the innermost unit.

**Acceptance criteria.**

- A write to a unit's record or to a table a filled typing reads takes a
  handle only a filled typing holds.
- A test types each quote's code of the acceptance programs unfilled and
  finds every such table as it was.
- What a level roots — the program, composed code, a written quote, a quote
  typed unfilled — is one enum, read wherever a path table is chosen.
- A seed's writes reach its entry unit through one door.

**Directions.**

- *How an unfilled typing is kept from writing — open.* A write handle it
  lacks, or state of its own it types into and drops. Recommended: the
  handle, which `fixing()` already is for a unit's record.

## Dependencies

**Requires:** none.

**Unblocks:**

- [One owner per group of the walk's tables](walk-state-owners.md) — which tables a typing may write.
