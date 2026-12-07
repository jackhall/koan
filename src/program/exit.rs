//! A caching body's exits: where a value leaves a body whose types lie in a scratch tier, every
//! type it reaches is adopted into the region first, so nothing it reaches names that tier once
//! the scratch resets ([type tiers](../../design/type-tiers.md#the-scratch-branch-as-a-cache)).
//!
//! The body runner adopts at a frame's end; the evaluator at each call into a frame, each `EVAL`,
//! and the contract a tail hands on. The walk stops at a part whose memo bits say its types
//! already resolve there, handing over nothing for it, and marks every value it walked settled after, so a value
//! handed on through a loop is walked once
//! ([type tiers](../../design/type-tiers.md#an-adoption-stops-at-a-settled-part)).

use crate::knot::{KLink, KnottedFamily};
use crate::memory::BumpAllocator;
use crate::scope::{Inner, Named};
use crate::type_lattice::{DeclaredType, KType, Parametric};
use crate::values::{Chain, Retype, Types, adopt_value};

use super::record::Contract;

/// One exit of a caching body: the region chain `region` its values are adopted into, read from
/// `body`, the chain the body runs on.
pub struct Exit<'a, 'tier, 'here, 'reg> {
    region: Types<'here, 'a>,
    body: &'a Chain<'tier, 'here, 'reg, 'a>,
    /// Where each walk lays its stack, knot set and settled list: the step's scratch.
    scratch: BumpAllocator<'a>,
}

impl<'a, 'tier, 'graph, 'here, 'reg> Exit<'a, 'tier, 'here, 'reg> {
    /// An exit from the body whose chain is `body` into `region`, walking in `scratch`.
    pub fn new(
        region: Types<'here, 'a>,
        body: &'a Chain<'tier, 'here, 'reg, '_>,
        scratch: BumpAllocator<'a>,
    ) -> Self {
        Exit {
            region,
            body,
            scratch,
        }
    }

    /// Adopt every type `value` reaches, stopping at a settled part, and mark what was walked
    /// settled.
    pub fn value(&self, value: &crate::knot::KValue<'graph, 'here>) {
        adopt_value::<KnottedFamily>(&self.region, self.body, value, self.scratch);
    }

    /// Adopt the type `kt`.
    pub fn handle(&self, kt: impl Into<DeclaredType<KType>>) {
        self.region.adopt_from(self.body, kt.into());
    }

    /// Adopt the type `kt`, which may be parametric: a record's.
    pub fn declared(&self, kt: DeclaredType<Parametric>) {
        self.region.adopt_from(self.body, kt);
    }

    /// Adopt every type `named` names.
    pub fn named(&self, named: &impl Named) {
        named.each_named(&mut |kt| self.declared(kt));
    }

    /// Adopt every type a fault's `link` names in this region, and every type each value its
    /// fault holds here reaches: a kept cell below holds its own.
    pub fn link(&self, link: &KLink<'graph, 'here>) {
        self.named(link);
        let mut inner = link.inner;
        loop {
            match inner {
                Inner::Link(next) => inner = next.inner,
                Inner::Fault(fault) => return fault.values(&mut |value| self.value(value)),
                Inner::Entry(refusal) => {
                    return refusal.fault.values(&mut |value| self.value(value));
                }
                Inner::Below(_) => return,
            }
        }
    }

    /// Adopt every type `contract` names.
    pub fn contract(&self, contract: &Contract) {
        if let Some(callee) = contract.callee {
            self.handle(callee);
        }
        self.handle(contract.returns);
        self.handle(contract.retype);
        match contract.restamp {
            Some(Retype::Point(kt) | Retype::Computed(kt) | Retype::Fit(kt)) => self.handle(kt),
            Some(Retype::Keeps | Retype::Represented) | None => {}
        }
    }
}
