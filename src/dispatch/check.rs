//! The overlap check: a user overload may not take operands a builtin overload at its key already
//! takes.
//!
//! It runs where a registration is typed, in the load's walk: as the unit holding it ends, and over
//! a quote's code as the code's closing record is written, which keeps the first refusal for the
//! `EVAL` running the code to report. It reads the registration's expression shape as the load
//! typed it: every closed one is checked, whatever declared types its signature names, and a
//! quantified one as the binding at its group's bounds, so a registration whose types wait on a `$`
//! name or a `\` mark is open at the load and checked nowhere until an `EVAL`'s activation types it
//! with the names bound. One written over
//! run-bound names asks which overload it overlaps ([`judge::overlapping`]): none where its bounds
//! already miss each, else the binding's answer, so a binding that makes it overlap refuses it as
//! a fresh load would; the walk lays that question ([`SiteRule::Overlap`](crate::scope::SiteRule))
//! at the registration's birth, in a quote's code too, where it refuses no load: the instance the
//! `EVAL`'s frame holds answers it, and the frame faults.
//! A `USING … SCOPE` block's surfaced head births no callable and is not checked here: the
//! definition answering it is the module's own, checked where the module is built.
//! A builtin overload whose operands are all `Any` is shadowable and overlaps nothing; any other
//! overlaps a registration when every slot pair meets above `Never`.

use crate::elaborate::judge::{self, Marks};
use crate::knot::KBuiltins;
use crate::memory::{BumpAllocator, BumpVec};
use crate::scope::{
    Answer, BodyShape, Question, Registration, ShapeError, ShapeKind, Slot, Static,
    StaticRegistered,
};
use crate::type_lattice::{DeclaredType, KType, Parametric, instantiate_quantified, shape_slots};
use crate::values::Chain;

#[cfg(test)]
thread_local! {
    /// How many registrations this thread's overlap checks have read: what a test reads to see the
    /// run check nothing.
    pub(super) static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Refuse the first registration in `shape`, or in a body nested in it short of a quote's code,
/// that overlaps a builtin overload at its key, each typed as `typed` reads it.
pub(super) fn overlaps_through<'graph, 'o>(
    marks: &dyn Marks,
    shape: &'graph BodyShape<'graph>,
    typed: &impl Fn(&BodyShape<'graph>, Slot) -> StaticRegistered<'o>,
    builtins: &KBuiltins<'_, '_>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Result<(), ShapeError<'o>>
where
    'graph: 'o,
{
    for registration in shape.registrations() {
        let registered = typed(shape, registration.slot);
        let asked = overlap(
            marks,
            shape,
            registration,
            registered,
            builtins,
            types,
            scratch,
        );
        if let Some(Overlapping {
            rigid: Some(Answer::Overlaps(Some(at))),
            refusals,
            ..
        }) = asked
        {
            return Err(refusals[usize::from(at)]);
        }
    }
    for (_, nested) in shape.nested_shapes() {
        if nested.kind() != ShapeKind::Code {
            overlaps_through(marks, nested, typed, builtins, types, scratch)?;
        }
    }
    Ok(())
}

/// What a registration's overlap check asks: the question, and the refusal of each builtin
/// overload it may overlap, by the question's answer.
pub(super) struct Overlapping<'x, 'o> {
    /// Which builtin overload it overlaps first ([`Question::Overlaps`]).
    pub question: Question<'x>,
    /// Its door's answer at the load.
    pub rigid: Option<Answer>,
    /// Each overload's refusal, by position.
    pub refusals: &'x [ShapeError<'o>],
}

/// Whether `registration`, one of `shape`'s typed `typed`, overlaps a builtin overload at its key,
/// the walk refusing it in that overload's words: asked where it is closed or written over names
/// and births a callable, a quantified one at its group's bounds.
pub(super) fn overlap<'graph, 'o, 'x>(
    marks: &dyn Marks,
    shape: &'graph BodyShape<'graph>,
    registration: &Registration<'graph>,
    typed: StaticRegistered<'_>,
    builtins: &KBuiltins<'_, '_>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
) -> Option<Overlapping<'x, 'o>>
where
    'graph: 'o,
{
    #[cfg(test)]
    CHECKS.with(|checks| checks.set(checks.get() + 1));
    builtins.overloads(registration.key).next()?;
    let form = shape.births(registration.slot).and_then(BodyShape::form)?;
    let registered = match typed {
        Static::Closed(registered) => registered.shape.into(),
        Static::Rigid { value, .. } => value.shape,
        _ => return None,
    };
    // A quantified registration is read at its group's bounds: each bound is concrete, so this is
    // a binding within them, and one that overlaps there refuses the registration.
    let registered = match registered {
        DeclaredType::Type(registered) => registered,
        DeclaredType::Scheme(scheme) => {
            let group = DeclaredType::<Parametric>::Scheme(scheme).view(types).group;
            instantiate_quantified(types, scratch, scheme, group.bounds)
        }
    };
    let mut against = BumpVec::new_in(scratch);
    for index in builtins.overloads(registration.key) {
        let Some(builtin) = builtins
            .get(index)
            .as_callable()
            .and_then(|member| member.builtin())
        else {
            continue;
        };
        let builtin = builtin.ktype();
        if !shape_slots(builtin, types).all(|slot| slot == KType::ANY) {
            against.push(builtin);
        }
    }
    let refusal = |builtin| ShapeError::Overlaps {
        key: registration.elements,
        builtin,
        at: form.source,
    };
    let rigid = judge::overlapping(marks, types, scratch, registered, &against);
    let against = against.leak();
    let question = Question::Overlaps {
        registered,
        against,
    };
    let refusals = scratch.alloc_slice_fill_iter(against.iter().map(|builtin| refusal(*builtin)));
    Some(Overlapping {
        question,
        rigid,
        refusals,
    })
}
