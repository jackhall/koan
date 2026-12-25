//! **Content trees**: what the load knows of a module-valued expression's content, read off the
//! program's text ([design/modules.md § The load and the run](../../design/modules.md#the-load-and-the-run)).
//!
//! A tree's nodes are content — the parts the run digests — and its leaves are what the load cannot
//! see. A **body** is a `MODULE` or `GROUP` body over the trees of what it composes, a **knot** is
//! closures tied into one knot, a **view** is an ascription's application over its operand's tree
//! and its underlying's, a **retype** is a knot member under a header over its bare member's
//! tree, and a **digest** is a value the load computes outright — for a module a frame binds,
//! beside the module as a view over it reads it ([`Bare`]). A **building** is a record value or a
//! variant built over its parts' trees, each part as the value stores it; it is closed where its
//! parts are and the load knows the type the run sees it at, and digests by the run's recipe for a
//! record value or a tagged value. An **arm** is a `MATCH` arm's `it` over its scrutinee's tree,
//! read through a chain of value members: it is never closed, and tree application reduces it
//! where it can tell the arm the run takes. A **leaf** is keyed on the binder that
//! names it and a value-member chain read through it, and on what says which run of the binder's
//! body holds it: a `MODULE` or `GROUP` body's captures, or the substitution of a call the load
//! unfolds. A leaf no binder names is unlike every tree, itself included.
//!
//! Trees share their parts, so a tree has far more paths than nodes. A walk that gathers from one
//! goes through [`Tree::reach`], which enters each part once; what is worked out of a tree and kept
//! is keyed on its identity.
//!
//! A tree with no leaf is **closed**, and its [digest](Tree::digest) is the one the run computes
//! for the value the expression evaluates to, through the run's own recipes in
//! [`values::digest`](crate::values::digest). Each tree carries an [`Identity`], computed from its
//! children's as it is built: the digest where it is closed, else the same recipes over each
//! leaf's key. Two trees are compared by [`Tree::same_as`] alone, by identity, so a comparison and a
//! digest cost the same however deep the tree or however often a subtree is shared. A layer that
//! computes trees indexes the closed ones by identity through [`closed_trees`], so a module's digest
//! finds the tree its layer computed for it.
//!
//! The load's walk (`dispatch/walk/trees.rs`) builds the trees, through the constructors here.
//! Everything here is `Copy` and names a body by its [`Segment`], never by a reference into program
//! storage, so a tree is covariant in its lifetime: laid in program storage for the load's records,
//! or in a composition's or a frame's shorter-lived storage.

use std::fmt;

use crate::memory::{Bump, BumpAllocator, BumpBackedSet, BumpVec, Lays, bump_set, collect};
use crate::symbols::{BinderSymbol, KeySymbol, Symbol, ValueSymbol};
use crate::type_lattice::{DeclaredType, KType, Parametric};
use crate::values::digest::{
    DigestHasher, Operator, Tag, body_content, edge_at, function_content, knot_digest, lone_member,
    member_digest, record_digest, retyped_content, tagged_digest, view_content,
};
use crate::values::{Chain, ContentDigest};

use super::facts::{Address, Unknown};
use super::keyed::Keyed;
use super::shape::{BodyShape, Segment, Site, Slot};
use super::site::Selection;

/// What the load knows of one module-valued expression's content. Built through the constructors
/// below, which compute each node's [`Identity`].
#[derive(Clone, Copy)]
pub enum Tree<'graph> {
    /// A value the load computes, by its digest: a scalar literal, a closed type value, or a module
    /// a frame binds, beside the module as a view over it reads it. The [`Bare`] is a function of
    /// the digest, so it takes no part in the identity.
    Digest(ContentDigest, Option<&'graph Bare<'graph>>),
    /// A `MODULE` or `GROUP` body over each capture its content composes, beside its closure slot.
    Body {
        body: Segment,
        captures: &'graph [(u32, Tree<'graph>)],
        identity: Identity,
    },
    /// Member `index` of closures tied into one knot, its nodes in the order the tie lays them.
    Knot {
        members: &'graph [KnotNode<'graph>],
        index: u32,
        identity: Identity,
    },
    /// An opaque view: the application it is built at over its operand, `source`, which admits it,
    /// and its **underlying**'s tree, which its members are read from and its identity is digested
    /// over, beside `from*`, what its fit solves over the underlying. The underlying is a `MODULE`
    /// body, or a module a frame binds, never a view. The application may be written over names.
    View {
        application: Parametric,
        /// The type the source was admitted at: `application` for a `:|`, the slot's application
        /// read on the underlying's side for a nested module member's view.
        admitted: Parametric,
        /// The enclosing view's carriers beside what each hides, which the slot's pins may name:
        /// none for a `:|`.
        context: &'graph [(KType, KType)],
        source: &'graph Tree<'graph>,
        underlying: &'graph Tree<'graph>,
        identity: Identity,
    },
    /// A value retyped to `carried` over its bare member's tree: a knot member under a header.
    /// Where the load knows the source's own type it is built only where `carried` differs from
    /// it; otherwise it keys an open source at the type it was retyped to, which may be written
    /// over names. It also keys an open record value, variant, arm's `it` or leaf at the record or
    /// nominal type the run re-stamps it at.
    Retyped {
        carried: Parametric,
        source: &'graph Tree<'graph>,
        identity: Identity,
    },
    /// A type value written over names: what a binding closes to the type value's digest.
    TypeValue {
        named: Parametric,
        identity: Identity,
    },
    /// A record value or a variant built over content, seen at `seen` where the load knows it:
    /// closed exactly where `seen` is known and every part is ([`Tree::building`]).
    Building {
        built: &'graph Built<'graph>,
        seen: Option<KType>,
        identity: Identity,
    },
    /// A `MATCH` arm's `it`, read through its node's chain: never closed.
    Arm {
        arm: &'graph ArmNode<'graph>,
        identity: Identity,
    },
    Leaf(Leaf<'graph>),
}

/// What a building node is built of, each part as the value stores it.
#[derive(Clone, Copy)]
pub enum Built<'graph> {
    /// A record literal's fields, in symbol order.
    Record(&'graph [(BinderSymbol, Part<'graph>)]),
    /// A construction `(head payload)`: the type its head names, and its payload.
    Tagged { head: KType, payload: Part<'graph> },
}

impl<'graph> Built<'graph> {
    /// Each part, in order.
    pub fn parts(&self) -> impl Iterator<Item = &Part<'graph>> {
        let (fields, payload) = match self {
            Built::Record(fields) => (*fields, None),
            Built::Tagged { payload, .. } => (&[][..], Some(payload)),
        };
        fields.iter().map(|(_, part)| part).chain(payload)
    }
}

/// One part of a building node: its tree, beside the type the walk typed it at where that type is
/// one point, closed or written over names. What the part carries where its tree does not say, as
/// a scalar literal's digest does not.
#[derive(Clone, Copy)]
pub struct Part<'graph> {
    pub tree: Tree<'graph>,
    pub own: Option<Parametric>,
}

/// A `MATCH` arm's `it`: every arm of its `MATCH`, this one's position among them, how the `MATCH`
/// reads its scrutinee, the scrutinee's tree, and the value members read through `it`.
#[derive(Clone, Copy)]
pub struct ArmNode<'graph> {
    pub arms: &'graph [ArmGuard],
    pub index: u16,
    pub clause: ArmClause,
    pub scrutinee: Tree<'graph>,
    pub chain: &'graph [ValueSymbol],
}

/// One arm of a `MATCH`, as tree application reads it: its block's segment, and a type guard's
/// type, closed or written over names. `None` for every other guard: a label's variant is read off
/// the clause's union once it is closed, as the run reads it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ArmGuard {
    pub arm: Segment,
    pub admits: Option<Parametric>,
}

/// How a `MATCH` reads its scrutinee: by type and value (`WITH`); as a variant of a union whose
/// text shows its variants, or that is declared over names (`UNDER`); or as a variant of a bare
/// family, whose label arm re-stamps `it` at the application the scrutinee carries. Each union is
/// closed or written over names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArmClause {
    With,
    Under(Parametric),
    Family(Parametric),
}

impl ArmClause {
    /// The union the clause reads its scrutinee under, where it reads one.
    pub fn union(self) -> Option<Parametric> {
        match self {
            ArmClause::With => None,
            ArmClause::Under(union) | ArmClause::Family(union) => Some(union),
        }
    }
}

/// The parts a settled building node shows at its seen type, each by its identity seen there: each
/// field the seen record type shows, in symbol order, or a tagged value's payload.
pub enum ShownParts<'a> {
    Fields(&'a [(Symbol, Identity)]),
    Payload(Identity),
}

/// A tree's identity: the digest the run computes where the tree is closed; the run's recipes
/// over each leaf's key where it is open, so two open trees share an identity exactly where they are
/// alike, leaf for leaf; and where a leaf no binder names sits in it, a digest over every field of
/// the node and its children's identities. That last keys what a walk works out of the tree, and
/// never makes the tree equal to another ([`Tree::same_as`]).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Identity {
    Closed(ContentDigest),
    Open(ContentDigest),
    Unnamed(ContentDigest),
}

/// What a [`Tree::reach`] rule does at the tree it was handed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reach {
    /// Reach the trees this one is built over.
    Enter,
    /// Leave them, and carry on with the rest.
    Skip,
    /// End the whole walk here.
    Stop,
}

/// One closure of a knot: its body, the solution it is born at, and each capture its content
/// composes, beside its closure slot.
#[derive(Clone, Copy)]
pub struct KnotNode<'graph> {
    pub body: Segment,
    pub born: BornAt<'graph>,
    pub captures: &'graph [(u32, NodeCapture<'graph>)],
}

/// The solution a knot's closure is born at.
#[derive(Clone, Copy, Debug)]
pub enum BornAt<'graph> {
    /// Its body has no `FOR ALL` group.
    Unquantified,
    /// Its body is quantified and its binder keeps the scheme: no instance.
    Scheme,
    /// Its body is quantified and born at this solution, by index in its group, closed or written
    /// over names. Never empty.
    Solution(&'graph [Parametric]),
}

impl<'graph> BornAt<'graph> {
    /// The solution a content digest reads: empty where it is born at none, as a run's closure
    /// digests it.
    pub fn digested(self) -> &'graph [Parametric] {
        match self {
            BornAt::Solution(solution) => solution,
            BornAt::Unquantified | BornAt::Scheme => &[],
        }
    }

    /// The point solved for the group's variable at `index`: `None` where it is born at none.
    pub fn point(self, index: usize) -> Option<Parametric> {
        self.digested().get(index).copied()
    }
}

/// What a closure in a knot captures: a fellow of its knot, by index, or a value's tree.
#[derive(Clone, Copy)]
pub enum NodeCapture<'graph> {
    Fellow(u32),
    Tree(Tree<'graph>),
}

/// What the load cannot see.
#[derive(Clone, Copy)]
pub enum Leaf<'graph> {
    /// The value `binder` holds, read through `chain`'s value members: one value per run of the
    /// binder's body, the run `within` names where it is not the one being typed.
    Bound {
        binder: Binder,
        chain: &'graph [ValueSymbol],
        within: Option<&'graph Within<'graph>>,
        identity: Identity,
    },
    /// The result of a call only an answer selects among, read through `chain`'s value members:
    /// keyed on the call, so two writes of one call are one tree. `holder` is the `LET` binder
    /// whose whole right-hand side the call is, which the run binds where no binding selects; it
    /// takes no part in the identity.
    Call {
        call: &'graph Called<'graph>,
        holder: Option<Binder>,
        chain: &'graph [ValueSymbol],
        identity: Identity,
    },
    /// An expression no binder names, written at `Site`: unlike every tree.
    Unnamed(Site),
}

/// A call a binding's answer selects among: each candidate's callee and the call's argument trees,
/// beside the use's selection, which chooses among them ([`Selection::runs`]).
#[derive(Clone, Copy)]
pub struct Called<'graph> {
    /// The body the use is written in, whose levels its types are read at.
    pub at: Segment,
    /// Each candidate of the use, in list order.
    pub callees: &'graph [Callee<'graph>],
    /// Each argument's tree, in the call's slot order.
    pub arguments: &'graph [Tree<'graph>],
    /// The use's selection, whose candidates name their callee by list position.
    pub selection: Selection<'graph>,
}

/// A candidate of a [`Called`]: what it calls, each argument's parameter slot there in the call's
/// slot order, and whether a `FOR ALL` group quantifies it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Callee<'graph> {
    pub body: CalleeBody,
    pub parameters: &'graph [Slot],
    pub quantified: bool,
}

/// What a call candidate calls: a builtin, a callable body of the program's, or one the load
/// could not resolve to either — a registration whose capture crosses into a quote's code, a hole,
/// a name a quote's code is offered, or a registration not typed yet.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CalleeBody {
    Builtin,
    Body(Segment),
    Unresolved,
}

impl CalleeBody {
    /// The callable body it calls, for a reader that unfolds only a body.
    pub fn body(self) -> Option<Segment> {
        match self {
            CalleeBody::Body(body) => Some(body),
            CalleeBody::Builtin | CalleeBody::Unresolved => None,
        }
    }
}

/// A binder, by the body declaring it and where its activation holds it there.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Binder {
    pub body: Segment,
    pub at: BinderAt,
}

/// Where a binder's value is held: a slot of its body, or the held slot of a call, an `EVAL` or
/// a `:|` written in place, its own holder, by its site.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BinderAt {
    Slot(Slot),
    Held(Site),
}

impl Binder {
    /// The binder at `slot` of `body`.
    pub fn at_slot(body: Segment, slot: Slot) -> Self {
        Binder {
            body,
            at: BinderAt::Slot(slot),
        }
    }

    /// The binder's slot, where a slot holds it: a part held in place is no parameter, carries no
    /// annotation and births nothing.
    pub fn slot(self) -> Option<Slot> {
        match self.at {
            BinderAt::Slot(slot) => Some(slot),
            BinderAt::Held(_) => None,
        }
    }

    /// The name a binding binds the binder's value under.
    pub fn unknown(self) -> Unknown {
        Unknown {
            segment: self.body,
            at: match self.at {
                BinderAt::Slot(slot) => Address::Slot(slot),
                BinderAt::Held(site) => Address::Held(site),
            },
        }
    }
}

/// A part of a binder's value: what the value members `chain` read off it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BinderPart<'graph> {
    pub of: Binder,
    pub chain: &'graph [ValueSymbol],
}

impl<'graph> BinderPart<'graph> {
    /// The part's content tree: a leaf on its binder.
    pub fn tree(self) -> Tree<'graph> {
        Tree::bound(self.of, self.chain, None)
    }
}

/// Which run of a leaf's body holds its binder: a `MODULE` or `GROUP` body's by its builder
/// captures, or a callee's by the call the load unfolded.
#[derive(Clone, Copy)]
pub enum Within<'graph> {
    Body(&'graph [(u32, Tree<'graph>)]),
    Call(Unfolded<'graph>),
}

/// A call the load unfolded: its callee's body, each parameter's argument tree by the callee's
/// parameter slot, and the point each of its `FOR ALL` variables solves to, by the variable's slot
/// there, closed or written over names.
#[derive(Clone, Copy)]
pub struct Unfolded<'graph> {
    pub callee: Segment,
    pub arguments: &'graph [(Slot, Tree<'graph>)],
    pub solution: &'graph [(Slot, Parametric)],
}

/// What a view node keeps of how it was built, so a view of it can be keyed and checked: the
/// application it was built at and its two substitutions, as signature handles — `from` is
/// `from*`, what *fits* solved over the view's underlying, `to` the view's own side — and
/// `hidden`, each carrier `to` shows beside the type it hides over the underlying, so a type over
/// the view's carriers reads back onto the underlying. `hidden` is a function of `to`, since a
/// carrier is keyed on the content of the view that made it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ViewRecord<'a> {
    pub application: KType,
    pub from: KType,
    pub to: KType,
    pub hidden: &'a [(KType, KType)],
}

impl ViewRecord<'_> {
    /// This record, its carriers laid again through `lay`.
    pub fn laid<'to>(self, lay: impl Lays<'to>) -> ViewRecord<'to> {
        ViewRecord {
            hidden: collect(lay, self.hidden.iter().copied()),
            ..self
        }
    }
}

/// What `carrier` hides among `hidden`, a view's carriers each beside what it hides over the
/// view's underlying: `None` for a carrier the view does not read back.
pub fn hides(hidden: &[(KType, KType)], carrier: KType) -> Option<KType> {
    (hidden.iter()).find_map(|(held, hides)| (*held == carrier).then_some(*hides))
}

/// A module as a view over it reads it. Every module is a view: a body-born module or an inward
/// re-view is a transparent view of itself, sealing nothing and its own underlying.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bare<'a> {
    /// Its own signature, where known.
    pub signature: Option<KType>,
    /// What it seals: `None` for a transparent view of itself.
    pub sealing: Option<Sealing<'a>>,
}

/// What an opaque view seals, and the module it is built over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sealing<'a> {
    pub record: ViewRecord<'a>,
    pub underlying_signature: KType,
    pub underlying: ContentDigest,
}

/// The member a view of a view would show that its source hides: a value slot, or a keyworded
/// member by its key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Revealed {
    Slot(ValueSymbol),
    Keyworded(KeySymbol),
}

impl Revealed {
    /// The symbol a diagnostic renders the member by: its name, or its key's spelling.
    pub fn symbol(self) -> crate::symbols::Symbol {
        match self {
            Revealed::Slot(name) => name.symbol(),
            Revealed::Keyworded(key) => key.symbol(),
        }
    }
}

impl<'graph> Tree<'graph> {
    /// A `MODULE` or `GROUP` body's tree over the captures its content composes.
    pub fn body(shape: &BodyShape<'_>, captures: &'graph [(u32, Tree<'graph>)]) -> Self {
        let identity = Identity::over(
            captures.iter().map(|(_, tree)| tree.identity()),
            |digests| {
                lone_member(body_content(
                    shape.code_digest(),
                    (captures.iter().zip(digests))
                        .map(|((slot, _), digest)| (*slot as usize, digest)),
                ))
            },
        );
        Tree::Body {
            body: shape.segment(),
            captures,
            identity: identity.apart(|hasher| {
                hasher.feed(shape.segment());
            }),
        }
    }

    /// Member `index` of the knot `members` tie; `code` is the code digest of each member's body,
    /// by its segment. Open where an instance is written over names.
    pub fn knot(
        types: &Chain<'_, '_, '_, '_>,
        code: &dyn Fn(Segment) -> ContentDigest,
        members: &'graph [KnotNode<'graph>],
        index: u32,
    ) -> Self {
        let captured = members.iter().flat_map(|node| {
            node.captures
                .iter()
                .filter_map(|(_, capture)| match capture {
                    NodeCapture::Fellow(_) => None,
                    NodeCapture::Tree(tree) => Some(tree.identity()),
                })
        });
        let identity = Identity::over(captured, |digests| {
            let contents = members.iter().map(|node| {
                let captures = node.captures.iter().map(|(slot, capture)| {
                    let digest = match capture {
                        NodeCapture::Fellow(fellow) => edge_at(*fellow as usize),
                        NodeCapture::Tree(_) => {
                            digests.next().expect("an identity per tree capture")
                        }
                    };
                    (*slot as usize, digest)
                });
                function_content(code(node.body), node.born.digested(), captures)
            });
            member_digest(knot_digest(members.len(), contents), index as usize)
        });
        let over_names = (members.iter().flat_map(|node| node.born.digested()))
            .any(|solved| types.concrete(*solved).is_none());
        Tree::Knot {
            members,
            index,
            identity: identity.opened(over_names).apart(|hasher| {
                for node in members {
                    hasher.feed(node.body);
                }
            }),
        }
    }

    /// The opaque view at `application` over `source`, built over `underlying`, whose fit solves
    /// `from*` where the load knows it: digested over the underlying, and open where `from*` is
    /// unknown or the application is written over names.
    pub fn view(
        types: &Chain<'_, '_, '_, '_>,
        (application, admitted): (Parametric, Parametric),
        context: &'graph [(KType, KType)],
        source: &'graph Tree<'graph>,
        underlying: &'graph Tree<'graph>,
        from: Option<KType>,
    ) -> Self {
        let identity = Identity::over(std::iter::once(underlying.identity()), |digests| {
            let underlying = digests.next().expect("the underlying's identity");
            lone_member(view_content(
                Operator::Opaque,
                application,
                underlying,
                from,
            ))
        });
        let identity = identity
            .opened(from.is_none() || types.concrete(application).is_none())
            .apart(|hasher| {
                hasher.feed(admitted).feed(context).feed(source.identity());
            });
        Tree::View {
            application,
            admitted,
            context,
            source,
            underlying,
            identity,
        }
    }

    /// `source` retyped to `carried`, as the run digests a member under a header: open where
    /// `carried` is written over names.
    pub fn retyped(
        types: &Chain<'_, '_, '_, '_>,
        carried: Parametric,
        source: &'graph Tree<'graph>,
    ) -> Self {
        let identity = Identity::over(std::iter::once(source.identity()), |digests| {
            let source = digests.next().expect("the source's identity");
            retyped_content(DeclaredType::Type(carried), source)
        });
        Tree::Retyped {
            carried,
            source,
            identity: identity.opened(types.concrete(carried).is_none()),
        }
    }

    /// [`retyped`](Self::retyped) to a closed type, where a binding names the module.
    pub fn retyped_closed(carried: KType, source: &'graph Tree<'graph>) -> Self {
        let identity = Identity::over(std::iter::once(source.identity()), |digests| {
            let source = digests.next().expect("the source's identity");
            retyped_content(DeclaredType::Type(carried), source)
        });
        Tree::Retyped {
            carried: carried.into(),
            source,
            identity,
        }
    }

    /// [`retyped_closed`](Self::retyped_closed) where its identity, `digest`, is known.
    pub fn retyped_known(
        carried: KType,
        source: &'graph Tree<'graph>,
        digest: ContentDigest,
    ) -> Self {
        debug_assert_eq!(
            Tree::retyped_closed(carried, source).digest(),
            Some(digest),
            "a retyped tree's identity is its type over its source's"
        );
        Tree::Retyped {
            carried: carried.into(),
            source,
            identity: Identity::Closed(digest),
        }
    }

    /// A leaf on `binder`, read through `chain`, in the run `within` names.
    pub fn bound(
        binder: Binder,
        chain: &'graph [ValueSymbol],
        within: Option<&'graph Within<'graph>>,
    ) -> Self {
        let keyed: &[(_, Tree<'graph>)] = match within {
            None => &[],
            Some(Within::Body(captures)) => captures,
            Some(Within::Call(_)) => &[],
        };
        let arguments: &[(Slot, Tree<'graph>)] = match within {
            Some(Within::Call(call)) => call.arguments,
            _ => &[],
        };
        let children = (keyed.iter().map(|(_, tree)| tree.identity()))
            .chain(arguments.iter().map(|(_, tree)| tree.identity()));
        let identity = match Identity::over(children, |digests| {
            let mut hasher = DigestHasher::new(Tag::Leaf);
            hasher.count(binder.body.index() as usize);
            match binder.at {
                BinderAt::Slot(slot) => hasher.count(0).count(slot.index()),
                BinderAt::Held(site) => hasher.count(1).count(site.index()),
            };
            hasher.count(chain.len());
            for label in chain {
                hasher.feed(label);
            }
            match within {
                None => {
                    hasher.count(0);
                }
                Some(Within::Body(captures)) => {
                    hasher.count(1).count(captures.len());
                }
                Some(Within::Call(call)) => {
                    hasher
                        .count(2)
                        .count(call.callee.index() as usize)
                        .count(call.solution.len());
                    for (slot, point) in call.solution {
                        hasher.count(slot.index()).feed(point);
                    }
                    hasher.count(call.arguments.len());
                }
            }
            let slots = (keyed.iter().map(|(slot, _)| *slot as usize))
                .chain(arguments.iter().map(|(slot, _)| slot.index()));
            for (slot, digest) in slots.zip(digests) {
                hasher.count(slot).digest(digest);
            }
            hasher.finished()
        }) {
            // A leaf is open however closed what keys it.
            Identity::Closed(digest) => Identity::Open(digest),
            identity => identity,
        };
        Tree::Leaf(Leaf::Bound {
            binder,
            chain,
            within,
            identity,
        })
    }

    /// The result of `call`, held whole by `holder` where a `LET` holds it, read through `chain`:
    /// open, and keyed on the callees, the chain and the argument trees.
    pub fn called(
        call: &'graph Called<'graph>,
        holder: Option<Binder>,
        chain: &'graph [ValueSymbol],
    ) -> Self {
        let children = call.arguments.iter().map(Tree::identity);
        let identity = match Identity::over(children, |digests| {
            let mut hasher = DigestHasher::new(Tag::Leaf);
            hasher.count(3).count(call.callees.len());
            for callee in call.callees {
                // A builtin and an unresolved candidate digest alike: neither unfolds.
                match callee.body {
                    CalleeBody::Body(body) => hasher.count(1).count(body.index() as usize),
                    CalleeBody::Builtin | CalleeBody::Unresolved => hasher.count(0),
                };
            }
            hasher.count(chain.len());
            for label in chain {
                hasher.feed(label);
            }
            hasher.count(call.arguments.len());
            for digest in digests {
                hasher.digest(digest);
            }
            hasher.finished()
        }) {
            Identity::Closed(digest) => Identity::Open(digest),
            identity => identity.apart(|hasher| {
                hasher.feed(call.at).feed(call.callees).feed(holder);
                call.selection.fed(hasher);
            }),
        };
        Tree::Leaf(Leaf::Call {
            call,
            holder,
            chain,
            identity,
        })
    }

    /// A type value naming `named`, written over names: open, keyed on the type.
    pub fn type_value(named: Parametric) -> Self {
        let identity = Identity::Open(DigestHasher::new(Tag::Leaf).count(4).feed(named).finished());
        Tree::TypeValue { named, identity }
    }

    /// A record value or a variant built of `built` whose seen type the load does not know: open
    /// however closed its parts, keyed on each part's identity and on its head.
    pub fn building_open(built: &'graph Built<'graph>) -> Self {
        let identity = Identity::over(built.parts().map(|part| part.tree.identity()), |digests| {
            let mut hasher = DigestHasher::new(Tag::Leaf);
            hasher.count(5);
            match built {
                Built::Record(fields) => {
                    hasher.count(0).count(fields.len());
                    for ((name, _), digest) in fields.iter().zip(digests) {
                        hasher.feed(name.symbol()).digest(digest);
                    }
                }
                Built::Tagged { head, .. } => {
                    hasher.count(1).feed(head);
                    hasher.digest(digests.next().expect("the payload's identity"));
                }
            }
            hasher.finished()
        });
        Tree::Building {
            built,
            seen: None,
            identity: identity.opened(true).apart(|hasher| {
                for part in built.parts() {
                    hasher.feed(part.own);
                }
            }),
        }
    }

    /// A record value or a variant built of `built`, seen at `seen`, showing `shown` there:
    /// digested by the run's recipe where every part it shows is closed, and else
    /// [open](Self::building_open).
    pub fn building(built: &'graph Built<'graph>, seen: KType, shown: ShownParts<'_>) -> Self {
        let identity = match shown {
            ShownParts::Fields(fields) => {
                Identity::over(fields.iter().map(|(_, identity)| *identity), |digests| {
                    let digests: smallvec::SmallVec<[ContentDigest; 8]> = digests.collect();
                    let names = fields.iter().map(|(name, _)| *name);
                    record_digest(seen, names.zip(digests))
                })
            }
            ShownParts::Payload(payload) => Identity::over(std::iter::once(payload), |digests| {
                tagged_digest(seen, digests.next().expect("the payload's identity"))
            }),
        };
        match identity {
            Identity::Closed(_) => Tree::Building {
                built,
                seen: Some(seen),
                identity,
            },
            _ => Tree::building_open(built),
        }
    }

    /// The `it` of the arm `arm` names: open, keyed on the arm, the guards, the clause, the chain
    /// and the scrutinee's identity.
    pub fn arm(arm: &'graph ArmNode<'graph>) -> Self {
        let identity = Identity::over(std::iter::once(arm.scrutinee.identity()), |digests| {
            let mut hasher = DigestHasher::new(Tag::Leaf);
            hasher
                .count(6)
                .count(arm.arms[arm.index as usize].arm.index() as usize);
            hasher.count(arm.arms.len());
            for guard in arm.arms {
                hasher.feed(guard.admits);
            }
            match arm.clause {
                ArmClause::With => hasher.count(0),
                ArmClause::Under(union) => hasher.count(1).feed(union),
                ArmClause::Family(union) => hasher.count(2).feed(union),
            };
            hasher.count(arm.chain.len());
            for label in arm.chain {
                hasher.feed(label);
            }
            hasher.digest(digests.next().expect("the scrutinee's identity"));
            hasher.finished()
        });
        // An arm's `it` is open however closed its scrutinee.
        let identity = match identity {
            Identity::Closed(digest) => Identity::Open(digest),
            identity => identity.apart(|hasher| {
                hasher.feed(arm.arms).feed(arm.index);
            }),
        };
        Tree::Arm { arm, identity }
    }

    /// The tree's identity.
    pub fn identity(&self) -> Identity {
        match *self {
            Tree::Digest(digest, _) => Identity::Closed(digest),
            Tree::Building { identity, .. }
            | Tree::Arm { identity, .. }
            | Tree::Body { identity, .. }
            | Tree::Knot { identity, .. }
            | Tree::View { identity, .. }
            | Tree::Retyped { identity, .. }
            | Tree::TypeValue { identity, .. }
            | Tree::Leaf(Leaf::Bound { identity, .. })
            | Tree::Leaf(Leaf::Call { identity, .. }) => identity,
            Tree::Leaf(Leaf::Unnamed(site)) => Identity::Unnamed(
                DigestHasher::new(Tag::Leaf)
                    .count(7)
                    .count(site.index())
                    .finished(),
            ),
        }
    }

    /// Whether the tree holds no leaf, a call's key included.
    pub fn closed(&self) -> bool {
        matches!(self.identity(), Identity::Closed(_))
    }

    /// The tree of the bare member behind a header, or this tree where it is none.
    pub fn bare(&self) -> Tree<'graph> {
        match self {
            Tree::Retyped { source, .. } => **source,
            _ => *self,
        }
    }

    /// The digest the run computes for the value this tree's expression evaluates to, where the
    /// tree is closed.
    pub fn digest(&self) -> Option<ContentDigest> {
        match self.identity() {
            Identity::Closed(digest) => Some(digest),
            Identity::Open(_) | Identity::Unnamed(_) => None,
        }
    }

    /// Whether the two trees are one content at every run: closed trees of one digest, or trees of
    /// one structure whose leaves are keyed alike. Never where either holds a leaf no binder names.
    /// The one equality trees have.
    pub fn same_as(&self, other: &Tree<'graph>) -> bool {
        match (self.identity(), other.identity()) {
            (Identity::Unnamed(_), _) | (_, Identity::Unnamed(_)) => false,
            (mine, theirs) => mine == theirs,
        }
    }

    /// Each tree this one is built over, a leaf's key included.
    pub fn subtrees(&self, each: &mut impl FnMut(&'graph Tree<'graph>)) {
        match *self {
            Tree::Digest(..) | Tree::TypeValue { .. } | Tree::Leaf(Leaf::Unnamed(_)) => {}
            Tree::Body { captures, .. } => captures.iter().for_each(|(_, tree)| each(tree)),
            Tree::Knot { members, .. } => {
                for member in members {
                    for (_, capture) in member.captures {
                        if let NodeCapture::Tree(tree) = capture {
                            each(tree);
                        }
                    }
                }
            }
            Tree::View {
                source, underlying, ..
            } => {
                each(source);
                each(underlying);
            }
            Tree::Retyped { source, .. } => each(source),
            Tree::Building { built, .. } => built.parts().for_each(|part| each(&part.tree)),
            Tree::Arm { arm, .. } => each(&arm.scrutinee),
            Tree::Leaf(Leaf::Call { call, .. }) => call.arguments.iter().for_each(each),
            Tree::Leaf(Leaf::Bound { within, .. }) => match within {
                None => {}
                Some(Within::Body(captures)) => captures.iter().for_each(|(_, tree)| each(tree)),
                Some(Within::Call(unfolded)) => {
                    unfolded.arguments.iter().for_each(|(_, tree)| each(tree))
                }
            },
        }
    }

    /// Walk the trees `visit` reaches from this one, each before what it is built over and those in
    /// order, handing it each laid tree once, where a walk down every path would first. Answers
    /// whether `visit` stopped the walk. Trees are told apart by where they are laid, since an
    /// [`Identity`] leaves out fields a rule may read; so a rule must ask nothing a second visit
    /// of one tree would answer otherwise.
    pub fn reach(&self, mut visit: impl FnMut(&Tree<'graph>) -> Reach) -> bool {
        // The walk's own bump: laid in the load's scratch, the stack and the set would last the load.
        let scratch = Bump::new();
        let mut entered: BumpBackedSet<'_, *const Tree<'graph>> = bump_set(&scratch);
        let mut pending: BumpVec<'_, &Tree<'graph>> = BumpVec::new_in(&scratch);
        pending.push(self);
        while let Some(tree) = pending.pop() {
            if !entered.insert(std::ptr::from_ref(tree)) {
                continue;
            }
            #[cfg(test)]
            counted(entered.len());
            match visit(tree) {
                Reach::Stop => return true,
                Reach::Skip => {}
                Reach::Enter => {
                    let from = pending.len();
                    tree.subtrees(&mut |subtree| pending.push(subtree));
                    pending[from..].reverse();
                }
            }
        }
        false
    }
}

#[cfg(test)]
thread_local! {
    /// How many trees the walks of [`Tree::reach`] handed their rules, and the most one walk did.
    pub static REACHED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub static WIDEST_REACH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many tree nodes over others were built.
    pub static LAID: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Count one more tree reached, the `at`th of its walk.
#[cfg(test)]
fn counted(at: usize) {
    REACHED.with(|reached| reached.set(reached.get() + 1));
    WIDEST_REACH.with(|widest| widest.set(widest.get().max(at)));
}

/// Every closed tree among `trees` and their subtrees, keyed by its identity, laid through `lay`:
/// one entry per digest, since two closed trees of one digest are one content. A layer that
/// computes closed trees indexes them so, and a request finds a module's tree by its digest.
pub fn closed_trees<'a>(
    lay: impl Lays<'a>,
    scratch: BumpAllocator<'_>,
    trees: impl Iterator<Item = &'a Tree<'a>>,
) -> Keyed<'a, (ContentDigest, &'a Tree<'a>)> {
    let mut seen: BumpBackedSet<'_, Identity> = bump_set(scratch);
    let mut closed = BumpVec::new_in(scratch);
    let mut pending: BumpVec<'_, &'a Tree<'a>> = BumpVec::new_in(scratch);
    pending.extend(trees);
    while let Some(tree) = pending.pop() {
        let identity = tree.identity();
        // A shared subtree is walked once.
        if !seen.insert(identity) {
            continue;
        }
        if let Identity::Closed(digest) = identity {
            closed.push((digest, tree));
        }
        tree.subtrees(&mut |subtree| pending.push(subtree));
    }
    Keyed::sorted(lay, &mut closed)
}

impl Identity {
    /// A node's identity over its `children`'s, in order: `digest` reads each child's digest, or each
    /// child's key where one is open or unnamed.
    fn over(
        children: impl Iterator<Item = Identity>,
        digest: impl FnOnce(&mut dyn Iterator<Item = ContentDigest>) -> ContentDigest,
    ) -> Identity {
        #[cfg(test)]
        LAID.with(|laid| laid.set(laid.get() + 1));
        let (mut open, mut unnamed) = (false, false);
        let children: smallvec::SmallVec<[ContentDigest; 8]> = children
            .map(|identity| match identity {
                Identity::Closed(digest) => digest,
                Identity::Open(digest) => {
                    open = true;
                    digest
                }
                Identity::Unnamed(digest) => {
                    unnamed = true;
                    digest
                }
            })
            .collect();
        let digest = digest(&mut children.into_iter());
        match (unnamed, open) {
            (true, _) => Identity::Unnamed(digest),
            (false, true) => Identity::Open(digest),
            (false, false) => Identity::Closed(digest),
        }
    }

    /// This identity, where it is unnamed, told apart by what `feed` hashes too: each field of the
    /// node its recipe leaves out. A closed or an open tree's leaves them out by design.
    fn apart(self, feed: impl FnOnce(&mut DigestHasher)) -> Identity {
        match self {
            Identity::Unnamed(digest) => {
                let mut hasher = DigestHasher::new(Tag::Leaf);
                hasher.count(8).digest(digest);
                feed(&mut hasher);
                Identity::Unnamed(hasher.finished())
            }
            identity => identity,
        }
    }

    /// This identity, open where `open` says a part of the node no child holds is: a type written
    /// over names.
    fn opened(self, open: bool) -> Identity {
        match self {
            Identity::Closed(digest) if open => Identity::Open(digest),
            identity => identity,
        }
    }
}

impl fmt::Debug for Tree<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Tree::Digest(digest, _) => f.debug_tuple("Digest").field(digest).finish(),
            Tree::Body { body, captures, .. } => f
                .debug_struct("Body")
                .field("body", body)
                .field("captures", captures)
                .finish(),
            Tree::Knot { members, index, .. } => f
                .debug_struct("Knot")
                .field("members", &members.len())
                .field("index", index)
                .finish(),
            Tree::View {
                application,
                admitted,
                context,
                source,
                underlying,
                ..
            } => f
                .debug_struct("View")
                .field("application", application)
                .field("admitted", admitted)
                .field("context", &context.len())
                .field("source", source)
                .field("underlying", underlying)
                .finish(),
            Tree::Retyped {
                carried, source, ..
            } => f
                .debug_struct("Retyped")
                .field("carried", carried)
                .field("source", source)
                .finish(),
            Tree::Leaf(Leaf::Bound { binder, chain, .. }) => f
                .debug_struct("Leaf")
                .field("binder", &binder.at)
                .field("chain", chain)
                .finish(),
            Tree::TypeValue { named, .. } => f.debug_tuple("TypeValue").field(named).finish(),
            Tree::Building { built, seen, .. } => f
                .debug_struct("Building")
                .field(
                    "built",
                    &match built {
                        Built::Record(fields) => fields.len(),
                        Built::Tagged { .. } => 1,
                    },
                )
                .field("seen", seen)
                .finish(),
            Tree::Arm { arm, .. } => f
                .debug_struct("Arm")
                .field("index", &arm.index)
                .field("chain", &arm.chain)
                .field("scrutinee", &arm.scrutinee)
                .finish(),
            Tree::Leaf(Leaf::Call { call, chain, .. }) => f
                .debug_struct("Call")
                .field("callees", &call.callees)
                .field("arguments", &call.arguments)
                .field("chain", chain)
                .finish(),
            Tree::Leaf(Leaf::Unnamed(site)) => f.debug_tuple("Unnamed").field(site).finish(),
        }
    }
}
