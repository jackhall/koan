//! **Calls**: gathered as they are met and laid last, once everything that gives a name its type
//! is known, so what a recursion would build over itself is seen before the graph refuses it.
//!
//! The graph refuses a text where some closed walk of calls gives a name a type built over itself
//! ([the crate's README](../../../bindgraph/README.md#refusing-a-recursion-that-grows)). Three of
//! the terms on such a walk need not be laid, since a frame binds what no call gives it: a
//! holder's arrival, which leaves the holder at its declared ends, and what a call passes over a
//! path or for a module, which leaves the name to its callee's entry. Such a type is read off a
//! module, which each turn may build one level deeper, as it may one built in place, whose call
//! passes nothing either. Any other term that grows is written in the text, and refused.

use bindgraph::{BodyId, Nesting, QuestionId, Site as GraphSite};

use super::{Fold, GraphTerm, NameAddress, NameId, NameKind, TermId};
use crate::memory::{BumpAllocator, BumpVec, Lays, strongly_connected_components};
use crate::source::SourceRef;
use crate::type_lattice::{KKind, bound_above};

/// A call gathered, by its edge's id once laid: its callee and where it is written, where it sits,
/// and what it maps its callee's names to.
pub(super) struct LaidCall<'x> {
    pub callee: BodyId,
    pub written: Option<SourceRef>,
    pub at: CallAt,
    pub mapping: BumpVec<'x, (NameId, TermId)>,
}

/// Where a call sits: at a site, on an arm of a question, or onward, at a statement holders bind at.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CallAt {
    Site(GraphSite),
    Arm(QuestionId, u32),
    Onward(GraphSite),
}

/// What gives a name its type: a name a term mentions, the name it gives, and how.
type Arc = (NameId, NameId, Nesting);

impl<'g, 'x, L: Lays<'g>> Fold<'_, 'g, 'x, '_, '_, '_, '_, L> {
    /// Lays every call gathered but for the entries a recursion would build over itself and a
    /// frame can bind, holders' first: run once every name has its bounds. What still grows, by a
    /// call on it ([`Self::on_growth`]).
    pub(super) fn lay_calls(&mut self) -> Option<(NameId, SourceRef)> {
        let mut beside = BumpVec::new_in(self.scratch);
        let mut grows = self.growing();
        while let Some(growing) = &grows {
            let left = self.leave_out((growing, &mut beside), |_, at, _, _| {
                matches!(at, CallAt::Onward(_))
            }) || self.leave_out((growing, &mut beside), |fold, _, _, from| {
                fold.rests_on_path(from)
            }) || self.leave_out((growing, &mut beside), |fold, _, term, _| {
                fold.types_a_module(term)
            });
            if !left {
                break;
            }
            grows = self.growing();
        }
        // A name solved from a module left out is left out with it: kept, it would be bound beside
        // a module at its declared ends.
        if grows.is_none() {
            for (at, to) in beside {
                self.calls[at].mapping.retain(|(name, _)| *name != to);
            }
        }
        self.calls
            .retain(|call| !matches!(call.at, CallAt::Onward(_)) || !call.mapping.is_empty());
        for call in &self.calls {
            let mapping = call.mapping.to_vec();
            match call.at {
                CallAt::Site(site) => {
                    self.text.passes_at(site, call.callee, mapping);
                }
                CallAt::Arm(question, arm) => {
                    self.text.passes(question, arm, call.callee, mapping);
                }
                CallAt::Onward(site) => {
                    self.text.arrives(site, mapping);
                }
            }
        }
        grows.and_then(|growing| self.on_growth(&growing))
    }

    /// The first written call that passes a name of a `growing` component another of it, and the
    /// name it passes: one built over the other, and a type name, where one is.
    fn on_growth(&self, growing: &[Option<usize>]) -> Option<(NameId, SourceRef)> {
        let passed = self.calls.iter().flat_map(|call| {
            let written = call.written.into_iter();
            written.flat_map(|at| call.mapping.iter().map(move |entry| (at, *entry)))
        });
        let on = passed.flat_map(|(at, entry)| {
            self.of_its_own(growing, entry)
                .map(move |(_, nesting)| (entry.0, at, nesting))
        });
        let (to, at, _) = on.min_by_key(|(to, _, nesting)| {
            let kind = self.names[to.index()].kind;
            (*nesting != Nesting::Built, kind != NameKind::Type)
        })?;
        Some((to, at))
    }

    /// The component each name lies in where one gives a name a type built over itself, and `None`
    /// for a name in any other; `None` where nothing grows.
    fn growing(&self) -> Option<BumpVec<'x, Option<usize>>> {
        let mut arcs: BumpVec<'_, Arc> = BumpVec::new_in(self.scratch);
        let mapped = self.calls.iter().flat_map(|call| call.mapping.iter());
        for &(to, term) in self.typing.iter().chain(mapped) {
            let mentions = self.terms[term.0 as usize].mentions();
            arcs.extend(mentions.map(|(from, nesting)| (from, to, nesting)));
        }
        let components = components(self.scratch, self.names.len(), &arcs);
        let mut grows = BumpVec::new_in(self.scratch);
        grows.resize(self.names.len(), false);
        for &(from, to, nesting) in &arcs {
            let component = components[from.index()];
            if nesting == Nesting::Built && component == components[to.index()] {
                grows[component] = true;
            }
        }
        grows.contains(&true).then(|| {
            let mut growing = BumpVec::with_capacity_in(components.len(), self.scratch);
            growing.extend((components.iter()).map(|at| grows[*at].then_some(*at)));
            growing
        })
    }

    /// The names the entry of a call giving `to` the term `term` mentions of `to`'s own `growing`
    /// component.
    fn of_its_own(
        &self,
        growing: &[Option<usize>],
        (to, term): (NameId, TermId),
    ) -> impl Iterator<Item = (NameId, Nesting)> {
        let component = growing[to.index()];
        (self.terms[term.0 as usize].mentions())
            .filter(move |(from, _)| component.is_some() && growing[from.index()] == component)
    }

    /// Leaves out each entry of a call mapping a name to a term that mentions one of its own
    /// `growing` component, where `leaves` it, by where the call sits, for that term and mention;
    /// whether any was. Into `beside` go the names of that component the call, by its index,
    /// passes on bare.
    fn leave_out(
        &mut self,
        (growing, beside): (&[Option<usize>], &mut BumpVec<'x, (usize, NameId)>),
        leaves: impl Fn(&Self, CallAt, TermId, NameId) -> bool,
    ) -> bool {
        let mut calls = std::mem::replace(&mut self.calls, BumpVec::new_in(self.scratch));
        let mut left = false;
        for (at, call) in calls.iter_mut().enumerate() {
            let inner = |entry| self.of_its_own(growing, entry);
            let (mut kept, mut over) =
                (BumpVec::new_in(self.scratch), BumpVec::new_in(self.scratch));
            for &entry in &call.mapping {
                match inner(entry).any(|(from, _)| leaves(self, call.at, entry.1, from)) {
                    true => over.push(growing[entry.0.index()]),
                    false => kept.push(entry),
                }
            }
            left |= !over.is_empty();
            let bare = |entry: &&(NameId, TermId)| {
                over.contains(&growing[entry.0.index()])
                    && inner(**entry).all(|(_, nesting)| nesting == Nesting::Bare)
                    && inner(**entry).next().is_some()
            };
            beside.extend(kept.iter().filter(bare).map(|(to, _)| (at, *to)));
            call.mapping = kept;
        }
        self.calls = calls;
        left
    }

    /// Whether `term` is the type of a module, or its content.
    fn types_a_module(&self, term: TermId) -> bool {
        let module =
            |ty| bound_above(self.types, self.scratch, ty).kind_of(self.types) == KKind::Signature;
        match self.terms[term.0 as usize] {
            GraphTerm::Tree { .. } => true,
            GraphTerm::Name(name) => self.names[name.index()].kind != NameKind::Type,
            GraphTerm::Type { ty, .. } => ty.as_type().is_some_and(module),
            GraphTerm::Carried { typed, .. } => module(typed.upper),
            GraphTerm::Path { ty, .. } => module(ty),
        }
    }

    /// Whether `name` is a path's, or is given a type over one.
    fn rests_on_path(&self, name: NameId) -> bool {
        matches!(self.names[name.index()].address, NameAddress::Path(_))
            || (self.given.get(&name).copied().unwrap_or_default().iter())
                .any(|read| self.rests_on_path(*read))
    }
}

/// The strong component of `arcs` each of `count` names lies in.
fn components<'x>(scratch: BumpAllocator<'x>, count: usize, arcs: &[Arc]) -> BumpVec<'x, usize> {
    let mut into = BumpVec::with_capacity_in(count, scratch);
    into.resize_with(count, || BumpVec::new_in(scratch));
    for (from, to, _) in arcs {
        into[from.index()].push(to.index());
    }
    let mut edges: BumpVec<'_, &[usize]> = BumpVec::with_capacity_in(count, scratch);
    edges.extend(into.iter().map(|into| &into[..]));
    let mut component = BumpVec::with_capacity_in(count, scratch);
    component.resize(count, 0);
    let found = strongly_connected_components(scratch, &edges);
    for (at, members) in found.iter().enumerate() {
        members.iter().for_each(|name| component[*name] = at);
    }
    component
}
