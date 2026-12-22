//! A fixpoint's worklist: the laying of a text ([lay.rs](lay.rs), [grows.rs](grows.rs)) solves
//! sets that only grow by recomputing a part only when a set it reads grows, so a fixpoint costs
//! what it adds, not a pass over the text per step of propagation.
//!
//! A part is pending at most once at a time, so the pending parts fit a ring as long as the parts
//! are many, laid once in the lay's scratch bump.

use bumpstorage::Bump;

use super::Chains;
use super::lists::Index;
use crate::id::BodyId;

/// The parts of a fixpoint still to recompute, in the order they were woken, each held once.
pub(super) struct Worklist<'s> {
    /// The pending parts, from `head` on, `pending` of them, wrapping past the end.
    ring: &'s mut [usize],
    head: usize,
    pending: usize,
    queued: &'s mut [bool],
}

impl<'s> Worklist<'s> {
    /// Every one of `parts` parts, pending in order, laid in `scratch`.
    pub(super) fn new(scratch: &'s Bump, parts: usize) -> Self {
        Worklist {
            ring: scratch.alloc_slice_fill_iter(0..parts),
            head: 0,
            pending: parts,
            queued: scratch.alloc_slice_fill_copy(parts, true),
        }
    }

    /// Makes each of `parts` pending, where it is not already.
    pub(super) fn wake(&mut self, parts: &[usize]) {
        for &part in parts {
            if !self.queued[part] {
                self.queued[part] = true;
                let at = (self.head + self.pending) % self.ring.len();
                self.ring[at] = part;
                self.pending += 1;
            }
        }
    }

    /// Makes pending the calls into `body` and into each body around it, as `calls_into` files
    /// them: what a body holds of the names bound outside it, its enclosers hold too.
    pub(super) fn wake_calls_into(
        &mut self,
        chains: &Chains<'_>,
        calls_into: &Index<'_, usize>,
        body: BodyId,
    ) {
        let mut at = Some(body);
        while let Some(body) = at {
            self.wake(calls_into.get(body.index()));
            at = chains.encloser[body.index()];
        }
    }

    /// The next part to recompute.
    pub(super) fn next(&mut self) -> Option<usize> {
        if self.pending == 0 {
            return None;
        }
        let part = self.ring[self.head];
        self.head = (self.head + 1) % self.ring.len();
        self.pending -= 1;
        self.queued[part] = false;
        Some(part)
    }
}
