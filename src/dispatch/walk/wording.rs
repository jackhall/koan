//! **How a check's refusal names what it refuses.** A refusal leaves the walk through
//! [`named`](super::Pass::named), at the unit it is found in, whose names are all still in scope.
//! Each value's type is spelled as the type written over names it lies under at every binding
//! ([`judge::spelled`]), and what no such type lies above as its closed bound, never as a derived
//! name. Where the check fails only because a
//! `FOR ALL` name's bound says too little, the refusal says so ([`ShapeError::Unstated`]): the
//! bound to write, where the value is read off the name, or that no bound states what the check
//! needs, where the check is at the name itself.

use crate::elaborate::judge;
use crate::memory::{BumpAllocator, collect, resident};
use crate::scope::{LexicalLevel, NeverSatisfied, ShapeError, Store, Unstated, unsatisfiable};
use crate::type_lattice::{
    DeclaredType, Interval, KType, Parametric, Side, Step, TypeNode, Variable,
};
use crate::values::record_type;

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    super::Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// `ty` as a refusal shows it: spelled over written names ([`judge::spelled`]), and each derived
    /// name no such type lies above, whose own spelling is no koan type, shown as the closed type it
    /// lies under.
    fn in_written_names(&self, ty: Parametric) -> Parametric {
        let (types, scratch) = (self.types, self.scratch);
        let spelled = judge::spelled(self, types, scratch, ty);
        judge::read_outside(types, scratch, spelled, Side::Above, &mut |variable| {
            matches!(variable, Variable::Derived { .. })
        })
    }

    /// `error` with each value's type it words spelled over written names, beside what the bound
    /// of the name it was judged through leaves unstated, where that is why it was refused.
    pub(super) fn named(&self, error: ShapeError<'o>) -> ShapeError<'o> {
        let spelled = |ty: Parametric| self.in_written_names(ty);
        let upper = |typed: Interval| Interval {
            upper: spelled(typed.upper),
            ..typed
        };
        let refused = |refused: NeverSatisfied| NeverSatisfied {
            value: upper(refused.value),
            wanted: refused.wanted,
        };
        let mut unstated = None;
        let mut checked = |each: NeverSatisfied| {
            let each = refused(each);
            unstated = self.unstated(each);
            each
        };
        let named = match error {
            ShapeError::ReturnNeverSatisfied { refused, at } => ShapeError::ReturnNeverSatisfied {
                refused: checked(refused),
                at,
            },
            ShapeError::AnnotationNeverSatisfied { refused, at } => {
                ShapeError::AnnotationNeverSatisfied {
                    refused: checked(refused),
                    at,
                }
            }
            ShapeError::AscriptionNeverSatisfied { refused, at } => {
                ShapeError::AscriptionNeverSatisfied {
                    refused: checked(refused),
                    at,
                }
            }
            ShapeError::EvalNeverSatisfied { refused, at } => ShapeError::EvalNeverSatisfied {
                refused: checked(refused),
                at,
            },
            ShapeError::PayloadNeverFits { refused, head, at } => ShapeError::PayloadNeverFits {
                refused: checked(refused),
                head,
                at,
            },
            ShapeError::NotCode { refused: of, at } => ShapeError::NotCode {
                refused: refused(of),
                at,
            },
            ShapeError::BodyNotCode { refused: of, at } => ShapeError::BodyNotCode {
                refused: refused(of),
                at,
            },
            ShapeError::CallNeverSatisfied {
                callee,
                rebounds,
                payload,
                parameters,
                at,
            } => ShapeError::CallNeverSatisfied {
                callee,
                rebounds,
                payload: upper(payload),
                parameters,
                at,
            },
            ShapeError::ReadNeverSatisfied {
                container,
                argument,
                member,
                at,
            } => ShapeError::ReadNeverSatisfied {
                container: spelled(container),
                argument: spelled(argument),
                member,
                at,
            },
            ShapeError::SpreadNeverAList { value, at } => ShapeError::SpreadNeverAList {
                value: spelled(value),
                at,
            },
            ShapeError::SpliceNeverCode { value, at } => ShapeError::SpliceNeverCode {
                value: spelled(value),
                at,
            },
            ShapeError::KeyNeverScalar { value, at } => ShapeError::KeyNeverScalar {
                value: spelled(value),
                at,
            },
            ShapeError::NoAdmittingArm {
                scrutinee,
                union,
                written,
                at,
            } => ShapeError::NoAdmittingArm {
                scrutinee: spelled(scrutinee),
                union: union.map(spelled),
                written,
                at,
            },
            ShapeError::NoAdmittingCandidate {
                key,
                arguments,
                listed,
                members,
                shapes,
                at,
            } => ShapeError::NoAdmittingCandidate {
                key,
                arguments: collect(self.lay, arguments.iter().map(|each| upper(*each))),
                listed: collect(
                    self.lay,
                    listed.iter().map(|each| match *each {
                        DeclaredType::Type(ty) => spelled(ty).into(),
                        scheme => scheme,
                    }),
                ),
                members,
                shapes,
                at,
            },
            other => other,
        };
        match unstated {
            Some(unstated) => ShapeError::Unstated {
                unstated,
                refusal: resident(self.lay, named),
            },
            None => named,
        }
    }

    /// What the bound of a `FOR ALL` name leaves unstated for `refused` to hold: `None` where the
    /// value can never satisfy the check, or no such name's bound decides it.
    fn unstated(&self, refused: NeverSatisfied) -> Option<Unstated> {
        let (types, scratch) = (self.types, self.scratch);
        if unsatisfiable(types, scratch, refused.value, refused.wanted).is_some() {
            return None;
        }
        if let Some(wanted) = judge::static_of(types, refused.wanted) {
            let (name, bound) = bound_of(types, scratch, refused.value.upper, wanted)?;
            return self
                .quantified(name)
                .then_some(Unstated::Bound { name, bound });
        }
        matches!(
            judge::own_variable(types, refused.wanted),
            TypeNode::Lexical { .. }
        )
        .then_some(refused.wanted)
        .filter(|name| self.quantified(*name))
        .map(|name| Unstated::Never { name })
    }

    /// Whether `name`, a lexical variable, is a name a `FOR ALL` group in scope declares.
    fn quantified(&self, name: Parametric) -> bool {
        let (TypeNode::Lexical { level, .. }, Some(innermost)) =
            (judge::own_variable(self.types, name), self.chain.last())
        else {
            return false;
        };
        let segment = innermost.shape().segment();
        (self.shapes).declares_quantified(segment, LexicalLevel::of_node(level))
    }
}

/// The lexical variable `read` is, or is a piece of, beside the bound under which it satisfies
/// `wanted`: `wanted` itself for the variable, and a record of the field, or a list of the element,
/// for a piece of one. `None` for any other type, and for a dict's piece.
fn bound_of(
    types: &crate::values::Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    read: Parametric,
    wanted: KType,
) -> Option<(Parametric, KType)> {
    match judge::own_variable(types, read) {
        TypeNode::Lexical { .. } => Some((read, wanted)),
        TypeNode::Projection { base, step, .. } => {
            let whole = match step {
                Step::Field(name) => record_type(types, scratch, [(name, wanted)].into_iter()),
                Step::Element => types.list(wanted),
                Step::Key | Step::Value => return None,
            };
            bound_of(types, scratch, base, whole)
        }
        _ => None,
    }
}
