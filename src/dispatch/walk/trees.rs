//! The walk's [content trees](crate::scope::Tree): what the load knows of each
//! module-valued expression's content, read off the program's text as the
//! [module design](../../../design/modules.md#the-load-and-the-run) tables it.
//!
//! A tree is read in a **scope**: a shape on the pass's chain, whose captures the chain's own
//! [`follow`](super::Pass::follow) walk resolves, or a `MODULE` body the load reads a member
//! through, whose captures are its tree's and whose top-level reads are the program's. A name is
//! the tree of what its binder holds — a body, a knot of closures, a `LET`'s right-hand side — a
//! value name a `USING … SCOPE` surfaces the member it names read through the operand's tree, and
//! a parameter a leaf on its binder; a type name written over names is the type value it names,
//! which a binding closes and a call writes its points into. A member read goes through a body to
//! the member's binding and through a leaf by extending its chain. Anything else is a leaf on the
//! `LET` whose whole right-hand side it is, else a leaf no binder names. A leaf on a `MODULE` or
//! `GROUP` body's binder is keyed on the body's builder captures too, wherever it is read, since
//! they say which run of the body its value is from.
//!
//! A record literal and a construction read on the chain are a **building node** over their parts'
//! trees, each beside the type the walk typed it at, and a `MATCH` arm's `it` is an **arm node**
//! over its scrutinee's tree, built from the arm's guard ([`arms.rs`](super::arms)). A field read
//! through a building node is its part's tree, and a member read through an arm node extends the
//! node's chain, as through a leaf. Read through a `MODULE` body's tree, a record literal and a
//! construction are leaves, as a call is.
//!
//! A call on the chain **unfolds** ([design](../../../design/modules.md#a-call-unfolds)): a
//! keyworded use the pass selected one registration at, its type closed or written over the run's
//! variables, or a call by name whose head's tree is a closure, of an unquantified callee, one
//! whose every `FOR ALL` variable solves to a closed point, or one whose summary reads nothing its
//! call solves. Its tree is the callee's **summary** — the tree of its body's last statement, its
//! parameters leaves — with each parameter's argument tree, retyped to the parameter's declared
//! type, and each variable's point substituted, and every other leaf of the callee's keyed on the
//! call. A tree's types may be written over names, which a binding writes into as it substitutes
//! the tree's leaves. The walk types a callee before the first call it unfolds, on demand where it
//! has not reached it yet; a call unfolds only into a callee whose strongly connected component
//! has closed and is trivial ([recursion](../../build/README.md#recursion)).
//!
//! Writing a call or a binding into a tree, and building the retypes, views and member reads
//! over it, is [tree application](super::super::graph::trees): the walk applies over its own facts,
//! the records it is writing, binding nothing ([`TreeFacts`]).
//!
//! A keyworded call only an answer selects among is a **call leaf**, keyed on its candidates'
//! callees and its argument trees, so two writes of one call are one tree at load and under every
//! binding; the load's rigid selection never unfolds it. A binding substituting the leaf answers the
//! use's selection closed ([`Selection::selected`](crate::scope::Selection::selected)) and
//! unfolds the candidate it selects, as a fresh load does; where none
//! is selected, the run binds the `LET` holding the call at its statement.
//!
//! At each call the load's walk resolves to one callable body — a keyworded use it selected, or
//! a call by name whose head's tree is a closure — it records what the call passes at each of the
//! callee's slots ([`Traced`]). A type is load content, or a `FOR ALL` name or `:Type` parameter
//! of the callable owning the call passed on bare at its callee's own closed declared type. A
//! module is the content tree its callee's parameter binds, the argument's retyped to the
//! parameter's declared type, where the load follows it ([`followed`]): load content, or one leaf
//! on a binder of a body on the call's lexical chain read through retypes at closed types and a
//! chain of members. A parameter typed at a bare `FOR ALL` name takes a module at the name's
//! closed point, or as it is where the name is bound to the type the argument carries
//! ([`Solved`]); the run binds its module names only where the name is a module's type.
//! The [binding graph's fold](../../build/README.md#the-binding-graphs-text) reads those records as
//! its calls' edges.
//!
//! Trees on the chain are memoized per shape and site, and each binder's tree once on the chain and
//! once through each body's tree, except where a cycle cut on an outer binder, a fallback the
//! walk's progress could still sharpen, or a leaf keyed on the read site shaped it. A binder
//! already being read reads as a leaf, so no tree is built through itself.

use crate::elaborate::judge::{self, NoMarks};
use crate::memory::{BumpVec, collect, resident};
use crate::parse::{ExpressionPart, KExpression};
use crate::scope::Built as Building;
use crate::scope::{
    Address, ArmNode, BornAt, CalleeBody, IMPLICIT, InstanceRead, LexicalLevel, Part, Summary,
};
use crate::scope::{
    Binder, BinderAt, BodyShape, Called, Callee, Candidate, CaptureSlot, CaptureSource, Coordinate,
    Fixed, Identity, KnotNode, Leaf, Narrowing, NodeCapture, ParameterBinding, Passing, Point,
    Position, Revealed, Segment, Selection, ShapeError, ShapeGroupMap, ShapeKind, Site, Slot,
    Static, StaticCallable, StaticInstance, StaticType, Store, Target, Traced, Tree, Within,
    part_of,
};
use crate::symbols::BinderSymbol;
use crate::type_lattice::{DeclaredType, Interval, KKind, KType, NodeSchema, Parametric, TypeNode};
use crate::values::digest::literal_digest;

use super::super::evaluate::{Form, Wanted, of_node, of_part, slots};
use super::super::graph::trees::{
    self as graph, Apply, Fit, Note, TreeFacts, named_type, type_tree,
};
use super::indices::{CapturesAddress, ChainLevel, ShapeAddress};
use super::{Landing, Pass};
use crate::knot::module::view::Ascription;
use crate::knot::module::view::Exposure;

type Read<'o, T> = Result<T, ShapeError<'o>>;

/// What a call candidate at a coordinate calls ([`Pass::selected_body`]).
enum Selected<'graph, 'o> {
    Builtin,
    Body {
        callee: &'graph BodyShape<'graph>,
        names: &'o [BinderSymbol],
        quantifier_map: ShapeGroupMap<'o>,
        closed: bool,
    },
    Unresolved,
}

impl<'graph, 'o> Selected<'graph, 'o> {
    /// The callable body it calls, beside its parameter names, its `FOR ALL` names and whether its
    /// registered type is closed; `None` for a builtin or an unresolved candidate.
    fn body(
        self,
    ) -> Option<(
        &'graph BodyShape<'graph>,
        &'o [BinderSymbol],
        ShapeGroupMap<'o>,
        bool,
    )> {
        match self {
            Selected::Body {
                callee,
                names,
                quantifier_map,
                closed,
            } => Some((callee, names, quantifier_map, closed)),
            Selected::Builtin | Selected::Unresolved => None,
        }
    }
}

/// Where a tree is read: a shape on the chain, or a `MODULE` body read through its tree.
#[derive(Clone, Copy)]
pub(super) enum Scope<'o, 'graph> {
    Chain(ChainLevel),
    Body {
        shape: &'graph BodyShape<'graph>,
        captures: &'o [(u32, Tree<'o>)],
    },
}

/// What shaped the binder tree being built besides the program's text: the lowest index on the
/// pass's `reading` stack a cycle cut reached, and whether an inner binder's tree standing in it
/// was [provisional](Built::Provisional). A tree is memoized only where neither reaches outside
/// its own build.
#[derive(Clone, Copy)]
pub(super) struct Shaped {
    cut: usize,
    provisional: bool,
}

impl Shaped {
    /// A build no cut or fallback shaped.
    pub(super) const NONE: Shaped = Shaped {
        cut: usize::MAX,
        provisional: false,
    };
}

/// What a `:|`'s fit solved over its underlying, where the load knows it, beside the type its
/// source carries, the member it shows that its source hides, and the unit that read them.
pub(super) type Fitted = (
    Option<KType>,
    Option<KType>,
    Option<Revealed>,
    super::RanUnit,
);

/// A binder's tree as [`binder_tree`](Pass::binder_tree) builds it: settled, or a fallback the
/// walk's progress could still sharpen, which each return names.
enum Built<'o> {
    Settled(Tree<'o>),
    Provisional(Tree<'o>),
}

/// The value slot `shape`'s last statement binds, where it binds one: a binding statement's value
/// is what it binds. Read among the slots of the unit running that statement.
pub(super) fn last_binder(shape: &BodyShape<'_>) -> Option<Slot> {
    let last = shape.body().len().checked_sub(1)?;
    let unit = shape.holds(shape.unit_of_statement(last));
    unit.slots.iter().copied().find(|slot| {
        shape.position_of(*slot).statement_index() == Some(last)
            && !matches!(shape.slot_name(*slot), BinderSymbol::Type(_))
            && shape.registration(*slot).is_none()
    })
}

/// Where an expression is written: a part, or a whole node, whose site is its first part's address
/// too, so the two are told apart.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Written {
    Part(Site),
    Node(Site),
}

impl Written {
    pub(super) fn site(self) -> Site {
        match self {
            Written::Part(site) | Written::Node(site) => site,
        }
    }
}

/// What a candidate solves a `FOR ALL` name of its group to, as [`Pass::passing`] reads it: a
/// closed point, the type the argument at the name's one slot carries, a point over the run's
/// names, or anything else.
#[derive(Clone, Copy)]
pub(super) enum Solved {
    Closed(KType),
    Carried,
    Rigid(Parametric),
    Other,
}

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// The shape `scope` reads in.
    fn scope_shape(&self, scope: Scope<'o, 'graph>) -> &'graph BodyShape<'graph> {
        match scope {
            Scope::Chain(level) => self.chain[level].shape,
            Scope::Body { shape, .. } => shape,
        }
    }

    /// A chain level whose chain `scope` reads its paths in.
    fn scope_level(&self, scope: Scope<'o, 'graph>) -> ChainLevel {
        match scope {
            Scope::Chain(level) => level,
            Scope::Body { shape, .. } => self.body_level(shape),
        }
    }

    /// A chain level whose chain the body `shape` reads its paths in: its own chain's root where
    /// that chain is being typed — the program's always is; a quote's code's while a tree read
    /// inside it names a body the code captured — else the chain being typed.
    pub(super) fn body_level(&self, shape: &BodyShape<'graph>) -> ChainLevel {
        let root = self.shape_at(self.shapes.chain_root(shape.segment()));
        (self.chain)
            .position_from_innermost(|level| level.roots_chain && std::ptr::eq(level.shape, root))
            .unwrap_or(self.chain.innermost())
    }

    /// The callable cell of the body `body`, read through its own chain's path resolutions.
    pub(super) fn callable_of(&self, body: &'graph BodyShape<'graph>) -> StaticCallable<'o> {
        self.resolved_callable(self.callable_cell(body))
    }

    /// The tree of `part`, read in the shape at chain level `level`.
    pub(super) fn tree(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Read<'o, Tree<'o>> {
        self.tree_in(Scope::Chain(level), part, None)
    }

    /// The summary of the callable body at chain level `level`: the tree of its last statement.
    pub(super) fn summarize(&mut self, level: ChainLevel) -> Read<'o, Option<Tree<'o>>> {
        let shape = self.chain[level].shape;
        let Some(last) = shape.body().len().checked_sub(1) else {
            return Ok(None);
        };
        let scope = Scope::Chain(level);
        let node = &shape.body()[last];
        let tree = match last_binder(shape) {
            Some(slot) => self.slot_tree(scope, slot, shape.site_of_node(node))?,
            None => {
                let written = Written::Node(shape.site_of_node(node));
                self.tree_form(scope, of_node(shape, node), written, None)?
            }
        };
        Ok(Some(tree))
    }

    /// The tree of `part` read in `scope`, where `named` is the `LET` binder whose whole right-hand
    /// side it is.
    fn tree_in(
        &mut self,
        scope: Scope<'o, 'graph>,
        part: &'graph ExpressionPart<'graph>,
        named: Option<BinderAt>,
    ) -> Read<'o, Tree<'o>> {
        let shape = self.scope_shape(scope);
        self.tree_form(
            scope,
            of_part(shape, part),
            Written::Part(shape.site(part)),
            named,
        )
    }

    /// The tree of what the evaluator reads as `form`, written as `written` in `scope`.
    pub(super) fn tree_form(
        &mut self,
        scope: Scope<'o, 'graph>,
        form: Form<'graph>,
        written: Written,
        named: Option<BinderAt>,
    ) -> Read<'o, Tree<'o>> {
        let shape = self.scope_shape(scope);
        if let Scope::Chain(_) = scope
            && let Some((tree, tag)) = self.trees.get(&(ShapeAddress::of(shape), written)).copied()
        {
            self.gather(tag);
            return Ok(tree);
        }
        let tree = match self.tree_read(scope, form, written, named)? {
            Built::Settled(tree) => tree,
            // Through a body's tree, the binder tree it stands in is then not memoized; on the
            // chain, `trees` freezes it per site already.
            Built::Provisional(tree) => {
                if let Scope::Body { .. } = scope {
                    self.shaped.provisional = true;
                }
                tree
            }
        };
        if let Scope::Chain(_) = scope {
            let tag = self.innermost();
            self.trees
                .insert((ShapeAddress::of(shape), written), (tree, tag));
        }
        Ok(tree)
    }

    /// [`tree_form`](Self::tree_form) unmemoized: provisional where it falls back on what the
    /// walk's progress could sharpen — a type not closed yet, a closure not typed, a call not
    /// unfolded. `tree_form` acts on that only through a body's tree.
    fn tree_read(
        &mut self,
        scope: Scope<'o, 'graph>,
        form: Form<'graph>,
        written: Written,
        named: Option<BinderAt>,
    ) -> Read<'o, Built<'o>> {
        use Built::{Provisional, Settled};
        let shape = self.scope_shape(scope);
        let site = written.site();
        Ok(match form {
            Form::Name(name) => Settled(match shape.mention(shape.site(name)) {
                Some(mention) => self.resolve(scope, mention.coordinate, site)?,
                None => self.fallback(scope, named, site)?,
            }),
            Form::Member {
                operand,
                label: BinderSymbol::Value(label),
                ..
            } => {
                let through = self.tree_in(scope, operand, None)?;
                let read = self.applying().read_member(through, label, site)?;
                Settled(self.or_fallback(read, scope, named, site)?)
            }
            Form::Ascribe(node, mode) => {
                let [operand, _, ascribed] = node.parts else {
                    unreachable!("an ascription has an operand, its keyword and a type")
                };
                let typed = self.type_cell(shape, shape.site(&ascribed.value));
                // An application written over names is one a binding closes, as it substitutes.
                let application = match self.resolved_type(typed) {
                    Static::Closed(application) => Some(Parametric::from(application)),
                    Static::Rigid { value, .. } => Some(value),
                    Static::Unknown => None,
                };
                match application {
                    Some(application) => {
                        let source = self.tree_in(scope, &operand.value, None)?;
                        Settled(match mode {
                            Ascription::Opaque => {
                                self.applying().view_tree(application, source, site)?
                            }
                            // `:!` is a retype.
                            Ascription::Transparent => {
                                self.applying().retyped_tree(source, application, site)?
                            }
                        })
                    }
                    None => Provisional(self.fallback(scope, named, site)?),
                }
            }
            Form::Leaf(ExpressionPart::Literal(literal)) => {
                Settled(Tree::Digest(literal_digest(literal), None))
            }
            Form::Leaf(ExpressionPart::SigiledTypeExpr(_) | ExpressionPart::RecordType(_)) => {
                match self.resolved_type(self.type_cell(shape, site)) {
                    Static::Closed(handle) => Settled(named_type(self.types, handle)),
                    Static::Rigid { value, .. } => Settled(type_tree(self.types, value)),
                    Static::Unknown => Provisional(self.fallback(scope, named, site)?),
                }
            }
            Form::Lambda(node) => {
                match shape.site_of_body(node).and_then(|body| shape.nested(body)) {
                    Some(body) => match self.knot(scope, &[(body, false)], 0, site)? {
                        Some(knot) => Settled(knot),
                        None => Provisional(self.fallback(scope, named, site)?),
                    },
                    None => Settled(self.fallback(scope, named, site)?),
                }
            }
            Form::Call(node, _) => match scope {
                Scope::Chain(level) => match self.keyworded(level, node, named)? {
                    Some(unfolded) => Settled(unfolded),
                    None => Provisional(self.fallback(scope, named, site)?),
                },
                Scope::Body { .. } => Settled(self.fallback(scope, named, site)?),
            },
            Form::Apply(node) => match scope {
                Scope::Chain(level) => match self.construction_building(level, node, site)? {
                    Some(built) => Settled(built),
                    None => match self.by_name(level, node)? {
                        Some(unfolded) => Settled(unfolded),
                        None => Provisional(self.fallback(scope, named, site)?),
                    },
                },
                Scope::Body { .. } => Settled(self.fallback(scope, named, site)?),
            },
            // Read through a `MODULE` body's tree, a record literal is a leaf, as a call is.
            Form::Leaf(ExpressionPart::RecordLiteral(fields)) => match scope {
                Scope::Chain(level) => Settled(self.record_building(level, fields, site)?),
                Scope::Body { .. } => Settled(self.fallback(scope, named, site)?),
            },
            _ => Settled(self.fallback(scope, named, site)?),
        })
    }

    /// The tree of what `coordinate` holds, read in `scope` at the part at `site`.
    fn resolve(
        &mut self,
        scope: Scope<'o, 'graph>,
        coordinate: Coordinate,
        site: Site,
    ) -> Read<'o, Tree<'o>> {
        let unnamed = Tree::Leaf(Leaf::Unnamed(site));
        Ok(match scope {
            Scope::Chain(level) => match self.follow(level, coordinate).landing {
                Landing::Slot { level, slot } => self.slot_tree(Scope::Chain(level), slot, site)?,
                Landing::Builtin(_) | Landing::Open { .. } => unnamed,
            },
            Scope::Body { shape, captures } => match coordinate {
                Coordinate::Activation {
                    hops: 0,
                    target: Target::Local(slot),
                } => self.slot_tree(scope, slot, site)?,
                Coordinate::Activation {
                    hops: 0,
                    target: Target::Capture(capture),
                } => match shape.top_capture(capture) {
                    Some(top) => self.slot_tree(Scope::Chain(ChainLevel::ROOT), top, site)?,
                    None => (captures.iter())
                        .find(|(at, _)| *at as usize == capture.index())
                        .map_or(unnamed, |(_, tree)| *tree),
                },
                _ => unnamed,
            },
        })
    }

    /// The tree of what the binder at `slot` of `scope`'s shape holds, read at the part at `site`.
    /// It is built once on the chain, and once through each body's tree, except where a cycle cut
    /// on an outer binder, a fallback the walk's progress could sharpen, or a leaf keyed on the
    /// read site shaped it ([`Shaped`]).
    pub(super) fn slot_tree(
        &mut self,
        scope: Scope<'o, 'graph>,
        slot: Slot,
        site: Site,
    ) -> Read<'o, Tree<'o>> {
        let key = (ShapeAddress::of(self.scope_shape(scope)), slot);
        // A body read through its tree is read under the tree's captures, by their address.
        let under = match scope {
            Scope::Chain(_) => None,
            Scope::Body { captures, .. } => Some(CapturesAddress::of(captures)),
        };
        if let Some((tree, tag)) = self.binders.get(&(key.0, slot, under)).copied() {
            self.gather(tag);
            return Ok(tree);
        }
        if let Some(at) = self.reading.iter().position(|reading| *reading == key) {
            self.shaped.cut = self.shaped.cut.min(at);
            return self.leaf_on(scope, BinderAt::Slot(slot));
        }
        let depth = self.reading.len();
        self.reading.push(key);
        let outer = std::mem::replace(&mut self.shaped, Shaped::NONE);
        let (tree, provisional) = match self.binder_tree(scope, slot, site) {
            Ok(Built::Settled(tree)) => (Ok(tree), self.shaped.provisional),
            Ok(Built::Provisional(tree)) => (Ok(tree), true),
            Err(error) => (Err(error), self.shaped.provisional),
        };
        let cut = self.shaped.cut;
        self.shaped = Shaped {
            cut: outer.cut.min(cut),
            provisional: outer.provisional || provisional,
        };
        self.reading.pop();
        // A cut on this binder itself reads alike wherever the binder is read from.
        if let Ok(tree) = tree
            && !provisional
            && cut >= depth
            && tree.identity() != Identity::Unnamed
        {
            let tag = self.innermost();
            self.binders.insert((key.0, slot, under), (tree, tag));
        }
        tree
    }

    /// The lexical variable the run-bound type name `name` at `slot` of `shape` is, as a written
    /// read of it reads it ([`elaborate`](crate::elaborate)'s classing): its callable's own `FOR
    /// ALL` variable where the load typed the callable, else the variable at its level bounded by
    /// `Any`, which is settled only outside a callable the load has yet to type. `None` where the
    /// name has no level.
    fn name_variable(
        &self,
        shape: &'graph BodyShape<'graph>,
        slot: Slot,
        name: crate::symbols::TypeSymbol,
    ) -> Option<(Parametric, bool)> {
        let level = (self.shapes).level(shape.segment(), crate::scope::Address::Slot(slot))?;
        let mut settled = true;
        if shape.kind() == ShapeKind::Callable {
            let map = match self.callable_of(shape) {
                Static::Closed(callable) => Some(callable.quantifier_map),
                Static::Rigid { value, .. } => Some(value.quantifier_map),
                Static::Unknown => None,
            };
            settled = map.is_some();
            if let Some(index) = map.and_then(|map| map.get(name))
                && let Some(own) =
                    (self.born(shape.segment())).and_then(|born| born.levels.get(index).copied())
            {
                return Some((own, true));
            }
        }
        Some((
            self.types.lexical(level.node_level(), name, KType::ANY),
            settled,
        ))
    }

    /// [`slot_tree`](Self::slot_tree) unmemoized.
    fn binder_tree(
        &mut self,
        scope: Scope<'o, 'graph>,
        slot: Slot,
        site: Site,
    ) -> Read<'o, Built<'o>> {
        use Built::{Provisional, Settled};
        let shape = self.scope_shape(scope);
        if let BinderSymbol::Type(name) = shape.slot_name(slot) {
            return match self.declared_cell(shape, slot) {
                Static::Closed(handle) if shape.declarations(slot).is_some() => {
                    Ok(Settled(named_type(self.types, handle)))
                }
                Static::Closed(_) => self.leaf_on(scope, BinderAt::Slot(slot)).map(Settled),
                // A type name written over names is the type value it names, which a binding
                // closes as a fresh load reads it.
                Static::Rigid { value, .. } => Ok(Settled(type_tree(self.types, value))),
                // A surfaced name its module's signature declares exactly is that type.
                Static::Unknown
                    if let Some(exactly) = (self.level_of(shape.segment()))
                        .and_then(|level| self.surfaced_type(level, slot)) =>
                {
                    Ok(Settled(named_type(self.types, exactly)))
                }
                Static::Unknown => match self.name_variable(shape, slot, name) {
                    Some((variable, true)) => Ok(Settled(type_tree(self.types, variable))),
                    Some((variable, false)) => Ok(Provisional(type_tree(self.types, variable))),
                    None => self.leaf_on(scope, BinderAt::Slot(slot)).map(Provisional),
                },
            };
        }
        if let Some(body) = shape.births(slot) {
            if body.kind() == ShapeKind::Module {
                // A body not yet typed has not laid its type captures down.
                if !self.done(body) {
                    return self.leaf_on(scope, BinderAt::Slot(slot)).map(Provisional);
                }
                let captures = self.captures_of(scope, body, site)?;
                return Ok(Settled(Tree::body(body, captures)));
            }
            let component = shape.component_of(slot);
            let mut bodies = BumpVec::with_capacity_in(component.members.len(), self.scratch);
            for member in component.members {
                match shape.births(*member) {
                    Some(body) if body.kind() == ShapeKind::Callable => {
                        bodies.push((body, keeps_scheme(shape, *member)));
                    }
                    _ => return self.leaf_on(scope, BinderAt::Slot(slot)).map(Settled),
                }
            }
            let index = (component.members.iter())
                .position(|member| *member == slot)
                .expect("a binder is a member of its component");
            return match self.knot(scope, &bodies, index as u32, site)? {
                Some(knot) => Ok(Settled(knot)),
                None => self.leaf_on(scope, BinderAt::Slot(slot)).map(Provisional),
            };
        }
        if shape.position_of(slot) == Position::PARAMETER {
            if let Some(it) = self.arm_it(scope, slot, site)? {
                return Ok(Settled(it));
            }
            if let Some(read) = self.surfaced_tree(scope, slot, site)? {
                return Ok(Settled(read));
            }
            return self.leaf_on(scope, BinderAt::Slot(slot)).map(Settled);
        }
        let tree = match shape.rhs(slot) {
            Some(rhs) => self.tree_in(scope, rhs, Some(BinderAt::Slot(slot)))?,
            None => return self.leaf_on(scope, BinderAt::Slot(slot)).map(Settled),
        };
        // An annotated `LET` binds its value retyped to the annotation.
        let level = self.scope_level(scope);
        match shape.annotation(slot) {
            Some(annotation) => match self.declared(level, annotation) {
                Some(declared) => self
                    .applying()
                    .retyped_tree(tree, declared, site)
                    .map(Settled),
                None => self.leaf_on(scope, BinderAt::Slot(slot)).map(Provisional),
            },
            None => Ok(Settled(tree)),
        }
    }

    /// The tree of the value name a `USING … SCOPE` body at `slot` of `scope`'s shape surfaces,
    /// read at the part at `site`: the member it names, read through its operand's tree as the run
    /// binds it. `None` for any other slot, and where the read gives nothing.
    fn surfaced_tree(
        &mut self,
        scope: Scope<'o, 'graph>,
        slot: Slot,
        site: Site,
    ) -> Read<'o, Option<Tree<'o>>> {
        let shape = self.scope_shape(scope);
        let (Scope::Chain(level), BinderSymbol::Value(label)) = (scope, shape.slot_name(slot))
        else {
            return Ok(None);
        };
        let Some(outer) = level.outer() else {
            return Ok(None);
        };
        let super::Entering::Surfaced(_, _, operand) = self.entering_of(outer, shape) else {
            return Ok(None);
        };
        let crate::scope::Located::Part(part) = self.chain[outer].shape.located(operand) else {
            return Ok(None);
        };
        let through = self.part_tree(outer, part)?;
        self.applying().read_member(through, label, site)
    }

    /// The tree of an arm's `it`, the binder at `slot` of `scope`'s shape: an arm node over its
    /// `MATCH`'s scrutinee's tree, reduced where the arm the run takes is known. `None` for any
    /// other slot, and for an arm whose `MATCH` the chain did not type.
    fn arm_it(
        &mut self,
        scope: Scope<'o, 'graph>,
        slot: Slot,
        site: Site,
    ) -> Read<'o, Option<Tree<'o>>> {
        let shape = self.scope_shape(scope);
        let Scope::Chain(level) = scope else {
            return Ok(None);
        };
        let it = BinderSymbol::Value(IMPLICIT.it.symbol());
        if shape.arm().is_none() || shape.slot_name(slot) != it {
            return Ok(None);
        }
        let Some(outer) = level.outer() else {
            return Ok(None);
        };
        let parent = self
            .shapes
            .parent(shape.segment())
            .map(|(parent, _)| parent);
        if parent != Some(self.chain[outer].shape.segment())
            || !matches!(self.entering_of(outer, shape), super::Entering::Arm(..))
        {
            return Ok(None);
        }
        let Some((node, under)) = self.match_of(outer, shape) else {
            return Ok(None);
        };
        let Some((clause, guards)) = self.arm_guards_read(outer, node, under) else {
            return Ok(None);
        };
        let Some(index) = (guards.iter()).position(|guard| guard.arm == shape.segment()) else {
            return Ok(None);
        };
        let scrutinee = self.part_tree(outer, &node.parts[1].value)?;
        let arm = ArmNode {
            arms: collect(self.lay, guards.iter().copied()),
            index: index as u16,
            clause,
            scrutinee,
            chain: &[],
        };
        self.applying().arm_tree(arm, site).map(Some)
    }

    /// A record literal's building node, read in the shape at `level` at the part at `site`: each
    /// field's tree beside its own type, in symbol order.
    fn record_building(
        &mut self,
        level: ChainLevel,
        fields: &'graph [(BinderSymbol, ExpressionPart<'graph>)],
        site: Site,
    ) -> Read<'o, Tree<'o>> {
        let mut parts = BumpVec::with_capacity_in(fields.len(), self.scratch);
        for (name, value) in fields.iter() {
            let tree = self.part_tree(level, value)?;
            let own = self.point_of(level, value);
            parts.push((*name, Part { tree, own }));
        }
        parts.sort_unstable_by_key(|(name, _)| name.symbol());
        let fields = collect(self.lay, parts.iter().copied());
        self.applying().built(Building::Record(fields), site)
    }

    /// The building node of the application `node` of the shape at `level`, read at the part at
    /// `site`, where it is a construction: its head a type the load knows closed that builds a
    /// tagged value, over its payload's tree. `None` for any other application.
    fn construction_building(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        site: Site,
    ) -> Read<'o, Option<Tree<'o>>> {
        let [head, argument] = node.parts else {
            return Ok(None);
        };
        let Some(head) = self.head_handle(level, &head.value) else {
            return Ok(None);
        };
        let builds = match self.types.member_schema(head) {
            Some(NodeSchema::NewType(_)) => true,
            Some(NodeSchema::TypeConstructor { representation, .. }) => representation.is_some(),
            _ => false,
        };
        if !builds {
            return Ok(None);
        }
        let tree = self.part_tree(level, &argument.value)?;
        let own = self.point_of(level, &argument.value);
        let payload = Part { tree, own };
        let built = Building::Tagged { head, payload };
        self.applying().built(built, site).map(Some)
    }

    /// The type the walk typed `part` of the shape at `level` at, where it is one point, closed or
    /// written over names.
    fn point_of(
        &self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Option<Parametric> {
        let typed = self.part_type(level, self.site(level, part))?;
        judge::judged_point(self, self.types, self.scratch, typed).then_some(typed.upper)
    }

    /// The tree of the part held in place at `site` of the shape at `level`: its own, built as a
    /// `LET` binder's right-hand side is, with a leaf on its held binder where it falls back.
    pub(super) fn held_tree(&mut self, level: ChainLevel, site: Site) -> Read<'o, Tree<'o>> {
        let shape = self.chain[level].shape;
        let node = &shape.body()[self.statement_holding(level, site)];
        let part = part_of(shape, node, site).expect("a part held in place lies in its statement");
        let named = Some(BinderAt::Held(site));
        self.tree_form(
            Scope::Chain(level),
            of_part(shape, part),
            Written::Part(site),
            named,
        )
    }

    /// The tree an expression the load cannot see reads as: a leaf on the `LET` binder `named`
    /// whose whole right-hand side it is, else a leaf no binder names, keyed on `site`.
    fn fallback(
        &mut self,
        scope: Scope<'o, 'graph>,
        named: Option<BinderAt>,
        site: Site,
    ) -> Read<'o, Tree<'o>> {
        match named {
            Some(at) => self.leaf_on(scope, at),
            None => Ok(Tree::Leaf(Leaf::Unnamed(site))),
        }
    }

    /// `tree`, or where there is none, the [fallback](Self::fallback).
    fn or_fallback(
        &mut self,
        tree: Option<Tree<'o>>,
        scope: Scope<'o, 'graph>,
        named: Option<BinderAt>,
        site: Site,
    ) -> Read<'o, Tree<'o>> {
        match tree {
            Some(tree) => Ok(tree),
            None => self.fallback(scope, named, site),
        }
    }

    /// A leaf on the binder `at` of `scope`'s shape. A `MODULE` or `GROUP` body's binder holds
    /// one value per run of the body, and the body's captures say which run, so its leaf is keyed
    /// on them wherever it is read: on the chain, as the shape enclosing the body resolves them,
    /// and through a body's tree, as the tree holds them.
    pub(super) fn leaf_on(&mut self, scope: Scope<'o, 'graph>, at: BinderAt) -> Read<'o, Tree<'o>> {
        let shape = self.scope_shape(scope);
        let key = match scope {
            _ if shape.kind() != ShapeKind::Module => &[][..],
            // A tree's captures sit by slot, the builder captures first.
            Scope::Body { captures, .. } => {
                let builder = shape.captures().len();
                debug_assert!(captures.is_sorted_by_key(|(at, _)| *at));
                &captures[..captures.partition_point(|(at, _)| (*at as usize) < builder)]
            }
            Scope::Chain(level) => match self.chain[level].captures {
                Some(captures) => captures,
                None => {
                    // A body with no statement reads nothing, so captures nothing.
                    let captures = match shape.body().first() {
                        Some(first) => self.builder_captures(
                            Scope::Chain(
                                level
                                    .outer()
                                    .expect("a body with captures is nested in a shape"),
                            ),
                            shape,
                            shape.site_of_node(first),
                        )?,
                        None => &[][..],
                    };
                    self.chain[level].captures = Some(captures);
                    captures
                }
            },
        };
        // A leaf on a module binder the binding leaves unbound is a read of its content, which a
        // binding gives.
        let binder = Binder {
            body: shape.segment(),
            at,
        };
        if let Scope::Chain(level) = scope {
            self.note_leaf(level, binder);
        }
        let within = (!key.is_empty()).then(|| resident(self.lay, Within::Body(key)));
        Ok(Tree::bound(binder, &[], within))
    }

    /// The trees of what `body`, born in `scope` at the part at `site`, composes: each capture its
    /// content counts, beside its closure slot — a builder capture's source, and a type capture's.
    fn captures_of(
        &mut self,
        scope: Scope<'o, 'graph>,
        body: &'graph BodyShape<'graph>,
        site: Site,
    ) -> Read<'o, &'o [(u32, Tree<'o>)]> {
        self.composed_captures(scope, body, self.capture_count(body), site)
    }

    /// [`captures_of`](Self::captures_of) short of the type captures, which a module body's `OVER`
    /// list names as builder captures too: what says which run of the body a binder's value is
    /// from, known before the body is typed.
    fn builder_captures(
        &mut self,
        scope: Scope<'o, 'graph>,
        body: &'graph BodyShape<'graph>,
        site: Site,
    ) -> Read<'o, &'o [(u32, Tree<'o>)]> {
        self.composed_captures(scope, body, body.captures().len(), site)
    }

    /// The trees of the first `count` closure slots of `body` its content composes.
    fn composed_captures(
        &mut self,
        scope: Scope<'o, 'graph>,
        body: &'graph BodyShape<'graph>,
        count: usize,
        site: Site,
    ) -> Read<'o, &'o [(u32, Tree<'o>)]> {
        let mut captures = BumpVec::with_capacity_in(count, self.scratch);
        for index in 0..count {
            let capture = CaptureSlot(index as u32);
            if !self.composes(body, capture) {
                continue;
            }
            let tree = match self.shapes.capture_source(body.segment(), capture) {
                CaptureSource::Read(coordinate) => self.resolve(scope, coordinate, site)?,
                _ => Tree::Leaf(Leaf::Unnamed(site)),
            };
            captures.push((index as u32, tree));
        }
        #[cfg(test)]
        super::count(|counts| counts.capture_slices += 1);
        Ok(collect(self.lay, captures.iter().copied()))
    }

    /// The knot of closures `bodies` are born as in `scope` at the part at `site`, beside member
    /// `index`; each body beside whether its binder keeps its scheme. `None` where the load cannot
    /// say what solution one is born at.
    fn knot(
        &mut self,
        scope: Scope<'o, 'graph>,
        bodies: &[(&'graph BodyShape<'graph>, bool)],
        index: u32,
        site: Site,
    ) -> Read<'o, Option<Tree<'o>>> {
        let mut members = BumpVec::with_capacity_in(bodies.len(), self.scratch);
        for (body, keeps_scheme) in bodies.iter().copied() {
            // A closure's type captures are laid down once its body is typed.
            if !self.typed_on_demand(body)? {
                return Ok(None);
            }
            let Some(born) = self.born_at(body, keeps_scheme) else {
                return Ok(None);
            };
            let mut captures = BumpVec::with_capacity_in(self.capture_count(body), self.scratch);
            for slot in 0..self.capture_count(body) {
                let capture = CaptureSlot(slot as u32);
                if !self.composes(body, capture) {
                    continue;
                }
                let held = match self.shapes.capture_source(body.segment(), capture) {
                    CaptureSource::Member { index, .. } => NodeCapture::Fellow(index),
                    CaptureSource::Read(coordinate) => {
                        NodeCapture::Tree(self.resolve(scope, coordinate, site)?)
                    }
                    CaptureSource::Hole | CaptureSource::Offered | CaptureSource::Entry { .. } => {
                        NodeCapture::Tree(Tree::Leaf(Leaf::Unnamed(site)))
                    }
                };
                captures.push((slot as u32, held));
            }
            members.push(KnotNode {
                body: body.segment(),
                born,
                captures: collect(self.lay, captures.iter().copied()),
            });
        }
        Ok(Some(Tree::knot(
            self.types,
            &|segment| self.shapes.shape_at(segment).code_digest(),
            collect(self.lay, members.iter().copied()),
            index,
        )))
    }

    /// The solution the closure `body` is born at: its born instance where the load fixed one,
    /// closed or written over names; unquantified; or, its binder keeping its scheme, quantified
    /// at none. `None` where the load cannot say.
    fn born_at(&self, body: &'graph BodyShape<'graph>, keeps_scheme: bool) -> Option<BornAt<'o>> {
        match self.born_instance(body) {
            Some(InstanceRead::Solved(StaticInstance::Closed { solution, .. })) => {
                Some(BornAt::Solution(collect(
                    self.lay,
                    solution.iter().map(|solved| Parametric::from(*solved)),
                )))
            }
            Some(InstanceRead::Solved(StaticInstance::Rigid { solution, .. })) => {
                Some(BornAt::Solution(solution))
            }
            // The instance a use's answer takes: a binding says.
            Some(_) => None,
            None => match self.callable_of(body) {
                Static::Closed(callable) if callable.ktype.as_type().is_some() => {
                    Some(BornAt::Unquantified)
                }
                Static::Rigid { value, .. } if value.ktype.as_type().is_some() => {
                    Some(BornAt::Unquantified)
                }
                Static::Closed(_) | Static::Rigid { .. } if keeps_scheme => Some(BornAt::Scheme),
                // A scheme born with no instance is not typed yet, or never typed.
                _ => None,
            },
        }
    }

    /// The tree of the keyworded use `node` of the shape at `level`, the whole right-hand side of
    /// the `LET` binder `named` where one holds it: unfolded where the text selects one
    /// registration there, and the call's own leaf where only an answer selects
    /// ([`call_leaf`](Self::call_leaf)); `None` where it does not unfold. The load's rigid
    /// selection never unfolds it, so the tree is one at load and under every binding.
    fn keyworded(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        named: Option<BinderAt>,
    ) -> Read<'o, Option<Tree<'o>>> {
        let shape = self.chain[level].shape;
        let Some(index) = shape.candidate_lists().position(shape.site_of_node(node)) else {
            return Ok(None);
        };
        let statics = self.use_at(level, index);
        if let Some(undecided) = statics.undecided {
            return self.call_leaf(level, node, undecided, named);
        }
        let Narrowing::Selected(coordinate) = statics.narrowing else {
            return Ok(None);
        };
        let site = shape.site_of_node(node);
        let Some((callee, names, solution)) = self.selected_callee(level, coordinate, site) else {
            return Ok(None);
        };
        let wanted = slots(node, self.scratch);
        let mut arguments = BumpVec::with_capacity_in(wanted.len(), self.scratch);
        for (position, wanted) in wanted.iter().enumerate() {
            let (Wanted::Evaluated(part), Some(name)) = (wanted, names.get(position)) else {
                return Ok(None);
            };
            let Some((parameter, _)) = callee.slot(*name) else {
                return Ok(None);
            };
            arguments.push((parameter, self.tree(level, part)?));
        }
        let unfolded = self.applying().unfold(
            callee,
            &arguments,
            solution.as_deref(),
            shape.site_of_node(node),
        )?;
        let holder = named.map(|at| Binder {
            body: shape.segment(),
            at,
        });
        Ok(unfolded.map(|tree| self.applying().held(tree, holder)))
    }

    /// The tree of the keyworded use `node` of the shape at `level`, whose call an answer selects
    /// among `undecided`: the leaf keyed on its candidates' callees and its arguments' trees, held
    /// by the `LET` binder `named` where one holds it whole, resolved where its types close
    /// (`resolved_call`). `None` where a candidate is no callable body or
    /// an argument no evaluated part.
    fn call_leaf(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        selection: &'o Selection<'o>,
        named: Option<BinderAt>,
    ) -> Read<'o, Option<Tree<'o>>> {
        let shape = self.chain[level].shape;
        let site = shape.site_of_node(node);
        let Some(list) = shape.candidates(site) else {
            return Ok(None);
        };
        let wanted = slots(node, self.scratch);
        let mut callees = BumpVec::with_capacity_in(list.candidates.len(), self.scratch);
        for candidate in list.candidates {
            let Candidate::One(coordinate) = candidate else {
                return Ok(None);
            };
            let unbodied = |body| Callee {
                body,
                parameters: &[],
                quantified: false,
            };
            let (callee, names, quantifier_map) = match self.selected_body(level, *coordinate) {
                Selected::Body {
                    callee,
                    names,
                    quantifier_map,
                    ..
                } => (callee, names, quantifier_map),
                Selected::Builtin => {
                    callees.push(unbodied(CalleeBody::Builtin));
                    continue;
                }
                Selected::Unresolved => {
                    callees.push(unbodied(CalleeBody::Unresolved));
                    continue;
                }
            };
            let mut parameters = BumpVec::with_capacity_in(wanted.len(), self.scratch);
            for position in 0..wanted.len() {
                let Some((parameter, _)) = names.get(position).and_then(|name| callee.slot(*name))
                else {
                    return Ok(None);
                };
                parameters.push(parameter);
            }
            callees.push(Callee {
                body: CalleeBody::Body(callee.segment()),
                parameters: collect(self.lay, parameters.iter().copied()),
                quantified: !quantifier_map.is_empty(),
            });
        }
        let mut arguments = BumpVec::with_capacity_in(wanted.len(), self.scratch);
        for wanted in wanted.iter() {
            let Wanted::Evaluated(part) = wanted else {
                return Ok(None);
            };
            arguments.push(self.tree(level, part)?);
        }
        let called = resident(
            self.lay,
            Called {
                at: shape.segment(),
                callees: collect(self.lay, callees.iter().copied()),
                arguments: collect(self.lay, arguments.iter().copied()),
                selection: *selection,
            },
        );
        let holder = named.map(|at| Binder {
            body: shape.segment(),
            at,
        });
        Ok(Some(self.applying().resolved_call(
            called,
            holder,
            &[],
            site,
        )?))
    }

    /// What the use at `site` of the shape at `level`, which selected `coordinate`, calls: a
    /// registration's callable body, beside its parameter names in slot order and each `FOR ALL`
    /// variable's slot at the closed point the walk solved it to there, or `None` where a point is
    /// not closed. `None` where it calls none ([`selected_body`](Self::selected_body)).
    #[allow(clippy::type_complexity)]
    fn selected_callee(
        &mut self,
        level: ChainLevel,
        coordinate: Coordinate,
        site: Site,
    ) -> Option<(
        &'graph BodyShape<'graph>,
        &'o [BinderSymbol],
        Option<BumpVec<'p, (Slot, Parametric)>>,
    )> {
        let (callee, names, quantifier_map, _) = self.selected_body(level, coordinate).body()?;
        let mut solution = BumpVec::new_in(self.scratch);
        if quantifier_map.is_empty() {
            return Some((callee, names, Some(solution)));
        }
        // A use that never runs its call records no points.
        let Some(points) = self.selection_at(level, site) else {
            return Some((callee, names, None));
        };
        for (name, at) in quantifier_map.iter() {
            let variable = callee.slot(BinderSymbol::Type(name))?.0;
            // A point over names may be closed by one binding and carried under another.
            let Some(point) = points.closed(at) else {
                return Some((callee, names, None));
            };
            solution.push((variable, point.into()));
        }
        Some((callee, names, Some(solution)))
    }

    /// What a use in the shape at `level` that selected `coordinate` calls: a builtin; a
    /// registration's callable body the chain declares, uncrossed, beside its parameter names in
    /// slot order, its `FOR ALL` names and whether its registered type is closed; or unresolved,
    /// where the landing is open or crossed, or the registered type unknown or its parameters
    /// unnamed.
    fn selected_body(&mut self, level: ChainLevel, coordinate: Coordinate) -> Selected<'graph, 'o> {
        let followed = self.follow(level, coordinate);
        let (home, slot) = match followed.landing {
            Landing::Builtin(_) => return Selected::Builtin,
            Landing::Slot { level, slot } => (level, slot),
            Landing::Open { .. } => return Selected::Unresolved,
        };
        let declaring = self.chain[home].shape;
        let (Some(callee), Some(_)) = (declaring.births(slot), declaring.registration(slot)) else {
            return Selected::Unresolved;
        };
        if followed.crossed || callee.kind() != ShapeKind::Callable {
            return Selected::Unresolved;
        }
        let (parameters, quantifier_map, closed) = match self
            .resolved_registered(self.registered_cell(declaring, slot))
        {
            Static::Closed(registered) => (registered.parameters, registered.quantifier_map, true),
            Static::Rigid { value, .. } => (value.parameters, value.quantifier_map, false),
            Static::Unknown => return Selected::Unresolved,
        };
        let ParameterBinding::Named(names) = parameters else {
            return Selected::Unresolved;
        };
        Selected::Body {
            callee,
            names,
            quantifier_map,
            closed,
        }
    }

    /// What the keyworded use `node` of the shape at `level` passes at the slots of the callable
    /// body its candidate at `coordinate` calls, written over names, where the body's registration
    /// is closed: each `FOR ALL` name's point, by its index in the candidate's group, and each
    /// parameter's argument ([`fixed_argument`](Self::fixed_argument)), sorted by slot. A parameter
    /// typed at a bare `FOR ALL` name passes a module at what `solved` says the candidate solves
    /// the name to ([`solved_argument`](Self::solved_argument)). A slot it passes nothing the
    /// trace follows at is left out. `None` where it calls no such body.
    pub(super) fn passing(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        coordinate: Coordinate,
        site: Site,
        solved: &dyn Fn(usize) -> Solved,
    ) -> Option<(Segment, BumpVec<'p, (Slot, Passing<'o>)>)> {
        // Content is passed only where the registration is closed.
        let Some((callee, names, quantifier_map, true)) =
            self.selected_body(level, coordinate).body()
        else {
            return None;
        };
        let scratch = self.scratch;
        let mut passing = BumpVec::new_in(scratch);
        for (name, at) in quantifier_map.iter() {
            if let Some((slot, _)) = callee.slot(BinderSymbol::Type(name)) {
                passing.push((slot, Passing::Point(at as u16)));
            }
        }
        let params = self.parameter_types(callee);
        let wanted = slots(node, scratch);
        for (position, wanted) in wanted.iter().enumerate() {
            let (Wanted::Evaluated(part), Some(name)) = (wanted, names.get(position)) else {
                continue;
            };
            let Some((slot, _)) = callee.slot(*name) else {
                continue;
            };
            // A type parameter whose slot binds a variable of the group is passed as its point.
            if passing.iter().any(|(passed, _)| *passed == slot) {
                continue;
            }
            // The mapping is the load's alone: it marks nothing.
            let Some(declared) = params.and_then(|params| params.get(name.symbol())) else {
                continue;
            };
            let passed = match judge::static_of(self.types, declared) {
                Some(closed) => self.fixed_argument(level, part, Some(closed), site),
                None => (self.group_index(callee, quantifier_map, declared))
                    .and_then(|at| self.solved_argument(level, part, solved(at), site)),
            };
            if let Some(passed) = passed {
                passing.push((slot, passed));
            }
        }
        passing.sort_by_key(|(slot, _)| *slot);
        Some((callee.segment(), passing))
    }

    /// The index in the candidate's group, by `quantifier_map`, of `declared`, a parameter type of
    /// `callee`'s that is a bare `FOR ALL` name of its function type's group: `None` for any other
    /// type.
    fn group_index(
        &self,
        callee: &'graph BodyShape<'graph>,
        quantifier_map: ShapeGroupMap<'o>,
        declared: Parametric,
    ) -> Option<usize> {
        let TypeNode::Quantified { index, .. } = judge::own_variable(self.types, declared) else {
            return None;
        };
        let Static::Closed(callable) = self.callable_of(callee) else {
            return None;
        };
        let (name, _) = (callable.quantifier_map.iter()).find(|(_, at)| *at == index)?;
        quantifier_map.get(name)
    }

    /// What the argument `part`, in a use in the shape at `level` at `site`, passes at a parameter
    /// typed at a bare `FOR ALL` name the candidate solves as `solved` says: at a closed point, what
    /// it passes at that declared type ([`fixed_argument`](Self::fixed_argument)); at the type the
    /// argument carries, or at the caller's own `FOR ALL` name where the argument is a parameter
    /// typed at that name passed bare, its own tree, which the frame retypes to the type it carries
    /// already, wherever its static type may be a module's; else nothing. A run binds the
    /// parameter's module names only where the name is bound to a module's type.
    fn solved_argument(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
        solved: Solved,
        site: Site,
    ) -> Option<Passing<'o>> {
        match solved {
            Solved::Closed(point) => self.fixed_argument(level, part, Some(point), site),
            Solved::Carried | Solved::Rigid(_) => {
                let at = self.chain[level].shape.site(part);
                let typed = self.part_type(level, at)?;
                if judge::static_of(self.types, typed.upper)
                    .is_some_and(|closed| closed.kind_of(self.types) != KKind::Signature)
                {
                    return None;
                }
                let tree = self.part_tree(level, part).ok()?;
                // A rigid point the interval is not spelled as gives no tree (widens).
                if let Solved::Rigid(point) = solved
                    && judge::spelled_point(typed) != Some(point)
                    && !self.passed_at_own_name(level, tree, point)
                {
                    return None;
                }
                followed(self.types, self.shapes, tree)
                    .then(|| Passing::Module(resident(self.lay, tree)))
            }
            Solved::Other => None,
        }
    }

    /// Record what the keyworded use `node` of the shape at `level`, which selected `coordinate`
    /// at `site`, passes at its callee's slots, where it calls a callable body: its
    /// [`passing`](Self::passing) with each `FOR ALL` name's point read
    /// ([`fixed_point`](Self::fixed_point)), and only the content the trace follows.
    pub(super) fn trace(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        coordinate: Coordinate,
        site: Site,
    ) {
        let points = self.selection_at(level, site);
        let solved = |at: usize| match points.and_then(|points| points.points.get(at).copied()) {
            Some(Point::Closed(point)) => Solved::Closed(point),
            Some(Point::Carried(_)) => Solved::Carried,
            Some(Point::Rigid(point)) => Solved::Rigid(point),
            None => Solved::Other,
        };
        let Some((callee, passing)) = self.passing(level, node, coordinate, site, &solved) else {
            return;
        };
        let mut passes = BumpVec::with_capacity_in(passing.len(), self.scratch);
        for (slot, passed) in passing.iter() {
            let point = match *passed {
                Passing::Point(at) => points.and_then(|points| points.points.get(at as usize)),
                Passing::Fixed(_) | Passing::Type(_) | Passing::Module(_) => {
                    passes.push((*slot, *passed));
                    continue;
                }
            };
            let point = point.and_then(|point| match *point {
                Point::Closed(point) => Some(point.into()),
                Point::Rigid(point) => Some(point),
                Point::Carried(_) => None,
            });
            if let Some(point) = point {
                passes.push((*slot, Passing::Type(point)));
            }
        }
        let traced = Traced {
            callee,
            call: node.source,
            by_name: false,
            passes: collect(self.lay, passes.iter().copied()),
        };
        self.record_traced(level, site, traced);
    }

    /// Record what the call by name `node` of the shape at `level` passes at its callee's slots,
    /// where its head's tree is a member of a knot of a callable body of a closed type: each field
    /// of a record literal argument's
    /// ([`fixed_argument`](Self::fixed_argument)), and each `FOR ALL` name at the member's
    /// instance, else at the point `intervals`, the call's solve of its group, gives it. A head
    /// behind a header passes a `FOR ALL` name only at an instance, and no module, since its frame
    /// solves and binds only once retyped. Kept at the head's site, where the text lists the call.
    pub(super) fn trace_by_name(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        intervals: Option<&[Interval]>,
    ) {
        let [head, argument] = node.parts else {
            return;
        };
        // An argument that is no record literal passes nothing the trace follows at any parameter.
        let fields = match &argument.value {
            ExpressionPart::RecordLiteral(fields) => *fields,
            _ => &[],
        };
        let shape = self.chain[level].shape;
        let Some(site) = self.shapes.head_site(shape, &head.value) else {
            return;
        };
        let (headed, tree) = match self.tree(level, &head.value) {
            Ok(Tree::Retyped { source, .. }) => (true, *source),
            Ok(tree) => (false, tree),
            Err(_) => return,
        };
        let Tree::Knot { members, index, .. } = tree else {
            return;
        };
        let member = members[index as usize];
        let callee = self.shape_at(member.body);
        if callee.kind() != ShapeKind::Callable {
            return;
        }
        let Static::Closed(callable) = self.callable_of(callee) else {
            return;
        };
        let scratch = self.scratch;
        let mut passing = BumpVec::new_in(scratch);
        let mut points = BumpVec::new_in(scratch);
        if let DeclaredType::Scheme(_) = callable.ktype {
            for (name, index) in callable.quantifier_map.iter() {
                let Some((slot, _)) = callee.slot(BinderSymbol::Type(name)) else {
                    continue;
                };
                let point = match member.born.point(index) {
                    Some(point) => Some(point),
                    None if headed => None,
                    None => (intervals.and_then(|intervals| intervals.get(index)))
                        .filter(|interval| {
                            judge::judged_point(&NoMarks, self.types, self.scratch, **interval)
                        })
                        .map(|interval| interval.upper),
                };
                points.push((index, point));
                if let Some(at) = point.and_then(|point| self.fixed_point(level, point)) {
                    passing.push((slot, Passing::Fixed(at)));
                }
            }
        }
        let params = self.parameter_types(callee);
        for (name, value) in fields.iter() {
            let Some((slot, position)) = callee.slot(*name) else {
                continue;
            };
            if position != Position::PARAMETER {
                continue;
            }
            // The trace is the load's alone: it marks nothing.
            let own = params.and_then(|params| params.get(name.symbol()));
            let declared = own.and_then(|declared| judge::static_of(self.types, declared));
            // Past a header the frame binds a module once retyped to the type the header shows,
            // and solves a type written over names only then, so only a type the text fixes
            // passes.
            let passes = |at: &Passing<'_>| match at {
                Passing::Fixed(_) => true,
                Passing::Type(_) | Passing::Module(_) => !headed,
                Passing::Point(_) => false,
            };
            // A field typed at a bare `FOR ALL` name passes as its solved point says.
            let quantified = match own.map(|own| judge::own_variable(self.types, own)) {
                Some(TypeNode::Quantified { index, .. }) if declared.is_none() => Some(index),
                _ => None,
            };
            let passed = match quantified {
                Some(index) => {
                    let point = (points.iter()).find(|(at, _)| *at == index);
                    let solved = match point.and_then(|(_, point)| *point) {
                        Some(point) => judge::static_of(self.types, point)
                            .map_or(Solved::Rigid(point), Solved::Closed),
                        None => Solved::Other,
                    };
                    self.solved_argument(level, value, solved, site)
                }
                None => self.fixed_argument(level, value, declared, site),
            };
            if let Some(passed) = passed
                && passes(&passed)
            {
                passing.push((slot, passed));
            }
        }
        passing.sort_by_key(|(slot, _)| *slot);
        let traced = Traced {
            callee: callee.segment(),
            call: node.source,
            by_name: true,
            passes: collect(self.lay, passing.iter().copied()),
        };
        self.record_traced(level, site, traced);
    }

    /// The parameter types of the callable body `callee`'s closed type, which its frame retypes its
    /// arguments to.
    fn parameter_types(
        &self,
        callee: &'graph BodyShape<'graph>,
    ) -> Option<crate::type_lattice::Record<'o, Parametric>> {
        match self.callable_of(callee) {
            Static::Closed(callable) => match callable.ktype.view(self.types).body {
                TypeNode::KFunction { params, .. } => Some(params),
                _ => None,
            },
            _ => None,
        }
    }

    /// What a `FOR ALL` name solved to `point`, in a use in the shape at `level`, passes: its
    /// closed point, or the `FOR ALL` name of the callable owning the shape that `point` is
    /// exactly, passed on. `None` for any other point.
    fn fixed_point(&self, level: ChainLevel, point: Parametric) -> Option<Fixed> {
        if let Some(closed) = judge::static_of(self.types, point) {
            return Some(Fixed::Type(closed));
        }
        let TypeNode::Lexical {
            level: variable, ..
        } = judge::own_variable(self.types, point)
        else {
            return None;
        };
        let owner = self.shape_at(self.shapes.owner(self.chain[level].shape.segment()));
        if owner.kind() != ShapeKind::Callable {
            return None;
        }
        let Some(Target::Local(slot)) = self
            .shapes
            .home(owner.segment(), LexicalLevel::of_node(variable))
        else {
            return None;
        };
        let typed = matches!(owner.slot_name(slot), BinderSymbol::Type(_));
        (typed && owner.position_of(slot) == Position::PARAMETER).then_some(Fixed::Passed(slot))
    }

    /// What the argument `part`, in a use in the shape at `level` at `site`, passes at a parameter
    /// of the closed declared type `declared`: a `FOR ALL` name or `:Type` parameter of the
    /// callable owning the shape, named bare, at that same closed declared type, passed on; a type
    /// value, closed or written over names; or, at a signature, the module's content tree
    /// ([`passed_tree`](Self::passed_tree)). `None` for anything else, and where `declared` is not
    /// closed.
    fn fixed_argument(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
        declared: Option<KType>,
        site: Site,
    ) -> Option<Passing<'o>> {
        let (types, shape) = (self.types, self.chain[level].shape);
        let declared = declared?;
        if let Some(slot) = self.shapes.passed_parameter(shape, part) {
            let owner = self.shape_at(self.shapes.owner(shape.segment()));
            if let BinderSymbol::Type(_) = owner.slot_name(slot) {
                let own = (self.parameter_types(owner))
                    .and_then(|params| params.get(owner.slot_name(slot).symbol()))
                    .and_then(|own| judge::static_of(types, own));
                return (own == Some(declared)).then_some(Passing::Fixed(Fixed::Passed(slot)));
            }
        }
        match self.type_value(level, part) {
            Some(Static::Closed(named)) => return Some(Passing::Fixed(Fixed::Type(named))),
            Some(Static::Rigid { value, .. }) => return Some(Passing::Type(value)),
            Some(Static::Unknown) | None => {}
        }
        if declared.kind_of(types) != KKind::Signature {
            return None;
        }
        let tree = self.passed_tree(level, part, declared, site)?;
        Some(Passing::Module(resident(self.lay, tree)))
    }

    /// The content tree the module argument `part`, in a use in the shape at `level` at `site`,
    /// binds its callee's parameter of the closed declared type `declared`, a signature, to: its
    /// own tree — a
    /// part held in place's, its holder's — retyped to `declared` as the callee's frame retypes
    /// it, where the load follows it ([`followed`]). A parameter of a callable passed bare at its
    /// own declared type is left bare: a retype to the type it is already retyped to is none.
    fn passed_tree(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
        declared: KType,
        site: Site,
    ) -> Option<Tree<'o>> {
        let tree = self.part_tree(level, part).ok()?;
        let tree = match self.own_declared(tree) {
            Some(own) if own == declared => tree,
            _ => (self.applying())
                .retyped_tree(tree, declared.into(), site)
                .ok()?,
        };
        followed(self.types, self.shapes, tree).then_some(tree)
    }

    /// The tree of `part`, read in the shape at `level`, as a binder holding it reads it: a part
    /// held in place's is its holder's, which the walk recorded for it, so the inline spelling
    /// reads as its `LET` spelling does.
    fn part_tree(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Read<'o, Tree<'o>> {
        let at = self.chain[level].shape.site(part);
        let held = (self.chain[level].givers.iter())
            .find(|(held, ..)| *held == Address::Held(at))
            .and_then(|(_, giver, tag)| Some((giver.tree()?, *tag)));
        match held {
            Some((tree, tag)) => {
                self.gather(tag);
                Ok(tree)
            }
            None => self.tree(level, part),
        }
    }

    /// Whether `tree`, read in the shape at `level`, is a bare leaf on a parameter of the callable
    /// owning the shape typed at the bare `FOR ALL` name `point` is: a frame retyping it to `point`
    /// retypes it to the type its own frame retyped it to.
    fn passed_at_own_name(&self, level: ChainLevel, tree: Tree<'o>, point: Parametric) -> bool {
        let Some(Fixed::Passed(name_slot)) = self.fixed_point(level, point) else {
            return false;
        };
        let Tree::Leaf(Leaf::Bound {
            binder:
                Binder {
                    body,
                    at: BinderAt::Slot(slot),
                },
            chain: [],
            within: None,
            ..
        }) = tree
        else {
            return false;
        };
        let owner = self.shape_at(self.shapes.owner(self.chain[level].shape.segment()));
        if body != owner.segment() || owner.position_of(slot) != Position::PARAMETER {
            return false;
        }
        let Static::Closed(callable) = self.callable_of(owner) else {
            return false;
        };
        let declared = (self.parameter_types(owner))
            .and_then(|params| params.get(owner.slot_name(slot).symbol()));
        let Some(TypeNode::Quantified { index, .. }) =
            declared.map(|declared| judge::own_variable(self.types, declared))
        else {
            return false;
        };
        (callable.quantifier_map.iter())
            .any(|(name, at)| at == index && BinderSymbol::Type(name) == owner.slot_name(name_slot))
    }

    /// The closed declared type of the parameter `tree` is a bare leaf on, where its callable's
    /// type is closed.
    fn own_declared(&self, tree: Tree<'o>) -> Option<KType> {
        let Tree::Leaf(Leaf::Bound {
            binder:
                Binder {
                    body,
                    at: BinderAt::Slot(slot),
                },
            chain: [],
            within: None,
            ..
        }) = tree
        else {
            return None;
        };
        let callable = self.shape_at(body);
        if callable.kind() != ShapeKind::Callable
            || callable.position_of(slot) != Position::PARAMETER
        {
            return None;
        }
        let own = self
            .parameter_types(callable)?
            .get(callable.slot_name(slot).symbol())?;
        judge::static_of(self.types, own)
    }

    /// The type the type value `part`, read in the shape at `level`, names, closed or written over
    /// names: `None` for any other part.
    pub(super) fn type_value(
        &self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Option<StaticType<'o>> {
        let shape = self.chain[level].shape;
        match part {
            ExpressionPart::Type(_) => self.head_typed(level, part),
            ExpressionPart::SigiledTypeExpr(_) | ExpressionPart::RecordType(_) => {
                Some(self.resolved_type(self.type_cell(shape, shape.site(part))))
            }
            _ => None,
        }
    }

    /// The tree of the call by name `node` of the shape at `level`, unfolded where its head's tree
    /// is a closure the chain declares, typed closed or over names, and its argument a record
    /// literal: `None` where it does not unfold.
    fn by_name(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
    ) -> Read<'o, Option<Tree<'o>>> {
        let [head, argument] = node.parts else {
            return Ok(None);
        };
        let ExpressionPart::RecordLiteral(fields) = &argument.value else {
            return Ok(None);
        };
        let Tree::Knot { members, index, .. } = self.tree(level, &head.value)? else {
            return Ok(None);
        };
        let callee = self.shape_at(members[index as usize].body);
        // A scheme's call by name solves its points at the run: none is written here.
        let solution = match self.callable_type(callee) {
            Some(DeclaredType::Type(_)) => Some(&[][..]),
            Some(DeclaredType::Scheme(_)) => None,
            None => return Ok(None),
        };
        let mut arguments = BumpVec::with_capacity_in(fields.len(), self.scratch);
        for (name, value) in fields.iter() {
            let Some((parameter, position)) = callee.slot(*name) else {
                return Ok(None);
            };
            if position != Position::PARAMETER {
                return Ok(None);
            }
            arguments.push((parameter, self.tree(level, value)?));
        }
        let site = self.node_site(level, node);
        self.applying().unfold(callee, &arguments, solution, site)
    }

    /// Whether the callable body `body` is typed, walking it now where the walk has not reached
    /// it: `false` where it is being typed, where the chain does not hold the shape it is nested
    /// in, and where it is a fellow of a component being typed.
    pub(super) fn typed_on_demand(&mut self, body: &'graph BodyShape<'graph>) -> Read<'o, bool> {
        if self.has_closed(body) {
            return Ok(true);
        }
        if self.unfilled || self.done(body) {
            return Ok(false);
        }
        // The shape `body` is nested in is on the chain, since a read reaches only definitions in
        // scope; the chain above it is set aside while the body is walked.
        let Some(parent) = (self.chain.levels().rev())
            .find(|(_, level)| {
                (level.shape.nested_shapes().iter()).any(|(_, nested)| std::ptr::eq(*nested, body))
            })
            .map(|(level, _)| level)
        else {
            return Ok(false);
        };
        let shape = self.chain[parent].shape;
        let fellow = (self.components.iter()).any(|(level, members)| {
            *level == parent
                && (members.iter()).any(|member| {
                    shape
                        .births(*member)
                        .is_some_and(|born| std::ptr::eq(born, body))
                })
        });
        if fellow {
            return Ok(false);
        }
        let stash = self.chain.split_off_above(parent);
        let walked = self.body(Some(parent), body);
        self.chain.extend(stash);
        walked?;
        Ok(self.has_closed(body))
    }

    /// `callee`'s function type as the load fixed it ([`callable_type`](graph::callable_type)).
    fn callable_type(&self, callee: &'graph BodyShape<'graph>) -> Option<DeclaredType<Parametric>> {
        graph::callable_type(self.callable_of(callee))
    }
}

impl<'p, 'o: 'p, 'x, 'graph: 'o + 'p, 'tier: 'o, 'pair, 'reg, S: Store<'o>>
    Pass<'p, 'o, 'x, 'graph, 'tier, 'pair, 'reg, S>
{
    /// An application of trees over the walk's facts: the records it is writing.
    pub(super) fn applying(&mut self) -> Applying<'_, 'p, 'o, 'x, 'graph, 'tier, 'pair, 'reg, S> {
        Apply {
            types: self.types,
            scratch: self.scratch,
            lay: self.lay,
            shapes: self.shapes,
            facts: self,
        }
    }
}

/// [`Pass::applying`]'s application.
pub(super) type Applying<'f, 'p, 'o, 'x, 'graph, 'tier, 'pair, 'reg, S> = Apply<
    'f,
    'p,
    'x,
    'graph,
    'tier,
    'pair,
    'reg,
    <S as Store<'o>>::Lay,
    Pass<'p, 'o, 'x, 'graph, 'tier, 'pair, 'reg, S>,
>;

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>> TreeFacts<'p, 'o>
    for Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// The member's tree read off the body's text, its captures the tree's.
    fn member(
        &mut self,
        body: Segment,
        captures: &'o [(u32, Tree<'o>)],
        slot: Slot,
        site: Site,
    ) -> Read<'o, Tree<'o>> {
        let shape = self.shape_at(body);
        self.slot_tree(Scope::Body { shape, captures }, slot, site)
    }

    fn callable(&self, body: Segment) -> StaticCallable<'o> {
        self.callable_of(self.shape_at(body))
    }

    fn signature(&self, body: Segment) -> Option<KType> {
        self.signature_of(self.shape_at(body))
    }

    /// The summary of `callee`, a kept call's callee, walking it first where the walk has not:
    /// `None` where the call does not unfold — the callee is still being typed, or recursive — or
    /// where the walk is typing unfilled code.
    fn summary(&mut self, callee: Segment) -> Read<'o, Option<Tree<'o>>> {
        let callee = self.shape_at(callee);
        if self.unfilled || !self.kept_call(callee)? {
            return Ok(None);
        }
        Ok(self.summary_of(callee).and_then(Summary::last))
    }

    fn held(&self, _: Segment, _: Identity) -> Option<Tree<'o>> {
        None
    }

    fn born(&self, body: Segment) -> Option<crate::scope::Binder> {
        let (parent, _) = self.shapes.parent(body)?;
        let level = self.level_of(parent)?;
        let slot = self.chain[level].shape.birthing(body)?;
        let given = self.giver(self.unknown_at(level, slot))?;
        matches!(given, crate::scope::Giver::Statement(_)).then_some(crate::scope::Binder {
            body: parent,
            at: crate::scope::BinderAt::Slot(slot),
        })
    }

    fn bound(&self, _: crate::scope::Unknown) -> Option<crate::scope::Bound<'o>> {
        None
    }

    /// The walk binds nothing, so a type stands as it is.
    fn rebind(&self, _: Segment, _: DeclaredType<Parametric>) -> crate::scope::Closed {
        crate::scope::Closed::Same
    }

    /// The fit the walk memoized, its gathering's tag gathered.
    fn fitted(&mut self, key: (KType, Identity)) -> Option<Fit> {
        let (from, held, revealed, tag) = self.view_trees.get(&key).copied()?;
        self.gather(tag);
        Some((from, held, revealed))
    }

    fn file_fit(&mut self, key: (KType, Identity), (from, held, revealed): Fit) {
        let tag = self.innermost();
        self.view_trees.insert(key, (from, held, revealed, tag));
    }

    /// What the walk memoized the view to bind, its gathering's tag gathered.
    fn viewed(&mut self, identity: Identity) -> Option<Option<Exposure<'o, 'p>>> {
        let (viewed, tag) = self.views.get(&identity).copied()?;
        self.gather(tag);
        Some(viewed)
    }

    fn file_viewed(&mut self, identity: Identity, viewed: Option<Exposure<'o, 'p>>) {
        let tag = self.innermost();
        self.views.entry(identity).or_insert((viewed, tag));
    }

    fn note(&self, note: Note) {
        #[cfg(test)]
        super::count(|counts| match note {
            Note::Fit => {
                counts.source_reads += 1;
                counts.fits += 1;
            }
            Note::ViewRead => counts.view_reads += 1,
            Note::ChainLabels(len) => counts.chain_labels += len,
        });
        #[cfg(not(test))]
        let _ = note;
    }
}

/// Whether the binder at `slot` of `shape` keeps the scheme of the quantified callable it births,
/// which is then born quantified: a registration, or a plain `LET` but the last statement of a
/// callable body, an arm or a quote's code, which is an instance site, as the walk's `bound` reads
/// it.
fn keeps_scheme(shape: &BodyShape<'_>, slot: Slot) -> bool {
    if shape.registration(slot).is_some() {
        return true;
    }
    let Some(index) = shape.position_of(slot).statement_index() else {
        return false;
    };
    let plain = shape.statement_form(index) == Some(crate::parse::BuiltinShapeId::LetValue);
    let tail = matches!(
        shape.kind(),
        ShapeKind::Callable | ShapeKind::Block | ShapeKind::Code
    ) && index + 1 == shape.body().len();
    plain && !tail
}

/// Whether the load follows `tree`, a module's content tree a call passes: one whose term over the
/// caller's names a binding can apply to the content a run binds. It is load content, a closed tree
/// whose bare member is a body or a view; a retype at a closed type over a followed tree; a leaf on
/// a binder of a body on the call's lexical chain, read through any chain of members; the holder
/// of a call the load does not unfold, which passes what an answer gives the holder; an arm's `it`
/// over a closed or followed scrutinee; or a record value or a variant whose every part is closed
/// or followed.
///
/// A leaf on a block's parameter — a surfaced name its operand's tree reads nothing for, an arm's
/// `it` the walk could not build a node for — is not followed, nor is a view over a leaf, a
/// wrapping body or knot over one, or a leaf of another run. Those are the
/// [view](../../../roadmap/module-tracing/views-traced.md) and
/// [partial evaluation](../../../roadmap/one-build/partial-evaluation.md) items'.
fn followed(
    types: &crate::values::Chain<'_, '_, '_, '_>,
    shapes: &crate::scope::Shapes<'_>,
    tree: Tree<'_>,
) -> bool {
    let on_block_parameter = |binder: Binder| {
        let shape = shapes.shape_at(binder.body);
        shape.kind() == ShapeKind::Block
            && matches!(binder.at, BinderAt::Slot(slot) if shape.position_of(slot) == Position::PARAMETER)
    };
    match tree {
        _ if tree.closed() => matches!(tree.bare(), Tree::Body { .. } | Tree::View { .. }),
        Tree::Retyped {
            carried, source, ..
        } => judge::static_of(types, carried).is_some() && followed(types, shapes, *source),
        Tree::Leaf(Leaf::Bound {
            binder,
            within: None,
            ..
        }) => !on_block_parameter(binder),
        Tree::Leaf(Leaf::Call {
            holder: Some(holder),
            chain: [],
            ..
        }) => !on_block_parameter(holder),
        Tree::Arm { arm, .. } => arm.scrutinee.closed() || followed(types, shapes, arm.scrutinee),
        Tree::Building { built, .. } => {
            (built.parts()).all(|part| part.tree.closed() || followed(types, shapes, part.tree))
        }
        _ => false,
    }
}
