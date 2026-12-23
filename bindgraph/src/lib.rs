//! A graph of bind sites over a description of a program's text, generic over a fact domain.
//!
//! Three layers, each over the last:
//!
//! 1. **Text** ([`Text`]): the embedder describes bodies and how they nest, the site names bound
//!    at each site and the answered names an answer types, the questions each site asks with the
//!    asks each answer may make, the arms each answer can take, the calls (`PassesName` edges on
//!    an arm or on a site), the `AnswersName` edges, the contents a frame closes, and the
//!    `OpenCaller` and staged marks. The builder describes a name when it is first needed, and a
//!    callee's body whole when a name taken through a call into it is, through the embedder's
//!    [`Describe`], and answers an ask from declared bounds where every name it reads is closed.
//! 2. **Graph** ([`Graph`]): finishing the text computes each question's reads, each name's
//!    base, orders the sites, picks each question's and call's owner (no earlier than a staged
//!    body's entry around it), binds each answered name, fixes each node's handle width, checks
//!    the description, refuses a recursion that grows and finds where a knot can form. It reads
//!    no binding, so an owner is the same under every binding. It is laid in a bump the embedder
//!    lends, and its lay works in a scratch bump.
//! 3. **Bound** ([`Bound`]): bindings are read against a borrowed graph. An evaluation of one
//!    node under one view answers its questions through the embedder's [`Answers`], types its
//!    answered names and follows its calls, ending in a [`Handle`]: the instance's admission,
//!    which names no storage. Handles are filed by view. The answers behind them rest in bumps the
//!    embedder lends ([`Frozen`], [`Resting`]), and may be dropped and built again.
//!
//! The crate names nothing of its embedders; the dependency runs embedder → `bindgraph`, so a
//! path into koan does not compile:
//!
//! ```compile_fail
//! use koan as _;
//! ```
//!
//! The crate's design is [README.md](../README.md); koan's reading of it is
//! [the binding graph](../../design/binding-graph.md).

#![forbid(unsafe_code)]

mod bound;
mod domain;
mod graph;
mod id;
/// The toy domain, generated texts, hand-written cases and the crate's laws.
#[cfg(test)]
mod tests;
mod text;

#[cfg(feature = "perf")]
pub use bound::Counts;
pub use bound::{Bound, Frozen, Handle, Resting};
pub use domain::{
    Answering, Answers, Binding, Bounds, Domain, Doors, End, Facts, Kept, Known, Nesting, Read,
};
#[cfg(feature = "perf")]
pub use graph::Laid;
pub use graph::{
    AnswerBranch, AnswersName, Ask, BindingNode, BindsAfter, Edge, Graph, LayError, On, OpenCaller,
    PassesName, SiteQuestion, Source,
};
pub use id::{AnswersId, BodyId, ComponentId, EdgeId, NameId, NodeId, QuestionId, Site};
#[cfg(feature = "perf")]
pub use text::Built;
pub use text::{Describe, Draft, DraftId, Malformed, Text};
