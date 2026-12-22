//! Class-by-class admission and ranking: how an expression shape's priority classes order the
//! solving of its group and the comparison of two candidates under one bucket key.
//!
//! A shape's slots sit in dense priority classes ([`dense_classes`](super::shape::dense_classes));
//! written order puts each slot in a class of its own. [`admit_by_class`] solves a quantified group
//! one class at a time: a class solves each variable its admission reaches, jointly over that
//! class's slots, and every later class admits its arguments against that solution, which is
//! [pinned](super::unify::Collector::pin) in the class's collector. So `FOR ALL #[Elt] #(PAIR x
//! :Elt WITH y :Elt)` fixes `Elt` from `x` and then refuses a `y` that does not lie under it. A
//! variable a class names and does not reach, inside a union member its argument does not take, is
//! left to the next class naming it; the last class naming it solves it whatever reached it.
//! [`admits_shape`](super::sig_relations) runs the same classes with a candidate shape's slot types
//! as the arguments.
//!
//! [`class_at_least`] is the per-class specificity verdict dispatch ranks by, recorded in the
//! tiers' verdict tables under [`Relation::ClassAtLeast`]. It and *fits*' shape clause differ from
//! admission at a call in how an earlier class's outcome reads later: over static types, each
//! stands for every type a call carries under it, so a class that admitted reads each variable it
//! names by its [`Reach`]: one it reached where every argument contributes is fixed to an
//! **interval** of bindings, read later as a lexical variable between its ends; one it did not
//! reach is left to the next class, as at a call; and one some calls may reach and others not is
//! read as a lexical variable over `[Never, bound]` (solving.md § Priority classes). A class that
//! did not admit leaves each as its bound. A slot type no value inhabits (`Never`, `{x :Never}`) stands for no call, so both leave
//! it out of the solve: it solves no variable, and the next class mentioning one solves it. It must
//! still fit its slot, read with what the earlier classes fixed, so *fits* stays transitive
//! through it. A solution already holding a rigid
//! variable of the other candidate stands for an unknown already and is kept. [`select_by_class`]
//! runs the elimination over a candidate list: at each class, every candidate another strictly
//! beats there drops out, and the rest go on.
//!
//! [`judge_by_class`] walks the same classes over arguments known only by their static types, each
//! an [`Interval`], and gives a candidate a [`Verdict`] the load can act on: *never*, *always* or
//! *maybe*, beside its group's solve record: an exact class leaves a variable it does not reach to
//! the next class, and any other class whose reach of a variable a later class names may turn on
//! the call is *maybe*. [`solving_slots`] names the slots a solve reads: those
//! naming a variable their own class first mentions. A later class only admits against that
//! solution, so dispatch hands the solve an argument's static contribution at a solving slot alone.
//!
//! No class solves a piece variable ([`Binding::Piece`](super::node::Binding)): every walk pins it
//! to the [`piece`] of its base's solution as soon as the base is fixed, and checks again each slot
//! typed at it whose class came no later (solving.md § A piece of another variable). Over static types
//! a structural piece reads its base's interval end by end, and a member piece only an exact base;
//! in *fits* and ranking, the piece of the other side's rigid variable is that side's own piece
//! variable over it. [`sig_relations`](super::sig_relations) pins a function type's pieces the same
//! way after its one joint solve.

use crate::symbols::TypeSymbol;
use bumpstorage::{BumpAllocator, BumpVec};

use super::chain::TypeChain;
use super::handle::{Handle, KType, Naming, Parametric, TypeHandle};
use super::lattice::meet_through_variables;
use super::node::{Binding, Group, PieceStep, TypeNode, Variable};
use super::order::fits;
use super::schema::member;
use super::shape::Shape;
use super::sig_relations::{fits_at_open, meet_piece};
use super::stored::Linked;
use super::substitute::{Side, bound_above, read_through};
use super::tiers::Habitat;
use super::unify::{
    Collector, Condition, Interval, MeetOver, Reasons, Report, Reported, Solution, SolveRecord,
    admits, intervals_in, solution_ends,
};
use super::verdicts::Relation;
use super::walk::Variance;
use super::walk::unary::{Visit, visit};

/// The class-by-class walk's state over one declared shape: which class may next solve each
/// variable, and what each variable an earlier class fixed reads as.
///
/// No class solves a piece variable ([`Binding::Piece`]): its `first` is `None`, and it is pinned
/// to the piece of its base's solution as soon as the base is fixed — before any class, where a
/// slot binds the base or none is typed at it, or right after the base's class. A slot typed at a
/// piece is still admitted in its own class with the piece free, so it can solve its other
/// variables, and it is admitted again, as a check, once every piece it is typed at is pinned
/// (solving.md § A piece of another variable).
struct ClassWalk<'s, 'run> {
    declared: Shape<'run>,
    /// The group of the other side's shape, whose variables are rigid: where a base is fixed to one
    /// of them, its piece is the other side's piece variable over it ([`piece`]).
    rigid: Group<'run>,
    /// The group's bounds, each entered once: a group's bounds are handles.
    bounds: &'s [Linked<'run>],
    slots: BumpVec<'s, Linked<'run>>,
    /// Per variable, the class that may next solve it: the lowest whose slots mention it, moved on
    /// past each class that leaves it unreached ([`advance`](Self::advance)); `None` for one only
    /// the return does, one a slot binds and a piece.
    first: BumpVec<'s, Option<u16>>,
    fixed: BumpVec<'s, Option<Linked<'run>>>,
    /// Per slot, whether the walk leaves it out of the solve: over slot types, a slot whose argument
    /// no value inhabits.
    vacuous: BumpVec<'s, bool>,
    /// Per piece variable, the class after which it is pinned: the class that fixes its base.
    /// `None` for a variable that is no piece and for a piece pinned before any class.
    pinned_at: BumpVec<'s, Option<u16>>,
    /// Per slot typed at a piece pinned after its own class's solve, the latest class such a piece
    /// is pinned after: the class whose pins it is checked against again.
    late: BumpVec<'s, Option<u16>>,
    /// Per slot, whether it is checked only then: a late slot typed at pieces alone solves nothing,
    /// and a piece left free reads its argument otherwise than its pin does, so its own class's
    /// solve leaves it out.
    deferred: BumpVec<'s, bool>,
    /// Whether a piece pinned before any class has no piece: no call admits.
    broken: bool,
}

impl<'s, 'run> ClassWalk<'s, 'run> {
    /// The walk over every slot of `declared`.
    fn new(
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        declared: Shape<'run>,
    ) -> Self {
        Self::leaving_out(types, scratch, declared, Group::EMPTY, |_| false)
    }

    /// The walk where each argument is a slot type, standing for every type a call carries under
    /// it. A slot whose argument no value inhabits — `Never`, `{x :Never}`, a union of such, a
    /// variable bounded by one — stands for no call: it solves nothing, and a later class solves its
    /// variables. It must still fit its slot ([`admit_class`](Self::admit_class)).
    /// The other side's variables, rigid, are read through `rigid`, its group.
    fn over_slot_types(
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        declared: Shape<'run>,
        rigid: Group<'run>,
        arguments: &[Linked<'run>],
    ) -> Self {
        Self::leaving_out(types, scratch, declared, rigid, |slot| {
            arguments
                .get(slot)
                .is_some_and(|argument| types.uninhabited(argument))
        })
    }

    /// The walk over the slots of `declared` that `vacuous` does not pick.
    fn leaving_out(
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        declared: Shape<'run>,
        rigid: Group<'run>,
        vacuous: impl Fn(usize) -> bool,
    ) -> Self {
        let group = declared.group();
        let mut slots = BumpVec::new_in(scratch);
        slots.extend(declared.slots());
        let mut left_out = BumpVec::with_capacity_in(slots.len(), scratch);
        left_out.extend((0..slots.len()).map(vacuous));
        let arity = declared.quantifiers.len();
        let bounds = scratch.alloc_slice_fill_iter(
            (0..arity).map(|index| types.enter(declared.bound(index).raw())),
        );
        let mut first = BumpVec::with_capacity_in(arity, scratch);
        first.extend((0..arity).map(|variable| {
            if group.piece_of(variable).is_some() {
                return None;
            }
            slots
                .iter()
                .enumerate()
                .filter(|(index, slot)| {
                    !left_out[*index] && types.references_quantifier(scratch, **slot, variable)
                })
                .map(|(index, _)| declared.classes.get(index))
                .min()
        }));
        let mut fixed = BumpVec::with_capacity_in(arity, scratch);
        fixed.resize(arity, None);
        let mut pinned_at = BumpVec::with_capacity_in(arity, scratch);
        pinned_at.resize(arity, None);
        let mut late = BumpVec::with_capacity_in(slots.len(), scratch);
        late.resize(slots.len(), None);
        let mut deferred = BumpVec::with_capacity_in(slots.len(), scratch);
        deferred.resize(slots.len(), false);
        let mut walk = ClassWalk {
            declared,
            rigid,
            bounds,
            slots,
            first,
            fixed,
            vacuous: left_out,
            pinned_at,
            late,
            deferred,
            broken: false,
        };
        walk.place_pieces(types, scratch);
        walk
    }

    /// Fix each variable `pinned` names (in group order; empty for none) before any class: a
    /// variable a slot binds, which the call solves to the type that slot's argument names. No
    /// class solves it, so a slot typed at it reads it; a piece of it is pinned with it.
    fn seed(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        pinned: &[Option<Linked<'run>>],
    ) {
        for (variable, pin) in pinned.iter().enumerate() {
            if let Some(pin) = pin {
                self.fixed[variable] = Some(*pin);
                self.first[variable] = None;
            }
        }
        self.place_pieces(types, scratch);
    }

    /// Place each piece variable: pin it now where no class fixes its base — a slot binds the base,
    /// or none is typed at it and it reads as its bound — and otherwise mark the class after which
    /// it is pinned, and each slot typed at it whose own class comes no later as checked again
    /// then.
    fn place_pieces(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
    ) {
        let group = self.declared.group();
        self.broken = false;
        self.late.iter_mut().for_each(|late| *late = None);
        for variable in 0..self.fixed.len() {
            let Some((of, step)) = group.piece_of(variable) else {
                continue;
            };
            self.pinned_at[variable] = self.first[of];
            if self.first[of].is_none() {
                let base = self.fixed[of].unwrap_or(self.bounds[of]);
                self.fixed[variable] = piece(types, scratch, self.rigid, base, step);
                self.broken |= self.fixed[variable].is_none();
                continue;
            }
            let at = self.first[of];
            for slot in 0..self.slots.len() {
                if at >= Some(self.declared.classes.get(slot))
                    && types.references_quantifier(scratch, self.slots[slot], variable)
                {
                    self.late[slot] = self.late[slot].max(at);
                }
            }
        }
        for slot in 0..self.slots.len() {
            self.deferred[slot] = self.late[slot].is_some()
                && (0..self.fixed.len()).all(|variable| {
                    group.piece_of(variable).is_some()
                        || !types.references_quantifier(scratch, self.slots[slot], variable)
                });
        }
    }

    /// Pin each piece variable whose base `class` fixed to the piece of what its base reads as:
    /// whether each has the piece. One that has none stays free within its bound.
    fn pin_pieces(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        class: u16,
    ) -> bool {
        let group = self.declared.group();
        let mut pinned = true;
        for variable in 0..self.fixed.len() {
            if self.pinned_at[variable] != Some(class) {
                continue;
            }
            let (of, step) = group
                .piece_of(variable)
                .expect("only a piece is pinned at a class");
            let base = self.fixed[of].unwrap_or(self.bounds[of]);
            self.fixed[variable] = piece(types, scratch, self.rigid, base, step);
            pinned &= self.fixed[variable].is_some();
        }
        pinned
    }

    /// Whether each slot checked again after `class` ([`late`](Self::late)) admits its argument,
    /// jointly, against what is fixed now: a check, which fixes nothing.
    fn admit_late(
        &self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        arguments: &[Linked<'run>],
        class: u16,
    ) -> bool {
        (self.late.iter()).all(|late| *late != Some(class))
            || self
                .admit_where(types, scratch, arguments, |slot| {
                    self.late[slot] == Some(class)
                })
                .solution(types)
                .is_some()
    }

    /// After `class` is fixed, pin the pieces it reaches and check its late slots again: whether
    /// both hold.
    fn after_class(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        arguments: &[Linked<'run>],
        class: u16,
    ) -> bool {
        self.pin_pieces(types, scratch, class) && self.admit_late(types, scratch, arguments, class)
    }

    /// A collector with every fixed variable pinned to what it reads as.
    fn collector(
        &self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
    ) -> Collector<'s, 'run, Linked<'run>> {
        let mut collector = Collector::over(scratch, self.bounds.iter().copied());
        for (index, fixed) in self.fixed.iter().enumerate() {
            if let Some(to) = fixed {
                collector.pin_node(types, index, self.bounds[index], to);
            }
        }
        collector
    }

    /// Whether every slot in `class` that `reads` picks admits its argument, jointly, against what
    /// the earlier classes fixed: the class's solution, or `None`, beside the collector it ran in.
    /// A slot left out of the solve admits apart, in a collector whose solution is dropped: its
    /// argument must fit the slot with each variable no class has fixed free within its bound.
    fn admit_class(
        &self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        arguments: &[Linked<'run>],
        class: u16,
        reads: impl Fn(usize) -> bool,
    ) -> ClassSolve<'s, 'run> {
        self.admit_where(types, scratch, arguments, |slot| {
            self.declared.classes.get(slot) == class && !self.deferred[slot] && reads(slot)
        })
    }

    /// [`admit_class`](Self::admit_class) over the slots `picks` picks, whatever their class.
    fn admit_where(
        &self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        arguments: &[Linked<'run>],
        picks: impl Fn(usize) -> bool,
    ) -> ClassSolve<'s, 'run> {
        let mut collector = self.collector(types, scratch);
        let picks = &picks;
        let pairs = |vacuous: bool| {
            (self.slots.iter().zip(arguments).enumerate())
                .filter(move |(index, _)| picks(*index) && self.vacuous[*index] == vacuous)
                .map(|(_, (slot, argument))| (*slot, *argument))
        };
        let admitted = admit_jointly(types, scratch, &mut collector, pairs(false)) && {
            let mut apart = self.collector(types, scratch);
            admit_jointly(types, scratch, &mut apart, pairs(true)) && apart.solve(types).is_ok()
        };
        ClassSolve {
            admitted,
            collector,
        }
    }

    /// Leave the `variable`-th variable, which `class` names and did not reach, to the next class
    /// naming it: whether one does. The last class naming a variable fixes it whatever reached it.
    /// A piece of it moves its pin class, and its late slots, with it.
    fn advance(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        class: u16,
        variable: usize,
    ) -> bool {
        let next = self.next_class(types, scratch, class, variable);
        if next.is_none() {
            return false;
        }
        self.first[variable] = next;
        self.place_pieces(types, scratch);
        true
    }

    /// The lowest class after `class` whose slots name the `variable`-th variable.
    fn next_class(
        &self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        class: u16,
        variable: usize,
    ) -> Option<u16> {
        (0..self.slots.len())
            .filter(|slot| {
                !self.vacuous[*slot]
                    && self.declared.classes.get(*slot) > class
                    && types.references_quantifier(scratch, self.slots[*slot], variable)
            })
            .map(|slot| self.declared.classes.get(slot))
            .min()
    }

    /// Leave each variable `class` first names and `solve` did not reach to the next class naming
    /// it, as a call's admission does.
    fn advance_unreached(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        class: u16,
        solve: &ClassSolve<'s, 'run>,
    ) {
        for variable in 0..self.first.len() {
            if self.first[variable] == Some(class) && !solve.reached(variable) {
                self.advance(types, scratch, class, variable);
            }
        }
    }

    /// Where each variable `class` first names stands over slot types, each argument standing for
    /// every type a call carries under it: reached for sure, unreached or possibly reached
    /// ([`Reach`]).
    fn reach_over_slot_types(
        &self,
        scratch: BumpAllocator<'s>,
        class: u16,
        solve: &ClassSolve<'s, 'run>,
    ) -> BumpVec<'s, Option<Reach>> {
        let named = |variable: usize| {
            (0..self.slots.len())
                .filter(|slot| {
                    !self.vacuous[*slot]
                        && !self.deferred[*slot]
                        && self.declared.classes.get(*slot) == class
                })
                .any(|slot| names_for_sure(scratch, self.slots[slot], variable))
        };
        let mut states = BumpVec::with_capacity_in(self.first.len(), scratch);
        states.extend((0..self.first.len()).map(|variable| {
            (self.first[variable] == Some(class)).then(|| {
                match (solve.reached(variable), named(variable)) {
                    (false, _) => Reach::Unreached,
                    (true, true) => Reach::Sure,
                    (true, false) => Reach::Possible,
                }
            })
        }));
        states
    }

    /// Fix each variable `class` first mentions to `read(variable)`.
    fn fix(&mut self, class: u16, mut read: impl FnMut(usize) -> Linked<'run>) {
        for variable in 0..self.fixed.len() {
            if self.first[variable] == Some(class) {
                self.fixed[variable] = Some(read(variable));
            }
        }
    }

    /// Fix each variable `class` first mentions to what a later class reads it as where the
    /// arguments are static types: the interval of bindings a call over types under them can make,
    /// read by [`read_later`], widened to `[Never, bound]` for one `states` calls
    /// [possibly reached](Reach::Possible).
    fn fix_to_intervals(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        class: u16,
        solution: &[Linked<'run>],
        states: &[Option<Reach>],
    ) {
        let declared = self.declared;
        let mut positions = BumpVec::new_in(scratch);
        positions.extend(
            (0..self.slots.len())
                .filter(|slot| declared.classes.get(*slot) == class && !self.vacuous[*slot])
                .map(|slot| self.slots[slot]),
        );
        let reach = intervals_in(types, scratch, &positions, self.bounds, solution, false);
        let never = types.never();
        let bounds = self.bounds;
        self.fix(class, |variable| {
            let reach = match states.get(variable).copied().flatten() {
                Some(Reach::Possible) => Interval {
                    lower: never,
                    upper: bounds[variable],
                },
                _ => reach[variable],
            };
            read_later(
                types,
                scratch,
                declared,
                variable,
                reach,
                solution[variable],
            )
        });
    }

    /// Settle `class` over slot types once it admitted at `solution`: leave each variable it left
    /// [unreached](Reach::Unreached) to the next class naming it, and fix the rest
    /// ([`fix_to_intervals`](Self::fix_to_intervals)).
    fn settle_over_slot_types(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        class: u16,
        solve: &ClassSolve<'s, 'run>,
        solution: &[Linked<'run>],
    ) {
        let mut states = self.reach_over_slot_types(scratch, class, solve);
        for (variable, state) in states.iter_mut().enumerate() {
            // The last class naming a variable fixes it whatever reached it: no later class reads
            // it, so its reach changes nothing.
            if state.is_some() && self.next_class(types, scratch, class, variable).is_none() {
                *state = Some(Reach::Sure);
            } else if *state == Some(Reach::Unreached) {
                self.advance(types, scratch, class, variable);
            }
        }
        self.fix_to_intervals(types, scratch, class, solution, &states);
    }

    /// Admit every class in order, fixing each class's variables to its solution, or `None` at the
    /// first class that does not admit.
    fn admit_all(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        arguments: &[Linked<'run>],
    ) -> Option<()> {
        if self.broken {
            return None;
        }
        for class in self.declared.class_indices() {
            let solve = self.admit_class(types, scratch, arguments, class, |_| true);
            let solution = solve.solution(types)?;
            self.advance_unreached(types, scratch, class, &solve);
            self.fix(class, |variable| solution[variable]);
            self.after_class(types, scratch, arguments, class)
                .then_some(())?;
        }
        Some(())
    }
}

/// Solve `declared`'s group against one argument type per slot, class by class — what a keyworded
/// call admits by — each variable `pinned` names (in group order; empty for none) fixed first. The
/// solution in the shape's group order, a variable no slot mentions reading as its bound; `None`
/// when some class does not admit, when `declared` is not a shape, or when the arguments are not
/// one per slot.
pub(super) fn admit_by_class<'s, 'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    declared: Linked<'run>,
    pinned: &[Option<Linked<'run>>],
    arguments: &[Linked<'run>],
) -> Option<&'s [Linked<'run>]> {
    admit_by_class_fixing(types, scratch, declared, pinned, arguments).map(|(solution, _)| solution)
}

/// [`admit_by_class`] beside the class that fixed each variable: the class whose admission reached
/// it, or the last naming it. `None` for a variable a slot binds, a piece, and one no slot names.
pub(super) fn admit_by_class_fixing<'s, 'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    declared: Linked<'run>,
    pinned: &[Option<Linked<'run>>],
    arguments: &[Linked<'run>],
) -> Option<(&'s [Linked<'run>], &'s [Option<u16>])> {
    let declared = Shape::of(declared)?;
    let mut walk = ClassWalk::new(types, scratch, declared);
    if walk.slots.len() != arguments.len() {
        return None;
    }
    walk.seed(types, scratch, pinned);
    walk.admit_all(types, scratch, arguments)?;
    let solution = scratch.alloc_slice_fill_iter(
        (0..walk.fixed.len()).map(|index| walk.fixed[index].unwrap_or(walk.bounds[index])),
    );
    Some((solution, scratch.alloc_slice_copy(&walk.first)))
}

/// Which slots of `declared` its group's solve reads: slot `i` is typed at a variable whose first
/// class — the lowest class whose slots are typed at it — is `i`'s own, and no slot binds it. Empty
/// for anything that is not a shape.
pub(super) fn solving_slots<'s, 'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    declared: Linked<'run>,
) -> &'s [bool] {
    let Some(ranked) = Shape::of(declared) else {
        return &[];
    };
    let walk = ClassWalk::new(types, scratch, ranked);
    let group = ranked.group();
    scratch.alloc_slice_fill_iter((0..walk.slots.len()).map(|slot| {
        let class = ranked.classes.get(slot);
        (0..walk.first.len()).any(|variable| {
            walk.first[variable] == Some(class)
                && group.binding_of(variable) == Binding::Solved
                && types.references_quantifier(scratch, walk.slots[slot], variable)
        })
    }))
}

/// Where a variable a class names stands once the class admitted slot types, each standing for
/// every type a call carries under it: whether every such call reaches it, none does, or some may.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    /// Reached, and named at a position every admitted argument walks through: fixed to its
    /// interval.
    Sure,
    /// Reached by no contribution: left to the next class naming it. An argument under the slot
    /// type takes the members the slot type took, and a pin the walk enters contributes to what it
    /// names ([`Admits::pin_from`](super::unify)), so no call under it reaches the variable here.
    Unreached,
    /// Any other: fixed to a stand-in over `[Never, bound]`, within which a call fixing it here
    /// and one leaving it to a later class both lie.
    Possible,
}

/// Whether `slot` names the `variable`-th variable of its shape's group where every admitted
/// argument contributes to it: under no union member, which an argument may not take, and in no
/// application pin at a contravariant position, where only the pins the carried application holds
/// are admitted. A covariant application admits each of its own pins that names a variable
/// ([`Admits::pin_from`](super::unify)). A nested scheme's group shadows the shape's.
fn names_for_sure(scratch: BumpAllocator<'_>, slot: Linked<'_>, variable: usize) -> bool {
    visit(scratch, slot, &mut |at, node, context| {
        if !at.contains_quantified() || node.binds_quantifiers() {
            return Visit::Skip;
        }
        match *node {
            TypeNode::Quantified { index, .. } if index == variable => Visit::Stop,
            TypeNode::Union { .. } => Visit::Skip,
            TypeNode::SignatureApply { .. } | TypeNode::SignatureMeet { .. }
                if context.variance() == Variance::Contra =>
            {
                Visit::Skip
            }
            _ => Visit::Descend,
        }
    })
}

/// Admit each `(slot, argument)` pair into `collector`, jointly and covariantly: whether every pair
/// admits, stopping at the first that does not.
fn admit_jointly<'s, 'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    collector: &mut Collector<'s, 'run, Linked<'run>>,
    mut pairs: impl Iterator<Item = (Linked<'run>, Linked<'run>)>,
) -> bool {
    pairs.all(|(slot, argument)| {
        admits(types, scratch, slot, argument, Variance::Co, collector).is_ok()
    })
}

/// One priority class's step over the slots a caller knows, the step [`ClassWalk`] takes: each of
/// `slots` admits its argument, jointly, in a collector over the group bounded by `bounds` with
/// each variable `pinned` names pinned — what an earlier class solved — then the collector solves.
/// Each interval is read over `slots` ([`intervals_in`]), a point where `exact` (every argument one
/// type) and the solve is reproducible.
pub(super) fn class_step<'s, 'run: 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    bounds: &[Linked<'run>],
    pinned: &[Option<Linked<'run>>],
    slots: &[(Linked<'run>, Linked<'run>)],
    exact: bool,
) -> SolveRecord<'s> {
    let mut collector = Collector::over(scratch, bounds.iter().copied());
    for (index, to) in pinned.iter().enumerate() {
        if let Some(to) = to {
            collector.pin_node(types, index, bounds[index], to);
        }
    }
    let admitted = admit_jointly(types, scratch, &mut collector, slots.iter().copied());
    let reported = collector.solve_reporting(types, admitted);
    let mut declared = BumpVec::with_capacity_in(slots.len(), scratch);
    declared.extend(slots.iter().map(|(slot, _)| *slot));
    let solution = |solution: &[Linked<'run>], exact: bool| {
        let intervals = intervals_in(types, scratch, &declared, bounds, solution, exact);
        Solution {
            types: scratch
                .alloc_slice_fill_iter(solution.iter().map(|each| Parametric::read(each))),
            intervals: scratch
                .alloc_slice_fill_iter(intervals.iter().map(|each| each.typed::<Parametric>())),
        }
    };
    // Over exact arguments, a conditional solution is the call's own wherever its conditions hold.
    let report = reported.report.map(|report| {
        let exact_ends = exact && report.reasons.is_empty();
        let ends =
            |variable: u16| solution_ends(types, scratch, &declared, variable.into(), exact_ends);
        let conditional = report
            .conditional
            .map(|conditional| solution(conditional.types, exact_ends));
        &*scratch.alloc(report.typed(scratch, ends, conditional))
    });
    let exact = exact && report.is_none();
    SolveRecord {
        solved: reported
            .solution
            .ok()
            .map(|solved| solution(&solved, exact)),
        reached: collector.reach(),
        report,
    }
}

/// One class's admission beside the collector it ran in, which solves it and reports whether a run
/// reproduces that solve ([`Collector::solve_reporting`]).
struct ClassSolve<'s, 'run> {
    admitted: bool,
    collector: Collector<'s, 'run, Linked<'run>>,
}

impl<'s, 'run> ClassSolve<'s, 'run> {
    /// Whether some contribution of the class reached the `variable`-th variable.
    fn reached(&self, variable: usize) -> bool {
        self.collector.reached(variable)
    }

    /// The class's solution, or `None` where it did not admit or its solve fails.
    fn solution(
        &self,
        types: &TypeChain<'run, impl Habitat<'run>>,
    ) -> Option<BumpVec<'s, Linked<'run>>> {
        self.admitted
            .then(|| self.collector.solve(types).ok())
            .flatten()
    }

    /// The class's solve beside its report.
    fn reported(&self, types: &TypeChain<'run, impl Habitat<'run>>) -> Reported<'s, Linked<'run>> {
        self.collector.solve_reporting(types, self.admitted)
    }
}

/// What the load knows of a candidate against arguments of known static types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Some slot, read at its greatest instance, meets its argument's upper end at `Never` or does
    /// not lie above its lower end: no call admits.
    Never,
    /// Every call admits, whatever it carries within the static types.
    Always,
    /// A call may admit.
    Maybe,
}

/// A candidate's verdict, beside the solve record of its group's class-by-class static solve:
/// solved where each class's solve that solves a variable succeeded, and reproducible where a run
/// reproduces each such, so the intervals. A class solving none only admits against the earlier
/// classes' solution, and whether it does is the verdict's to say. A *never* decided
/// before a solve holds at every binding, so its record is reproducible.
#[derive(Clone, Copy, Debug)]
pub struct Judged<'s> {
    pub verdict: Verdict,
    pub solve: SolveRecord<'s>,
}

/// Judge `declared` against one static type per slot, class by class: see README § Priority
/// classes. No argument's upper end is `Never`.
///
/// A class is *never* where some slot, read at its greatest instance, meets its argument's upper
/// end at `Never` or does not lie above its lower end, read below its rigid variables: the carried
/// type lies above that lower end, so the slot admits no call. It admits every call when each slot
/// does: a slot naming its own class's variables where the class is exact — those arguments exact,
/// the earlier variables they name pinned, and the solve over them reproducible
/// ([`Collector::solve_reporting`]) — so the static solve is the call's; a slot whose least instance,
/// earlier variables read at theirs, lies above its argument's upper end; or a bare variable of
/// the class that no other slot of the class names, whose one contribution lies under its bound.
/// An exact class whose static solve fails over the slots naming its own variables is *never*
/// too: that solve is the call's. A slot typed at a piece pinned no earlier than its own class is
/// judged by these tests once the class fixing the piece's base has pinned it, not in its own
/// class: so its verdict is the same wherever it is written.
pub(super) fn judge_by_class<'s, 'run: 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    declared: Linked<'run>,
    pinned: &[Option<Linked<'run>>],
    arguments: &[Interval<Linked<'run>>],
) -> Judged<'s> {
    let unjudged = Judged {
        verdict: Verdict::Maybe,
        solve: SolveRecord {
            solved: None,
            reached: &[],
            report: Some(scratch.alloc(Report {
                reasons: Reasons::UNJUDGED,
                conditions: &[],
                meets: &[],
                downstream: 0,
                conditional: None,
            })),
        },
    };
    let Some(ranked) = Shape::of(declared) else {
        return unjudged;
    };
    let mut walk = ClassWalk::new(types, scratch, ranked);
    if walk.slots.len() != arguments.len() {
        return unjudged;
    }
    let bounds = walk.bounds;
    let arity = ranked.quantifiers.len();
    let mut known: BumpVec<'s, Option<Interval<Linked<'run>>>> =
        BumpVec::with_capacity_in(arity, scratch);
    known.resize(arity, None);
    let mut uppers = BumpVec::with_capacity_in(arguments.len(), scratch);
    uppers.extend(arguments.iter().map(|argument| argument.upper));
    let (mut always, mut solved) = (true, true);
    let mut reached = BumpVec::with_capacity_in(arity, scratch);
    reached.resize(arity, false);
    let mut solved_types = BumpVec::with_capacity_in(arity, scratch);
    solved_types.extend(bounds.iter().copied());
    let mut report = Merged::new(scratch, arity);
    // A variable a slot binds is pinned before every class, to exactly what the call names, and so
    // is a piece no class fixes the base of.
    walk.seed(types, scratch, pinned);
    if walk.broken {
        return unjudged;
    }
    let early = |variable: usize| {
        let piece =
            ranked.group().piece_of(variable).is_some() && walk.pinned_at[variable].is_none();
        let pin = pinned.get(variable).copied().flatten();
        pin.or(piece.then(|| walk.fixed[variable]).flatten())
    };
    for variable in 0..arity {
        if let Some(pin) = early(variable) {
            known[variable] = Some(Interval::point(pin));
            solved_types[variable] = pin;
            report.fix(variable, pin, Interval::point(pin));
        }
    }
    let never = |reached: &[bool]| Judged {
        verdict: Verdict::Never,
        solve: SolveRecord {
            solved: None,
            reached: scratch.alloc_slice_copy(reached),
            report: None,
        },
    };
    // A piece of a variable a binding answers otherwise is solved again at every binding too.
    let pieces_follow = |report: &mut Merged<'s, 'run>| {
        for variable in 0..arity {
            if let Some((of, _)) = ranked.group().piece_of(variable)
                && report.answered_otherwise(of)
            {
                report.downstream(std::iter::once(variable));
            }
        }
    };
    for class in ranked.class_indices() {
        pieces_follow(&mut report);
        let own = |variable: usize| walk.first[variable] == Some(class);
        let in_class = |slot: usize| ranked.classes.get(slot) == class;
        let names = |slot: usize, variable: usize| {
            types.references_quantifier(scratch, walk.slots[slot], variable)
        };
        let pointed = |variable: usize| known[variable].is_some_and(Interval::is_exact);
        let earlier = |variable: usize, bound: Linked<'run>| {
            known[variable].unwrap_or(Interval {
                lower: types.never(),
                upper: bound,
            })
        };
        // A slot checked again once a piece is pinned is judged then, wherever it is written.
        for slot in
            (0..walk.slots.len()).filter(|slot| in_class(*slot) && walk.late[*slot].is_none())
        {
            if admits_none(types, scratch, walk.slots[slot], arguments[slot], &known) {
                return never(&reached);
            }
        }
        let solves = |slot: usize| in_class(slot) && (0..arity).any(|v| own(v) && names(slot, v));
        let owns = (0..arity).any(own);
        // A class solving from a slot typed at a variable a binding answers otherwise than the
        // load solves its own variables again at every binding.
        if (0..walk.slots.len())
            .filter(|slot| solves(*slot))
            .any(|slot| (0..arity).any(|v| report.answered_otherwise(v) && names(slot, v)))
        {
            report.downstream((0..arity).filter(|v| own(*v)));
        }
        let exact_arguments = (0..walk.slots.len())
            .filter(|slot| solves(*slot))
            .all(|slot| {
                arguments[slot].is_exact()
                    && (0..arity).all(|v| own(v) || !names(slot, v) || pointed(v))
            });
        let full = walk.admit_class(types, scratch, &uppers, class, |_| true);
        for variable in (0..arity).filter(|variable| own(*variable)) {
            reached[variable] = full.collector.reached(variable);
        }
        let (full, full_report) = match owns {
            true => {
                let reported = full.reported(types);
                (reported.solution.ok(), reported.report)
            }
            false => (full.solution(types), None),
        };
        // Over exact arguments, the static solve is the call's own where a run binding each
        // lexical variable reproduces it, as a closed one always does. It is taken where a slot
        // or argument names one, or where the full solve failed and it decides *never*.
        let rigid = (0..walk.slots.len())
            .filter(|slot| solves(*slot))
            .any(|slot| {
                walk.slots[slot].contains_rigid() || arguments[slot].upper.contains_rigid()
            });
        let own_solve = (exact_arguments && (rigid || full.is_none())).then(|| {
            walk.admit_class(types, scratch, &uppers, class, solves)
                .reported(types)
        });
        let exact_class =
            exact_arguments && own_solve.as_ref().is_none_or(|own| own.report.is_none());
        if exact_class && own_solve.as_ref().is_some_and(|own| own.solution.is_err()) {
            return never(&reached);
        }
        // Where every condition holds, the conditional solution is the call's own as exactly as a
        // reproducible one is.
        let exact_ends = exact_arguments
            && own_solve
                .as_ref()
                .is_none_or(|own| own.report.is_none_or(|own| own.reasons.is_empty()));
        for slot in (0..walk.slots.len()).filter(|slot| in_class(*slot)) {
            if !always {
                break;
            }
            if walk.late[slot].is_some()
                || exact_class && (0..arity).any(|v| own(v) && names(slot, v))
            {
                continue;
            }
            let least = read_through(
                types,
                scratch,
                walk.slots[slot],
                Side::Below,
                &mut |_, node| match Variable::of(node)? {
                    Variable::Quantified { index, bound } if !own(index) => {
                        Some(earlier(index, bound))
                    }
                    _ => None,
                },
            );
            always = if !least.contains_quantified() {
                fits(types, scratch, arguments[slot].upper, least)
            } else if let TypeNode::Quantified { index, bound } = least.view()
                && own(index)
                && !(0..walk.slots.len())
                    .any(|other| other != slot && in_class(other) && names(other, index))
            {
                fits(types, scratch, arguments[slot].upper, bound)
            } else {
                false
            };
        }
        let mut positions = BumpVec::new_in(scratch);
        positions.extend(
            (0..walk.slots.len())
                .filter(|slot| in_class(*slot))
                .map(|slot| walk.slots[slot]),
        );
        if let Some(full_report) = &full_report {
            report.merge(full_report, |variable| {
                solution_ends(types, scratch, &positions, variable, exact_ends)
            });
        }
        // An exact class's solve is the call's, so a variable it does not reach the call leaves to
        // the next class naming it too. In any other class, where a later class names a variable
        // not named where every argument reaches it, whether the call reaches it turns on what the
        // call carries: the class is unjudged, and the variable read later at `[Never, bound]`.
        let moved = |variable: usize| {
            exact_class
                && !reached[variable]
                && walk.next_class(types, scratch, class, variable).is_some()
        };
        let unsure = |variable: usize| {
            !exact_class
                && walk.next_class(types, scratch, class, variable).is_some()
                && !(reached[variable]
                    && (0..walk.slots.len())
                        .filter(|slot| in_class(*slot))
                        .any(|slot| names_for_sure(scratch, walk.slots[slot], variable)))
        };
        let mut advancing = BumpVec::new_in(scratch);
        advancing.extend((0..arity).filter(|variable| own(*variable) && moved(*variable)));
        match full {
            Some(solution) => {
                let reach =
                    intervals_in(types, scratch, &positions, bounds, &solution, exact_class);
                let conditional = full_report.map(|_| {
                    intervals_in(types, scratch, &positions, bounds, &solution, exact_ends)
                });
                for variable in (0..arity).filter(|v| own(*v) && !advancing.contains(v)) {
                    if unsure(variable) {
                        let anywhere = Interval {
                            lower: types.never(),
                            upper: bounds[variable],
                        };
                        known[variable] = Some(anywhere);
                        solved_types[variable] = solution[variable];
                        report.fix(variable, solution[variable], anywhere);
                        always = false;
                        report.reasons |= Reasons::UNJUDGED;
                        report.any = true;
                        continue;
                    }
                    known[variable] = Some(reach[variable]);
                    solved_types[variable] = solution[variable];
                    let interval = conditional
                        .as_ref()
                        .map_or(reach[variable], |c| c[variable]);
                    report.fix(variable, solution[variable], interval);
                }
                for variable in advancing.iter().copied() {
                    walk.advance(types, scratch, class, variable);
                }
                walk.fix(class, |variable| solution[variable]);
                // Each piece of a variable this class fixed reads at the piece of its base: a
                // structural piece over its base's interval, a member piece only off an exact one.
                // Where one has none, the load leaves the call unjudged.
                for variable in (0..arity).filter(|v| walk.pinned_at[*v] == Some(class)) {
                    let (of, step) = ranked.group().piece_of(variable).expect("a piece");
                    let reach = known[of].expect("a fixed base has an interval");
                    let piece_of = |interval| piece_interval(types, scratch, interval, step);
                    let conditional = report.conditional[of].and_then(|(solved, interval)| {
                        Some((
                            piece(types, scratch, Group::EMPTY, solved, step)?,
                            piece_of(interval)?,
                        ))
                    });
                    let (Some(interval), Some(solved), Some(conditional)) = (
                        piece_of(reach),
                        piece(types, scratch, Group::EMPTY, solution[of], step),
                        conditional,
                    ) else {
                        return unjudged;
                    };
                    known[variable] = Some(interval);
                    solved_types[variable] = solved;
                    reached[variable] = reached[of];
                    report.fix(variable, conditional.0, conditional.1);
                }
                // Each slot checked again after this class is judged now, its pieces pinned, as
                // any slot is in its own class: so where a slot is written changes no verdict.
                let late: BumpVec<'s, usize> = {
                    let mut late = BumpVec::new_in(scratch);
                    late.extend((0..walk.slots.len()).filter(|s| walk.late[*s] == Some(class)));
                    late
                };
                for slot in late.iter().copied() {
                    if admits_none(types, scratch, walk.slots[slot], arguments[slot], &known) {
                        return never(&reached);
                    }
                }
                // Where they do not admit jointly, the static solve may not be the call's, as an
                // unjudged call's is not; the later classes are still judged, as after a class
                // that fails.
                if !walk.after_class(types, scratch, &uppers, class) {
                    always = false;
                    report.reasons |= Reasons::UNJUDGED;
                    report.any = true;
                }
                for slot in late.iter().copied() {
                    if !always {
                        break;
                    }
                    let least = read_through(
                        types,
                        scratch,
                        walk.slots[slot],
                        Side::Below,
                        &mut |_, node| match Variable::of(node)? {
                            Variable::Quantified { index, bound } => {
                                Some(known[index].unwrap_or(Interval {
                                    lower: types.never(),
                                    upper: bound,
                                }))
                            }
                            _ => None,
                        },
                    );
                    always = !least.contains_quantified()
                        && fits(types, scratch, arguments[slot].upper, least);
                }
            }
            None => {
                always = false;
                // A class solving no variable leaves every interval to the earlier classes.
                solved &= !owns;
                match full_report.and_then(|full_report| full_report.conditional) {
                    // A class that fails only on conditions lends its conditional solution; the
                    // later classes read its variables at their bounds, as after any failure.
                    Some(conditional) => {
                        let reach = intervals_in(
                            types,
                            scratch,
                            &positions,
                            bounds,
                            conditional.types,
                            exact_ends,
                        );
                        for variable in (0..arity).filter(|variable| own(*variable)) {
                            let interval = match unsure(variable) {
                                true => Interval {
                                    lower: types.never(),
                                    upper: bounds[variable],
                                },
                                false => reach[variable],
                            };
                            report.fix(variable, conditional.types[variable], interval);
                            report.answer_otherwise(variable);
                        }
                        if (0..arity).any(|variable| own(variable) && unsure(variable)) {
                            report.reasons |= Reasons::UNJUDGED;
                            report.any = true;
                        }
                        // A piece of one reads off it.
                        for variable in (0..arity).filter(|v| walk.pinned_at[*v] == Some(class)) {
                            let (of, step) = ranked.group().piece_of(variable).expect("a piece");
                            let (Some(solved), Some(interval)) = (
                                piece(types, scratch, Group::EMPTY, conditional.types[of], step),
                                piece_interval(types, scratch, reach[of], step),
                            ) else {
                                return unjudged;
                            };
                            report.fix(variable, solved, interval);
                        }
                    }
                    None if owns => report.unsolved(),
                    None => {}
                }
                walk.fix(class, |variable| bounds[variable]);
                walk.pin_pieces(types, scratch, class);
                // Each slot checked again after this class is judged as a later class's slot is,
                // its pieces read within their bounds.
                for slot in (0..walk.slots.len()).filter(|s| walk.late[*s] == Some(class)) {
                    if admits_none(types, scratch, walk.slots[slot], arguments[slot], &known) {
                        return never(&reached);
                    }
                }
            }
        }
    }
    pieces_follow(&mut report);
    Judged {
        verdict: if always {
            Verdict::Always
        } else {
            Verdict::Maybe
        },
        // The intervals are the static solve's, over parametric arguments.
        solve: SolveRecord {
            solved: solved.then(|| Solution {
                types: scratch
                    .alloc_slice_fill_iter(solved_types.iter().map(|each| Parametric::read(each))),
                intervals: scratch.alloc_slice_fill_iter((0..arity).map(|variable| {
                    known[variable]
                        .unwrap_or(Interval::point(bounds[variable]))
                        .typed::<Parametric>()
                })),
            }),
            reached: reached.leak(),
            report: report.laid(bounds),
        },
    }
}

/// Whether `slot`, read at its greatest instance, admits no call within `argument`: where it meets
/// the argument's upper end at `Never`, or does not lie above its lower end. Each of its group's
/// variables reads at its interval in `known`, `[Never, bound]` where none is known; an interval's
/// end may name a lexical variable, read at its ends.
fn admits_none<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    slot: Linked<'run>,
    argument: Interval<Linked<'run>>,
    known: &[Option<Interval<Linked<'run>>>],
) -> bool {
    let greatest = bound_above(
        types,
        scratch,
        read_through(
            types,
            scratch,
            slot,
            Side::Above,
            &mut |_, node| match Variable::of(node)? {
                Variable::Quantified { index, bound } => Some(known[index].unwrap_or(Interval {
                    lower: types.never(),
                    upper: bound,
                })),
                variable => Some(variable.interval_in(types)),
            },
        ),
    );
    let upper = bound_above(types, scratch, argument.upper);
    meet_through_variables(types, scratch, greatest, upper) == Handle::NEVER
        || lower_end_outside(types, scratch, argument.lower, greatest)
}

/// [`judge_by_class`]'s report, merged across the priority classes that own a variable: their
/// reasons, conditions and meets, the conditional solution they assemble, and which variables a
/// binding answers otherwise than the load solved them.
struct Merged<'s, 'run> {
    scratch: BumpAllocator<'s>,
    /// Whether some class reported.
    any: bool,
    reasons: Reasons,
    conditions: BumpVec<'s, Condition<Linked<'run>>>,
    meets: BumpVec<'s, MeetOver<'s, Linked<'run>>>,
    /// Variables answered by a condition or a meet, a bit per group position.
    otherwise: u64,
    downstream: u64,
    /// Per variable, its conditional type and interval, where a class fixed one.
    conditional: BumpVec<'s, Option<(Linked<'run>, Interval<Linked<'run>>)>>,
    /// Whether some class owning a variable failed with no conditional solution.
    unsolved: bool,
}

impl<'s, 'run> Merged<'s, 'run> {
    fn new(scratch: BumpAllocator<'s>, arity: usize) -> Self {
        let mut conditional = BumpVec::with_capacity_in(arity, scratch);
        conditional.resize(arity, None);
        Merged {
            scratch,
            any: false,
            reasons: Reasons::default(),
            conditions: BumpVec::new_in(scratch),
            meets: BumpVec::new_in(scratch),
            otherwise: 0,
            downstream: 0,
            conditional,
            unsolved: false,
        }
    }

    /// Fold in one class's report, each meet's ends as `ends` gives them for its variable.
    fn merge(&mut self, report: &Report<'s, Linked<'run>>, ends: impl Fn(usize) -> (bool, bool)) {
        self.any = true;
        self.reasons |= report.reasons;
        self.conditions.extend(report.conditions.iter().copied());
        for meet in report.meets {
            let (lower, upper) = ends(usize::from(meet.variable));
            self.meets.push(MeetOver {
                lower,
                upper,
                ..*meet
            });
            self.answer_otherwise(usize::from(meet.variable));
        }
    }

    /// Record `variable`'s conditional type and interval.
    fn fix(&mut self, variable: usize, solved: Linked<'run>, interval: Interval<Linked<'run>>) {
        self.conditional[variable] = Some((solved, interval));
    }

    /// Mark `variable` answered by a condition or a meet.
    fn answer_otherwise(&mut self, variable: usize) {
        self.otherwise |= bit(variable);
    }

    fn answered_otherwise(&self, variable: usize) -> bool {
        self.otherwise & bit(variable) != 0
    }

    /// Mark `variables` downstream: a binding solves them again, and so whatever they answer.
    fn downstream(&mut self, variables: impl Iterator<Item = usize>) {
        for variable in variables {
            self.downstream |= bit(variable);
            self.otherwise |= bit(variable);
        }
    }

    /// A class owning a variable failed with no conditional solution.
    fn unsolved(&mut self) {
        self.unsolved = true;
    }

    /// The merged report in scratch, where some class reported; the conditional solution where no
    /// class gave a reason or failed outright, each variable no class fixed at its bound.
    fn laid(mut self, bounds: &[Linked<'run>]) -> Option<&'s Report<'s>> {
        if !self.any {
            return None;
        }
        let scratch = self.scratch;
        self.conditions
            .sort_unstable_by_key(|condition| (condition.a.handle(), condition.b.handle()));
        self.conditions.dedup();
        let conditional = (self.reasons.is_empty() && !self.unsolved).then(|| {
            let at = |variable: usize| {
                self.conditional[variable]
                    .unwrap_or((bounds[variable], Interval::point(bounds[variable])))
            };
            Solution {
                types: scratch.alloc_slice_fill_iter(
                    (0..bounds.len()).map(|variable| Parametric::read(at(variable).0)),
                ),
                intervals: scratch.alloc_slice_fill_iter(
                    (0..bounds.len()).map(|variable| at(variable).1.typed::<Parametric>()),
                ),
            }
        });
        let meets: &'s [MeetOver<'s, Linked<'run>>] = self.meets.leak();
        let merged = Report {
            reasons: self.reasons,
            conditions: self.conditions.leak(),
            meets,
            downstream: self.downstream,
            conditional: None,
        };
        let ends = |variable: u16| {
            let meet = meets.iter().find(|meet| meet.variable == variable);
            meet.map_or((true, true), |meet| (meet.lower, meet.upper))
        };
        Some(scratch.alloc(merged.typed(scratch, ends, conditional)))
    }
}

/// The bit for the `variable`-th position of a group.
fn bit(variable: usize) -> u64 {
    1u64.checked_shl(variable as u32).unwrap_or(0)
}

/// Whether `declared` admits `candidate`'s slot types class by class — `declared`'s variables
/// solved, `candidate`'s rigid — and `declared`'s return then lies under `candidate`'s. A later
/// class reads an earlier variable at its reach interval
/// (README § Priority classes). Both must be shapes under one key and one ranking;
/// the caller checks that.
pub(super) fn admits_by_class<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    declared: Shape<'run>,
    candidate: Shape<'run>,
) -> bool {
    let mut arguments = BumpVec::new_in(scratch);
    arguments.extend(candidate.slots());
    let mut walk =
        ClassWalk::over_slot_types(types, scratch, declared, candidate.group(), &arguments);
    if walk.broken {
        return false;
    }
    for class in declared.class_indices() {
        let solve = walk.admit_class(types, scratch, &arguments, class, |_| true);
        let Some(solution) = solve.solution(types) else {
            return false;
        };
        walk.settle_over_slot_types(types, scratch, class, &solve, &solution);
        if !walk.after_class(types, scratch, &arguments, class) {
            return false;
        }
    }
    let mut collector = walk.collector(types, scratch);
    admits(
        types,
        scratch,
        declared.ret,
        candidate.ret,
        Variance::Contra,
        &mut collector,
    )
    .is_ok()
        && collector.solve(types).is_ok()
}

/// Whether an argument whose static lower end is `lower`, read below its variables, lies outside
/// `slot`: every type the run can carry there lies outside it too, so the candidate never admits.
pub(super) fn lower_end_outside<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    lower: Linked<'run>,
    slot: Linked<'run>,
) -> bool {
    let lower = read_through(types, scratch, lower, Side::Below, &mut |_, node| {
        Some(Variable::of(node)?.interval_in(types))
    });
    !fits(types, scratch, lower, slot)
}

/// Whether `a` strictly outranks `b` at `class`: at least as specific there, and `b` not at least
/// as specific as `a`. A survivor `a` outranks at a class eliminates `b` there.
pub(super) fn outranks<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    a: Linked<'run>,
    b: Linked<'run>,
    class: u16,
) -> bool {
    class_at_least(types, scratch, a, b, class) && !class_at_least(types, scratch, b, a, class)
}

/// Whether `a` is at least as specific as `b` at `class`: `b`'s slots in that class admit `a`'s
/// own, jointly, with each variable an earlier class admitted read at its reach interval
/// ([`read_later`]) and each one an earlier class refused read as its bound. `a`'s variables are
/// rigid.
///
/// A function of the two shape types and the class alone, so it is recorded in the verdict table;
/// one pass computes every class's verdict for the pair and records them all.
pub(super) fn class_at_least<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    a: Linked<'run>,
    b: Linked<'run>,
    class: u16,
) -> bool {
    let relation = Relation::ClassAtLeast(class);
    if let Some(known) = types.verdict(a.handle(), b.handle(), relation) {
        return known;
    }
    let (Some(ranked_a), Some(ranked_b)) = (Shape::of(a), Shape::of(b)) else {
        return false;
    };
    let mut arguments = BumpVec::new_in(scratch);
    arguments.extend(ranked_a.slots());
    let mut walk =
        ClassWalk::over_slot_types(types, scratch, ranked_b, ranked_a.group(), &arguments);
    let bounds = walk.bounds;
    let mut answer = false;
    for each in ranked_b.class_indices() {
        let solve =
            (!walk.broken).then(|| walk.admit_class(types, scratch, &arguments, each, |_| true));
        let solution = solve.as_ref().and_then(|solve| solve.solution(types));
        // A class holds where its solve admits, and its pieces pin and its late slots admit after.
        let holds = match (solve, solution) {
            (Some(solve), Some(solution)) => {
                walk.settle_over_slot_types(types, scratch, each, &solve, &solution);
                walk.after_class(types, scratch, &arguments, each)
            }
            _ => {
                walk.fix(each, |variable| bounds[variable]);
                walk.pin_pieces(types, scratch, each);
                false
            }
        };
        types.record_verdict(a.handle(), b.handle(), Relation::ClassAtLeast(each), holds);
        if each == class {
            answer = holds;
        }
    }
    answer
}

/// The level of a class walk's stand-in, which no lexical variable the elaborator mints shares:
/// the highest level a stored node can hold.
pub(super) const STAND_IN_LEVEL: usize = u32::MAX as usize;

/// What a variable an earlier class solved to `solution` reads as in a later one, over static
/// types: `solution` itself where the reach interval converged, `solution` names a rigid variable
/// of the other side — which stands for one unknown already — or it holds an opaque carrier, an
/// atom no lexical variable's ends may hold; and otherwise a lexical variable between the
/// interval's ends.
fn read_later<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    shape: Shape<'run>,
    variable: usize,
    reach: Interval<Linked<'run>>,
    solution: Linked<'run>,
) -> Linked<'run> {
    if reach.is_exact() || solution.contains_rigid() || solution.contains_carrier() {
        return solution;
    }
    // Neither end holds a rigid variable: an end is the solution, a bound or `Never`, and the
    // solution holds none here.
    types.lexical_node(
        scratch,
        STAND_IN_LEVEL,
        shape.quantifiers[variable],
        reach.lower,
        reach.upper,
    )
}

/// The piece `step` of `base`, a piece variable's base as the walk fixed it: `None` where `base`
/// may lack it. A structural piece as [`projection_node`](TypeChain::projection_node) reads one,
/// a lexical variable's included; a member piece as the signature or meet `through` solves it
/// over a base that fits it ([`member_piece`]). Over a union, the union of its members' pieces. Over `rigid`'s
/// variable — the other side's, in *fits* and ranking — the other side's piece variable over it
/// with the same step, where it has one: the conservative answer, which keeps a shape fitting
/// itself.
pub(super) fn piece<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    rigid: Group<'run>,
    base: Linked<'run>,
    step: PieceStep,
) -> Option<Linked<'run>> {
    match (base.view(), step) {
        (TypeNode::Never, _) => Some(types.never()),
        (TypeNode::Union { members }, _) => {
            let mut pieces = BumpVec::with_capacity_in(members.len(), scratch);
            for member in members.iter() {
                pieces.push(piece(types, scratch, rigid, member, step)?);
            }
            Some(types.union_of(scratch, &pieces))
        }
        (TypeNode::Quantified { index, .. }, _) => {
            let at =
                (0..rigid.names.len()).find(|at| rigid.piece_of(*at) == Some((index, step)))?;
            Some(types.quantified_node(at, rigid.bounds[at]))
        }
        (_, PieceStep::Step(step)) => types.projection_node(scratch, base, step),
        (_, PieceStep::Member { through, label }) => {
            member_piece(types, scratch, base, through, label)
        }
    }
}

/// The piece `step` of every type in `interval`, as an interval: a structural piece is a covariant
/// child, so the interval of its ends' pieces; a member piece only of an exact one.
fn piece_interval<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    interval: Interval<Linked<'run>>,
    step: PieceStep,
) -> Option<Interval<Linked<'run>>> {
    if matches!(step, PieceStep::Member { .. }) && !interval.is_exact() {
        return None;
    }
    let at = |end| piece(types, scratch, Group::EMPTY, end, step);
    Some(Interval {
        lower: at(interval.lower)?,
        upper: at(interval.upper)?,
    })
}

/// The type member `label` that `base` fits `through` at, a signature or an application of one:
/// what [`fits_at_open`] solves `label` to, where it fixes it; through a meet, the one type at
/// which `base` fits every part declaring it ([`meet_piece`]). `None` over a variable, whose
/// binding may fit `through` otherwise.
fn member_piece<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    base: Linked<'run>,
    through: KType,
    label: TypeSymbol,
) -> Option<Linked<'run>> {
    if base.contains_rigid() || base.contains_quantified() {
        return None;
    }
    let through = through.linked(types);
    let (signature, pins) = match through.view() {
        TypeNode::SignatureMeet { members } => {
            return meet_piece(types, scratch, base, members.iter().copied(), label);
        }
        TypeNode::SignatureApply { signature, pins } => (signature, pins.raw()),
        _ => (through, &[][..]),
    };
    let solution = fits_at_open(types, scratch, base, signature, pins)?;
    member(solution, label)
}

/// The survivors of the class-by-class elimination over `shapes` — candidates under one key and
/// one ranking — as indices into `shapes`. At each class, a candidate some other survivor strictly
/// beats there drops out; a class that orders neither of two leaves both to the next.
pub(super) fn select_by_class<'s, 'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    shapes: &[Linked<'run>],
) -> BumpVec<'s, usize> {
    let mut survivors = BumpVec::with_capacity_in(shapes.len(), scratch);
    survivors.extend(0..shapes.len());
    let first = shapes.first().and_then(|shape| Shape::of(shape));
    for class in first.into_iter().flat_map(Shape::class_indices) {
        if survivors.len() <= 1 {
            break;
        }
        let beats = |x: usize, y: usize| outranks(types, scratch, shapes[x], shapes[y], class);
        let mut kept = BumpVec::with_capacity_in(survivors.len(), scratch);
        kept.extend(
            survivors
                .iter()
                .copied()
                .filter(|s| !survivors.iter().any(|t| *t != *s && beats(*t, *s))),
        );
        survivors = kept;
    }
    survivors
}
