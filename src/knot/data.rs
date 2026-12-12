//! A knot's data members: a `LET` whose right-hand side, through one-part groups, is a list, dict or
//! record literal, a nominal construction `(Head payload)`, or a quote whose `$` name reads a fellow
//! member.
//!
//! **Staging** reads a member's right-hand side into scratch with no writer in reach. A literal waits
//! to be lowered; a mention of a fellow member is an edge; any other mention is the word the
//! activation reads, or a refusal while its binder runs; a `FN` that captures a fellow member is a
//! function node of the knot, and a quote whose `$` name reads one is a code node; a part the walk
//! cannot build itself — a call, a keyword use, any other `FN` or quote — is asked of the caller's
//! evaluator by site. Every constructor on the path from a member's root to a fellow mention or
//! such a `FN` or quote is an anonymous node of the same knot; that node, the function node and the
//! code node are indexed after the members in the order the walk meets them, and the cell that held
//! each holds an edge. A nested constructor with no edge below it stays an ordinary value. A list
//! item `..x` is staged as a spread of its source: an edge to a fellow list node, or a list value;
//! a spread of anything else refuses the tie.
//!
//! **Memos** follow the nominal cut. A function's memo is its signature type, a code node's its
//! carried type and a tagged node's the head it names, all known before the knot exists. A *derived* node's memo is read
//! off its cells, an edge contributing its target's memo: a container's is what the plain door of
//! its kind would memoize, and a construction through a family's is the application the
//! construction rule solves from its payload. So derived memos are computed in reverse topological
//! order over the edges between derived nodes, and a cycle of derived nodes alone has no finite
//! type and refuses the tie.
//!
//! **Constructions** are checked by [`values::construction`](crate::values::construction), the one
//! rule an ordinary construction goes through too, before anything is written.
//!
//! **Spreads.** A spread contributes its source's element type to its list's memo, and its edge is
//! an edge between derived nodes, so a cycle of spreads is a cycle of derived nodes, refused. A list
//! node that spreads is laid as a view ([`List::linked_pieces`]) after every fellow it spreads, its
//! own runs' edges resolved through the member that reads it.

use crate::memory::{BumpAllocator, BumpVec, KnotPlan, Writer, strongly_connected_components};
use crate::parse::{ExpressionPart, KExpression, KLiteral, ListItem};
use crate::scope::{BodyShape, CaptureSource, Component, Coordinate, ShapeKind, Site, Target};
use crate::symbols::BinderSymbol;
use crate::type_lattice::{DeclaredType, KType, TypeNode, satisfied_by};
use crate::values::{
    CALL_ONLY, Chain, Circular, ConstructionRefused, Dict, Key, Link, LinkedPiece, List, Piece,
    Record, Retype, Tagged, TypeValue, Value, construction, dict_type, held_in, kept_entries,
    list_type, part_ktype, record_type, retype_target_as, solves_identity,
};

use super::{Eager, KReading, KValue, Knotted, Supplied};
use crate::scope::Untieable;

/// One part of a data member's right-hand side, read and not yet written.
pub(super) enum Staged<'step, 'graph, 'cell, 'x> {
    /// A scalar or string literal, lowered where it is written.
    Literal(&'step ExpressionPart<'step>),
    Value(KValue<'graph, 'cell>),
    /// The knot node at this index.
    Edge(u32),
    /// A list's items, each a part or a [`Spread`](Staged::Spread).
    List(BumpVec<'x, Staged<'step, 'graph, 'cell, 'x>>),
    /// A list item `..source`, at `site`: an edge to a fellow list node, or a list value. Only
    /// ever a list's item.
    Spread {
        site: Site,
        source: &'x Staged<'step, 'graph, 'cell, 'x>,
    },
    /// Entries in written order, each key kept only at its last occurrence.
    Dict(BumpVec<'x, (Key<'x>, Staged<'step, 'graph, 'cell, 'x>)>),
    Record(BumpVec<'x, (BinderSymbol, Staged<'step, 'graph, 'cell, 'x>)>),
    /// A nominal construction at `site`.
    Tagged {
        head: &'cell TypeValue,
        site: Site,
        payload: &'x Staged<'step, 'graph, 'cell, 'x>,
    },
    /// A `FN` that captures a fellow member: a function node of this knot, running `body`. Only
    /// ever a node's shape, reached through an edge.
    Function(&'step BodyShape<'step>),
    /// A quote whose `$` name reads a fellow member: a code node of this knot over code shape
    /// `shape`, the quote at `site` of the activation's shape. Only ever a node's shape — a
    /// member's own, or one reached through an edge.
    Code {
        site: Site,
        shape: &'step BodyShape<'step>,
    },
}

/// A staged data node: the member whose right-hand side holds it, and its constructor.
pub(super) struct Node<'step, 'graph, 'cell, 'x> {
    pub owner: u32,
    pub shape: Staged<'step, 'graph, 'cell, 'x>,
}

/// Every knot node by index: `None` for a function member, otherwise a data node or a function node
/// a data member holds.
pub(super) type Nodes<'step, 'graph, 'cell, 'x> =
    BumpVec<'x, Option<Node<'step, 'graph, 'cell, 'x>>>;

impl<'step> Node<'step, '_, '_, '_> {
    /// The callable body this node runs, if it is a function node.
    pub(super) fn function(&self) -> Option<&'step BodyShape<'step>> {
        match self.shape {
            Staged::Function(body) => Some(body),
            _ => None,
        }
    }

    /// The quote's site and its code shape, if this is a code node.
    pub(super) fn code(&self) -> Option<(Site, &'step BodyShape<'step>)> {
        match self.shape {
            Staged::Code { site, shape } => Some((site, shape)),
            _ => None,
        }
    }
}

/// The node a data member's right-hand side is rooted at, through one-part groups: a list, dict or
/// record literal, a nominal construction, or a quote whose `$` name reads a fellow member. `None`
/// for anything else.
pub(super) fn root<'step>(
    shape: &BodyShape<'step>,
    part: &'step ExpressionPart<'step>,
) -> Option<&'step ExpressionPart<'step>> {
    match part {
        ExpressionPart::ListLiteral(_)
        | ExpressionPart::DictLiteral(_)
        | ExpressionPart::RecordLiteral(_) => Some(part),
        ExpressionPart::QuotedExpression(_) => fellow_quote(shape, part).map(|_| part),
        ExpressionPart::Expression(node) => match node.parts {
            [only] if node.cache().builtin_shape().is_none() => root(shape, &only.value),
            _ => construction_parts(shape, node).map(|_| part),
        },
        _ => None,
    }
}

/// A nominal construction's head and payload: a formless two-part node whose head is a type name
/// the shape reads.
fn construction_parts<'step>(
    shape: &BodyShape<'step>,
    node: &'step KExpression<'step>,
) -> Option<(&'step ExpressionPart<'step>, &'step ExpressionPart<'step>)> {
    match node.parts {
        [head, payload]
            if node.cache().builtin_shape().is_none()
                && matches!(head.value, ExpressionPart::Type(_))
                && shape.mention(shape.site(&head.value)).is_some() =>
        {
            Some((&head.value, &payload.value))
        }
        _ => None,
    }
}

/// The body of `node` when it is a callable that captures a fellow member — a node of the knot
/// being tied. A capture is a `Member` source exactly when it names a fellow of the component its
/// statement's binder sits in, which is the component the walk is tying.
fn fellow_lambda<'step>(
    shape: &BodyShape<'step>,
    node: &KExpression<'step>,
) -> Option<&'step BodyShape<'step>> {
    let body = shape.nested(shape.site_of_body(node)?)?;
    let fellow = body
        .captures()
        .iter()
        .any(|capture| matches!(capture.source, CaptureSource::Member { .. }));
    (body.kind() == ShapeKind::Callable && fellow).then_some(body)
}

/// The quote `part`'s site and its code shape when a `$` name in it reads a fellow member — a node
/// of the knot being tied, as [`fellow_lambda`]'s callable is.
fn fellow_quote<'step>(
    shape: &BodyShape<'step>,
    part: &ExpressionPart<'step>,
) -> Option<(Site, &'step BodyShape<'step>)> {
    let ExpressionPart::QuotedExpression(_) = part else {
        return None;
    };
    let site = shape.site(part);
    let code = shape.nested(site)?;
    let fellow = code
        .captures()
        .iter()
        .any(|capture| matches!(capture.source, CaptureSource::Member { .. }));
    (code.kind() == ShapeKind::Code && fellow).then_some((site, code))
}

/// The walk over data members' right-hand sides.
pub(super) struct Stager<'stage, 'step, 'graph, 'cell> {
    activation: &'stage KReading<'step, 'graph, 'cell>,
    component: &'stage Component<'step>,
    scratch: BumpAllocator<'stage>,
    eager: &'stage mut Eager<'stage, 'graph, 'cell>,
    nodes: Nodes<'step, 'graph, 'cell, 'stage>,
    /// The member whose right-hand side is being walked.
    owner: u32,
    /// The first part the caller had not evaluated. The walk goes on past it on a placeholder, so
    /// `eager` is asked for every such part in one attempt, and the staging is refused at its end.
    refused: Option<Untieable<'static>>,
}

impl<'stage, 'step, 'graph, 'cell> Stager<'stage, 'step, 'graph, 'cell> {
    /// Stage each member whose root is `Some`, into a node run whose first `roots.len()` indices
    /// are the members.
    ///
    /// Every part only the caller can evaluate is asked of `eager` before the staging is refused on
    /// the first it could not answer, so one refusal names them all by the sites `eager` saw.
    pub(super) fn nodes(
        activation: &'stage KReading<'step, 'graph, 'cell>,
        component: &'stage Component<'step>,
        roots: &[Option<&'step ExpressionPart<'step>>],
        scratch: BumpAllocator<'stage>,
        eager: &'stage mut Eager<'stage, 'graph, 'cell>,
    ) -> Result<Nodes<'step, 'graph, 'cell, 'stage>, Untieable<'static>> {
        let mut nodes = BumpVec::with_capacity_in(roots.len(), scratch);
        nodes.extend(roots.iter().map(|_| None));
        let mut stager = Stager {
            activation,
            component,
            scratch,
            eager,
            nodes,
            owner: 0,
            refused: None,
        };
        let staged = stager.roots(roots);
        // A placeholder can mislead what follows it, so an unevaluated part outranks every later
        // refusal.
        if let Some(refused) = stager.refused {
            return Err(refused);
        }
        staged?;
        let names = |owner: u32| {
            activation
                .shape()
                .slot_name(component.members[owner as usize])
        };
        // A spread's edge names a list node alone: not a function or code node, nor a node of
        // another constructor.
        for node in stager.nodes.iter().flatten() {
            let Staged::List(items) = &node.shape else {
                continue;
            };
            for item in items.iter() {
                if let Staged::Spread { site, source } = item
                    && let Staged::Edge(target) = source
                    && !matches!(
                        stager.nodes[*target as usize],
                        Some(Node {
                            shape: Staged::List(_),
                            ..
                        })
                    )
                {
                    return Err(Untieable::NotAList {
                        name: names(node.owner),
                        site: *site,
                    });
                }
            }
        }
        Ok(stager.nodes)
    }

    fn roots(
        &mut self,
        roots: &[Option<&'step ExpressionPart<'step>>],
    ) -> Result<(), Untieable<'static>> {
        for (index, root) in roots.iter().enumerate() {
            let Some(root) = root else { continue };
            self.owner = index as u32;
            let shape = self.part(root, true)?;
            self.nodes[index] = Some(Node {
                owner: index as u32,
                shape,
            });
        }
        Ok(())
    }

    /// Record that the part at `site` is still the caller's to evaluate, if it is the first.
    fn unevaluated(&mut self, site: Site) {
        let name = self.name();
        self.refused.get_or_insert(Untieable::Eager { name, site });
    }

    fn name(&self) -> BinderSymbol {
        let slot = self.component.members[self.owner as usize];
        self.activation.shape().slot_name(slot)
    }

    /// `part` staged; at a member's `root`, a constructor is returned as the member's own node.
    fn part(
        &mut self,
        part: &'step ExpressionPart<'step>,
        root: bool,
    ) -> Result<Staged<'step, 'graph, 'cell, 'stage>, Untieable<'static>> {
        let shape = self.activation.shape();
        let scratch = self.scratch;
        let staged = match part {
            ExpressionPart::Literal(_) => return Ok(Staged::Literal(part)),
            ExpressionPart::QuotedExpression(_) => {
                let Some((site, shape)) = fellow_quote(shape, part) else {
                    return self.evaluate(part);
                };
                let staged = Staged::Code { site, shape };
                if root {
                    return Ok(staged);
                }
                let index = self.nodes.len() as u32;
                self.nodes.push(Some(Node {
                    owner: self.owner,
                    shape: staged,
                }));
                return Ok(Staged::Edge(index));
            }
            ExpressionPart::MarkedName(..)
            | ExpressionPart::MarkedUse(..)
            | ExpressionPart::FilledUse(..)
            | ExpressionPart::Splice(_) => {
                unreachable!("the shape builder refuses a mark outside a quote value")
            }
            ExpressionPart::Identifier(_) | ExpressionPart::Type(_) => {
                return match shape.mention(shape.site(part)) {
                    Some(mention) => self.read(mention.name, mention.coordinate),
                    None => self.evaluate(part),
                };
            }
            ExpressionPart::Expression(node) => {
                if let [only] = node.parts
                    && node.cache().builtin_shape().is_none()
                {
                    return self.part(&only.value, root);
                }
                if let Some(body) = fellow_lambda(shape, node) {
                    let index = self.nodes.len() as u32;
                    self.nodes.push(Some(Node {
                        owner: self.owner,
                        shape: Staged::Function(body),
                    }));
                    return Ok(Staged::Edge(index));
                }
                let Some((head, payload)) = construction_parts(shape, node) else {
                    return self.evaluate(part);
                };
                let mention = shape
                    .mention(shape.site(head))
                    .expect("a construction head is read");
                let head = match self.read(mention.name, mention.coordinate)? {
                    Staged::Value(Value::Type(head)) => head,
                    Staged::Value(other) => {
                        return Err(Untieable::Construction {
                            name: self.name(),
                            site: shape.site(part),
                            refused: ConstructionRefused::NotConstructible(other.concrete_ktype()),
                        });
                    }
                    _ => unreachable!(
                        "a type name reads no member of the component: `tie` admits value binders alone"
                    ),
                };
                let payload = self.part(payload, false)?;
                Staged::Tagged {
                    head,
                    site: shape.site(part),
                    payload: scratch.alloc(payload),
                }
            }
            ExpressionPart::ListLiteral(items) => {
                let mut staged = BumpVec::with_capacity_in(items.len(), scratch);
                for item in items.iter() {
                    let part = self.part(item.part(), false)?;
                    staged.push(match item {
                        ListItem::Part(_) => part,
                        ListItem::Spread(source) => {
                            let site = shape.site(source);
                            self.spreadable(site, &part)?;
                            Staged::Spread {
                                site,
                                source: scratch.alloc(part),
                            }
                        }
                    });
                }
                Staged::List(staged)
            }
            ExpressionPart::DictLiteral(pairs) => {
                let mut keys = BumpVec::with_capacity_in(pairs.len(), scratch);
                for (key, _) in pairs.iter() {
                    keys.push((self.key(key)?, ()));
                }
                let mut kept = kept_entries(&keys, scratch);
                kept.sort_unstable();
                let mut entries = BumpVec::with_capacity_in(kept.len(), scratch);
                for at in kept {
                    entries.push((keys[at].0, self.part(&pairs[at].1, false)?));
                }
                Staged::Dict(entries)
            }
            ExpressionPart::RecordLiteral(fields) => {
                let mut staged = BumpVec::with_capacity_in(fields.len(), scratch);
                for (name, value) in fields.iter() {
                    staged.push((*name, self.part(value, false)?));
                }
                Staged::Record(staged)
            }
            // A template is a string or a plain record built from its braces, never a constructor.
            ExpressionPart::Keyword(_)
            | ExpressionPart::SigiledTypeExpr(_)
            | ExpressionPart::RecordType(_)
            | ExpressionPart::Template(_) => return self.evaluate(part),
        };
        let mut edged = false;
        each_child(&staged, |child| edged |= matches!(child, Staged::Edge(_)));
        if root || !edged {
            return Ok(staged);
        }
        let index = self.nodes.len() as u32;
        self.nodes.push(Some(Node {
            owner: self.owner,
            shape: staged,
        }));
        Ok(Staged::Edge(index))
    }

    /// Refuse a spread's staged `source` at `site` where it is no list: a value or a constructor of
    /// another kind. An edge is checked once every member is staged ([`nodes`](Self::nodes)).
    fn spreadable(
        &self,
        site: Site,
        source: &Staged<'step, 'graph, 'cell, 'stage>,
    ) -> Result<(), Untieable<'static>> {
        let listed = match source {
            Staged::Value(value) => {
                matches!(value, Value::List(_))
                    || matches!(value.as_circular(), Some((_, Circular::List(_))))
            }
            // An edge is checked once every member is staged.
            Staged::List(_) | Staged::Edge(_) => true,
            _ => false,
        };
        match listed {
            true => Ok(()),
            false => Err(Untieable::NotAList {
                name: self.name(),
                site,
            }),
        }
    }

    /// A mention read: an edge for a member of the component, the activation's word otherwise.
    fn read(
        &self,
        name: BinderSymbol,
        coordinate: Coordinate,
    ) -> Result<Staged<'step, 'graph, 'cell, 'stage>, Untieable<'static>> {
        if let Coordinate::Activation {
            hops: 0,
            target: Target::Local(slot),
        } = coordinate
            && let Ok(index) = self.component.members.binary_search(&slot)
        {
            return Ok(Staged::Edge(index as u32));
        }
        let _ = name;
        Ok(Staged::Value(self.activation.read(coordinate)))
    }

    /// A part only the caller can evaluate.
    fn evaluate(
        &mut self,
        part: &'step ExpressionPart<'step>,
    ) -> Result<Staged<'step, 'graph, 'cell, 'stage>, Untieable<'static>> {
        let site = self.activation.shape().site(part);
        match (self.eager)(site, Some(part)) {
            Some(Supplied::Value(value)) => Ok(Staged::Value(value)),
            Some(Supplied::Body(_)) => unreachable!("a data member's part is a value"),
            None => {
                self.unevaluated(site);
                Ok(Staged::Value(Value::Null))
            }
        }
    }

    /// A dict key: a scalar literal as lowering builds it, else the value the caller evaluates.
    fn key(
        &mut self,
        part: &'step ExpressionPart<'step>,
    ) -> Result<Key<'stage>, Untieable<'static>> {
        let site = self.activation.shape().site(part);
        let key = match part {
            ExpressionPart::Literal(KLiteral::String(literal)) => Ok(Key::str(literal)),
            ExpressionPart::Literal(KLiteral::Number(number)) => Key::number(*number),
            ExpressionPart::Literal(KLiteral::Boolean(flag)) => Ok(Key::bool(*flag)),
            _ => match (self.eager)(site, Some(part)) {
                Some(Supplied::Value(value)) => Key::of(&value, self.scratch),
                Some(Supplied::Body(_)) => unreachable!("a dict key is a value"),
                None => {
                    self.unevaluated(site);
                    return Ok(Key::bool(false));
                }
            },
        };
        key.map_err(|rejected| Untieable::Key {
            name: self.name(),
            site,
            rejected,
        })
    }
}

/// Visit a staged constructor's direct children: list items, dict and record values, a payload.
fn each_child<'a, 'step, 'graph, 'cell, 'x>(
    staged: &'a Staged<'step, 'graph, 'cell, 'x>,
    mut visit: impl FnMut(&'a Staged<'step, 'graph, 'cell, 'x>),
) {
    match staged {
        // A spread's source is the list's child, the spread no constructor.
        Staged::List(items) => items.iter().for_each(|item| match item {
            Staged::Spread { source, .. } => visit(source),
            item => visit(item),
        }),
        Staged::Dict(entries) => entries.iter().for_each(|(_, value)| visit(value)),
        Staged::Record(fields) => fields.iter().for_each(|(_, value)| visit(value)),
        Staged::Tagged { payload, .. } => visit(payload),
        Staged::Literal(_)
        | Staged::Value(_)
        | Staged::Edge(_)
        | Staged::Spread { .. }
        | Staged::Function(_)
        | Staged::Code { .. } => {}
    }
}

/// Whether a staged node's memo is derived from its cells: a container, or a construction whose
/// head solves its identity from its payload. Any other tagged node is a cut.
fn is_derived(staged: &Staged<'_, '_, '_, '_>, types: &Chain<'_, '_, '_, '_>) -> bool {
    match staged {
        Staged::List(_) | Staged::Dict(_) | Staged::Record(_) => true,
        Staged::Tagged { head, .. } => solves_identity(types, head.handle()),
        _ => false,
    }
}

/// Every node's memo: `memos[i]` is `Some` for a function node on entry, and on success every
/// node's memo is `Some`. Member `i`'s root is born at `annotations[i]`'s retype of its memo, by
/// `retypes[i]` where the load recorded it, set
/// before any fellow derives its own over an edge into it. A cycle of derived nodes refuses with the members holding it, and a
/// construction the rule refuses while its memo is derived refuses as it would at the check.
pub(super) fn memos<'x>(
    nodes: &Nodes<'_, '_, '_, '_>,
    memos: &mut [Option<DeclaredType<KType>>],
    (annotations, retypes): (&[Option<KType>], &[Option<Retype>]),
    names: &dyn Fn(u32) -> BinderSymbol,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
) -> Result<(), Untieable<'x>> {
    // A member's root is born at its annotation where its own memo satisfies it; where it does
    // not, the slot's annotation faults as at the top level.
    let annotated = |index: usize, memo: KType| match annotations.get(index).copied().flatten() {
        Some(annotation) if satisfied_by(types, scratch, annotation, memo) => {
            let retype = retypes.get(index).copied().flatten();
            retype_target_as(types, scratch, memo.into(), annotation, retype)
                .as_type()
                .expect("a data node's memo is concrete")
        }
        _ => memo,
    };
    let derived = |node: &Option<Node<'_, '_, '_, '_>>| {
        node.as_ref()
            .is_some_and(|node| is_derived(&node.shape, types))
    };
    for (index, node) in nodes.iter().enumerate() {
        if let Some(Node {
            shape: Staged::Tagged { head, .. },
            ..
        }) = node
            && !derived(node)
        {
            memos[index] = Some(annotated(index, head.handle()).into());
        }
    }
    let mut rows: BumpVec<'x, BumpVec<'x, usize>> = BumpVec::with_capacity_in(nodes.len(), scratch);
    for node in nodes.iter() {
        let mut row = BumpVec::new_in(scratch);
        if let Some(node) = node.as_ref().filter(|node| is_derived(&node.shape, types)) {
            each_child(&node.shape, |child| {
                if let Staged::Edge(target) = child
                    && derived(&nodes[*target as usize])
                {
                    row.push(*target as usize);
                }
            });
        }
        rows.push(row);
    }
    let mut edges: BumpVec<'x, &[usize]> = BumpVec::with_capacity_in(rows.len(), scratch);
    edges.extend(rows.iter().map(|row| row.as_slice()));
    for component in strongly_connected_components(scratch, &edges) {
        let first = component[0];
        if component.len() > 1 || edges[first].contains(&first) {
            let mut owners: BumpVec<'x, u32> = BumpVec::with_capacity_in(component.len(), scratch);
            owners.extend(component.iter().map(|node| {
                nodes[*node]
                    .as_ref()
                    .expect("a derived node is a data node")
                    .owner
            }));
            owners.sort_unstable();
            owners.dedup();
            let mut listed = BumpVec::with_capacity_in(owners.len(), scratch);
            listed.extend(owners.iter().map(|owner| names(*owner)));
            return Err(Untieable::TypeCycle {
                names: scratch.alloc_slice_copy(&listed),
            });
        }
        if let Some(node) = nodes[first]
            .as_ref()
            .filter(|node| is_derived(&node.shape, types))
        {
            let memo =
                staged_type(&node.shape, memos, types, scratch).map_err(|(site, refused)| {
                    Untieable::Construction {
                        name: names(node.owner),
                        site,
                        refused,
                    }
                })?;
            memos[first] = Some(annotated(first, memo).into());
        }
    }
    Ok(())
}

/// The type a staged part's value memoizes, by the rule the plain door of its kind derives its memo
/// by — so a nested construction checked here is the one [`write()`] builds — an edge its target's
/// memo, which is derived first. A construction through a family takes the application the rule
/// solves, and one the rule refuses comes back with its site.
fn staged_type(
    staged: &Staged<'_, '_, '_, '_>,
    memos: &[Option<DeclaredType<KType>>],
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Result<KType, (Site, ConstructionRefused)> {
    let of = |staged| staged_type(staged, memos, types, scratch);
    Ok(match staged {
        Staged::Literal(part) => part_ktype(part, types, scratch).expect("a literal has a type"),
        Staged::Value(value) => value.concrete_ktype(),
        // A data node names no quantified sibling: reading one is a call's head alone.
        Staged::Edge(target) => memos[*target as usize]
            .expect("a referent's memo is derived first")
            .as_type()
            .expect(CALL_ONLY),
        // A spread stands for its source's elements by their element type.
        Staged::List(items) => {
            let mut cells = BumpVec::with_capacity_in(items.len(), scratch);
            for item in items.iter() {
                cells.push(match item {
                    Staged::Spread { source, .. } => match types.node(of(source)?) {
                        TypeNode::List { element } => element,
                        _ => unreachable!(
                            "a spread's source is a list: the staging refuses any other"
                        ),
                    },
                    item => of(item)?,
                });
            }
            list_type(types, scratch, cells.iter().copied())
        }
        Staged::Dict(entries) => {
            let mut cells = BumpVec::with_capacity_in(entries.len(), scratch);
            for (key, value) in entries.iter() {
                cells.push((key.ktype(), of(value)?));
            }
            dict_type(types, scratch, cells.iter().copied())
        }
        Staged::Record(fields) => {
            let mut cells = BumpVec::with_capacity_in(fields.len(), scratch);
            for (name, value) in fields.iter() {
                cells.push((*name, of(value)?));
            }
            record_type(types, scratch, cells.iter().copied())
        }
        Staged::Tagged {
            head,
            site,
            payload,
        } if solves_identity(types, head.handle()) => {
            construction(types, scratch, head.handle(), of(payload)?)
                .map_err(|refused| (*site, refused))?
        }
        Staged::Tagged { head, .. } => head.handle(),
        Staged::Spread { .. } => unreachable!("a spread is only a list's item"),
        Staged::Function(_) | Staged::Code { .. } => {
            unreachable!("a function or a quote sits only at a node, whose memo is its own")
        }
    })
}

/// Check every construction the nodes hold — a tagged node over its payload's memo, and every
/// ordinary construction below — in node order, depth first.
pub(super) fn check(
    nodes: &Nodes<'_, '_, '_, '_>,
    memos: &[Option<DeclaredType<KType>>],
    names: &dyn Fn(u32) -> BinderSymbol,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Result<(), Untieable<'static>> {
    fn walk(
        staged: &Staged<'_, '_, '_, '_>,
        memos: &[Option<DeclaredType<KType>>],
        name: BinderSymbol,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
    ) -> Result<(), Untieable<'static>> {
        if let Staged::Tagged {
            head,
            site,
            payload,
        } = staged
        {
            let refusal = |(site, refused)| Untieable::Construction {
                name,
                site,
                refused,
            };
            let payload = staged_type(payload, memos, types, scratch).map_err(refusal)?;
            construction(types, scratch, head.handle(), payload)
                .map_err(|refused| refusal((*site, refused)))?;
        }
        let mut refused = Ok(());
        each_child(staged, |child| {
            if refused.is_ok() && !matches!(child, Staged::Edge(_)) {
                refused = walk(child, memos, name, types, scratch);
            }
        });
        refused
    }
    for node in nodes.iter().flatten() {
        walk(&node.shape, memos, names(node.owner), types, scratch)?;
    }
    Ok(())
}

/// A checked staged part laid down as a value in `writer`'s region.
fn write<'graph, 'cell>(
    writer: Writer<'cell, '_>,
    staged: &Staged<'_, 'graph, 'cell, '_>,
    types: &Chain<'_, 'cell, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> KValue<'graph, 'cell> {
    let value = |staged| write(writer, staged, types, scratch);
    match staged {
        Staged::Literal(part) => {
            Value::lower_part(writer, part, types, scratch).expect("a literal lowers")
        }
        Staged::Value(value) => *value,
        Staged::Edge(_) => unreachable!("an edge sits only directly in a node"),
        Staged::List(items) if items.iter().any(spread) => {
            let mut cells = BumpVec::with_capacity_in(items.len(), scratch);
            cells.extend(items.iter().map(|item| match item {
                Staged::Spread { source, .. } => value(source),
                item => value(item),
            }));
            let pieces = pieces(
                items,
                scratch,
                |run| Piece::Items(&cells[run]),
                |at| Piece::Spread(cells[at]),
            );
            Value::List(List::concatenated(writer, &pieces, types, scratch))
        }
        Staged::List(items) => {
            let mut cells = BumpVec::with_capacity_in(items.len(), scratch);
            cells.extend(items.iter().map(value));
            Value::List(List::new(writer, cells.iter().copied(), types, scratch))
        }
        Staged::Dict(entries) => {
            let mut cells = BumpVec::with_capacity_in(entries.len(), scratch);
            cells.extend(entries.iter().map(|(key, cell)| (*key, value(cell))));
            Value::Dict(Dict::new(writer, &cells, types, scratch))
        }
        Staged::Record(fields) => {
            let mut cells = BumpVec::with_capacity_in(fields.len(), scratch);
            cells.extend(fields.iter().map(|(name, cell)| (*name, value(cell))));
            Value::Record(Record::new(writer, &cells, types, scratch))
        }
        Staged::Tagged { head, payload, .. } => Value::Tagged(
            Tagged::construct(writer, head, value(payload), types, scratch)
                .expect("every construction is checked before the first write"),
        ),
        Staged::Spread { .. } => unreachable!("a spread is only a list's item"),
        Staged::Function(_) | Staged::Code { .. } => {
            unreachable!("a function or a quote sits only at a node, reached through an edge")
        }
    }
}

/// Whether a list item is a spread.
fn spread(item: &Staged<'_, '_, '_, '_>) -> bool {
    matches!(item, Staged::Spread { .. })
}

/// A list's items as the pieces of a concatenation, in `scratch`: each run of items between two
/// spreads by its range, through `items`, and each spread by its index, through `spread`.
fn pieces<'x, P>(
    staged: &[Staged<'_, '_, '_, '_>],
    scratch: BumpAllocator<'x>,
    mut items: impl FnMut(std::ops::Range<usize>) -> P,
    mut spread: impl FnMut(usize) -> P,
) -> BumpVec<'x, P> {
    let mut pieces = BumpVec::new_in(scratch);
    let mut run = 0;
    for (at, item) in staged.iter().enumerate() {
        if self::spread(item) {
            if run < at {
                pieces.push(items(run..at));
            }
            pieces.push(spread(at));
            run = at + 1;
        }
    }
    if run < staged.len() {
        pieces.push(items(run..staged.len()));
    }
    pieces
}

/// A node's cell: an edge through `plan`, or a staged value written.
fn link<'graph, 'cell>(
    writer: Writer<'cell, '_>,
    staged: &Staged<'_, 'graph, 'cell, '_>,
    plan: &KnotPlan,
    types: &Chain<'_, 'cell, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Link<'cell, Knotted<'graph, 'cell>> {
    match staged {
        Staged::Edge(target) => Link::Edge(
            plan.edge(*target)
                .expect("a node index is below the knot's count"),
        ),
        other => Link::Value(write(writer, other, types, scratch)),
    }
}

/// A data node laid down: its node, beside whether its cells may hide a field, which a fellow
/// spreading it reads.
pub(super) type Laid<'graph, 'cell> = (Circular<'cell, Knotted<'graph, 'cell>>, bool);

/// A checked data node laid down in `writer`'s region under its memo, every fellow it spreads
/// laid already in `laid`.
pub(super) fn lay_down<'graph, 'cell>(
    writer: Writer<'cell, '_>,
    node: &Node<'_, 'graph, 'cell, '_>,
    memo: KType,
    (plan, laid): (&KnotPlan, &[Option<Laid<'graph, 'cell>>]),
    types: &Chain<'_, 'cell, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Laid<'graph, 'cell> {
    let cell = |staged| link(writer, staged, plan, types, scratch);
    // A list's or dict's value cell is held at its view under the node's memo.
    let held = |staged| match cell(staged) {
        Link::Value(value) => Link::Value(held_in(writer, types, scratch, value, memo)),
        edge => edge,
    };
    let circular = match &node.shape {
        Staged::List(items) => {
            let mut cells = BumpVec::with_capacity_in(items.len(), scratch);
            // A spread's place holds nothing: the pieces read the runs between spreads alone.
            cells.extend(items.iter().map(|item| match item {
                Staged::Spread { .. } => Link::Value(Value::Null),
                item => held(item),
            }));
            let pieces = pieces(
                items,
                scratch,
                |run| LinkedPiece::Items(&cells[run]),
                |at| {
                    let Staged::Spread { source, .. } = &items[at] else {
                        unreachable!("a piece's index is a spread's")
                    };
                    match source {
                        Staged::Edge(target) => match laid[*target as usize] {
                            Some((Circular::List(fellow), hides)) => {
                                LinkedPiece::Fellow(fellow, hides)
                            }
                            _ => unreachable!(
                                "a spread fellow is a list node, laid before its spreader"
                            ),
                        },
                        source => LinkedPiece::Spread(write(writer, source, types, scratch)),
                    }
                },
            );
            let (list, hides) = List::linked_pieces(writer, &pieces, memo, types, scratch);
            return (Circular::List(list), hides);
        }
        Staged::Dict(entries) => {
            let mut cells = BumpVec::with_capacity_in(entries.len(), scratch);
            cells.extend(entries.iter().map(|(key, staged)| (*key, held(staged))));
            Circular::Dict(Dict::linked(writer, &cells, memo, scratch))
        }
        Staged::Record(fields) => {
            let mut cells = BumpVec::with_capacity_in(fields.len(), scratch);
            cells.extend(fields.iter().map(|(name, staged)| (*name, cell(staged))));
            Circular::Record(Record::linked(writer, &cells, memo, scratch))
        }
        Staged::Tagged { payload, .. } => {
            Circular::Tagged(Tagged::linked(writer, cell(payload), memo))
        }
        Staged::Literal(_)
        | Staged::Value(_)
        | Staged::Edge(_)
        | Staged::Spread { .. }
        | Staged::Function(_)
        | Staged::Code { .. } => unreachable!("a data node is a constructor"),
    };
    // A dict, record or tagged node is never spread, so whether it hides goes unread.
    (circular, true)
}

/// The order data nodes are laid in: every list node a node spreads before it. The spreads are
/// acyclic, since a cycle of them is a cycle of derived nodes, refused before.
pub(super) fn lay_order<'x>(
    nodes: &Nodes<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
) -> BumpVec<'x, usize> {
    fn visit(
        nodes: &Nodes<'_, '_, '_, '_>,
        index: usize,
        seen: &mut [bool],
        order: &mut BumpVec<'_, usize>,
    ) {
        if std::mem::replace(&mut seen[index], true) {
            return;
        }
        if let Some(Node {
            shape: Staged::List(items),
            ..
        }) = &nodes[index]
        {
            for item in items.iter() {
                if let Staged::Spread {
                    source: Staged::Edge(target),
                    ..
                } = item
                {
                    visit(nodes, *target as usize, seen, order);
                }
            }
        }
        order.push(index);
    }
    let mut seen = BumpVec::with_capacity_in(nodes.len(), scratch);
    seen.resize(nodes.len(), false);
    let mut order = BumpVec::with_capacity_in(nodes.len(), scratch);
    for index in 0..nodes.len() {
        visit(nodes, index, &mut seen, &mut order);
    }
    order
}
