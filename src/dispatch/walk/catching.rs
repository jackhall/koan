//! The walk's rule for `EVAL <code> -> <Type> EXCEPT #(<block>)`: the `EVAL`'s static type, as a plain
//! `EVAL`'s, spanned with its block's ([`spanned`]), as a `MATCH` spans its arms. The block runs
//! only where the `EVAL`'s entry refuses its code, before any of it runs, so the expression's value
//! is the code's, retyped to `<Type>`, or the block's. The block is typed as an inline block
//! entered with its `it` exactly the builtin `Fault`, which the walk keeps at the block's site for
//! a walk rooted at the block ([`entering_of`](super::Pass::entering_of)).
//!
//! See [README.md § Catching](../README.md#catching).

use crate::parse::KExpression;
use crate::scope::{ShapeError, Store};
use crate::type_lattice::{Interval, Parametric};
use crate::values::unknown;

use super::super::builtins::fault_type;
use super::arms::spanned;
use super::{ChainLevel, Entering, Pass};

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// `EVAL <code> -> <Type> EXCEPT #(<block>)`: the `EVAL` typed, its block typed with `it` at
    /// `Fault`, and the two spanned.
    pub(super) fn excepted(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
    ) -> Result<Interval, ShapeError<'o>> {
        let evaluated = self.eval(level, node)?;
        let shape = self.chain[level].shape();
        let Some((site, block)) =
            (shape.site_of_body(node)).and_then(|site| Some((site, shape.nested(site)?)))
        else {
            return Ok(unknown());
        };
        let fault = Interval::point(Parametric::from(fault_type(self.builtins)));
        self.record_part(level, site, fault);
        let tag = self.units.innermost();
        let handled =
            (self.block(level, block, Entering::Arm(fault, tag))?).unwrap_or_else(unknown);
        Ok(spanned(
            self,
            self.types,
            self.scratch,
            &[evaluated, handled],
        ))
    }
}
