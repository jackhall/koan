//! The walk's paths ([design/modules.md § Comparing two paths](../../../design/modules.md#comparing-two-paths)):
//! each path entry of a chain resolved to the type it is at load, every fact the type half fixes
//! read through those resolutions, and a module's static type pinned through its paths.
//!
//! A path **resolves** off the content tree of the module its root names, walked through its member
//! chain. It is **closed** — one type at every run — where the load knows that module's signature
//! exactly, from the root's exact static type or a closed opaque view's tree, and reads the path
//! off it as the run does ([`path_binding`](crate::elaborate::path_binding)), where its application pins its label, or where it
//! reads a type member a body binds closed.
//! Any other path is its **class**'s variable, a [`TypeNode::Path`] named by the class's content:
//! its label, its application and its tree's identity, so every walk names a class alike whatever
//! it resolved before. A path holding a leaf no binder names is alone in its class. An entry is
//! named by content too ([`PathName`]): a spelled path by the level the shape numbers it at, a path
//! the walk mints by its root, member chain, label and application. So a chain's table opens empty.
//! A path written in a type through a module built in place that does not resolve closed refuses
//! the load, since the run builds no module there to read it from. A path through a root declared
//! at a `FOR ALL` name is read through the name's bound
//! ([`declared_through`](crate::elaborate::declared_through)), and one whose bound declares no such
//! member refuses the load, since no binding has it.
//!
//! The walk resolves the paths a unit's statements spell in the unit's first step, before its
//! declarations, an inline root typed there. A module's static type whose upper end leaves a head
//! parameter unpinned is pinned to the path through it, a path read through that application, so
//! two member reads through one module share a type. A value the run retypes by its fit at such a
//! signature — a parameter, an annotated `LET`, a `LET` binding a call, ascription or `EVAL`
//! whole, a call or `EVAL` of a module held in place, its own binder, a module member read through
//! a chain of module members, an arm's `it` — is typed exactly at that pinned application, rooted
//! at its binder, and so is a `:!` held in place over a
//! chain of module members rooted at a module binder, pinned at the paths through that chain; any
//! other value written in place, or read through a record's field, stays at most its signature. A
//! path written through a binder exact at an application pinning its label reads that pin, and one
//! written through an unannotated binder exact at an application reads its class off that
//! application, so it is one class with a member read through the binder.
//!
//! A path variable reaches a static type only where its class is **reachable**, by the class's
//! content alone ([`reachable`](Pass::reachable)): a binder on the chain the reading shape reads
//! through its blocks and builder captures holds, at some member chain, a module of the class's
//! tree — the leaf binder the tree reads through, a module binder whose content tree it is, a
//! member of a module body one holds, or, toward a class a binding gives whole, a module member of
//! a module one holds retyped to a signature, as a read through the header reads it. A part held
//! in place is reached through blocks alone, since
//! its held slot is its own activation's. The pass adds no capture for a path, so a static type read
//! across a callable or module boundary reads each variable whose class is not reachable through
//! its bounds, and every path variable a use records is located at a path through such a binder,
//! minted where the walk holds none.

use std::convert::Infallible;

use crate::elaborate::judge;
use crate::elaborate::{SignatureMember, applied_member, signature_member};
use crate::memory::{BumpBackedMap, BumpVec, bump_table, collect};
use crate::parse::ExpressionPart;
use crate::scope::{
    Address, AskRole, Binder, BinderAt, BodyShape, Callable, CaptureSlot, CaptureSource, Closed,
    Coordinate, Elaboration, Holder, Identity, Leaf, PathEntry, PathName, Position, Reach,
    Registered, Resolution, Resolved, Root, Segment, ShapeError, ShapeKind, Site, SiteLayout, Slot,
    SpelledRoot, Static, StaticCallable, StaticRegistered, StaticType, Store, Target, Tree,
    Unknown, Unresolved, Variable as Located, Visited, path_spelling, source_of,
};
use crate::symbols::{BinderSymbol, HeadRead, TypeSymbol, ValueSymbol};
use crate::type_lattice::{
    DeclaredType, Interval, KType, MeetMember, Parametric, PathClass, Side, TypeNode, Variable,
    substitute_paths,
};

use super::super::graph::classes::{ClassFacts, ClassOf, Classes};
use super::super::graph::trees::leaves_unpinned;
use super::super::memo::{Memo, MemoName};
use super::indices::ChainLevel;
use super::indices::Tag;
use super::reads::Part;
use super::trees::Scope;
use super::{Bound, Missed, Pass, RanUnit, WalkMemo, under, unknown};
use crate::knot::module::view::Exposure;

type Read<'o, T> = Result<T, ShapeError<'o>>;

/// An application's pins, by parameter.
type Pins<'p> = BumpVec<'p, (BinderSymbol, Parametric)>;

/// One chain's path entries, each beside its resolution once the walk resolved it and the unit
/// that did, by name: a spelled path's from its first read, a minted one's from where the walk
/// mints it. It opens empty: every walk names a path and a class alike, whatever it read before.
pub(super) struct ChainPaths<'p, 'o, 'graph> {
    root: &'graph BodyShape<'graph>,
    entries: BumpBackedMap<'p, PathName, Entry<'o>>,
    /// The application each spelled entry reads its label through.
    through: WalkMemo<'p, 'o, PathName, Option<Parametric>>,
    /// What the walk read of each class: the first of its paths it resolved, beside that path's
    /// resolution. The class's content fixes what its tree reads, but the path's root and the
    /// binder holding a call are that path's own, and a read hands them out as names. No unit rests
    /// beside it: each path's reader gathers the unit that resolved its own path.
    classes: BumpBackedMap<'p, PathClass, ClassOf<'o>>,
    /// Each entry being resolved.
    resolving: BumpVec<'p, PathName>,
}

/// One entry of a chain's paths.
#[derive(Clone, Copy)]
struct Entry<'o> {
    /// The entry: a spelled identity's `through` is read once the walk first needs it
    /// ([`Pass::read_through_of`]).
    entry: PathEntry<'o>,
    resolution: Option<(Resolution<'o>, RanUnit)>,
    /// The signature the root holds at every run, written over names, where the path may read no
    /// type member off it: the load refuses the path where it is a signature, and lays a question a
    /// binding answers where it is a variable.
    lacks: Option<Parametric>,
}

/// What a path reads of the binder its root names ([`binder_root`](Pass::binder_root)).
struct BinderRoot<'o> {
    tree: Tree<'o>,
    /// The binder's exact signature: its closed exact static type.
    held: Option<KType>,
    /// Its exact static type.
    exact: Option<Parametric>,
    /// A site of the binder's statement.
    site: Site,
}

/// Where a shape reads a class's variable: a path of the class rooted at a binder it reaches or a
/// view it writes in place, through `chain`, beside where it reads a binder root, and what the
/// class reads. A root written in place has no coordinate: the run reads no rigid fact.
#[derive(Clone, Copy)]
pub(super) struct Witness<'o> {
    root: Root,
    chain: &'o [ValueSymbol],
    pub(super) coordinate: Option<Coordinate>,
    of: ClassOf<'o>,
}

impl<'o> ChainPaths<'_, 'o, '_> {
    /// The entry `name` as the table holds it.
    fn at_entry(&self, name: PathName) -> Option<Entry<'o>> {
        self.entries.get(&name).copied()
    }

    /// The entry `name`, beside its resolution, where the walk holds it.
    fn at(&self, name: PathName) -> Option<(PathEntry<'o>, Option<(Resolution<'o>, RanUnit)>)> {
        let held = self.at_entry(name)?;
        Some((held.entry, held.resolution))
    }

    /// Note that `entry` resolved to `resolution`.
    fn resolved(&mut self, entry: PathEntry<'o>, resolution: Resolution<'o>) {
        if let Some(class) = resolution.recipe_of(self.root.segment(), &entry) {
            (self.classes)
                .entry(class)
                .or_insert(ClassOf { entry, resolution });
        }
    }
}

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// Open the path table of the chain `root` roots, empty.
    pub(super) fn open_paths(&mut self, root: &'graph BodyShape<'graph>) {
        debug_assert!(
            (self.chain.last())
                .is_some_and(|at| std::ptr::eq(at.shape, root) && at.paths == self.paths.len()),
            "a chain's root opens its table as it is pushed"
        );
        let scratch = self.scratch;
        self.paths.push(ChainPaths {
            root,
            entries: bump_table(scratch),
            through: Memo::named(scratch, MemoName::Through),
            classes: bump_table(scratch),
            resolving: BumpVec::new_in(scratch),
        });
    }

    /// Close the path table of the chain `root` roots: each resolution rests in the record of the
    /// unit that made it.
    pub(super) fn close_paths(&mut self, root: &'graph BodyShape<'graph>) {
        let table = self.paths.pop().expect("a chain's paths are open");
        debug_assert!(std::ptr::eq(table.root, root));
    }

    /// The resolution of the path `name` of the chain `root` roots, beside the unit that made it,
    /// where the walk has it.
    pub(super) fn resolved_at(
        &self,
        root: Segment,
        name: PathName,
    ) -> Option<(Resolution<'o>, RanUnit)> {
        let table = (self.paths.iter())
            .rev()
            .find(|table| table.root.segment() == root)?;
        match table.at(name) {
            Some((_, Some(held))) => Some(held),
            _ => None,
        }
    }

    /// The chain level of the root of the chain `level` sits on.
    pub(super) fn chain_root(&self, level: ChainLevel) -> ChainLevel {
        level
            .down_to_root()
            .find(|at| self.chain[*at].roots_chain)
            .expect("every chain has a root")
    }

    /// The index in `paths` of the table of the chain `level` sits on.
    fn table(&self, level: ChainLevel) -> usize {
        let table = self.chain[level].paths;
        debug_assert!(
            table < self.paths.len(),
            "a chain's paths are open while it is typed"
        );
        table
    }

    /// The segment of the body rooting the chain `level` sits on.
    pub(super) fn chain_root_segment(&self, level: ChainLevel) -> Segment {
        self.paths[self.table(level)].root.segment()
    }

    /// The path entry of the chain `level` sits on for `root`, `chain` and `label`, read through
    /// `through`: the one held already, or a new one, named by that content.
    fn path(
        &mut self,
        level: ChainLevel,
        root: Root,
        chain: &[ValueSymbol],
        label: TypeSymbol,
        through: Option<Parametric>,
    ) -> PathEntry<'o> {
        let name = PathEntry::minted(root, chain, label, through);
        let table = self.table(level);
        if let Some((entry, _)) = self.paths[table].at(name) {
            return entry;
        }
        let entry = PathEntry {
            root,
            chain: collect(self.lay, chain.iter().copied()),
            label,
            name,
            through,
        };
        self.paths[table].entries.insert(
            name,
            Entry {
                entry,
                resolution: None,
                lacks: None,
            },
        );
        entry
    }

    /// The entry the shape at `level` spells at `index` of [`BodyShape::spelled`], held from its
    /// first read on, its application read: `None` where the shape numbers it no level.
    fn spelled_entry(&mut self, level: ChainLevel, index: usize) -> Option<PathEntry<'o>> {
        let shape = self.chain[level].shape;
        let id = shape.spelled()[index].id?;
        let name = PathName::Spelled(self.shapes.path_level(shape.segment(), index).ok()?);
        let table = self.table(level);
        if self.paths[table].at(name).is_none() {
            let entry = PathEntry {
                root: id.root,
                chain: id.chain,
                label: id.label,
                name,
                through: None,
            };
            self.paths[table].entries.insert(
                name,
                Entry {
                    entry,
                    resolution: None,
                    lacks: None,
                },
            );
        }
        self.read_through_of(level, name);
        self.paths[table].at(name).map(|(entry, _)| entry)
    }

    /// Read the application of the spelled entry `name` of the chain `level` sits on into it: its
    /// root's declared type, where it leaves the label an unpinned head parameter.
    fn read_through_of(&mut self, level: ChainLevel, name: PathName) {
        let table = self.table(level);
        let Ok(_) = self.memoized(
            |pass| &pass.paths[table].through,
            name,
            |pass| {
                let held = pass.paths[table].at_entry(name).expect("the entry is held");
                let entry = held.entry;
                let declared = match entry.root {
                    Root::Binder(binder) => pass.declared_root(level, binder),
                    Root::Inline { .. } => None,
                };
                let through = declared.and_then(|declared| {
                    crate::elaborate::declared_through(
                        pass,
                        pass.types,
                        pass.scratch,
                        declared,
                        entry.chain,
                        entry.label,
                    )
                });
                let slot = (pass.paths[table].entries.get_mut(&name)).expect("the entry is held");
                slot.entry.through = through;
                Ok::<_, Infallible>(Missed::Keep(through))
            },
        );
    }

    /// Whether `binder` is a callable's parameter whose own head reads its member `label`.
    fn head_reads(&self, binder: Binder, label: TypeSymbol) -> bool {
        let shape = self.shape_at(binder.body);
        let Some(slot) = binder.slot() else {
            return false;
        };
        let BinderSymbol::Value(parameter) = shape.slot_name(slot) else {
            return false;
        };
        shape.kind() == ShapeKind::Callable
            && shape.position_of(slot) == Position::PARAMETER
            && (shape.head_reads().iter())
                .any(|held| held.parameter == parameter && held.read == HeadRead::Member(label))
    }

    /// The declared type of the value binder `binder`, read from the shape at `level`: a
    /// parameter's, as its body reads it, an annotated binder's annotation, or the application an
    /// unannotated binder is exactly, pinning every head parameter
    /// ([`at_its_paths`](Self::at_its_paths)), so a path written through it is one class with a
    /// member read through it.
    fn declared_root(&self, level: ChainLevel, binder: Binder) -> Option<Parametric> {
        let shape = self.shape_at(binder.body);
        let slot = binder.slot()?;
        if shape.kind() == ShapeKind::Callable && shape.position_of(slot) == Position::PARAMETER {
            return self.body_type(shape, Part::Parameter(shape.slot_name(slot).symbol()));
        }
        let Some(annotation) = shape.annotation(slot) else {
            return self.exact_root(level, binder.body, slot);
        };
        match self.type_cell(shape, shape.site(annotation)) {
            Static::Closed(handle) => Some(handle.into()),
            Static::Rigid { value, .. } => Some(value),
            Static::Unknown => None,
        }
    }

    /// The application the binder at `slot` of `body`, a shape on the chain of `level`, is
    /// exactly: a signature or an application of one pinning every head parameter. `None` for any
    /// other static type.
    fn exact_root(&self, level: ChainLevel, body: Segment, slot: Slot) -> Option<Parametric> {
        let first = self.chain_root(level);
        let home = level
            .down_to(first)
            .find(|at| self.chain[*at].shape.segment() == body)?;
        let Bound::Type(typed) = self.binder_at(home, slot) else {
            return None;
        };
        let application = matches!(
            judge::node_unless_variable(self.types, typed.upper),
            Some(TypeNode::Signature { .. } | TypeNode::SignatureApply { .. })
        );
        // Not spelled as one type, it is no application's point (widens).
        judge::spelled_point(typed)
            .filter(|point| application && !leaves_unpinned(self.types, *point))
    }

    /// Resolve the path `shape`'s spelling at `index` of [`BodyShape::spelled`] names, the shape at
    /// `level`, and record where the shape reads it for the run: step one of a unit.
    pub(super) fn resolve_spelled(&mut self, level: ChainLevel, index: usize) -> Read<'o, ()> {
        let shape = self.chain[level].shape;
        let spelled = shape.spelled()[index];
        let Some(entry) = self.spelled_entry(level, index) else {
            return Ok(());
        };
        let (ExpressionPart::Expression(node) | ExpressionPart::SigiledTypeExpr(node)) =
            spelled.part
        else {
            unreachable!("the builder records a path's node");
        };
        let spelling = path_spelling(node, self.scratch).map(|spelling| spelling.root);
        // A root written in place is typed where its path resolves, its own types first.
        if let Some(SpelledRoot::Inline(written)) = spelling {
            let root = shape.site(written);
            let holds = |site: Site| site != root && shape.within(root, site);
            // Its own types sit in its statement, so among its unit's, in program order. The paths
            // they spell resolve first, so each type is typed once.
            let unit = shape.holds(shape.unit_of_statement(spelled.statement as usize));
            for inner in unit.spelled.iter().map(|at| *at as usize) {
                if inner != index && holds(shape.site(shape.spelled()[inner].part)) {
                    self.resolve_spelled(level, inner)?;
                }
            }
            for at in unit.expressions.iter() {
                let expression = &shape.type_expressions()[*at as usize];
                if holds(expression.site) {
                    self.type_expression(level, expression)?;
                }
            }
        }
        // A path through a `FOR ALL` name's root reads through its bound, which every binding
        // fits: one the bound declares no member for has none at any binding.
        if let Root::Binder(binder) = entry.root
            && let Some(declared) = self.declared_root(level, binder)
            && let Some(bound) = crate::elaborate::lacks_through(
                self,
                self.types,
                self.scratch,
                declared,
                entry.chain,
                entry.label,
            )
        {
            let site = shape.site(spelled.part);
            let statement = &shape.body()[spelled.statement as usize];
            return Err(ShapeError::Type {
                error: Elaboration::NoSuchMember {
                    owner: bound.into(),
                    name: entry.label.symbol(),
                    site,
                },
                at: source_of(shape, statement, site).unwrap_or(statement.source),
            });
        }
        // A path through a meet reads its one member, which a module fitting the meet may lack:
        // refused unless the meet guarantees it, or the root is a parameter whose own head reads
        // it, so a call whose module lacks it is no match.
        if let Root::Binder(binder) = entry.root
            && let Some(declared) = self.declared_root(level, binder)
            && let Some((owner, member)) = crate::elaborate::unsure_through(
                self,
                self.types,
                self.scratch,
                declared,
                entry.chain,
                entry.label,
            )
            && !(entry.chain.is_empty() && self.head_reads(binder, entry.label))
        {
            let (owner, name, site) = (owner, entry.label.symbol(), shape.site(spelled.part));
            let statement = &shape.body()[spelled.statement as usize];
            return Err(ShapeError::Type {
                error: match member {
                    MeetMember::Disagrees => Elaboration::MemberDisagrees { owner, name, site },
                    _ => Elaboration::MemberUnsure { owner, name, site },
                },
                at: source_of(shape, statement, site).unwrap_or(statement.source),
            });
        }
        self.open_path = None;
        let resolved = self.resolve_path(level, entry)?;
        // A path whose root holds, at every run, a signature declaring no such member has none at
        // any run: the load refuses it, as it refuses a value member read of one.
        // One whose root a binding gives is refused where the binding gives a module lacking it,
        // as the walk words it here: a stored question module substitution answers.
        let table = self.table(level);
        if let Some(owner) = (self.paths[table].at_entry(entry.name)).and_then(|held| held.lacks) {
            let site = shape.site(spelled.part);
            let statement = &shape.body()[spelled.statement as usize];
            let refusal = ShapeError::Type {
                error: Elaboration::NoSuchMember {
                    owner,
                    name: entry.label.symbol(),
                    site,
                },
                at: source_of(shape, statement, site).unwrap_or(statement.source),
            };
            match (judge::node_unless_variable(self.types, owner), resolved) {
                (Some(_), _) => return Err(refusal),
                (None, Resolved::Class(class)) => {
                    let path = self.types.path_variable(class, entry.label, KType::ANY);
                    let declared = crate::scope::Question::Declared { path, owner };
                    let rigid = judge::rigid(&*self, self.types, self.scratch, &declared);
                    let mut chain = self.refusals(level, site, SiteLayout::Application);
                    let role = |refusal| AskRole::Declared { refusal };
                    chain.refuses(role, declared, rigid, refusal)?;
                    self.lay_refusals(chain);
                }
                (None, Resolved::Closed(_) | Resolved::Over(_)) => {}
            }
        }
        // A path a type reads through a module built in place that does not resolve closed refuses
        // the load, since the run builds no module there; a type binder reads it as unknown.
        // A type binder binds at its statement's unit, so only that unit's slots may declare.
        let statement = spelled.statement as usize;
        let declaring =
            (shape.holds(shape.unit_of_statement(statement)).slots.iter()).any(|slot| {
                (shape.declarations(*slot))
                    .is_some_and(|node| std::ptr::eq(node, &shape.body()[statement]))
            });
        match (entry.root, resolved, self.open_path.take()) {
            (Root::Inline { .. }, Resolved::Class(_), Some(at)) if !declaring => {
                Err(ShapeError::OpenPathInType { at })
            }
            _ => Ok(()),
        }
    }

    /// Resolve the path a reader asked for, `asked`, through step one's door: refused where that
    /// leaves it unresolved — a path met while it is itself being resolved — so each request
    /// either resolves one more path or ends the typing.
    pub(super) fn resolve_asked(&mut self, asked: Unresolved) -> Read<'o, ()> {
        let (segment, index) = match asked {
            Unresolved::Spelled { segment, index } => (segment, index as usize),
            Unresolved::Class { segment, class } => {
                let level = (self.chain)
                    .position_from_innermost(|at| at.shape.segment() == segment)
                    .expect("a walk's reader reads a shape on the walk's chain");
                // The path the read takes: the retry finds it, or reaches none and is inexact.
                if let Some(witness) = self.reachable(level, class) {
                    self.witnessed(level, witness);
                }
                return Ok(());
            }
        };
        let level = (self.chain)
            .position_from_innermost(|at| at.shape.segment() == segment)
            .expect("a walk's reader reads a shape on the walk's chain");
        self.resolve_spelled(level, index)?;
        let shape = self.chain[level].shape;
        let root = self.shapes.chain_root(shape.segment());
        let resolved = (self.shapes.path_level(shape.segment(), index).ok())
            .and_then(|at| self.resolved_at(root, PathName::Spelled(at)));
        if resolved.is_some() {
            return Ok(());
        }
        let spelled = shape.spelled()[index];
        let site = shape.site(spelled.part);
        let statement = &shape.body()[spelled.statement as usize];
        Err(ShapeError::Type {
            error: Elaboration::Unsupported { site },
            at: source_of(shape, statement, site).unwrap_or(statement.source),
        })
    }

    /// What `entry`, a path of the chain the shape at `level` sits on, resolves to, resolving it
    /// now where the walk has not: a path's root written in place is typed in that shape.
    pub(super) fn resolve_path(
        &mut self,
        level: ChainLevel,
        entry: PathEntry<'o>,
    ) -> Read<'o, Resolved> {
        let table = self.table(level);
        if let Some((_, Some((resolution, tag)))) = self.paths[table].at(entry.name) {
            self.gather(tag);
            return Ok(resolution.resolved);
        }
        let root = self.paths[table].root.segment();
        // A path met while it is being resolved stands for itself.
        if self.paths[table].resolving.contains(&entry.name) {
            return Ok(Resolved::Class(Resolved::own_class(root, entry.name)));
        }
        self.paths[table].resolving.push(entry.name);
        let resolution = self.resolve_entry(level, entry);
        self.paths[table].resolving.pop();
        let (resolution, at, lacks) = resolution?;
        if let (Root::Inline { .. }, Resolved::Class(_), Some(at)) =
            (entry.root, resolution.resolved, at)
        {
            self.open_path = Some(at);
        }
        self.settle(level, entry, resolution);
        let table = self.table(level);
        if let Some(held) = self.paths[table].entries.get_mut(&entry.name) {
            held.lacks = lacks;
        }
        Ok(resolution.resolved)
    }

    /// Note that `entry`, a path of the chain `level` sits on, resolved to `resolution`, as the
    /// unit running resolved it.
    fn settle(&mut self, level: ChainLevel, entry: PathEntry<'o>, resolution: Resolution<'o>) {
        let table = self.table(level);
        let root = self.paths[table].root.segment();
        let tag = self.innermost();
        let table = &mut self.paths[table];
        if let Some(held) = table.entries.get_mut(&entry.name) {
            held.resolution = Some((resolution, tag));
        }
        table.resolved(entry, resolution);
        if !self.unfilled {
            self.units[tag]
                .paths
                .push(((root, entry.name), (entry, resolution)));
        }
    }

    /// What `entry`, a path rooted at the view written in place whose tree is `tree`, resolves
    /// to: its class over that tree, settled now where the walk has not. Resolving it as any other
    /// root would type the view again.
    fn resolve_in_place(
        &mut self,
        level: ChainLevel,
        entry: PathEntry<'o>,
        tree: Tree<'o>,
    ) -> Resolved {
        let table = self.table(level);
        if let Some((_, Some((resolution, tag)))) = self.paths[table].at(entry.name) {
            self.gather(tag);
            return resolution.resolved;
        }
        let resolved = Resolved::Class(self.class_of(level, entry, tree));
        let resolution = Resolution { tree, resolved };
        self.settle(level, entry, resolution);
        resolved
    }

    /// `entry`'s resolution, read from `level`, beside where its root is written where it is
    /// written in place, and the signature its root lacks the member in ([`Entry::lacks`]).
    fn resolve_entry(
        &mut self,
        level: ChainLevel,
        entry: PathEntry<'o>,
    ) -> Read<
        'o,
        (
            Resolution<'o>,
            Option<crate::source::SourceRef>,
            Option<Parametric>,
        ),
    > {
        let types = self.types;
        let (root, held, exact, site, at) = match entry.root {
            Root::Binder(binder) => match self.binder_root(level, binder)? {
                Some(BinderRoot {
                    tree,
                    held,
                    exact,
                    site,
                }) => (tree, held, exact, site, None),
                // A binder off the chain is a leaf the load reads nothing through.
                None => {
                    let leaf = Tree::bound(binder, entry.chain, None);
                    let resolved = Resolved::Class(self.class_of(level, entry, leaf));
                    return Ok((
                        Resolution {
                            tree: leaf,
                            resolved,
                        },
                        None,
                        None,
                    ));
                }
            },
            Root::Inline {
                body,
                site,
                statement,
            } => {
                let shape = self.chain[level].shape;
                debug_assert_eq!(body, shape.segment(), "an inline root is its shape's own");
                let statement = statement as usize;
                let (node, part) = (&shape.body()[statement], shape.part_at(site));
                let was = std::mem::replace(&mut self.chain[level].statement, statement);
                let typed = match self.part_type(level, site) {
                    Some(typed) => typed,
                    None => self.part(level, part)?,
                };
                let tree = self.tree(level, part)?;
                self.chain[level].statement = was;
                let at = (source_of(shape, node, site)).expect("the part lies in its statement");
                // An exact root over names resolves its paths by class, which a
                // binding substitutes, so reading it closed judges nothing.
                let held = judge::judged_point(self, types, self.scratch, typed)
                    .then(|| judge::static_of(types, typed.upper))
                    .flatten();
                (tree, held, None, site, Some(at))
            }
        };
        let tree = (self.applying().read_chain(root, entry.chain, site)?)
            .unwrap_or(Tree::Leaf(Leaf::Unnamed(site)));
        let through = match entry.through {
            None => Some(None),
            // An application over names is read by class, which a binding rebinds.
            Some(through) => judge::static_of(types, through).map(Some),
        };
        // The signature of the module the root names, or the chain reaches, where the load knows
        // it exactly: the path is then what the run reads off it.
        // A view's nested module member is its own view, retyped to the type its slot declares,
        // which pins no more than that view's own signature does.
        let viewed = match tree {
            Tree::View { .. } => Some(tree),
            Tree::Retyped { source, .. } if matches!(source, Tree::View { .. }) => Some(*source),
            _ => None,
        };
        let view = match viewed {
            Some(viewed) => (self.applying().view_of(viewed, site)?)
                .and_then(|viewed| viewed.built)
                .map(|built| built.view),
            None => None,
        };
        let (resolved, lacks, tree) =
            match (self.classes()).resolved_off(entry, through, (held, exact, view), tree) {
                Ok(resolved) => (resolved, None, tree),
                Err(lacks) => {
                    // A path whose tree holds a leaf no binder names is read through its root
                    // binder, as a parameter's is: a binding of the root gives it whole. So is
                    // one off a closed tree whose module the load does not know exactly — a body
                    // over a call returning a union — which no binding of names would close: the
                    // run binds the root at its statement, its carried module the path's.
                    let tree = match entry.root {
                        Root::Binder(binder) if matches!(tree.identity(), Identity::Unnamed(_)) => {
                            Tree::bound(binder, entry.chain, None)
                        }
                        Root::Binder(binder)
                            if tree.closed() && held.is_none() && view.is_none() =>
                        {
                            self.note_named_unknown(binder.unknown());
                            Tree::bound(binder, entry.chain, None)
                        }
                        _ => tree,
                    };
                    (
                        Resolved::Class(self.class_of(level, entry, tree)),
                        lacks,
                        tree,
                    )
                }
            };
        Ok((Resolution { tree, resolved }, at, lacks))
    }

    /// What a path reads of the binder `binder` its root names, read from `level`. `None` where
    /// the binder's shape is not on the chain.
    fn binder_root(
        &mut self,
        level: ChainLevel,
        binder: Binder,
    ) -> Read<'o, Option<BinderRoot<'o>>> {
        let first = self.chain_root(level);
        let Some(home) = level
            .down_to(first)
            .find(|at| self.chain[*at].shape.segment() == binder.body)
        else {
            return Ok(None);
        };
        let shape = self.chain[home].shape;
        let statement = match binder.at {
            BinderAt::Slot(slot) => shape.position_of(slot).statement_index(),
            BinderAt::Held(held) => Some(self.statement_holding(home, held)),
        };
        let Some(site) = statement
            .map(|index| shape.site_of_node(&shape.body()[index]))
            .or_else(|| shape.body().first().map(|node| shape.site_of_node(node)))
        else {
            return Ok(None);
        };
        // A parameter's path reads its class alone, which a binding of the parameter closes by
        // module substitution: it names the parameter. Any other root's path reads its content.
        let parameter = binder
            .slot()
            .is_some_and(|slot| shape.position_of(slot) == Position::PARAMETER);
        let tree = match (parameter, binder.at) {
            (true, _) => Tree::bound(binder, &[], None),
            (false, BinderAt::Slot(slot)) => self.slot_tree(Scope::Chain(home), slot, site)?,
            (false, BinderAt::Held(held)) => self.held_tree(home, held)?,
        };
        // A module binder over open content is what the path waits on, whatever its static type:
        // a parameter by name, any other root by the names its content reads through.
        let unknown = binder.unknown();
        if !tree.closed() {
            match parameter {
                true => self.note_named_unknown(unknown),
                // A root's paths close by module substitution where its tree reads only names a
                // binding substitutes, which shows the signature or the carriers the paths are
                // read off — save a view's, whose carriers the run mints: its root is named.
                false if self.named_through(tree) && !matches!(tree.bare(), Tree::View { .. }) => {
                    self.note_named_of(tree)
                }
                // Any other root is named too: a binding of it gives the tree whole.
                false => {
                    self.note_named_unknown(unknown);
                    self.note_named_of(tree);
                }
            }
        }
        // A parameter's static type is read for its paths' sake, which name it already.
        let typed = match (parameter, binder.at) {
            (true, BinderAt::Slot(slot)) => self.chain[home].tables.binder_ungathered(slot),
            (_, BinderAt::Slot(slot)) => self.binder_at(home, slot),
            (_, BinderAt::Held(held)) => self.held_holding(home, held),
        };
        let (held, exact) = match typed {
            // An exact root over names resolves its paths by class, which a binding substitutes,
            // so reading it closed judges nothing.
            Bound::Type(typed) => (
                (judge::judged_point(self, self.types, self.scratch, typed))
                    .then(|| judge::static_of(self.types, typed.upper))
                    .flatten(),
                // Not spelled as one, no class resolves its paths (widens).
                judge::spelled_point(typed),
            ),
            Bound::Scheme(..) => (None, None),
        };
        Ok(Some(BinderRoot {
            tree,
            held,
            exact,
            site,
        }))
    }

    /// Each module binder whose content tree is `identity`'s, among the module binders of the
    /// body `segment` and of each shape out to the first callable or module around it, innermost
    /// first and in slot order, until `each` says to stop: two `LET` binders holding one call
    /// hold one tree, so a binding of either gives both its content. Each is handed out beside the
    /// unit that fixed it, which a reader gathers where its answer rests on that holder.
    pub(super) fn holders_of(
        &self,
        segment: Segment,
        identity: Identity,
        each: &mut dyn FnMut(Binder, super::RanUnit) -> bool,
    ) {
        let Some(level) = self.level_of(segment) else {
            return;
        };
        let first = self.chain_root(level);
        let mut at = level;
        loop {
            let shape = self.chain[at].shape;
            let body = shape.segment();
            let mut slots = BumpVec::new_in(self.scratch);
            for (holder, tag, tree) in self.holding_at(body, identity) {
                if let Holder::Slot(slot) = holder
                    && tree.identity() == identity
                {
                    slots.push((slot, tag));
                }
            }
            for (slot, tag) in slots {
                if each(Binder::at_slot(body, slot), tag) {
                    return;
                }
            }
            match shape.kind() {
                ShapeKind::Block if at > first => {
                    at = at
                        .outer()
                        .expect("a level past the chain's first has an outer")
                }
                _ => return,
            }
        }
    }

    /// Hand `each` every name the paths of `class` read through: the binder a leaf class reads,
    /// or the names its tree reads through ([`leaf_names`](Self::leaf_names)). The unknowns a
    /// binding writes into the class's variable.
    pub(super) fn class_binders(
        &self,
        class: PathClass,
        visited: &mut Visited<'_>,
        each: &mut dyn FnMut(Unknown),
    ) {
        if let Some(unknown) = self.class_binder(class) {
            return each(unknown);
        }
        let Some(of) = self.class_read(class) else {
            return;
        };
        let tree = of.resolution.tree;
        self.leaf_names_past(tree, visited, each);
        // A tree no binding of those names gives whole is given by its root's, which a binding of
        // another holder of the root's tree gives alike.
        if !self.named_through(tree)
            && let Root::Binder(binder) = of.entry.root
        {
            each(binder.unknown());
        }
    }

    /// Hand `each` what decides each call leaf in `tree` ([`Leaf::Call`]): the binder holding it,
    /// which the run binds where no answer selects, and the unknowns the types its choice is
    /// judged over are written over, a binding of which may select.
    pub(super) fn call_unknowns(
        &self,
        tree: &Tree<'o>,
        visited: &mut Visited<'_>,
        each: &mut dyn FnMut(Unknown),
    ) {
        tree.reach(|tree| {
            if tree.closed() {
                return Reach::Skip;
            }
            if let Tree::Leaf(Leaf::Call { call, holder, .. }) = tree {
                if let Some(holder) = holder {
                    each(holder.unknown());
                }
                call.selection.each_type(&mut |ty| {
                    for variable in judge::free_variables(self.types, self.scratch, ty) {
                        self.unknowns_of(call.at, variable, visited, each);
                    }
                });
            }
            Reach::Enter
        });
    }

    /// The module binder the paths of `class` read through, where the class's tree is a leaf on
    /// one: the unknown a binding writes into the class's variable.
    pub(super) fn class_binder(&self, class: PathClass) -> Option<Unknown> {
        let of = self.class_read(class)?;
        let Tree::Leaf(Leaf::Bound {
            binder,
            within: None,
            ..
        }) = of.resolution.tree
        else {
            return None;
        };
        Some(binder.unknown())
    }

    /// What `class` reads, where an open table holds one of its paths. Marks nothing.
    fn class_read(&self, class: PathClass) -> Option<ClassOf<'o>> {
        (self.paths.iter().rev()).find_map(|table| table.classes.get(&class).copied())
    }

    /// `entry`'s class: the paths read at its label, through its application, off a tree of
    /// `tree`'s identity. A tree holding a leaf no binder names is like no other, so its path is
    /// alone in its class.
    fn class_of(&self, level: ChainLevel, entry: PathEntry<'o>, tree: Tree<'o>) -> PathClass {
        Resolved::class_of(entry.label, entry.through, tree.identity())
            .unwrap_or_else(|| Resolved::own_class(self.chain_root_segment(level), entry.name))
    }

    /// What each path variable among `variables`, a cell's, reads as in this walk: its entry's
    /// resolution, a closed type or its class's variable now, by the class the cell
    /// named. `None` where one is not resolved yet.
    fn path_points(&self, variables: &[Located]) -> Option<BumpVec<'p, (PathClass, Resolved)>> {
        let mut points = BumpVec::new_in(self.scratch);
        for variable in variables {
            if let Located::Path {
                class, root, entry, ..
            } = *variable
            {
                points.push((class, self.noted(self.resolved_at(root, entry)?).resolved));
            }
        }
        Some(points)
    }

    /// `value`, a type a cell fixed over `variables`, with each path variable at what its entry
    /// resolved to in this walk: a closed path at its type, any other at its class's variable.
    /// `None` where one is not resolved yet.
    pub(super) fn through_paths(
        &self,
        value: Parametric,
        variables: &[Located],
    ) -> Option<Parametric> {
        let points = self.path_points(variables)?;
        Some(self.read_points(value, &points))
    }

    /// `kt` with each path variable `points` holds at what it reads as.
    fn read_points<K: crate::type_lattice::Substitutable>(
        &self,
        kt: K,
        points: &[(PathClass, Resolved)],
    ) -> K {
        let types = self.types;
        substitute_paths(types, self.scratch, kt, &mut |class, label| {
            let (_, resolved) = points.iter().find(|(held, _)| *held == class)?;
            match *resolved {
                Resolved::Closed(closed) => Some(closed.into()),
                Resolved::Over(over) => Some(over),
                Resolved::Class(now) if now == class => None,
                Resolved::Class(now) => Some(types.path_variable(now, label, KType::ANY)),
            }
        })
    }

    /// `declared`, a type or scheme a cell fixed over `variables`, read through its paths'
    /// resolutions, beside whether it is then closed: every variable it names a path that resolved
    /// closed. `None` where a path is not resolved yet, or a scheme reads one the pass cannot
    /// substitute: one of a class, or one beside a name's variable.
    fn declared_through(
        &self,
        declared: DeclaredType<Parametric>,
        variables: &[Located],
    ) -> Option<(DeclaredType<Parametric>, bool)> {
        let points = self.path_points(variables)?;
        let all_closed = variables.len() == points.len()
            && (points.iter()).all(|(_, resolved)| matches!(resolved, Resolved::Closed(_)));
        if matches!(declared, DeclaredType::Scheme(_)) && !all_closed {
            return None;
        }
        Some((self.read_points(declared, &points), all_closed))
    }

    /// A type cell, read through its paths' resolutions: unknown where one is not resolved yet,
    /// closed where every path it reads is.
    pub(super) fn resolved_type(&self, typed: StaticType<'o>) -> StaticType<'o> {
        let Static::Rigid { value, variables } = typed else {
            return typed;
        };
        if !typed.over_paths() {
            return typed;
        }
        match self.through_paths(value, variables) {
            None => Static::Unknown,
            Some(value) => match judge::static_of(self.types, value) {
                Some(closed) => Static::Closed(closed),
                None => Static::Rigid { value, variables },
            },
        }
    }

    /// A callable cell, read through its paths' resolutions, as
    /// [`resolved_type`](Self::resolved_type) reads a type cell.
    pub(super) fn resolved_callable(&self, typed: StaticCallable<'o>) -> StaticCallable<'o> {
        let Static::Rigid { value, variables } = typed else {
            return typed;
        };
        if !typed.over_paths() {
            return typed;
        }
        let Some((ktype, closed)) = self.declared_through(value.ktype, variables) else {
            return Static::Unknown;
        };
        let registered = match value.registered {
            None => None,
            Some(registered) => match self.registered_through(registered, variables) {
                Some((registered, _)) => Some(registered),
                None => return Static::Unknown,
            },
        };
        let value = Callable {
            ktype,
            registered,
            ..value
        };
        match closed {
            true => Static::Closed(Callable {
                ktype: judge::static_declared(self.types, value.ktype).expect(CLOSED),
                quantifier_map: value.quantifier_map,
                registered: value
                    .registered
                    .map(|registered| closed_registered(self, registered)),
                rebounds: crate::scope::Rebounds::NONE,
            }),
            false => Static::Rigid { value, variables },
        }
    }

    /// A registration cell, read through its paths' resolutions.
    pub(super) fn resolved_registered(&self, typed: StaticRegistered<'o>) -> StaticRegistered<'o> {
        let Static::Rigid { value, variables } = typed else {
            return typed;
        };
        if !typed.over_paths() {
            return typed;
        }
        match self.registered_through(value, variables) {
            None => Static::Unknown,
            Some((registered, true)) => Static::Closed(closed_registered(self, registered)),
            Some((value, false)) => Static::Rigid { value, variables },
        }
    }

    fn registered_through(
        &self,
        registered: Registered<'o>,
        variables: &[Located],
    ) -> Option<(Registered<'o>, bool)> {
        let (shape, closed) = self.declared_through(registered.shape, variables)?;
        Some((
            Registered {
                shape,
                ..registered
            },
            closed,
        ))
    }

    /// The static type of the callable body `body`: a point at its function type, or its scheme,
    /// where the load typed it, `[Never, Any]` elsewhere.
    pub(super) fn callable(&self, body: &BodyShape<'graph>) -> Bound<'o> {
        let (ktype, rebounds) = match self.resolved_callable(self.callable_cell(body)) {
            Static::Closed(callable) => (callable.ktype.into(), callable.rebounds),
            Static::Rigid {
                value: callable, ..
            } => (callable.ktype, callable.rebounds),
            Static::Unknown => return Bound::Type(unknown()),
        };
        match ktype {
            DeclaredType::Type(ktype) => Bound::Type(Interval::point(ktype)),
            DeclaredType::Scheme(scheme) => Bound::Scheme(scheme, rebounds),
        }
    }

    /// Whether the shape at `level` reaches a path of the class each path among `variables` — a
    /// cell's — resolved to.
    pub(super) fn reaches(&self, level: ChainLevel, variables: &[Located]) -> bool {
        variables.iter().all(|variable| match *variable {
            Located::Type { .. } => true,
            Located::Path { root, entry, .. } => match self.resolved_at(root, entry) {
                Some(held) => match self.noted(held).resolved {
                    Resolved::Class(class) => self.reachable(level, class).is_some(),
                    Resolved::Closed(_) | Resolved::Over(_) => true,
                },
                // An unresolved path reads as unknown.
                None => true,
            },
        })
    }

    /// Whether the shape at `level` reaches what a part held in place in `body` holds: `body` is on
    /// its chain with only blocks between, since a held slot is its own activation's, which a
    /// block reads through its encloser and nothing captures.
    fn reaches_held(&self, level: ChainLevel, body: Segment) -> bool {
        let first = self.chain_root(level);
        let home = level
            .down_to(first)
            .find(|at| self.chain[*at].shape.segment() == body);
        home.is_some_and(|home| {
            home.inner()
                .up_to(level)
                .all(|inner| self.chain[inner].shape.kind() == ShapeKind::Block)
        })
    }

    /// Where the shape at `level` reads `binder`, one on its chain: its slot stepped in through
    /// every shape between — a hop per block, and the builder capture reading it per callable or
    /// module. `None` where a shape between captures no such thing, a quote's code lies between,
    /// or a part held in place holds the binder, which no coordinate names.
    fn binder_coordinate(&self, level: ChainLevel, binder: Binder) -> Option<Coordinate> {
        let first = self.chain_root(level);
        let home = level
            .down_to(first)
            .find(|at| self.chain[*at].shape.segment() == binder.body)?;
        let mut coordinate = Coordinate::Activation {
            hops: 0,
            target: Target::Local(binder.slot()?),
        };
        for inner in home.inner().up_to(level) {
            let shape = self.chain[inner].shape;
            coordinate = match shape.kind() {
                ShapeKind::Block => coordinate.through_block(),
                ShapeKind::Callable | ShapeKind::Module => {
                    let index = (shape.captures().iter())
                        .position(|spec| spec.source == CaptureSource::Read(coordinate))?;
                    Coordinate::Activation {
                        hops: 0,
                        target: Target::Capture(CaptureSlot(index as u32)),
                    }
                }
                ShapeKind::Program | ShapeKind::Code => return None,
            };
        }
        Some(coordinate)
    }

    /// Where the shape at `level` reads a path of `class`, by the class's content: the leaf
    /// binder its tree reads through, where it is one; else the first binder the shape reaches
    /// that holds a module of the class's tree, itself or at a member chain through module bodies
    /// and, where a binding gives the class's tree whole ([`named_through`](Self::named_through)),
    /// through modules retyped to a signature ([`first_reached`](Self::first_reached)). Each read
    /// through an application naming no path variable. `None` where nothing of the class is known,
    /// or no path of it is reachable.
    /// Order-free: whether a class is reachable is what the shape reaches, never which of the
    /// class's paths the walk resolved first. The search is kept per shape and class until
    /// the walk fixes another content tree; a kept answer gathers again what the search gathered.
    pub(super) fn reachable(&self, level: ChainLevel, class: PathClass) -> Option<Witness<'o>> {
        let table = &self.paths[self.table(level)];
        let of = match table.classes.get(&class) {
            Some(of) => *of,
            None => return None,
        };
        let Ok(found) = self.memoized_ref(
            |pass| &pass.reached,
            (self.chain[level].shape.segment(), class, self.fixings),
            |pass| Ok::<_, Infallible>(Missed::Keep(pass.reach(level, of))),
        );
        found
    }

    /// [`reachable`](Self::reachable)'s search for the class `of` reads, which gathers each unit
    /// whose record it found the class through.
    fn reach(&self, level: ChainLevel, of: ClassOf<'o>) -> Option<Witness<'o>> {
        if !self.locatable(of.entry) {
            return None;
        }
        let witness = |root: Root, chain: &'o [ValueSymbol]| {
            let coordinate = match root {
                Root::Binder(Binder {
                    at: BinderAt::Held(_),
                    body,
                }) => {
                    self.reaches_held(level, body).then_some(())?;
                    None
                }
                Root::Binder(binder) => Some(self.binder_coordinate(level, binder)?),
                Root::Inline { .. } => None,
            };
            Some(Witness {
                root,
                chain,
                coordinate,
                of,
            })
        };
        let identity = of.resolution.tree.identity();
        // The class names its path where it holds that path alone, and its leaf binder and chain
        // where its tree is a leaf: whichever of its paths `of` is, the witness is the class's, and
        // locating it reads the chain's text alone, so gathers nothing.
        if Resolved::class_of(of.entry.label, of.entry.through, identity).is_none() {
            let Root::Binder(_) = of.entry.root else {
                return None;
            };
            return witness(of.entry.root, of.entry.chain);
        }
        if let Tree::Leaf(Leaf::Bound { binder, chain, .. }) = of.resolution.tree
            && let Some(found) = witness(Root::Binder(binder), chain)
        {
            return Some(found);
        }
        // A module retyped to a signature is stepped through only toward a class a binding gives
        // whole; any other class read through it is no binder's to locate.
        let headers = self.named_through(of.resolution.tree);
        self.first_reached(level, identity, &mut |root, tree, tag| {
            let mut read = BumpVec::new_in(self.scratch);
            let chain = self.member_chain(tree, identity, headers, &mut read)?;
            let found = witness(root, chain)?;
            self.gather(tag);
            read.into_iter().for_each(|tag| self.gather_tag(tag));
            Some(found)
        })
    }

    /// The first of the roots the shape at `level` reaches holding a module of `identity`'s tree,
    /// itself or through a member of a module body, that `found` takes, beside its content tree
    /// and the unit that fixed it: the module binders of each shape out to the first callable or
    /// module around `level` — a block reads its encloser's — in slot order, then its parts held
    /// in place, in site order, innermost shape first, then the views `level`'s own shape writes in
    /// place, in site order, then each binder that callable or module captures, in capture order.
    /// Each is found by `identity` through the walk's own index, and read only as it is offered. So
    /// what a shape reaches costs its own text's holders, however large the program around it.
    fn first_reached<R>(
        &self,
        level: ChainLevel,
        identity: Identity,
        found: &mut dyn FnMut(Root, Tree<'o>, RanUnit) -> Option<R>,
    ) -> Option<R> {
        let first = self.chain_root(level);
        let mut at = level;
        // A view written in place is a root of its own shape alone.
        let mut views = BumpVec::new_in(self.scratch);
        loop {
            let shape = self.chain[at].shape;
            let body = shape.segment();
            for (holder, tag, tree) in self.holding_at(body, identity) {
                let binder = match holder {
                    Holder::Slot(slot) => BinderAt::Slot(slot),
                    Holder::Held(site) => BinderAt::Held(site),
                    Holder::Site(site) if at == level => {
                        views.push((site, tree, tag));
                        continue;
                    }
                    Holder::Site(_) => continue,
                };
                let binder = Binder { body, at: binder };
                if let Some(taken) = found(Root::Binder(binder), tree, tag) {
                    return Some(taken);
                }
            }
            if at == level {
                for (site, tree, tag) in views.drain(..) {
                    let statement = self.statement_holding(level, site) as u32;
                    let root = Root::Inline {
                        body,
                        site,
                        statement,
                    };
                    if let Some(taken) = found(root, tree, tag) {
                        return Some(taken);
                    }
                }
            }
            match shape.kind() {
                ShapeKind::Block if at > first => {
                    at = at
                        .outer()
                        .expect("a level past the chain's first has an outer")
                }
                ShapeKind::Callable | ShapeKind::Module => break,
                _ => return None,
            }
        }
        // Past the first callable or module, a shape reaches what it captures.
        for index in 0..self.chain[at].shape.captures().len() {
            let captured = Coordinate::Activation {
                hops: 0,
                target: Target::Capture(CaptureSlot(index as u32)),
            };
            let followed = self.follow(at, captured);
            let Some((home, slot)) = followed.landing.slot() else {
                continue;
            };
            let body = self.chain[home].shape.segment();
            let held = (self.holding.get(&(body, Holder::Slot(slot))))
                .filter(|(_, _, identities)| identities.contains(&identity))
                .map(|(tree, tag, _)| (*tree, *tag));
            if let Some((tree, tag)) = held
                && let Some(taken) = found(Root::Binder(Binder::at_slot(body, slot)), tree, tag)
            {
                // A capture tried and not taken is no read.
                self.note_entered(followed);
                return Some(taken);
            }
        }
        None
    }

    /// The member chain through which `tree`, a module binder's content tree, holds a module of
    /// `identity`'s tree: empty where it is one, else through the value members of a module body
    /// it is, as the body's own units recorded their content trees, each whose record it read
    /// pushed onto `read`, and, where `headers`, through the module members of a module retyped to
    /// a signature, as a read through the header reads them. `None` where it holds none.
    fn member_chain(
        &self,
        tree: Tree<'o>,
        identity: Identity,
        headers: bool,
        read: &mut BumpVec<'p, Tag>,
    ) -> Option<&'o [ValueSymbol]> {
        let mut chain = BumpVec::new_in(self.scratch);
        let mut seen = (BumpVec::new_in(self.scratch), BumpVec::new_in(self.scratch));
        self.member_holding(tree, identity, headers, &mut chain, &mut seen, read)
            .then(|| collect(self.lay, chain.iter().rev().copied()))
    }

    /// Whether `tree` holds a module of `identity`'s tree, itself or through a member of a module
    /// body it is or, where `headers`, of a module retyped to a signature: its member chain pushed
    /// onto `chain` innermost first where it does. A body or a header already among `seen` holds
    /// nothing more. A header is stepped through exactly where
    /// [`held_identities`](Self::held_identities) stepped through it, over the members it kept: it
    /// recorded every holder [`first_reached`](Self::first_reached) offers, so the two walks agree
    /// whatever order each takes.
    fn member_holding(
        &self,
        tree: Tree<'o>,
        identity: Identity,
        headers: bool,
        chain: &mut BumpVec<'_, ValueSymbol>,
        seen: &mut (BumpVec<'_, Segment>, BumpVec<'_, Identity>),
        read: &mut BumpVec<'p, Tag>,
    ) -> bool {
        if tree.identity() == identity {
            return true;
        }
        let body = match tree {
            Tree::Body { body, .. } => body,
            Tree::Retyped { .. } if headers && !seen.1.contains(&tree.identity()) => {
                seen.1.push(tree.identity());
                let members = self.kept(&self.retyped_members, &tree.identity());
                for (name, member) in members.into_iter().flatten() {
                    if self.member_holding(*member, identity, headers, chain, seen, read) {
                        chain.push(*name);
                        return true;
                    }
                }
                return false;
            }
            _ => return false,
        };
        if seen.0.contains(&body) {
            return false;
        }
        seen.0.push(body);
        let shape = self.shape_at(body);
        for slot in (0..shape.slots()).map(|at| Slot(at as u32)) {
            let BinderSymbol::Value(name) = shape.slot_name(slot) else {
                continue;
            };
            let Some((tag, facts)) = self.read_unit(self.shapes.slot_unit(body, slot)) else {
                continue;
            };
            let member = (facts.typed.get(body))
                .and_then(|(_, typed)| typed.givers.get(Address::Slot(slot)))
                .and_then(|(_, giver)| giver.tree());
            if let Some(member) = member
                && self.member_holding(member, identity, headers, chain, seen, read)
            {
                read.push(tag);
                chain.push(name);
                return true;
            }
        }
        false
    }

    /// The read of `class`'s variable the shape at `level` makes, as [`located`] locates one: through
    /// a path of the class whose root the shape reaches. `None` where it reaches none; a request
    /// where the walk holds no such path yet, which [`witnessed`](Self::witnessed) mints.
    ///
    /// [`located`]: Pass::located
    pub(super) fn class_variable(
        &self,
        level: ChainLevel,
        class: PathClass,
    ) -> Result<Option<crate::scope::Variable>, Unresolved> {
        let Some(witness) = self.reachable(level, class) else {
            return Ok(None);
        };
        let (label, through) = (witness.of.entry.label, witness.of.entry.through);
        let name = PathEntry::minted(witness.root, witness.chain, label, through);
        let segment = self.chain[level].shape.segment();
        let (_, resolution) =
            (self.paths[self.table(level)].at(name)).ok_or(Unresolved::Class { segment, class })?;
        // An unfilled typing mints the path but resolves nothing, as an instance site's does.
        if let Some((_, tag)) = resolution {
            self.gather(tag);
        }
        Ok(Some(crate::scope::Variable::Path {
            class,
            at: witness.coordinate,
            root: self.chain_root_segment(level),
            entry: name,
        }))
    }

    /// The path `witness` reads its class through, held in the table of the chain `level` sits
    /// on: minted where the walk holds none, resolved as the class's paths are by the unit
    /// running.
    pub(super) fn witnessed(&mut self, level: ChainLevel, witness: Witness<'o>) -> PathEntry<'o> {
        let label = witness.of.entry.label;
        let through = witness.of.entry.through;
        let entry = self.path(level, witness.root, witness.chain, label, through);
        let table = self.table(level);
        if let Some((_, Some(_))) = self.paths[table].at(entry.name) {
            return entry;
        }
        let resolution = witness.of.resolution;
        if self.unfilled || self.open.is_empty() {
            return entry;
        }
        let tag = self.innermost();
        let root = self.paths[table].root.segment();
        if let Some(held) = self.paths[table].entries.get_mut(&entry.name) {
            held.resolution = Some((resolution, tag));
        }
        self.paths[table].resolved(entry, resolution);
        self.units[tag]
            .paths
            .push(((root, entry.name), (entry, resolution)));
        entry
    }

    /// Where the shape at `level` reads the variable of `class`, which a static type there names: a
    /// path of the class whose root the shape reaches ([`witnessed`](Self::witnessed)); else the
    /// path the chain spells it by, whose root is no module binder: a record, whose field holds
    /// the module.
    pub(super) fn located_class(&mut self, level: ChainLevel, class: PathClass) -> Located {
        let root = self.chain_root_segment(level);
        let (at, entry) = match self.reachable(level, class) {
            Some(witness) => {
                let entry = self.witnessed(level, witness);
                (witness.coordinate, entry)
            }
            None => {
                let table = &self.paths[self.table(level)];
                let entry = (table.classes.get(&class))
                    .expect("a path variable a static type names is one its chain reads")
                    .entry;
                if let Some((_, Some((_, tag)))) = table.at(entry.name) {
                    self.gather(tag);
                }
                let at = match entry.root {
                    Root::Binder(binder) => self.binder_coordinate(level, binder),
                    Root::Inline { .. } => None,
                };
                (at, entry)
            }
        };
        Located::Path {
            class,
            at,
            root,
            entry: entry.name,
        }
    }

    /// Whether the application `entry` is read through names no path variable, so a shape can
    /// locate what it names.
    fn locatable(&self, entry: PathEntry<'o>) -> bool {
        let Some(through) = entry.through else {
            return true;
        };
        let mut paths = false;
        judge::read_points(
            self.types,
            self.scratch,
            through,
            Side::Above,
            &mut |variable| {
                paths |= matches!(variable, Variable::Path { .. });
                None
            },
        );
        !paths
    }

    /// `resolution`, the frontier of the unit that made it gathered.
    fn noted(&self, (resolution, tag): (Resolution<'o>, RanUnit)) -> Resolution<'o> {
        self.gather(tag);
        resolution
    }

    /// `typed`, a static type read in the shape at `level`, with each path variable no path of
    /// whose class that shape reaches read through its bounds: an end at a time, from the side it
    /// bounds.
    pub(super) fn sourced(&self, level: ChainLevel, typed: Interval) -> Interval {
        let (types, scratch) = (self.types, self.scratch);
        let mut unreached = |variable: Variable| {
            let Variable::Path { class, .. } = variable else {
                return None;
            };
            self.reachable(level, class).is_none().then(|| Interval {
                lower: KType::NEVER.into(),
                upper: KType::ANY.into(),
            })
        };
        // Only a path variable is read through, whose class no binding of a lexical name moves.
        Interval {
            lower: judge::read_points(types, scratch, typed.lower, Side::Below, &mut unreached),
            upper: judge::read_points(types, scratch, typed.upper, Side::Above, &mut unreached),
        }
    }

    /// [`sourced`](Self::sourced) over a binder's static type: a scheme as it is.
    pub(super) fn sourced_bound(&self, level: ChainLevel, bound: Bound<'o>) -> Bound<'o> {
        match bound {
            Bound::Type(typed) => Bound::Type(self.sourced(level, typed)),
            scheme => scheme,
        }
    }

    /// The signature `upper`, the static upper end of a module the root `root` names read through
    /// `chain` in the shape at `level`, applies, beside its pins and each head parameter it leaves
    /// unpinned pinned to the path through it, read through that application. `None` where `upper`
    /// is no application with a parameter unpinned, or one of its paths is out of reach.
    ///
    /// A member is read under these pins, and a value the run retypes by its fit, rooted at a
    /// binder, is typed exactly at their application ([`at_its_paths`](Self::at_its_paths)). A
    /// root `view` names is a view written in place of that tree, its paths over it. A member of a
    /// binder exact at an application, however the binder holds its module, reads its class off
    /// that application: the class is reached through the binder's header
    /// ([`reachable`](Self::reachable)).
    pub(super) fn pinned(
        &mut self,
        level: ChainLevel,
        root: Root,
        chain: &[ValueSymbol],
        upper: Parametric,
        view: Option<Tree<'o>>,
    ) -> Read<'o, Option<(KType, Pins<'p>)>> {
        let types = self.types;
        // A variable pins nothing: whatever a binding gives it, at most is right. A signature is
        // closed content, which no substitution enters.
        let (signature, pinned) = match judge::node_unless_variable(types, upper) {
            Some(TypeNode::Signature { .. }) => match judge::static_of(types, upper) {
                Some(signature) => (signature, None),
                None => return Ok(None),
            },
            Some(TypeNode::SignatureApply { signature, pins }) => (signature, Some(pins)),
            _ => return Ok(None),
        };
        let Some(schema) = crate::elaborate::schema_of(signature, types) else {
            return Ok(None);
        };
        let mut pins = BumpVec::new_in(self.scratch);
        pins.extend(pinned.iter().flat_map(|pins| pins.iter()));
        // A binder of this shape, its own unit typing it, holds its paths' class before the unit
        // records its content tree for the search to find.
        let typing = chain.is_empty()
            && matches!(root, Root::Binder(binder) if binder.body == self.chain[level].shape.segment());
        let mut changed = false;
        for (name, _) in schema.parameters.iter() {
            let parameter = BinderSymbol::Type(*name);
            if pins.iter().any(|(pin, _)| *pin == parameter) {
                continue;
            }
            let entry = self.path(level, root, chain, *name, Some(upper));
            let resolved = match view {
                Some(tree) => self.resolve_in_place(level, entry, tree),
                None => self.resolve_path(level, entry)?,
            };
            let pin = match resolved {
                Resolved::Closed(closed) => closed.into(),
                Resolved::Over(over) => over,
                // A path this shape cannot read the root of — across a quote's code — names no
                // type here.
                Resolved::Class(class) if !typing && self.reachable(level, class).is_none() => {
                    return Ok(None);
                }
                Resolved::Class(class) => types.path_variable(class, *name, KType::ANY),
            };
            pins.push((parameter, pin));
            changed = true;
        }
        Ok(changed.then_some((signature, pins)))
    }

    /// Whether [`at_its_paths`](Self::at_its_paths) may pin `typed`: it is at most `declared`, a
    /// signature or an application of one — its lower end `Never`, or the retype rule's name for
    /// what a retype to `declared` re-stamps at, which every binding closes to `Never` there. A
    /// variable is declined, not judged: whatever a binding gives it, at most is right.
    pub(super) fn pins_at_paths(&self, declared: Parametric, typed: Interval) -> bool {
        typed.upper == declared
            && (typed.lower == KType::NEVER.into()
                || judge::retyped_lower(self, self.types, typed.lower, declared))
            && matches!(
                judge::node_unless_variable(self.types, declared),
                Some(
                    TypeNode::Signature { .. }
                        | TypeNode::SignatureApply { .. }
                        | TypeNode::SignatureMeet { .. }
                )
            )
    }

    /// `typed`, the static type of a value the run retypes by its fit to `declared`, rooted at
    /// `root` through `chain` in the shape at `level`: where it is at most `declared`, a signature
    /// or an application leaving a head parameter unpinned, exactly `declared` pinned at the paths
    /// through the value ([`pinned`](Self::pinned)), since the run re-stamps the value at what its
    /// fit solves and each path reads that; `typed` otherwise. A meet is the meet of its members
    /// each so pinned, as the run's fit pins each; it stays at most itself where some member's
    /// path is out of reach.
    pub(super) fn at_its_paths(
        &mut self,
        level: ChainLevel,
        root: Root,
        chain: &[ValueSymbol],
        declared: Parametric,
        typed: Interval,
    ) -> Read<'o, Interval> {
        let types = self.types;
        if !self.pins_at_paths(declared, typed) {
            return Ok(typed);
        }
        if let Some(TypeNode::SignatureMeet { members }) =
            judge::node_unless_variable(types, declared)
        {
            let mut each = BumpVec::with_capacity_in(members.len(), self.scratch);
            for member in members.iter() {
                each.push(match self.pinned(level, root, chain, member, None)? {
                    Some((signature, pins)) => {
                        types.signature_apply(self.scratch, signature, &pins)
                    }
                    None if leaves_unpinned(self.types, member) => return Ok(typed),
                    None => member,
                });
            }
            let met = types.signature_meet(self.scratch, &each);
            return Ok(match met == declared {
                true => typed,
                false => Interval::point(met),
            });
        }
        Ok(match self.pinned(level, root, chain, declared, None)? {
            Some((signature, pins)) => {
                Interval::point(types.signature_apply(self.scratch, signature, &pins))
            }
            None => typed,
        })
    }

    /// The member `name` of the module `operand`, a part of the shape at `level` whose static upper
    /// end is `upper`: off `upper`, and where it leaves a head parameter the member names unpinned
    /// and `operand` is a name chain, under the [pins](Self::pinned) its paths give. So `m.zero`
    /// and `m.succ` read one path for `m`'s `Carrier`.
    pub(super) fn member_read(
        &mut self,
        level: ChainLevel,
        operand: &'graph ExpressionPart<'graph>,
        upper: Parametric,
        name: BinderSymbol,
    ) -> Read<'o, Option<SignatureMember>> {
        let (types, scratch) = (self.types, self.scratch);
        let member = signature_member(self, types, scratch, upper, name);
        if !matches!(
            member,
            Some(SignatureMember {
                unpinned: Some(_),
                ..
            })
        ) {
            return Ok(member);
        }
        // An operand no name chain reaches roots its paths where it is written.
        let (root, chain) = match self.name_chain(level, operand) {
            Some((binder, chain)) => (Root::Binder(binder), chain),
            None => {
                let site = self.site(level, operand);
                let statement = self.statement_holding(level, site) as u32;
                let body = self.chain[level].shape.segment();
                (
                    Root::Inline {
                        body,
                        site,
                        statement,
                    },
                    BumpVec::new_in(self.scratch),
                )
            }
        };
        Ok(match self.pinned(level, root, &chain, upper, None)? {
            Some((signature, pins)) => applied_member(types, scratch, signature, &pins, name),
            None => member,
        })
    }

    /// `typed`, the static type of the read of member `label` through `operand` in the shape at
    /// `level`, its rule having read it off the operand's static type: where that leaves a head
    /// parameter the member names unpinned, at most the member [read through its
    /// paths](Self::member_read). A module member whose type pins a parameter to a path stays as
    /// its rule read it. A module member read through a name chain of module members, retyped by
    /// its fit, is pinned at the paths through that chain and the label
    /// ([`at_its_paths`](Self::at_its_paths)); a read through a record's field or a value written
    /// in place stays as it is.
    pub(super) fn read_through_paths(
        &mut self,
        level: ChainLevel,
        operand: &'graph ExpressionPart<'graph>,
        label: BinderSymbol,
        typed: Interval,
    ) -> Read<'o, Interval> {
        let BinderSymbol::Value(name) = label else {
            return Ok(typed);
        };
        let read = self.read_off_paths(level, operand, label, typed)?;
        let Some((binder, mut chain)) = self.module_chain(level, operand) else {
            return Ok(read);
        };
        if !self.reads_a_module(level, operand, label) {
            return Ok(read);
        }
        chain.push(name);
        self.at_its_paths(level, Root::Binder(binder), &chain, read.upper, read)
    }

    /// The paths a `:!` held in place over the operand `part` of the shape at `level` is pinned
    /// at: the operand's [module chain](Self::module_chain), read through each `:!` it is itself,
    /// since a hold is see-through. `None` unless the chain's root is a module binder, the
    /// binder a binding binds.
    pub(super) fn held_chain(
        &self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Option<(Binder, BumpVec<'p, ValueSymbol>)> {
        if let super::Form::Ascribe(node, crate::knot::module::view::Ascription::Transparent) =
            super::of_part(self.chain[level].shape, part)
        {
            return self.held_chain(level, &node.parts[0].value);
        }
        let (binder, chain) = self.module_chain(level, part)?;
        self.chain_module(binder)?;
        Some((binder, chain))
    }

    /// [`name_chain`](Self::name_chain) where every step reads a module's member: the run reads a
    /// path through module members alone, never through a record's field.
    fn module_chain(
        &self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Option<(Binder, BumpVec<'p, ValueSymbol>)> {
        match super::of_part(self.chain[level].shape, part) {
            super::Form::Member {
                operand,
                label: label @ BinderSymbol::Value(name),
                ..
            } => {
                if !self.reads_a_module(level, operand, label) {
                    return None;
                }
                let (binder, mut chain) = self.module_chain(level, operand)?;
                chain.push(name);
                Some((binder, chain))
            }
            _ => self.name_chain(level, part),
        }
    }

    /// Whether reading `label` through `operand`, a part of the shape at `level`, reads a member
    /// of a module: the operand's static upper end is a signature declaring it.
    fn reads_a_module(
        &self,
        level: ChainLevel,
        operand: &'graph ExpressionPart<'graph>,
        label: BinderSymbol,
    ) -> bool {
        let Some(operand_type) = self.part_type(level, self.site(level, operand)) else {
            return false;
        };
        signature_member(self, self.types, self.scratch, operand_type.upper, label).is_some()
    }

    /// [`read_through_paths`](Self::read_through_paths)'s read of member `label` through the
    /// operand's own paths.
    fn read_off_paths(
        &mut self,
        level: ChainLevel,
        operand: &'graph ExpressionPart<'graph>,
        label: BinderSymbol,
        typed: Interval,
    ) -> Read<'o, Interval> {
        let (types, scratch) = (self.types, self.scratch);
        if self.never_arrives(&[typed.upper]) {
            return Ok(typed);
        }
        let site = self.site(level, operand);
        let Some(operand_type) = self.part_type(level, site) else {
            return Ok(typed);
        };
        let upper = operand_type.upper;
        if !matches!(
            signature_member(self, types, scratch, upper, label),
            Some(SignatureMember {
                unpinned: Some(_),
                ..
            })
        ) {
            return Ok(typed);
        }
        Ok(match self.member_read(level, operand, upper, label)? {
            // Written over names, the member's declared type is what a binding closes it to.
            Some(SignatureMember {
                declared: DeclaredType::Type(declared),
                unpinned: None,
            }) => self.arriving(&[typed.upper], under(declared)),
            _ => typed,
        })
    }

    /// The binder the name chain `part` of the shape at `level` is rooted at, beside the value
    /// members it reads through it: `m`, `m.inner`, or a part held in place and its members.
    /// `None` for any other part.
    pub(super) fn name_chain(
        &self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Option<(Binder, BumpVec<'p, ValueSymbol>)> {
        let shape = self.chain[level].shape;
        match super::of_part(shape, part) {
            super::Form::Name(name) => {
                let mention = shape.mention(shape.site(name))?;
                let (home, slot) = self.landed_slot(level, mention.coordinate)?;
                let binder = Binder::at_slot(self.chain[home].shape.segment(), slot);
                Some((binder, BumpVec::new_in(self.scratch)))
            }
            super::Form::Member {
                operand,
                label: BinderSymbol::Value(label),
                ..
            } => {
                let (binder, mut chain) = self.name_chain(level, operand)?;
                chain.push(label);
                Some((binder, chain))
            }
            // A part held in place is its own binder.
            _ => {
                let site = self.site(level, part);
                if !self.chain[level].tables.holds_part(site) {
                    return None;
                }
                let binder = Binder {
                    body: shape.segment(),
                    at: BinderAt::Held(site),
                };
                Some((binder, BumpVec::new_in(self.scratch)))
            }
        }
    }
}

/// Why a declared type read through paths that all resolved closed is concrete: each path reads a
/// closed type, so no variable is left to reach.
const CLOSED: &str = "a type over closed paths alone is closed";

fn closed_registered<'o, S: Store<'o>>(
    pass: &Pass<'_, 'o, '_, '_, '_, '_, '_, S>,
    registered: Registered<'o>,
) -> Registered<'o, KType> {
    Registered {
        shape: judge::static_declared(pass.types, registered.shape).expect(CLOSED),
        quantifier_map: registered.quantifier_map,
        parameters: registered.parameters,
        rebounds: crate::scope::Rebounds::NONE,
    }
}

impl<'p, 'o: 'p, 'x, 'graph: 'o + 'p, 'tier: 'o, 'pair, 'reg, S: Store<'o>>
    Pass<'p, 'o, 'x, 'graph, 'tier, 'pair, 'reg, S>
{
    /// Module substitution over the walk's facts: its path tables, binding nothing.
    pub(super) fn classes(&self) -> Classes<'_, 'p, 'x, 'graph, 'tier, 'pair, 'reg, Self> {
        Classes {
            types: self.types,
            scratch: self.scratch,
            shapes: self.shapes,
            facts: self,
        }
    }
}

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>> ClassFacts<'p, 'o>
    for Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    fn class_of(&self, class: PathClass) -> Option<ClassOf<'o>> {
        self.class_read(class)
    }

    fn carried(&self, _: Unknown) -> Option<KType> {
        None
    }

    /// The walk binds nothing, so a type stands as it is.
    fn rebind(&self, _: Segment, _: DeclaredType<Parametric>) -> Closed {
        Closed::Same
    }

    fn declared(&self, body: Segment, slot: Slot) -> StaticType<'o> {
        self.declared_cell(self.shape_at(body), slot)
    }

    fn signature(&self, body: Segment) -> Option<KType> {
        self.signature_of(self.shape_at(body))
    }

    /// The walk binds nothing, so it substitutes no tree.
    fn substituted(&self, _: Identity) -> Option<Tree<'o>> {
        None
    }

    fn viewed(&self, identity: Identity) -> Option<Option<Exposure<'o, 'p>>> {
        self.kept(&self.tree_memos.views, &identity)
    }

    /// The walk binds nothing, so it renames no class.
    fn file_class(&self, _: PathClass, _: ClassOf<'o>) {}
}
