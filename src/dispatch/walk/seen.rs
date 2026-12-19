//! What the walk read of the members a view shows ([`ViewReads`]), each kept once, so a chain of
//! views reads each member once. Neither memo reads the other: each key says all its value reads.

use crate::memory::BumpAllocator;
use crate::scope::Identity;
use crate::symbols::ValueSymbol;
use crate::type_lattice::{DeclaredType, KType, Parametric};

use super::super::memo::MemoName;
use super::WalkMemo;
use super::views::Carried;

/// A declared type read on a view's underlying's side and on its own, which each lay judges again
/// so its unit marks as the first did.
type SidesRead = (DeclaredType<Parametric>, DeclaredType<Parametric>);

/// A member of a closed body: the body's identity and the member's name.
type Member = (Identity, ValueSymbol);

/// A declared type beside the handles of the two sides a view reads it on.
type Sided = (DeclaredType<Parametric>, KType, KType);

pub(super) struct ViewReads<'p, 'o> {
    steps: WalkMemo<'p, 'o, Member, Option<Carried<'o>>>,
    sides: WalkMemo<'p, 'o, Sided, SidesRead>,
}

impl<'p, 'o> ViewReads<'p, 'o> {
    pub(super) fn new(scratch: BumpAllocator<'p>) -> Self {
        ViewReads {
            steps: WalkMemo::named(scratch, MemoName::Steps),
            sides: WalkMemo::named(scratch, MemoName::Sides),
        }
    }

    /// What each value member a lay reads of a closed body carries.
    pub(super) fn steps(&self) -> &WalkMemo<'p, 'o, Member, Option<Carried<'o>>> {
        &self.steps
    }

    /// Each declared type a view reads either side.
    pub(super) fn sides(&self) -> &WalkMemo<'p, 'o, Sided, SidesRead> {
        &self.sides
    }
}
