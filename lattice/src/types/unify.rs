//! `admits_with` — the walk that admits a carried type into a declared position and, where the
//! position quantifies, collects what would solve it.
//!
//! Instead of binding a variable to the first argument it meets, the walk records **every**
//! argument type that reaches the variable as a lower contribution (covariant position) or an
//! upper one (contravariant). [`Collector::solve`] bounds each variable by a pair — below by the
//! join of its lower contributions, above by the meet of its upper ones and its bound — and binds
//! the pair's least instance. A solve fails only where the set the pair denotes is empty, and
//! admission cannot depend on the order the slots are read.
//!
//! So `(f _ :Elt _ :Elt)` admits `(1, 2)` with `Elt = Number` and `(1, "x")` with
//! `Elt = (Number | Str)`. A head that wants one type across slots puts them in separate
//! [priority classes](super::ranking).
//!
//! A declared union is admitted through its members, tried most determined first
//! ([`most_determined_first`]): a member that binds nothing and admits wins; otherwise every
//! binding member that admits and that no other admitting member is strictly more specific than
//! ([`member_at_least`]) keeps its contributions. A carried union at a contravariant position keeps
//! every admitting member's, so a variable there is bounded by each. No answer turns on how a union
//! stores its members.
//!
//! A construction collects through [`Collector::least`], whose unreached variables are bounded by
//! `Never` rather than their declared bound: a family is covariant in its parameters, so its least
//! instance is the one the payload asks for.
//!
//! [`intervals`](SolveRecord::intervals) reads a solve over static types as an [`Interval`] per
//! variable: where every solution a solve over arguments within those static types can reach lies.
//!
//! A collector is typed by what it collects. A `Collector<KType>` takes concrete contributions
//! against concrete bounds, so its solution — joins and meets of those — is concrete; a
//! `Collector<Parametric>` may take a variable, which a join keeps beside the rest and the solver's
//! meet relates by the rigid rule. Whatever it is typed by, a collector holds nodes: its public
//! doors enter what they are handed, and the walk contributes the nodes it reaches.
//!
//! Over static types naming lexical variables, [`Collector::solve_reporting`] reports what a run,
//! binding each variable, may not reproduce ([`Report`]): the reasons an admission read a variable
//! in a way its binding may change — through its ends, choosing a declared union's member, or
//! failing a fit over it — or else each check over one that fails ([`Condition`]) and each variable
//! answered by a meet over one ([`MeetOver`]), beside the solution where every condition holds. A
//! closed solve has no report. A carried variable against a declared list, dict or record whose
//! pieces its bound guarantees is read through no end: it is unfolded into that composite over its
//! projections ([`TypeNode::Projection`]), so each child contributes the piece every binding
//! reduces it to.

use crate::symbols::BinderSymbol;
use bumpstorage::{BumpAllocator, BumpVec};

use std::marker::PhantomData;

use super::chain::TypeChain;
use super::handle::{Handle, KType, Naming, Parametric, TypeHandle, wrap};
use super::lattice::{join_iter, meet_through_variables};
use super::node::{Step, TypeNode};
use super::order::{fits, is_subtype_of};
use super::ranking::lower_end_outside;
use super::schema::member;
use super::sig_relations::{Occurs, fits_at_open, parameter_occurs};
use super::signatures::{Application, applications, is_signature_type};
use super::stored::Linked;
use super::substitute::{Side, bound_above, read_through, substitute_quantified};
use super::tiers::Habitat;
use super::verdicts::Relation;
use super::walk::Variance;
use super::walk::binary::{Arm, Lockstep, lockstep};
use super::walk::unary::{Visit, rebuild, visit_free_quantified, visit_in};

/// Why a carried type does not fill a declared position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnifyFailure<T = Parametric> {
    /// The two types disagree structurally, or a leaf position is not satisfied — the ordinary type
    /// mismatch.
    Mismatch,
    /// A variable's lower end — the join of its lower contributions — lies above `upper`, one of its
    /// upper contributions or its bound: the set its pair denotes is empty.
    Disagree { index: usize, lower: T, upper: T },
}

impl<'run> UnifyFailure<Linked<'run>> {
    /// The failure with its two types read as `T`.
    pub(super) fn typed<T: Naming<'run>>(self) -> UnifyFailure<T> {
        match self {
            UnifyFailure::Mismatch => UnifyFailure::Mismatch,
            UnifyFailure::Disagree {
                index,
                lower,
                upper,
            } => UnifyFailure::Disagree {
                index,
                lower: T::read(lower),
                upper: T::read(upper),
            },
        }
    }
}

/// A range of types: every solution a solve can reach over arguments within the static types it
/// collected, or every type a run carries where a static type is read. An end is a bound, not a
/// solution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interval<T = Parametric> {
    pub lower: T,
    pub upper: T,
}

impl<T: Copy + Eq> Interval<T> {
    /// Exactly `kt`.
    pub fn point(kt: T) -> Self {
        Interval {
            lower: kt,
            upper: kt,
        }
    }

    pub fn is_exact(self) -> bool {
        self.lower == self.upper
    }
}

impl<T: TypeHandle> Interval<T> {
    /// Anything under `bound`.
    pub fn within(bound: KType) -> Self {
        Interval {
            lower: wrap(Handle::NEVER),
            upper: wrap(bound.raw()),
        }
    }

    /// Both ends raw: the suite's handle-level reading.
    #[cfg(test)]
    pub(super) fn raw(self) -> Interval<Handle> {
        Interval {
            lower: self.lower.raw(),
            upper: self.upper.raw(),
        }
    }

    /// Both ends' nodes.
    pub(super) fn linked<'run>(
        self,
        types: &TypeChain<'run, impl Habitat<'run>>,
    ) -> Interval<Linked<'run>> {
        Interval {
            lower: types.enter(self.lower.raw()),
            upper: types.enter(self.upper.raw()),
        }
    }
}

impl<'run> Interval<Linked<'run>> {
    /// Both ends as `T`; the caller answers for `T`'s promise.
    pub(super) fn typed<T: TypeHandle>(self) -> Interval<T> {
        Interval {
            lower: wrap(self.lower.handle()),
            upper: wrap(self.upper.handle()),
        }
    }
}

/// What every door that runs a solve hands back, the **solve record**: the solution where the
/// contributions admit one, which variables a contribution reached, and, where a run may not
/// reproduce the solve, a [`Report`] of why ([`Collector::solve_reporting`]). A run reproduces a
/// reproducible record's answer with each lexical variable bound, so a caller may name that answer.
#[derive(Clone, Copy, Debug)]
pub struct SolveRecord<'s, T = Parametric> {
    /// `None` where the contributions admit no solve.
    pub solved: Option<Solution<'s, T>>,
    /// Per variable, in group order, whether some contribution reached it.
    pub reached: &'s [bool],
    /// What the solve could not establish; `None` where a run reproduces it, a failure included.
    pub report: Option<&'s Report<'s, T>>,
}

impl<'s, T> SolveRecord<'s, T> {
    /// Each variable's interval, where the solve succeeded.
    pub fn intervals(&self) -> Option<&'s [Interval<T>]> {
        self.solved.as_ref().map(|solved| solved.intervals)
    }

    /// Whether a run, binding each lexical variable, reproduces the solve: it has no report.
    pub fn reproducible(&self) -> bool {
        self.report.is_none()
    }
}

/// Why a solve has no conditional solution: each a way its admission read a rigid variable that a
/// binding may change, or a judgement that never ran. A set of flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reasons(u8);

impl Reasons {
    /// A carried rigid variable read through its ends: filling a position through its bound, or a
    /// bound split across a declared union's members.
    pub const THROUGH_END: Self = Reasons(1);
    /// A declared union's member chosen, or dropped, over a carried type holding a rigid variable.
    pub const CHOSE_MEMBER: Self = Reasons(1 << 1);
    /// A fit over a rigid variable that failed during admission, or a pin whose place within its
    /// parameter's bound a binding may change.
    pub const FAILED_FIT: Self = Reasons(1 << 2);
    /// An admission that failed for no reason above, where a check over a rigid variable or a meet
    /// over one stands among the partial contributions.
    pub const UNADMITTED: Self = Reasons(1 << 3);
    /// A judgement that could not walk the shape.
    pub const UNJUDGED: Self = Reasons(1 << 4);

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether every reason in `other` is in `self`.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for Reasons {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Reasons(self.0 | other.0)
    }
}

impl std::ops::BitOrAssign for Reasons {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

/// A fit a solution needs that the load could not show: `a` must fit `b`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Condition<T = Parametric> {
    pub a: T,
    pub b: T,
}

/// A variable answered by a meet over a contribution holding a rigid variable: its operands as the
/// solve folds them — the bound first, then the upper contributions in handle order — and which
/// ends of its conditional interval are that meet.
#[derive(Clone, Copy, Debug)]
pub struct MeetOver<'s, T = Parametric> {
    /// The variable's position in its group.
    pub variable: u16,
    pub operands: &'s [T],
    pub lower: bool,
    pub upper: bool,
}

/// What a solve could not establish, laid only where a run may not reproduce it: the reasons its
/// admission gives, or else the conditions and meets its solution rests on.
#[derive(Clone, Copy, Debug)]
pub struct Report<'s, T = Parametric> {
    pub reasons: Reasons,
    /// Sorted by `(a, b)`'s handles and deduplicated. Empty where `reasons` is not.
    pub conditions: &'s [Condition<T>],
    /// In group order. Empty where `reasons` is not.
    pub meets: &'s [MeetOver<'s, T>],
    /// Variables, a bit per group position, that a later priority class solved from a slot typed
    /// at a variable answered by a condition or a meet: a binding solves them again. Only
    /// [`judge_by_class`](super::ranking::judge_by_class) sets it.
    pub downstream: u64,
    /// The solution where every condition holds, each meet as the solve answered it, beside its
    /// intervals. `None` where `reasons` is not empty, where admission failed, or where some check
    /// fails at every binding.
    pub conditional: Option<Solution<'s, T>>,
}

impl<'s, 'run> Report<'s, Linked<'run>> {
    /// The report with its types read as `T`, each meet's ends as `ends` gives them for its
    /// variable, and `conditional` in place of its own conditional solution.
    pub(super) fn typed<T: Naming<'run>>(
        &self,
        scratch: BumpAllocator<'s>,
        ends: impl Fn(u16) -> (bool, bool),
        conditional: Option<Solution<'s, T>>,
    ) -> Report<'s, T> {
        Report {
            reasons: self.reasons,
            conditions: scratch.alloc_slice_fill_iter(self.conditions.iter().map(|each| {
                Condition {
                    a: T::read(each.a),
                    b: T::read(each.b),
                }
            })),
            meets: scratch.alloc_slice_fill_iter(self.meets.iter().map(|meet| {
                let (lower, upper) = ends(meet.variable);
                MeetOver {
                    variable: meet.variable,
                    operands: scratch
                        .alloc_slice_fill_iter(meet.operands.iter().map(|each| T::read(each))),
                    lower,
                    upper,
                }
            })),
            downstream: self.downstream,
            conditional,
        }
    }
}

/// [`Collector::solve_reporting`]'s answer: what [`Collector::solve`] gives, beside the report.
pub struct Reported<'s, T = Parametric> {
    pub solution: Result<BumpVec<'s, T>, UnifyFailure<T>>,
    pub report: Option<Report<'s, T>>,
}

/// A solve's answer, in group order: each variable's type beside its interval, the solutions a
/// call within the arguments' static types reaches ([`intervals_in`]).
#[derive(Clone, Copy, Debug)]
pub struct Solution<'s, T = Parametric> {
    pub types: &'s [T],
    pub intervals: &'s [Interval<T>],
}

/// A concrete interval stands where a parametric one may.
impl From<Interval<KType>> for Interval<Parametric> {
    fn from(interval: Interval<KType>) -> Self {
        Interval {
            lower: interval.lower.into(),
            upper: interval.upper.into(),
        }
    }
}

/// Each variable's interval, from the `solution` a solve over the positions `declared` gave, the
/// group bounded by `bounds`. Where every argument naming a variable was `exact`, each interval is
/// its solution. Otherwise the upper end is the solution where some covariant position under no
/// union names the variable — every admitted argument reaches one — and the bound elsewhere; and
/// the lower end is `Never` where some covariant position names it, and the solution elsewhere.
/// Each end is a solution or a bound, each group bound among the nodes.
pub(super) fn intervals_in<'s, 'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    declared: &[Linked<'run>],
    bounds: &[Linked<'run>],
    solution: &[Linked<'run>],
    exact: bool,
) -> BumpVec<'s, Interval<Linked<'run>>> {
    let mut out = BumpVec::with_capacity_in(solution.len(), scratch);
    out.extend(solution.iter().enumerate().map(|(index, solved)| {
        let (lower, upper) = solution_ends(types, scratch, declared, index, exact);
        Interval {
            lower: if lower { *solved } else { types.never() },
            upper: if upper {
                *solved
            } else {
                bounds.get(index).copied().unwrap_or_else(|| types.any())
            },
        }
    }));
    out
}

/// Whether the `index`-th variable's interval ends, as [`intervals_in`] reads them over the
/// positions `declared`, are its solution: both where `exact`; else the lower where no covariant
/// position names it, and the upper where one under no union does.
pub(super) fn solution_ends<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    declared: &[Linked<'run>],
    index: usize,
    exact: bool,
) -> (bool, bool) {
    if exact {
        return (true, true);
    }
    let mut names = Names::default();
    for position in declared {
        names.over(types, scratch, position, index, Variance::Co, false);
    }
    (!names.named, names.reached)
}

/// Where one variable of a declared group stands at covariant positions: whether one names it, and
/// whether one under no union does.
#[derive(Default)]
struct Names {
    named: bool,
    reached: bool,
}

impl Names {
    /// Read `kt`, at `variance` and under a union or not, for the `index`-th variable. A nested
    /// scheme's group shadows the declared one. A pin is read as the solve admits it
    /// ([`Admits::pin_from`]): at its application's variance, flipped where the signature's
    /// members read the parameter only contravariantly.
    fn over<'run>(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'_>,
        kt: Linked<'run>,
        index: usize,
        variance: Variance,
        under_union: bool,
    ) {
        visit_in(scratch, kt, variance, &mut |at, node, context| {
            if !at.contains_quantified() || node.binds_quantifiers() {
                return Visit::Skip;
            }
            match *node {
                TypeNode::Quantified { index: found, .. } => {
                    if found == index && context.variance() == Variance::Co {
                        self.named = true;
                        self.reached |= !under_union;
                    }
                    Visit::Skip
                }
                TypeNode::Union { members } => {
                    for member in members.iter() {
                        self.over(types, scratch, member, index, context.variance(), true);
                    }
                    Visit::Skip
                }
                TypeNode::SignatureApply { signature, pins } => {
                    for (name, pin) in pins.iter() {
                        let BinderSymbol::Type(name) = name else {
                            unreachable!("an application pins type parameters")
                        };
                        let at = match parameter_occurs(types, scratch, signature, name).0 {
                            Occurs::Only(Variance::Contra) => context.variance().flipped(),
                            Occurs::Only(Variance::Co) | Occurs::Both => context.variance(),
                        };
                        self.over(types, scratch, pin, index, at, under_union);
                    }
                    Visit::Skip
                }
                _ => Visit::Descend,
            }
        });
    }
}

/// What a quantified position's arguments contributed, per variable. Every cell lives in the
/// scratch allocator the collector was built over.
///
/// Cells grow on demand, so a walk that does not know the enclosing group's arity up front can
/// still collect; [`new`](Collector::new) takes the bounds of the group a call knows, so a variable
/// no argument reached solves to its bound.
///
/// `T` is what the collector takes and solves to: every contribution and pin is a `T`, and every
/// bound a [`KType`], so every join and meet the solve takes is a `T`. Each is held as its node.
pub struct Collector<'s, 'run, T = Parametric> {
    scratch: BumpAllocator<'s>,
    lower: BumpVec<'s, BumpVec<'s, Linked<'run>>>,
    upper: BumpVec<'s, BumpVec<'s, Linked<'run>>>,
    /// Each variable's declared bound, recorded off the `Quantified` node when a contribution
    /// reached it.
    bounds: BumpVec<'s, Linked<'run>>,
    /// Everything taken, in arrival order, so a [`rollback`](Self::rollback) pops exactly what a
    /// rejected attempt added and a [`replay`](Self::replay) lays a kept one again.
    trail: BumpVec<'s, Taken<'run>>,
    /// What each [pinned](Self::pin) variable is pinned to.
    pins: BumpVec<'s, Option<Linked<'run>>>,
    /// How some admission read a rigid variable that a binding may change ([`Reasons`]). Never
    /// rolled back — a rejected union member that read one is a choice some binding makes
    /// otherwise.
    reasons: Reasons,
    /// Whether a contribution or bound holding a rigid variable reached the collector. Where none
    /// did and `reasons` is empty, the solve is closed and reproducible.
    rigid_seen: bool,
    /// Where the variables are a signature's head parameters ([`heads`](Self::heads)), the
    /// offered signature's own unpinned parameters, each beside the bound it was declared under.
    heads: Option<&'s [(Linked<'run>, Linked<'run>)]>,
    takes: PhantomData<T>,
}

/// One thing a [`Collector`] took, in its trail.
#[derive(Clone, Copy)]
pub(super) enum Taken<'run> {
    /// `carried` reached the `index`-th variable at `variance` under `bound`, where that cell's
    /// bound was `previous` before.
    Contribution {
        index: usize,
        variance: Variance,
        bound: Linked<'run>,
        carried: Linked<'run>,
        previous: Linked<'run>,
    },
    /// The declared `pin` of a head parameter declared under `bound`, admitted over a free
    /// variable against `solved`, the carried side's. The solve checks it once every variable has
    /// its answer ([`Collector::pin_outside`]).
    Pin {
        pin: Linked<'run>,
        bound: Linked<'run>,
        solved: Linked<'run>,
    },
}

/// A point in a [`Collector`]'s history, for [`Collector::rollback`].
#[derive(Clone, Copy)]
pub(super) struct Mark {
    cells: usize,
    trail: usize,
}

impl<'s, 'run, T> Collector<'s, 'run, T> {
    /// One empty cell per variable of a group bounded by `bounds` — what a call collects its
    /// arguments into. A variable no contribution reaches solves to its bound.
    pub fn new(
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        bounds: &[KType],
    ) -> Self {
        Self::over(scratch, bounds.iter().map(|bound| types.enter(bound.raw())))
    }

    /// One empty cell per head parameter of a signature bounded by `bounds` — what a module's fit
    /// collects into. A head parameter's bound decides which modules fit and reveals nothing to a
    /// reader, so what stands for one opaquely lies under `Any` alone: a carrier, and each of
    /// `offered`, the offered signature's own unpinned parameters. Checked against a bound here,
    /// each reads as an interval from itself up to the bound it met ([`within_head_bound`]). A
    /// `FOR ALL` bound, which its body reads, takes neither.
    pub(super) fn heads(
        scratch: BumpAllocator<'s>,
        bounds: &[Linked<'run>],
        offered: &'s [(Linked<'run>, Linked<'run>)],
    ) -> Self {
        Collector {
            heads: Some(offered),
            ..Self::over(scratch, bounds.iter().copied())
        }
    }

    /// One empty cell per quantifier, each bounded by [`KType::NEVER`] until a contribution reaches
    /// it — what a construction collects a payload into. A family is covariant in its parameters,
    /// so its least instance is the one the payload asks for, and a parameter the payload never
    /// reaches is bounded by `Never`.
    pub fn least(
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        arity: usize,
    ) -> Self {
        Self::over(scratch, std::iter::repeat_n(types.never(), arity))
    }

    /// One empty cell per bound, each cell holding its bound.
    pub(super) fn over(
        scratch: BumpAllocator<'s>,
        bounds: impl ExactSizeIterator<Item = Linked<'run>>,
    ) -> Self {
        let arity = bounds.len();
        let cells = || {
            let mut cells = BumpVec::with_capacity_in(arity, scratch);
            cells.resize_with(arity, || BumpVec::new_in(scratch));
            cells
        };
        let mut held = BumpVec::with_capacity_in(arity, scratch);
        held.extend(bounds);
        let rigid_seen = held.iter().any(|bound| bound.contains_rigid());
        let mut pins = BumpVec::with_capacity_in(arity, scratch);
        pins.resize(arity, None);
        Collector {
            scratch,
            lower: cells(),
            upper: cells(),
            bounds: held,
            trail: BumpVec::new_in(scratch),
            pins,
            reasons: Reasons::default(),
            rigid_seen,
            heads: None,
            takes: PhantomData,
        }
    }

    /// Where the history stands now.
    pub(super) fn mark(&self) -> Mark {
        Mark {
            cells: self.bounds.len(),
            trail: self.trail.len(),
        }
    }

    /// Forget everything taken since `mark`. The trail only ever appends, so it names exactly what
    /// to pop, and a cell the walk grew since then goes with it. A bound read since then stays
    /// recorded.
    pub(super) fn rollback(&mut self, mark: Mark) {
        while self.trail.len() > mark.trail {
            let Taken::Contribution {
                index,
                variance,
                previous,
                ..
            } = self.trail.pop().expect("the trail reaches the mark")
            else {
                continue;
            };
            match variance {
                Variance::Co => self.lower[index].pop(),
                Variance::Contra => self.upper[index].pop(),
            };
            self.bounds[index] = previous;
        }
        self.lower.truncate(mark.cells);
        self.upper.truncate(mark.cells);
        self.bounds.truncate(mark.cells);
        self.pins.truncate(mark.cells);
    }

    /// Everything taken since `mark`, in arrival order, for a later [`replay`](Self::replay) once
    /// a [`rollback`](Self::rollback) has forgotten it.
    pub(super) fn since(&self, mark: Mark) -> BumpVec<'s, Taken<'run>> {
        let mut taken = BumpVec::with_capacity_in(self.trail.len() - mark.trail, self.scratch);
        taken.extend(self.trail[mark.trail..].iter().copied());
        taken
    }

    /// Take `taken` again, in order. A cell a rollback truncated regrows.
    pub(super) fn replay(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        taken: &[Taken<'run>],
    ) {
        for each in taken {
            match *each {
                Taken::Contribution {
                    index,
                    variance,
                    bound,
                    carried,
                    ..
                } => self.contribute(types, index, bound, carried, variance),
                Taken::Pin { pin, bound, solved } => self.check_pin(pin, bound, solved),
            }
        }
    }

    /// Record that the declared `pin` of a head parameter declared under `bound` was admitted
    /// against `solved`, for the solve to check ([`pin_outside`](Self::pin_outside)).
    fn check_pin(&mut self, pin: Linked<'run>, bound: Linked<'run>, solved: Linked<'run>) {
        let held = |taken: &Taken<'run>| match *taken {
            Taken::Pin {
                pin: held,
                bound: under,
                solved: to,
            } => (held, under, to) == (pin, bound, solved),
            Taken::Contribution { .. } => false,
        };
        if !self.trail.iter().any(held) {
            self.rigid_seen |= solved.contains_rigid();
            self.trail.push(Taken::Pin { pin, bound, solved });
        }
    }

    /// The first recorded pin that, with each variable at its place in `answers`, is no pin a
    /// module fits its signature at: as the variable it is over, what it reads as, its parameter's
    /// bound, and whether it or what the carried side fixed holds a rigid variable, which a
    /// binding may move. A pin holds where it reads as what the carried side fixed — a carried
    /// application's own pin is one its module fits at — or lies within the bound
    /// ([`within_head_bound`]). So a variable solved through a pin never leaves the pin's bound,
    /// yet takes no bound of its own from it: its body reads only the bound its group declares.
    fn pin_outside(
        &self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        answers: &[Linked<'run>],
    ) -> Option<(usize, Linked<'run>, Linked<'run>, bool)> {
        let scratch = self.scratch;
        self.trail.iter().find_map(|taken| {
            let Taken::Pin { pin, bound, solved } = *taken else {
                return None;
            };
            let at = substitute_quantified(types, scratch, pin, answers);
            if at == solved
                || within_head_bound(types, scratch, at, bound, self.heads.unwrap_or(&[]))
            {
                return None;
            }
            let mut index = 0;
            visit_free_quantified(scratch, pin, Variance::Co, &mut |found, _| {
                index = found;
                Visit::Stop
            });
            Some((
                index,
                at,
                bound,
                at.contains_rigid() || solved.contains_rigid(),
            ))
        })
    }

    /// Whether some recorded pin is over a variable `answered` holds.
    fn pin_over(&self, answered: impl Fn(usize) -> bool) -> bool {
        self.trail.iter().any(|taken| {
            let Taken::Pin { pin, .. } = *taken else {
                return false;
            };
            visit_free_quantified(
                self.scratch,
                pin,
                Variance::Co,
                &mut |index, _| match answered(index) {
                    true => Visit::Stop,
                    false => Visit::Descend,
                },
            )
        })
    }

    /// Pin the `index`-th variable to `to`, as though `to` had reached it at both polarities, and it
    /// solves to `to`. A later contribution on the wrong side of `to` is refused where it arrives,
    /// so a union whose walk reaches the variable chooses a member the pin allows. How a
    /// class-by-class admission holds a variable an earlier class solved.
    pub fn pin(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        index: usize,
        bound: KType,
        to: T,
    ) where
        T: Naming<'run>,
    {
        self.pin_node(types, index, types.enter(bound.raw()), to.linked(types));
    }

    /// [`pin`](Self::pin) over nodes.
    pub(super) fn pin_node(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        index: usize,
        bound: Linked<'run>,
        to: Linked<'run>,
    ) {
        self.contribute(types, index, bound, to, Variance::Co);
        self.contribute(types, index, bound, to, Variance::Contra);
        self.pins[index] = Some(to);
    }

    /// What the `index`-th variable is pinned to, if anything.
    fn pinned(&self, index: usize) -> Option<Linked<'run>> {
        self.pins.get(index).copied().flatten()
    }

    /// Record that `carried` reached the `index`-th variable at `variance`. A cell the walk grows
    /// past the group it was built over is bounded by `Any`.
    fn contribute(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        index: usize,
        bound: Linked<'run>,
        carried: Linked<'run>,
        variance: Variance,
    ) {
        if self.lower.len() <= index {
            let scratch = self.scratch;
            self.lower
                .resize_with(index + 1, || BumpVec::new_in(scratch));
            self.upper
                .resize_with(index + 1, || BumpVec::new_in(scratch));
            self.bounds.resize(index + 1, types.any());
            self.pins.resize(index + 1, None);
        }
        let cell = match variance {
            Variance::Co => &mut self.lower[index],
            Variance::Contra => &mut self.upper[index],
        };
        if cell.contains(&carried) {
            return;
        }
        self.rigid_seen |= carried.contains_rigid() || bound.contains_rigid();
        cell.push(carried);
        let previous = std::mem::replace(&mut self.bounds[index], bound);
        self.trail.push(Taken::Contribution {
            index,
            variance,
            bound,
            carried,
            previous,
        });
    }

    /// Whether any contribution, lower or upper, reached the `index`-th variable.
    pub(super) fn reached(&self, index: usize) -> bool {
        let reached = |cells: &[BumpVec<'_, Linked<'run>>]| {
            cells.get(index).is_some_and(|cell| !cell.is_empty())
        };
        reached(&self.lower) || reached(&self.upper)
    }

    /// [`reached`](Self::reached) for every variable of the group, in its scratch.
    pub(super) fn reach(&self) -> &'s [bool] {
        self.scratch
            .alloc_slice_fill_iter((0..self.bounds.len()).map(|index| self.reached(index)))
    }

    /// The lower and upper contributions to the `index`-th variable, in arrival order — what
    /// reached it at a covariant position and what reached it at a contravariant one, each by its
    /// handle. Empty for an index no argument reached.
    #[cfg(test)]
    pub(super) fn contributions(&self, index: usize) -> (Vec<Handle>, Vec<Handle>) {
        let cell = |cells: &[BumpVec<'_, Linked<'run>>]| -> Vec<Handle> {
            cells.get(index).map_or(Vec::new(), |cell| {
                cell.iter().map(|node| node.handle()).collect()
            })
        };
        (cell(&self.lower), cell(&self.upper))
    }

    /// The bound recorded for the `index`-th variable, or [`KType::ANY`] for an index no
    /// contribution reached.
    #[cfg(test)]
    pub(super) fn bound(&self, index: usize) -> KType {
        self.bounds
            .get(index)
            .map_or(KType::ANY, |bound| KType::read(bound))
    }

    /// The solution, in canonical quantifier order: per variable the least instance of its pair —
    /// the join of its lower contributions where any reached it, else the meet of its upper ones
    /// and its bound. The join must lie under each upper contribution and the bound, or the set the
    /// pair denotes is empty; and each pin admitted over a variable must then be one a module fits
    /// at ([`pin_outside`](Self::pin_outside)). Built in the collector's own scratch.
    pub fn solve(
        &self,
        types: &TypeChain<'run, impl Habitat<'run>>,
    ) -> Result<BumpVec<'s, T>, UnifyFailure<T>>
    where
        T: Naming<'run>,
    {
        let mut solution = BumpVec::with_capacity_in(self.bounds.len(), self.scratch);
        for index in 0..self.bounds.len() {
            let pair = self.pair(types, index);
            let mut first = None;
            self.failing(types, &pair, |joined, ceiling| {
                first = Some((joined, ceiling));
                false
            });
            if let Some((lower, upper)) = first {
                return Err(UnifyFailure::Disagree {
                    index,
                    lower,
                    upper,
                }
                .typed());
            }
            solution.push(T::read(pair.answer(types, self.scratch)));
        }
        if let Some((index, lower, upper, _)) =
            self.pin_outside(types, &self.nodes(types, &solution))
        {
            return Err(UnifyFailure::Disagree {
                index,
                lower,
                upper,
            }
            .typed());
        }
        Ok(solution)
    }

    /// `solution`'s nodes, in the collector's scratch.
    fn nodes(
        &self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        solution: &[T],
    ) -> BumpVec<'s, Linked<'run>>
    where
        T: Naming<'run>,
    {
        let mut nodes = BumpVec::with_capacity_in(solution.len(), self.scratch);
        nodes.extend(solution.iter().map(|solved| solved.linked(types)));
        nodes
    }

    /// One pass over the variables: the solve, as [`solve`](Self::solve) gives it — a mismatch
    /// where not `admitted` — and, where a run may not reproduce it, why.
    ///
    /// A contribution handed whole to a cell binds member by member, a join of such keeps each
    /// beside the rest, and a verdict that holds over a variable holds at every binding. What may
    /// not: an admission that read a rigid variable in a way its binding may change (`reasons`);
    /// a variable answered by a meet over a contribution holding one, save one answered by an
    /// operand under every other by the rigid rule; and a check over one that fails, save one
    /// whose join's lower end, read below its variables, lies outside the ceiling's upper end,
    /// which fails at every binding; and a pin ([`pin_outside`](Self::pin_outside)) outside its
    /// bound over a type holding one, or over a variable a meet answers. A collector no
    /// contribution holding a rigid variable reached, and whose admission gave no reason, is
    /// reproducible without the pass.
    pub fn solve_reporting(
        &self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        admitted: bool,
    ) -> Reported<'s, T>
    where
        T: Naming<'run>,
    {
        if self.reasons.is_empty() && !self.rigid_seen {
            let solution = match admitted {
                true => self.solve(types),
                false => Err(UnifyFailure::Mismatch),
            };
            return Reported {
                solution,
                report: None,
            };
        }
        let scratch = self.scratch;
        let arity = self.bounds.len();
        let mut solution: Result<BumpVec<'s, T>, UnifyFailure<T>> =
            Ok(BumpVec::with_capacity_in(arity, scratch));
        if !admitted {
            solution = Err(UnifyFailure::Mismatch);
        }
        let mut conditional = BumpVec::with_capacity_in(arity, scratch);
        let mut conditions: BumpVec<'s, (Linked<'run>, Linked<'run>)> = BumpVec::new_in(scratch);
        let mut meets = BumpVec::new_in(scratch);
        // An admission that gave no reason is the run's own wherever every check holds: a check
        // the ends refute fails at every binding, and a meet one operand of which lies under every
        // other by the rigid rule is that operand at every binding.
        let tightened = admitted && self.reasons.is_empty();
        let mut refuted = false;
        for index in 0..arity {
            let pair = self.pair(types, index);
            let answer = pair.answer(types, scratch);
            conditional.push(T::read(answer));
            if pair.joined.is_none() {
                let operand = || {
                    (pair.bound == answer || pair.upper.contains(&answer))
                        && is_subtype_of(types, scratch, answer, pair.bound)
                        && (pair.upper.iter()).all(|op| is_subtype_of(types, scratch, answer, op))
                };
                if pair.upper.iter().any(|upper| upper.contains_rigid())
                    && !(tightened && operand())
                {
                    let operands =
                        scratch.alloc_slice_fill_iter((0..pair.upper.len() + 1).map(|at| {
                            T::read(at.checked_sub(1).map_or(pair.bound, |at| pair.upper[at]))
                        }));
                    meets.push(MeetOver {
                        variable: index as u16,
                        operands,
                        lower: true,
                        upper: true,
                    });
                }
                if let Ok(solved) = &mut solution {
                    solved.push(T::read(answer));
                }
                continue;
            }
            let mut failing = BumpVec::new_in(scratch);
            self.failing(types, &pair, |joined, ceiling| {
                failing.push((joined, ceiling));
                true
            });
            match failing.first() {
                None => {
                    if let Ok(solved) = &mut solution {
                        solved.push(T::read(answer));
                    }
                }
                Some(&(joined, ceiling)) => {
                    if solution.is_ok() {
                        solution = Err(UnifyFailure::Disagree {
                            index,
                            lower: joined,
                            upper: ceiling,
                        }
                        .typed());
                    }
                    if tightened {
                        refuted |= (failing.iter()).any(|(joined, ceiling)| {
                            let above = bound_above(types, scratch, ceiling);
                            lower_end_outside(types, scratch, joined, above)
                        });
                    }
                    // A closed check is refuted: it fails at every binding.
                    if joined.contains_rigid() || ceiling.contains_rigid() {
                        conditions.extend(failing.iter().copied());
                    }
                }
            }
        }
        let found = !refuted && (!conditions.is_empty() || !meets.is_empty());
        // A pin outside its bound fails the solve. Over a rigid variable, or beside an answer a
        // binding may change, a binding may put it within; and a pin over a variable a meet
        // answers is checked at no answer a run reproduces. Either verdict is the run's to repeat.
        let mut reasons = self.reasons;
        if admitted {
            let outside = self.pin_outside(types, &self.nodes(types, &conditional));
            if let Some((index, lower, upper, _)) = outside
                && solution.is_ok()
            {
                solution = Err(UnifyFailure::Disagree {
                    index,
                    lower,
                    upper,
                }
                .typed());
            }
            let answered = |index: usize| meets.iter().any(|meet| meet.variable as usize == index);
            let moves = outside.is_some_and(|(.., rigid)| found || rigid);
            if !refuted && (moves || self.pin_over(answered)) {
                reasons |= Reasons::FAILED_FIT;
            }
        }
        let reasons = match (reasons.is_empty(), admitted) {
            (false, _) => reasons,
            (true, false) if found => Reasons::UNADMITTED,
            (true, true) if found => Reasons::default(),
            _ => {
                return Reported {
                    solution,
                    report: None,
                };
            }
        };
        let report = match reasons.is_empty() {
            false => Report {
                reasons,
                conditions: &[],
                meets: &[],
                downstream: 0,
                conditional: None,
            },
            true => {
                conditions.sort_unstable_by_key(|(a, b)| (a.handle(), b.handle()));
                conditions.dedup();
                let conditional = conditional.leak();
                Report {
                    reasons,
                    conditions: scratch.alloc_slice_fill_iter(conditions.iter().map(|(a, b)| {
                        Condition {
                            a: T::read(a),
                            b: T::read(b),
                        }
                    })),
                    meets: meets.leak(),
                    downstream: 0,
                    conditional: Some(Solution {
                        types: conditional,
                        intervals: scratch.alloc_slice_fill_iter(conditional.iter().map(|each| {
                            Interval {
                                lower: *each,
                                upper: *each,
                            }
                        })),
                    }),
                }
            }
        };
        Reported {
            solution,
            report: Some(report),
        }
    }

    /// The `index`-th variable's pair as the solve reads it. A cell holding a parametric
    /// contribution is read in handle order, not arrival order. A join or meet that keeps a
    /// variable beside a member the rigid rule orders under it answers equivalent but distinct
    /// handles in different orders, so arrival order would leak slot order into the answer. Over
    /// concrete contributions both are exact by handle in any order.
    fn pair<'a>(
        &'a self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        index: usize,
    ) -> Pair<'a, 'run> {
        let scratch = self.scratch;
        let lower = in_handle_order(scratch, &self.lower[index]);
        let upper = in_handle_order(scratch, &self.upper[index]);
        Pair {
            bound: self.bounds[index],
            joined: (!lower.is_empty()).then(|| join_iter(types, scratch, lower.iter().copied())),
            upper,
        }
    }

    /// Hand `sink` each check of `pair` that fails, as `(joined, ceiling)`, while it answers
    /// `true`: each upper contribution in handle order, then the bound. A pair with no lower
    /// contribution has no check.
    fn failing(
        &self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        pair: &Pair<'_, 'run>,
        mut sink: impl FnMut(Linked<'run>, Linked<'run>) -> bool,
    ) {
        let scratch = self.scratch;
        let Some(joined) = pair.joined else {
            return;
        };
        // Each ceiling on its own: a meet may land below the greatest lower bound.
        for ceiling in pair.upper {
            if !fits(types, scratch, joined, ceiling) && !sink(joined, ceiling) {
                return;
            }
        }
        let within = match self.heads {
            Some(offered) => within_head_bound(types, scratch, joined, pair.bound, offered),
            None => fits(types, scratch, joined, pair.bound),
        };
        if !within {
            sink(joined, pair.bound);
        }
    }
}

/// Whether `kt` lies within `bound`, the bound a signature's head parameter was declared under:
/// *fits*, with each opaque atom `kt` holds read from above. A carrier reads as an interval from
/// itself up to the bound its view's source met, and each of `offered` — an offered signature's
/// own unpinned parameters, each beside the bound it was declared under — up to that bound. So
/// each meets `bound` through that one at a covariant position and stays itself at a contravariant
/// one. The one place a hidden bound is read: what a head parameter's solution
/// ([`Collector::heads`]), an asked application's pin
/// ([`fits_application`](super::sig_relations::fits_application)) and a pin a solve reaches
/// ([`Collector::pin_outside`]) are each checked by.
pub(super) fn within_head_bound<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    kt: Linked<'run>,
    bound: Linked<'run>,
    offered: &[(Linked<'run>, Linked<'run>)],
) -> bool {
    let held = read_through(types, scratch, kt, Side::Above, &mut |at, node| {
        let met = match *node {
            TypeNode::Carrier { met, .. } => met,
            _ => offered.iter().find(|(held, _)| *held == at)?.1,
        };
        Some(Interval {
            lower: at,
            upper: met,
        })
    });
    fits(types, scratch, held, bound)
}

/// One variable's pair as [`Collector::solve`] reads it: its bound, the join of its lower
/// contributions where any reached it, and its upper contributions in handle order.
struct Pair<'s, 'run> {
    bound: Linked<'run>,
    joined: Option<Linked<'run>>,
    upper: &'s [Linked<'run>],
}

impl<'run> Pair<'_, 'run> {
    /// The pair's least instance where every check holds: the join of its lower contributions
    /// where any reached it — spelled as an upper contribution a parametric join equals
    /// ([`equal_ceiling`]) — else the meet of its upper ones and its bound.
    fn answer(
        &self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'_>,
    ) -> Linked<'run> {
        match self.joined {
            Some(joined) => equal_ceiling(types, scratch, joined, self.upper).unwrap_or(joined),
            None => self.upper.iter().fold(self.bound, |met, each| {
                meet_through_variables(types, scratch, met, each)
            }),
        }
    }
}

/// The ceiling among `upper` that a parametric `joined` is at every binding — each ordered under
/// the other, as a join keeping a variable beside a member above its bound is that member — a
/// concrete one first. A pin contributes its type from both sides, and a substituted pin fits by
/// handle, so the least instance is spelled as the ceiling. `None` over a concrete join, which a
/// ceiling over it already is by handle.
fn equal_ceiling<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    joined: Linked<'run>,
    upper: &[Linked<'run>],
) -> Option<Linked<'run>> {
    if joined.is_concrete() {
        return None;
    }
    let equal = |ceiling: &&Linked<'run>| {
        is_subtype_of(types, scratch, joined, ceiling)
            && is_subtype_of(types, scratch, ceiling, joined)
    };
    let concrete = upper
        .iter()
        .filter(|ceiling| ceiling.is_concrete())
        .find(equal);
    concrete.or_else(|| upper.iter().find(equal)).copied()
}

/// A collector cell in handle order where it holds a parametric contribution among two or more,
/// copied into `scratch` and sorted; the cell itself, in arrival order, otherwise. A concrete cell
/// keeps arrival order so a union it joins to keeps the members in the order the slots wrote them.
fn in_handle_order<'a, 'run>(
    scratch: BumpAllocator<'a>,
    cell: &'a [Linked<'run>],
) -> &'a [Linked<'run>] {
    if cell.len() < 2 || cell.iter().all(|each| each.is_concrete()) {
        return cell;
    }
    let sorted = scratch.alloc_slice_copy(cell);
    sorted.sort_unstable();
    sorted
}

/// Does `carried` fill the position `declared`, and what does it contribute to the variables there?
///
/// A declared type holding no free quantifier answers in one step through *fits*, which is what
/// keeps every unquantified slot off this walk entirely. Admission itself only ever fails with
/// [`UnifyFailure::Mismatch`]; [`UnifyFailure::Disagree`] is [`Collector::solve`]'s.
///
/// What reaches a variable is `carried` or a part of it, so a collector of `T`s takes a `T`.
pub fn admits_with<'run, T: TypeHandle>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    declared: Parametric,
    carried: T,
    variance: Variance,
    collector: &mut Collector<'_, 'run, T>,
) -> Result<(), UnifyFailure<T>> {
    admits(
        types,
        scratch,
        types.enter(declared.raw()),
        types.enter(carried.raw()),
        variance,
        collector,
    )
    .map_err(UnifyFailure::typed)
}

/// [`admits_with`] over nodes, for the lattice's own walks.
pub(super) fn admits<'run, T>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    declared: Linked<'run>,
    carried: Linked<'run>,
    variance: Variance,
    collector: &mut Collector<'_, 'run, T>,
) -> Result<(), UnifyFailure<Linked<'run>>> {
    lockstep(
        types,
        scratch,
        declared,
        carried,
        variance,
        &mut Admits { collector },
    )
}

/// The declared members of a union in the order they are tried against one carried member: an exact
/// match first, then the members with nothing to solve, then the rest, each strictly more specific
/// one ([`member_at_least`]) before the members it is more specific than, and none whose greatest
/// instance `carried` does not fit — beside whether that filter dropped a member some binding of
/// `carried`'s rigid variables may fit: one its lower end, read below them, fits.
///
/// Binding is the last resort. A member that admits without touching a variable gives a smaller
/// least instance: trying a free variable first would let it swallow a member that matches exactly,
/// so `(Elt | Number)` admitting `Number` would bind `Elt` larger than it needs to be. Among the
/// members that bind, the more specific binds less, so `((LIST OF Elt) | Key)` admitting `[1]`
/// binds `Elt` to `Number`, not `Key` to the list. Two members neither of which is more specific
/// that one argument can both admit each keep their contributions
/// ([`Admits::admit_one`]).
pub(super) fn most_determined_first<'s, 'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    declared: &[Linked<'run>],
    carried: Linked<'run>,
) -> (BumpVec<'s, Linked<'run>>, bool) {
    let mut order = BumpVec::with_capacity_in(declared.len(), scratch);
    if declared.contains(&carried) {
        order.push(carried);
    }
    for member in declared {
        if *member != carried && !member.contains_quantified() {
            order.push(*member);
        }
    }
    let mut binding = BumpVec::with_capacity_in(declared.len(), scratch);
    binding.extend(
        (declared.iter().copied())
            .filter(|member| *member != carried && member.contains_quantified()),
    );
    // A member whose greatest instance `carried` does not fit has no solve that admits it, though
    // its walk may admit: the solve checks each variable's bound after the choice. Dropped here, so
    // two members disjoint above are never both tried.
    let mut dropped = false;
    if binding.len() > 1 {
        binding.retain(|member| {
            let above = bound_above(types, scratch, member);
            let kept = fits(types, scratch, carried, above);
            dropped |= !kept
                && carried.contains_rigid()
                && !lower_end_outside(types, scratch, carried, above);
            kept
        });
    }
    let beats = |a: Linked<'run>, b: Linked<'run>| {
        member_at_least(types, scratch, a, b) && !member_at_least(types, scratch, b, a)
    };
    while !binding.is_empty() {
        let next = match binding.len() {
            1 => 0,
            _ => (0..binding.len())
                .find(|at| !binding.iter().any(|other| beats(*other, binding[*at])))
                .unwrap_or(0),
        };
        order.push(binding.remove(next));
    }
    (order, dropped)
}

/// Whether the union member `a` is at least as specific as its fellow member `b`: `b` admits `a`
/// with `a`'s variables rigid, as [`class_at_least`](super::ranking::class_at_least) compares two
/// shapes' slots. Recorded in the verdict table.
pub(super) fn member_at_least<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    a: Linked<'run>,
    b: Linked<'run>,
) -> bool {
    if let Some(known) = types.verdict(a.handle(), b.handle(), Relation::MemberAtLeast) {
        return known;
    }
    let mut collector = Collector::<Linked<'run>>::new(types, scratch, &[]);
    let answer = admits(types, scratch, b, a, Variance::Co, &mut collector).is_ok()
        && collector.solve(types).is_ok();
    types.record_verdict(a.handle(), b.handle(), Relation::MemberAtLeast, answer);
    answer
}

/// The collecting [`Lockstep`] instance. It holds the caller's collector so a union's members can
/// be tried in turn — the declared side's at a covariant position, the carried side's at a
/// contravariant one — each from the same point, rolling back what every one contributed and
/// replaying the contributions of those that keep theirs.
struct Admits<'c, 's, 'run, T> {
    collector: &'c mut Collector<'s, 'run, T>,
}

type Admission<'run> = Result<(), UnifyFailure<Linked<'run>>>;

/// What [`Lockstep::set_wise`] hands back to recurse through.
type Recurse<'r, 'run, S> =
    &'r mut dyn FnMut(&mut S, Linked<'run>, Linked<'run>, Variance) -> Admission<'run>;

impl<'run, T> Admits<'_, '_, 'run, T> {
    /// Whether some member of `declared` admits the one carried type `one`, tried most determined
    /// first. A member that binds nothing and admits wins outright. Otherwise every binding member
    /// is tried from the same point, and every admitting one no other admitting one is strictly
    /// more specific than ([`member_at_least`]) keeps its contributions, so no answer turns on the
    /// order the union stores its members in.
    fn admit_one(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'_>,
        declared: &[Linked<'run>],
        one: Linked<'run>,
        v: Variance,
        recurse: Recurse<'_, 'run, Self>,
    ) -> bool {
        let (order, dropped) = most_determined_first(types, scratch, declared, one);
        // A member dropped because `one` does not fit it may admit at a binding of a rigid
        // variable `one` holds, so the choice is the binding's.
        if dropped {
            self.collector.reasons |= Reasons::CHOSE_MEMBER;
        }
        let binds = |member: &Linked<'run>| *member != one && member.contains_quantified();
        for option in order.iter().filter(|member| !binds(member)) {
            let mark = self.collector.mark();
            match recurse(self, option, one, v) {
                Ok(()) => return true,
                Err(_) => self.collector.rollback(mark),
            }
        }
        let base = self.collector.mark();
        let mut admitted = BumpVec::new_in(scratch);
        for option in order.iter().filter(|member| binds(member)) {
            if recurse(self, option, one, v).is_ok() {
                admitted.push((*option, self.collector.since(base)));
            }
            self.collector.rollback(base);
        }
        let beats = |a: Linked<'run>, b: Linked<'run>| {
            member_at_least(types, scratch, a, b) && !member_at_least(types, scratch, b, a)
        };
        for (member, contributions) in admitted.iter() {
            if !admitted.iter().any(|(other, _)| beats(*other, *member)) {
                self.collector.replay(types, contributions);
            }
        }
        !admitted.is_empty()
    }

    /// Contravariant, the declared side lies under the carried one: every declared member must lie
    /// under some carried member. A declared member the carried side holds by handle lies under it
    /// with nothing to contribute; otherwise every carried member it lies under keeps its
    /// contributions, so a variable there is bounded by each and the answer reads no member order.
    /// A declared variable lies under the carried side whole: its one upper end is the union; a
    /// member chosen for it would narrow it to that member alone.
    fn under_carried(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'_>,
        declared: &[Linked<'run>],
        carried: &[Linked<'run>],
        recurse: Recurse<'_, 'run, Self>,
    ) -> Admission<'run> {
        for one in declared {
            if matches!(one.view(), TypeNode::Quantified { .. }) {
                let whole = match carried {
                    [single] => *single,
                    _ => types.union_of(scratch, carried),
                };
                recurse(self, one, whole, Variance::Contra)?;
                continue;
            }
            if carried.contains(one) {
                continue;
            }
            let base = self.collector.mark();
            let mut admitted = BumpVec::new_in(scratch);
            for option in carried {
                if recurse(self, one, option, Variance::Contra).is_ok() {
                    admitted.push(self.collector.since(base));
                }
                self.collector.rollback(base);
            }
            if admitted.is_empty() {
                return Err(UnifyFailure::Mismatch);
            }
            for contributions in admitted.iter() {
                self.collector.replay(types, contributions);
            }
        }
        Ok(())
    }
}

impl<'run, T> Admits<'_, '_, 'run, T> {
    /// Whether the signature type `carried` fills the declared signature type `declared`, which
    /// pins a parameter to a type over a free variable. A variable an earlier class pinned is read
    /// at its pin first. Each open pin is then solved from what the carried side fixes for it: its
    /// own pin where an application of the same signature pins it, else what `carried`'s least fit
    /// to the signature solves the parameter to. Every pin a module fits at is admitted, as the
    /// parameter occurs in the signature's members and within its bound
    /// ([`pin_from`](Self::pin_from)).
    fn signature(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'_>,
        declared: Linked<'run>,
        carried: Linked<'run>,
        v: Variance,
    ) -> Admission<'run> {
        let collector = &*self.collector;
        let read = rebuild(
            types,
            scratch,
            declared,
            &mut |at, node, context| match *node {
                _ if !at.contains_quantified() => Some(at),
                TypeNode::Quantified { index, .. } if context.binder_depth() == 0 => {
                    collector.pinned(index)
                }
                _ => None,
            },
        );
        if read != declared {
            return lockstep(types, scratch, read, carried, v, self);
        }
        let asked = applications(scratch, declared).expect("a signature type");
        let held = applications(scratch, carried).expect("a signature type");
        match v {
            Variance::Co => {
                for application in asked.iter() {
                    self.fills(types, scratch, *application, &held, carried)?;
                }
                Ok(())
            }
            Variance::Contra => {
                for upper in held.iter() {
                    self.lies_under(types, scratch, &asked, *upper, declared)?;
                }
                Ok(())
            }
        }
    }

    /// Covariant: `carried`, holding `held`, fits the one declared application `asked`.
    fn fills(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'_>,
        asked: Application<'_, 'run>,
        held: &[Application<'_, 'run>],
        carried: Linked<'run>,
    ) -> Admission<'run> {
        let (open, fixed) = split_pins(scratch, asked.pins);
        let unpinned = types.signature_apply(scratch, asked.signature, &fixed);
        let fits_fixed = |collector: &mut Collector<'_, 'run, T>| {
            if fits(types, scratch, carried, unpinned) {
                return Ok(());
            }
            if carried.contains_rigid() || unpinned.contains_rigid() {
                collector.reasons |= Reasons::FAILED_FIT;
            }
            Err(UnifyFailure::Mismatch)
        };
        if open.is_empty() {
            return fits_fixed(self.collector);
        }
        let pinning = |application: &&Application<'_, 'run>| {
            application.signature == asked.signature
                && open
                    .iter()
                    .all(|(name, _)| application.pin(name.symbol()).is_some())
        };
        // The carried side's applications of the signature, each pinning every open name: where
        // they agree, the pins the module fits at. Where they pin apart, the module's least fit
        // reads them all, as it reads any module's: each pin alone would read one part.
        let mut pinned = held.iter().filter(pinning).peekable();
        if let Some(first) = pinned.peek().copied() {
            let agree = pinned.all(|application| {
                (open.iter())
                    .all(|(name, _)| application.pin(name.symbol()) == first.pin(name.symbol()))
            });
            if agree {
                for (name, pin) in open.iter() {
                    let solved = first.pin(name.symbol()).expect("it pins every open name");
                    let parameter = (asked.signature, *name);
                    self.pin_from(types, scratch, parameter, pin, solved, Variance::Co)?;
                }
                return fits_fixed(self.collector);
            }
        }
        if carried.contains_rigid() {
            self.collector.reasons |= Reasons::THROUGH_END;
        }
        let Some(solution) = fits_at_open(types, scratch, carried, asked.signature, &fixed) else {
            return Err(UnifyFailure::Mismatch);
        };
        for (name, pin) in open.iter() {
            let BinderSymbol::Type(name) = name else {
                unreachable!("an application pins type parameters")
            };
            let solved = member(solution, *name).expect("a fit solves every parameter");
            let parameter = (asked.signature, BinderSymbol::Type(*name));
            self.pin_from(types, scratch, parameter, pin, solved, Variance::Co)?;
        }
        Ok(())
    }

    /// Contravariant: the declared applications `asked` lie under the one carried application
    /// `upper`. Every one of the same signature must pin each of `upper`'s pins, an open one
    /// solved at it, so the solve reads no storage order; with none, `declared` must lie under
    /// `upper` with its variables rigid.
    fn lies_under(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'_>,
        asked: &[Application<'_, 'run>],
        upper: Application<'_, 'run>,
        declared: Linked<'run>,
    ) -> Admission<'run> {
        let mut lowers = (asked.iter())
            .filter(|application| application.signature == upper.signature)
            .peekable();
        if lowers.peek().is_none() {
            if fits(types, scratch, declared, upper.node(types, scratch)) {
                return Ok(());
            }
            self.collector.reasons |= Reasons::FAILED_FIT;
            return Err(UnifyFailure::Mismatch);
        }
        for lower in lowers {
            for (name, pinned) in upper.pins.iter() {
                let Some(pin) = lower.pin(name.symbol()) else {
                    return Err(UnifyFailure::Mismatch);
                };
                let parameter = (upper.signature, *name);
                self.pin_from(types, scratch, parameter, pin, pinned, Variance::Contra)?;
            }
        }
        Ok(())
    }

    /// `pin`, the declared pin of `parameter` (a signature and its head parameter), admitted at
    /// `variance` against `solved`, the carried side's: where the parameter occurs only
    /// covariantly in the signature's members, a module fitting at `solved` fits at every pin
    /// above it, so `pin` is admitted as a covariant child; only contravariantly, as a
    /// contravariant one; at both or where the fit compares it exactly, at exactly `solved`.
    ///
    /// A module fits its signature only at a pin within the parameter's bound
    /// ([`within_head_bound`]), or at the pin its own type holds. So a covariant `pin` over a free
    /// variable is checked once the variables are solved ([`Collector::pin_outside`]), and a
    /// contravariant one, which the carried `solved` must admit as a module's type, is admitted at
    /// exactly `solved` where that lies outside the bound.
    fn pin_from(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'_>,
        parameter: (Linked<'run>, BinderSymbol),
        pin: Linked<'run>,
        solved: Linked<'run>,
        variance: Variance,
    ) -> Admission<'run> {
        let (signature, BinderSymbol::Type(name)) = parameter else {
            unreachable!("an application pins type parameters")
        };
        let (occurs, bound) = parameter_occurs(types, scratch, signature, name);
        let offered = self.collector.heads.unwrap_or(&[]);
        if variance == Variance::Contra
            && occurs != Occurs::Both
            && !within_head_bound(types, scratch, solved, bound, offered)
        {
            // A binding may put a rigid `solved` within the bound, and admit `pin` otherwise.
            if solved.contains_rigid() {
                self.collector.reasons |= Reasons::FAILED_FIT;
            }
            return self.invariant(types, scratch, pin, solved);
        }
        match occurs {
            Occurs::Only(Variance::Co) => lockstep(types, scratch, pin, solved, variance, self),
            Occurs::Only(Variance::Contra) => {
                lockstep(types, scratch, pin, solved, variance.flipped(), self)
            }
            Occurs::Both => self.invariant(types, scratch, pin, solved),
        }?;
        if variance == Variance::Co && bound != Handle::ANY && pin.contains_quantified() {
            self.collector.check_pin(pin, bound, solved);
        }
        Ok(())
    }

    /// `pin` at exactly `solved`: an invariant position, admitted from both sides, so a bare
    /// variable takes `solved` as a lower and an upper contribution.
    fn invariant(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'_>,
        pin: Linked<'run>,
        solved: Linked<'run>,
    ) -> Admission<'run> {
        lockstep(types, scratch, pin, solved, Variance::Co, self)?;
        lockstep(types, scratch, pin, solved, Variance::Contra, self)
    }
}

/// Some of an application's pins, by parameter.
type Pins<'s, 'run> = BumpVec<'s, (BinderSymbol, Linked<'run>)>;

/// An application's pins split into those over a free variable and the rest.
fn split_pins<'s, 'run>(
    scratch: BumpAllocator<'s>,
    pins: &[(BinderSymbol, Linked<'run>)],
) -> (Pins<'s, 'run>, Pins<'s, 'run>) {
    let (mut open, mut fixed) = (BumpVec::new_in(scratch), BumpVec::new_in(scratch));
    for pin in pins {
        match pin.1.contains_quantified() {
            true => open.push(*pin),
            false => fixed.push(*pin),
        }
    }
    (open, fixed)
}

/// `carried`, a lexical variable or a projection of one, as the composite `declared`'s head names,
/// each child the projection at that child's step: `LIST OF (ELEMENT OF Ll)` for a declared list,
/// `MAP (KEY OF Dd) -> (VALUE OF Dd)` for a dict, and for a record each of the declared record's
/// fields at `(FIELD f OF Rr)`, in its order. `None` where `carried` is no such variable,
/// `declared` is no list, dict or record, or a binding of `carried` may lack a piece.
fn unfold<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    declared: Linked<'run>,
    carried: Linked<'run>,
) -> Option<Linked<'run>> {
    if !matches!(
        carried.view(),
        TypeNode::Lexical { .. } | TypeNode::Derived { .. } | TypeNode::Projection { .. }
    ) {
        return None;
    }
    let piece = |step| types.projection_node(scratch, carried, step);
    Some(match declared.view() {
        TypeNode::List { .. } => types.list(piece(Step::Element)?),
        TypeNode::Dict { .. } => types.dict(piece(Step::Key)?, piece(Step::Value)?),
        TypeNode::Record { fields } => {
            let mut pieces = BumpVec::with_capacity_in(fields.len(), scratch);
            for name in fields.keys() {
                pieces.push((name, piece(Step::Field(name))?));
            }
            types.record(scratch, &pieces)
        }
        _ => return None,
    })
}

impl<'run, T> Lockstep<'run> for Admits<'_, '_, 'run, T> {
    type Out = Admission<'run>;

    fn enter(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'_>,
        declared: Linked<'run>,
        carried: Linked<'run>,
        v: Variance,
    ) -> Option<Admission<'run>> {
        if !declared.contains_quantified() {
            let admits = match v {
                Variance::Co => fits(types, scratch, carried, declared),
                Variance::Contra => fits(types, scratch, declared, carried),
            };
            // A verdict that holds over a variable holds at every binding; one that fails may not.
            if !admits && (carried.contains_rigid() || declared.contains_rigid()) {
                self.collector.reasons |= Reasons::FAILED_FIT;
            }
            return Some(admits.then_some(()).ok_or(UnifyFailure::Mismatch));
        }
        match declared.view() {
            TypeNode::Quantified { index, bound } => {
                // A pinned variable takes only what lies on the pin's side: below it at a covariant
                // position, above it at a contravariant one.
                if let Some(to) = self.collector.pinned(index)
                    && !match v {
                        Variance::Co => fits(types, scratch, carried, to),
                        Variance::Contra => fits(types, scratch, to, carried),
                    }
                {
                    if carried.contains_rigid() || to.contains_rigid() {
                        self.collector.reasons |= Reasons::FAILED_FIT;
                    }
                    return Some(Err(UnifyFailure::Mismatch));
                }
                self.collector.contribute(types, index, bound, carried, v);
                Some(Ok(()))
            }
            // Whatever a variable solves to, the type over it lies under `Any` and above `Never`:
            // the order's own extremes, which no structural pairing reaches. Each free variable
            // takes what a part-by-part pairing would give it: an extreme is `Never` in every
            // covariant part and `Any` in every contravariant one, so it binds as a bare one does.
            _ if carried
                == match v {
                    Variance::Co => Handle::NEVER,
                    Variance::Contra => Handle::ANY,
                } =>
            {
                visit_in(scratch, declared, v, &mut |at, node, context| {
                    if !at.contains_quantified() || node.binds_quantifiers() {
                        return Visit::Skip;
                    }
                    if let TypeNode::Quantified { index, bound } = *node {
                        let extreme = match context.variance() {
                            Variance::Co => types.never(),
                            Variance::Contra => types.any(),
                        };
                        self.collector
                            .contribute(types, index, bound, extreme, context.variance());
                    }
                    Visit::Descend
                });
                Some(Ok(()))
            }
            // A declared signature type holding a variable in a pin, against a carried one: the
            // pair is a leaf to the walk, so the pins are solved here ([solving]).
            //
            // [solving]: ../../src/types/solving.md#the-unifier-collects
            TypeNode::SignatureApply { .. } | TypeNode::SignatureMeet { .. }
                if is_signature_type(carried) =>
            {
                Some(self.signature(types, scratch, declared, carried, v))
            }
            _ => None,
        }
    }

    fn leaf(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'_>,
        declared: Linked<'run>,
        carried: Linked<'run>,
        v: Variance,
    ) -> Admission<'run> {
        // A carried lexical variable or projection, against a declared list, dict or record, fills
        // each child with its projection there wherever every binding has that piece: each
        // binding's solve pairs the child with that projection's reduction, so no end is read.
        if v == Variance::Co
            && let Some(unfolded) = unfold(types, scratch, declared, carried)
        {
            return lockstep(types, scratch, declared, unfolded, v, self);
        }
        // A carried rigid variable fills, at a covariant position, what its bound fills, and at a
        // contravariant one what its lower end fills: below one lie itself and what lies under its
        // lower end.
        let Some(ends) = carried.view().rigid_interval_in(types) else {
            return Err(UnifyFailure::Mismatch);
        };
        self.collector.reasons |= Reasons::THROUGH_END;
        match v {
            Variance::Co => lockstep(types, scratch, declared, ends.upper, v, self),
            Variance::Contra if ends.lower != Handle::NEVER => {
                lockstep(types, scratch, declared, ends.lower, v, self)
            }
            Variance::Contra => Err(UnifyFailure::Mismatch),
        }
    }

    fn set_wise(
        &mut self,
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'_>,
        declared: &[Linked<'run>],
        carried: &[Linked<'run>],
        v: Variance,
        recurse: Recurse<'_, 'run, Self>,
    ) -> Admission<'run> {
        // A non-union side arrives as a one-element slice, so this covers a union on either side
        // and on both. A rejected choice rolls back, so it leaves no contribution behind; the
        // contributions of every member admitted accumulate in the one collector.
        if v == Variance::Contra {
            return self.under_carried(types, scratch, declared, carried, recurse);
        }
        // Covariant, the carried side lies under the declared one: every carried member must be
        // admitted by some declared member.
        for one in carried {
            // Where a carried variable is admitted turns on its binding: `Never` reaches every
            // member's variables, a union splits across members, and a member under a sibling is
            // absorbed by it. So does where a sibling of a member holding one is admitted.
            if declared.len() > 1
                && one.contains_rigid()
                && (carried.len() > 1 || one.view().rigid_bound().is_some())
            {
                self.collector.reasons |= Reasons::CHOSE_MEMBER;
            }
            if self.admit_one(types, scratch, declared, one, v, recurse) {
                continue;
            }
            // A carried variable whose bound spans several declared members is admitted through
            // the bound's members, each by some declared member.
            let bound = one.view().rigid_bound();
            if bound.is_some() {
                self.collector.reasons |= Reasons::THROUGH_END;
            }
            let Some(bound) = bound.filter(|_| v == Variance::Co) else {
                return Err(UnifyFailure::Mismatch);
            };
            let TypeNode::Union { members } = bound.view() else {
                return Err(UnifyFailure::Mismatch);
            };
            let mark = self.collector.mark();
            for member in members.iter() {
                if !self.admit_one(types, scratch, declared, member, v, recurse) {
                    self.collector.rollback(mark);
                    return Err(UnifyFailure::Mismatch);
                }
            }
        }
        Ok(())
    }

    fn structural<H: Habitat<'run>>(
        &mut self,
        _types: &TypeChain<'run, H>,
        _scratch: BumpAllocator<'_>,
        paired: &[Admission<'run>],
        arm: Arm<'_, 'run, H>,
    ) -> Admission<'run> {
        if let Some(failure) = paired.iter().find(|out| out.is_err()) {
            return *failure;
        }
        // The width verdict reads `a ≤ b`; a covariant position asks whether the *carried* side
        // lies under the declared one, so its leftovers go in the other order.
        let permitted = match arm.variance {
            Variance::Co => arm.width.permits(arm.only_b, arm.only_a),
            Variance::Contra => arm.width.permits(arm.only_a, arm.only_b),
        };
        permitted.then_some(()).ok_or(UnifyFailure::Mismatch)
    }

    fn short_circuits(&self, out: &Admission<'run>) -> bool {
        out.is_err()
    }
}
