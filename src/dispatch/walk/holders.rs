//! Who holds each module's content tree, and which classes a shape reaches through them
//! ([`Holders`]).
//!
//! What must agree here: a holder's tree in `holding` lists each identity `holders` finds it by;
//! and a reach kept in `reached` was searched over what the holders hold now, so the version the
//! memo's key is made of ([`Reach`]), which no other file can make, moves with each door that writes
//! what a search reads, and with each retyped module's members filed.

use std::cell::Cell;

use crate::memory::{BumpAllocator, BumpBackedMap, BumpVec, bump_table};
use crate::scope::{Holder, Identity, Segment, Slot, Tree, UnitFacts};
use crate::symbols::ValueSymbol;
use crate::type_lattice::PathClass;

use super::super::memo::MemoName;
use super::{RanUnit, WalkMemo};

/// A class a shape was asked to reach, and the version of what the search read.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Reach {
    shape: Segment,
    class: PathClass,
    version: u32,
}

/// Each module value member of a retyped module, beside its label.
pub(super) type Members<'o> = &'o [(ValueSymbol, Tree<'o>)];

pub(super) struct Holders<'p, 'o> {
    scratch: BumpAllocator<'p>,
    /// Each module binder whose content tree the walk fixed, and each view written in place whose
    /// tree it recorded, by its shape and its holder: the tree, the unit that fixed it, and the
    /// identity of each module it holds, its own and a binder's members'.
    holding: BumpBackedMap<'p, (Segment, Holder), (Tree<'o>, RanUnit, &'o [Identity])>,
    /// Each holder holding a module of a tree of some identity, by its shape and that identity:
    /// the newest of `held`'s entries for them.
    holders: BumpBackedMap<'p, (Segment, Identity), u32>,
    /// Each holder `holders` lists, beside the index of the one listed before it.
    held: BumpVec<'p, (Holder, Option<u32>)>,
    /// Each module value member of a module retyped to a signature a holder holds, by the retyped
    /// tree's identity, as a read through the header reads it.
    retyped_members: WalkMemo<'p, 'o, Identity, Members<'o>>,
    /// How many writes were made to what a search reads, `retyped_members` aside: a holder fixed
    /// again, to a tree holding nothing, counts.
    version: Cell<u32>,
    /// Whether each search for a class found it, kept until what it read is written.
    reached: WalkMemo<'p, 'o, Reach, bool>,
}

impl<'p, 'o> Holders<'p, 'o> {
    pub(super) fn new(scratch: BumpAllocator<'p>) -> Self {
        Holders {
            scratch,
            holding: bump_table(scratch),
            holders: bump_table(scratch),
            held: BumpVec::new_in(scratch),
            retyped_members: WalkMemo::named(scratch, MemoName::RetypedMembers),
            version: Cell::new(0),
            reached: WalkMemo::named(scratch, MemoName::Reached),
        }
    }

    /// Note that what a search reads was written.
    fn written(&self) {
        self.version.set(self.version.get() + 1);
    }

    /// Note that `holder` of `segment` holds `tree`, a module of each of `identities`, as `unit`
    /// fixed it.
    pub(super) fn hold(
        &mut self,
        (segment, holder): (Segment, Holder),
        tree: Tree<'o>,
        identities: &'o [Identity],
        unit: RanUnit,
    ) {
        self.written();
        self.holding
            .insert((segment, holder), (tree, unit, identities));
        for identity in identities {
            let index = self.held.len() as u32;
            let before = self.holders.insert((segment, *identity), index);
            self.held.push((holder, before));
        }
    }

    /// Each holder in `segment` holding a module of `identity`'s tree, binders in slot order then
    /// views in site order, beside its tree and the newest unit that fixed it.
    pub(super) fn at(
        &self,
        segment: Segment,
        identity: Identity,
    ) -> BumpVec<'p, (Holder, RanUnit, Tree<'o>)> {
        let mut holders = BumpVec::new_in(self.scratch);
        let mut at = self.holders.get(&(segment, identity)).copied();
        while let Some(index) = at {
            let (holder, before) = self.held[index as usize];
            holders.push(holder);
            at = before;
        }
        holders.sort_unstable();
        holders.dedup();
        let mut found = BumpVec::with_capacity_in(holders.len(), self.scratch);
        found.extend(holders.into_iter().filter_map(|holder| {
            let (tree, unit) = self.holding((segment, holder), identity)?;
            Some((holder, unit, tree))
        }));
        found
    }

    /// The tree the binder at `slot` of `segment` holds, beside the unit that fixed it, where it
    /// holds a module of `identity`'s tree.
    pub(super) fn at_slot(
        &self,
        segment: Segment,
        slot: Slot,
        identity: Identity,
    ) -> Option<(Tree<'o>, RanUnit)> {
        self.holding((segment, Holder::Slot(slot)), identity)
    }

    /// The tree `holder` holds, where it holds a module of `identity`'s: a binder bound again holds
    /// what its newest content holds.
    fn holding(
        &self,
        holder: (Segment, Holder),
        identity: Identity,
    ) -> Option<(Tree<'o>, RanUnit)> {
        let (tree, unit, identities) = *self.holding.get(&holder)?;
        identities.contains(&identity).then_some((tree, unit))
    }

    /// The members of each retyped module, by its identity.
    pub(super) fn retyped_members(&self) -> &WalkMemo<'p, 'o, Identity, Members<'o>> {
        &self.retyped_members
    }

    /// Note that `facts`, the record of a unit of a `MODULE` body, is written: a search reads the
    /// content tree of each member it gives.
    pub(super) fn recorded(&self, facts: &UnitFacts<'o>) {
        let gives = (facts.typed.iter())
            .any(|(_, typed)| (typed.givers.iter()).any(|(_, giver)| giver.tree().is_some()));
        if gives {
            self.written();
        }
    }

    /// Whether each search for a class found it.
    pub(super) fn reached(&self) -> &WalkMemo<'p, 'o, Reach, bool> {
        &self.reached
    }

    /// The key of `shape`'s search for `class` over what the holders hold now.
    pub(super) fn reach(&self, shape: Segment, class: PathClass) -> Reach {
        Reach {
            shape,
            class,
            version: self.version.get() + self.retyped_members.filed(),
        }
    }
}

#[cfg(test)]
mod tests;
