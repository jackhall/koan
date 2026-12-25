//! **What the load decided of a binder**: who gives each module binder its content, decided once
//! where the binder's unit settles it, and the walk's one door to the name of the type a module
//! binder carries ([derived names](../../build/README.md#derived-names)).
//!
//! [`settle_binder`](Pass::settle_binder) decides and writes a slot's or a part's [`Giver`]: a
//! slot's at its unit's step 5, once its content tree is known, a parameter's at its seed, and a
//! part held in place's where it is held. [`settle_captures`](Pass::settle_captures) writes a
//! quote's code's captures' at the code's entry. No other site writes one.
//! [`holds_module`](Pass::holds_module) is the one test that a binder holds a module.
//!
//! A [`Minting`] token is made only here, and a [`CarriedTerm`] and a [`CarriedName`] are built
//! only from one, so no site outside this file can mint a carried name: a misplaced mint is a
//! compile error. The door mints a binder's name once, memoized by binder, and every later read of
//! the type the binder carries takes that name.

use std::cell::Cell;

use crate::elaborate::judge::{self, Derives, Marks, free_variables};
use crate::elaborate::schema_of;
use crate::memory::{BumpAllocator, BumpVec};
use crate::scope::{
    Address, Binds, CaptureSlot, CarriedName, CarriedTerm, Carrier, Coordinate, DerivedId,
    DerivedTerm, Giver, Holds, NamedBinder, Question, Slot, Store, Target, TextContent, Tree,
    Unknown,
};
use crate::symbols::BinderSymbol;
use crate::type_lattice::{
    DeclaredType, Interval, KType, NodeSchema, Parametric, Record, TypeNode, Variable,
};
use crate::values::Chain;

use super::super::memo::Memo;
use super::{Bound, ChainLevel, Landing, Pass, ShapeKind};

/// The token a [`CarriedTerm`] is built from: only this file makes one.
pub(crate) struct Minting(());

/// What the declared union types each derived name at, worked out once per walk: `None` for a name
/// that reads no union parameter.
pub(super) struct Members<'p> {
    /// Whether the walk has named a union parameter's type: until then no question reads one.
    named: Cell<bool>,
    declared: Memo<'p, DerivedId, Option<Parametric>, ()>,
}

impl<'p> Members<'p> {
    pub(super) fn new(scratch: BumpAllocator<'p>) -> Self {
        Members {
            named: Cell::new(false),
            declared: Memo::new(scratch),
        }
    }
}

/// A binding of nothing but each union parameter's carried name, to its own lower end.
struct AtDeclared<'w, P>(&'w P);

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>> Binds
    for AtDeclared<'_, Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>>
{
    fn level(&self, _: &Chain<'_, '_, '_, '_>, _: usize) -> Option<KType> {
        None
    }

    fn term(&self, id: DerivedId) -> Option<DerivedTerm<'_>> {
        self.0.term(id)
    }

    fn bound_kept(&self, id: DerivedId) -> Option<Option<Parametric>> {
        self.0.members.declared.hit(&id).map(|(bound, ())| bound)
    }

    fn keep_bound(&self, id: DerivedId, bound: Option<Parametric>) {
        self.0.members.declared.file(id, bound, ());
    }

    fn name(
        &self,
        _: &Chain<'_, '_, '_, '_>,
        _: BumpAllocator<'_>,
        term: DerivedTerm<'_>,
    ) -> Option<Parametric> {
        let Ok(named) = self.0.derive(term);
        Some(named)
    }

    fn written(&self, _: &Chain<'_, '_, '_, '_>, variable: Variable) -> Option<Parametric> {
        let Variable::Derived { term, .. } = variable else {
            return None;
        };
        match self.0.term(term)? {
            DerivedTerm::Carried(carried) if carried.holds() == Holds::Member => {
                Some(carried.ends().lower)
            }
            _ => None,
        }
    }
}

/// What binds a binder [`settle_binder`](Pass::settle_binder) decides for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BoundBy {
    /// A parameter, a surfaced name or an arm's `it`: its body's entry.
    Parameter,
    /// A `LET` binder, or a `MODULE` or `GROUP` binder: its statement.
    Statement,
    /// A part held in place: the statement holding it.
    Held,
}

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// The name of the type the module binder `binder`, spelled `name`, carries, within `ends`:
    /// minted at its first call for `binder`, and the same name at every later one.
    pub(super) fn carried(&self, binder: Unknown, name: Carrier, ends: Interval) -> CarriedName {
        self.carried_holding(binder, name, Holds::Module, ends)
    }

    /// [`carried`](Self::carried) of a binder that holds `holds`.
    pub(super) fn carried_holding(
        &self,
        binder: Unknown,
        name: Carrier,
        holds: Holds,
        ends: Interval,
    ) -> CarriedName {
        let term = CarriedTerm::new(&Minting(()), binder, name, holds, ends);
        if holds == Holds::Member {
            self.members.named.set(true);
        }
        let first = *self.carried.borrow_mut().entry(binder).or_insert(term);
        debug_assert_eq!(first, term, "one carried name per binder");
        self.carried_name(first)
    }

    /// `question` as the declared union types each union parameter it reads
    /// ([`Marks::at_declared`]).
    pub(super) fn reading_at_declared<'x>(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'x>,
        question: &Question<'_>,
    ) -> Option<Question<'x>> {
        if !self.members.named.get() {
            return None;
        }
        let (declared, reads) = question.substituted(types, scratch, &AtDeclared(self));
        reads.then_some(declared)
    }

    /// The name of `term`'s type.
    fn carried_name(&self, term: CarriedTerm) -> CarriedName {
        let Ok(derived) = self.derive(DerivedTerm::Carried(term));
        CarriedName::new(&Minting(()), derived, term.holds())
    }

    /// The name the door minted for `binder`, where it minted one.
    fn minted(&self, binder: Unknown) -> Option<CarriedName> {
        let term = *self.carried.borrow().get(&binder)?;
        Some(self.carried_name(term))
    }

    /// Settle the value binder at `address` of the shape at `level`: decide who gives it its
    /// content and write its giver: the one writer of a slot's or a part's [`Giver`]. `typed` is
    /// its static type, `content` its content tree, where it has one.
    pub(super) fn settle_binder(
        &mut self,
        level: ChainLevel,
        address: Address,
        typed: Interval,
        content: Option<Tree<'o>>,
        bound_by: BoundBy,
    ) {
        let unknown = Unknown {
            segment: self.chain[level].shape().segment(),
            at: address,
        };
        let Some(giver) = self.decided(unknown, typed, content, bound_by) else {
            return;
        };
        // What tree the binder holds, for a read deciding what a binding of it gives.
        if let (Address::Slot(slot), Some(tree)) = (address, content)
            && let Giver::Through(_) | Giver::Statement(_) | Giver::Text(TextContent::Module(_)) =
                giver
        {
            let unit = self.units.innermost();
            (self.slot_trees).insert((unknown.segment, slot), (tree, unit));
        }
        self.write_giver(level, address, giver);
        // The settling unit reads the binder as a read of it would, so every unit gathering it
        // inherits the read: a part held in place is read where it is held.
        if bound_by != BoundBy::Held {
            self.note_module(unknown);
        }
    }

    /// Who gives `unknown`, of static type `typed` and content tree `tree`, bound by `bound_by`,
    /// its content: `None` for a binder holding no module, save a closed built value.
    fn decided(
        &self,
        unknown: Unknown,
        typed: Interval,
        tree: Option<Tree<'o>>,
        bound_by: BoundBy,
    ) -> Option<Giver<'o>> {
        let name = self.minted(unknown);
        // A part held in place holds whatever its holder test held.
        if bound_by != BoundBy::Held && !self.holds_module(typed) {
            return match tree {
                // A parameter whose type the call gives carries a name its body's entry binds.
                None if bound_by == BoundBy::Parameter && name.is_some() => {
                    Some(Giver::Entry(name))
                }
                Some(tree @ Tree::Building { .. }) if tree.closed() => {
                    Some(Giver::Text(TextContent::Built(tree)))
                }
                _ => None,
            };
        }
        // A binder the run binds carries a name beside a static type that is not one point.
        let beside = || name.or_else(|| self.beside(unknown, typed));
        if bound_by == BoundBy::Parameter {
            return Some(Giver::Entry(beside()));
        }
        let tree = tree?;
        let named = |carried| Some(Giver::Statement(NamedBinder { carried, tree }));
        // Spelled as other than the name's type, it is given as below (widens).
        if name.is_some_and(|name| judge::spelled_point(typed) == Some(name.ty())) {
            return named(name);
        }
        if let Tree::Leaf(_) = tree {
            let mut own = self.exact_over_own(unknown, typed);
            self.leaf_names(tree, &mut |each| own |= each == unknown);
            if own || !self.named_through(tree) {
                return named(beside());
            }
        }
        if tree.closed() && !matches!(tree, Tree::Leaf(_)) {
            return Some(Giver::Text(TextContent::Module(tree)));
        }
        Some(Giver::Through(tree))
    }

    /// A name minted for the slot binder `unknown` over `typed`, its static type, where that is not
    /// one point: every read of the type it carries takes the name, beside its static type.
    fn beside(&self, unknown: Unknown, typed: Interval) -> Option<CarriedName> {
        let Address::Slot(slot) = unknown.at else {
            return None;
        };
        let BinderSymbol::Value(name) = self.shape_at(unknown.segment).slot_name(slot) else {
            return None;
        };
        // Not spelled as one type, the binder carries a name for it (renames).
        (judge::spelled_point(typed).is_none())
            .then(|| self.carried(unknown, Carrier::Binder(name), typed))
    }

    /// The binder the capture `at` of the quote's code at `level` reads across the code, as its
    /// level and slot: `None` where its read does not cross the code or lands at no binder.
    pub(super) fn capture_source(
        &self,
        level: ChainLevel,
        at: CaptureSlot,
    ) -> Option<(ChainLevel, Slot)> {
        let coordinate = Coordinate::Activation {
            hops: 0,
            target: Target::Capture(at),
        };
        let followed = self.follow(level, coordinate);
        let entered = Unknown {
            segment: self.chain[level].shape().segment(),
            at: Address::Capture(at),
        };
        match (followed.crossed, followed.entered, followed.landing) {
            (true, Some(each), Landing::Slot { level, slot }) if each == entered => {
                Some((level, slot))
            }
            _ => None,
        }
    }

    /// The static type of the module binder at `slot` of the shape at `level`, which a quote's
    /// code captures: its ends, beside the closed type it is exactly where it is one. `None` where
    /// the binder holds no module. A code's capture of an inexact one carries a name its entry
    /// binds ([`settle_captures`](Self::settle_captures)).
    pub(super) fn captured_module(
        &self,
        level: ChainLevel,
        slot: Slot,
    ) -> Option<(Interval, Option<KType>)> {
        let Bound::Type(source) = self.chain[level].tables().binder_ungathered(slot) else {
            return None;
        };
        self.module_unknown(level, slot, Bound::Type(source))?;
        // Not one closed type, the binder reads as inexact (widens).
        let exact = judge::closed_point(self.types, source);
        Some((source, exact))
    }

    /// Settle each value capture of the quote's code at `level` whose source is a module binder,
    /// at the code's entry: no giver where the source is exactly one closed type, which every
    /// module it holds carries; else the name of the type the capture carries, which the code's
    /// entry binds. A read of the source is no read the entry waits on, so this notes nothing.
    pub(super) fn settle_captures(&mut self, level: ChainLevel) {
        // `crossing` reads what this writes, through the same `capture_source` and
        // `captured_module`.
        let shape = self.chain[level].shape();
        if shape.kind() != ShapeKind::Code {
            return;
        }
        for (index, capture) in shape.captures().iter().enumerate() {
            let BinderSymbol::Value(name) = capture.name else {
                continue;
            };
            let at = CaptureSlot(index as u32);
            let entered = Unknown {
                segment: shape.segment(),
                at: Address::Capture(at),
            };
            let Some((home, slot)) = self.capture_source(level, at) else {
                continue;
            };
            let Some((source, None)) = self.captured_module(home, slot) else {
                continue;
            };
            let carried = self.carried(entered, Carrier::Binder(name), source);
            self.write_giver(level, Address::Capture(at), Giver::Entry(Some(carried)));
        }
    }

    /// Who gives `unknown`, a binder of a shape on the chain, its content, as the walk settled it:
    /// `None` where its unit has not settled it, or it holds no module.
    pub(super) fn giver(&self, unknown: Unknown) -> Option<Giver<'o>> {
        let level = self.level_of(unknown.segment)?;
        self.chain[level].tables().giver(unknown.at, self)
    }

    /// [`giver`](Self::giver), gathering nothing: every reader gathers the binder's static type,
    /// which the settling unit fixed.
    pub(super) fn giver_ungathered(&self, unknown: Unknown) -> Option<Giver<'o>> {
        let level = self.level_of(unknown.segment)?;
        self.chain[level].tables().giver_ungathered(unknown.at)
    }

    /// Whether `typed`, the static type of the module binder `unknown`, is one point written over
    /// its own paths, or the type it carries, alone: a binding of it closes such a type to the type
    /// it binds.
    pub(super) fn exact_over_own(&self, unknown: Unknown, typed: Interval) -> bool {
        // Not spelled as one type, it is not one point (widens).
        let Some(point) = judge::spelled_point(typed) else {
            return false;
        };
        let upper = DeclaredType::Type(point);
        (free_variables(self.types, self.scratch, upper).iter()).all(|variable| match *variable {
            Variable::Path { class, .. } => self.class_binder(class) == Some(unknown),
            Variable::Derived { term, .. } => matches!(self.term(term),
                Some(DerivedTerm::Carried(carried)) if carried.binder() == unknown),
            _ => false,
        })
    }

    /// Whether a value binder of static type `typed` is a module binder: its upper end is a
    /// module type ([`declares_schema`](Self::declares_schema)). A variable is read for its bound
    /// alone, marked beside its question so a binding asks again.
    pub(super) fn holds_module(&self, typed: Interval) -> bool {
        judge::module_node(self, self.types, self.scratch, typed.upper).is_some()
            && self.declares_schema(typed.upper)
    }

    /// The fields of `held`, a record type or a newtype of one: what a path steps through to reach
    /// a module it holds.
    pub(super) fn fields_of(&self, held: Parametric) -> Option<Record<'_, Parametric>> {
        let representation = match self.types.member_schema(held) {
            Some(NodeSchema::NewType(representation)) => representation.into(),
            _ => held,
        };
        match judge::node_unless_variable(self.types, representation) {
            Some(TypeNode::Record { fields }) => Some(fields),
            _ => None,
        }
    }

    /// Whether `held` is a record, or a newtype of one, with a module at some field or at a field
    /// of one.
    pub(super) fn holds_module_in(&self, held: Parametric) -> bool {
        self.holds_module_within(held, &mut BumpVec::new_in(self.scratch))
    }

    /// [`holds_module_in`](Self::holds_module_in), past the types `seen` holds: a newtype may hold
    /// itself.
    fn holds_module_within(&self, held: Parametric, seen: &mut BumpVec<'_, Parametric>) -> bool {
        if seen.contains(&held) {
            return false;
        }
        seen.push(held);
        self.fields_of(held).is_some_and(|fields| {
            fields.iter().any(|(_, field)| {
                self.holds_module(Interval::point(field)) || self.holds_module_within(field, seen)
            })
        })
    }

    /// [`holds_module`](Self::holds_module) by the bound alone, asking and marking nothing: for a
    /// read that hands out the names a mark falls on, which would mark itself again.
    pub(super) fn bounded_by_module(&self, typed: Interval) -> bool {
        judge::names_module(self, self.types, typed.upper) && self.declares_schema(typed.upper)
    }

    /// Whether `ty` is a module type, each signature with the schema a module binder's reads go
    /// through: a signature or an application of one, a meet of those, a union of module types,
    /// or a name bounded by a module type. Every type below a module type is one, so a name's
    /// bound decides it at every binding.
    fn declares_schema(&self, ty: Parametric) -> bool {
        let types = self.types;
        let schema = |signature: Option<KType>| {
            signature
                .and_then(|signature| schema_of(signature, types))
                .is_some()
        };
        let signature = |member: Parametric| match judge::node_unless_variable(types, member) {
            Some(TypeNode::Signature { .. }) => judge::static_of(types, member),
            Some(TypeNode::SignatureApply { signature, .. }) => Some(signature),
            _ => None,
        };
        let Some(node) = judge::node_unless_variable(types, ty) else {
            return (judge::own_variable(types, ty).rigid_bound())
                .is_some_and(|bound| self.declares_schema(bound.into()));
        };
        match node {
            TypeNode::Signature { .. } | TypeNode::SignatureApply { .. } => schema(signature(ty)),
            // A meet over a variable is the meet rule's name, so no member is one.
            TypeNode::SignatureMeet { members } => {
                members.iter().all(|member| schema(signature(member)))
            }
            TypeNode::Union { members } => {
                members.iter().all(|member| self.declares_schema(member))
            }
            _ => false,
        }
    }
}
