//! **Holders**: what a call of the text gives the binder holding its value.
//!
//! A `LET` binder whose whole right-hand side is a call is a **holder**: a bind site of its own,
//! which owns the questions reading it, whatever gives it its type. Its **arrival** is a carried
//! term over its own static ends — a holder the walk names by its carried name, that name's ends
//! ([`DerivedTerm::Carried`]) — which a binding closing both to one type makes the type the
//! holder's module carries, as a fresh load with the binding declared types it. An **onward
//! call** on the holder's statement gives the holder's carried name its arrival, so the
//! evaluation that follows the call makes the holder's instance under it. Where the ends read a
//! name no binding writes in, the run binds the holder as the value lands
//! ([the binding graph](../../../design/binding-graph.md)).
//!
//! A part held in place — a call, an `EVAL` or a `:|` written inline, whose value's type is its
//! holder's name ([`Address::Held`]) — is a holder too, with a statement of its own in its owning
//! body, laid before its unit's in the order the run binds it: within a unit, a holder after every
//! holder inside it, and after every holder to its left. Its unit's calls inside it are laid at
//! its statement.

use bindgraph::Site as GraphSite;

use super::calls::{CallAt, LaidCall};
use super::{Fold, GraphTerm, NameId, NameKind, TermId};
use crate::memory::{BumpVec, Lays};
use crate::scope::{
    Address, DerivedTerm, Giver, Holding, Position, Segment, Unknown, spelled_point,
};
use crate::type_lattice::{Interval, TypeNode};

impl<'g, 'x, L: Lays<'g>> Fold<'_, 'g, 'x, '_, '_, '_, '_, L> {
    /// Gathers the onward call of each statement holders bind at, which gives each its arrival:
    /// run once every name is laid and before any call is.
    pub(super) fn lay_holders(&mut self) {
        let mut holders = BumpVec::new_in(self.scratch);
        for (&(unknown, kind), &name) in self.named.iter() {
            if kind == NameKind::Carried && self.holds_a_call(unknown) {
                holders.push((unknown, name));
            }
        }
        holders.sort_unstable_by_key(|(_, name)| name.index());
        // Mutually recursive `LET`s are one unit, so their holders bind at one statement.
        let mut arrivals: BumpVec<'_, (GraphSite, BumpVec<'_, (NameId, TermId)>)> =
            BumpVec::new_in(self.scratch);
        for (unknown, holder) in holders.iter().copied() {
            let at = self.bound_at(unknown);
            let Some(term) = self.arrival(unknown) else {
                continue;
            };
            match arrivals.iter_mut().find(|(site, _)| *site == at) {
                Some((_, mapping)) => mapping.push((holder, term)),
                None => {
                    let mut mapping = BumpVec::new_in(self.scratch);
                    mapping.push((holder, term));
                    arrivals.push((at, mapping));
                }
            }
        }
        for (at, mapping) in arrivals {
            self.calls.push(LaidCall {
                callee: at.body(),
                written: None,
                at: CallAt::Onward(at),
                mapping,
            });
        }
    }

    /// Whether `unknown` is a holder binding at a statement: a `LET` binder of a statement, or a
    /// part held in place, whatever gives it its content.
    fn holds_a_call(&self, unknown: Unknown) -> bool {
        let shape = self.shapes.shape_at(unknown.segment);
        let held = match unknown.at {
            Address::Slot(slot) => {
                shape.position_of(slot) != Position::PARAMETER && shape.held_site(slot).is_some()
            }
            Address::Held(_) => true,
            Address::Capture(_) | Address::Part(_) => false,
        };
        held && matches!(self.bound_at(unknown), GraphSite::Statement(..))
    }

    /// Who gives `unknown` its content, as the load settled it.
    fn giver(&self, unknown: Unknown) -> Option<Giver<'g>> {
        self.load
            .giver(self.shapes.shape_at(unknown.segment), unknown.at)
    }

    /// The holder `unknown`'s arrival: the carried term over its static ends, those of the carried
    /// name it is typed at where the walk names it by one. `None` where
    /// the load typed it no type, or its ends read a name no binding writes in, or one resting on
    /// the holder's own statement, as a type naming a path through the holder does.
    fn arrival(&mut self, unknown: Unknown) -> Option<TermId> {
        let shape = self.shapes.shape_at(unknown.segment);
        let typed = match unknown.at {
            Address::Slot(slot) => match self.load.binder_type(self.types, shape, slot)? {
                Holding::Type(typed) => typed,
                Holding::Scheme(..) => return None,
            },
            Address::Held(site) => self.load.value_type(self.types, shape, site)?,
            Address::Capture(_) | Address::Part(_) => return None,
        };
        let typed = self.own_ends(unknown, typed);
        let (term, reads) = self.carried_term(unknown.segment, typed)?;
        let at = self.bound_at(unknown);
        let own = reads.iter().any(|name| self.rests_on(*name, at));
        (!own).then_some(term)
    }

    /// `typed`, the static type of the holder `unknown`, read through the carried name it is
    /// typed at where it is one: that name's ends, which a binding writes into.
    fn own_ends(&self, unknown: Unknown, typed: Interval) -> Interval {
        let Some(carried) = self.giver(unknown).and_then(|giver| giver.carried()) else {
            return typed;
        };
        // Spelled as other than the carried name, its ends are its own (widens).
        if spelled_point(typed) != Some(carried.ty()) {
            return typed;
        }
        let TypeNode::Derived { term, .. } = self.types.node(carried.ty()) else {
            return typed;
        };
        match self.load.derived_name(term).map(|name| name.term) {
            Some(DerivedTerm::Carried(term)) => term.ends(),
            _ => typed,
        }
    }

    /// The carried term over `typed`'s ends, read in `segment`, beside the names they read, as
    /// [`type_term`](Self::type_term) reads them.
    pub(super) fn carried_term(
        &mut self,
        segment: Segment,
        typed: Interval,
    ) -> Option<(TermId, BumpVec<'x, NameId>)> {
        let ends = [typed.lower.into(), typed.upper.into()];
        let (mentions, variables, names) = self.written_over(segment, &ends)?;
        let term = self.term(GraphTerm::Carried {
            typed,
            mentions,
            variables,
        });
        Some((term, names))
    }
}
