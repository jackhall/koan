//! The **judgement doors**: every judgement the walk and the elaborator make over a type that may
//! hold a run-bound name goes through one of these, which marks
//! ([stored questions](../build/README.md#stored-questions)).
//!
//! A door hands back what the lattice answers and marks the run-bound names of what it judged
//! **open** ([`Marks::open`]) unless its answer holds at every binding within their ends: a verdict
//! of *always* or *never* (the rigid rule), a *fits* that holds, a type that is closed. What a unit
//! only names stays named; what it judged open it poses whole, as a question a binding answers. A
//! door whose inputs are closed never marks. Marking is by default: a rule that skips a door is a
//! test failure (`the_walk_judges_through_its_doors`), never a judgement left unasked.
//!
//! A **discrete** door — one handing back a verdict, a bool, a stamp or a kind — answers rigidly
//! by [`rigid_answer`], the one rule per question kind the binding graph answers by too, so the
//! load and an instance cannot drift.
//!
//! Every discrete door **poses** its question whole before it marks ([`Marks::asked`]), beside its
//! rigid answer where it has one, wherever a type the question judges holds a variable: a walk
//! lays each in its unit's record, in order, the asks a stored site question decides from
//! ([`SiteQuestion`](crate::scope::SiteQuestion)).
//!
//! A type that depends on a question's answer goes through [`decided`], and a rule with no question
//! through [`ruled`]: each hands back the same type at load and under every binding — a type
//! written over names, or a derived name typed on the question's answers or by the rule — and
//! ([derived names](crate::scope::DerivedTerm)).
//!
//! Whether an interval is one type is asked three ways, kept together here, each for its own
//! purpose and owing its caller something: [`spelled_point`], [`closed_point`] and
//! [`judged_point`]. No code outside them and the lattice compares an interval's two ends.
//!
//! Substitution and the constructors commute with a binding, so they are not doors; nor is any
//! judgement whose operands are [`KType`] alone, which holds no variable by its type.

use crate::memory::collect;
use crate::memory::{BumpAllocator, BumpBackedMap, BumpVec, bump_table};
pub use crate::scope::free_variables;
use crate::scope::{
    Answer, Decider, DerivedId, DerivedTerm, Holds, NeverSatisfied, Nominals, OpenKind, Question,
    Rebounds, Restamp, Rule, Shaped, Showing, Signed, Unwalked, bare_variable, constructed_upper,
    handed, is_module, is_variable, kind_varies, lone_arm, rigid_verdict,
};
pub use crate::scope::{rigid_answer, rigid_within, variable_outside};
use crate::symbols::{BinderSymbol, Symbol, TypeSymbol, ValueSymbol};
use crate::type_lattice::{
    Collector, Condition, DeclaredType, Interval, Judged, KType, MeetOver, Parametric, PathClass,
    PieceStep, Report, Scheme, Side, Solution, SolveRecord, Step, TypeNode, Variable, Variance,
    Verdict, admits_with, instance_under, read_through,
};
use crate::values::Chain;

/// `test`-only: which load-time consumer stored a solve whole ([`tally`]).
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub enum Consumer {
    /// A call's result, through [`judged_intervals`].
    CallResult,
    /// An instance argument's solve, through [`stored_solve`].
    InstanceArgument,
    /// A quantified function's instance ([`instance`]).
    Instance,
    /// A family's construction ([`construction`]).
    Construction,
}

/// `test`-only: the columns of [`STORED_WHOLE`]: the total, each reason, then whether the report
/// has conditions, meets, downstream variables, and rebounds.
#[cfg(test)]
pub const WHY: usize = 10;

#[cfg(test)]
thread_local! {
    /// `test`-only: per [`Consumer`], the solves stored whole, by why.
    pub static STORED_WHOLE: std::cell::Cell<[[usize; WHY]; 4]> =
        const { std::cell::Cell::new([[0; WHY]; 4]) };
}

/// `test`-only: count one solve `consumer` stores whole, under each reason `report` gives.
#[cfg(test)]
pub fn tally(consumer: Consumer, report: Option<&Report<'_>>, rebounds: bool) {
    use crate::type_lattice::Reasons;
    let reasons = report.map_or(Reasons::default(), |report| report.reasons);
    let mut row = [0usize; WHY];
    row[0] = 1;
    for (column, reason) in [
        Reasons::THROUGH_END,
        Reasons::CHOSE_MEMBER,
        Reasons::FAILED_FIT,
        Reasons::UNADMITTED,
        Reasons::UNJUDGED,
    ]
    .into_iter()
    .enumerate()
    {
        row[1 + column] = usize::from(reasons.contains(reason));
    }
    row[6] = usize::from(report.is_some_and(|report| !report.conditions.is_empty()));
    row[7] = usize::from(report.is_some_and(|report| !report.meets.is_empty()));
    row[8] = usize::from(report.is_some_and(|report| report.downstream != 0));
    row[9] = usize::from(rebounds);
    STORED_WHOLE.with(|table| {
        let mut rows = table.get();
        for (cell, add) in rows[consumer as usize].iter_mut().zip(row) {
            *cell += add;
        }
        table.set(rows);
    });
}

/// Where a door marks: the walk's gathering, which maps each run-bound name a marked type holds
/// to its unknown and notes it open.
pub trait Marks {
    /// Mark open each run-bound name `judged` or `slot` holds: `kind` left undecided over them.
    fn open(
        &self,
        kind: OpenKind,
        slot: Option<DeclaredType<Parametric>>,
        judged: DeclaredType<Parametric>,
    );

    /// Note `question` whole as a door judged it, beside `rigid`, its answer at every binding where
    /// the door has one: a walk lays each in its unit's record, in order. A door notes only a
    /// question over a type that holds a variable; one over closed types is no question.
    fn asked(&self, question: Question<'_>, rigid: Option<Answer>) {
        let _ = (question, rigid);
    }

    /// The term the derived name `id` names, where the walk's store holds it: `None` outside a
    /// walk.
    fn term(&self, id: DerivedId) -> Option<DerivedTerm<'_>> {
        let _ = id;
        None
    }

    /// `question` with the carried name of each union parameter it reads written as its own lower
    /// end, what the declared union alone types a read of it at. The load judges that, so it
    /// refuses a body as the declared union does, and a call sharpens only what that leaves
    /// undecided. `None` where it reads none, and outside a walk.
    fn at_declared<'x>(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'x>,
        question: &Question<'_>,
    ) -> Option<Question<'x>> {
        let _ = (types, scratch, question);
        None
    }

    /// Whether the lexical variable at `level` is a type binder the text declares and the load
    /// left unknown, which no bound describes: `false` outside a walk, which reads no shapes.
    fn declares_type(&self, level: usize) -> bool {
        let _ = level;
        false
    }
}

/// Where a door names what it hands back over names: marks that also name each
/// [derived name](crate::scope::DerivedName) by its content. A walk's naming is total, its error
/// [`Infallible`](std::convert::Infallible), so a door in a walk hands back a type over every name
/// a binding writes in; outside a walk no binding is written in, and the error is the
/// [`Unwalked`] witness that leaves the type unknown.
pub trait Derives: Marks {
    /// Why a term goes unnamed: never, in a walk.
    type Unwalked;

    /// The derived name for `term`, laid where the walk's store keeps the names it meets.
    fn derive(&self, term: DerivedTerm<'_>) -> Result<Parametric, Self::Unwalked>;
}

/// The marks of a judgement outside a walk: none is kept, and no term is named.
pub struct NoMarks;

impl Marks for NoMarks {
    fn open(&self, _: OpenKind, _: Option<DeclaredType<Parametric>>, _: DeclaredType<Parametric>) {}
}

impl Derives for NoMarks {
    type Unwalked = Unwalked;

    fn derive(&self, _: DerivedTerm<'_>) -> Result<Parametric, Unwalked> {
        Err(Unwalked::outside_a_walk())
    }
}

/// Whether `ty` may hold a variable: a scheme is read by the marks, which find what it holds free.
fn holds_variable(types: &Chain<'_, '_, '_, '_>, ty: DeclaredType<Parametric>) -> bool {
    match ty {
        DeclaredType::Type(ty) => types.concrete(ty).is_none(),
        DeclaredType::Scheme(_) => true,
    }
}

/// [`rigid_answer`] of `question`, each derived name's term read off the marks: the one rule per
/// question kind every door and the binding graph answer rigidly by.
pub fn rigid<M: Marks + ?Sized>(
    marks: &M,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    question: &Question<'_>,
) -> Option<Answer> {
    let declared = at_declared(marks, types, scratch, question);
    let judged = declared.as_ref().unwrap_or(question);
    rigid_answer(types, scratch, &|id| marks.term(id), judged)
}

/// `question` as the declared union types each union parameter it reads
/// ([`Marks::at_declared`]): what a door judges.
fn at_declared<'x, M: Marks + ?Sized>(
    marks: &M,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    question: &Question<'_>,
) -> Option<Question<'x>> {
    marks.at_declared(types, scratch, question)
}

/// What a value parameter declared at `declared` holds, where its call gives its type: a type
/// variable's solution or a member of a union. Bookkeeping on the declared type's head, so it
/// never marks.
pub fn given_by_a_call(types: &Chain<'_, '_, '_, '_>, declared: Parametric) -> Option<Holds> {
    match types.node(declared) {
        TypeNode::Lexical { .. } | TypeNode::Quantified { .. } => Some(Holds::Solved),
        TypeNode::Union { .. } => Some(Holds::Member),
        _ => None,
    }
}

/// Ask `question` at a door: its [`rigid`] answer, noted beside it ([`posed`]); then that.
fn ask(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    question: Question<'_>,
) -> Option<Answer> {
    let rigid = rigid(marks, types, scratch, &question);
    posed(marks, types, question, rigid)
}

/// `question`, its rigid answer `rigid`, noted whole where a type it judges holds a variable
/// ([`Marks::asked`]); then `rigid`.
fn posed(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    question: Question<'_>,
    rigid: Option<Answer>,
) -> Option<Answer> {
    let mut open = false;
    question.each_type(&mut |ty| open = open || holds_variable(types, ty));
    if open {
        marks.asked(question, rigid);
    }
    rigid
}

/// Mark `kind` over `judged` against `slot`, where either may hold a variable.
fn mark(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    kind: OpenKind,
    slot: Option<DeclaredType<Parametric>>,
    judged: DeclaredType<Parametric>,
) {
    if holds_variable(types, judged) || slot.is_some_and(|slot| holds_variable(types, slot)) {
        marks.open(kind, slot, judged);
    }
}

/// Mark `kind` over `judged`'s type and each bound its group writes over names.
fn mark_shaped(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    kind: OpenKind,
    slot: Option<DeclaredType<Parametric>>,
    judged: Shaped<'_>,
) {
    mark(marks, types, kind, slot, judged.ty);
    mark_bounds(marks, types, kind, judged);
}

/// Mark `kind` over each bound `judged`'s group writes over names.
fn mark_bounds(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    kind: OpenKind,
    judged: Shaped<'_>,
) {
    for (_, bound) in judged.rebounds.0 {
        mark(marks, types, kind, None, (*bound).into());
    }
}

/// Mark `kind` over both ends of `judged`.
fn mark_interval(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    kind: OpenKind,
    slot: Option<DeclaredType<Parametric>>,
    judged: Interval,
) {
    mark(marks, types, kind, slot, DeclaredType::Type(judged.upper));
    // Not spelled as one, both ends are asked.
    if spelled_point(judged).is_none() {
        mark(marks, types, kind, slot, DeclaredType::Type(judged.lower));
    }
}

/// [`judge_signed`](crate::scope::judge_signed) of the verdict question `asked`
/// ([`Question::verdict`]): the verdict named where it is *always* or *never*, which holds at
/// every binding within the arguments' ends; else each argument, and the shape, marked
/// [`Verdict`](OpenKind::Verdict). The intervals are [`judged_intervals`]'s, the same at load and
/// under every binding. A *never* hands back none.
pub fn verdict<'x, 'tier: 'x, U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'tier, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    asked: Question<'_>,
) -> Judged<'x> {
    let (shape, read) = verdict_read(types, scratch, &asked);
    let judged = judged(marks, types, scratch, shape, read);
    judged_verdict(marks, types, scratch, asked, judged)
}

/// The shape a verdict question `asked` judges, beside its arguments as it reads them
/// ([`solve_read`](crate::scope::solve_read)).
pub fn verdict_read<'q, 'x>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    asked: &Question<'q>,
) -> (Shaped<'q>, &'x [Interval]) {
    let Question::Verdict {
        shape,
        arguments,
        solved,
    } = *asked
    else {
        unreachable!("a verdict door asks a verdict question");
    };
    let read = crate::scope::solve_read(types, scratch, arguments, solved);
    (shape, read)
}

/// [`judge_signed`](crate::scope::judge_signed) alone: nothing marked. *Always* and *never* hold at every
/// binding within the arguments' ends; a caller reading it judges through [`judged_verdict`]
/// too.
pub fn judged<'x, 'tier: 'x>(
    marks: &dyn Marks,
    types: &Chain<'tier, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    shape: Shaped<'_>,
    arguments: &[Interval],
) -> Judged<'x> {
    let question = Question::Verdict {
        shape,
        arguments,
        solved: 0,
    };
    let Question::Verdict {
        shape, arguments, ..
    } = at_declared(marks, types, scratch, &question).unwrap_or(question)
    else {
        unreachable!("a substitution keeps a question's kind");
    };
    crate::scope::judge_signed(types, scratch, shape, arguments)
}

/// [`verdict`] past its lattice judgement `judged` of the verdict question `question`: for a
/// caller that reads the lattice's own judgement too, which every binding gives alike. Over bounds
/// a binding writes into the shape, the judgement is at their upper ends, so only its *never*
/// holds at every binding.
pub fn judged_verdict<'x, U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    question: Question<'_>,
    judged: Judged<'x>,
) -> Judged<'x> {
    let mut verdict = judged.verdict;
    let (shape, arguments) = verdict_read(types, scratch, &question);
    let declared = at_declared(marks, types, scratch, &question).unwrap_or(question);
    let rigid = rigid_verdict(types, &declared, verdict);
    if rigid.is_none() {
        verdict = Verdict::Maybe;
    }
    let answered = posed(marks, types, question, rigid);
    if verdict == Verdict::Maybe {
        match answered {
            Some(Answer::Verdict(rigid)) => verdict = rigid,
            _ => {
                mark_shaped(marks, types, OpenKind::Verdict, None, shape);
                for argument in arguments {
                    mark_interval(marks, types, OpenKind::Verdict, Some(shape.ty), *argument);
                }
            }
        }
    }
    let solved = match verdict {
        Verdict::Never => None,
        _ => judged_intervals(marks, types, scratch, (shape.ty, arguments), judged).map(
            |intervals| {
                let types = scratch.alloc_slice_fill_iter(intervals.iter().map(|each| each.upper));
                Solution { types, intervals }
            },
        ),
    };
    let solve = SolveRecord {
        solved,
        ..judged.solve
    };
    Judged { verdict, solve }
}

/// The intervals `judged`, the lattice's judgement of `shape` over `arguments`, solves the group
/// to, the same at load and under every binding: the solve's own where its record is
/// reproducible, so a binding written in gives the run's; where its report gives no reason, each
/// conditional interval, its meets named, decided on whether every condition holds
/// (`conditional.intervals`); else each end the output of [`Rule::Judged`] over the shape and the
/// arguments, which a binding judges again, whether or not the load's judgement solved. `None`
/// where none solves.
pub fn judged_intervals<'x, U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    (shape, arguments): (DeclaredType<Parametric>, &[Interval]),
    judged: Judged<'x>,
) -> Option<&'x [Interval]> {
    let bounds = match shape {
        DeclaredType::Scheme(scheme) => scheme.group(types).bounds,
        DeclaredType::Type(_) => &[],
    };
    let report = match judged.solve.report {
        Some(report) if !bounds.is_empty() => report,
        _ => return judged.solve.intervals(),
    };
    let judged_again = || {
        #[cfg(test)]
        tally(Consumer::CallResult, Some(report), false);
        stored_judged(marks, types, scratch, (shape, arguments), bounds)
    };
    let Some(conditional) = report.conditional.filter(|_| report.reasons.is_empty()) else {
        return judged_again();
    };
    let mut named = BumpVec::with_capacity_in(report.meets.len(), scratch);
    for meet in report.meets {
        // Outside a walk no meet over names is named: the load judges again.
        let Ok(met) = named_meet(marks, types, scratch, meet) else {
            return judged_again();
        };
        named.push(met);
    }
    let posed = conditions_posed(marks, types, scratch, report.conditions)?;
    // A variable a later class solves from one answered otherwise is judged again at a binding.
    let again = match report.downstream {
        0 => None,
        _ => Some(judged_again()?),
    };
    let mut intervals = BumpVec::with_capacity_in(bounds.len(), scratch);
    for (variable, bound) in bounds.iter().enumerate() {
        if let Some(again) = again.filter(|_| report.downstream >> variable & 1 != 0) {
            intervals.push(again[variable]);
            continue;
        }
        let mut interval = conditional.intervals[variable];
        let mut meets = report.meets.iter().zip(&named);
        if let Some((meet, met)) = meets.find(|(meet, _)| usize::from(meet.variable) == variable) {
            interval.lower = if meet.lower { *met } else { interval.lower };
            interval.upper = if meet.upper { *met } else { interval.upper };
        }
        intervals.push(Interval {
            lower: when_held(
                marks,
                types,
                scratch,
                posed,
                (KType::NEVER.into(), interval.lower),
            ),
            upper: when_held(
                marks,
                types,
                scratch,
                posed,
                ((*bound).into(), interval.upper),
            ),
        });
    }
    Some(intervals.leak())
}

/// Each end of the intervals a binding's judgement of `shape` over `arguments` solves a group
/// bounded by `bounds` to: the outputs of [`Rule::Judged`], which a binding judges again. `None`
/// where none solves.
fn stored_judged<'x, U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    (shape, arguments): (DeclaredType<Parametric>, &[Interval]),
    bounds: &[KType],
) -> Option<&'x [Interval]> {
    let mut operands = BumpVec::with_capacity_in(1 + 2 * arguments.len(), scratch);
    operands.push(shape);
    for argument in arguments {
        operands.push(DeclaredType::Type(argument.lower));
        operands.push(DeclaredType::Type(argument.upper));
    }
    let operands = collect(scratch, operands.iter().copied());
    let rule = Rule::Judged {
        variables: bounds.len() as u8,
    };
    let mut undecided = BumpVec::with_capacity_in(2 * bounds.len(), scratch);
    for bound in bounds {
        undecided.extend([KType::NEVER.into(), Parametric::from(*bound)]);
    }
    let ends = ruled(marks, types, scratch, (rule, operands), &undecided)?;
    let mut intervals = BumpVec::with_capacity_in(bounds.len(), scratch);
    intervals.extend(ends.chunks_exact(2).map(|pair| Interval {
        lower: pair[0],
        upper: pair[1],
    }));
    Some(intervals.leak())
}

/// Where `ty` is a variable no binding gives a type — a `FOR ALL` variable or a head parameter —
/// the concrete type above every instance of it, which is the same at every binding, so it never
/// marks; `None` for any other type, whose own node a rule reads, and for a run-bound name, whose
/// member a rule's question or a path reads.
pub fn variable_above(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> Option<KType> {
    (is_variable(&types.node(ty)) && names_held(types, scratch, ty) == Names::Unbound)
        .then(|| crate::type_lattice::bound_above(types, scratch, ty))
}

/// The kind of the concrete type above every instance of `ty`: its head's, which no binding
/// changes, save where `ty` is a variable or a union holding one, whose binding decides it: marked
/// [`Kind`](OpenKind::Kind).
pub fn kind_above(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> crate::type_lattice::KKind {
    match kind_decided(marks, types, scratch, ty) {
        Some(kind) => kind,
        None => kind_bound(types, scratch, ty),
    }
}

/// Whether some binding may make `lower`, a value's lower end, an erasing type, so that the value
/// is opaque ([`held_opaque`](crate::values::held_opaque)): the concrete type above every instance
/// of it is one. An erasing type lies at the top, so no binding under a bound that is none makes
/// one. It reads bounds alone, so it never marks.
pub fn may_erase(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    lower: Parametric,
) -> bool {
    let above = crate::type_lattice::bound_above(types, scratch, lower);
    crate::values::erasing(types, scratch, above)
}

/// The kind of `ty`'s bound: what [`kind_above`] reads where a binding decides the kind. It reads
/// bounds alone, so it never marks.
pub fn kind_bound(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> crate::type_lattice::KKind {
    crate::type_lattice::bound_above(types, scratch, ty).kind_of(types)
}

/// The kind of the concrete type above every instance of `ty`, where a rule acts on it exactly:
/// its head's, which no binding changes; `None` for a variable or a union holding one, marked
/// [`Kind`](OpenKind::Kind), whose binding decides it.
pub fn kind_decided(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> Option<crate::type_lattice::KKind> {
    if let Some(Answer::Kind(kind)) = ask(marks, types, scratch, Question::Kind { ty }) {
        return Some(kind);
    }
    mark(marks, types, OpenKind::Kind, None, DeclaredType::Type(ty));
    None
}

/// The type of a type value of `ty`: the kind its head fixes, or for a variable the decided name
/// typed on the kind each binding gives it, so a type name's own value is one type at load and
/// under every binding. Outside a walk, `Any` type.
pub fn kind_value<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> Parametric {
    let mut arm = |answer| match answer {
        Answer::Kind(kind) => KType::of_kind(kind).into(),
        _ => unreachable!("a kind question answers a kind"),
    };
    let question = Question::Kind { ty };
    decided_by(
        marks,
        types,
        scratch,
        question,
        &mut arm,
        KType::ANY_TYPE.into(),
    )
}

/// `ty` read through `interval`'s answers where each answer is a point a binding substitutes:
/// substitution commutes, so it marks nothing.
pub fn read_points(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
    side: Side,
    interval: &mut impl FnMut(Variable) -> Option<Interval>,
) -> Parametric {
    read_through(types, scratch, ty, side, interval)
}

/// `ty` as a reader outside the chain its names were typed in reads it: each variable `leaves`
/// holds for — a block's own lexical variable, a derived name over one, a path off a module it
/// binds — read at its own ends by variance, `side` choosing which end a covariant position takes.
/// Those ends hold whatever a binding gives the variable, so it marks nothing
/// ([the load and the run agree](../../design/gradual-typing.md#the-load-and-the-run-agree)).
pub fn read_outside(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
    side: Side,
    leaves: &mut impl FnMut(Variable) -> bool,
) -> Parametric {
    read_through(types, scratch, ty, side, &mut |variable| match variable {
        Variable::Lexical { .. } | Variable::Derived { .. } | Variable::Path { .. }
            if leaves(variable) =>
        {
            let ends = variable.interval();
            Some(Interval {
                lower: ends.lower.into(),
                upper: ends.upper.into(),
            })
        }
        _ => None,
    })
}

/// Where no value of the static type `value` can ever satisfy `wanted`, the refusal over both,
/// worded where it renders ([`NeverSatisfied`]): its upper end, read through its bound, meets
/// `wanted` at `Never`, or else its lower end, read below its variables, lies outside it. `None`
/// where one might.
///
/// A rigid refusal marks nothing: it holds at every binding. A binding `B` of the upper end lies
/// under its bound and one of `wanted` under its own, so their meet is `Never` too; and `B` of the
/// lower end lies above the lower end read below its variables, so it lies outside a type under
/// `wanted`'s bound too. Else named where *fits* holds rigidly at the upper end, or marked
/// [`NeverSatisfies`](OpenKind::NeverSatisfies).
pub fn never_satisfies(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    value: Interval,
    wanted: Parametric,
) -> Option<NeverSatisfied> {
    match never_satisfies_decided(marks, types, scratch, value, wanted) {
        Some(Answer::Never) => Some(NeverSatisfied { value, wanted }),
        _ => None,
    }
}

/// [`never_satisfies`]'s answer where a rule acts on either: [`Answer::Never`] or
/// [`Answer::Satisfiable`] where every binding agrees, else `None`, marked alike.
pub fn never_satisfies_decided(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    value: Interval,
    wanted: Parametric,
) -> Option<Answer> {
    let question = Question::NeverSatisfies { value, wanted };
    let answer = ask(marks, types, scratch, question);
    if answer.is_none() {
        let slot = Some(DeclaredType::Type(wanted));
        mark_interval(marks, types, OpenKind::NeverSatisfies, slot, value);
    }
    answer
}

/// Whether no value of the static type `value` can ever satisfy `wanted`: [`never_satisfies`] for
/// a rule that words no refusal.
pub fn never_satisfied(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    value: Interval,
    wanted: Parametric,
) -> bool {
    never_satisfies(marks, types, scratch, value, wanted).is_some()
}

/// Which of `against`, the closed builtin overloads at a registration's key, the unquantified
/// `registered` overlaps first, by position ([`Answer::Overlaps`]): named where every binding
/// agrees, closed or overlapping none at its bounds; else `None`, marked with
/// [`Question::Overlaps`]'s kind, since a binding may make it overlap.
pub fn overlapping(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    registered: Parametric,
    against: &[KType],
) -> Option<Answer> {
    let question = Question::Overlaps {
        registered,
        against,
    };
    let answer = ask(marks, types, scratch, question);
    if answer.is_none() {
        mark(marks, types, question.kind(), None, registered.into());
    }
    answer
}

/// *Fits*: named where it holds, which it does at every binding within the ends; else marked
/// [`Fits`](OpenKind::Fits) against `b`.
pub fn fits(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    a: impl Into<DeclaredType<Parametric>>,
    b: impl Into<DeclaredType<Parametric>>,
) -> bool {
    fit_decided(marks, types, scratch, a, b) == Some(true)
}

/// *Fits*, where a rule acts on its failure: `Some` where it holds, where neither type holds a
/// variable; else `None`, marked [`Fits`](OpenKind::Fits), since a
/// binding decides it. A rule refuses only on `Some(false)`, which holds at every binding.
pub fn fit_decided(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    a: impl Into<DeclaredType<Parametric>>,
    b: impl Into<DeclaredType<Parametric>>,
) -> Option<bool> {
    let (a, b) = (a.into(), b.into());
    if let Some(Answer::Bool(holds)) = ask(marks, types, scratch, Question::Fits { a: a.into(), b })
    {
        return Some(holds);
    }
    mark(marks, types, OpenKind::Fits, Some(b), a);
    None
}

/// Whether `a` lies under `b` in the order, where a rule acts on either answer: `Some` where both
/// are closed, where `a` is a variable whose declared bound lies under a closed `b` — every
/// binding of it does too; else `None`, marked
/// [`Under`](OpenKind::Under), since the order relates closed types alone and a binding decides.
pub fn under_decided(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    a: Parametric,
    b: Parametric,
) -> Option<bool> {
    if let Some(Answer::Bool(under)) = ask(marks, types, scratch, Question::Under { a, b }) {
        return Some(under);
    }
    mark(marks, types, OpenKind::Under, Some(b.into()), a.into());
    None
}

/// Whether the registered shape `a` strictly outranks `b` at `class`, one bit of a use's ranking
/// table: `Some` where both are closed; else `None`, marked with
/// [`Question::Outranks`]'s kind, since a binding ranks a rigid shape.
pub fn outranks(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    (a, b): (Shaped<'_>, Shaped<'_>),
    class: u16,
) -> Option<bool> {
    let question = Question::Outranks { a, b, class };
    if let Some(Answer::Bool(ranked)) = ask(marks, types, scratch, question) {
        return Some(ranked);
    }
    mark_shaped(marks, types, question.kind(), Some(b.ty), a);
    mark_bounds(marks, types, question.kind(), b);
    None
}

/// Whether `value`'s lower end lies outside `bound`: named where it does; else marked
/// [`LowerEndOutside`](OpenKind::LowerEndOutside).
pub fn lower_end_outside(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    value: Interval,
    bound: impl Into<DeclaredType<Parametric>>,
) -> bool {
    lower_end_outside_decided(marks, types, scratch, value, bound) == Some(true)
}

/// [`lower_end_outside`] where a rule acts on either answer: `None` where a binding decides,
/// marked alike.
pub fn lower_end_outside_decided(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    value: Interval,
    bound: impl Into<DeclaredType<Parametric>>,
) -> Option<bool> {
    let bound = bound.into();
    let question = Question::LowerEndOutside { value, bound };
    if let Some(Answer::Bool(outside)) = ask(marks, types, scratch, question) {
        return Some(outside);
    }
    mark_interval(marks, types, OpenKind::LowerEndOutside, Some(bound), value);
    None
}

/// [`class_step`](crate::type_lattice::class_step): a solve record, whose
/// [`report`](SolveRecord::report) says why a run may not solve it alike. A caller stores
/// one it does not whole ([`stored_solve`]).
pub fn class_step<'l, 'run: 'l>(
    types: &Chain<'run, '_, '_, '_>,
    scratch: BumpAllocator<'l>,
    bounds: &[KType],
    pinned: &[Option<Parametric>],
    slots: &[(Parametric, Parametric)],
    exact: bool,
) -> SolveRecord<'l> {
    crate::type_lattice::class_step(types, scratch, bounds, pinned, slots, exact)
}

/// A solve the load cannot write over the names it reads, stored whole as [`Rule::Solved`]: the
/// callee's `scheme`, its group pinned as `pinned`, solved by one class step over `carried` — each
/// involved slot's position, in slot order, beside the type it contributes — over exact
/// contributions where `exact` says so. Whether it solves is [`Question::Defined`]: `None` where
/// every binding answers no. Else each variable's solution, as [`ruled`] hands it
/// back: closed, or the derived name the stored solve types, so a run solves it under its own
/// binding. Asked where the step is not one a run reproduces. `carried` and the group fit a
/// stored solve's bits, since the load refuses a quantified type too wide for them
/// ([`TooWide`](crate::scope::Elaboration::TooWide)).
pub fn stored_solve<'x, U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    scheme: Scheme,
    pinned: &[Option<Parametric>],
    carried: &[(usize, Parametric)],
    exact: bool,
) -> Option<&'x [Parametric]> {
    let mut operands = BumpVec::with_capacity_in(1 + carried.len() + pinned.len(), scratch);
    operands.push(DeclaredType::Scheme(scheme));
    let mut involved = 0u64;
    for (position, contribution) in carried {
        involved |= 1 << position;
        operands.push(DeclaredType::Type(*contribution));
    }
    let mut pins = 0u64;
    for (variable, pin) in pinned.iter().enumerate() {
        if let Some(pin) = pin {
            pins |= 1 << variable;
            operands.push(DeclaredType::Type(*pin));
        }
    }
    let rule = Rule::Solved {
        involved,
        pinned: pins,
        exact,
        variables: pinned.len() as u8,
    };
    let operands = collect(scratch, operands.iter().copied());
    let question = Question::Defined { rule, operands };
    match ask(marks, types, scratch, question) {
        Some(Answer::Bool(false)) => return None,
        Some(_) => {}
        None => {
            for operand in &operands[1..] {
                mark(marks, types, question.kind(), None, *operand);
            }
        }
    }
    let bounds = scheme.group(types).bounds;
    let mut undecided = BumpVec::with_capacity_in(bounds.len(), scratch);
    undecided.extend(bounds.iter().map(|bound| Parametric::from(*bound)));
    ruled(marks, types, scratch, (rule, operands), &undecided)
}

/// What `(head payload)` builds over a static payload type: a newtype's head where its payload
/// fits its representation, which the closed rule's own satisfaction is, or on the condition that
/// it fits, which a binding decides; and a family's solve, [`admits_with`] and the collector's
/// solve, applied. A family's parameters are unbounded and covariant, so its solve poses no
/// condition; where a run may solve it otherwise, the operands of [`Rule::Constructed`] instead,
/// whose closed rule the end's type is. It judges nothing, so it never marks.
fn built<'x, 'tier: 'x>(
    types: &Chain<'tier, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    (head, payload): (KType, Parametric),
) -> Result<Built<'x>, crate::values::ConstructionRefused<Parametric>> {
    use crate::type_lattice::NodeSchema;
    use crate::values::ConstructionRefused;
    match types.member_schema(head) {
        Some(NodeSchema::NewType(representation)) => {
            let misfit = ConstructionRefused::Misfit {
                identity: head,
                representation,
                payload,
            };
            let (a, b) = (DeclaredType::Type(payload), representation.into());
            if crate::type_lattice::fits(types, scratch, a, b) {
                return Ok(Built::Typed(head.into()));
            }
            match holds_variable(types, a) || holds_variable(types, b) {
                true => Ok(Built::Conditioned {
                    conditions: scratch.alloc_slice_copy(&[Condition {
                        a: payload,
                        b: representation.into(),
                    }]),
                    built: head.into(),
                }),
                false => Err(misfit),
            }
        }
        Some(NodeSchema::TypeConstructor {
            representation: Some(representation),
            param_names,
        }) => {
            let mut collector = Collector::<Parametric>::least(types, scratch, param_names.len());
            let refused = ConstructionRefused::Unsolved {
                family: head,
                payload,
            };
            admits_with(
                types,
                scratch,
                representation,
                payload,
                Variance::Co,
                &mut collector,
            )
            .map_err(|_| refused)?;
            let reported = collector.solve_reporting(types, true);
            let applied = |solved: &[Parametric]| {
                let mut arguments = BumpVec::with_capacity_in(param_names.len(), scratch);
                arguments.extend(
                    (param_names.iter().zip(solved.iter()))
                        .map(|(name, solved)| (crate::symbols::BinderSymbol::Type(*name), *solved)),
                );
                types.constructor_apply(scratch, head, &arguments)
            };
            let Some(report) = reported.report else {
                let solved = reported.solution.map_err(|_| refused)?;
                return Ok(Built::Typed(applied(&solved)));
            };
            let operands = [DeclaredType::Type(head.into()), DeclaredType::Type(payload)];
            Ok(Built::Unreproduced(
                collect(scratch, operands.iter().copied()),
                report,
            ))
        }
        _ => Err(ConstructionRefused::NotConstructible(head)),
    }
}

/// [`built`]'s answer: the type built; the operands of a construction a run may solve otherwise;
/// or the type built where every one of the conditions a binding decides holds.
enum Built<'x> {
    Typed(Parametric),
    Unreproduced(&'x [DeclaredType<Parametric>], Report<'x>),
    Conditioned {
        conditions: &'x [Condition],
        built: Parametric,
    },
}

/// The lower end of `(head payload)` over a static payload type ([`built`]). Where a run may solve
/// the family otherwise, the type on whether it solves ([`Question::Defined`] over
/// [`Rule::Constructed`]): the rule's output where it does, `Never` where it does not; where a
/// binding decides the conditions it rests on, the type built on whether every one holds. So it is
/// the same at load and under every binding.
pub fn construction<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    (head, payload): (KType, Parametric),
) -> Result<Parametric, crate::values::ConstructionRefused<Parametric>> {
    let refused = crate::values::ConstructionRefused::Unsolved {
        family: head,
        payload,
    };
    let never = Parametric::from(KType::NEVER);
    let operands = match built(types, scratch, (head, payload))? {
        Built::Typed(built) => return Ok(built),
        #[cfg_attr(not(test), expect(unused_variables))]
        Built::Unreproduced(operands, report) => {
            #[cfg(test)]
            tally(Consumer::Construction, Some(&report), false);
            operands
        }
        Built::Conditioned { conditions, built } => {
            // A condition that fails at every binding builds nothing a run reaches.
            return Ok(match conditions_posed(marks, types, scratch, conditions) {
                Some(posed) => when_held(marks, types, scratch, posed, (never, built)),
                None => never,
            });
        }
    };
    let rule = Rule::Constructed;
    let constructed = ruled(marks, types, scratch, (rule, operands), &[head.into()]);
    let constructed = constructed.ok_or(refused)?[0];
    let question = Question::Defined { rule, operands };
    Ok(decided(
        marks,
        types,
        scratch,
        (question, &[never, constructed]),
        never,
    ))
}

/// The upper end of `(head payload)` over a static payload type: what it builds
/// ([`constructed_upper`]). Where a run may solve the family otherwise, [`Rule::Construction`]'s
/// upper output, the closed rule over both outcomes, so it is the same at load and under every
/// binding.
pub fn construction_upper<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    (head, payload): (KType, Parametric),
) -> Parametric {
    let built = match built(types, scratch, (head, payload)) {
        Ok(Built::Typed(built)) => Ok(built),
        // A misfit faults, so the upper end is the type built whether or not the payload fits.
        Ok(Built::Conditioned { built, .. }) => Ok(built),
        Err(refused) => Err(refused),
        Ok(Built::Unreproduced(..)) => {
            let operands = [DeclaredType::Type(head.into()), DeclaredType::Type(payload)];
            let rule = Rule::Construction { upper: true };
            let bare = Parametric::from(head);
            return ruled(marks, types, scratch, (rule, &operands), &[bare])
                .map_or(bare, |upper| upper[0]);
        }
    };
    constructed_upper(head, built)
}

/// The value member `typed` reads off a module the load cannot see, beside the type the module
/// carries: the derived name a member read is typed by ([`Rule::SignatureValue`]), or the one
/// decided on whether the module declares it, each read through its arrival guard. `None` for any
/// other type.
pub fn unseen_member(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    typed: Parametric,
) -> Option<(ValueSymbol, Parametric)> {
    let typed = arriving(marks, types, typed);
    let TypeNode::Derived { term, .. } = types.node(typed) else {
        return None;
    };
    let read = |rule, operands: &[DeclaredType<Parametric>]| match (rule, operands) {
        (Rule::SignatureValue(name), [DeclaredType::Type(carried)]) => Some((name, *carried)),
        _ => None,
    };
    match marks.term(term)? {
        DerivedTerm::Output { rule, operands, .. } => read(rule, operands),
        DerivedTerm::Decided {
            decision: Decider::Answer(Question::Defined { rule, operands }),
            ..
        } => read(rule, operands),
        _ => None,
    }
}

/// The instance of the value member `name` of a module the load cannot see, whose module carries
/// `carried`, read at an instance site wanted at `wanted` ([`Rule::MemberInstance`]): the question
/// whether it has one there, beside its rigid answer, and the instance's type — `None` where the
/// answer is no.
pub fn member_instance<'l, U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'l>,
    (name, carried): (ValueSymbol, Parametric),
    wanted: Option<Parametric>,
) -> (Question<'l>, Option<Answer>, Option<Parametric>) {
    let rule = Rule::MemberInstance {
        name,
        wanted: wanted.is_some(),
    };
    let mut operands = BumpVec::with_capacity_in(2, scratch);
    operands.push(DeclaredType::Type(carried));
    operands.extend(wanted.map(DeclaredType::Type));
    let operands = operands.leak();
    let question = Question::Defined { rule, operands };
    let rigid = ask(marks, types, scratch, question);
    if rigid == Some(Answer::Bool(false)) {
        return (question, rigid, None);
    }
    let instance = ruled_one(marks, types, scratch, rule, operands)
        .ok()
        .flatten();
    (question, rigid, instance)
}

/// [`Rule::InstanceAt`] over `scheme`, beside the bounds `rebounds` its group writes over names,
/// wanted at `wanted`: the rule beside its operands, the bounds after the scheme and the wanted
/// type by group position.
pub fn instance_at<'l>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'l>,
    (scheme, rebounds): (Scheme, Rebounds<'_>),
    wanted: Parametric,
) -> (Rule, &'l [DeclaredType<Parametric>]) {
    let mut bounded = BumpVec::with_capacity_in(rebounds.0.len(), scratch);
    bounded.extend(rebounds.0.iter().copied());
    bounded.sort_unstable_by_key(|(at, _)| *at);
    let mut operands = BumpVec::with_capacity_in(2 + bounded.len(), scratch);
    operands.extend([DeclaredType::Scheme(scheme), DeclaredType::Type(wanted)]);
    operands.extend(bounded.iter().map(|(_, bound)| DeclaredType::Type(*bound)));
    let rule = Rule::InstanceAt {
        variables: scheme.group(types).bounds.len() as u8,
        bounded: (bounded.iter()).fold(0, |mask, (at, _)| mask | 1 << at),
    };
    (rule, operands.leak())
}

/// [`instance_under`]: named where its solve record is reproducible, so a binding written in gives
/// the run's. Where its report gives no reason, the instance is the conditional solution, its
/// meets named, and a binding answers each condition's [`Fits`](Question::Fits); a condition that
/// fails at every binding is no solve. Else the instance is fixed at each variable's output of
/// [`Rule::InstanceAt`], which a binding instantiates again, whether or not the load's solve
/// succeeded: whether one is fixed is [`Question::Defined`], and a no at every binding is no
/// solve. Beside the record, the questions a binding answers, where one answering no refuses the
/// instance. Undecided, the stored solve's types are marked with the question's kind.
pub fn instance<'l, 'run: 'l, U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'run, '_, '_, '_>,
    scratch: BumpAllocator<'l>,
    (scheme, rebounds): (Scheme, Rebounds<'_>),
    wanted: Parametric,
) -> (SolveRecord<'l>, &'l [Question<'l>]) {
    let record = instance_under(types, scratch, scheme, wanted);
    let Some(report) = record.report else {
        if rebounds.is_empty() {
            return (record, &[]);
        }
        return instance_at_stored(marks, types, scratch, (scheme, rebounds), wanted, record);
    };
    // Over bounds a binding writes in, the solve at their upper ends is no binding's own.
    let conditional = report.conditional.filter(|_| report.reasons.is_empty());
    let named = conditional
        .filter(|_| rebounds.is_empty())
        .and_then(|conditional| {
            conditional_types(marks, types, scratch, report, conditional.types)
        });
    let Some(named) = named else {
        return instance_at_stored(marks, types, scratch, (scheme, rebounds), wanted, record);
    };
    let unsolved = SolveRecord {
        solved: None,
        ..record
    };
    let Some(posed) = conditions_posed(marks, types, scratch, report.conditions) else {
        return (unsolved, &[]);
    };
    let mut questions = BumpVec::with_capacity_in(posed.len(), scratch);
    questions.extend(
        (posed.iter())
            .filter(|(_, answered)| answered.is_none())
            .map(|(question, _)| *question),
    );
    let questions = questions.leak();
    let intervals = scratch.alloc_slice_fill_iter(named.iter().map(|each| Interval::point(*each)));
    let solved = Solution {
        types: named,
        intervals,
    };
    let record = SolveRecord {
        solved: Some(solved),
        ..record
    };
    (record, questions)
}

/// [`instance`] wanted at a type a binding may make a function type ([`is_function`] undecided):
/// no solve runs at the load, and the instance is stored whole.
pub fn instance_stored<'l, 'run: 'l, U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'run, '_, '_, '_>,
    scratch: BumpAllocator<'l>,
    (scheme, rebounds): (Scheme, Rebounds<'_>),
    wanted: Parametric,
) -> (SolveRecord<'l>, &'l [Question<'l>]) {
    let unsolved = SolveRecord {
        solved: None,
        reached: &[],
        report: None,
    };
    instance_at_stored(marks, types, scratch, (scheme, rebounds), wanted, unsolved)
}

/// [`instance`] stored whole: each variable at its output of [`Rule::InstanceAt`], beside the
/// question whether the rule is defined.
fn instance_at_stored<'l, 'run: 'l, U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'run, '_, '_, '_>,
    scratch: BumpAllocator<'l>,
    (scheme, rebounds): (Scheme, Rebounds<'_>),
    wanted: Parametric,
    record: SolveRecord<'l>,
) -> (SolveRecord<'l>, &'l [Question<'l>]) {
    #[cfg(test)]
    tally(Consumer::Instance, record.report, !rebounds.is_empty());
    let bounds = scheme.group(types).bounds;
    // Stored whole: a report with no conditional solution, where the solve had none.
    let report = record.report.unwrap_or(scratch.alloc(Report {
        reasons: Default::default(),
        conditions: &[],
        meets: &[],
        downstream: 0,
        conditional: None,
    }));
    let (rule, operands) = instance_at(types, scratch, (scheme, rebounds), wanted);
    let unsolved = SolveRecord {
        solved: None,
        report: Some(report),
        ..record
    };
    let question = Question::Defined { rule, operands };
    match ask(marks, types, scratch, question) {
        Some(Answer::Bool(false)) => return (unsolved, &[]),
        Some(_) => {}
        None => {
            for operand in operands {
                mark(marks, types, question.kind(), Some(wanted.into()), *operand);
            }
        }
    }
    let mut undecided = BumpVec::with_capacity_in(bounds.len(), scratch);
    undecided.extend(bounds.iter().map(|bound| Parametric::from(*bound)));
    let Some(solution) = ruled(marks, types, scratch, (rule, operands), &undecided) else {
        return (unsolved, &[]);
    };
    let intervals =
        scratch.alloc_slice_fill_iter(solution.iter().map(|each| Interval::point(*each)));
    let reached = scratch.alloc_slice_fill_iter(bounds.iter().map(|_| true));
    let record = SolveRecord {
        solved: Some(Solution {
            types: solution,
            intervals,
        }),
        reached,
        report: Some(report),
    };
    (record, scratch.alloc_slice_copy(&[question]))
}

/// Whether `ty` is a function type, as an instance is wanted at one: named where its head says,
/// at every binding alike; else `None`, marked with [`Question::IsFunction`]'s kind, for each
/// binding to decide.
pub fn is_function(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> Option<bool> {
    let question = Question::IsFunction { ty };
    match ask(marks, types, scratch, question) {
        Some(Answer::Bool(function)) => Some(function),
        _ => {
            mark(marks, types, question.kind(), None, ty.into());
            None
        }
    }
}

/// A piece of a lexical variable, or of a projection of one, that the variable's bound guarantees.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    /// The piece: a projection, or the type it reduces to.
    pub ty: Parametric,
    /// The piece of the base's declared bound: the closed type above every binding's piece, which
    /// a *never* refusal over the piece reads, since what it refuses every binding refuses.
    pub bound: KType,
}

/// The `step` piece of whatever `base` is bound to, where `base` is a lexical variable, or a
/// projection of one, whose bound guarantees the piece; `None` for any other `base`, a concrete
/// one included, which its caller reads structurally. A constructor over the variable's declared
/// ends, which no binding changes (the piece of a binding is the projection substituted), so it
/// never marks.
pub fn projection(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    base: Parametric,
    step: Step,
) -> Option<Piece> {
    if !matches!(
        types.node(base),
        TypeNode::Lexical { .. } | TypeNode::Derived { .. } | TypeNode::Projection { .. }
    ) {
        return None;
    }
    let ty = types.projection(scratch, base, step)?;
    let bound = crate::type_lattice::bound_above(types, scratch, ty);
    Some(Piece { ty, bound })
}

/// The `step` piece of `ty` through the projection door, the one closed rules read pieces by: a
/// list's element, a dict's key or value, a record's field, a union's the union of its members',
/// and a variable's projection where its bound guarantees the piece. `None` where it has none.
/// Substitution commutes with the door, so it marks nothing. A variable whose bound does not
/// guarantee the piece has the derived name of the piece a binding reads ([`Rule::Piece`]), the
/// same at load and under every binding; outside a walk, where no binding is written in, none.
pub fn piece<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
    step: Step,
) -> Option<Parametric> {
    let piece = types.projection(scratch, ty, step);
    if piece.is_some() || !is_variable(&types.node(ty)) {
        return piece;
    }
    let operand = [DeclaredType::Type(ty)];
    (ruled_one(marks, types, scratch, Rule::Piece(step), &operand).ok()).flatten()
}

/// The piece `step` of `base`, as a piece variable's binding reads it ([`PieceStep`]): of a
/// closed `base`, the lattice's [`piece`](crate::type_lattice::piece), which a call's solve pins;
/// else a structural piece through [`piece`], and a member piece by D's rule,
/// [`Rule::PathThrough`], the derived name a binding of `base` answers. `None` where it
/// has none.
pub fn piece_of<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    base: Parametric,
    step: PieceStep,
) -> Result<Option<Parametric>, U> {
    // A closed base's piece is the one the lattice's solve pins, so the load wants what a call
    // admits at.
    if let Some(base) = types.concrete(base) {
        return Ok(crate::type_lattice::piece(types, scratch, base, step).map(Parametric::from));
    }
    match step {
        PieceStep::Step(step) => Ok(piece(marks, types, scratch, base, step)),
        PieceStep::Member { through, label } => {
            let operands = [DeclaredType::Type(base), DeclaredType::Type(through.into())];
            ruled_one(marks, types, scratch, Rule::PathThrough(label), &operands)
        }
    }
}

/// `ty`'s node where it is no variable, where a rule declines a variable rather than judges what
/// a binding gives it, so it never marks: `None` for a variable.
pub fn node_unless_variable<'n>(
    types: &Chain<'n, '_, '_, '_>,
    ty: Parametric,
) -> Option<TypeNode<'n, Parametric>> {
    let node = types.node(ty);
    (!is_variable(&node)).then_some(node)
}

/// Whether `ty` is a type a rule gives, which no declaration names and a binding may close to
/// `Any`: a derived name's own node, or a union with one as a member. It reads the type's shape
/// alone, so it never marks.
pub fn is_derived(types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> bool {
    let derived = |ty: Parametric| matches!(types.node(ty), TypeNode::Derived { .. });
    match types.node(ty) {
        TypeNode::Union { members } => members.iter().any(derived),
        _ => derived(ty),
    }
}

/// The class of `ty` where it is a path variable's own node. A class is named by its content, so
/// reading it judges nothing a binding could change.
pub fn path_class(types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> Option<PathClass> {
    match types.node(ty) {
        TypeNode::Path { class, .. } => Some(class),
        _ => None,
    }
}

/// Whether `ty` may type a module binder: a variable where its bound is a signature, which alone
/// names the schema the binder's reads go through, or where it is a signature at every binding;
/// any other type as it stands. Bookkeeping on the bound, so it never marks.
pub fn names_module(marks: &dyn Marks, types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> bool {
    !bare_variable(types, DeclaredType::Type(ty))
        || is_signature_name(marks, types, ty)
        || (own_variable(types, ty).rigid_bound()).is_some_and(|bound| is_module(types, bound))
}

/// `ty`'s node, where a rule reads off it whether a binder declared at `ty` is a module binder —
/// a discrete judgement, as a variable's node is read for its bound alone: `None` where `ty` is a
/// variable bounded by no signature, noted beside its question; else its node, a variable's
/// marked [`ModuleBinder`](OpenKind::ModuleBinder).
pub fn module_node<'n>(
    marks: &dyn Marks,
    types: &Chain<'n, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> Option<TypeNode<'n, Parametric>> {
    if !bare_variable(types, DeclaredType::Type(ty)) {
        return node_unless_variable(types, ty);
    }
    if !names_module(marks, types, ty) {
        return None;
    }
    match ask(marks, types, scratch, Question::Module { ty }) {
        Some(Answer::Bool(false)) => return None,
        Some(_) => {}
        None => mark(
            marks,
            types,
            OpenKind::ModuleBinder,
            None,
            DeclaredType::Type(ty),
        ),
    }
    Some(own_variable(types, ty))
}

/// Whether `ty` is a signature or an application of one, as the view door takes: its head's
/// answer where it is closed or its head is no variable, which no binding changes; no for a
/// variable whose bound meets no signature; else `None`, marked
/// [`ModuleBinder`](OpenKind::ModuleBinder).
pub fn module_decided(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> Option<bool> {
    if let Some(Answer::Bool(module)) = ask(marks, types, scratch, Question::Module { ty }) {
        return Some(module);
    }
    mark(
        marks,
        types,
        OpenKind::ModuleBinder,
        None,
        DeclaredType::Type(ty),
    );
    None
}

/// Whether `ty` is the type a `:Module` binder carries ([`DerivedTerm::Carried`]): a signature at
/// every binding, whose members a binding of the binder gives. Bookkeeping on the name, so it
/// never marks.
pub fn is_carried(marks: &dyn Marks, types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> bool {
    matches!(types.node(ty), TypeNode::Derived { term, .. }
        if marks.term(term).is_some_and(|term| term.carries_a_module()))
}

/// Whether `ty` is a view's name ([`Rule::View`]): at every binding a signature pinning every head
/// parameter. Bookkeeping on the name, so it never marks.
pub fn is_view(marks: &dyn Marks, types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> bool {
    matches!(types.node(ty), TypeNode::Derived { term, .. }
        if matches!(marks.term(term), Some(DerivedTerm::Output { rule: Rule::View, .. })))
}

/// Whether `ty` is a name that is a signature at every binding: a view's ([`is_view`]), the type
/// a `:Module` binder carries ([`is_carried`]), or a signature written over names
/// ([`DerivedTerm::Signature`]). Bookkeeping on the name, so it never marks.
pub fn is_signature_name(marks: &dyn Marks, types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> bool {
    crate::scope::signature_name(types, &|id| marks.term(id), ty)
}

/// The member `name` a module's own signature written over names declares, read off its
/// skeleton: the type the member is written at, which a binding closes alike. `None` where `ty`
/// is no such name; `Some(None)` where it declares no such member at any binding.
pub fn signed_member(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    ty: Parametric,
    name: crate::symbols::BinderSymbol,
) -> Option<Option<DeclaredType<Parametric>>> {
    let TypeNode::Derived { term, .. } = types.node(ty) else {
        return None;
    };
    match marks.term(term) {
        Some(DerivedTerm::Signature { signed, operands }) if !signed.declared => {
            Some(signed.member(operands, name))
        }
        _ => None,
    }
}

/// What a type declared over run-bound names shows of itself in its declaration's text, the same
/// at every binding ([`declared`]).
#[derive(Clone, Copy)]
pub enum Declared<'a> {
    /// A `NEWTYPE`, a `UNION` or one of its variants, or a family, of the group `group`.
    Nominal {
        group: &'a Nominals<'a>,
        shown: Showing<'a>,
    },
    /// A `SIG`.
    Signature(Signed<'a>),
}

impl Declared<'_> {
    /// The names of a declared union's variants, in declared order: `None` for any other
    /// declaration.
    pub fn variants(&self) -> Option<impl Iterator<Item = Symbol> + '_> {
        match *self {
            Declared::Nominal {
                group,
                shown: Showing::Union { variants, .. },
            } => Some(variants.iter().map(|index| group.name(*index).symbol())),
            _ => None,
        }
    }

    /// Whether `Owner.name` over the declaration reads a member its text shows: a union's
    /// variant, or a field or a variant of a newtype's or a variant's representation.
    pub fn shows_member(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        name: BinderSymbol,
    ) -> bool {
        if let Some(mut variants) = self.variants() {
            return variants.any(|variant| variant == name.symbol());
        }
        match *self {
            Declared::Nominal {
                shown:
                    Showing::Member {
                        representation: Some(representation),
                        ..
                    },
                ..
            } => {
                types
                    .projection(scratch, representation, Step::Field(name))
                    .is_some()
                    || crate::scope::variant_named(types, representation, name.symbol()).is_some()
            }
            _ => false,
        }
    }

    /// The parameters a head spelling over the declaration names: a family's, or those every
    /// variant of a union takes. `None` for a declaration that takes none.
    pub fn params(&self) -> Option<&[TypeSymbol]> {
        match *self {
            Declared::Nominal {
                shown: Showing::Union { params, .. },
                ..
            } => params.filter(|params| !params.is_empty()),
            Declared::Nominal {
                shown: Showing::Member { params, .. },
                ..
            } => (!params.is_empty()).then_some(params),
            Declared::Signature(_) => None,
        }
    }
}

/// What `ty` shows where it is a type declared over run-bound names — a nominal or a signature,
/// whose derived name hands back the declaration a binding seals — read off its term: `None` for
/// any other type. A spelling over one is licensed by its declaration, never by a binding. It
/// reads the declaration, so it never marks.
pub fn declared<'m>(
    marks: &'m dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    ty: Parametric,
) -> Option<Declared<'m>> {
    let TypeNode::Derived { term, .. } = types.node(ty) else {
        return None;
    };
    match marks.term(term)? {
        DerivedTerm::Nominal {
            group,
            operands,
            output,
        } => (group.shown(output, operands)).map(|shown| Declared::Nominal { group, shown }),
        DerivedTerm::Signature { signed, .. } => Some(Declared::Signature(*signed)),
        _ => None,
    }
}

/// Whether the bound of `ty`, the static type of a value a field read `x.name` reads, licenses the
/// read at every binding: a field the bound guarantees, a member a signature bound declares, or a
/// member of a type value under a type bound. `None` where `ty` is no type over run-bound `FOR
/// ALL` names alone ([`over_for_all_names`]), whose read is judged as any other type's
/// ([what a body may ask of a `FOR ALL` name](../../design/quantified-types.md#what-a-body-may-ask-of-a-for-all-name)).
/// It reads the bound, never what a binding gives the name, so it never marks.
pub fn read_licensed(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
    name: BinderSymbol,
) -> Option<bool> {
    if !over_for_all_names(marks, types, scratch, ty) {
        return None;
    }
    if types.projection(scratch, ty, Step::Field(name)).is_some() {
        return Some(true);
    }
    let bound = crate::type_lattice::bound_above(types, scratch, ty);
    Some(
        bound_declares(marks, types, scratch, ty, name)
            || crate::type_lattice::is_subtype_of(types, scratch, bound, KType::ANY_TYPE),
    )
}

/// Whether `ty` holds a run-bound `FOR ALL` name and every name it holds is one, a projection off
/// one, or a derived name over such names alone: a type whose bound licenses what a body asks of
/// it. A module's carried type, a view, a signature written over names and a path's variable are
/// given by a module the run builds, and a declaration the load left unknown is decided where it
/// is typed, so `false`. Bookkeeping on the names, so it never marks.
pub fn over_for_all_names(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> bool {
    if types.concrete(ty).is_some() {
        return false;
    }
    let mut alone = true;
    read_through(types, scratch, ty, Side::Above, &mut |variable| {
        alone &= match variable {
            // A declaration the load left unknown, past a quote's chain, is decided where it is
            // typed, not licensed by a bound.
            Variable::Lexical { level, .. } => !marks.declares_type(level),
            Variable::Projection { .. } => true,
            Variable::Derived { term, .. } => match marks.term(term) {
                Some(DerivedTerm::Output { rule, operands, .. }) if rule != Rule::View => {
                    (operands.iter()).all(|operand| match operand {
                        DeclaredType::Type(ty) => {
                            types.concrete(*ty).is_some()
                                || over_for_all_names(marks, types, scratch, *ty)
                        }
                        DeclaredType::Scheme(_) => false,
                    })
                }
                _ => false,
            },
            Variable::Path { .. } | Variable::Quantified { .. } | Variable::Parameter { .. } => {
                false
            }
        };
        None
    });
    alone
}

/// The type a field read over a value of static type `ty` reads the field off: where `ty` is
/// closed, the record or other type its tagged layers peel down to, as the run reads it
/// ([`untagged`](crate::values::untagged)); else `ty` itself.
pub fn field_owner(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> Parametric {
    match types.concrete(ty) {
        Some(closed) => crate::values::untagged(types, scratch, closed).into(),
        None => ty,
    }
}

/// The record a field read over a value of the closed tagged type `ty` reads, as the run peels it
/// ([`field_owner`]); `None` where `ty` is no closed tagged identity over a record.
pub fn tagged_record(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> Option<KType> {
    let closed = types.concrete(ty)?;
    let record = crate::values::untagged(types, scratch, closed);
    (record != closed && matches!(types.node(record), TypeNode::Record { .. })).then_some(record)
}

/// Whether every module of `ty`, a type a binding decides, declares the member `name`, by the
/// bound alone: an application declares what its signature does whatever its pins, a union where
/// each member does, a meet where one does, and a name where its bound does. A newtype bound
/// declares its record's fields: a nominal type has no subtype but `Never`, so every binding
/// carries it, and the run reads the field through its layers. It reads bounds, which are closed,
/// and derived names' terms, so it never marks.
pub fn bound_declares(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
    name: BinderSymbol,
) -> bool {
    let declares = |ty: &DeclaredType<Parametric>| match ty {
        DeclaredType::Type(ty) => bound_declares(marks, types, scratch, *ty, name),
        DeclaredType::Scheme(_) => false,
    };
    match types.node(ty) {
        TypeNode::SignatureApply { signature, .. } => {
            super::members::applied_member(types, scratch, signature, &[], name).is_some()
        }
        TypeNode::Union { members } => {
            (members.iter()).all(|each| bound_declares(marks, types, scratch, each, name))
        }
        TypeNode::SignatureMeet { members } => {
            (members.iter()).any(|each| bound_declares(marks, types, scratch, each, name))
        }
        TypeNode::Derived { term, .. }
            if let Some(DerivedTerm::Output {
                rule: Rule::Meet,
                operands,
                ..
            }) = marks.term(term) =>
        {
            operands.iter().any(declares)
        }
        _ => {
            let bound = crate::type_lattice::bound_above(types, scratch, ty);
            // A meet bound declares what any of its parts does, a member over a head parameter
            // some part leaves open included.
            if let TypeNode::SignatureMeet { .. } = types.node(bound) {
                return bound_declares(marks, types, scratch, bound.into(), name);
            }
            let record = crate::values::untagged(types, scratch, bound);
            if record != bound
                && let TypeNode::Record { fields } = types.node(record)
            {
                return fields.get(name.symbol()).is_some();
            }
            super::members::signature_member(&NoMarks, types, scratch, bound.into(), name).is_some()
        }
    }
}

/// The bound a refusal names `ty` by, read from above: wording for a message, never a judgement of
/// what a binding gives it, so it never marks.
pub fn named_bound(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> KType {
    crate::type_lattice::bound_above(types, scratch, ty)
}

/// The level of `ty` where it is a run-bound name's own lexical variable: bookkeeping on the
/// variable, so it never marks.
pub fn lexical_level(types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> Option<usize> {
    match own_variable(types, ty) {
        TypeNode::Lexical { level, .. } => Some(level),
        _ => None,
    }
}

/// The node of a variable a rule built itself — or of the type a binding gave it in its place —
/// read for its own level or bound: bookkeeping on the variable, not a judgement of what a binding
/// gives it, so it never marks.
pub fn own_variable<'n>(
    types: &Chain<'n, '_, '_, '_>,
    variable: Parametric,
) -> TypeNode<'n, Parametric> {
    types.node(variable)
}

/// The bound of `ty` where it is a `FOR ALL` name's variable — a lexical variable, as a body reads
/// the name, or a scheme's own, as its head does — read only to choose the application a path
/// through it is fit at: what the path reads is computed per binding, so it never marks.
pub fn name_bound(types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> Option<KType> {
    match types.node(ty) {
        TypeNode::Lexical { bound, .. } | TypeNode::Quantified { bound, .. } => Some(bound),
        _ => None,
    }
}

/// A closed type's node: it holds no variable, so it never marks.
pub fn closed_type_node<'n>(types: &Chain<'n, '_, '_, '_>, ty: KType) -> TypeNode<'n, KType> {
    types.node(ty)
}

/// What a retype at `declared` re-stamps at, as an interval up to `declared`: its lower end the
/// closed rule's where `declared` is closed, `declared` itself where the retype is a point at every
/// binding, else the derived name for the lower end ([`Rule::Retyped`]), which a binding gives the
/// lower end a load with it declared retypes to. So the interval is the same at load and under
/// every binding, and the retype asks nothing.
pub fn retyped<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    declared: Parametric,
) -> Interval {
    // Outside a walk, the lower end every binding lies above.
    let undecided = crate::values::retyped_to(types, scratch, declared).lower;
    let operands = [DeclaredType::Type(declared)];
    let lower = ruled(
        marks,
        types,
        scratch,
        (Rule::Retyped, &operands),
        &[undecided],
    )
    .map_or(undecided, |outputs| outputs[0]);
    Interval {
        lower,
        upper: declared,
    }
}

/// The lower end of a module member read at `declared`, exact at a signature: [`retyped`]'s, but
/// where `declared` is a read through a module a binding decides ([`Rule::SignatureValue`]'s
/// output, or the name decided on whether the module declares the member at a type) what a
/// binding gives [`Rule::SignatureValueBelow`] over it, decided alike: `Never` where the module
/// declares the member at a scheme, read by value, or declares none, so the `Any` standing for
/// either erases nothing.
pub fn member_lower<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    declared: Parametric,
) -> Parametric {
    unseen_lower(marks, types, scratch, declared)
        .unwrap_or_else(|| retyped(marks, types, scratch, declared).lower)
}

/// [`member_lower`] where `declared` is a read through a module a binding decides; `None` for any
/// other type.
fn unseen_lower<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    declared: Parametric,
) -> Option<Parametric> {
    let never = Parametric::from(KType::NEVER);
    let TypeNode::Derived { term, .. } = types.node(declared) else {
        return None;
    };
    match marks.term(term)? {
        DerivedTerm::Output {
            rule: Rule::SignatureValue(name),
            operands: [carried @ DeclaredType::Type(_)],
            ..
        } => {
            let operands = [*carried];
            let rule = Rule::SignatureValueBelow(name);
            let below = ruled_one(marks, types, scratch, rule, &operands);
            Some(below.ok().flatten().unwrap_or(never))
        }
        DerivedTerm::Decided {
            decision:
                Decider::Answer(
                    question @ Question::Defined {
                        rule: Rule::SignatureValue(_),
                        ..
                    },
                ),
            arms: [_, output],
        } => {
            let below = unseen_lower(marks, types, scratch, *output)
                .unwrap_or_else(|| retyped(marks, types, scratch, *output).lower);
            let question = question.laid(scratch);
            Some(decided(
                marks,
                types,
                scratch,
                (question, &[never, below]),
                never,
            ))
        }
        _ => None,
    }
}

/// Whether `lower` is the lower end [`retyped`] gives a retype to `declared` over names: the
/// retype rule's name, which every binding closes to what a retype to `declared` re-stamps at.
pub fn retyped_lower(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    lower: Parametric,
    declared: Parametric,
) -> bool {
    match types.node(lower) {
        TypeNode::Derived { term, .. } => matches!(
            marks.term(term),
            Some(DerivedTerm::Output {
                rule: Rule::Retyped,
                operands: [DeclaredType::Type(at)],
                ..
            }) if *at == declared
        ),
        _ => false,
    }
}

/// How a retype to `declared` re-stamps, beside it: named where `declared` is closed; else marked
/// [`Retype`](OpenKind::Retype).
pub fn restamp(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    declared: Parametric,
) -> Option<Restamp> {
    let question = Question::Restamp { declared };
    if let Some(Answer::Restamps(how)) = ask(marks, types, scratch, question) {
        return Some(Restamp { how, at: declared });
    }
    mark(
        marks,
        types,
        OpenKind::Retype,
        None,
        DeclaredType::Type(declared),
    );
    None
}

/// The closed type above `ty` at every binding: each variable read at the end its position
/// needs, its bound where covariant and its lower end where contravariant. What a bound written
/// over an encloser's names is laid at; it reads bounds alone, so it never marks.
pub fn upper_end(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> KType {
    crate::type_lattice::bound_above(types, scratch, ty)
}

/// `ty` as a closed type, where a rule keeps it rigid otherwise: a binding substitutes the rigid
/// type into what the closed one would give, so it never marks.
pub fn static_of(types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> Option<KType> {
    types.concrete(ty)
}

/// [`static_of`] for a declared type.
pub fn static_declared(
    types: &Chain<'_, '_, '_, '_>,
    ty: DeclaredType<Parametric>,
) -> Option<DeclaredType<KType>> {
    types.concrete_declared(ty)
}

/// Whether `a` and `b` are one type: [`same_decided`], undecided taken as no.
pub fn same(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    a: impl Into<DeclaredType<Parametric>>,
    b: impl Into<DeclaredType<Parametric>>,
) -> bool {
    same_decided(marks, types, scratch, a, b) == Some(true)
}

/// Whether `a` and `b` are one type, where a rule acts on either answer: named where they are, or
/// where neither holds a variable; else `None`, marked
/// [`Unequal`](OpenKind::Unequal), since two non-variable heads over variables may come out one
/// under a binding.
pub fn same_decided(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    a: impl Into<DeclaredType<Parametric>>,
    b: impl Into<DeclaredType<Parametric>>,
) -> Option<bool> {
    let (a, b) = (a.into(), b.into());
    match ask(marks, types, scratch, Question::Same { a, b }) {
        Some(Answer::Bool(same)) => Some(same),
        _ => {
            mark(marks, types, OpenKind::Unequal, Some(b), a);
            None
        }
    }
}

// Whether an interval is one type is asked three ways, one per purpose, kept here together so
// they stay in step. Binding a name can make an interval one type, never the reverse.
// - `spelled_point`: its ends are one handle. Lays no question; its caller owes that its `None`
//   arm claims no more than its `Some` arm (see its doc).
// - `closed_point`: that, and the type is closed. A fold's or a record's reading.
// - `judged_point`: whether its ends are the same type, marked where a binding decides it. For a
//   rule whose instances must take the sharper arm.
pub use crate::scope::spelled_point;

/// `interval`'s one type where [`spelled_point`] finds one and it is closed: a fold's or a
/// record's reading, the load's alone, so it never marks. Its caller owes what `spelled_point`'s
/// does.
pub fn closed_point(types: &Chain<'_, '_, '_, '_>, interval: Interval) -> Option<KType> {
    spelled_point(interval).and_then(|point| static_of(types, point))
}

/// Whether `interval` is one type: [`same`] over its ends, marked where a binding decides it. The
/// test for a rule whose instances must take the sharper arm.
pub fn judged_point(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    interval: Interval,
) -> bool {
    same(marks, types, scratch, interval.lower, interval.upper)
}

/// Whether `interval` is one type, where a rule acts on either answer: [`same_decided`] over its
/// ends, beside the question it asks.
pub fn exact_decided<'x>(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    interval: Interval,
) -> (Question<'x>, Option<bool>) {
    let question = Question::Same {
        a: interval.lower.into(),
        b: interval.upper.into(),
    };
    (
        question,
        same_decided(marks, types, scratch, interval.lower, interval.upper),
    )
}

/// Whether `ty` is the closed type `constant`: [`is_decided`], undecided taken as no.
pub fn is(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: impl Into<DeclaredType<Parametric>>,
    constant: KType,
) -> bool {
    is_decided(marks, types, scratch, ty, constant) == Some(true)
}

/// Whether `ty` is the closed type `constant`, where a rule acts on either answer: named where it
/// is, or where it holds a variable only below a head that is no variable — save `Never`, which a
/// union of names may be; else `None`, marked
/// [`Unequal`](OpenKind::Unequal).
pub fn is_decided(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: impl Into<DeclaredType<Parametric>>,
    constant: KType,
) -> Option<bool> {
    let ty = ty.into();
    let constant = DeclaredType::Type(Parametric::from(constant));
    match ask(marks, types, scratch, Question::Same { a: ty, b: constant }) {
        Some(Answer::Bool(is)) => Some(is),
        _ => {
            mark(marks, types, OpenKind::Unequal, Some(constant), ty);
            None
        }
    }
}

/// The type on a yes-or-no `question`'s answer, `answered` as its door handed it back: `yes` or
/// `no` where the door answered, else the name [`decided`] types on both, so it is the same
/// at load and under every binding. Outside a walk an undecided question hands back `no`.
pub fn on_answer<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    (question, answered): (Question<'_>, Option<bool>),
    (no, yes): (Parametric, Parametric),
) -> Parametric {
    match answered {
        Some(true) => yes,
        Some(false) => no,
        None => decided(marks, types, scratch, (question, &[no, yes]), no),
    }
}

/// Each of `conditions` asked once ([`fit_decided`]), in order: its question beside the answer the
/// load has. `None` where one fails at every binding.
pub fn conditions_posed<'x>(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    conditions: &[Condition],
) -> Option<&'x [(Question<'x>, Option<bool>)]> {
    let mut posed = BumpVec::with_capacity_in(conditions.len(), scratch);
    for condition in conditions {
        let (a, b) = (
            DeclaredType::Type(condition.a),
            DeclaredType::Type(condition.b),
        );
        match fit_decided(marks, types, scratch, a, b) {
            Some(false) => return None,
            answer => posed.push((Question::Fits { a: a.into(), b }, answer)),
        }
    }
    Some(posed.leak())
}

/// `yes` where every one of `posed`, a condition's question beside the answer the load has, holds,
/// else `no`: [`on_answer`] folded from the last to the first, so each is asked once and the type
/// is the same at load and under every binding.
pub fn when_held<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    posed: &[(Question<'_>, Option<bool>)],
    (no, yes): (Parametric, Parametric),
) -> Parametric {
    (posed.iter().rev()).fold(yes, |held, (question, answered)| {
        on_answer(marks, types, scratch, (*question, *answered), (no, held))
    })
}

/// The meet a solve's report names over names, [`met`] folded over its operands: the bound, then
/// each upper contribution. `marks`'s error outside a walk, where no meet over names is named.
pub fn named_meet<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    meet: &MeetOver<'_>,
) -> Result<Parametric, U> {
    let [first, rest @ ..] = meet.operands else {
        unreachable!("a meet's operands begin with its bound");
    };
    (rest.iter()).try_fold(*first, |met_so_far, operand| {
        met(marks, types, scratch, met_so_far, *operand)
    })
}

/// `solved`, a solve's types, with each variable `report` answers by a meet over names written as
/// that meet ([`named_meet`]). `None` outside a walk, where no meet over names is named.
pub fn conditional_types<'x, U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    report: &Report<'_>,
    solved: &[Parametric],
) -> Option<&'x [Parametric]> {
    let named = scratch.alloc_slice_copy(solved);
    for meet in report.meets {
        named[usize::from(meet.variable)] = named_meet(marks, types, scratch, meet).ok()?;
    }
    Some(named)
}

/// What [`stored_solve`] stores a class step's solve as: the callee's scheme, its group pinned,
/// each involved slot's position beside its contribution, and whether those are exact.
pub type StoredSolve<'a> = (
    Scheme,
    &'a [Option<Parametric>],
    &'a [(usize, Parametric)],
    bool,
);

/// The types a class step's solve over names gives, the same at load and under every binding: the
/// solve's own where `record` is reproducible; where its report gives no reason, each conditional
/// type, its meets named, where every condition holds and else its bound; else the stored solve
/// ([`stored_solve`]) of `scheme` pinned as `pinned` over `carried`. `None` where none solves.
pub fn reported_solve<'x, U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    record: SolveRecord<'_>,
    (scheme, pinned, carried, exact): StoredSolve<'_>,
) -> Option<&'x [Parametric]> {
    let Some(report) = record.report else {
        return Some(collect(scratch, record.solved?.types.iter().copied()));
    };
    let conditional = report.conditional.filter(|_| report.reasons.is_empty());
    if let Some(conditional) = conditional.filter(|_| report.downstream == 0)
        && let Some(solved) = conditional_types(marks, types, scratch, report, conditional.types)
    {
        let posed = conditions_posed(marks, types, scratch, report.conditions)?;
        let bounds = scheme.group(types).bounds;
        return Some(collect(
            scratch,
            (solved.iter().zip(bounds)).map(|(solved, bound)| {
                when_held(marks, types, scratch, posed, ((*bound).into(), *solved))
            }),
        ));
    }
    #[cfg(test)]
    tally(Consumer::InstanceArgument, Some(report), false);
    stored_solve(marks, types, scratch, scheme, pinned, carried, exact)
}

/// Each type `rule` hands back over `operands`: [`handed`] of each output's term, a closed output,
/// one written over names, or the derived name standing for it. So a rule hands back the same types
/// at load and under every binding. Outside a walk, where no binding is written in, an output no
/// spelling gives is its own of `undecided`. `None` where the closed rule has no answer over
/// closed operands.
pub fn ruled<'x, U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    (rule, operands): (Rule, &[DeclaredType<Parametric>]),
    undecided: &[Parametric],
) -> Option<&'x [Parametric]> {
    debug_assert_eq!(undecided.len(), usize::from(rule.outputs()));
    let mut outputs = BumpVec::with_capacity_in(usize::from(rule.outputs()), scratch);
    for output in 0..rule.outputs() {
        let term = DerivedTerm::Output {
            rule,
            operands,
            output,
        };
        let undecided = undecided[usize::from(output)];
        let name = &mut |term: DerivedTerm<'_>| Ok::<_, U>(marks.derive(term).unwrap_or(undecided));
        outputs.push(handed(types, scratch, term, name).ok().flatten()?);
    }
    Some(collect(scratch, outputs.iter().copied()))
}

/// Hand `each` every part of `ty`, where it is a meet of signatures, formed or left to a binding
/// ([`Rule::Meet`]), a part that is itself a meet by its own parts; whether it is one. A structural
/// read of the parts, so it never marks.
pub fn each_met(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    ty: Parametric,
    each: &mut dyn FnMut(Parametric),
) -> bool {
    let mut part = |part| {
        if !each_met(marks, types, part, each) {
            each(part);
        }
    };
    match types.node(ty) {
        TypeNode::SignatureMeet { members } => members.iter().for_each(part),
        TypeNode::Derived { term, .. } => match marks.term(term) {
            Some(DerivedTerm::Output {
                rule: Rule::Meet,
                operands,
                ..
            }) => (operands.iter())
                .filter_map(|operand| operand.as_type())
                .for_each(&mut part),
            _ => return false,
        },
        _ => return false,
    }
    true
}

/// The meet of `a` and `b` through [`Rule::Meet`]: closed where both are, `a` where they are one
/// type or `b` is `Any`, else the derived name of their meet, which a binding meets. `marks`'s
/// error over names outside a walk, where no binding is written in.
pub fn met<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    a: Parametric,
    b: Parametric,
) -> Result<Parametric, U> {
    let operands = [DeclaredType::Type(a), DeclaredType::Type(b)];
    let term = DerivedTerm::Output {
        rule: Rule::Meet,
        operands: &operands,
        output: 0,
    };
    let met = handed(types, scratch, term, &mut |term: DerivedTerm<'_>| {
        marks.derive(term)
    })?;
    Ok(met.expect("two closed types meet"))
}

/// Whether the partial `rule` has an answer over `operands` ([`Question::Defined`]), as every
/// binding answers; `None` where it is undecided, its operands marked
/// [`Spells`](OpenKind::Spells). Beside it, whether the answer is every binding's.
pub fn defined(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    rule: Rule,
    operands: &[DeclaredType<Parametric>],
) -> (Option<bool>, bool) {
    let operands = collect(scratch, operands.iter().copied());
    let question = Question::Defined { rule, operands };
    let rigid = rigid(marks, types, scratch, &question);
    match posed(marks, types, question, rigid) {
        Some(answer) => (Some(answer == Answer::Bool(true)), rigid.is_some()),
        None => {
            for operand in operands {
                mark(marks, types, OpenKind::Spells, None, *operand);
            }
            (None, false)
        }
    }
}

/// The output of the partial `rule` over `operands`, one output: [`handed`] of its term, closed,
/// written over names, or the derived name standing for it. `None` where the closed rule has no
/// answer over closed operands; `marks`'s error outside a walk, where no binding is written in.
pub fn ruled_one<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    rule: Rule,
    operands: &[DeclaredType<Parametric>],
) -> Result<Option<Parametric>, U> {
    let operands = collect(scratch, operands.iter().copied());
    let term = DerivedTerm::Output {
        rule,
        operands,
        output: 0,
    };
    handed(types, scratch, term, &mut |term| marks.derive(term))
}

/// Whether the partial `rule` spells over `operands`, and its type: the rule's closed output
/// where every operand is closed, else the decided name on [`defined`], `otherwise` where it does
/// not spell and the rule's output where it does, so it is the same at load and under every
/// binding; `None` where every binding answers no. `otherwise` is the read a site
/// falls back to where the rule has no answer, so the decided name closes as a fresh load's
/// fallback.
pub fn defined_else<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    (rule, operands): (Rule, &[DeclaredType<Parametric>]),
    otherwise: Parametric,
) -> Option<Result<Parametric, U>> {
    let (spells, rigid) = defined(marks, types, scratch, rule, operands);
    if spells == Some(false) {
        return None;
    }
    // Closed operands the rule has no answer over spell nothing, as `defined` answers.
    let output = match ruled_one(marks, types, scratch, rule, operands) {
        Ok(output) => output?,
        Err(unwalked) => return Some(Err(unwalked)),
    };
    if rigid {
        return Some(Ok(output));
    }
    let operands = collect(scratch, operands.iter().copied());
    let question = Question::Defined { rule, operands };
    let arms = [otherwise, output];
    Some(Ok(decided(
        marks,
        types,
        scratch,
        (question, &arms),
        output,
    )))
}

/// The type on the answer `question` takes, `arms` the type on each answer, every one written over
/// names: [`handed`] of the [decided](DerivedTerm::Decided) term — the one arm where every arm is
/// it, the arm of the question's rigid answer, else the derived name typed on the arms, so it
/// hands back the same type at load and under every binding. Outside a walk, where no binding
/// is written in, it hands back `undecided`.
pub fn decided<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    (question, arms): (Question<'_>, &[Parametric]),
    undecided: Parametric,
) -> Parametric {
    debug_assert_eq!(arms.len() as u32, question.answer_count());
    let term = DerivedTerm::Decided {
        decision: Decider::Answer(question),
        arms,
    };
    let name = &mut |term: DerivedTerm<'_>| Ok::<_, U>(marks.derive(term).unwrap_or(undecided));
    (handed(types, scratch, term, name).ok().flatten()).unwrap_or(undecided)
}

/// [`decided`] of a question its caller found no rigid answer to: the one arm where every arm is
/// it, else the derived name typed on them.
pub fn left_open<U>(
    marks: &dyn Derives<Unwalked = U>,
    (question, arms): (Question<'_>, &[Parametric]),
    undecided: Parametric,
) -> Parametric {
    debug_assert_eq!(arms.len() as u32, question.answer_count());
    let term = DerivedTerm::Decided {
        decision: Decider::Answer(question),
        arms,
    };
    lone_arm(arms).unwrap_or_else(|| marks.derive(term).unwrap_or(undecided))
}

/// [`decided`] with each answer's type given by `arm`: only the rigid answer's where there is one,
/// so an arm no binding takes lays nothing.
pub fn decided_by<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    question: Question<'_>,
    arm: &mut dyn FnMut(Answer) -> Parametric,
    undecided: Parametric,
) -> Parametric {
    if let Some(answer) = rigid(marks, types, scratch, &question) {
        return arm(answer);
    }
    let arms = (0..question.answer_count()).map(|index| arm(question.nth_answer(index)));
    let arms = collect(scratch, arms);
    decided(marks, types, scratch, (question, arms), undecided)
}

/// The type `then` gives where every one of `questions`, each a *yes* or *no* question, answers
/// *yes*, else `otherwise`: decided names chained one question deep each, so it is the same at
/// load and under every binding.
pub fn when_all<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    questions: &[Question<'_>],
    then: &mut dyn FnMut() -> Parametric,
    otherwise: Parametric,
) -> Parametric {
    let [first, rest @ ..] = questions else {
        return then();
    };
    let mut on = |answer| match answer {
        Answer::Bool(true) => when_all(marks, types, scratch, rest, then, otherwise),
        _ => otherwise,
    };
    decided_by(marks, types, scratch, *first, &mut on, otherwise)
}

/// `result`, the type of a rule over values of the types `uppers`, where every one of them
/// arrives, and `Never` where one never does: each end the decided name over whether each is
/// `Never` ([`decided_by`]). So it is the same at load and under every binding, and a site that
/// guards on [`is`] `Never` reads the guard only to skip its refusals.
pub fn arrives<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    uppers: &[Parametric],
    result: Interval,
) -> Interval {
    // Outside a walk, the ends every binding lies within.
    Interval {
        lower: never_unless(
            marks,
            types,
            scratch,
            uppers,
            result.lower,
            KType::NEVER.into(),
        ),
        upper: never_unless(marks, types, scratch, uppers, result.upper, result.upper),
    }
}

/// `end` where none of `uppers` is `Never`, else `Never`, one question deep each; `undecided`
/// outside a walk. An end that is `Never` or the upper itself is `Never` with it, so asks nothing.
pub fn never_unless<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    uppers: &[Parametric],
    end: Parametric,
    undecided: Parametric,
) -> Parametric {
    let never = Parametric::from(KType::NEVER);
    let [first, rest @ ..] = uppers else {
        return end;
    };
    // A signature is `Never` at no binding, so asks nothing.
    let mut known = bump_table(scratch);
    #[cfg(test)]
    NEVER_CALLS.with(|calls| calls.set(calls.get() + 1));
    if never_with(marks, types, end, *first, &mut known) || is_signature_name(marks, types, *first)
    {
        return never_unless(marks, types, scratch, rest, end, undecided);
    }
    let question = Question::Same {
        a: DeclaredType::Type(*first),
        b: DeclaredType::Type(never),
    };
    let mut arm = |answer| match answer {
        Answer::Bool(true) => never,
        _ => never_unless(marks, types, scratch, rest, end, undecided),
    };
    decided_by(marks, types, scratch, question, &mut arm, undecided)
}

/// Whether `end` is `Never` at every binding that makes `upper` `Never`: `Never` itself, `upper`, a
/// projection rooted at it (a piece of `Never` is `Never`), a union of such, or a derived name whose
/// term is: a piece, a retype or a meet over one, a decided term every arm of which is, or one
/// over whether such a type is `Never` whose *yes* arm is. Terms share the terms they read, so
/// `known` keeps each answer for `upper`: a type met again is not read again.
fn never_with(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    end: Parametric,
    upper: Parametric,
    known: &mut BumpBackedMap<'_, Parametric, bool>,
) -> bool {
    if end == upper || end == Parametric::from(KType::NEVER) {
        return true;
    }
    if let Some(&held) = known.get(&end) {
        return held;
    }
    let never = never_through(marks, types, end, upper, known);
    known.insert(end, never);
    never
}

#[cfg(test)]
thread_local! {
    /// `test`-only: how many nodes [`never_with`] has read, and how many reads it has begun.
    pub static NEVER_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub static NEVER_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// [`never_with`] at `end`'s node, past its own two checks.
fn never_through(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    end: Parametric,
    upper: Parametric,
    known: &mut BumpBackedMap<'_, Parametric, bool>,
) -> bool {
    #[cfg(test)]
    NEVER_READS.with(|reads| reads.set(reads.get() + 1));
    let mut operand = |operand: &DeclaredType<Parametric>| match operand {
        DeclaredType::Type(operand) => never_with(marks, types, *operand, upper, known),
        DeclaredType::Scheme(_) => false,
    };
    match types.node(end) {
        TypeNode::Projection { base, .. } => never_with(marks, types, base, upper, known),
        TypeNode::Union { members } => {
            (members.iter()).all(|member| never_with(marks, types, member, upper, known))
        }
        TypeNode::Derived { term, .. } => match marks.term(term) {
            Some(DerivedTerm::Output {
                rule: Rule::Piece(_) | Rule::Retyped,
                operands: [only],
                ..
            }) => operand(only),
            Some(DerivedTerm::Output {
                rule: Rule::Meet,
                operands,
                ..
            }) => operands.iter().any(operand),
            // A question whether a type `Never` with `upper` is `Never` answers *yes*.
            Some(DerivedTerm::Decided {
                decision: Decider::Answer(question @ Question::Same { a, b }),
                arms,
            }) if b == DeclaredType::Type(KType::NEVER.into()) && operand(&a) => {
                let yes = (0..question.answer_count())
                    .position(|index| question.nth_answer(index) == Answer::Bool(true));
                yes.is_some_and(|yes| never_with(marks, types, arms[yes], upper, known))
            }
            Some(DerivedTerm::Decided { arms, .. }) => {
                (arms.iter()).all(|arm| never_with(marks, types, *arm, upper, known))
            }
            _ => false,
        },
        _ => false,
    }
}

/// The signature the skeleton `signed` seals at `operands`, each written over names: closed where
/// every operand is, else the derived name whose term a binding seals as a fresh load does.
/// `marks`'s error outside a walk, where no binding is written in.
pub fn signature<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    signed: &crate::scope::Signed<'_>,
    operands: &[DeclaredType<Parametric>],
) -> Result<Parametric, U> {
    let term = DerivedTerm::Signature { signed, operands };
    let sealed = handed(types, scratch, term, &mut |term| marks.derive(term))?;
    Ok(sealed.expect("a signature seals at every operand"))
}

/// Whether a binding decides `ty`'s head: a variable, or a union holding one. It reads the type's
/// shape alone, so it never marks.
pub fn varies(types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> bool {
    kind_varies(types, ty)
}

/// The type an arrival guard ([`never_unless`]) is where its operand arrives, read through each
/// guard it holds: `ty` itself for any other type. A rule reading off a guard reads off this arm
/// and guards its own result again on the operand ([`arrives`]); a structural read of the term
/// the guard's question is over, so it never marks.
pub fn arriving(marks: &dyn Marks, types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> Parametric {
    guarded(marks, types, ty, &mut |_| {})
}

/// `typed` with both ends read through their arrival guards ([`arriving`]), where `typed.upper` is
/// `Never` at each binding that makes any guard's operand `Never`, so a rule guarding its result
/// on that upper end again guards it on each operand; else `typed` itself.
pub fn arrived(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    typed: Interval,
) -> Interval {
    let mut operands = BumpVec::new_in(scratch);
    let mut each = |operand| operands.push(operand);
    let stripped = Interval {
        lower: guarded(marks, types, typed.lower, &mut each),
        upper: guarded(marks, types, typed.upper, &mut each),
    };
    // `never_with` keeps its answers for one operand: each operand reads with a table of its own.
    let covered = (operands.iter()).all(|operand| {
        never_with(
            marks,
            types,
            typed.upper,
            *operand,
            &mut bump_table(scratch),
        )
    });
    if covered { stripped } else { typed }
}

/// [`arriving`], handing `each` the operand of each guard it reads through.
fn guarded(
    marks: &dyn Marks,
    types: &Chain<'_, '_, '_, '_>,
    ty: Parametric,
    each: &mut dyn FnMut(Parametric),
) -> Parametric {
    let TypeNode::Derived { term, .. } = types.node(ty) else {
        return ty;
    };
    let Some(DerivedTerm::Decided {
        decision: Decider::Answer(question @ Question::Same { a, b }),
        arms,
    }) = marks.term(term)
    else {
        return ty;
    };
    let at = |answer| {
        (0..question.answer_count()).position(|index| question.nth_answer(index) == answer)
    };
    match (at(Answer::Bool(true)), at(Answer::Bool(false)), a) {
        (Some(yes), Some(no), DeclaredType::Type(operand))
            if b == DeclaredType::Type(KType::NEVER.into())
                && arms[yes] == Parametric::from(KType::NEVER) =>
        {
            each(operand);
            guarded(marks, types, arms[no], each)
        }
        _ => ty,
    }
}

/// What names a type holds, which says how a spelling over it is typed at load.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Names {
    /// None: the spelling is closed.
    Closed,
    /// Only lexical variables and projections, each a run-bound name, a derived name or a piece
    /// of one a binding gives a type: a spelling over them is a derived name.
    RunBound,
    /// A path's variable too, which a binding of its module closes.
    Path,
    /// A `FOR ALL` variable or a head parameter, which no binding gives a type at load.
    Unbound,
}

/// What names `ty` holds ([`Names`]). It reads each variable for what it is alone, so it never
/// marks.
pub fn names_held(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: Parametric,
) -> Names {
    if types.concrete(ty).is_some() {
        return Names::Closed;
    }
    let mut held = Names::RunBound;
    read_through(types, scratch, ty, Side::Above, &mut |variable| {
        match variable {
            Variable::Lexical { .. } | Variable::Derived { .. } | Variable::Projection { .. } => {}
            Variable::Path { .. } if held == Names::RunBound => held = Names::Path,
            Variable::Path { .. } => {}
            Variable::Quantified { .. } | Variable::Parameter { .. } => held = Names::Unbound,
        }
        None
    });
    held
}
