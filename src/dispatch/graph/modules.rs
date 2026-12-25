//! **Module content under a binding of the graph**: what [module substitution](super::classes) and
//! [tree application](super::trees) read when a question asked under a binding reads a path class's
//! variable — the class recipes a base's fold laid, the load's records, and the contents the binding
//! gives the names a recipe reads.
//!
//! A class's recipe is read off its root's content tree. Where the binding binds a binder a leaf of
//! that tree holds, the tree is substituted as a fresh load builds it under the binding
//! ([`Applying::substituted`]), and a view over it reads what it binds ([`Applying::view_of`]): a binder
//! binds the module its two names' contents give it, a call unfolds into its callee's laid summary,
//! and a member read through a body is a tree no binder names, which resolves nothing. A class the
//! binding renames another to is filed nowhere: an ask's answer is discrete, so the renamed class
//! never leaves the ask.

use std::cell::Cell;

use crate::elaborate::judge::{Derives, Marks};
use crate::knot::module::view::{Exposure, Operand};
use crate::memory::{BumpAllocator, BumpVec, Lays, bump_table, resident};
use crate::scope::{
    Address, Binder, BinderAt, BinderPart, Bound, Closed, Identity, Leaf, LoadFacts, NameAddress,
    OpenKind, PathEntry, Root, Segment, ShapeError, Site, Slot, StaticCallable, StaticType, Tree,
    Unknown, rebound, tree_types,
};
use crate::type_lattice::{DeclaredType, KType, Parametric, PathClass};
use crate::values::Chain;

use super::classes::{ClassFacts, ClassOf};
use super::trees::{Applying, Records, Substitution, TreeMemos};
use super::{Content, GraphFacts, Naming, Writes};

type Read<'o, T> = Result<T, ShapeError<'o>>;

/// What module substitution reads under a binding past the binding itself: the class recipes a
/// base's fold laid, the load's records, and the body whose records the question reading a class
/// belongs to.
#[derive(Clone, Copy)]
pub struct Modules<'m, 'g> {
    pub facts: &'m GraphFacts<'g>,
    pub load: &'m LoadFacts<'g>,
    pub segment: Segment,
}

impl<'m, 'g> Modules<'m, 'g> {
    /// The signature every run of the `MODULE` or `GROUP` body `body` ties, where the load typed it
    /// exactly, resolving in `types`.
    fn signature(&self, types: &Chain<'_, '_, '_, '_>, body: Segment) -> Option<KType> {
        let unit = self.load.shapes().birth_unit(body)?;
        let (facts, _) = self.load.unit(unit)?;
        let (_, typed) = facts.typed.get(body)?;
        let signature = typed.signature?.closed()?;
        self.load.minting(types, |each| each(signature.into()));
        Some(signature)
    }

    /// The laid content tree `tree`, each type it names resolving in `types`.
    fn minted<'x>(&self, types: &Chain<'_, '_, '_, '_>, tree: Tree<'x>) -> Tree<'x> {
        self.load.minting(types, |each| tree_types(&tree, each));
        tree
    }

    /// The module the passed tree `tree`, written at `site`, is with `writes` written in by tree
    /// application, where the binding closes it: the type it carries, beside its bare member's
    /// digest and, where the load knows them, its bare signature and sealing, as a frame records
    /// them beside its digest. With `part`, what the tree holds there. `None` where the tree stays
    /// open.
    pub(super) fn passed<'w, 'x>(
        &self,
        types: &'x Chain<'_, '_, '_, 'x>,
        scratch: BumpAllocator<'x>,
        writes: &Writes<'w, '_, 'g>,
        (tree, part): (Tree<'x>, Option<BinderPart<'x>>),
        site: Site,
    ) -> Option<Operand<'x>>
    where
        'g: 'x,
        'm: 'w,
    {
        let mut records = Laid::new(*self, writes.naming, types, scratch);
        let mut done = bump_table(scratch);
        let mut apply = records.under(writes);
        let applied =
            (apply.substituted(tree, Substitution::Binding(self.segment), site, &mut done))
                .ok()
                .filter(Tree::closed)?;
        let held = match part {
            Some(part) => apply.read_chain(applied, part.chain, site).ok()??,
            None => applied,
        };
        apply.operand_of(held, site).ok()
    }

    /// The content tree the load holds for the name `unknown`: a slot's, or a part's.
    fn tree_held(&self, unknown: Unknown) -> Option<Tree<'g>> {
        match unknown.at {
            Address::Slot(slot) => {
                (self.load).content(self.load.shapes().shape_at(unknown.segment), slot)
            }
            _ => self.facts.part(unknown).map(|part| part.tree()),
        }
    }

    /// The site a fresh load reads the content tree of the path root `root` from: an inline root's
    /// own, a part held in place's own, a binder's right-hand side or, for one born, its birth.
    fn root_site(&self, root: Root) -> Option<Site> {
        match root {
            Root::Inline { site, .. }
            | Root::Binder(Binder {
                at: BinderAt::Held(site),
                ..
            }) => Some(site),
            Root::Binder(Binder {
                body,
                at: BinderAt::Slot(slot),
            }) => {
                let shape = self.load.shapes().shape_at(body);
                match shape.rhs(slot) {
                    Some(rhs) => Some(shape.site(rhs)),
                    // A parameter's is its body's first statement's, as the walk reads it.
                    None => (shape.birth_site(slot))
                        .or_else(|| shape.body().first().map(|node| shape.site_of_node(node))),
                }
            }
        }
    }
}

/// Module substitution's facts under a binding of the graph: the laid recipes and records, and the
/// binding's contents, with the tree the binding substitutes for the recipe's content tree once
/// applied.
pub(super) struct Substituting<'f, 'w, 'n, 'g, 'x, 'tier, 'pair, 'reg> {
    pub writes: &'f Writes<'w, 'n, 'g>,
    pub modules: Modules<'w, 'g>,
    pub types: &'x Chain<'tier, 'pair, 'reg, 'x>,
    pub scratch: BumpAllocator<'x>,
    /// The content tree of the class being read, beside the site it is read from.
    pub recipe: Cell<Option<(Tree<'g>, Site)>>,
    /// The tree the binding substitutes for the recipe's, where it substitutes one.
    pub applied: Cell<Option<Tree<'x>>>,
}

impl<'f, 'w, 'n, 'g: 'x, 'x, 'tier: 'x, 'pair, 'reg>
    Substituting<'f, 'w, 'n, 'g, 'x, 'tier, 'pair, 'reg>
{
    /// The identity of each open tree a slot the binding binds holds, sorted, beside the type the
    /// first such slot's module carries.
    fn holding(&self) -> BumpVec<'x, (Identity, KType)> {
        let mut holding = BumpVec::new_in(self.scratch);
        for named in self.writes.named {
            if let NameAddress::Site(unknown) = named.address
                && let Some(tree) = self.modules.tree_held(unknown)
                && let identity @ Identity::Open(_) = tree.identity()
                && let Some(carried) = named.content.and_then(|held| held.carries(self.types))
            {
                holding.push((identity, carried));
            }
        }
        // Stable, so the first of one identity stays first.
        holding.sort_by_key(|(identity, _)| *identity);
        holding.dedup_by_key(|(identity, _)| *identity);
        holding
    }

    /// The laid records tree application reads.
    fn records(&self) -> Laid<'w, 'n, 'g, 'x, 'tier, 'pair, 'reg> {
        Laid::new(self.modules, self.writes.naming, self.types, self.scratch)
    }
}

impl Marks for Substituting<'_, '_, '_, '_, '_, '_, '_, '_> {
    fn open(&self, _: OpenKind, _: Option<DeclaredType<Parametric>>, _: DeclaredType<Parametric>) {}
}

impl Derives for Substituting<'_, '_, '_, '_, '_, '_, '_, '_> {
    type Unwalked = crate::scope::Unwalked;

    fn derive(&self, term: crate::scope::DerivedTerm<'_>) -> Result<Parametric, Self::Unwalked> {
        Ok((self.writes.naming).named(self.types, self.scratch, term))
    }
}

impl<'p, 'o: 'p, 'g: 'x, 'x: 'o, 'tier: 'x> ClassFacts<'p, 'o>
    for Substituting<'_, '_, '_, 'g, 'x, 'tier, '_, '_>
{
    fn class_paths(&self, class: PathClass, each: &mut dyn FnMut(BinderPart<'o>, PathEntry<'o>)) {
        for (root, entry) in self.modules.facts.class_paths(class) {
            (self.modules.load).minting(self.types, |ty| {
                (entry.through.iter()).for_each(|through| ty((*through).into()));
            });
            each(root, entry);
        }
    }

    fn class_of(&self, class: PathClass) -> Option<ClassOf<'o>> {
        let (entry, resolution) = self.modules.facts.class(class)?;
        self.modules.minted(self.types, resolution.tree);
        (self.modules.load).minting(self.types, |each| {
            (entry.through.iter()).for_each(|through| each((*through).into()));
        });
        if let Some(site) = self.modules.root_site(entry.root) {
            self.recipe.set(Some((resolution.tree, site)));
            self.applied.set(None);
        }
        Some(ClassOf { entry, resolution })
    }

    fn carried(&self, unknown: Unknown) -> Option<KType> {
        self.writes.given(self.types, unknown)
    }

    /// Two binders of one open tree hold one module in a run; two of one unnamed tree hold two.
    fn carried_holding(&self, identity: Identity) -> Option<KType> {
        let holding = self.writes.kept.holding(|| self.holding());
        let at = holding.binary_search_by_key(&identity, |(held, _)| *held);
        at.ok().map(|at| holding[at].1)
    }

    fn rebind(&self, _: Segment, ty: DeclaredType<Parametric>) -> Closed {
        rebound(self.types, self.scratch, ty, self.writes)
    }

    fn written_pins(&self, class: PathClass, of: &ClassOf<'o>, each: &mut dyn FnMut(Parametric)) {
        let of = (class, &of.entry, of.resolution.tree);
        (self.modules.load).each_written_pin(self.types, self.scratch, of, each);
    }

    fn declared(&self, body: Segment, slot: Slot) -> StaticType<'o> {
        let shape = self.modules.load.shapes().shape_at(body);
        self.modules.load.declared_type(self.types, shape, slot)
    }

    fn signature(&self, body: Segment) -> Option<KType> {
        self.modules.signature(self.types, body)
    }

    /// The recipe's content tree with the binding substituted, where it differs. A binding a fresh
    /// load would refuse there substitutes nothing, and the class is read as the load reads it.
    fn substituted(&self, identity: Identity) -> Option<Tree<'o>> {
        let (tree, site) = self.recipe.get()?;
        if tree.identity() != identity {
            return None;
        }
        if let Some(applied) = self.applied.get() {
            return Some(applied);
        }
        let mut records = self.records();
        let mut done = bump_table(self.scratch);
        let applied = (records.under(self.writes))
            .substituted(
                tree,
                Substitution::Binding(self.modules.segment),
                site,
                &mut done,
            )
            .ok()
            .filter(|applied| applied.identity() != identity)?;
        self.applied.set(Some(applied));
        Some(applied)
    }

    fn viewed(&self, identity: Identity) -> Option<Option<Exposure<'o, 'p>>> {
        let applied = self
            .applied
            .get()
            .filter(|tree| tree.identity() == identity)?;
        let (_, site) = self.recipe.get()?;
        let mut records = self.records();
        records.under(self.writes).view_of(applied, site).ok()
    }

    fn file_class(&self, _: PathClass, _: ClassOf<'o>) {}
}

/// What an instance binds, as tree application writes it in: the binding's contents, beside the
/// load's records, which say what tree each binder it binds holds.
#[derive(Clone, Copy)]
pub struct Under<'f, 'w, 'n, 'g> {
    writes: &'f Writes<'w, 'n, 'g>,
    modules: Modules<'w, 'g>,
}

impl<'g> Under<'_, '_, '_, 'g> {
    /// The module the binding binds a binder of `segment`, or of a block around it out to the
    /// first other shape, whose content tree the load holds as one of `identity`: holders of one
    /// tree are one module, as the walk reads them.
    pub(super) fn held<'o>(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        lay: impl Lays<'o>,
        segment: Segment,
        identity: Identity,
    ) -> Option<Tree<'o>>
    where
        'g: 'o,
    {
        let shapes = self.modules.load.shapes();
        let mut body = segment;
        loop {
            let shape = shapes.shape_at(body);
            let held = (self.writes.named.iter()).find_map(|named| {
                let NameAddress::Site(unknown) = named.address else {
                    return None;
                };
                let holds = unknown.segment == body
                    && matches!(named.content, Some(Content::Module { .. }))
                    && self.modules.tree_held(unknown).map(|tree| tree.identity())
                        == Some(identity);
                holds.then_some(unknown)
            });
            if let Some(unknown) = held {
                return match self.bound(types, lay, unknown)? {
                    Bound::Module { tree, .. } => Some(*tree),
                    Bound::Type(_) | Bound::Carried(_) => None,
                };
            }
            if shape.kind() != crate::scope::ShapeKind::Block {
                return None;
            }
            body = shapes.parent(body)?.0;
        }
    }

    /// A type name's closed type, or a module binder's module: its carried name's type beside the
    /// closed tree the load computed for its content name's digest (else the digest with its bare
    /// signature and sealing), retyped where it carries a type other than its bare signature, as a
    /// frame binds a module seen through a header.
    pub(super) fn bound<'o>(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        lay: impl Lays<'o>,
        unknown: Unknown,
    ) -> Option<Bound<'o>>
    where
        'g: 'o,
    {
        let address = NameAddress::Site(unknown);
        let (mut carried, mut module) = (None, None);
        for named in self.writes.named {
            if named.address != address {
                continue;
            }
            match named.content? {
                Content::Type(DeclaredType::Type(ty)) => {
                    return types.concrete(ty).map(Bound::Type);
                }
                Content::Carried(held) => carried = Some(held),
                Content::Module { digest, bare } => module = Some((digest, bare)),
                Content::Type(DeclaredType::Scheme(_)) => return None,
            }
        }
        // A value that is no module carries a type and holds no content.
        let ((digest, bare), carried) = match (module, carried?) {
            (Some(module), carried) => (module, carried),
            (None, carried) => return Some(Bound::Carried(carried)),
        };
        let headed = bare.signature != Some(carried);
        // The closed tree the load computed for the module, as a layer stages it, else its digest.
        let load = self.modules.load;
        let mut tree: &'o Tree<'o> = match load.tree_of(digest) {
            Some(tree) => {
                load.minting(types, |each| tree_types(tree, each));
                tree
            }
            None => resident(lay, Tree::Digest(digest, Some(resident(lay, bare)))),
        };
        if headed {
            tree = resident(lay, Tree::retyped_closed(carried, tree));
        }
        Some(Bound::Module { carried, tree })
    }

    /// `ty` with the binding written in.
    pub(super) fn rebind(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        ty: DeclaredType<Parametric>,
    ) -> Closed {
        rebound(types, scratch, ty, self.writes)
    }
}

/// The load's laid records as tree application reads them. What an application works out lasts as
/// long as this does.
pub(super) struct Laid<'w, 'n, 'g, 'x, 'tier, 'pair, 'reg> {
    modules: Modules<'w, 'g>,
    naming: Naming<'n>,
    types: &'x Chain<'tier, 'pair, 'reg, 'x>,
    scratch: BumpAllocator<'x>,
    memos: TreeMemos<'x, 'x, ()>,
}

impl<'w, 'n, 'g: 'x, 'x, 'tier: 'x, 'pair, 'reg> Laid<'w, 'n, 'g, 'x, 'tier, 'pair, 'reg> {
    fn new(
        modules: Modules<'w, 'g>,
        naming: Naming<'n>,
        types: &'x Chain<'tier, 'pair, 'reg, 'x>,
        scratch: BumpAllocator<'x>,
    ) -> Self {
        Laid {
            modules,
            naming,
            types,
            scratch,
            memos: TreeMemos::new(scratch),
        }
    }

    /// The evaluator over these records, under what `writes` binds.
    #[allow(clippy::type_complexity)]
    fn under<'f>(
        &'f mut self,
        writes: &'f Writes<'w, 'n, 'g>,
    ) -> Applying<'f, 'w, 'n, 'x, 'x, 'g, 'tier, 'pair, 'reg, BumpAllocator<'x>, Self> {
        let modules = self.modules;
        let load = modules.load;
        Applying {
            types: self.types,
            scratch: self.scratch,
            lay: self.scratch,
            shapes: load.shapes(),
            records: self,
            binding: Some(Under { writes, modules }),
        }
    }
}

impl Marks for Laid<'_, '_, '_, '_, '_, '_, '_> {
    fn open(&self, _: OpenKind, _: Option<DeclaredType<Parametric>>, _: DeclaredType<Parametric>) {}
}

impl Derives for Laid<'_, '_, '_, '_, '_, '_, '_> {
    type Unwalked = crate::scope::Unwalked;

    fn derive(&self, term: crate::scope::DerivedTerm<'_>) -> Result<Parametric, Self::Unwalked> {
        Ok(self.naming.named(self.types, self.scratch, term))
    }
}

impl<'g: 'x, 'x, 'tier: 'x> Records<'x, 'x> for Laid<'_, '_, 'g, 'x, 'tier, '_, '_> {
    /// A member read through a body is its laid content where nothing need be written in: the
    /// content is closed, or the body captures nothing. Else it is a tree no binder names: its
    /// laid content is written over the body's own captures, which the tree read through does not
    /// write in.
    fn member(
        &mut self,
        body: Segment,
        captures: &'x [(u32, Tree<'x>)],
        slot: Slot,
        site: Site,
    ) -> Read<'x, Tree<'x>> {
        let load = self.modules.load;
        Ok(match load.content(load.shapes().shape_at(body), slot) {
            Some(laid) if captures.is_empty() || laid.closed() => {
                self.modules.minted(self.types, laid)
            }
            _ => Tree::Leaf(Leaf::Unnamed(site)),
        })
    }

    fn callable(&self, body: Segment) -> StaticCallable<'x> {
        let load = self.modules.load;
        load.callable_type(self.types, load.shapes().shape_at(body))
    }

    fn signature(&self, body: Segment) -> Option<KType> {
        self.modules.signature(self.types, body)
    }

    /// The callee's laid summary: none for a callee in a recursive component.
    fn summary(&mut self, callee: Segment) -> Read<'x, Option<Tree<'x>>> {
        let summary =
            (self.modules.load.closing(callee)).and_then(|(closing, _)| closing.summary.last());
        Ok(summary.map(|summary| self.modules.minted(self.types, summary)))
    }

    /// The binder birthing the `MODULE` body `body`, where the load settled it as given at its
    /// statement and it lies on the reading chain, as the walk reads it.
    fn born(&self, body: Segment) -> Option<crate::scope::Binder> {
        let (load, shapes) = (self.modules.load, self.modules.load.shapes());
        let (parent, statement) = shapes.parent(body)?;
        if !shapes.encloses(parent, self.modules.segment) {
            return None;
        }
        let shape = shapes.shape_at(parent);
        let slot = shape.birthing(statement as usize, body)?;
        let given = load.giver(shape, crate::scope::Address::Slot(slot))?;
        matches!(given, crate::scope::Giver::Statement(_)).then_some(crate::scope::Binder {
            body: parent,
            at: crate::scope::BinderAt::Slot(slot),
        })
    }

    /// A binding's application reads laid records alone, so an entry stands for nothing to gather.
    type Filed = ();

    fn memos(&self) -> &TreeMemos<'x, 'x, ()> {
        &self.memos
    }

    fn open_entry(&mut self) {}

    fn close_entry(&mut self) {}

    fn stands(&mut self, (): ()) -> bool {
        true
    }
}

/// The suite's oracle for a tree under a binding: the load's tree, read in the body this
/// substitution reads, with the binding `writes` gives written in by tree application, as a fresh
/// load with the binding declared reads it. No run reads a tree so; a frame reads the load's.
#[cfg(test)]
impl<'w, 'g> Modules<'w, 'g> {
    /// The content tree of the binder at `slot`, read from the site the walk records it at.
    pub(super) fn content_under<'x, 'tier: 'x>(
        self,
        writes: &Writes<'w, '_, 'g>,
        types: &'x Chain<'tier, '_, '_, 'x>,
        scratch: BumpAllocator<'x>,
        slot: Slot,
    ) -> Option<Tree<'x>>
    where
        'g: 'x,
    {
        let tree = (self.load).content(self.load.shapes().shape_at(self.segment), slot)?;
        let site = self.root_site(Root::Binder(Binder {
            body: self.segment,
            at: BinderAt::Slot(slot),
        }))?;
        self.applied(writes, types, scratch, tree, site)
    }

    /// The tree of the view the `:|` at `site` builds.
    pub(super) fn view_tree_under<'x, 'tier: 'x>(
        self,
        writes: &Writes<'w, '_, 'g>,
        types: &'x Chain<'tier, '_, '_, 'x>,
        scratch: BumpAllocator<'x>,
        site: Site,
    ) -> Option<Tree<'x>>
    where
        'g: 'x,
    {
        let shape = self.load.shapes().shape_at(self.segment);
        let tree = *self.load.view_tree(shape, site)?;
        self.applied(writes, types, scratch, tree, site)
    }

    /// `tree`, read from `site`, with the binding substituted.
    fn applied<'x, 'tier: 'x>(
        self,
        writes: &Writes<'w, '_, 'g>,
        types: &'x Chain<'tier, '_, '_, 'x>,
        scratch: BumpAllocator<'x>,
        tree: Tree<'x>,
        site: Site,
    ) -> Option<Tree<'x>>
    where
        'g: 'x,
    {
        let mut records = Laid::new(self, writes.naming, types, scratch);
        let mut done = bump_table(scratch);
        (records.under(writes))
            .substituted(tree, Substitution::Binding(self.segment), site, &mut done)
            .ok()
    }
}
