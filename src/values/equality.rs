//! Structural value equality — what `==` means over data values.
//!
//! A value compares at the type it is seen at, through [the door](super::surface): a record by the
//! fields that type names, each part at its type there. Containers compare their contents only
//! when their seen types are related, one satisfied by the other in either direction; an unrelated
//! pair is unequal without descending. That makes `==` intransitive across ascriptions by design.
//!
//! A tagged value compares by its payload where its seen type is related to the other's, as a
//! container does: its type names its head, so two heads are unrelated. A value sealed behind an
//! opaque view is its own head: outside the view nothing reads its payload.
//!
//! A module or a barrier has no structural equality: a comparison that reaches one on either side
//! is [`Incomparable`], which the `==` builtin reports, never `false`. A function compares by its
//! identity — its body's code and type — and its closure bindings; a quote's code by its
//! syntax, marks included, and the values its `$` names and its filled marks bind.
//!
//! Values that share parts or hold themselves compare as a bisimulation: a pair of knot members,
//! containers or tagged values, each beside the type it is seen at, is recorded before what it holds
//! is compared, and a recorded pair met again counts as equal. So a comparison takes a step per pair
//! of parts met together, not one per path to it. See
//! [README.md § Equality and rendering](README.md#equality-and-rendering) for why that is sound.
//!
//! The comparison runs over an explicit stack of pending pairs, so the stack it uses does not grow
//! with the values' depth. Each pair is a gate — related types, keys, names, lengths, identity —
//! or a leaf, and a passed gate pushes its children. Every answer is a conjunction and any
//! incomparable pair decides, so the result is `Incomparable` if any reached pair is, and otherwise
//! the AND of every gate and leaf reached: neither depends on visit order, and `seen` only grows.
//! A quote's syntax is compared recursively ([`expression_equal`]): parsed syntax nests no deeper
//! than [`MAX_SYNTAX_DEPTH`](crate::parse::MAX_SYNTAX_DEPTH).

use crate::memory::{BumpAllocator, BumpBackedSet, BumpVec, bump_set, program_storage};
use crate::parse::{ExpressionPart, KExpression, KLiteral, ListItem};
use crate::type_lattice::{DeclaredType, KType, satisfied_by};

use super::circular::{Binding, CodeView, Resolved};
use super::surface::Parts;
use super::{Chain, Knotted, Seen, Surface, Value};

/// A comparison reached a module or a barrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Incomparable;

/// The pairs a comparison has yet to compare, each value beside the type it is seen at.
type Pending<'x, 'left, 'right, X, Y> = BumpVec<'x, (Seen<'left, X>, Seen<'right, Y>)>;

/// What one side of a recorded pair is known by: a knot member, or where a plain container or tagged
/// value is laid.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Met<X> {
    Member(X),
    Laid(*const ()),
}

impl<X: Knotted> Met<X> {
    /// The part `surface`, of `value`, shows.
    fn of(value: Value<'_, X>, surface: &Surface<'_, '_, X>) -> Option<Met<X>> {
        match surface.node() {
            Some(node) => Some(Met::Member(node)),
            None => value.laid().map(Met::Laid),
        }
    }
}

/// The pairs a comparison has entered, each part beside the type it is seen at: one part seen at two
/// types shows two surfaces.
type Entered<'x, X, Y> =
    BumpBackedSet<'x, ((Met<X>, DeclaredType<KType>), (Met<Y>, DeclaredType<KType>))>;

impl<'left, X: Knotted> Value<'left, X> {
    /// Whether two values are equal. Numbers follow IEEE (`NaN != NaN`, `-0 == 0`); a tagged value
    /// compares its identity first, so it never equals its bare payload; two types are equal when
    /// they are the same handle; a knot's data node compares as the plain value of its kind would,
    /// its cells read through it; two functions by identity, then their closure bindings; two
    /// quotes' code as syntax, part by part with spans ignored, then the type values its content
    /// composes and the values their names bind.
    /// Each side compares at the type it is seen at: a record by the fields that type names, a
    /// tagged value's payload at its representation. The two sides may live at unrelated
    /// lifetimes. A module or a barrier on either side is [`Incomparable`], and so is a pair whose
    /// contents reach one; a container pair with unrelated types is unequal without descending,
    /// whatever it holds. The pending pairs and the pairs a comparison has entered are staged over
    /// `scratch`.
    pub fn equals<'right, Y: Knotted>(
        &self,
        other: &Value<'right, Y>,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
    ) -> Result<bool, Incomparable> {
        let mut seen = bump_set(scratch);
        let mut pending: Pending<'_, 'left, 'right, X, Y> = BumpVec::new_in(scratch);
        pending.push((Seen::of(*self), Seen::of(*other)));
        let mut equal = true;
        while let Some((left, right)) = pending.pop() {
            equal &= pair_equal(left, right, types, scratch, &mut seen, &mut pending)?;
        }
        Ok(equal)
    }
}

/// One pair's own answer — its gate or its leaf — with the children a passed gate pushes onto
/// `pending`. A pair of parts already entered at the same seen types answers `true` and pushes
/// nothing.
fn pair_equal<'left, 'right, X: Knotted, Y: Knotted>(
    this: Seen<'left, X>,
    that: Seen<'right, Y>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    seen: &mut Entered<'_, X, Y>,
    pending: &mut Pending<'_, 'left, 'right, X, Y>,
) -> Result<bool, Incomparable> {
    #[cfg(test)]
    super::WALK_STEPS.with(|steps| steps.set(steps.get() + 1));
    if this.value().as_opaque().is_some() || that.value().as_opaque().is_some() {
        return Err(Incomparable);
    }
    if let (Some(left), Some(right)) = (this.value().knot_member(), that.value().knot_member()) {
        let entered = (
            (Met::Member(left), this.ktype()),
            (Met::Member(right), that.ktype()),
        );
        match (left.resolve(), right.resolve()) {
            (
                Resolved::Function {
                    identity,
                    instance,
                    closure,
                    composes,
                },
                Resolved::Function {
                    identity: other,
                    instance: solved,
                    closure: others,
                    composes: composing,
                },
            ) => {
                if !seen.insert(entered) {
                    return Ok(true);
                }
                // One identity may be two bodies whose type captures differ with where each sits,
                // so both sides must compose the same slots.
                if identity != other
                    || instance != solved
                    || closure.len() != others.len()
                    || composes != composing
                {
                    return Ok(false);
                }
                let composed = |at: usize| composes.get(at).copied().unwrap_or(true);
                pending.extend(
                    (closure.iter().zip(others).enumerate())
                        .filter(|(at, _)| composed(*at))
                        .map(|(_, (this, that))| {
                            (Seen::of(this.resolve(left)), Seen::of(that.resolve(right)))
                        }),
                );
                return Ok(true);
            }
            (Resolved::Code, Resolved::Code) => {
                if !seen.insert(entered) {
                    return Ok(true);
                }
                // A view is laid flat into storage of the comparison's own.
                let storage = program_storage();
                let writer = storage.brand().writer();
                let read = "a code member reads its syntax";
                let (code, other) = (
                    left.code_view(writer).expect(read),
                    right.code_view(writer).expect(read),
                );
                return Ok(code_gate((code, left), (other, right), pending));
            }
            _ => {}
        }
    }
    Ok(
        match (this.surface(types, scratch), that.surface(types, scratch)) {
            (Some(left), Some(right)) => {
                if let (Some(this), Some(that)) =
                    (Met::of(this.value(), &left), Met::of(that.value(), &right))
                    && !seen.insert(((this, left.ktype().into()), (that, right.ktype().into())))
                {
                    return Ok(true);
                }
                if !surface_gate(&left, &right, types, scratch) {
                    return Ok(false);
                }
                pending.extend((0..left.len()).map(|at| {
                    (
                        left.child(at, types, scratch),
                        right.child(at, types, scratch),
                    )
                }));
                true
            }
            (Some(_), None) | (None, Some(_)) => false,
            (None, None) => match (this.value(), that.value()) {
                (Value::Number(left), Value::Number(right)) => left == right,
                (Value::Bool(left), Value::Bool(right)) => left == right,
                (Value::Null, Value::Null) => true,
                (left, right)
                    if let (Some(left), Some(right)) = (left.as_text(), right.as_text()) =>
                {
                    left == right
                }
                (Value::Type(left), Value::Type(right)) => left.handle() == right.handle(),
                _ => false,
            },
        },
    )
}

/// Whether two surfaces may be equal before their parts are compared: one kind, related seen
/// types — for a tagged value, its head and the arguments stamped on it — then the same keys or
/// visible names, and as many parts.
fn surface_gate<X: Knotted, Y: Knotted>(
    left: &Surface<'_, '_, X>,
    right: &Surface<'_, '_, Y>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> bool {
    let related = |left: KType, right: KType| {
        satisfied_by(types, scratch, left, right) || satisfied_by(types, scratch, right, left)
    };
    let (ktype, other) = (left.ktype(), right.ktype());
    let length = left.len() == right.len();
    match (left.parts(), right.parts()) {
        (Parts::List { .. }, Parts::List { .. }) => related(ktype, other) && length,
        (Parts::Dict { keys, .. }, Parts::Dict { keys: others, .. }) => {
            related(ktype, other) && keys == others && length
        }
        (Parts::Record { .. }, Parts::Record { .. }) => {
            related(ktype, other)
                && length
                && (0..left.len()).all(|at| left.name(at) == right.name(at))
        }
        // A tagged value's type names its head, so two heads, or a sealed value and its payload,
        // are unrelated.
        (Parts::Tagged { .. }, Parts::Tagged { .. }) => related(ktype, other) && length,
        _ => false,
    }
}

/// Two quotes' code: the same syntax, and the same scopes and names bound by their `$` names and
/// filled marks. When they are, each name's two values are pushed onto `pending`.
fn code_gate<'left, 'right, X: Knotted, Y: Knotted>(
    (left, holder): (CodeView<'_, 'left, X>, X),
    (right, other): (CodeView<'_, 'right, Y>, Y),
    pending: &mut Pending<'_, 'left, 'right, X, Y>,
) -> bool {
    let names = |left: &[Binding<'_, X>], right: &[Binding<'_, Y>]| {
        left.len() == right.len()
            && left
                .iter()
                .zip(right)
                .all(|(left, right)| left.key() == right.key())
    };
    // Code whose content composes a name around it is that name's: one written quote born under
    // two bindings of it is two codes.
    if !expression_equal(left.body, right.body)
        || !names(left.bound, right.bound)
        || left.composed != right.composed
    {
        return false;
    }
    pending.extend(left.bound.iter().zip(right.bound).map(|(left, right)| {
        (
            Seen::of(left.link.resolve(holder)),
            Seen::of(right.link.resolve(other)),
        )
    }));
    true
}

/// Quoted code as syntax: the same parts in the same order. A literal compares by what was written
/// and a container literal order-sensitively, since it is syntax and not the value it would build.
pub(super) fn expression_equal(left: &KExpression<'_>, right: &KExpression<'_>) -> bool {
    left.parts.len() == right.parts.len()
        && left
            .parts
            .iter()
            .zip(right.parts)
            .all(|(left, right)| part_equal(&left.value, &right.value))
}

fn part_equal(left: &ExpressionPart<'_>, right: &ExpressionPart<'_>) -> bool {
    use ExpressionPart as Part;
    match (left, right) {
        (Part::Keyword(left), Part::Keyword(right)) => left == right,
        (Part::Identifier(left), Part::Identifier(right)) => left == right,
        (Part::Type(left), Part::Type(right)) => left.symbol() == right.symbol(),
        (Part::Literal(left), Part::Literal(right)) => literal_equal(left, right),
        (Part::MarkedName(mark, left), Part::MarkedName(other, right)) => {
            mark == other && left == right
        }
        (Part::MarkedUse(mark, left), Part::MarkedUse(other, right)) => {
            mark == other && expression_equal(left, right)
        }
        (Part::FilledUse(scope, keys, left), Part::FilledUse(other, held, right)) => {
            scope == other && keys == held && expression_equal(left, right)
        }
        (Part::Splice(left), Part::Splice(right)) => left == right,
        (Part::Expression(left), Part::Expression(right))
        | (Part::SigiledTypeExpr(left), Part::SigiledTypeExpr(right))
        | (Part::RecordType(left), Part::RecordType(right))
        | (Part::QuotedExpression(left), Part::QuotedExpression(right)) => {
            expression_equal(left, right)
        }
        (Part::ListLiteral(left), Part::ListLiteral(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right.iter())
                    .all(|(left, right)| match (left, right) {
                        (ListItem::Part(left), ListItem::Part(right))
                        | (ListItem::Spread(left), ListItem::Spread(right)) => {
                            part_equal(left, right)
                        }
                        _ => false,
                    })
        }
        (Part::Template(left), Part::Template(right)) => {
            left.pieces == right.pieces
                && left.slots.len() == right.slots.len()
                && (left.slots.iter().zip(right.slots.iter())).all(|(left, right)| {
                    left.is_kept() == right.is_kept() && part_equal(left.part(), right.part())
                })
        }
        (Part::DictLiteral(left), Part::DictLiteral(right)) => {
            left.len() == right.len()
                && left.iter().zip(right.iter()).all(|(left, right)| {
                    part_equal(&left.0, &right.0) && part_equal(&left.1, &right.1)
                })
        }
        (Part::RecordLiteral(left), Part::RecordLiteral(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right.iter())
                    .all(|(left, right)| left.0 == right.0 && part_equal(&left.1, &right.1))
        }
        _ => false,
    }
}

/// Literal equality, IEEE for numbers as the values it lowers to are.
fn literal_equal(left: &KLiteral<'_>, right: &KLiteral<'_>) -> bool {
    match (left, right) {
        (KLiteral::Number(left), KLiteral::Number(right)) => left == right,
        (KLiteral::String(left), KLiteral::String(right)) => left == right,
        (KLiteral::Boolean(left), KLiteral::Boolean(right)) => left == right,
        (KLiteral::Null, KLiteral::Null) => true,
        _ => false,
    }
}
