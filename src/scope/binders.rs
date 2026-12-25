//! **What the load decided of a binder**: who gives a module binder its content, recorded once by
//! the walk in the binder's unit record and read by the folds, the lay, tree application and the
//! frame ([which bind site owns a question](../../design/binding-graph.md#which-bind-site-owns-a-question)).
//!
//! A value binder holding no module has no [`Giver`] beyond its static type, save a record value
//! or a variant a `MODULE` body builds closed. A [`CarriedName`] is made only from the walk's
//! [`Minting`] token, so only the walk's binder door names the type a binder carries.

use crate::dispatch::Minting;
use crate::type_lattice::Parametric;

use super::derived::Holds;
use super::shape::Slot;
use super::tree::Tree;

/// Who gives a module binder its content.
#[derive(Clone, Copy, Debug)]
pub enum Giver<'a> {
    /// The text: the load built its content closed. No binding gives it anything.
    Text(TextContent<'a>),
    /// Other names: its tree is open over names a binding gives. It is no name, and a read of it
    /// notes the names its tree reads through.
    Through(Tree<'a>),
    /// Itself at its body's entry: a parameter or a quote's code's capture, beside the name of
    /// the type it carries where its static type is not one point.
    Entry(Option<CarriedName>),
    /// Itself at its statement: the run binds it as its value lands.
    Statement(NamedBinder<'a>),
}

/// What the text fixes of a binder no binding gives anything.
#[derive(Clone, Copy, Debug)]
pub enum TextContent<'a> {
    /// A module, its closed content tree.
    Module(Tree<'a>),
    /// A record value or a variant a `MODULE` or `GROUP` body holds, built closed. It holds no
    /// module.
    Built(Tree<'a>),
}

/// A binder bound at its statement.
#[derive(Clone, Copy, Debug)]
pub struct NamedBinder<'a> {
    /// The name of the type it carries, where it has one: its static type where that is one point
    /// at the name, and beside it where its static type is not one point.
    pub carried: Option<CarriedName>,
    /// Its content tree: a leaf on itself where the load built none.
    pub tree: Tree<'a>,
}

/// The name of the type a binder carries, beside what the binder holds: a derived name only the
/// walk's binder door mints.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CarriedName {
    ty: Parametric,
    holds: Holds,
}

impl CarriedName {
    /// The carried name `ty` of a binder that holds `holds`, a name the walk's binder door minted.
    pub(crate) fn new(_: &Minting, ty: Parametric, holds: Holds) -> Self {
        CarriedName { ty, holds }
    }

    /// The name as a type.
    pub fn ty(self) -> Parametric {
        self.ty
    }

    /// What its binder holds.
    pub fn holds(self) -> Holds {
        self.holds
    }
}

impl<'a> Giver<'a> {
    /// The binder's content tree, where the load holds one: none for a binder its entry binds.
    pub fn tree(&self) -> Option<Tree<'a>> {
        self.tree_held().copied()
    }

    /// [`tree`](Self::tree), borrowed from where the giver rests.
    pub fn tree_held(&self) -> Option<&Tree<'a>> {
        match self {
            Giver::Text(TextContent::Module(tree) | TextContent::Built(tree))
            | Giver::Through(tree)
            | Giver::Statement(NamedBinder { tree, .. }) => Some(tree),
            Giver::Entry(_) => None,
        }
    }

    /// This giver with its content tree rewritten by `tree`, as a binding closes it.
    pub(crate) fn with_tree(self, tree: impl FnOnce(Tree<'a>) -> Tree<'a>) -> Self {
        match self {
            Giver::Text(TextContent::Module(held)) => Giver::Text(TextContent::Module(tree(held))),
            Giver::Text(TextContent::Built(held)) => Giver::Text(TextContent::Built(tree(held))),
            Giver::Through(held) => Giver::Through(tree(held)),
            Giver::Statement(named) => Giver::Statement(NamedBinder {
                tree: tree(named.tree),
                ..named
            }),
            Giver::Entry(_) => self,
        }
    }

    /// The name of the type the binder carries, where it has one.
    pub fn carried(&self) -> Option<CarriedName> {
        match *self {
            Giver::Entry(carried) | Giver::Statement(NamedBinder { carried, .. }) => carried,
            Giver::Text(_) | Giver::Through(_) => None,
        }
    }
}

/// A slot of a body the frame running it binds at its statement, beside why.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Seam {
    pub slot: Slot,
    pub kind: SeamKind,
}

/// Why the frame binds a statement seam: a frontier reads the slot, and it is a binder its
/// statement gives its content, one a path through an open tree is rooted at, one given through
/// other names whose own carried type is read, or a type name whose declaration the load left open.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum SeamKind {
    Named,
    Rooted,
    Carried,
    Type,
}
