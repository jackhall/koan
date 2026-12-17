//! The two drivers every structural recursion in the lattice goes through.
//!
//! [`unary`] owns the arm table — which children a compound node has, in which order, and the
//! chain door that puts one back together — behind two entry points: [`unary::rebuild`] takes a
//! leaf rule and re-interns each rebuilt composite, [`unary::visit`] takes a pre-order rule that
//! descends, skips or stops. [`binary`] owns the pairing policy — positional, by name, or set-wise
//! — the variance flip, the width verdict per arm, and the mismatch case, behind one
//! [`binary::lockstep`] entry point whose instances supply an entry guard, a leaf verdict, a
//! set-wise rule and a structural combine.
//!
//! Rendering is the one recursion written by hand: it spells syntax *between* children and
//! inherits the quantifier binder from above, which neither driver expresses. Adding a compound
//! variant is a compile error at [`unary`]'s `children` / `reassemble` pair, at [`binary`]'s
//! pairing table, in the rendering match, and at the stored node's three conversion tables —
//! nowhere else. The third, the transfer a crossing's copy re-lays a node by, maps a node's
//! children as it re-lays them and descends no further, so it is a conversion, not a walk.
//!
//! # Writing a new walk
//!
//! Ask first whether the walk is unary or binary, then whether it rebuilds.
//!
//! - A **unary rebuild** supplies a leaf rule
//!   `FnMut(Linked, &TypeNode<Linked>, &Context) -> Option<Linked>`: `Some(k)` replaces the node
//!   and stops there, `None` lets the driver descend. Substitution and sibling rewriting are both
//!   this.
//! - A **unary visit** supplies `FnMut(Linked, &TypeNode<Linked>, &Context) -> Visit` and reads
//!   the context. Occurrence censuses and reference folds are this.
//!
//! Both drivers walk nodes by reference: a walk is handed nodes and never looks a handle up.
//!
//! Types are hash-consed DAGs, so a walk pays per distinct node, not per path, in one of two ways.
//! A walk that seeks what a node's stored flags rule out (a variable, a carrier, a sibling) answers
//! such a node at once: `Some(node)` in a rebuild, `Visit::Skip` in a visit. Beyond that, a
//! rebuild keeps what it rebuilt each `(node, context)` to, so a **rebuild rule must be a function
//! of the node and its context**; [`unary::visit_once`] does the same for an idempotent visit, and
//! a rule that reads every occurrence is a plain [`unary::visit`].
//! - A **binary walk** implements [`binary::Lockstep`]. The order, the meet and the unifier's
//!   collector are its three instances.
//!
//! The context a unary rule is handed answers two questions the arm table alone cannot: how many
//! schemes lie between the root and here, and the variance of the current position.

pub mod binary;
pub mod unary;

/// Which way a position is being filled. A callable's parameter position flips it: the value there
/// must be *more general* than the position promises, its return *more specific*.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Variance {
    Co,
    Contra,
}

impl Variance {
    /// The variance under a parameter position — the one place the direction turns over.
    pub fn flipped(self) -> Self {
        match self {
            Variance::Co => Variance::Contra,
            Variance::Contra => Variance::Co,
        }
    }
}
