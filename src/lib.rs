//! Library facade for the koan interpreter: the modules the binary and the tests reach the
//! interpreter through.

pub mod build;
pub mod builtin_image;
pub mod dispatch;
pub mod elaborate;
pub mod knot;
pub mod memory;
pub mod parse;
pub mod program;
pub mod scheduler;
pub mod scope;
pub mod source;
/// Symbol identity: `lattice`'s classified newtypes, interner and `static_name!` declaration,
/// re-exported under the path koan's modules name. [`parse`] and [`type_lattice`] both rest on it
/// without naming each other.
pub use lattice::static_name;
pub use lattice::symbols;
/// Crate-wide test scaffolding: installs the counting global allocator from
/// [`audit/counting_alloc.rs`](../audit/counting_alloc.rs) for the lib-test binary and exposes
/// the thread-local tally an allocation-count bracket reads — the scheduler's heap contract. A
/// `#[global_allocator]` is a crate-level declaration, so it lives at the crate root.
#[cfg(test)]
mod tests;
/// The type lattice: `lattice::types`, re-exported under the path koan's modules name — a closed
/// algebra over [`symbols`], with no value, cell, AST or scope type reachable from it.
pub use lattice::types as type_lattice;
pub mod values;
