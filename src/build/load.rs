//! The **load's store**: where the load's walk keeps its records. It binds nothing, so every unit
//! the walk reaches runs, and it lays every record through the writer it is given,
//! into program storage at the load, or into a composition's storage at its miss
//! ([the store](README.md#the-store)). It lays every [derived name](README.md#derived-names) the
//! walk meets, named by its term's content through the load's [`Spellings`], in its base layer
//! beside its records.

use crate::memory::{BumpAllocator, DigestTable, Lays, resident};
use crate::scope::{
    Closing, Derived, DerivedName, DerivedTerm, Frontier, LoadFacts, Segment, Shapes, Spellings,
    Store, UnitFacts, UnitId, UnitRecord, Writes,
};

/// The load's store over `shapes`, laying through `L`.
pub struct LoadStore<'o, 'p, L> {
    lay: L,
    writes: Writes<'o, 'p>,
    /// Each derived name the walk laid, by its id.
    derived: DigestTable<'p, DerivedName<'p>>,
    /// The shapes the walk types units of, by address, as the tests count them.
    #[cfg(test)]
    shapes: usize,
    spellings: Spellings<'p>,
    scratch: BumpAllocator<'p>,
}

impl<'o, 'p, L: Lays<'o>> LoadStore<'o, 'p, L> {
    /// A store whose writes stay in `scratch` until it lays them, naming derived names through
    /// `spellings`.
    pub fn new(
        lay: L,
        scratch: BumpAllocator<'p>,
        (shapes, spellings): (&'o Shapes<'o>, Spellings<'p>),
    ) -> Self {
        #[cfg(test)]
        super::tests::walking(std::ptr::from_ref(shapes) as usize);
        LoadStore {
            lay,
            writes: Writes::new(shapes, scratch),
            derived: DigestTable::new(scratch),
            #[cfg(test)]
            shapes: std::ptr::from_ref(shapes) as usize,
            spellings,
            scratch,
        }
    }

    /// Every record the walk wrote, not yet folded, beside the derived names it laid.
    pub fn facts(&self, scratch: BumpAllocator<'_>) -> LoadFacts<'o> {
        let derived = Derived::sorted(self.lay, scratch, self.derived.entries());
        self.writes.laid(self.lay, scratch, derived)
    }
}

impl<'o, L: Lays<'o>> Store<'o> for LoadStore<'o, '_, L> {
    type Lay = L;

    fn lay(&self) -> L {
        self.lay
    }

    fn fact(&self, unit: UnitId) -> Option<(&'o UnitFacts<'o>, Frontier<'o>)> {
        self.writes.unit(unit).and_then(UnitRecord::typed)
    }

    fn close(&self, body: Segment) -> Option<(&'o Closing<'o>, Frontier<'o>)> {
        self.writes.closing(body)
    }

    /// A name met again is the one laid; else it is named now and laid.
    fn derived(
        &self,
        types: &crate::values::Chain<'_, '_, '_, '_>,
        term: DerivedTerm<'_>,
    ) -> DerivedName<'_> {
        if let Some(held) = self.derived_name(term.id()) {
            return held;
        }
        let term = term.laid(self.scratch);
        let name = (self.spellings).named((types, self.scratch), term);
        (self.derived).insert_at(self.scratch, name.id.0[0], resident(self.scratch, name));
        name
    }

    fn derived_name(&self, id: crate::scope::DerivedId) -> Option<DerivedName<'_>> {
        (self.derived.find(id.0[0], |name| name.id == id)).copied()
    }

    fn spellings(&self) -> crate::scope::Spellings<'_> {
        self.spellings
    }

    /// Counts each unit typed, for a test to read.
    fn write(&self, unit: UnitId, record: UnitRecord<'o>) {
        #[cfg(test)]
        if matches!(record, UnitRecord::Typed(..)) {
            super::tests::typed(self.shapes);
        }
        self.writes.write(unit, record);
    }

    fn write_close(&self, body: Segment, closing: &'o Closing<'o>, frontier: Frontier<'o>) {
        self.writes.write_close(body, closing, frontier);
    }
}
