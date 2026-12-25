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
//! A path through a module held at a meet is the one type the module fits every part at. Where the
//! binder's type pins parts at paths off another module, it is that module's path, read through the
//! meet with those pins open ([`met_source`](Pass::met_source)); where a module fitting the meet may
//! have no such type, the load refuses it, whichever name holds the module. A type member the
//! signature writes over a head parameter is what is written, over the parameter's path
//! ([`manifest_member`](Pass::manifest_member)).
//!
//! A path variable reaches a static type wherever the chain the reading shape sits on resolved a
//! path of its class ([`reachable`](Pass::reachable)), by the class's content alone: a binding gives
//! the class one type for every shape of the chain, whichever binder holds the module. The pass adds
//! no capture for a path, and elsewhere a static type reads the variable through its bounds. Which
//! binder holds the class is no read: a reader names the root of the path it wrote, as it resolves
//! it, and of the class its content alone, so its frontier is one whatever order the statements
//! around it are written in.

use std::convert::Infallible;

use crate::elaborate::judge;
use crate::elaborate::{SignatureMember, applied_member, signature_member};
use crate::memory::{BumpVec, collect};
use crate::parse::ExpressionPart;
use crate::scope::{
    AskRole, Binder, BinderAt, BinderPart, BodyShape, Callable, Closed, Elaboration, Identity,
    Leaf, PathEntry, PathName, Position, Reach, Registered, Resolution, Resolved, Root, Segment,
    ShapeError, ShapeKind, Site, SiteLayout, Slot, SpelledRoot, Static, StaticCallable,
    StaticRegistered, StaticType, Store, Tree, Unknown, Unresolved, Variable as Located, Visited,
    path_spelling, source_of, tree_own_types,
};
use crate::source::SourceRef;
use crate::symbols::{BinderSymbol, HeadRead, TypeSymbol, ValueSymbol};
use crate::type_lattice::{
    DeclaredType, Interval, KType, MeetMember, Parametric, PathClass, Side, TypeNode, Variable,
    substitute_paths,
};
use crate::values::Chain;

use super::super::graph::classes::{ClassFacts, ClassOf, Classes};
use super::super::graph::trees::leaves_unpinned;
use super::reads::Part;
use super::trees::Scope;
use super::{Bound, ChainLevel, Missed, Pass, under, unknown};
use crate::knot::module::view::Exposure;

mod table;
pub(super) use table::{PathTable, PathTables};

type Read<'o, T> = Result<T, ShapeError<'o>>;

/// An application's pins, by parameter.
type Pins<'p> = BumpVec<'p, (BinderSymbol, Parametric)>;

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

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// Open the path table of the chain `root` roots, empty.
    pub(super) fn open_paths(&mut self, root: &'graph BodyShape<'graph>) {
        debug_assert!(
            (self.chain.last()).is_some_and(
                |at| std::ptr::eq(at.shape(), root) && at.paths() == self.paths.next()
            ),
            "a chain's root opens its table as it is pushed"
        );
        self.paths.open(root);
    }

    /// The resolution of the path `name` of the chain `root` roots, where the walk has it, what
    /// making it gathered gathered again.
    pub(super) fn resolved_at(&self, root: Segment, name: PathName) -> Option<Resolution<'o>> {
        let (resolution, kept) = self.paths.resolution(self.paths.rooted_at(root)?, name)?;
        self.replay(kept);
        self.shaped_by(kept);
        Some(resolution)
    }

    /// The chain level of the root of the chain `level` sits on.
    pub(super) fn chain_root(&self, level: ChainLevel) -> ChainLevel {
        level
            .down_to_root()
            .find(|at| self.chain[*at].roots_chain())
            .expect("every chain has a root")
    }

    /// The path table of the chain `level` sits on.
    fn table(&self, level: ChainLevel) -> PathTable {
        self.chain[level].paths()
    }

    /// The segment of the body rooting the chain `level` sits on.
    pub(super) fn chain_root_segment(&self, level: ChainLevel) -> Segment {
        self.paths.root(self.table(level))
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
        if let Some(entry) = self.paths.entry(table, name) {
            return entry;
        }
        let entry = PathEntry {
            root,
            chain: collect(self.lay, chain.iter().copied()),
            label,
            name,
            through,
        };
        self.paths.hold(table, entry);
        entry
    }

    /// The entry the shape at `level` spells at `index` of [`BodyShape::spelled`], held from its
    /// first read on, its application read: `None` where the shape numbers it no level.
    fn spelled_entry(&mut self, level: ChainLevel, index: usize) -> Option<PathEntry<'o>> {
        let shape = self.chain[level].shape();
        let id = shape.spelled()[index].id?;
        let name = PathName::Spelled(self.shapes.path_level(shape.segment(), index).ok()?);
        let table = self.table(level);
        if self.paths.entry(table, name).is_none() {
            let entry = PathEntry {
                root: id.root,
                chain: id.chain,
                label: id.label,
                name,
                through: None,
            };
            self.paths.hold(table, entry);
        }
        self.read_through_of(level, name);
        self.paths.entry(table, name)
    }

    /// Read the application of the spelled entry `name` of the chain `level` sits on into it: its
    /// root's declared type, where it leaves the label an unpinned head parameter.
    fn read_through_of(&mut self, level: ChainLevel, name: PathName) {
        let table = self.table(level);
        let Ok(_) = self.memoized(
            |pass| pass.paths.through(table),
            name,
            |pass| {
                let entry = (pass.paths.entry(table, name)).expect("the entry is held");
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
                Ok::<_, Infallible>(Missed::Keep(through))
            },
        );
    }

    /// What the bound of the `FOR ALL` name `binder` is declared at says the value read through
    /// `chain` lies under. `None` where it is declared at no such name.
    fn bound_at(
        &self,
        level: ChainLevel,
        binder: Binder,
        chain: &[ValueSymbol],
    ) -> Option<Parametric> {
        let declared = self.declared_root(level, binder)?;
        judge::name_bound(self.types, declared)?;
        crate::elaborate::walked(self, self.types, self.scratch, declared, chain)
    }

    /// Whether `binder` is a callable's parameter whose own head reads a type member of it.
    fn head_reads_member(&self, binder: Binder) -> bool {
        let shape = self.shape_at(binder.body);
        let Some(BinderSymbol::Value(parameter)) = binder.slot().map(|slot| shape.slot_name(slot))
        else {
            return false;
        };
        (shape.head_reads().iter())
            .any(|held| held.parameter == parameter && matches!(held.read, HeadRead::Member(_)))
            && shape.kind() == ShapeKind::Callable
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

    /// The type the application `entry` is read through pins the member it reads at, which every
    /// module under that application fits it at. `None` where it is read through none, or one
    /// leaving the member open.
    fn applied_pin(&self, entry: PathEntry<'o>) -> Option<Parametric> {
        let label = BinderSymbol::Type(entry.label);
        match signature_member(self, self.types, self.scratch, entry.through?, label)? {
            SignatureMember {
                declared: DeclaredType::Type(pin),
                unpinned: None,
            } => Some(pin),
            _ => None,
        }
    }

    /// What a head declaring `binder` at a `FOR ALL` name reads its type member `label` as: what
    /// each binding of the name fits the name's bound at. `None` where it is declared at no such
    /// name.
    fn head_member(
        &self,
        level: ChainLevel,
        binder: Binder,
        label: TypeSymbol,
    ) -> Option<Parametric> {
        let declared = self.declared_root(level, binder)?;
        judge::name_bound(self.types, declared)?;
        let through = crate::elaborate::declared_through(
            self,
            self.types,
            self.scratch,
            declared,
            &[],
            label,
        )?;
        let operands = [DeclaredType::Type(declared), DeclaredType::Type(through)];
        let rule = crate::scope::Rule::PathThrough(label);
        judge::ruled_one(self, self.types, self.scratch, rule, &operands)
            .ok()
            .flatten()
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

    /// Lay at `site` the question whether the module a call gives a value of the type `held`
    /// declares `member` ([`judge::member_given`]), refusing where it does not. Whether it did.
    pub(super) fn asks_given(
        &mut self,
        level: ChainLevel,
        (site, layout): (Site, SiteLayout),
        held: Parametric,
        member: BinderSymbol,
        at: SourceRef,
    ) -> Result<bool, ShapeError<'o>> {
        let asked = judge::member_given(self, self.types, self.scratch, held, member);
        let Some(question) = asked else {
            return Ok(false);
        };
        let crate::scope::Question::Defined { operands, .. } = question else {
            return Ok(false);
        };
        let of = operands[0].as_type().unwrap_or(held);
        let refusal = ShapeError::NoMember { of, member, at };
        let rigid = judge::rigid(&*self, self.types, self.scratch, &question);
        let mut chain = self.refusals(level, site, layout);
        chain.refuses(
            |refusal| AskRole::Defined { refusal },
            question,
            rigid,
            refusal,
        )?;
        self.lay_refusals(chain);
        Ok(true)
    }

    /// The type the load shows of the module a path reads through `chain` off what `binder` holds:
    /// read off the [declared type](Self::declared_root), else off the upper end of the static
    /// type. A module held at `Module` is read off the static type, which names what it carries.
    fn path_held(
        &self,
        level: ChainLevel,
        binder: Binder,
        chain: &[ValueSymbol],
    ) -> Option<Parametric> {
        let walked = |root| crate::elaborate::walked(self, self.types, self.scratch, root, chain);
        let (declared, held) = (
            self.declared_root(level, binder),
            self.held_root(level, binder),
        );
        (declared
            .and_then(walked)
            .filter(|held| *held != KType::EMPTY_SIGNATURE.into()))
        .or_else(|| held.and_then(walked))
        .or_else(|| judge::held_through(self, self.types, self.scratch, held?, chain))
        .or_else(|| walked(judge::stepped_from(self.types, self.scratch, held?)))
    }

    /// The upper end of the static type of the value `binder` holds, read from the shape at
    /// `level`: for a module binder the name of what it carries.
    fn held_root(&self, level: ChainLevel, binder: Binder) -> Option<Parametric> {
        let home = level
            .down_to(self.chain_root(level))
            .find(|at| self.chain[*at].shape().segment() == binder.body)?;
        match self.binder_at(home, binder.slot()?) {
            Bound::Type(typed) => Some(judge::arriving(self, self.types, typed.upper)),
            Bound::Scheme(..) => None,
        }
    }

    /// The application the binder at `slot` of `body`, a shape on the chain of `level`, is
    /// exactly: a signature or an application of one pinning every head parameter. `None` for any
    /// other static type.
    fn exact_root(&self, level: ChainLevel, body: Segment, slot: Slot) -> Option<Parametric> {
        let first = self.chain_root(level);
        let home = level
            .down_to(first)
            .find(|at| self.chain[*at].shape().segment() == body)?;
        let Bound::Type(typed) = self.binder_at(home, slot) else {
            return None;
        };
        // A record's or a newtype's fields are read through what they are declared at.
        let node = judge::node_unless_variable(self.types, typed.upper);
        if let Some(TypeNode::Record { .. } | TypeNode::SetMember { .. }) = node {
            return Some(typed.upper);
        }
        // A module the body declares is read at the signature it declares.
        if let Some(judge::Declared::Signature { .. }) =
            judge::declared(self, self.types, typed.upper)
        {
            return Some(typed.upper);
        }
        let application = matches!(
            node,
            Some(TypeNode::Signature { .. } | TypeNode::SignatureApply { .. })
        );
        // Not spelled as one type, it is no application's point (widens).
        judge::spelled_point(typed)
            .filter(|point| application && !leaves_unpinned(self.types, *point))
    }

    /// Resolve the path `shape`'s spelling at `index` of [`BodyShape::spelled`] names, the shape at
    /// `level`, and record where the shape reads it for the run: step one of a unit.
    pub(super) fn resolve_spelled(&mut self, level: ChainLevel, index: usize) -> Read<'o, ()> {
        let shape = self.chain[level].shape();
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
            && let Some(declared) =
                (self.declared_root(level, binder)).or_else(|| self.held_meet(level, entry))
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
        let (resolved, open) = self.resolve_path(level, entry)?;
        // A path whose root holds, at every run, a signature declaring no such member has none at
        // any run: the load refuses it, as it refuses a value member read of one.
        // One whose root a binding gives is refused where the binding gives a module lacking it,
        // as the walk words it here: a stored question module substitution answers.
        let table = self.table(level);
        let mut lacks = self.paths.lacks(table, entry.name);
        let known = |owner| judge::node_unless_variable(self.types, owner).is_some();
        // One through a value whose type is no module's, or some signature of whose type declares
        // no such member, may have none.
        if !lacks.is_some_and(known)
            && let Root::Binder(binder) = entry.root
            && let Some(held) = self.path_held(level, binder, entry.chain)
            && let field = BinderSymbol::Type(entry.label)
            && let Some(owner) = judge::path_owner(self, self.types, self.scratch, held, field)
        {
            let site = shape.site(spelled.part);
            let statement = &shape.body()[spelled.statement as usize];
            let at = source_of(shape, statement, site).unwrap_or(statement.source);
            if judge::may_lack_type(self, self.types, self.scratch, held, field) {
                return Err(self.may_lack(owner, field, at));
            }
            // A module the call gives is asked for the member there.
            if self.asks_given(level, (site, SiteLayout::Application), held, field, at)? {
                lacks = None;
            }
        }
        if let Some(owner) = lacks {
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
                // Whatever module the root holds, its bound declares the member.
                (None, _)
                    if judge::bound_declares(
                        self,
                        self.types,
                        self.scratch,
                        owner,
                        BinderSymbol::Type(entry.label),
                    ) || self.chain_declares(level, entry) => {}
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
        match (resolved, open) {
            (Resolved::Class(_), Some(at)) if !declaring => Err(ShapeError::OpenPathInType { at }),
            _ => Ok(()),
        }
    }

    /// Resolve the path a reader asked for, `asked`, through step one's door: refused where that
    /// leaves it unresolved — a path met while it is itself being resolved — so each request
    /// either resolves one more path or ends the typing.
    pub(super) fn resolve_asked(&mut self, asked: Unresolved) -> Read<'o, ()> {
        let Unresolved { segment, index } = asked;
        let index = index as usize;
        let level = (self.chain)
            .position_from_innermost(|at| at.shape().segment() == segment)
            .expect("a walk's reader reads a shape on the walk's chain");
        self.resolve_spelled(level, index)?;
        let shape = self.chain[level].shape();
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
    /// now where the walk has not: a path's root written in place is typed in that shape. Beside it,
    /// where that root is written, where this call resolved it.
    pub(super) fn resolve_path(
        &mut self,
        level: ChainLevel,
        entry: PathEntry<'o>,
    ) -> Read<'o, (Resolved, Option<SourceRef>)> {
        let table = self.table(level);
        if let Some((resolution, kept)) = self.paths.resolution(table, entry.name)
            && self.stands(kept)
        {
            return Ok((resolution.resolved, None));
        }
        // A path met while it is being resolved stands for itself.
        if self.paths.resolving(table, entry.name) {
            let own = Resolved::own_class(self.paths.root(table), entry.name);
            return Ok((Resolved::Class(own), None));
        }
        // What resolving it gathers is kept apart, as a memo's miss is: a later reader of the path
        // waits on that alone, not on all the unit that resolved it first waited on.
        self.units.open_miss();
        let resolution = PathTables::within(
            self,
            |pass| &mut pass.paths,
            (table, entry.name),
            |pass| pass.resolve_entry(level, entry),
        );
        let (resolution, at, lacks, entry) = match resolution {
            Ok(resolution) => resolution,
            Err(error) => {
                self.units.pass_miss();
                return Err(error);
            }
        };
        self.settle(level, entry, resolution, lacks);
        Ok((resolution.resolved, at))
    }

    /// End the miss begun last, in which `entry`, a path of the chain `level` sits on, resolved to
    /// `resolution`, its root lacking its member in `lacks`.
    fn settle(
        &mut self,
        level: ChainLevel,
        entry: PathEntry<'o>,
        resolution: Resolution<'o>,
        lacks: Option<Parametric>,
    ) {
        let table = self.table(level);
        let kept = self.units.close_miss(self.lay, &*self);
        (self.paths).settle(table, entry, (resolution, kept), lacks);
        (self.units).resolved(self.paths.root(table), entry, resolution);
    }

    /// What `entry`, a path rooted at the view written in place whose tree is `tree`, resolves
    /// to: its class over that tree, settled now where the walk has not, beside the names the tree
    /// reads. Resolving it as any other root would type the view again.
    fn resolve_in_place(
        &mut self,
        level: ChainLevel,
        entry: PathEntry<'o>,
        tree: Tree<'o>,
    ) -> Resolved {
        let table = self.table(level);
        if let Some((resolution, kept)) = self.paths.resolution(table, entry.name)
            && self.stands(kept)
        {
            return resolution.resolved;
        }
        self.units.open_miss();
        self.note_named_of(tree);
        let resolved = Resolved::Class(self.class_of(level, entry, tree));
        let resolution = Resolution { tree, resolved };
        self.settle(level, entry, resolution, None);
        resolved
    }

    /// `entry`'s resolution, read from `level`, beside where its root is written where it is
    /// written in place, and the signature its root lacks the member in.
    fn resolve_entry(
        &mut self,
        level: ChainLevel,
        entry: PathEntry<'o>,
    ) -> Read<
        'o,
        (
            Resolution<'o>,
            Option<SourceRef>,
            Option<Parametric>,
            PathEntry<'o>,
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
                        entry,
                    ));
                }
            },
            Root::Inline {
                body,
                site,
                statement,
            } => {
                let shape = self.chain[level].shape();
                debug_assert_eq!(body, shape.segment(), "an inline root is its shape's own");
                let statement = statement as usize;
                let (node, part) = (&shape.body()[statement], shape.part_at(site));
                let typed = match self.part_type(level, site) {
                    Some(typed) => typed,
                    None => self.part(level, part)?,
                };
                let tree = self.tree(level, part)?;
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
        let entry = PathEntry {
            through: entry
                .through
                .or_else(|| self.signed_through(level, tree, entry.label))
                .or_else(|| self.signed_at(level, entry, tree)),
            ..entry
        };
        if let Some(written) = self.manifest_member(level, entry)? {
            // The parameter's path is spelled by its own name, so it is a type over names here.
            let resolved = (judge::static_of(types, written))
                .map_or(Resolved::Over(written), Resolved::Closed);
            return Ok((Resolution { tree, resolved }, at, None, entry));
        }
        if let Some(source) = self.met_source(level, entry) {
            let resolved = self.resolve_path(level, source)?.0;
            return Ok((Resolution { tree, resolved }, at, None, entry));
        }
        // A member the callable's own head reads is the name its head reads it by.
        if let Root::Binder(binder) = entry.root
            && entry.chain.is_empty()
            && self.head_reads(binder, entry.label)
            && let Some(named) = self.head_member(level, binder, entry.label)
        {
            let resolved = Resolved::Over(named);
            return Ok((Resolution { tree, resolved }, at, None, entry));
        }
        // A member the name's bound declares at one type is that type at every binding.
        if entry.through.is_none()
            && let Root::Binder(binder) = entry.root
            && let Some(bound) = self.bound_at(level, binder, entry.chain)
            && let Some(SignatureMember {
                declared: DeclaredType::Type(fixed),
                unpinned: None,
            }) = signature_member(
                self,
                types,
                self.scratch,
                bound,
                BinderSymbol::Type(entry.label),
            )
            && let Some(fixed) = judge::static_of(types, fixed)
        {
            let resolved = Resolved::Closed(fixed);
            return Ok((Resolution { tree, resolved }, at, None, entry));
        }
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
                // A pin over names is that type at every run, which a binding closes.
                Err(lacks) if let Some(pin) = self.applied_pin(entry) => {
                    let resolved = match judge::static_of(types, pin) {
                        Some(closed) => Resolved::Closed(closed),
                        None => Resolved::Over(pin),
                    };
                    (resolved, lacks, tree)
                }
                Err(lacks) => {
                    // A path whose tree holds a leaf no binder names is read through its root
                    // binder, as a parameter's is: a binding of the root gives it whole. So is
                    // one off a tree reading no name whose module the load does not know exactly —
                    // a body over a call returning a union, a view of a functor's body — which no
                    // binding of names would close: the run binds the root at its statement, its
                    // carried module the path's.
                    let tree = match entry.root {
                        Root::Binder(binder)
                            if matches!(tree.identity(), Identity::Unnamed(_))
                                || held.is_none() && view.is_none() && nameless(types, tree) =>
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
        // A path left open off a tree no binding of names gives whole, or off a body typed over
        // what it captures, which shows no signature closed whatever a binding substitutes: the
        // frame reads it off what its root holds.
        if let (Root::Binder(binder), Resolved::Class(_) | Resolved::Over(_)) =
            (entry.root, resolved)
            && !self.shows_by_names(tree)
        {
            self.note_named_unknown(binder.unknown());
        }
        Ok((Resolution { tree, resolved }, at, lacks, entry))
    }

    /// The application the module of content tree `tree` carries, as the shape at `level` reads it,
    /// or a meet of them, where a signature of it names `label` a head parameter: a header's, a
    /// callable's parameter's declared one, or the one any other binder's value is at most. Its own
    /// type member `label` is what it fits that application at, so a path reading the member off it
    /// is one class with a path read through the application.
    fn signed_through(
        &self,
        level: ChainLevel,
        tree: Tree<'o>,
        label: TypeSymbol,
    ) -> Option<Parametric> {
        let (carried, chain) = match tree {
            Tree::Retyped { carried, .. } => (carried, &[][..]),
            Tree::Leaf(Leaf::Bound {
                binder,
                chain,
                within: None,
                ..
            }) => {
                let slot = binder.slot()?;
                let shape = self.shape_at(binder.body);
                let parameter = shape.kind() == ShapeKind::Callable
                    && shape.position_of(slot) == Position::PARAMETER;
                let declared = match parameter {
                    true => self.declared_root(level, binder)?,
                    false => self.held_at_most(level, binder.body, slot)?,
                };
                (declared, chain)
            }
            _ => return None,
        };
        let signed = crate::elaborate::declared_through(
            self,
            self.types,
            self.scratch,
            carried,
            chain,
            label,
        )?;
        Some(signed)
    }

    /// Whether `open` is the application of `signature` at `pins` with some pins left out, each a
    /// path off the module `of` reads, through `open` itself.
    fn opens(
        &self,
        (signature, pins): (KType, crate::type_lattice::Record<'_, Parametric>),
        open: Parametric,
        of: &ClassOf<'o>,
    ) -> bool {
        let types = self.types;
        let kept = match judge::node_unless_variable(types, open) {
            Some(TypeNode::Signature { .. }) if open == signature.into() => None,
            Some(TypeNode::SignatureApply {
                signature: held,
                pins,
            }) if held == signature => Some(pins),
            _ => return false,
        };
        let identity = of.resolution.tree.identity();
        pins.iter().all(
            |(name, pin)| match kept.and_then(|kept| kept.get(name.symbol())) {
                Some(kept) => kept == pin,
                None => judge::path_class(types, pin)
                    .and_then(|class| self.class_read(class))
                    .is_some_and(|read| {
                        read.entry.through == Some(open)
                            && read.resolution.tree.identity() == identity
                    }),
            },
        )
    }

    /// The type a path off the module an unannotated binder holds is read through: what the binder
    /// is held at, with each pin at another module's paths left open
    /// ([`met_source`](Self::met_source)). `None` where the path reads through a member first.
    fn held_meet(&mut self, level: ChainLevel, entry: PathEntry<'o>) -> Option<Parametric> {
        let Root::Binder(binder) = entry.root else {
            return None;
        };
        let slot = binder.slot().filter(|_| entry.chain.is_empty())?;
        let held = self.held_at_most(level, binder.body, slot)?;
        let through = Some(held);
        match self.met_source(level, PathEntry { through, ..entry }) {
            Some(source) => source.through,
            None => through,
        }
    }

    /// The type member `entry` reads, where the signature its module is held at writes it over a
    /// head parameter: what is written, over the paths off the module, since every
    /// module fitting the signature declares the member at just that type. `None` for any other
    /// path.
    fn manifest_member(
        &mut self,
        level: ChainLevel,
        entry: PathEntry<'o>,
    ) -> Read<'o, Option<Parametric>> {
        let (types, scratch) = (self.types, self.scratch);
        let (None, Root::Binder(binder)) = (entry.through, entry.root) else {
            return Ok(None);
        };
        let label = BinderSymbol::Type(entry.label);
        let held = (self.declared_root(level, binder))
            .and_then(|root| crate::elaborate::walked(self, types, scratch, root, entry.chain))
            .filter(|held| self.applies(*held));
        let open = held.filter(|held| {
            signature_member(self, types, scratch, *held, label).is_some_and(|member| {
                (member.declared.as_type()).is_none_or(|ty| judge::static_of(types, ty).is_none())
            })
        });
        let Some(held) = open else {
            return Ok(None);
        };
        let member = match self.pinned(level, entry.root, entry.chain, (held, Some(held)), None)? {
            Some((signature, pins)) => applied_member(types, scratch, signature, &pins, label),
            None => signature_member(self, types, scratch, held, label),
        };
        Ok(member
            .filter(|member| member.unpinned.is_none())
            .and_then(|member| member.declared.as_type()))
    }

    /// The path `entry` reads the member of, where it is read through a meet with a part pinned at a
    /// path off one module through that part: the member read off that module through the meet with
    /// each such pin left open, since a module so pinned fits the open meet where that module does.
    /// `None` for any other path.
    fn met_source(&mut self, level: ChainLevel, entry: PathEntry<'o>) -> Option<PathEntry<'o>> {
        let types = self.types;
        let label = BinderSymbol::Type(entry.label);
        let TypeNode::SignatureMeet { members } =
            judge::node_unless_variable(types, entry.through?)?
        else {
            return None;
        };
        let mut source: Option<ClassOf<'o>> = None;
        let mut parts = BumpVec::new_in(self.scratch);
        for part in members.iter() {
            let pinned = match judge::node_unless_variable(types, part)? {
                TypeNode::SignatureApply { signature, pins } => {
                    pins.get(label.symbol()).map(|pin| (signature, pins, pin))
                }
                _ => None,
            };
            let Some((signature, pins, pin)) = pinned else {
                // A part leaving the label open may fit the module at another type.
                if signature_member(self, types, self.scratch, part, label).is_some() {
                    return None;
                }
                parts.push(part);
                continue;
            };
            // A pin that is no path off a module through this part stays, read beside the rest.
            let own = (judge::path_class(types, pin))
                .and_then(|class| self.class_read(class))
                .and_then(|of| Some((of, of.entry.through?)))
                .filter(|(of, open)| self.opens((signature, pins), *open, of));
            let Some((of, open)) = own else {
                parts.push(part);
                continue;
            };
            let identity = of.resolution.tree.identity();
            let one = source.is_none_or(|first| first.resolution.tree.identity() == identity);
            if !one || matches!(identity, Identity::Unnamed(_)) {
                return None;
            }
            source = Some(of);
            parts.push(open);
        }
        let of = source.filter(|of| matches!(of.entry.root, Root::Binder(_)))?;
        let through = types.signature_meet(self.scratch, &parts);
        Some(self.path(
            level,
            of.entry.root,
            of.entry.chain,
            entry.label,
            Some(through),
        ))
    }

    /// [`signed_through`](Self::signed_through) read off what the root of `entry` holds, for a tree
    /// that shows none: a view a callee built, read as a member. One the root itself holds, or
    /// whose view the tree shows, is read at its own carriers.
    fn signed_at(
        &self,
        level: ChainLevel,
        entry: PathEntry<'o>,
        tree: Tree<'o>,
    ) -> Option<Parametric> {
        let Root::Binder(binder) = entry.root else {
            return None;
        };
        if entry.chain.is_empty() || matches!(tree.bare(), Tree::View { .. }) {
            return None;
        }
        let held = self.held_at_most(level, binder.body, binder.slot()?)?;
        let signed = crate::elaborate::declared_through(
            self,
            self.types,
            self.scratch,
            held,
            entry.chain,
            entry.label,
        )?;
        self.applies(signed).then_some(signed)
    }

    /// The type any value of the binder at `slot` of `body`, a shape on the chain of `level`, is at
    /// most.
    fn held_at_most(&self, level: ChainLevel, body: Segment, slot: Slot) -> Option<Parametric> {
        let first = self.chain_root(level);
        let home = level
            .down_to(first)
            .find(|at| self.chain[*at].shape().segment() == body)?;
        match self.binder_at(home, slot) {
            Bound::Type(typed) => Some(self.at_most(typed).upper),
            Bound::Scheme(..) => None,
        }
    }

    /// Whether what the root of `entry` is held at declares the label of `entry` on the module it
    /// reads through its chain.
    fn chain_declares(&self, level: ChainLevel, entry: PathEntry<'o>) -> bool {
        let (types, scratch) = (self.types, self.scratch);
        let declares = |binder: Binder| {
            let held = self.held_at_most(level, binder.body, binder.slot()?)?;
            let module = crate::elaborate::walked(self, types, scratch, held, entry.chain)?;
            let module = self.at_most(under(module)).upper;
            signature_member(
                self,
                types,
                scratch,
                module,
                BinderSymbol::Type(entry.label),
            )
        };
        match entry.root {
            Root::Binder(binder) if !entry.chain.is_empty() => declares(binder).is_some(),
            _ => false,
        }
    }

    /// Whether a binding of the names `tree` reads gives a module whose signature it shows: under
    /// any headers, a binder of the run being typed shows what the binding binds it to, and a body
    /// its own signature, where the load typed that closed. A member of what a binder holds is not
    /// shown so: the binder's type may leave the member's signature open. A view's root is named
    /// already
    /// ([`binder_root`](Self::binder_root)).
    fn shows_by_names(&self, tree: Tree<'o>) -> bool {
        let mut bare = tree;
        while let Tree::Retyped { source, .. } = bare {
            bare = *source;
        }
        match bare {
            Tree::Body { body, .. } => {
                self.signature_of(self.shape_at(body)).is_some() && self.named_through(tree)
            }
            Tree::Leaf(Leaf::Bound {
                chain,
                within: None,
                ..
            }) => chain.is_empty() && self.named_through(tree),
            _ => tree.closed(),
        }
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
            .find(|at| self.chain[*at].shape().segment() == binder.body)
        else {
            return Ok(None);
        };
        let shape = self.chain[home].shape();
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
                // read off — save a view's, whose carriers the run mints: its root is named. So
                // is a body's that shows none, where a path reads it (`resolve_entry`).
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
            (true, BinderAt::Slot(slot)) => self.chain[home].tables().binder_ungathered(slot),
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

    /// Hand `each` every name the content of `class` reads through: the binder a leaf class reads,
    /// or the names its tree does ([`content_names`](Self::content_names)). The unknowns a binding
    /// writes into the class's variable. The root of no path of the class is among them: the reader
    /// noted its own path's as it resolved it.
    pub(super) fn class_binders(
        &self,
        class: PathClass,
        visited: &mut Visited<'_>,
        each: &mut dyn FnMut(Unknown),
    ) {
        if let Some(unknown) = self.class_binder(class) {
            return each(unknown);
        }
        if let Some(of) = self.class_read(class) {
            self.content_names(of.resolution.tree, visited, each);
        }
    }

    /// Hand `each` the binder holding each call leaf in `tree` ([`Leaf::Call`]), which the run
    /// binds where no answer selects.
    pub(super) fn call_holders(&self, tree: &Tree<'o>, each: &mut dyn FnMut(Unknown)) {
        tree.reach(|tree| match tree {
            _ if tree.closed() => Reach::Skip,
            Tree::Leaf(Leaf::Call {
                holder: Some(holder),
                ..
            }) => {
                each(holder.unknown());
                Reach::Enter
            }
            _ => Reach::Enter,
        });
    }

    /// Hand `each` the unknowns the types the choice of each call leaf in `tree` is judged over are
    /// written over, a binding of which may select.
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
            if let Tree::Leaf(Leaf::Call { call, .. }) = tree {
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

    /// The bound the signature the paths of `class` are read through puts on the head parameter
    /// `label` they read: `None` for a module's own type member.
    pub(super) fn path_bound(&self, class: PathClass, label: TypeSymbol) -> Option<Parametric> {
        let through = self.path_through(class)?;
        crate::scope::head_bound(self.types, through, label).map(Parametric::from)
    }

    /// The bound the signature an opaque view shows puts on the head parameter `label`, where the
    /// paths of `class` are read off the view. The carrier it hides lies outside that bound.
    pub(super) fn sealed_bound(&self, class: PathClass, label: TypeSymbol) -> Option<Parametric> {
        let Tree::View { application, .. } = self.class_read(class)?.resolution.tree else {
            return None;
        };
        crate::scope::head_bound(self.types, application, label).map(Parametric::from)
    }

    /// The signature the paths of `class` are read through: `None` for a module's own type member.
    pub(super) fn path_through(&self, class: PathClass) -> Option<Parametric> {
        self.class_read(class)?.entry.through
    }

    /// Whether the paths of `class` are read off a tree of `identity`.
    pub(super) fn class_reads_tree(&self, class: PathClass, identity: Identity) -> bool {
        self.class_identity(class) == Some(identity)
    }

    /// The identity of the tree the paths of `class` are read off.
    pub(super) fn class_identity(&self, class: PathClass) -> Option<Identity> {
        (self.class_read(class)).map(|of| of.resolution.tree.identity())
    }

    /// Whether `ty`, where it is a path, is one off a binder's value the load knows only by its
    /// signature, never one off a module built in the text. True for any other type.
    pub(super) fn reads_a_parameter(&self, ty: Parametric) -> bool {
        let class = judge::path_class(self.types, ty).and_then(|class| self.class_read(class));
        class.is_none_or(|of| {
            let mut tree = of.resolution.tree;
            // A module ascribed a type is read off the module under it.
            while let Tree::Retyped { source: under, .. }
            | Tree::View {
                underlying: under, ..
            } = tree
            {
                tree = *under;
            }
            matches!(tree, Tree::Leaf(Leaf::Bound { .. }))
        })
    }

    /// What `class` reads, where an open table holds one of its paths. Marks nothing.
    pub(super) fn class_read(&self, class: PathClass) -> Option<ClassOf<'o>> {
        self.paths.class_read(class)
    }

    /// `entry`'s class: the paths read at its label, through its application, off a tree of
    /// `tree`'s identity. A tree holding a leaf no binder names is like no other, so its path is
    /// alone in its class.
    fn class_of(&self, level: ChainLevel, entry: PathEntry<'o>, tree: Tree<'o>) -> PathClass {
        Resolved::class_of(entry.label, entry.through, tree.identity())
            .unwrap_or_else(|| Resolved::own_class(self.chain_root_segment(level), entry.name))
    }

    /// What the path variable of `class`, read through the path `entry` of the chain `root` roots,
    /// reads as in this walk, where that path is resolved. One still its own class's reads nothing
    /// past the class, whose names its reader noted: which of the class's paths `entry` is, and so
    /// what resolving it gathered, turns on the order the class's paths were resolved in.
    fn path_point(&self, class: PathClass, root: Segment, entry: PathName) -> Option<Resolved> {
        let (resolution, kept) = self.paths.resolution(self.paths.rooted_at(root)?, entry)?;
        if !matches!(resolution.resolved, Resolved::Class(now) if now == class) {
            self.replay(kept);
        }
        self.shaped_by(kept);
        Some(resolution.resolved)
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
                points.push((class, self.path_point(class, root, entry)?));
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
            Located::Path { class, root, entry } => match self.path_point(class, root, entry) {
                Some(Resolved::Class(class)) => self.reachable(level, class),
                Some(Resolved::Closed(_) | Resolved::Over(_)) => true,
                // An unresolved path reads as unknown.
                None => true,
            },
        })
    }

    /// The variable of `class`, which a static type in the shape at `level` names, read through the
    /// path the class's recipe is: whichever of its paths that is, the class reads alike.
    pub(super) fn located_class(&self, level: ChainLevel, class: PathClass) -> Located {
        let of = (self.paths.class(self.table(level), class))
            .expect("a path variable a static type names is one its chain reads");
        Located::Path {
            class,
            root: self.chain_root_segment(level),
            entry: of.entry.name,
        }
    }

    /// Whether the chain the shape at `level` sits on resolved a path of `class`: any shape of the
    /// chain names the class then, and a binding gives it one type for them all.
    pub(super) fn reachable(&self, level: ChainLevel, class: PathClass) -> bool {
        self.paths.class(self.table(level), class).is_some()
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
            (!self.reachable(level, class)).then(|| Interval {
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
    /// unpinned pinned to the path through it, read through `through`: that application, or, for a
    /// view, whose own type members are its carriers, none. `None` where `upper`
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
        (upper, through): (Parametric, Option<Parametric>),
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
        let typing = matches!(root, Root::Binder(binder) if binder.body == self.chain[level].shape().segment());
        let mut changed = false;
        for (name, _) in schema.parameters.iter() {
            let parameter = BinderSymbol::Type(*name);
            if pins.iter().any(|(pin, _)| *pin == parameter) {
                continue;
            }
            let entry = self.path(level, root, chain, *name, through);
            let resolved = match view {
                Some(tree) => self.resolve_in_place(level, entry, tree),
                None => self.resolve_path(level, entry)?.0,
            };
            let pin = match resolved {
                Resolved::Closed(closed) => closed.into(),
                Resolved::Over(over) => over,
                // A path this shape cannot read the root of — across a quote's code — names no
                // type here.
                Resolved::Class(class) if !typing && !self.reachable(level, class) => {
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
            && (self.applies(declared) || {
                let mut each = true;
                judge::each_met(self, self.types, declared, &mut |part| {
                    each &= self.applies(part);
                }) && each
            })
    }

    /// Whether `ty` is a signature or an application of one.
    fn applies(&self, ty: Parametric) -> bool {
        matches!(
            judge::node_unless_variable(self.types, ty),
            Some(TypeNode::Signature { .. } | TypeNode::SignatureApply { .. })
        )
    }

    /// `typed`, the static type of a value the run retypes by its fit to `declared`, rooted at
    /// `root` through `chain` in the shape at `level`: where it is at most `declared`, a signature
    /// or an application leaving a head parameter unpinned, exactly `declared` pinned at the paths
    /// through the value ([`pinned`](Self::pinned)), since the run re-stamps the value at what its
    /// fit solves and each path reads that; `typed` otherwise. A meet, formed or left to a binding,
    /// is the meet of its parts each so pinned, as the run's fit pins each; it stays at most itself
    /// where some part's path is out of reach.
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
        if let Some(met) = self.met_at_its_paths(level, root, chain, declared)? {
            return Ok(match met == declared {
                true => typed,
                false => Interval::point(met),
            });
        }
        Ok(
            match self.pinned(level, root, chain, (declared, Some(declared)), None)? {
                Some((signature, pins)) => {
                    Interval::point(types.signature_apply(self.scratch, signature, &pins))
                }
                None => typed,
            },
        )
    }

    /// `declared`, a meet of signatures the value rooted at `root` through `chain` in the shape at
    /// `level` is held at, with each part pinned at the paths through the value
    /// ([`pinned`](Self::pinned)): `declared` itself where some part's path is out of reach, and
    /// `None` where it is no meet.
    fn met_at_its_paths(
        &mut self,
        level: ChainLevel,
        root: Root,
        chain: &[ValueSymbol],
        declared: Parametric,
    ) -> Read<'o, Option<Parametric>> {
        let types = self.types;
        let mut parts = BumpVec::new_in(self.scratch);
        if !judge::each_met(self, types, declared, &mut |part| parts.push(part)) {
            return Ok(None);
        }
        for part in parts.iter_mut() {
            *part = match self.pinned(level, root, chain, (*part, Some(*part)), None)? {
                Some((signature, pins)) => types.signature_apply(self.scratch, signature, &pins),
                None if leaves_unpinned(self.types, *part) => return Ok(Some(declared)),
                None => *part,
            };
        }
        // A formed meet stays one, whose members the load reads; one a binding meets is met by
        // its rule, which joins two parts the binding pins alike.
        Ok(Some(match judge::node_unless_variable(types, declared) {
            Some(TypeNode::SignatureMeet { .. }) => types.signature_meet(self.scratch, &parts),
            _ => {
                let mut met = parts[0];
                for part in &parts[1..] {
                    let Ok(both) = judge::met(self, types, self.scratch, met, *part);
                    met = both;
                }
                met
            }
        }))
    }

    /// The member `name` of the module `operand`, a part of the shape at `level` whose static upper
    /// end is `upper`: off `upper`, and where it leaves a head parameter the member names unpinned
    /// and `operand` is a name chain, under the [pins](Self::pinned) its paths give, a meet's part
    /// by part. So `m.zero`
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
        // A meet leaving a parameter the member names unpinned declares it at no one type.
        let meets = member.is_none() && judge::each_met(self, types, upper, &mut |_| {});
        if !meets && member.is_none_or(|member| member.unpinned.is_none()) {
            return Ok(member);
        }
        // An operand no name chain reaches roots its paths where it is written.
        let (root, chain) = match self.name_chain(level, operand) {
            Some((binder, chain)) => (Root::Binder(binder), chain),
            None => {
                let site = self.site(level, operand);
                let statement = self.statement_holding(level, site) as u32;
                let body = self.chain[level].shape().segment();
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
        if meets {
            let met = self.met_at_its_paths(level, root, &chain, upper)?;
            return Ok(met.and_then(|met| signature_member(self, types, scratch, met, name)));
        }
        Ok(
            match self.pinned(level, root, &chain, (upper, Some(upper)), None)? {
                Some((signature, pins)) => applied_member(types, scratch, signature, &pins, name),
                None => member,
            },
        )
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
        let Some((binder, mut chain)) = self.name_chain(level, operand) else {
            return Ok(read);
        };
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
            super::of_part(self.chain[level].shape(), part)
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
        match super::of_part(self.chain[level].shape(), part) {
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
        // A module at a `FOR ALL` name is read through the name's bound, at its own path: two
        // modules at one name may each fit the bound at a type of their own. Not where the
        // callable's head reads the member, which names it by the name's own member.
        let upper = self.at_most(operand_type).upper;
        let bound = self.name_chain(level, operand).and_then(|(binder, chain)| {
            match chain.is_empty() && self.head_reads_member(binder) {
                true => None,
                false => self.bound_at(level, binder, &chain),
            }
        });
        let named = bound.is_some() || judge::name_bound(types, upper).is_some();
        let upper = bound.unwrap_or(upper);
        let bound = judge::module_bound(self, types, upper);
        let fits = named || bound.is_some();
        let upper = bound.unwrap_or(upper);
        let member = signature_member(self, types, scratch, upper, label);
        let declared = member.and_then(|member| member.declared.as_type());
        // A module at a name or a carrier only fits its bound. A member it may declare quantified is
        // unknown until a call gives a carrier's module, and a module that may hold one is read at
        // the name its rule gives it.
        if fits
            && let BinderSymbol::Value(name) = label
            && declared.is_some_and(|ty| judge::may_be_quantified(self, types, scratch, ty, true))
        {
            let quantified = declared
                .is_some_and(|ty| judge::may_be_quantified(self, types, scratch, ty, false));
            if quantified && named {
                return Ok(self.arriving(&[typed.upper], unknown()));
            }
            let operands = [DeclaredType::Type(operand_type.upper)];
            let rule = crate::scope::Rule::SignatureValue(name);
            return Ok(
                match judge::ruled_one(self, types, scratch, rule, &operands) {
                    Ok(Some(read)) => self.arriving(&[typed.upper], under(read)),
                    _ => typed,
                },
            );
        }
        // The rule reads no member off a carrier, so one its bound declares is read here, and so
        // is one a path may go on through.
        let through = bound.is_some()
            && (typed.upper == KType::ANY.into()
                || (declared.and_then(|ty| judge::static_of(types, ty)))
                    .is_some_and(|ty| crate::values::may_hold_module(types, scratch, ty)));
        if member.is_some_and(|member| member.unpinned.is_none()) && !through {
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
        let shape = self.chain[level].shape();
        match super::of_part(shape, part) {
            super::Form::Name(name) => {
                let mention = shape.mention(shape.site(name))?;
                let (home, slot) = self.landed_slot(level, mention.coordinate)?;
                let binder = Binder::at_slot(self.chain[home].shape().segment(), slot);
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
                if !self.chain[level].tables().holds_part(site) {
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
    /// The walk binds no root.
    fn class_paths(&self, _: PathClass, _: &mut dyn FnMut(BinderPart<'o>, PathEntry<'o>)) {}

    fn class_of(&self, class: PathClass) -> Option<ClassOf<'o>> {
        self.class_read(class)
    }

    fn carried(&self, _: Unknown) -> Option<KType> {
        None
    }

    /// The walk binds nothing, so no binder of any tree.
    fn carried_holding(&self, _: Identity) -> Option<KType> {
        None
    }

    /// The walk binds nothing, so a type stands as it is.
    fn rebind(&self, _: Segment, _: DeclaredType<Parametric>) -> Closed {
        Closed::Same
    }

    /// The walk binds nothing, so it closes no pin.
    fn written_pins(&self, _: PathClass, _: &ClassOf<'o>, _: &mut dyn FnMut(Parametric)) {}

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
        self.kept(self.built.applied().view(identity))
    }

    /// The walk binds nothing, so it renames no class.
    fn file_class(&self, _: PathClass, _: ClassOf<'o>) {}
}

/// Whether `tree` reads no name, so no binding of one writes anything into it: it holds no leaf and
/// no type written over a name. A closed tree, or one open since the load does not know what it
/// shows, as a view of a body it cannot sign.
fn nameless(types: &Chain<'_, '_, '_, '_>, tree: Tree<'_>) -> bool {
    !tree.reach(|tree| {
        if tree.closed() {
            return Reach::Skip;
        }
        let mut reads = matches!(tree, Tree::Leaf(_));
        tree_own_types(tree, &mut |ty| {
            reads |= judge::static_declared(types, ty).is_none()
        });
        match reads {
            true => Reach::Stop,
            false => Reach::Enter,
        }
    })
}
