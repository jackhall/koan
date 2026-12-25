//! The load's half of a `:|` view: over an operand whose content tree it sees all of, the static
//! pass lays every type the run's view would intern in the root — the view's own
//! ([`exposure`](view::exposure)) and each nested module's view — so the run interns none of its
//! own.
//!
//! A view's members are its underlying's, so the lay reads what each cell carries, a [`Carried`],
//! off the underlying's tree: a module body, whose exact signature the pass keeps by body. A view is
//! built over the module under its source's views and header ([`underlying_tree`]), so the lay never
//! reads a member of a view or through a header. Each step follows a slot into its declared type, so
//! the lay ends at any depth. Each member read of a closed body is memoized on the pass by the
//! body's identity.
//!
//! What a `:|` reads of its operand is an [`Operand`](crate::knot::module::view::Operand)
//! ([`operand_of`](super::super::graph::trees::Applying::operand_of), in tree application): the
//! type it carries, its bare member's digest, and that member as a view — a body a transparent
//! view of itself, a closed view by what the load computed for it, and a module a frame binds by
//! what the frame recorded beside its digest. Where no tree shows a cell — a container literal's,
//! a parameter's, a call's the load does not unfold — its exact type stands for it, which says
//! neither whether the module is a view nor what it is. A nested slot pinning every parameter
//! views any module alike, so the load lays it from types alone
//! ([`pinned_view`](view::pinned_view)); one leaving a parameter unpinned is laid over a module
//! whose tree the load sees, through the same nested view tree a member read through the view
//! builds ([`nested_view_tree`](super::super::graph::trees::Applying::nested_view_tree)), and over
//! any other is viewed at run, its carrier keyed on content the load does not see.
//!
//! See [the module design](../../../design/modules.md#the-load-and-the-run).

use std::convert::Infallible;

use crate::elaborate::judge;
use crate::elaborate::signature_member;
use crate::knot::module::coerce::Substitution;
use crate::knot::module::view::{self, Exposure};
use crate::memory::{BumpAllocator, BumpVec, collect};
use crate::scope::{Identity, ShapeError, Site, Store, Tree};
use crate::symbols::{BinderSymbol, Symbol, TypeSymbol, ValueSymbol};
use crate::type_lattice::{
    DeclaredType, KType, Members, Parametric, SigSchema, TypeHandle, TypeNode,
    substitute_parameters,
};
use crate::values::{Chain, applications};

use super::super::graph::trees::underlying_tree;
use super::trees::Scope;
use super::{Missed, Pass};

type Read<'o, T> = Result<T, ShapeError<'o>>;

/// What a value carries, as the load knows it.
#[derive(Clone, Copy)]
pub(super) enum Carried<'o> {
    /// A module whose content the load sees.
    Tree(Tree<'o>),
    /// A value known by its exact type alone.
    Typed(KType),
}

/// The two sides a view rebuilds a member across — `from*` on its underlying's, `to` on its own —
/// and the carriers the underlying's side reads back, each beside what it hides.
#[derive(Clone, Copy)]
pub(super) struct Sided<'o> {
    from: Substitution<'o>,
    to: Substitution<'o>,
    hidden: &'o [(KType, KType)],
}

/// What a container holds: a list's elements, a dict's values, or a record's field.
#[derive(Clone, Copy)]
enum Inside {
    Element,
    Value,
    Field(Symbol),
}

/// The modules a value may be: itself, or each cell of a union of cells' signatures.
#[derive(Clone, Copy)]
enum Modules<'p, 'o> {
    One(Carried<'o>),
    Cells(&'p [Carried<'o>]),
}

impl<'o> Modules<'_, 'o> {
    fn as_slice(&self) -> &[Carried<'o>] {
        match self {
            Modules::One(module) => std::slice::from_ref(module),
            Modules::Cells(cells) => cells,
        }
    }
}

/// What `carried` is known by, where a read of it is worth keeping: a closed tree's identity.
fn identity(carried: Carried<'_>) -> Option<Identity> {
    match carried {
        Carried::Tree(tree) => match tree.identity() {
            identity @ Identity::Closed(_) => Some(identity),
            _ => None,
        },
        Carried::Typed(_) => None,
    }
}

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// Lay what the view `viewed` interns over its underlying, which carries `carried`, read at
    /// the `:|` site `site`: each member's declared type read either side, and each nested
    /// module's view.
    pub(super) fn lay(
        &mut self,
        viewed: &Exposure<'o, '_>,
        carried: Carried<'o>,
        site: Site,
    ) -> Read<'o, ()> {
        match self.sided(viewed) {
            Some((sig, sides)) => self.lay_sided(sig, sides, carried, site),
            None => Ok(()),
        }
    }

    /// [`lay`](Self::lay) for a view of schema `sig` rebuilding its members across `sides`.
    fn lay_sided(
        &mut self,
        sig: SigSchema<'o>,
        sides: Sided<'o>,
        carried: Carried<'o>,
        site: Site,
    ) -> Read<'o, ()> {
        self.lay_declared(sig, sides);
        for (name, declared) in sig.value_slots.iter().copied() {
            if let Some(cell) = self.cell(carried, name, site)? {
                self.lay_nested(sides, declared, cell, site)?;
            }
        }
        Ok(())
    }

    /// The schema of the view `viewed` and the sides it rebuilds its members across, its
    /// carriers laid beside them: `None` where the view is open.
    fn sided(&self, viewed: &Exposure<'o, '_>) -> Option<(SigSchema<'o>, Sided<'o>)> {
        let (from, built) = (viewed.from?, viewed.built?);
        let hidden = collect(self.lay, built.record.hidden.iter().copied());
        Some((
            viewed.sig,
            Sided {
                from,
                to: built.to,
                hidden,
            },
        ))
    }

    /// Lay each member's declared type the signature type `carried` gives it, under its pins, as a
    /// member read through a module carrying it reads it: what a module retyped at load interns.
    pub(super) fn lay_carried(&self, carried: KType) {
        let (types, scratch) = (self.types, self.scratch);
        for application in applications(types, scratch, carried) {
            let (signature, pins) = match judge::closed_type_node(types, application) {
                TypeNode::SignatureApply { signature, pins } => (signature, Some(pins)),
                _ => (application, None),
            };
            let Some(schema) = crate::elaborate::schema_of(signature, types) else {
                continue;
            };
            for (name, _) in schema.value_slots.iter() {
                signature_member(
                    self,
                    types,
                    scratch,
                    carried.into(),
                    BinderSymbol::Value(*name),
                );
            }
            let mut bindings = BumpVec::new_in(scratch);
            bindings.extend(
                pins.iter()
                    .flat_map(|pins| pins.iter())
                    .filter_map(|(name, pin)| match name {
                        BinderSymbol::Type(name) => Some((name, pin)),
                        _ => None,
                    }),
            );
            let bindings = Members::from_pairs(scratch, bindings);
            for declared in schema.keyworded.iter().copied() {
                substitute_parameters(types, scratch, declared, bindings);
            }
        }
    }

    /// Lay each member's declared type of a view of schema `sig` read either side of `sides`, as
    /// the coercion walk reads it before it rebuilds a member.
    fn lay_declared(&self, sig: SigSchema<'o>, sides: Sided<'o>) {
        let declared = sig.value_slots.iter().map(|(_, declared)| *declared);
        for declared in declared.chain(sig.keyworded.iter().copied()) {
            self.read_side(declared, sides, true);
            self.read_side(declared, sides, false);
        }
    }

    /// `declared` read on one of `sides`: under `from*`, each carrier read back, where `from`;
    /// else under `to`.
    fn read_side(
        &self,
        declared: DeclaredType<Parametric>,
        sides: Sided<'o>,
        from: bool,
    ) -> DeclaredType<Parametric> {
        let (bindings, hidden) = match from {
            true => (sides.from.bindings, sides.hidden),
            false => (sides.to.bindings, &[][..]),
        };
        view::read_side(self.types, self.scratch, declared, bindings, hidden)
    }

    /// Lay each nested module's view a member declared `declared`, carrying `cell`, takes under
    /// a view reading `from` on its underlying's side and `to` on its own: in the slot itself, or
    /// in a record's field, a list's element or a dict's value. A nested module is laid wherever
    /// [`nested_view`](Self::nested_view) knows what the run builds; any other is viewed at run.
    fn lay_nested(
        &mut self,
        sides: Sided<'o>,
        declared: DeclaredType<Parametric>,
        cell: Carried<'o>,
        site: Site,
    ) -> Read<'o, ()> {
        let types = self.types;
        let Some((src, dst)) = self.sides(declared, sides) else {
            return Ok(());
        };
        match declared.view(types).body {
            TypeNode::Signature { .. } | TypeNode::SignatureApply { .. } => {
                let modules = self.modules(cell);
                for module in modules.as_slice().iter().copied() {
                    if let Some((sig, nested)) = self.nested_view(module, src, dst, sides, site)? {
                        let underlying = self.underlying_carried(module);
                        self.lay_sided(sig, nested, underlying, site)?;
                    }
                }
            }
            TypeNode::List { element } => {
                if let Some(cell) = self.held_by(cell, Inside::Element) {
                    self.lay_nested(sides, element.into(), cell, site)?;
                }
            }
            TypeNode::Dict { value, .. } => {
                if let Some(cell) = self.held_by(cell, Inside::Value) {
                    self.lay_nested(sides, value.into(), cell, site)?;
                }
            }
            TypeNode::Record { fields } => {
                for (binder, field) in fields.iter() {
                    let inside = Inside::Field(binder.symbol());
                    if let Some(cell) = self.held_by(cell, inside) {
                        self.lay_nested(sides, field.into(), cell, site)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The view of a nested module carrying `module` at a slot reading `src` on the underlying's
    /// side and `dst` on the view's, under the enclosing view's `sides` — its schema and the sides
    /// it rebuilds its members across — where the load knows what the run builds: over a module
    /// whose content tree it sees, closed; over any other, where the slot pins every parameter, from
    /// types alone ([`pinned_view`](view::pinned_view)). A module known by its type alone, at a slot
    /// leaving a parameter unpinned, is viewed at run, its carrier keyed on content the load does
    /// not see.
    fn nested_view(
        &mut self,
        module: Carried<'o>,
        src: KType,
        dst: KType,
        sides: Sided<'o>,
        site: Site,
    ) -> Read<'o, Option<(SigSchema<'o>, Sided<'o>)>> {
        let (types, scratch) = (self.types, self.scratch);
        if let Carried::Tree(tree) = module {
            let mut applying = self.applying();
            let viewed = applying.nested_view_tree((dst, src), sides.hidden, tree, site)?;
            let nested = applying.view_of(viewed, site)?;
            if let Some(sided) = nested.and_then(|nested| self.sided(&nested)) {
                return Ok(Some(sided));
            }
        }
        let pinned = view::pinned_view(dst, src, sides.hidden, types, scratch);
        Ok(pinned.map(|pinned| {
            let sides = Sided {
                from: pinned.from,
                to: pinned.to,
                hidden: collect(self.lay, pinned.hidden.iter().copied()),
            };
            (pinned.sig, sides)
        }))
    }

    /// What a view over a module carrying `carried` reads its members from: its underlying's
    /// tree, where the load knows the module's.
    fn underlying_carried(&self, carried: Carried<'o>) -> Carried<'o> {
        match carried {
            Carried::Tree(tree) => Carried::Tree(underlying_tree(self.lay, tree)),
            other => other,
        }
    }

    /// What value member `name` of a module carrying `carried` carries, memoized where `carried` has
    /// an [`identity`].
    fn cell(
        &mut self,
        carried: Carried<'o>,
        name: ValueSymbol,
        site: Site,
    ) -> Read<'o, Option<Carried<'o>>> {
        let Some(identity) = identity(carried) else {
            return self.member(carried, name, site);
        };
        self.memoized(
            |pass| pass.seen.steps(),
            (identity, name),
            |pass| pass.member(carried, name, site).map(Missed::Keep),
        )
    }

    /// [`cell`](Self::cell), unmemoized.
    fn member(
        &mut self,
        carried: Carried<'o>,
        name: ValueSymbol,
        site: Site,
    ) -> Read<'o, Option<Carried<'o>>> {
        let (types, scratch) = (self.types, self.scratch);
        Ok(match carried {
            Carried::Typed(held) => slot_type(held, name, types, scratch).map(Carried::Typed),
            Carried::Tree(Tree::Body { body, captures, .. }) => {
                let shape = self.shape_at(body);
                let Some((slot, _)) = shape.slot(BinderSymbol::Value(name)) else {
                    return Ok(None);
                };
                let tree = self.slot_tree(Scope::Body { shape, captures }, slot, site)?;
                // A module the load sees the content of; anything else by the body's type for it.
                let seen = matches!(tree, Tree::Body { .. } | Tree::View { .. })
                    && self.applying().carried(tree, site)?.is_some();
                if seen {
                    Some(Carried::Tree(tree))
                } else {
                    (self.signature_of(shape))
                        .and_then(|held| slot_type(held, name, types, scratch))
                        .map(Carried::Typed)
                }
            }
            // A view is built over the module under its source's views and header
            // ([`underlying_tree`]), and any other tree shows no member.
            Carried::Tree(_) => None,
        })
    }

    /// What a container carrying `carried` holds `inside`: known by its type alone.
    fn held_by(&self, carried: Carried<'o>, inside: Inside) -> Option<Carried<'o>> {
        match carried {
            Carried::Typed(held) => {
                held_inside(judge::closed_type_node(self.types, held), inside).map(Carried::Typed)
            }
            Carried::Tree(_) => None,
        }
    }

    /// The modules a value carrying `carried` may be: a list's cells of several signatures carry
    /// their union, each member one cell's.
    fn modules(&self, carried: Carried<'o>) -> Modules<'p, 'o> {
        if let Carried::Typed(held) = carried
            && let TypeNode::Union { members } = judge::closed_type_node(self.types, held)
        {
            let cells = collect(self.scratch, members.iter().map(Carried::Typed));
            return Modules::Cells(cells);
        }
        Modules::One(carried)
    }

    /// `declared` read either side of a view, where a nested module under it may be viewed: `None`
    /// where the coercion walk carries the value as it is, both sides alike, and where a side still
    /// names a variable, so the walk rebuilds nothing. The two reads are memoized: a view's carriers
    /// are a function of its `to`, so the two handles key them.
    fn sides(
        &self,
        declared: DeclaredType<Parametric>,
        sides: Sided<'o>,
    ) -> Option<(KType, KType)> {
        let (types, scratch) = (self.types, self.scratch);
        let key = (declared, sides.from.handle, sides.to.handle);
        let Ok((src, dst)) = self.memoized_ref(
            |pass| pass.seen.sides(),
            key,
            |pass| {
                Ok::<_, Infallible>(Missed::Keep((
                    pass.read_side(declared, sides, true),
                    pass.read_side(declared, sides, false),
                )))
            },
        );
        // A slot that can hand out a module at a signature leaving a parameter of its own unpinned
        // is viewed, as the coercion walk views it, though its sides read alike.
        let alike = judge::same(self, types, scratch, src, dst);
        if view::carries(types, scratch, alike, dst, true) {
            return None;
        }
        // A view is laid over a closed tree at a closed application, so its sides hold head
        // parameters and quantifiers, never a run-bound name: reading them closed judges nothing a
        // binding changes.
        let closed = |side: DeclaredType<Parametric>| {
            (side.as_type()).and_then(|side| judge::static_of(types, side))
        };
        Some((closed(src)?, closed(dst)?))
    }
}

/// What a container type — held, or declared — holds `inside`.
fn held_inside<T: TypeHandle>(node: TypeNode<'_, T>, inside: Inside) -> Option<T> {
    match (node, inside) {
        (TypeNode::List { element }, Inside::Element) => Some(element),
        (TypeNode::Dict { value, .. }, Inside::Value) => Some(value),
        (TypeNode::Record { fields }, Inside::Field(field)) => fields.get(field),
        _ => None,
    }
}

/// The type a module of type `held` gives its value member `name`, where the load knows what the
/// member carries: under its own signature, that signature's; under an application fixing every
/// parameter ([`fixed`]), the signature's declared type read under the pins, itself such an
/// application wherever the member is a nested module.
fn slot_type(
    held: KType,
    name: ValueSymbol,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Option<KType> {
    let read = match module_schema(held, types) {
        Some(schema) => {
            let (_, member) = schema.value_slots.iter().find(|(slot, _)| *slot == name)?;
            *member
        }
        None => {
            let (schema, fixed) = fixed(held, types, scratch)?;
            let (_, declared) = schema.value_slots.iter().find(|(slot, _)| *slot == name)?;
            substitute_parameters(types, scratch, *declared, fixed)
        }
    };
    read.as_type()
        .and_then(|member| judge::static_of(types, member))
}

/// `held`'s schema where it is a module's own signature, declaring no head parameter. A list's
/// element type joined over modules of several signatures, or an empty list's `Never`, is none.
fn module_schema<'run>(held: KType, types: &Chain<'run, '_, '_, '_>) -> Option<SigSchema<'run>> {
    if !matches!(
        judge::closed_type_node(types, held),
        TypeNode::Signature { .. }
    ) {
        return None;
    }
    crate::elaborate::schema_of(held, types).filter(|schema| schema.parameters.is_empty())
}

/// The signature `held` applies and each of its head parameters at its pin, where `held` is an
/// application fixing every one.
fn fixed<'run, 'x>(
    held: KType,
    types: &Chain<'run, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
) -> Option<(SigSchema<'run>, Members<'x, TypeSymbol, KType>)> {
    let TypeNode::SignatureApply { signature, pins } = judge::closed_type_node(types, held) else {
        return None;
    };
    let schema = crate::elaborate::schema_of(signature, types)?;
    let mut fixed = BumpVec::with_capacity_in(schema.parameters.len(), scratch);
    for (parameter, _) in schema.parameters.iter() {
        fixed.push((
            *parameter,
            pins.get(BinderSymbol::Type(*parameter).symbol())?,
        ));
    }
    Some((schema, Members::from_pairs(scratch, fixed)))
}
