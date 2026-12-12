//! `RecursiveGroupWindow` — the declarator-local pre-seal record a group of co-declared nominal
//! types elaborates against — and [`seal_group`], the pure identity computation it reaches.
//!
//! A window is a held record, not tier state: it holds the group's announced member names, each
//! member's owner and schema slot, and the declaring binders. Several can
//! be open at once, which a tier-hosted stack could not express. Nothing on a window is
//! digestible; nothing on it survives the seal. Building a group's relative schemas from the AST is
//! the elaborator's; the lattice only opens and seals the window.
//!
//! **A window lives in the frame of the node that declares the group.** That node opens the window
//! and closes it, so the window's member and binder lists, its members' relative schemas and what
//! the seal minted are all bumped into that frame's region, the `'w` a window is built over — never
//! the run region and never the heap. The seal writes the sealed member nodes and their component
//! into the chain's own tier; its own working buffers stage in the scratch it is handed.
//!
//! Inside the window a reference to a co-declared member is a
//! [`TypeNode::Sibling`](super::node::TypeNode::Sibling) handle: a bare relative index, ordinary
//! interned content, meaningful only against the window that minted it. The seal rewrites a
//! cross-component one to the referent's member handle; one into the member's own component stays
//! relative in the sealed component, and a read of the schema rewrites it.
//!
//! # Member identity is the computed component
//!
//! At the last fill the window seals. Identity is **not** the declared group: it is each member's
//! strongly-connected component under the sibling-reference relation, presented canonically in
//! name-symbol order (with the owning binder as a tiebreak the digest never sees). [`seal_group`]
//! extracts the reference edges, runs Tarjan, and digests the condensation in topological order —
//! every component after the components it references, so a cross-component reference folds the
//! referent's already-finished handle as ordinary external content while an intra-component one
//! stays relative.
//!
//! The consequences are the point:
//!
//! - A standalone declaration is a singleton component, and its presentation is byte-identical to
//!   the whole-declaration recipe — so no existing single-type digest moves.
//! - Adding an unreferenced member to a group perturbs nobody else's identity.
//! - A non-recursive member declared inside a group unifies with its standalone twin.
//!
//! # A component is tied once, its schemas absolute
//!
//! A member's schema names types over the member — its own cyclic edges, its siblings' — while the
//! member must reach its schema. The seal hands each component to
//! [`Component::tie`](super::component::Component::tie) as its digest
//! read it: every member's name, kind and schema, with each reference into the component still a
//! relative `Sibling`. The members are interned against it, each schema is rewritten absolute
//! against them, and the component is repointed at the absolute table, which
//! [`TypeChain::member_schema`](super::chain::TypeChain::member_schema) reads.
//!
//! # Unions across the rewrite
//!
//! A relative schema builds its unions through the ordinary canonicalizing door while it still
//! holds `Sibling` handles. That is exact: the order relates a `Sibling` as an atom with the same
//! profile as the sealed member it stands for, and distinct indices name distinct members, so a
//! union canonical in relative form is canonical absolute. The rewrite re-interns each union
//! through the same door, and the rename `Sibling(i) ↦ member_i` preserves every subsumption
//! verdict, so the union is the one the relative schema held. A signature over siblings — one a
//! member names and that names a member back — is entered the same way, through
//! [`TypeChain::signature_mapped`](super::chain::TypeChain::signature_mapped), and re-interned
//! through its own canonicalizing door, which re-sorts its keyworded channel by the renamed
//! handles. [`SealedGroup::absolute`] reads such a relative type through the same rewrite.
//!
//! See [README.md](README.md) § Recursive groups: identity is the SCC, not the declaration.

use std::cell::{Cell, RefCell};

use crate::symbols::{Symbol, TypeSymbol};
use bumpstorage::{BumpAllocator, BumpVec, strongly_connected_components};

use super::chain::TypeChain;
use super::digest::{ComponentMember, component_digest};
use super::handle::{KType, Naming, Parametric, TypeHandle};
use super::kind::KKind;
use super::node::NodeSchema;
use super::stored::Linked;
use super::substitute::{collect_siblings, rewrite_siblings};
use super::tiers::Habitat;

/// A member's schema while its window is open: the same shape as [`NodeSchema`], but its handles
/// may name a [`TypeNode::Sibling`](super::node::TypeNode::Sibling) — a relative reference resolved
/// only against this window. Its slices live in the window's own region, `'w`.
#[derive(Clone, Copy)]
pub enum RelativeSchema<'w> {
    /// Fresh nominal over a transparent representation.
    NewType(KType),
    /// Higher-kinded constructor: the representation a construction wraps, over the parameters'
    /// quantifiers, and the parameter names symbol-sorted, as a sealed member stores them. Built
    /// through [`RelativeSchema::constructor`].
    TypeConstructor {
        representation: Option<Parametric>,
        param_names: &'w [TypeSymbol],
    },
}

impl<'w> RelativeSchema<'w> {
    /// A constructor's relative schema in `host` — the window's region: the parameter names
    /// symbol-sorted with one entry per name, sorted in `scratch` and then copied in, and the
    /// representation as given, over quantifiers indexing the sorted names.
    pub fn constructor(
        host: BumpAllocator<'w>,
        scratch: BumpAllocator<'_>,
        representation: Option<Parametric>,
        param_names: &[TypeSymbol],
    ) -> Self {
        let mut names = BumpVec::with_capacity_in(param_names.len(), scratch);
        names.extend_from_slice(param_names);
        names.sort_unstable();
        names.dedup();
        RelativeSchema::TypeConstructor {
            representation,
            param_names: host.alloc_slice_copy(&names),
        }
    }

    /// The nominal family this schema declares.
    pub fn kind(&self) -> KKind {
        match self {
            RelativeSchema::NewType(_) => KKind::NewType,
            RelativeSchema::TypeConstructor { .. } => KKind::TypeConstructor,
        }
    }

    /// Rewrite every sibling handle through `resolve`, yielding the same shape. Each
    /// representation is entered once, and rewritten by reference.
    fn map_handles<'x, 'run>(
        self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'x>,
        resolve: &impl Fn(usize) -> Linked<'run>,
    ) -> RelativeSchema<'x>
    where
        'w: 'x,
    {
        // A sibling is concrete, as the member it resolves to is, so a rewrite keeps each
        // representation what it was.
        let rewrite = |kt: Linked<'run>| rewrite_siblings(types, scratch, kt, resolve);
        match self {
            RelativeSchema::NewType(repr) => {
                RelativeSchema::NewType(KType::read(rewrite(types.enter(repr.raw()))))
            }
            RelativeSchema::TypeConstructor {
                representation,
                param_names,
            } => RelativeSchema::TypeConstructor {
                representation: representation
                    .map(|kt| Parametric::read(rewrite(types.enter(kt.raw())))),
                param_names,
            },
        }
    }

    /// The same schema as a [`NodeSchema`]: the shape a component digests and stores.
    fn into_node_schema(self) -> NodeSchema<'w> {
        match self {
            RelativeSchema::NewType(repr) => NodeSchema::NewType(repr),
            RelativeSchema::TypeConstructor {
                representation,
                param_names,
            } => NodeSchema::TypeConstructor {
                representation,
                param_names,
            },
        }
    }

    /// The sibling indices this schema references, at any depth, in walk order.
    fn sibling_references<'ty>(
        self,
        types: &TypeChain<'ty, impl Habitat<'ty>>,
        scratch: BumpAllocator<'_>,
        out: &mut BumpVec<'_, usize>,
    ) {
        match self {
            RelativeSchema::NewType(repr) => {
                collect_siblings(types, scratch, types.enter(repr.raw()), out)
            }
            RelativeSchema::TypeConstructor { representation, .. } => {
                if let Some(representation) = representation {
                    collect_siblings(types, scratch, types.enter(representation.raw()), out);
                }
            }
        }
    }
}

/// One announced member of an open window. `kind` is known when the member is announced; the
/// schema arrives at the member's own finalize, hence the [`Cell`].
pub(super) struct PendingMember<'w> {
    /// The declared name — the bare tag for a variant. Unique among the members one binder owns,
    /// which with `owner` is what makes the canonical component presentation deterministic.
    pub name: TypeSymbol,
    /// The binder that owns this member: a `UNION`'s name, whose variants are reachable only
    /// through it. `None` for a member that is a standalone type in its own right.
    pub owner: Option<TypeSymbol>,
    /// The nominal family this member declares.
    pub kind: KKind,
    fill: Cell<Option<RelativeSchema<'w>>>,
}

impl PendingMember<'_> {
    fn new(name: TypeSymbol, owner: Option<TypeSymbol>, kind: KKind) -> Self {
        Self {
            name,
            owner,
            kind,
            fill: Cell::new(None),
        }
    }

    /// Whether the member's finalize has run.
    fn is_filled(&self) -> bool {
        self.fill.get().is_some()
    }
}

/// The declarator-local record a group of co-declared nominal types elaborates against, from
/// announcement to seal, hosted in the declaring frame's region `'w`. It carries
/// [`KKind::TypeConstructor`] schemas and grows by threaded discovery ([`Self::sibling`]).
pub struct RecursiveGroupWindow<'w> {
    /// The declaring frame's region: every list below, and what the seal hands back, lives here.
    host: BumpAllocator<'w>,
    members: RefCell<BumpVec<'w, PendingMember<'w>>>,
    /// Each declaring binder and the indices of the members it owns — a `UNION`'s name over its
    /// variants. The binder is not itself a member: it denotes the union of the members it owns.
    /// Fixed at construction: only the member list grows, by threaded discovery.
    binders: &'w [(TypeSymbol, &'w [usize])],
    /// What the seal minted. Empty while the window is open; set exactly once.
    sealed: Cell<Option<SealedGroup<'w>>>,
}

/// What a window's seal produced: one absolute handle per member in announcement order, plus one
/// union handle per binder over exactly the members that binder owns. Every question about a
/// sealed group is answered here; the window itself only answers about an open one. `Copy`: both
/// lists live in the window's region.
#[derive(Clone, Copy)]
pub struct SealedGroup<'w> {
    members: &'w [SealedMember],
    binder_types: &'w [(TypeSymbol, KType)],
}

/// One member's absolute handle with the name and owner it was announced under.
#[derive(Clone, Copy)]
struct SealedMember {
    name: TypeSymbol,
    owner: Option<TypeSymbol>,
    kt: KType,
}

impl<'w> SealedGroup<'w> {
    /// The absolute handle of the member at announcement index `index`.
    pub fn member(&self, index: usize) -> Option<KType> {
        self.members.get(index).map(|m| m.kt)
    }

    /// The union handle binder `name` denotes, if this seal declared one.
    pub fn binder_type(&self, name: TypeSymbol) -> Option<KType> {
        self.binder_types
            .iter()
            .find(|(binder, _)| *binder == name)
            .map(|(_, kt)| *kt)
    }

    /// `relative`, elaborated against this group's open window, with each sibling read as the
    /// member it names: the type a declaration of the same content reads once the group is
    /// sealed. How a signature or alias the group's members name takes its absolute type.
    pub fn absolute<'ty>(
        &self,
        types: &TypeChain<'ty, impl Habitat<'ty>>,
        scratch: BumpAllocator<'_>,
        relative: KType,
    ) -> KType {
        let resolve = |index: usize| types.enter(self.members[index].kt.raw());
        KType::read(rewrite_siblings(
            types,
            scratch,
            types.enter(relative.raw()),
            &resolve,
        ))
    }

    /// Every `(name, handle)` this seal installs: the standalone members, then the binders.
    /// Variants are absent — a variant is reached through its binder's union node, never by name.
    pub fn installable(self) -> impl Iterator<Item = (TypeSymbol, KType)> + 'w {
        self.members
            .iter()
            .filter(|m| m.owner.is_none())
            .map(|m| (m.name, m.kt))
            .chain(self.binder_types.iter().copied())
    }
}

impl<'w> RecursiveGroupWindow<'w> {
    /// A window in `host` over one component's members: `members` in announcement order, each with
    /// the binder that owns it — a `UNION`'s variants — or `None` for a standalone declaration,
    /// and `binders` pairing each declaring binder with the indices of the members it owns. The
    /// general constructor a component of co-declared type binders opens, and the one the two
    /// special cases below are spelled through.
    pub fn for_component(
        host: BumpAllocator<'w>,
        members: &[(TypeSymbol, Option<TypeSymbol>, KKind)],
        binders: &[(TypeSymbol, &[usize])],
    ) -> Self {
        let mut pending = BumpVec::with_capacity_in(members.len(), host);
        pending.extend(
            members
                .iter()
                .map(|(name, owner, kind)| PendingMember::new(*name, *owner, *kind)),
        );
        let mut owned = BumpVec::with_capacity_in(binders.len(), host);
        owned.extend(
            binders
                .iter()
                .map(|(binder, indices)| (*binder, &*host.alloc_slice_copy(indices))),
        );
        Self {
            host,
            members: RefCell::new(pending),
            binders: owned.leak(),
            sealed: Cell::new(None),
        }
    }

    /// A window in `host` over `members` in announcement order, every one of them a standalone type
    /// owned by no binder — a `NEWTYPE`'s singleton, a type constructor's mint.
    pub fn new(host: BumpAllocator<'w>, members: &[(TypeSymbol, KKind)]) -> Self {
        let mut standalone = BumpVec::with_capacity_in(members.len(), host);
        standalone.extend(members.iter().map(|(name, kind)| (*name, None, *kind)));
        Self::for_component(host, &standalone, &[])
    }

    /// A standalone `UNION`'s window in `host`: `binder` owns every one of `tags`, so no tag is
    /// bare-name-resolvable and the binder itself denotes their union. The one-binder special case
    /// of the same machinery a module-announced group runs.
    pub fn for_binder(host: BumpAllocator<'w>, binder: TypeSymbol, tags: &[TypeSymbol]) -> Self {
        let mut members = BumpVec::with_capacity_in(tags.len(), host);
        members.extend(tags.iter().map(|tag| (*tag, Some(binder), KKind::NewType)));
        let owned: &[usize] = host.alloc_slice_fill_iter(0..tags.len());
        Self::for_component(host, &members, &[(binder, owned)])
    }

    /// Index of the standalone member named `name`. Owned members — a `UNION`'s variants — never
    /// answer here: they are reached through their binder or by member projection off it.
    pub fn member_index(&self, name: TypeSymbol) -> Option<usize> {
        self.members
            .borrow()
            .iter()
            .position(|m| m.owner.is_none() && m.name == name)
    }

    /// Index of the member `binder` owns under the bare tag `tag` — the qualified-sigil lookup,
    /// scoped by the binder's own member list so the same tag under two binders never collides.
    ///
    /// `tag` probes by bare symbol bits: a variant tag arriving from a record-literal field name
    /// carries no class, and the member list it is matched against is keyed by the `TypeSymbol` the
    /// declaration minted. Symbol equality is text equality, so a hit witnesses the class rather
    /// than asserting it.
    pub fn variant_index(&self, binder: TypeSymbol, tag: Symbol) -> Option<usize> {
        let owned = self.binder_members(binder)?;
        let members = self.members.borrow();
        owned
            .iter()
            .copied()
            .find(|index| members[*index].name.symbol() == tag)
    }

    /// Whether `name` is a declaring binder of this window.
    pub fn binds(&self, name: TypeSymbol) -> bool {
        self.binders.iter().any(|(binder, _)| *binder == name)
    }

    /// The member indices `binder` owns, in announcement order.
    fn binder_members(&self, binder: TypeSymbol) -> Option<&'w [usize]> {
        self.binders
            .iter()
            .find(|(name, _)| *name == binder)
            .map(|(_, owned)| *owned)
    }

    /// What the seal minted, or `None` while the window is still open. Once sealed, a member name
    /// resolves to its bound absolute handle, not the relative `Sibling` back-edge.
    pub fn sealed(&self) -> Option<SealedGroup<'w>> {
        self.sealed.get()
    }

    /// The names a reference may reach bare: the standalone members and the declaring binders.
    /// An owned member — a `UNION`'s variant — is absent, because it is reached only through its
    /// binder or by member projection off it.
    pub fn bare_reachable_names<'s>(&self, scratch: BumpAllocator<'s>) -> BumpVec<'s, TypeSymbol> {
        let members = self.members.borrow();
        let mut names = BumpVec::with_capacity_in(members.len() + self.binders.len(), scratch);
        names.extend(
            members
                .iter()
                .filter(|m| m.owner.is_none())
                .map(|m| m.name)
                .chain(self.binders.iter().map(|(name, _)| *name)),
        );
        names
    }

    /// Every still-unfilled member as `(name, owner)` — the owner is who carries the member's
    /// declaration placeholder, since a variant stamps none of its own. Empty once the window can
    /// seal; a name here after the declarator finished is a reference to a type the group never
    /// declared.
    pub fn unfilled_members<'s>(
        &self,
        scratch: BumpAllocator<'s>,
    ) -> BumpVec<'s, (TypeSymbol, Option<TypeSymbol>)> {
        let members = self.members.borrow();
        let mut unfilled = BumpVec::with_capacity_in(members.len(), scratch);
        unfilled.extend(
            members
                .iter()
                .filter(|m| !m.is_filled())
                .map(|m| (m.name, m.owner)),
        );
        unfilled
    }

    /// Whether the member at `index` has had its finalize run — the by-index half of
    /// [`Self::unfilled_members`], for a consumer holding a relative handle rather than a name.
    pub fn member_is_filled(&self, index: usize) -> bool {
        self.members
            .borrow()
            .get(index)
            .is_some_and(|m| m.is_filled())
    }

    /// The relative handle naming standalone member `name`. Announces the member first if the
    /// window has not seen the name — the forward-reference case inside a declarator whose own
    /// member list is discovered as its schema is walked. `kind` is the family to announce it
    /// with, ignored when the name is already announced.
    pub fn sibling<'ty>(
        &self,
        name: TypeSymbol,
        kind: KKind,
        types: &TypeChain<'ty, impl Habitat<'ty>>,
    ) -> KType {
        let index = match self.member_index(name) {
            Some(index) => index,
            None => {
                let mut members = self.members.borrow_mut();
                let index = members.len();
                members.push(PendingMember::new(name, None, kind));
                index
            }
        };
        types.sibling(index)
    }

    /// The relative type binder `name` denotes: the union of the members it owns, each as its
    /// relative sibling handle. A `UNION`'s variant payload naming the union itself resolves
    /// through here.
    pub fn binder_union<'ty>(
        &self,
        types: &TypeChain<'ty, impl Habitat<'ty>>,
        scratch: BumpAllocator<'_>,
        name: TypeSymbol,
    ) -> Option<KType> {
        let owned = self.binder_members(name)?;
        let mut siblings = BumpVec::with_capacity_in(owned.len(), scratch);
        siblings.extend(owned.iter().map(|index| types.sibling(*index)));
        Some(types.union_of(scratch, &siblings))
    }

    /// Fill member `index`'s schema and, if that was the last unfilled member, seal the window.
    /// Returns what the seal minted on the fill that seals (and on any later call once sealed),
    /// `None` while members remain open.
    ///
    /// The single sealing seam: [`PendingMember`]'s fill slot is private, so no site can install a
    /// schema without reaching the identity computation below.
    pub fn fill_member<'ty>(
        &self,
        index: usize,
        schema: RelativeSchema<'w>,
        types: &TypeChain<'ty, impl Habitat<'ty>>,
        scratch: BumpAllocator<'_>,
    ) -> Option<SealedGroup<'w>> {
        let members = self.members.borrow();
        members[index].fill.set(Some(schema));
        if let Some(sealed) = self.sealed.get() {
            return Some(sealed);
        }
        if !members.iter().all(PendingMember::is_filled) {
            return None;
        }
        // The fills stay in place — the window still answers `unfilled_members` after the seal —
        // so the seal reads a copy of each.
        let mut inputs = BumpVec::with_capacity_in(members.len(), scratch);
        inputs.extend(members.iter().map(|m| {
            SealMemberInput {
                name: m.name,
                owner: m.owner,
                kind: m.kind,
                schema: m
                    .fill
                    .get()
                    .expect("the window seals only once every member is filled"),
            }
        }));
        let sealed = seal_group(self.host, &inputs, self.binders, types, scratch);
        self.sealed.set(Some(sealed));
        Some(sealed)
    }

    /// Seal a one-member window in `host` in place — the standalone declarators' path, where
    /// announcement, fill and seal all happen at one site. The member's own self-reference is
    /// `Sibling(0)`, so a self-recursive standalone type needs no other setup.
    pub fn seal_singleton<'ty>(
        host: BumpAllocator<'w>,
        name: TypeSymbol,
        schema: RelativeSchema<'w>,
        types: &TypeChain<'ty, impl Habitat<'ty>>,
        scratch: BumpAllocator<'_>,
    ) -> KType {
        let kind = schema.kind();
        let window = Self::new(host, &[(name, kind)]);
        window
            .fill_member(0, schema, types, scratch)
            .and_then(|sealed| sealed.member(0))
            .expect("a one-member window seals on its only fill")
    }
}

/// One filled member handed to [`seal_group`] — the pure boundary into the identity computation.
pub(super) struct SealMemberInput<'w> {
    /// The declared name: the bare tag for a variant. Digested, and the primary canonical sort key.
    pub name: TypeSymbol,
    /// The binder that owns this member, if any. A **sort tiebreak only** — never folded into
    /// [`component_digest`], so a module-hosted variant digests identically to its standalone twin
    /// and two same-tag variants under different binders take distinct fold positions.
    pub owner: Option<TypeSymbol>,
    pub kind: KKind,
    pub schema: RelativeSchema<'w>,
}

/// Turn a filled group into interned content: one absolute handle per member in announcement
/// order, plus each binder's union over the members it owns — `binders` pairs each declaring
/// binder with the indices of the members it owns. Implements the per-component identity
/// described in this module's header.
///
/// Every working buffer stages in `scratch`. The member nodes go into the chain's own tier, whose
/// door copies each schema in on a miss; the two lists the sealed group keeps go into `host`.
pub(super) fn seal_group<'w, 'run>(
    host: BumpAllocator<'w>,
    members: &[SealMemberInput<'w>],
    binders: &[(TypeSymbol, &[usize])],
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
) -> SealedGroup<'w> {
    let count = members.len();

    // Edges: `member → sibling it references`. A referent must be digested first, so the
    // condensation is processed successor-first — which is exactly Tarjan's emission order.
    let mut edges = BumpVec::with_capacity_in(count, scratch);
    for member in members {
        let mut references = BumpVec::new_in(scratch);
        member
            .schema
            .sibling_references(types, scratch, &mut references);
        references.sort_unstable();
        references.dedup();
        edges.push(&*references.leak());
    }

    // `member index → its interned node`, filled component by component.
    let mut handles: BumpVec<'_, Option<Linked<'run>>> = BumpVec::with_capacity_in(count, scratch);
    handles.resize(count, None);

    for mut order in strongly_connected_components(scratch, &edges) {
        // Canonical presentation order is the numeric order of the members' name symbols, with the
        // owning binder as tiebreak so two same-tag variants of different binders take stable
        // distinct positions. It is the order the digest feed folds in, so index and feed agree.
        // The owner orders but does not digest.
        order.sort_by(|a, b| {
            (members[*a].name, members[*a].owner).cmp(&(members[*b].name, members[*b].owner))
        });

        // Re-encode each member's schema for the fold: an intra-component reference becomes a
        // relative index into *this component's* canonical order, a cross-component one folds
        // the referent's already-finished handle as ordinary external content.
        let (digest, component_members) = {
            let resolve = |sibling: usize| match order.iter().position(|m| *m == sibling) {
                Some(position) => types.sibling_node(position),
                None => handles[sibling].expect(
                    "a cross-component sibling is upstream, so its component sealed already",
                ),
            };
            let mut component_members = BumpVec::with_capacity_in(order.len(), scratch);
            for member in order.iter() {
                component_members.push(ComponentMember {
                    name: members[*member].name,
                    kind: members[*member].kind,
                    schema: members[*member]
                        .schema
                        .map_handles(types, scratch, &resolve)
                        .into_node_schema(),
                });
            }
            (component_digest(&component_members), component_members)
        };

        // The seal ties the component: members first, then their schemas rewritten absolute.
        let nodes = types.seal_component(scratch, digest, &component_members);
        for (member, node) in order.iter().zip(nodes) {
            handles[*member] = Some(node);
        }
    }

    let mut sealed = BumpVec::with_capacity_in(count, scratch);
    for (index, member) in members.iter().enumerate() {
        sealed.push(SealedMember {
            name: member.name,
            owner: member.owner,
            kt: KType::read(handles[index].expect("Tarjan covers every member")),
        });
    }
    let mut binder_types = BumpVec::with_capacity_in(binders.len(), scratch);
    for (name, owned) in binders {
        let mut owned_nodes = BumpVec::with_capacity_in(owned.len(), scratch);
        owned_nodes.extend(owned.iter().map(|index| handles[*index].expect("sealed")));
        binder_types.push((*name, KType::read(types.union_of(scratch, &owned_nodes))));
    }
    SealedGroup {
        members: host.alloc_slice_copy(&sealed),
        binder_types: host.alloc_slice_copy(&binder_types),
    }
}
