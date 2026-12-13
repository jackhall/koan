//! The import boundary and the storage discipline, as a test over this module's own source.
//!
//! `scope` may name `memory`, `parse`, `source`, `symbols`, `type_lattice` and `values`, and of
//! `dispatch` only the token a carried name is minted from, until
//! [one build](../../../roadmap/one-build/README.md) merges the two, and nothing else in the
//! crate —
//! no scheduler type; outside its tests it holds no owning heap type, so everything it builds —
//! a refused build's errors included — rests in program storage or a region; and it spells no
//! lifetime `cellgraph` and `memory` retired. The compiler checks none of that, so this
//! test reads the files.

/// The path prefixes `scope` may name, beside the macro that mints a static name.
const PREFIXES: &[&str] = &[
    "crate::dispatch::Minting",
    "crate::memory",
    "crate::parse",
    "crate::scope",
    "crate::source",
    "crate::static_name",
    "crate::symbols",
    "crate::tests::boundary",
    "crate::tests::case_share",
    "crate::type_lattice",
    "crate::values",
];

#[test]
fn scope_names_only_its_four_modules_holds_no_heap_and_spells_the_stack_lifetimes() {
    crate::tests::boundary::holds("scope", PREFIXES, &[]);
}
