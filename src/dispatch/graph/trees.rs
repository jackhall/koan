//! **Tree application**: a [content tree](crate::scope::Tree) with a call or a binding written
//! into its leaves, and the views, retypes and member reads over it built again as a fresh load
//! builds them ([module design](../../../design/modules.md#a-call-unfolds)).
//!
//! [`Applying`] is the one evaluator. It reads the tree, what [`Records`] hands it (a callable
//! body's summary and type, a `MODULE` body's signature and member trees) and the binding it holds
//! ([`Under`]). The load's walk calls it over the records it is writing, with nothing bound; the
//! domain calls it over laid records, under what an instance binds.
//!
//! - [`Applying::substituted`] writes a call's arguments and points, or a binding, into a tree, and
//!   [`Applying::unfold`] a call's into its callee's summary; [`Applying::held`] gives the call leaf an
//!   unfolded result is the `LET` binder holding the call whole.
//! - [`Applying::retyped_tree`] and [`Applying::view_tree_held`] build a retype and a `:|` view over a
//!   tree, and [`Applying::nested_view_tree`] the view the run builds of a view's nested module
//!   member; [`Applying::view_of`] and [`Applying::operand_of`] read what a view binds and the operand a
//!   `:|` reads.
//! - [`Applying::read_chain`] reads a tree through a chain of member labels.
//! - [`Applying::built`] settles a record value or a variant built over closed parts, seen at the
//!   type the run constructs it at, and [`Applying::arm_tree`] reduces an arm's `it` where the arm the
//!   run takes is known, by the run's own choice of arm.
//!
//! What an application works out and may be asked again — a view's fit, what a closed view binds and
//! a closed building re-stamped — is kept in one [`TreeMemos`], which every caller owns, keyed on
//! identity: a tree shares its parts, so one worked out at each path to it would cost the paths.

use super::super::memo::{Memo, MemoName};
use crate::elaborate::judge::{self, Derives};
use crate::elaborate::signature_member;
use crate::knot::module::view::{self, Exposure, Operand, Unascribable};
use crate::memory::{BumpAllocator, BumpBackedMap, BumpVec, Lays, bump_table, collect, resident};
use crate::parse::KLiteral;
use crate::scope::{
    Address, ArmClause, ArmGuard, ArmNode, Arms, Bare, Binder, BodyShape, BornAt, Bound, Built,
    Called, Closed, Elimination, Guard, Identity, KnotNode, Leaf, LexicalLevel, NodeCapture, Part,
    Position, Reach, Revealed, Sealing, Segment, ShapeError, ShapeKind, Shapes, ShownParts, Site,
    Slot, Static, StaticCallable, Tree, Unfolded, Unknown, Within, closed_variant, declared_field,
};
use crate::symbols::{BinderSymbol, TypeSymbol, ValueSymbol};
use crate::type_lattice::{
    DeclaredType, Interval, KType, NodeSchema, Parametric, Side, TypeNode, Variable, Verdict,
    satisfied_by,
};
use crate::values::digest::{literal_digest, type_digest};
use crate::values::{
    Chain, construction, record_type, representation, retype_target, retypes_by_header,
    retypes_data,
};

use super::super::select;

use super::modules::Under;

type Read<'o, T> = Result<T, ShapeError<'o>>;

/// What the run binds an arm's `it` to, as far as the load can tell.
enum Taken<'o> {
    /// The run takes the arm, and binds `it` to this content.
    It(Tree<'o>),
    /// The run takes another arm, or faults.
    Missed,
    /// The load cannot tell.
    Undecided,
}

/// What [`Applying::substituted`] writes into a tree's leaves: a call the load unfolds, or a binding,
/// read from the segment of the record holding the tree, which the binding also writes into each
/// type the tree holds.
#[derive(Clone, Copy)]
pub enum Substitution<'c, 'o> {
    Call(&'c Unfolded<'o>),
    Binding(Segment),
}

/// A view's fit over a source: what it solves the view's head parameters to, the type the source
/// carries, and the member the view shows that its source hides, each where it is known.
pub type Fit = (Option<KType>, Option<KType>, Option<Revealed>);

/// What tree application has worked out, each entry beside what its owner files with it
/// ([`Records::Filed`]).
pub struct TreeMemos<'p, 'o, T> {
    /// The fit of each `:|` over closed types, by its application and its source's identity.
    fits: Memo<'p, (KType, Identity), Fit, T>,
    /// What each closed view binds, by its identity.
    views: Memo<'p, Identity, Option<Exposure<'o, 'p>>, T>,
    /// Each closed building re-stamped, by its identity and the type it is seen at then: every field
    /// it hides is gone from what it is re-stamped to, so its identity says all that is read.
    restamps: Memo<'p, (Identity, KType), Tree<'o>, T>,
}

impl<'p, 'o, T: Copy> TreeMemos<'p, 'o, T> {
    /// The domain's, which no cold load clears.
    pub fn new(scratch: BumpAllocator<'p>) -> Self {
        TreeMemos {
            fits: Memo::new(scratch),
            views: Memo::new(scratch),
            restamps: Memo::new(scratch),
        }
    }

    /// The walk's, each a table a cold load clears.
    pub fn named(scratch: BumpAllocator<'p>) -> Self {
        TreeMemos {
            fits: Memo::named(scratch, MemoName::Fits),
            views: Memo::named(scratch, MemoName::Views),
            restamps: Memo::named(scratch, MemoName::Restamps),
        }
    }

    /// What the closed view of `identity` binds, beside what was filed with it, where an
    /// application worked it out.
    pub fn view(&self, identity: Identity) -> Option<(Option<Exposure<'o, 'p>>, T)> {
        self.views.held(&identity)
    }
}

/// A read an application makes that a test counts.
#[derive(Clone, Copy)]
enum Note {
    /// A view fitted over its source's operand.
    Fit,
    /// What a view binds, read.
    ViewRead,
    /// A leaf's chain laid, of this many labels.
    ChainLabels(usize),
}

impl Note {
    /// Count the read, in a test build.
    fn counted(self) {
        #[cfg(test)]
        crate::dispatch::walk::count(|counts| match self {
            Note::Fit => {
                counts.source_reads += 1;
                counts.fits += 1;
            }
            Note::ViewRead => counts.view_reads += 1,
            Note::ChainLabels(len) => counts.chain_labels += len,
        });
        #[cfg(not(test))]
        let _ = self;
    }
}

/// What the program's text fixes past a tree, handed to [`Applying`] by who holds its records: the
/// walk writing them, or a reader of the laid ones. The doors an application asks mark through the
/// records' [`Derives`].
pub trait Records<'p, 'o>: Derives {
    /// The tree of the member at `slot` of the `MODULE` body `body`, read through a tree of the
    /// body whose captures are `captures`, at the part at `site`.
    fn member(
        &mut self,
        body: Segment,
        captures: &'o [(u32, Tree<'o>)],
        slot: Slot,
        site: Site,
    ) -> Read<'o, Tree<'o>>;

    /// What the load fixed for the callable body `body`.
    fn callable(&self, body: Segment) -> StaticCallable<'o>;

    /// The signature every run of the `MODULE` or `GROUP` body `body` ties, where it is known
    /// exactly.
    fn signature(&self, body: Segment) -> Option<KType>;

    /// The summary of the callable body `callee` a call unfolds into: `None` where the call does
    /// not unfold, the callee being recursive or not yet typed.
    fn summary(&mut self, callee: Segment) -> Read<'o, Option<Tree<'o>>>;

    /// What the records file beside each entry of [`memos`](Self::memos): what a read of it must
    /// gather as its miss did.
    type Filed: Copy;

    fn memos(&self) -> &TreeMemos<'p, 'o, Self::Filed>;

    /// Begin an entry's miss.
    fn open_entry(&mut self);

    /// End the entry's miss begun last, whatever it came to: what to file beside the entry.
    fn close_entry(&mut self) -> Self::Filed;

    /// Whether the entry filed beside `filed` still stands, gathering what reading it reads where it
    /// does.
    fn stands(&mut self, filed: Self::Filed) -> bool;

    /// The binder birthing the `MODULE` body `body`, where the load settled it as given at its
    /// statement and it lies on the reader's chain: the run binds it at its statement.
    fn born(&self, body: Segment) -> Option<crate::scope::Binder>;
}

/// The one evaluator of content trees: the lattice's chain, the scratch and the program storage it
/// lays in, the program's shapes, the records it reads, and the binding it writes in, `None` for
/// the walk, which binds nothing.
pub struct Applying<'f, 'w, 'n, 'p, 'x, 'g, 'tier, 'pair, 'reg, L, R> {
    pub types: &'x Chain<'tier, 'pair, 'reg, 'x>,
    pub scratch: BumpAllocator<'p>,
    pub lay: L,
    pub shapes: &'g Shapes<'g>,
    pub records: &'f mut R,
    pub binding: Option<Under<'f, 'w, 'n, 'g>>,
}

impl<'p, 'o: 'p, 'x, 'g: 'o, 'tier: 'o, 'pair, 'reg, L: Lays<'o>, R: Records<'p, 'o>>
    Applying<'_, '_, '_, 'p, 'x, 'g, 'tier, 'pair, 'reg, L, R>
{
    /// `tree`'s value member `label`, read at the part at `site`: through a body, the member's
    /// binding there; through a leaf, the leaf with its chain extended; through a header, the
    /// member at the type its carried signature declares; through a closed view, the member as
    /// the run's view builds it. `None` through anything else.
    pub fn read_member(
        &mut self,
        tree: Tree<'o>,
        label: ValueSymbol,
        site: Site,
    ) -> Read<'o, Option<Tree<'o>>> {
        self.read_step(tree, label, &[], &mut None, site)
    }

    /// `tree` read through each of `labels` in turn, at the part at `site`: `None` where a step
    /// reads nothing. A leaf's chain is extended as a prefix of `labels`, or of one chain joining
    /// the leaf's to them, so the read lays O(n) labels for an n-step chain.
    pub fn read_chain(
        &mut self,
        tree: Tree<'o>,
        labels: &'o [ValueSymbol],
        site: Site,
    ) -> Read<'o, Option<Tree<'o>>> {
        let (mut read, mut joined) = (tree, None);
        for at in 0..labels.len() {
            match self.read_step(read, labels[at], &labels[at..], &mut joined, site)? {
                Some(next) => read = next,
                None => return Ok(None),
            }
        }
        Ok(Some(read))
    }

    /// [`read_member`](Self::read_member) as one step of [`read_chain`](Self::read_chain): `rest`
    /// is the chain's labels from `label` on, empty for a lone read, and `joined` the chain the
    /// read laid joining a leaf's chain to them, where it laid one.
    fn read_step(
        &mut self,
        tree: Tree<'o>,
        label: ValueSymbol,
        rest: &'o [ValueSymbol],
        joined: &mut Option<&'o [ValueSymbol]>,
        site: Site,
    ) -> Read<'o, Option<Tree<'o>>> {
        Ok(match tree {
            Tree::Body { body, captures, .. } => {
                match self.shapes.shape_at(body).slot(BinderSymbol::Value(label)) {
                    Some((slot, _)) => Some(self.records.member(body, captures, slot, site)?),
                    None => None,
                }
            }
            Tree::Leaf(Leaf::Bound {
                binder,
                chain,
                within,
                ..
            }) => Some(Tree::bound(
                binder,
                self.extended(chain, label, rest, joined),
                within,
            )),
            Tree::Leaf(Leaf::Call {
                call,
                holder,
                chain,
                ..
            }) => Some(Tree::called(
                call,
                holder,
                self.extended(chain, label, rest, joined),
            )),
            Tree::Leaf(Leaf::Unnamed(site)) => Some(Tree::Leaf(Leaf::Unnamed(site))),
            Tree::Building { built, seen, .. } => {
                let (types, scratch) = (self.types, self.scratch);
                match *built {
                    Built::Record(fields) => {
                        let field = fields
                            .iter()
                            .find(|(name, _)| name.symbol() == label.symbol());
                        match (field, seen) {
                            (None, _) => None,
                            // A record literal's field is seen at its own type.
                            (Some((_, part)), None) => Some(part.tree),
                            // The run re-stamps a field it reads at the type the record's seen
                            // type gives it.
                            (Some((_, part)), Some(seen)) => {
                                match declared_field(types, scratch, seen, label.symbol()) {
                                    Some(field) => {
                                        Some(self.retyped_tree(part.tree, field.into(), site)?)
                                    }
                                    None => None,
                                }
                            }
                        }
                    }
                    // Through a tagged value, the run reads its payload at the representation.
                    Built::Tagged { head, payload } => {
                        let represented = match seen {
                            Some(seen) => representation(types, scratch, seen),
                            // A family's representation is over what its payload solves.
                            None => match types.member_schema(head) {
                                Some(NodeSchema::NewType(represented)) => Some(represented),
                                _ => return Ok(None),
                            },
                        };
                        let through = match represented {
                            Some(represented) => {
                                self.retyped_tree(payload.tree, represented.into(), site)?
                            }
                            None => payload.tree,
                        };
                        self.read_step(through, label, rest, joined, site)?
                    }
                }
            }
            Tree::Arm { arm, .. } => {
                let chain = self.extended(arm.chain, label, rest, joined);
                Some(Tree::arm(resident(self.lay, ArmNode { chain, ..*arm })))
            }
            // Through a header, the member at the type its carried signature declares it; through
            // a record value or a variant re-stamped, the field its record type declares.
            Tree::Retyped {
                carried, source, ..
            } => {
                let (types, scratch) = (self.types, self.scratch);
                let declared = signature_member(
                    &*self.records,
                    types,
                    scratch,
                    carried,
                    BinderSymbol::Value(label),
                )
                .and_then(|read| read.declared.as_type())
                .or_else(|| match judge::static_of(types, carried) {
                    Some(carried) => declared_field(types, scratch, carried, label.symbol())
                        .map(Parametric::from),
                    // A record type written over names declares each field over them.
                    None => match judge::node_unless_variable(types, carried)? {
                        TypeNode::Record { fields } => fields.get(label.symbol()),
                        _ => None,
                    },
                });
                match (
                    self.read_step(*source, label, rest, joined, site)?,
                    declared,
                ) {
                    (Some(member), Some(declared)) => {
                        Some(self.retyped_tree(member, declared, site)?)
                    }
                    _ => None,
                }
            }
            // Through a view the load knows, the member as the run's view builds it.
            Tree::View { underlying, .. } if tree.closed() => {
                self.view_member(tree, *underlying, label, rest, joined, site)?
            }
            Tree::Digest(..) | Tree::TypeValue { .. } | Tree::Knot { .. } | Tree::View { .. } => {
                None
            }
        })
    }

    /// The member `label` of `view`, a closed view over `underlying`, as the run's view builds it
    /// from the underlying's: carried, retyped to the type the view declares, where its slot's two
    /// sides read alike and hand out no module the view views; a nested module's own view,
    /// retyped to that type, where the slot is a signature or an application of one. `None` where
    /// the load does not know what the view binds, or the run rebuilds the member otherwise.
    fn view_member(
        &mut self,
        view: Tree<'o>,
        underlying: Tree<'o>,
        label: ValueSymbol,
        rest: &'o [ValueSymbol],
        joined: &mut Option<&'o [ValueSymbol]>,
        site: Site,
    ) -> Read<'o, Option<Tree<'o>>> {
        let Some(exposure) = self.view_of(view, site)? else {
            return Ok(None);
        };
        let (Some(from), Some(built)) = (exposure.from, exposure.built) else {
            return Ok(None);
        };
        let Some(declared) = crate::type_lattice::member(exposure.sig.value_slots, label) else {
            return Ok(None);
        };
        let (types, scratch) = (self.types, self.scratch);
        let hidden = built.record.hidden;
        let side = |bindings, hidden| {
            (view::read_side(types, scratch, declared, bindings, hidden).as_type())
                .and_then(|side| judge::static_of(types, side))
        };
        let (Some(src), Some(dst)) = (side(from.bindings, hidden), side(built.to.bindings, &[]))
        else {
            return Ok(None);
        };
        let Some(member) = self.read_step(underlying, label, rest, joined, site)? else {
            return Ok(None);
        };
        if view::carries(types, scratch, src == dst, dst.into(), true) {
            return Ok(Some(self.retyped_tree(member, dst.into(), site)?));
        }
        if !matches!(
            types.node(dst),
            TypeNode::Signature { .. } | TypeNode::SignatureApply { .. }
        ) {
            return Ok(None);
        }
        let nested = self.nested_view_tree((dst, src), hidden, member, site)?;
        Ok(Some(self.retyped_tree(nested, dst.into(), site)?))
    }

    /// The view the run builds of a nested module member whose content is `source`, at its slot's
    /// application `dst` read on the view's side, admitted at `src` read on the underlying's,
    /// under the enclosing view's carriers `context`: what a tree read and the lay of a view both
    /// build, so the two compute one exposure.
    pub fn nested_view_tree(
        &mut self,
        (dst, src): (KType, KType),
        context: &[(KType, KType)],
        source: Tree<'o>,
        site: Site,
    ) -> Read<'o, Tree<'o>> {
        let context = collect(self.lay, context.iter().copied());
        Ok((self.view_held_at((dst.into(), src.into()), context, source, site)?).0)
    }

    /// A leaf's `chain` extended by `label`, as [`read_step`](Self::read_step) reads it.
    fn extended(
        &self,
        chain: &'o [ValueSymbol],
        label: ValueSymbol,
        rest: &'o [ValueSymbol],
        joined: &mut Option<&'o [ValueSymbol]>,
    ) -> &'o [ValueSymbol] {
        let next = chain.len();
        match *joined {
            // A leaf this read extended already: its chain is a prefix of the joined one.
            Some(joined)
                if std::ptr::eq(chain.as_ptr(), joined.as_ptr())
                    && joined.get(next) == Some(&label) =>
            {
                &joined[..=next]
            }
            _ if rest.is_empty() => {
                let labels = chain.iter().copied().chain([label]);
                self.lay_chain(labels, next + 1)
            }
            _ => {
                let whole = match chain {
                    [] => rest,
                    _ => self.lay_chain(chain.iter().chain(rest).copied(), next + rest.len()),
                };
                *joined = Some(whole);
                &whole[..=next]
            }
        }
    }

    /// The `len` labels of a leaf's chain, laid in program storage.
    fn lay_chain(
        &self,
        labels: impl Iterator<Item = ValueSymbol>,
        len: usize,
    ) -> &'o [ValueSymbol] {
        Note::ChainLabels(len).counted();
        let mut chain = BumpVec::with_capacity_in(len, self.scratch);
        chain.extend(labels);
        collect(self.lay, chain.iter().copied())
    }

    /// `tree` retyped to `declared` where the run retypes its value — a parameter binding its
    /// argument, a frame's return, an annotated `LET`, a member read through a header. A closure
    /// or a module whose own type the load knows is retyped exactly, under a header only where the
    /// run lays one, and a header's tree is re-retyped over its bare member. An open tree, and any
    /// tree retyped to a `declared` written over names, is keyed on the type it is retyped to,
    /// which the run retypes one value to one way and a binding closes by retyping again; a closed
    /// one whose own type the load does not know is a leaf no binder names, at `site`. A digest is
    /// a scalar, which keeps its type, a type value, which a kind may re-stamp — its tree is then
    /// such a leaf — or a module a frame binds, retyped as a body is. A record value or a variant
    /// is re-stamped where the run re-stamps it: a building node the load closed at what the
    /// retype targets, and an open one, an arm's `it` or a leaf keyed at `declared`.
    pub fn retyped_tree(
        &mut self,
        tree: Tree<'o>,
        declared: Parametric,
        site: Site,
    ) -> Read<'o, Tree<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let unnamed = Tree::Leaf(Leaf::Unnamed(site));
        if let Tree::Leaf(Leaf::Unnamed(_)) = tree {
            return Ok(tree);
        }
        if let Tree::Digest(_, None) | Tree::TypeValue { .. } = tree {
            // A type value retyped to a kind may take it, and its digest names its kind. A
            // run-bound variable is a kind only as a binding gives it: the tree is keyed at it,
            // which a binding retypes it to closed.
            return Ok(match judge::node_unless_variable(types, declared) {
                Some(TypeNode::OfKind(_)) => unnamed,
                None if judge::names_held(types, scratch, declared) != judge::Names::Unbound => {
                    Tree::retyped(types, declared, resident(self.lay, tree))
                }
                _ => tree,
            });
        }
        // A type written over names keys the tree at it, which a binding retypes it to closed, so
        // reading it closed judges nothing.
        let Some(declared) = judge::static_of(types, declared) else {
            return Ok(Tree::retyped(types, declared, resident(self.lay, tree)));
        };
        // A record value or a variant is re-stamped where the run re-stamps it: a building node
        // the load closed, at what the retype targets; an open one, an arm's `it` or a leaf keyed
        // at `declared`, which a binding re-stamps once it substitutes.
        if let Tree::Building {
            built,
            seen: Some(seen),
            ..
        } = tree
        {
            return match retype_target(types, scratch, seen.into(), declared).as_type() {
                Some(target) if target == seen => Ok(tree),
                Some(target) => {
                    let key = (tree.identity(), target);
                    let memoized = self.records.memos().restamps.hit(&key);
                    if let Some(restamped) = self.read_entry(memoized) {
                        return Ok(restamped);
                    }
                    self.records.open_entry();
                    let restamped = self.shown(built, seen, site).and_then(|shown| {
                        let shown = resident(self.lay, shown);
                        self.building_at(shown, target, site)
                    });
                    let filed = self.records.close_entry();
                    let restamped = restamped?;
                    self.records.memos().restamps.file(key, restamped, filed);
                    Ok(restamped)
                }
                None => Ok(unnamed),
            };
        }
        if retypes_data(types, declared)
            && !tree.closed()
            && matches!(
                tree.bare(),
                Tree::Building { .. } | Tree::Arm { .. } | Tree::Leaf(_)
            )
        {
            return Ok(Tree::retyped(
                types,
                declared.into(),
                resident(self.lay, tree),
            ));
        }
        if !retypes_by_header(types, declared) {
            return Ok(tree);
        }
        let (bare, own) = match tree {
            Tree::Retyped {
                carried, source, ..
            } => (
                *source,
                // A closed tree's carried type is closed ([`Tree::retyped`]).
                tree.closed()
                    .then(|| judge::static_of(types, carried))
                    .flatten(),
            ),
            Tree::Knot { members, index, .. } => {
                let node = members[index as usize];
                let own = match self.records.callable(node.body) {
                    Static::Closed(callable) if matches!(node.born, BornAt::Unquantified) => {
                        callable.ktype.as_type()
                    }
                    _ => None,
                };
                (tree, own)
            }
            Tree::Body { .. } | Tree::View { .. } | Tree::Digest(_, Some(_)) => {
                (tree, self.carried(tree, site)?)
            }
            _ => (tree, None),
        };
        Ok(match own {
            Some(own) => {
                let target = retype_target(types, scratch, own.into(), declared);
                let bare_own = match tree {
                    Tree::Retyped { .. } => None,
                    _ => Some(own),
                };
                match (target.as_type(), bare_own) {
                    (Some(target), Some(bare_own)) if target == bare_own => bare,
                    (Some(target), _) => {
                        Tree::retyped(types, target.into(), resident(self.lay, bare))
                    }
                    (None, _) => unnamed,
                }
            }
            // A header pinning every head parameter is the restamp target at every own type.
            None if tree.closed() && !leaves_unpinned(types, declared.into()) => {
                Tree::retyped_closed(declared, resident(self.lay, tree))
            }
            // A body whose binder is typed as the type it carries reads through that binder, which
            // the run binds at its statement.
            None if let Tree::Body { body, .. } = tree
                && let Some(binder) = self.records.born(body) =>
            {
                let leaf = Tree::bound(binder, &[], None);
                Tree::retyped(types, declared.into(), resident(self.lay, leaf))
            }
            None if tree.closed() => unnamed,
            None => Tree::retyped(types, declared.into(), resident(self.lay, tree)),
        })
    }

    /// The opaque view at `application` over `source`, read at the part at `site`: built over
    /// the source's underlying and keyed on what its fit solves over it, where the load knows
    /// both, and open otherwise — a view of a view that shows a part its source hides among them.
    pub fn view_tree(
        &mut self,
        application: Parametric,
        source: Tree<'o>,
        site: Site,
    ) -> Read<'o, Tree<'o>> {
        Ok(self.view_tree_held(application, source, site)?.0)
    }

    /// [`view_tree`](Self::view_tree) beside the type `source` carries, where the load knows it,
    /// and the member the view shows that its source hides, where it does: its fit is memoized by
    /// `application` and the source's identity, and a closed view's [`view_of`](Self::view_of)
    /// seeded from the same fit.
    pub fn view_tree_held(
        &mut self,
        application: Parametric,
        source: Tree<'o>,
        site: Site,
    ) -> Read<'o, (Tree<'o>, Option<KType>, Option<Revealed>)> {
        self.view_held_at((application, application), &[], source, site)
    }

    /// [`view_tree_held`](Self::view_tree_held) for a view at `application` admitted at
    /// `admitted`, under the enclosing view's carriers `context`: a `:|`'s two are one and its
    /// context empty; a nested module member's are its slot's two sides, as the run's coercion
    /// views it. Only a `:|`'s fit is memoized, by `application` and the source's identity.
    fn view_held_at(
        &mut self,
        (application, admitted): (Parametric, Parametric),
        context: &'o [(KType, KType)],
        source: Tree<'o>,
        site: Site,
    ) -> Read<'o, (Tree<'o>, Option<KType>, Option<Revealed>)> {
        let (types, scratch) = (self.types, self.scratch);
        // An application written over names has no fit until a binding closes it: open, a view a
        // binding substitutes, so reading it closed judges nothing.
        let closed = (judge::static_of(types, application))
            .and_then(|application| Some((application, judge::static_of(types, admitted)?)));
        let Some((application, admitted)) = closed else {
            let underlying = resident(self.lay, underlying_tree(self.lay, source));
            let source = resident(self.lay, source);
            return Ok((
                Tree::view(
                    types,
                    (application, admitted),
                    context,
                    source,
                    underlying,
                    None,
                ),
                None,
                None,
            ));
        };
        let key = (application, source.identity());
        let memoized = admitted == application && context.is_empty();
        let fitted = match memoized {
            true => self.records.memos().fits.hit(&key),
            false => None,
        };
        let (from, held, revealed, seed) = match self.read_entry(fitted) {
            Some((from, held, revealed)) => (from, held, revealed, None),
            None => {
                Note::Fit.counted();
                self.records.open_entry();
                let operand = self.operand_of(source, site);
                let filed = self.records.close_entry();
                let operand = operand?;
                let (exposure, revealed) =
                    match view::exposure(operand, application, admitted, context, types, scratch) {
                        Ok(exposure) => (Some((exposure, filed)), None),
                        Err(Unascribable::Reveals { member }) => (None, Some(member)),
                        Err(_) => (None, None),
                    };
                let from = exposure
                    .and_then(|(exposure, _)| exposure.from)
                    .map(|from| from.handle);
                if memoized {
                    let fit = (from, operand.held, revealed);
                    self.records.memos().fits.file(key, fit, filed);
                }
                (from, operand.held, revealed, exposure)
            }
        };
        // Built over this source itself, which another of its identity may not be.
        let underlying = underlying_tree(self.lay, source);
        let tree = Tree::view(
            types,
            (application.into(), admitted.into()),
            context,
            resident(self.lay, source),
            resident(self.lay, underlying),
            from,
        );
        // A closed view's underlying is closed, so its fit read what the view binds too.
        if let (identity @ Identity::Closed(_), Some((viewed, filed))) = (tree.identity(), seed) {
            (self.records.memos().views).file(identity, Some(viewed), filed);
        }
        Ok((tree, held, revealed))
    }

    /// The operand a `:|` over `source` reads: the type it carries, its bare member's digest, and
    /// that member as a view, each where the load knows it — a `MODULE` body a transparent view of
    /// itself, a closed view by what the load computed for it, and a module a frame binds by what
    /// the frame recorded beside its digest.
    pub fn operand_of(&mut self, source: Tree<'o>, site: Site) -> Read<'o, Operand<'p>> {
        let held = self.carried(source, site)?;
        let bare = source.bare();
        let as_view = match bare {
            Tree::Body { .. } => Some(Bare {
                signature: self.carried(bare, site)?,
                sealing: None,
            }),
            Tree::View { underlying, .. } if bare.closed() => {
                let built = self.view_of(bare, site)?.and_then(|viewed| viewed.built);
                let underlying_signature = self.carried(*underlying, site)?;
                match (built, underlying_signature, underlying.digest()) {
                    (Some(built), Some(underlying_signature), Some(digest)) => Some(Bare {
                        signature: Some(built.view),
                        sealing: Some(Sealing {
                            record: built.record,
                            underlying_signature,
                            underlying: digest,
                        }),
                    }),
                    _ => None,
                }
            }
            Tree::Digest(_, Some(bare)) => Some(*bare),
            _ => None,
        };
        Ok(Operand {
            held,
            digest: bare.digest(),
            bare: as_view,
        })
    }

    /// The type a value whose content is `tree` carries, where the load knows it exactly.
    pub fn carried(&mut self, tree: Tree<'o>, site: Site) -> Read<'o, Option<KType>> {
        Ok(match tree {
            Tree::Body { body, .. } => self.records.signature(body),
            Tree::View { .. } => (self.view_of(tree, site)?)
                .and_then(|viewed| viewed.built)
                .map(|built| built.view),
            // A module a frame binds, by the signature it recorded beside the digest.
            Tree::Digest(_, Some(bare)) => bare.signature,
            // A closed header's type is the one the load computed for it: a closed tree's carried
            // type is closed ([`Tree::retyped`]).
            Tree::Retyped { carried, .. } => tree
                .closed()
                .then(|| judge::static_of(self.types, carried))
                .flatten(),
            // A settled record value or variant, by the type the run sees it at.
            Tree::Building { seen, .. } => seen,
            _ => None,
        })
    }

    /// The building node of `built`, read at the part at `site`: settled where every part is
    /// closed and the load knows the type each carries, seen at the type the run constructs it at;
    /// else open. A construction the run refuses is a leaf no binder names, since nothing passes.
    pub fn built(&mut self, built: Built<'o>, site: Site) -> Read<'o, Tree<'o>> {
        let built = resident(self.lay, built);
        if !built.parts().all(|part| part.tree.closed()) {
            return Ok(Tree::building_open(built));
        }
        let (types, scratch) = (self.types, self.scratch);
        let mut owns = BumpVec::new_in(scratch);
        for part in built.parts() {
            let own = match self.carried(part.tree, site)? {
                Some(own) => Some(own),
                None => part.own.and_then(|own| judge::static_of(types, own)),
            };
            match own {
                Some(own) => owns.push(own),
                // A guessed type would key two contents the run tells apart as one.
                None => return Ok(Tree::building_open(built)),
            }
        }
        let seen = match *built {
            Built::Record(fields) => Ok(record_type(
                types,
                scratch,
                (fields.iter().map(|(name, _)| *name)).zip(owns.iter().copied()),
            )),
            Built::Tagged { head, .. } => construction(types, scratch, head, owns[0]),
        };
        match seen {
            Ok(seen) => self.building_at(built, seen, site),
            Err(_) => Ok(Tree::Leaf(Leaf::Unnamed(site))),
        }
    }

    /// What `built`, seen at `seen`, holds as the run re-stamps it: each part it shows, as it shows
    /// it there. A field it hides, or shows at exactly `Null`, is gone: no later type shows what it
    /// stores.
    fn shown(&mut self, built: &Built<'o>, seen: KType, site: Site) -> Read<'o, Built<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        Ok(match *built {
            Built::Record(fields) => {
                let mut parts = BumpVec::with_capacity_in(fields.len(), scratch);
                for (name, part) in fields {
                    let field = declared_field(types, scratch, seen, name.symbol());
                    if let Some(field) = field.filter(|field| *field != KType::NULL) {
                        let tree = self.retyped_tree(part.tree, field.into(), site)?;
                        parts.push((*name, Part { tree, ..*part }));
                    }
                }
                Built::Record(collect(self.lay, parts.iter().copied()))
            }
            Built::Tagged { head, payload } => Built::Tagged {
                head,
                payload: match representation(types, scratch, seen) {
                    Some(represented) => Part {
                        tree: self.retyped_tree(payload.tree, represented.into(), site)?,
                        ..payload
                    },
                    None => payload,
                },
            },
        })
    }

    /// The building node of `built`, every part closed, seen at `seen`: each part the run's digest
    /// reads, seen at the type `seen` shows it at.
    fn building_at(&mut self, built: &'o Built<'o>, seen: KType, site: Site) -> Read<'o, Tree<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let unnamed = Tree::Leaf(Leaf::Unnamed(site));
        match *built {
            Built::Record(fields) => {
                let TypeNode::Record { fields: shows } = types.node(seen) else {
                    return Ok(unnamed);
                };
                let mut shown = BumpVec::with_capacity_in(shows.len(), scratch);
                shown.extend(shows.iter());
                shown.sort_unstable_by_key(|(name, _)| name.symbol());
                let mut identities = BumpVec::with_capacity_in(shown.len(), scratch);
                for (name, field) in shown.iter().copied() {
                    let part = fields
                        .iter()
                        .find(|(held, _)| held.symbol() == name.symbol());
                    let identity = match part {
                        // The run reads a field seen at exactly `Null` as `null`, stored or not.
                        _ if field == KType::NULL => {
                            Identity::Closed(literal_digest(&KLiteral::Null))
                        }
                        Some((_, part)) => {
                            (self.retyped_tree(part.tree, field.into(), site)?).identity()
                        }
                        None => return Ok(unnamed),
                    };
                    identities.push((name.symbol(), identity));
                }
                Ok(Tree::building(built, seen, ShownParts::Fields(&identities)))
            }
            Built::Tagged { payload, .. } => {
                let identity = match representation(types, scratch, seen) {
                    Some(represented) => {
                        (self.retyped_tree(payload.tree, represented.into(), site)?).identity()
                    }
                    None => payload.tree.identity(),
                };
                Ok(Tree::building(built, seen, ShownParts::Payload(identity)))
            }
        }
    }

    /// The `it` of `arm`, read at the part at `site`: where the load can tell the arm the run
    /// takes, the content the run binds `it` to, read through the arm's chain, or a leaf no binder
    /// names where the run takes another arm, so a missed arm passes nothing; else the arm node.
    pub fn arm_tree(&mut self, arm: ArmNode<'o>, site: Site) -> Read<'o, Tree<'o>> {
        let unnamed = Tree::Leaf(Leaf::Unnamed(site));
        Ok(match self.taken(&arm, site)? {
            Taken::It(it) => (self.read_chain(it, arm.chain, site)?).unwrap_or(unnamed),
            Taken::Missed => unnamed,
            Taken::Undecided => Tree::arm(resident(self.lay, arm)),
        })
    }

    /// What the run binds `arm`'s `it` to, as the run's `MATCH` chooses its arm: by the type a
    /// construction carries under `UNDER` — its head, or a family's application its building node
    /// was seen at — else by the type the scrutinee carries.
    fn taken(&mut self, arm: &ArmNode<'o>, site: Site) -> Read<'o, Taken<'o>> {
        let (types, scratch, shapes) = (self.types, self.scratch, self.shapes);
        let (union, family) = match arm.clause {
            ArmClause::With => (None, false),
            ArmClause::Under(union) | ArmClause::Family(union) => {
                match judge::static_of(types, union) {
                    Some(union) => (Some(union), matches!(arm.clause, ArmClause::Family(_))),
                    None => return Ok(Taken::Undecided),
                }
            }
        };
        let guard_of = |at: usize| {
            let block = shapes.shape_at(arm.arms[at].arm);
            block.arm().expect("an arm knows it is one").guard
        };
        let (index, count) = (usize::from(arm.index), arm.arms.len());
        // A construction carries its head, or for a family the application the payload solves,
        // which a settled building node was seen at: the label arm whose variant it satisfies
        // admits it, no other label arm does, and a label arm outranks `_`.
        if let (
            Some(union),
            Tree::Building {
                built: Built::Tagged { head, payload },
                seen,
                ..
            },
        ) = (union, arm.scrutinee.bare())
        {
            let constructor = matches!(
                types.member_schema(*head),
                Some(NodeSchema::TypeConstructor { .. })
            );
            let carried = match (constructor, seen) {
                (false, _) => *head,
                (true, Some(seen)) => seen,
                (true, None) => return Ok(Taken::Undecided),
            };
            let label_admits = |at: usize| match guard_of(at) {
                Guard::Label(label) => closed_variant(types, union, label)
                    .filter(|variant| satisfied_by(types, scratch, *variant, carried)),
                _ => None,
            };
            let labelled = (0..count).find(|at| label_admits(*at).is_some());
            let taken = labelled.or_else(|| {
                (0..count)
                    .find(|at| matches!(guard_of(*at), Guard::Default))
                    .filter(|_| satisfied_by(types, scratch, union, carried))
            });
            if taken != Some(index) {
                return Ok(Taken::Missed);
            }
            // A label's `it` is the payload at the variant's representation, under a bare family
            // at the application the construction carries, as the run re-stamps it.
            let restamped = labelled.and_then(|at| match family {
                true => Some(carried),
                false => label_admits(at),
            });
            return Ok(Taken::It(
                match restamped.and_then(|variant| representation(types, scratch, variant)) {
                    Some(represented) => {
                        self.retyped_tree(payload.tree, represented.into(), site)?
                    }
                    None => payload.tree,
                },
            ));
        }
        // Under a bare family, a label arm's payload is the application's the run carries, which
        // only a construction shows.
        if family {
            return Ok(Taken::Undecided);
        }
        let Some(carried) = self.carried(arm.scrutinee, site)? else {
            return Ok(Taken::Undecided);
        };
        let mut guards = BumpVec::with_capacity_in(count, scratch);
        for at in 0..count {
            let guard = guard_of(at);
            let admits = match guard {
                Guard::Type(_) => {
                    match (arm.arms[at].admits).and_then(|by| judge::static_of(types, by)) {
                        Some(by) => Some(by),
                        None => return Ok(Taken::Undecided),
                    }
                }
                Guard::Label(label) => union.and_then(|union| closed_variant(types, union, label)),
                Guard::Value(_) | Guard::Default => None,
            };
            guards.push((guard, admits));
        }
        let admits = |at: usize| match guards[at] {
            // A value whose type the load knows is a module, a record value or a tagged value:
            // no scalar equals it.
            (Guard::Value(_), _) => false,
            (Guard::Default, _) => {
                union.is_none_or(|union| satisfied_by(types, scratch, union, carried))
            }
            (_, Some(by)) => satisfied_by(types, scratch, by, carried),
            (_, None) => false,
        };
        // Every arm kept as *maybe*: `select::arm` asks each, as the run does of the arms the load
        // kept, and ranks the admitting ones.
        let mut kept = BumpVec::with_capacity_in(count, scratch);
        let arms = crate::scope::Members::<crate::scope::MatchArm>::below(count);
        kept.extend(arms.iter().map(|at| (at, Verdict::Maybe)));
        let arms = Arms {
            kept: &kept,
            ranking: Elimination::Open,
            chosen: None,
        };
        match select::arm(types, scratch, arms, &guards, admits) {
            Ok(chosen) if chosen == index => {}
            _ => return Ok(Taken::Missed),
        }
        Ok(match guards[index] {
            (Guard::Type(_), Some(by)) => {
                Taken::It(self.retyped_tree(arm.scrutinee, by.into(), site)?)
            }
            (Guard::Default, _) if union.is_none() => Taken::It(arm.scrutinee),
            // The payload of a value the load did not build is no tree.
            _ => Taken::Undecided,
        })
    }

    /// What the view `tree` binds, where the load knows it: a closed opaque view's over its
    /// source's operand and its underlying, memoized by identity.
    pub fn view_of(&mut self, tree: Tree<'o>, site: Site) -> Read<'o, Option<Exposure<'o, 'p>>> {
        let Tree::View {
            application,
            admitted,
            context,
            source,
            identity,
            ..
        } = tree
        else {
            return Ok(None);
        };
        Note::ViewRead.counted();
        // An open view's fit or source is unknown (`Tree::view`), so it binds nothing the load
        // knows.
        let Identity::Closed(_) = identity else {
            return Ok(None);
        };
        let memoized = self.records.memos().views.hit(&identity);
        if let Some(viewed) = self.read_entry(memoized) {
            return Ok(viewed);
        }
        // A closed view's application is closed ([`Tree::view`]), and so is the type it was
        // admitted at.
        let (Some(application), Some(admitted)) = (
            judge::static_of(self.types, application),
            judge::static_of(self.types, admitted),
        ) else {
            return Ok(None);
        };
        Note::Fit.counted();
        self.records.open_entry();
        let operand = self.operand_of(*source, site);
        let filed = self.records.close_entry();
        let operand = operand?;
        let (types, scratch) = (self.types, self.scratch);
        let viewed = view::exposure(operand, application, admitted, context, types, scratch).ok();
        self.records.memos().views.file(identity, viewed, filed);
        Ok(viewed)
    }

    /// The module the binding binds a binder of `segment`, or of a block around it, holding a tree of
    /// `identity` to.
    fn module_held(&self, segment: Segment, identity: Identity) -> Option<Tree<'o>> {
        (self.binding?).held(self.types, self.lay, segment, identity)
    }

    /// What the binding gives `unknown`, where it binds it.
    fn bound(&self, unknown: Unknown) -> Option<Bound<'o>> {
        (self.binding?).bound(self.types, self.lay, unknown)
    }

    /// What a memo `entry` holds, what it was filed beside gathered: `None` where it no longer
    /// stands.
    fn read_entry<T>(&mut self, entry: Option<(T, R::Filed)>) -> Option<T> {
        let (held, filed) = entry?;
        self.records.stands(filed).then_some(held)
    }

    /// `callee`'s summary with `arguments` and `solution` substituted, for a call at `site`:
    /// `None` where the callee has no summary. A solution the load cannot close, `None`, unfolds
    /// only a summary that reads none of it: one over its arguments alone, whatever the points.
    pub fn unfold(
        &mut self,
        callee: &'g BodyShape<'g>,
        arguments: &[(Slot, Tree<'o>)],
        solution: Option<&[(Slot, Parametric)]>,
        site: Site,
    ) -> Read<'o, Option<Tree<'o>>> {
        let Some(summary) = self.records.summary(callee.segment())? else {
            return Ok(None);
        };
        // A type the summary writes over names may name the callee's own `FOR ALL` names, which
        // the call's points would have to be written into.
        let solution = match solution {
            Some(solution) if solution.is_empty() || !self.writes_types(&summary) => solution,
            None if !self.reads_solution(&summary, callee) => &[],
            _ => return Ok(None),
        };
        let call = Unfolded {
            callee: callee.segment(),
            arguments: collect(self.lay, arguments.iter().copied()),
            solution: collect(self.lay, solution.iter().copied()),
        };
        let mut done = bump_table(self.scratch);
        let substituted = self.substituted(summary, Substitution::Call(&call), site, &mut done)?;
        // The frame retypes its value to its declared return.
        let returns = match self
            .callable_type(callee)
            .map(|ty| ty.view(self.types).body)
        {
            Some(TypeNode::KFunction { ret, .. }) => self.at_solution(callee, ret, call.solution),
            _ => None,
        };
        Ok(Some(match returns {
            Some(returns) => self.retyped_tree(substituted, returns, site)?,
            None => substituted,
        }))
    }

    /// `callee`'s function type as the load fixed it ([`callable_type`]).
    fn callable_type(&self, callee: &BodyShape<'_>) -> Option<DeclaredType<Parametric>> {
        callable_type(self.records.callable(callee.segment()))
    }

    /// `ty`, a position of `callee`'s type, at the call solving its `FOR ALL` variables to
    /// `solution`: each variable written in, or `None` where one has no point there, which a
    /// position read off its scheme would name outside the scheme.
    fn at_solution(
        &self,
        callee: &BodyShape<'_>,
        ty: Parametric,
        solution: &[(Slot, Parametric)],
    ) -> Option<Parametric> {
        let quantified = match self.records.callable(callee.segment()) {
            Static::Closed(callable) => callable.quantifier_map,
            Static::Rigid { value, .. } => value.quantifier_map,
            Static::Unknown => return None,
        };
        if quantified.is_empty() {
            return Some(ty);
        }
        let mut bindings = BumpVec::with_capacity_in(quantified.iter().len(), self.scratch);
        bindings.resize(quantified.iter().len(), Parametric::from(KType::NEVER));
        for (name, index) in quantified.iter() {
            let (slot, _) = callee.slot(BinderSymbol::Type(name))?;
            let (_, point) = solution.iter().find(|(held, _)| *held == slot)?;
            *bindings.get_mut(index)? = *point;
        }
        Some(crate::type_lattice::substitute_quantified(
            self.types,
            self.scratch,
            ty,
            &bindings,
        ))
    }

    /// Whether `tree`, `callee`'s summary, reads what its call solves: a type written over names, a
    /// type value, which may name `callee`'s own `FOR ALL` names, or a leaf on a binder of `callee`
    /// or a body in it other than a parameter, which a call keys on its solution or reads it from.
    fn reads_solution(&self, tree: &Tree<'o>, callee: &BodyShape<'_>) -> bool {
        self.holds_open(tree, |tree| {
            let own = match tree {
                Tree::TypeValue { .. } => true,
                Tree::Leaf(Leaf::Bound { binder, .. }) => {
                    let parameter = binder.body == callee.segment()
                        && binder.slot().is_some_and(|slot| {
                            let named = callee.slot_name(slot);
                            matches!(named, BinderSymbol::Value(_))
                                && callee.slot(named).map(|(_, at)| at) == Some(Position::PARAMETER)
                        });
                    inside(self.shapes, binder.body, callee.segment()) && !parameter
                }
                _ => false,
            };
            own || self.node_writes_types(tree)
        })
    }

    /// Whether `tree` holds a type written over names, in any of its nodes or a call keying a leaf:
    /// a type value aside, whose `FOR ALL` names a call writes its points into.
    fn writes_types(&self, tree: &Tree<'o>) -> bool {
        self.holds_open(tree, |tree| self.node_writes_types(tree))
    }

    /// Whether `tree` or a tree it is built over is one `holds` answers for, closed ones aside: a
    /// type written over names keeps its node's identity open.
    fn holds_open(&self, tree: &Tree<'o>, holds: impl Fn(&Tree<'o>) -> bool) -> bool {
        tree.reach(|tree| match tree {
            _ if tree.closed() => Reach::Skip,
            _ if holds(tree) => Reach::Stop,
            _ => Reach::Enter,
        })
    }

    /// Whether `tree`'s own node holds a type written over names, as
    /// [`writes_types`](Self::writes_types) reads it.
    fn node_writes_types(&self, tree: &Tree<'o>) -> bool {
        let open = |ty: &Parametric| judge::static_of(self.types, *ty).is_none();
        match tree {
            Tree::Knot { members, .. } => {
                (members.iter()).any(|node| node.born.digested().iter().any(open))
            }
            Tree::View {
                application,
                admitted,
                ..
            } => open(application) || open(admitted),
            Tree::Retyped { carried, .. } => open(carried),
            Tree::Building { built, .. } => built
                .parts()
                .any(|part| part.own.is_some_and(|own| open(&own))),
            Tree::Arm { arm, .. } => {
                (arm.arms.iter()).any(|guard| guard.admits.is_some_and(|by| open(&by)))
                    || arm.clause.union().is_some_and(|union| open(&union))
            }
            Tree::Leaf(Leaf::Bound {
                within: Some(Within::Call(call)),
                ..
            }) => call.solution.iter().any(|(_, point)| open(point)),
            _ => false,
        }
    }

    /// `tree` with `by` substituted, each view and retype over a substituted leaf built again as
    /// a fresh load builds it. A call: `tree` is a summary of its callee, each parameter's leaf
    /// read by its argument's tree through the leaf's chain, each `FOR ALL` variable's by its
    /// point, and every other leaf of the callee's body keyed on the call. A binding: each leaf on
    /// a binder it binds read by what it binds. `done` holds each subtree substituted already, by
    /// identity, so a shared subtree is substituted once.
    pub fn substituted(
        &mut self,
        tree: Tree<'o>,
        by: Substitution<'_, 'o>,
        site: Site,
        done: &mut BumpBackedMap<'_, Identity, Tree<'o>>,
    ) -> Read<'o, Tree<'o>> {
        let identity = tree.identity();
        // A closed tree holds no leaf to substitute.
        if let Identity::Closed(_) = identity {
            return Ok(tree);
        }
        if let Some(substituted) = done.get(&identity) {
            return Ok(*substituted);
        }
        // A tree a bound module binder holds is the module the binding binds it to: an open one, as
        // two binders of one unnamed tree hold two modules.
        if let Identity::Open(_) = identity
            && let Substitution::Binding(segment) = by
            && let Some(bound) = self.module_held(segment, identity)
        {
            done.insert(identity, bound);
            return Ok(bound);
        }
        let substituted = match tree {
            Tree::Digest(..) | Tree::Leaf(Leaf::Unnamed(_)) => tree,
            Tree::TypeValue { named, .. } => {
                type_tree(self.types, self.substituted_type(named, by))
            }
            Tree::Body { body, captures, .. } => Tree::body(
                self.shapes.shape_at(body),
                self.substituted_captures(captures, by, site, done)?,
            ),
            Tree::Knot { members, index, .. } => {
                let mut nodes = BumpVec::with_capacity_in(members.len(), self.scratch);
                for node in members {
                    let mut captures = BumpVec::with_capacity_in(node.captures.len(), self.scratch);
                    for (slot, capture) in node.captures {
                        captures.push((
                            *slot,
                            match capture {
                                NodeCapture::Fellow(fellow) => NodeCapture::Fellow(*fellow),
                                NodeCapture::Tree(tree) => {
                                    NodeCapture::Tree(self.substituted(*tree, by, site, done)?)
                                }
                            },
                        ));
                    }
                    let born = match node.born {
                        BornAt::Solution(solution) => BornAt::Solution(collect(
                            self.lay,
                            (solution.iter()).map(|solved| self.substituted_type(*solved, by)),
                        )),
                        unsolved => unsolved,
                    };
                    nodes.push(KnotNode {
                        born,
                        captures: collect(self.lay, captures.iter().copied()),
                        ..*node
                    });
                }
                let shapes = self.shapes;
                Tree::knot(
                    self.types,
                    &|segment| shapes.shape_at(segment).code_digest(),
                    collect(self.lay, nodes.iter().copied()),
                    index,
                )
            }
            Tree::View {
                application,
                admitted,
                context,
                source,
                ..
            } => {
                let source = self.substituted(*source, by, site, done)?;
                let application = self.substituted_type(application, by);
                let admitted = self.substituted_type(admitted, by);
                (self.view_held_at((application, admitted), context, source, site)?).0
            }
            Tree::Retyped {
                carried, source, ..
            } => {
                let source = self.substituted(*source, by, site, done)?;
                let carried = self.substituted_type(carried, by);
                self.retyped_tree(source, carried, site)?
            }
            // Each part substituted and its own type closed under `by`, then settled.
            Tree::Building { built, .. } => {
                let built = match *built {
                    Built::Record(fields) => {
                        let mut parts = BumpVec::with_capacity_in(fields.len(), self.scratch);
                        for (name, part) in fields {
                            parts.push((*name, self.substituted_part(*part, by, site, done)?));
                        }
                        Built::Record(collect(self.lay, parts.iter().copied()))
                    }
                    Built::Tagged { head, payload } => Built::Tagged {
                        head,
                        payload: self.substituted_part(payload, by, site, done)?,
                    },
                };
                self.built(built, site)?
            }
            // The scrutinee substituted and each type closed under `by`, then reduced.
            Tree::Arm { arm, .. } => {
                let scrutinee = self.substituted(arm.scrutinee, by, site, done)?;
                let guards = (arm.arms.iter()).map(|guard| ArmGuard {
                    admits: guard.admits.map(|admits| self.substituted_type(admits, by)),
                    ..*guard
                });
                let arms = collect(self.lay, guards);
                let clause = match arm.clause {
                    ArmClause::With => ArmClause::With,
                    ArmClause::Under(union) => ArmClause::Under(self.substituted_type(union, by)),
                    ArmClause::Family(union) => ArmClause::Family(self.substituted_type(union, by)),
                };
                let arm = ArmNode {
                    arms,
                    clause,
                    scrutinee,
                    ..*arm
                };
                self.arm_tree(arm, site)?
            }
            Tree::Leaf(Leaf::Bound {
                binder,
                chain,
                within,
                ..
            }) => self.substituted_leaf(binder, chain, within, by, site, done)?,
            Tree::Leaf(Leaf::Call {
                call: called,
                holder,
                chain,
                ..
            }) => self.substituted_call(called, holder, chain, by, site, done)?,
        };
        done.insert(identity, substituted);
        Ok(substituted)
    }

    /// [`substituted`](Self::substituted) for a building node's part: its tree, and its own type
    /// with `by` written in.
    fn substituted_part(
        &mut self,
        part: Part<'o>,
        by: Substitution<'_, 'o>,
        site: Site,
        done: &mut BumpBackedMap<'_, Identity, Tree<'o>>,
    ) -> Read<'o, Part<'o>> {
        Ok(Part {
            tree: self.substituted(part.tree, by, site, done)?,
            own: part.own.map(|own| self.substituted_type(own, by)),
        })
    }

    /// [`substituted`](Self::substituted) for a leaf on `binder` read through `chain`, in the run
    /// `within` names.
    fn substituted_leaf(
        &mut self,
        binder: Binder,
        chain: &'o [ValueSymbol],
        within: Option<&'o Within<'o>>,
        by: Substitution<'_, 'o>,
        site: Site,
        done: &mut BumpBackedMap<'_, Identity, Tree<'o>>,
    ) -> Read<'o, Tree<'o>> {
        let call = match by {
            Substitution::Call(call) => call,
            Substitution::Binding(segment) => {
                return self.rebound_leaf(binder, chain, within, segment, site, done);
            }
        };
        if binder.body == call.callee
            && let Some(slot) = binder.slot()
        {
            let callee = self.shapes.shape_at(call.callee);
            if let Some((_, argument)) = (call.arguments.iter()).find(|(each, _)| *each == slot) {
                // The frame binds the argument retyped to the parameter's declared type.
                let declared = match self
                    .callable_type(callee)
                    .map(|ty| ty.view(self.types).body)
                {
                    Some(TypeNode::KFunction { params, .. }) => params
                        .get(callee.slot_name(slot).symbol())
                        .and_then(|declared| self.at_solution(callee, declared, call.solution)),
                    _ => None,
                };
                let argument = match declared {
                    Some(declared) => self.retyped_tree(*argument, declared, site)?,
                    None => *argument,
                };
                if let Some(read) = self.read_chain(argument, chain, site)? {
                    return Ok(read);
                }
            }
        }
        let within = match within {
            Some(within) => Some(self.substituted_within(*within, by, site, done)?),
            // A module body's binder is keyed on its captures, which read nothing.
            None if self.shapes.shape_at(binder.body).kind() == ShapeKind::Module => None,
            None if inside(self.shapes, binder.body, call.callee) => Some(Within::Call(*call)),
            None => None,
        };
        let within = within.map(|within| resident(self.lay, within));
        Ok(Tree::bound(binder, chain, within))
    }

    /// [`substituted_leaf`](Self::substituted_leaf) under a binding: a leaf on a binder it binds,
    /// read in the run being typed, is what the binder is bound to, read through the leaf's chain.
    fn rebound_leaf(
        &mut self,
        binder: Binder,
        chain: &'o [ValueSymbol],
        within: Option<&'o Within<'o>>,
        segment: Segment,
        site: Site,
        done: &mut BumpBackedMap<'_, Identity, Tree<'o>>,
    ) -> Read<'o, Tree<'o>> {
        let Some(within) = within else {
            let unknown = binder.unknown();
            let bound = match self.bound(unknown) {
                Some(Bound::Module { tree, .. }) => Some(*tree),
                Some(Bound::Type(bound)) => Some(named_type(self.types, bound)),
                Some(Bound::Carried(_)) | None => None,
            };
            if let Some(bound) = bound
                && let Some(read) = self.read_chain(bound, chain, site)?
            {
                return Ok(read);
            }
            return Ok(Tree::bound(binder, chain, None));
        };
        let within =
            self.substituted_within(*within, Substitution::Binding(segment), site, done)?;
        Ok(Tree::bound(binder, chain, Some(resident(self.lay, within))))
    }

    /// `ty`, a type a tree holds, with `by` written in: the binding read from the record's
    /// segment, or a call's point for each `FOR ALL` name of its callee, which a type name the
    /// callee's body captures holds as its variable.
    fn substituted_type(&self, ty: Parametric, by: Substitution<'_, 'o>) -> Parametric {
        match self.substituted_declared(DeclaredType::Type(ty), by) {
            DeclaredType::Type(ty) => ty,
            DeclaredType::Scheme(_) => ty,
        }
    }

    /// [`substituted_type`](Self::substituted_type) for a declared type.
    fn substituted_declared(
        &self,
        ty: DeclaredType<Parametric>,
        by: Substitution<'_, 'o>,
    ) -> DeclaredType<Parametric> {
        if let Substitution::Call(call) = by {
            return self.at_call(ty, call);
        }
        match (self.binding).map(|binding| binding.rebind(self.types, self.scratch, ty)) {
            Some(Closed::Type(closed)) => closed.map(Parametric::from),
            Some(Closed::Partial(partial)) => partial,
            Some(Closed::Same) | None => ty,
        }
    }

    /// `ty` with each `FOR ALL` variable of `call`'s callee read as the point the call solves it
    /// to. A scheme is kept: no type a tree holds is one.
    fn at_call(
        &self,
        ty: DeclaredType<Parametric>,
        call: &Unfolded<'o>,
    ) -> DeclaredType<Parametric> {
        let DeclaredType::Type(typed) = ty else {
            return ty;
        };
        let callee = self.shapes.shape_at(call.callee);
        let solved = |level: usize, name: TypeSymbol| {
            (call.solution.iter())
                .find(|(slot, _)| {
                    callee.slot_name(*slot) == BinderSymbol::Type(name)
                        && (self.shapes).level(call.callee, Address::Slot(*slot))
                            == Some(LexicalLevel::of_node(level))
                })
                .map(|(_, point)| Interval::point(*point))
        };
        let read = judge::read_points(
            self.types,
            self.scratch,
            typed,
            Side::Above,
            &mut |variable| match variable {
                Variable::Lexical { level, name, .. } => solved(level, name),
                _ => None,
            },
        );
        DeclaredType::Type(read)
    }

    /// [`substituted`](Self::substituted) for the result of `called`, held whole by `holder`,
    /// read through `chain`: what a holder the binding binds holds, else the call over its
    /// substituted argument trees, its candidates judged over the types with `by` written in, as
    /// [`resolved_call`](Self::resolved_call) resolves it.
    fn substituted_call(
        &mut self,
        called: &'o Called<'o>,
        holder: Option<Binder>,
        chain: &'o [ValueSymbol],
        by: Substitution<'_, 'o>,
        site: Site,
        done: &mut BumpBackedMap<'_, Identity, Tree<'o>>,
    ) -> Read<'o, Tree<'o>> {
        if let (Substitution::Binding(_), Some(holder)) = (by, holder) {
            let unknown = holder.unknown();
            if let Some(Bound::Module { tree, .. }) = self.bound(unknown)
                && let Some(read) = self.read_chain(*tree, chain, site)?
            {
                return Ok(read);
            }
        }
        let mut arguments = BumpVec::with_capacity_in(called.arguments.len(), self.scratch);
        for tree in called.arguments {
            arguments.push(self.substituted(*tree, by, site, done)?);
        }
        let selection =
            (called.selection).mapped(self.lay, &mut |ty| self.substituted_declared(ty, by));
        // A binder of the callee a call unfolds is bound once per call, which the call keys.
        let holder = match by {
            Substitution::Call(call) => {
                holder.filter(|holder| !inside(self.shapes, holder.body, call.callee))
            }
            Substitution::Binding(_) => holder,
        };
        let called = resident(
            self.lay,
            Called {
                arguments: collect(self.lay, arguments.iter().copied()),
                selection,
                ..*called
            },
        );
        self.resolved_call(called, holder, chain, site)
    }

    /// The tree of the result of `called`, held whole by `holder`, read through `chain`: the
    /// candidate its selection over its types closed selects (`Selection::runs`) unfolded, as a
    /// fresh load unfolds the call it selects; else the leaf keyed on the call.
    pub fn resolved_call(
        &mut self,
        called: &'o Called<'o>,
        holder: Option<Binder>,
        chain: &'o [ValueSymbol],
        site: Site,
    ) -> Read<'o, Tree<'o>> {
        let leaf = Tree::called(called, holder, chain);
        let selection = called.selection;
        let runs = selection.rigid_runs(self.types, self.scratch);
        let Some(at) = runs.selected() else {
            return Ok(leaf);
        };
        let position = selection.candidates[usize::from(at.index())].position;
        let callee = called.callees[usize::from(position.0)];
        let Some(body) = callee.body.body() else {
            return Ok(leaf);
        };
        let mut arguments = BumpVec::with_capacity_in(called.arguments.len(), self.scratch);
        arguments.extend(
            callee
                .parameters
                .iter()
                .copied()
                .zip(called.arguments.iter().copied()),
        );
        let solution = (!callee.quantified).then_some(&[][..]);
        let shape = self.shapes.shape_at(body);
        let Some(unfolded) = self.unfold(shape, &arguments, solution, site)? else {
            return Ok(leaf);
        };
        let unfolded = self.held(unfolded, holder);
        Ok(self.read_chain(unfolded, chain, site)?.unwrap_or(leaf))
    }

    /// `tree`, a call's unfolded result held whole by `holder`, with `holder` as the holder of the
    /// call leaf it is, retyped or not, where it holds none: the callee's own call, whose result
    /// the run binds `holder` to. A holder takes no part in a tree's identity.
    pub fn held(&self, tree: Tree<'o>, holder: Option<Binder>) -> Tree<'o> {
        let Some(holder) = holder else {
            return tree;
        };
        let held = |leaf: Tree<'o>| match leaf {
            Tree::Leaf(Leaf::Call {
                call,
                holder: None,
                chain,
                identity,
            }) => Some(Tree::Leaf(Leaf::Call {
                call,
                holder: Some(holder),
                chain,
                identity,
            })),
            _ => None,
        };
        match tree {
            Tree::Retyped {
                carried,
                source,
                identity,
            } => match held(*source) {
                Some(source) => Tree::Retyped {
                    carried,
                    source: resident(self.lay, source),
                    identity,
                },
                None => tree,
            },
            _ => held(tree).unwrap_or(tree),
        }
    }

    /// `within`, which run of a leaf's body holds its binder, with `by` substituted in the trees
    /// that key it.
    fn substituted_within(
        &mut self,
        within: Within<'o>,
        by: Substitution<'_, 'o>,
        site: Site,
        done: &mut BumpBackedMap<'_, Identity, Tree<'o>>,
    ) -> Read<'o, Within<'o>> {
        Ok(match within {
            Within::Body(captures) => {
                Within::Body(self.substituted_captures(captures, by, site, done)?)
            }
            Within::Call(inner) => {
                let mut arguments = BumpVec::with_capacity_in(inner.arguments.len(), self.scratch);
                for (slot, tree) in inner.arguments {
                    arguments.push((*slot, self.substituted(*tree, by, site, done)?));
                }
                let solution = (inner.solution.iter())
                    .map(|(slot, point)| (*slot, self.substituted_type(*point, by)));
                Within::Call(Unfolded {
                    arguments: collect(self.lay, arguments.iter().copied()),
                    solution: collect(self.lay, solution),
                    ..inner
                })
            }
        })
    }

    fn substituted_captures(
        &mut self,
        captures: &'o [(u32, Tree<'o>)],
        by: Substitution<'_, 'o>,
        site: Site,
        done: &mut BumpBackedMap<'_, Identity, Tree<'o>>,
    ) -> Read<'o, &'o [(u32, Tree<'o>)]> {
        let mut substituted = BumpVec::with_capacity_in(captures.len(), self.scratch);
        for (slot, tree) in captures {
            substituted.push((*slot, self.substituted(*tree, by, site, done)?));
        }
        Ok(collect(self.lay, substituted.iter().copied()))
    }
}

/// A callable body's function type as the load fixed it, from `callable`, closed or written over
/// the run's variables: `None` where the load fixed none.
pub fn callable_type(callable: StaticCallable<'_>) -> Option<DeclaredType<Parametric>> {
    match callable {
        Static::Closed(callable) => Some(callable.ktype.map(Parametric::from)),
        Static::Rigid { value, .. } => Some(value.ktype),
        Static::Unknown => None,
    }
}

/// The tree of the module a view over `source` is built over: an opaque view's underlying, a
/// module a frame binds that is one by its underlying's digest, and any other module itself,
/// behind any header.
pub fn underlying_tree<'o>(lay: impl Lays<'o>, source: Tree<'o>) -> Tree<'o> {
    match source.bare() {
        Tree::View { underlying, .. } => *underlying,
        Tree::Digest(
            _,
            Some(Bare {
                sealing: Some(sealing),
                ..
            }),
        ) => Tree::Digest(
            sealing.underlying,
            Some(resident(
                lay,
                Bare {
                    signature: Some(sealing.underlying_signature),
                    sealing: None,
                },
            )),
        ),
        bare => bare,
    }
}

/// The tree of a type value naming `named`: its digest where it is closed, else the type value
/// written over names, which a binding closes to that digest.
pub fn type_tree<'o>(types: &Chain<'_, '_, '_, '_>, named: Parametric) -> Tree<'o> {
    match judge::static_of(types, named) {
        Some(closed) => named_type(types, closed),
        None => Tree::type_value(named),
    }
}

/// The tree of a type value naming `named` at its own kind, as the run births it.
pub fn named_type<'o>(types: &Chain<'_, '_, '_, '_>, named: KType) -> Tree<'o> {
    Tree::Digest(
        type_digest(named, KType::of_kind(named.kind_of(types))),
        None,
    )
}

/// Whether `body` is `callee` or a body nested in it, at any depth: a binder bound once per call
/// of `callee`. Walks up from `body`.
pub fn inside(shapes: &Shapes<'_>, mut body: Segment, callee: Segment) -> bool {
    loop {
        if body == callee {
            return true;
        }
        match shapes.parent(body) {
            Some((up, _)) => body = up,
            None => return false,
        }
    }
}

/// Whether `member`, a signature or an application, leaves a head parameter unpinned: a retype to
/// it re-stamps at what the run's fit solves.
pub(crate) fn leaves_unpinned(types: &Chain<'_, '_, '_, '_>, member: Parametric) -> bool {
    let (signature, pins) = match judge::node_unless_variable(types, member) {
        Some(TypeNode::Signature { .. }) => (judge::static_of(types, member), None),
        Some(TypeNode::SignatureApply { signature, pins }) => (Some(signature), Some(pins)),
        _ => return false,
    };
    let Some(schema) = signature.and_then(|each| crate::elaborate::schema_of(each, types)) else {
        return false;
    };
    (schema.parameters.iter()).any(|(name, _)| {
        let parameter = BinderSymbol::Type(*name);
        !pins.is_some_and(|pins| pins.iter().any(|(pin, _)| pin == parameter))
    })
}
