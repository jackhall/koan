//! The **questions** a door asks of a run-bound name.
//!
//! A discrete door — one handing back a verdict, a bool, a stamp or a kind, never a type — leaves
//! a judgement it cannot decide rigidly as a [`Question`]: every input it judged, enough to judge
//! it again under another binding. An [`Answer`] holds no type.
//!
//! Substitution commutes with a binding, so [`rebound`] lives here beside the questions it writes a
//! binding into. `program` does not name `elaborate`, so the
//! closed re-ask lives in `scope`, and the never-satisfies door's pure core with it.

use crate::memory::{BumpAllocator, BumpVec, Lays, collect};
use crate::type_lattice::{
    DeclaredType, DerivedId, Interval, KKind, KType, Parametric, Side, TypeNode, Variable, Verdict,
    meet, read_through, shape_slots,
};
use crate::values::ContentDigest;
use crate::values::digest::{DigestHasher, Tag};
use crate::values::{Chain, Restamping};

use super::derived::{
    Binds, Decider, DerivedName, DerivedTerm, Holds, Spellings, decided_arm, handed,
};
use super::facts::{Binding, Bound, OpenKind};
use super::heads::judge_signed;
use super::record_types::Closed;
use super::rigid::{lower_end_outside_signed, spelled_point};
use super::rule::Rule;
use super::runs::Run;
use super::runs::solve_read;
use super::shape::Shown;
use super::shapes::Shapes;
use super::site::{ArmChoice, Asked, MatchArm, Runs, Selection};
use super::typed::{Resolved, Shaped};

/// What a discrete door judged: enough to judge it again under another binding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Question<'a> {
    /// The verdict [`judge_signed`] gives `shape` over `arguments`, each slot of `solved`, a bit
    /// each, read as the call's solve reads it ([`solve_read`]): exactly its upper end, unless a
    /// binding makes that `Any`. Built by [`Question::verdict`]. Its intervals are the door's
    /// ([`Rule::Judged`]), so no answer holds a type.
    Verdict {
        shape: Shaped<'a>,
        arguments: &'a [Interval],
        solved: u64,
    },
    /// Whether no value of `value` can satisfy `wanted` ([`unsatisfiable`]): what drops a guard.
    NeverSatisfies { value: Interval, wanted: Parametric },
    /// Whether every value of `value` satisfies `wanted`, a check's question: its upper end fits
    /// `wanted`. It answers as [`NeverSatisfies`](Self::NeverSatisfies) does,
    /// [`Answer::Never`] refusing the check.
    Satisfies { value: Interval, wanted: Parametric },
    /// Whether `a` fits `b`.
    Fits {
        a: Shaped<'a>,
        b: DeclaredType<Parametric>,
    },
    /// Whether `a` and `b` are one type: the `same`, `is` and `exact` doors.
    Same {
        a: DeclaredType<Parametric>,
        b: DeclaredType<Parametric>,
    },
    /// The kind of the type above every instance of `ty`.
    Kind { ty: Parametric },
    /// Whether a binder declared at `ty` is a module binder: `ty` a signature or an application
    /// of one.
    Module { ty: Parametric },
    /// How a retype to `declared` re-stamps, once a binding closes it.
    Restamp { declared: Parametric },
    /// Whether `a` lies under `b` in the order, once a binding closes both: the order relates
    /// concrete types alone.
    Under { a: Parametric, b: Parametric },
    /// What the candidate at `candidate` of a use's `selection` does at its call
    /// ([`Selection::runs`]).
    Runs {
        selection: Selection<'a>,
        candidate: super::site::Asked,
    },
    /// What the arm at `arm` of a `MATCH` whose arms are chosen by `choice` does
    /// ([`ArmChoice::runs`]).
    Arms {
        choice: ArmChoice<'a>,
        arm: super::site::MatchArm,
    },
    /// Which of `against`, the closed builtin overloads at a registration's key, the registration
    /// of the unquantified shape `registered` overlaps first ([`overlapping`]).
    Overlaps {
        registered: Parametric,
        against: &'a [KType],
    },
    /// Whether `rule`'s closed function answers over `operands`: a partial rule's, such as a
    /// stored solve's, which a step that admits no solve leaves without one.
    Defined {
        rule: Rule,
        operands: &'a [DeclaredType<Parametric>],
    },
    /// Whether the module a path reads through declares the path's type member: `path`, the
    /// path's own type, which module substitution resolves where it does, and refuses where the
    /// module the binding gives declares no such member; `owner`, the module's type the refusal
    /// names, which a binding words.
    Declared { path: Parametric, owner: Parametric },
    /// Whether `ty` is a function type, as an instance is wanted at one.
    IsFunction { ty: Parametric },
    /// Whether `ty` is closed: a surfaced signature head, which a frame retypes its value to only
    /// once a binding closes it.
    Closed { ty: DeclaredType<Parametric> },
    /// Whether the registered shape `a` strictly outranks `b` at `class`: one bit of a use's
    /// ranking table, once a binding closes both.
    Outranks {
        a: Shaped<'a>,
        b: Shaped<'a>,
        class: u16,
    },
}

/// A closed door's answer, holding no type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    Verdict(Verdict),
    Bool(bool),
    /// Some value of the static type may satisfy the wanted one.
    Satisfiable,
    /// No value of the static type can ever satisfy the wanted one.
    Never,
    Kind(KKind),
    Restamps(Restamping),
    Run(Run),
    /// The first overload a registration overlaps, by position, or `None`.
    Overlaps(Option<u16>),
}

/// A verdict answer's order: its index within the verdict's answers.
const VERDICTS: [Verdict; 3] = [Verdict::Never, Verdict::Always, Verdict::Maybe];

/// A kind answer's order.
const KINDS: [KKind; 5] = [
    KKind::ProperType,
    KKind::Signature,
    KKind::AnyType,
    KKind::NewType,
    KKind::TypeConstructor,
];

/// A run answer's order.
const RUNS: [Run; 3] = [Run::Never, Run::May, Run::Selected];

/// A restamp answer's order.
const RESTAMPINGS: [Restamping; 4] = [
    Restamping::Point,
    Restamping::Keeps,
    Restamping::Computed,
    Restamping::Fit,
];

/// The arm a restamp rule re-stamps `how` in: its answer's index.
pub fn restamp_arm(how: Restamping) -> u16 {
    position(&RESTAMPINGS, how).expect("a restamp answer re-stamps by a class") as u16
}

/// How a restamp rule's arm `arm` re-stamps.
pub fn restamping(arm: u16) -> Restamping {
    RESTAMPINGS[usize::from(arm)]
}

/// Where `each` lies in `all`.
fn position<T: PartialEq>(all: &[T], each: T) -> Option<usize> {
    all.iter().position(|held| *held == each)
}

impl Answer {
    /// Its index among `question`'s answers, below the question's
    /// [`answer_count`](Question::answer_count). An answer of another question's kind is a bug.
    pub fn index_in(&self, question: &Question<'_>) -> u32 {
        let index = match (question, *self) {
            (Question::Verdict { .. }, Answer::Verdict(verdict)) => position(&VERDICTS, verdict),
            (Question::NeverSatisfies { .. } | Question::Satisfies { .. }, Answer::Satisfiable) => {
                Some(0)
            }
            (Question::NeverSatisfies { .. } | Question::Satisfies { .. }, Answer::Never) => {
                Some(1)
            }
            (
                Question::Fits { .. }
                | Question::Same { .. }
                | Question::Module { .. }
                | Question::Under { .. }
                | Question::Defined { .. }
                | Question::Declared { .. }
                | Question::IsFunction { .. }
                | Question::Closed { .. }
                | Question::Outranks { .. },
                Answer::Bool(holds),
            ) => Some(usize::from(holds)),
            (Question::Kind { .. }, Answer::Kind(kind)) => position(&KINDS, kind),
            (Question::Restamp { .. }, Answer::Restamps(how)) => position(&RESTAMPINGS, how),
            (Question::Runs { .. } | Question::Arms { .. }, Answer::Run(run)) => {
                position(&RUNS, run)
            }
            (Question::Overlaps { against, .. }, Answer::Overlaps(at)) => {
                Some(at.map_or(against.len(), usize::from))
            }
            _ => None,
        };
        index.expect("an answer is one of its question's") as u32
    }
}

/// A question a door posed at the load, whole, beside its answer at every binding where the door
/// has one, as a door noted it (`Marks::asked`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Posed<'a> {
    pub question: Question<'a>,
    pub rigid: Option<Answer>,
}

impl Posed<'_> {
    /// This posed question laid again through `lay`.
    pub fn laid<'to>(&self, lay: impl Lays<'to>) -> Posed<'to> {
        Posed {
            question: self.question.laid(lay),
            rigid: self.rigid,
        }
    }
}

impl<'a> Question<'a> {
    /// The verdict question of `shape` over `arguments`, the slots of `solved` read as the call's
    /// solve reads them ([`solve_read`]), laid in `scratch`: read so already at a slot whose upper
    /// end is closed, which no binding changes, and left to the answer, its bit kept, where a
    /// binding may make the upper end `Any`, which a fresh load reads whole.
    pub fn verdict(
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'a>,
        shape: Shaped<'a>,
        arguments: &[Interval],
        solved: u64,
    ) -> Question<'a> {
        let open = (arguments.iter().enumerate())
            .filter(|(at, argument)| *at < 64 && types.concrete(argument.upper).is_none())
            .fold(0u64, |open, (at, _)| open | 1 << at);
        Question::Verdict {
            shape,
            arguments: solve_read(types, scratch, arguments, solved & !open),
            solved: solved & open,
        }
    }

    /// The kind of open mark this question leaves where no rigid answer holds.
    pub fn kind(&self) -> OpenKind {
        match self {
            Question::Verdict { .. } => OpenKind::Verdict,
            Question::NeverSatisfies { .. } => OpenKind::NeverSatisfies,
            Question::Satisfies { .. } => OpenKind::Satisfies,
            Question::Fits { .. } => OpenKind::Fits,
            Question::Same { .. } => OpenKind::Unequal,
            Question::Kind { .. } => OpenKind::Kind,
            Question::Module { .. } => OpenKind::ModuleBinder,
            Question::Restamp { .. } => OpenKind::Retype,
            Question::Under { .. } => OpenKind::Under,
            Question::Runs { .. } | Question::Arms { .. } | Question::Outranks { .. } => {
                OpenKind::Settles
            }
            Question::Overlaps { .. } => OpenKind::Overlap,
            Question::Defined {
                rule:
                    Rule::Member(_)
                    | Rule::Applied { .. }
                    | Rule::Pinned
                    | Rule::Variant(_)
                    | Rule::Payload(_)
                    | Rule::Uncovered
                    | Rule::FieldAbove(_)
                    | Rule::FieldUnder(_)
                    | Rule::Fielded
                    | Rule::Lacks(_)
                    | Rule::SignatureValue(_)
                    | Rule::SignatureValueBelow(_)
                    | Rule::PathThrough(_)
                    | Rule::Application
                    | Rule::MemberApplication(_)
                    | Rule::Wanted
                    | Rule::View
                    | Rule::LaidOut { .. },
                ..
            } => OpenKind::Spells,
            // A solve's rules, and the rules a door hands back a derived name of without asking.
            Question::Defined {
                rule:
                    Rule::Solved { .. }
                    | Rule::Judged { .. }
                    | Rule::Constructed
                    | Rule::InstanceAt { .. }
                    | Rule::MemberInstance { .. }
                    | Rule::Construction { .. }
                    | Rule::Piece(_)
                    | Rule::Meet
                    | Rule::Retyped
                    | Rule::Fill { .. },
                ..
            } => OpenKind::Solve,
            Question::Declared { .. } => OpenKind::Spells,
            Question::IsFunction { .. } => OpenKind::Instance,
            Question::Closed { .. } => OpenKind::Retype,
        }
    }

    /// How many answers the closed door may give it: each [`Answer::index_in`] it lies below.
    pub fn answer_count(&self) -> u32 {
        match self {
            Question::Verdict { .. } => 3,
            Question::NeverSatisfies { .. }
            | Question::Satisfies { .. }
            | Question::Fits { .. }
            | Question::Same { .. }
            | Question::Module { .. }
            | Question::Under { .. }
            | Question::Defined { .. }
            | Question::Declared { .. }
            | Question::IsFunction { .. }
            | Question::Closed { .. }
            | Question::Outranks { .. } => 2,
            Question::Kind { .. } => 5,
            Question::Restamp { .. } => 4,
            Question::Runs { .. } | Question::Arms { .. } => 3,
            Question::Overlaps { against, .. } => against.len() as u32 + 1,
        }
    }

    /// The answer at `index` below [`answer_count`](Self::answer_count): what
    /// [`Answer::index_in`] inverts.
    pub fn nth_answer(&self, index: u32) -> Answer {
        debug_assert!(
            index < self.answer_count(),
            "an answer lies below its question's count"
        );
        let bool = || Answer::Bool(index == 1);
        match self {
            Question::Verdict { .. } => Answer::Verdict(VERDICTS[index as usize]),
            Question::NeverSatisfies { .. } | Question::Satisfies { .. } => match index {
                0 => Answer::Satisfiable,
                _ => Answer::Never,
            },
            Question::Fits { .. }
            | Question::Same { .. }
            | Question::Module { .. }
            | Question::Under { .. }
            | Question::Defined { .. }
            | Question::Declared { .. }
            | Question::IsFunction { .. }
            | Question::Closed { .. }
            | Question::Outranks { .. } => bool(),
            Question::Kind { .. } => Answer::Kind(KINDS[index as usize]),
            Question::Restamp { .. } => Answer::Restamps(RESTAMPINGS[index as usize]),
            Question::Runs { .. } | Question::Arms { .. } => Answer::Run(RUNS[index as usize]),
            Question::Overlaps { against, .. } => {
                Answer::Overlaps(((index as usize) < against.len()).then_some(index as u16))
            }
        }
    }

    /// Hand `each` every type the question names, interval ends included.
    pub fn each_type(&self, each: &mut dyn FnMut(DeclaredType<Parametric>)) {
        let ends = |interval: &Interval, each: &mut dyn FnMut(DeclaredType<Parametric>)| {
            each(interval.lower.into());
            each(interval.upper.into());
        };
        match self {
            Question::Verdict {
                shape, arguments, ..
            } => {
                shape.each_type(each);
                for argument in arguments.iter() {
                    ends(argument, each);
                }
            }
            Question::NeverSatisfies { value, wanted } | Question::Satisfies { value, wanted } => {
                ends(value, each);
                each((*wanted).into());
            }
            Question::Fits { a, b } => {
                a.each_type(each);
                each(*b);
            }
            Question::Same { a, b } => {
                each(*a);
                each(*b);
            }
            Question::Restamp { declared: ty }
            | Question::Kind { ty }
            | Question::Module { ty } => each((*ty).into()),
            Question::Under { a, b } => {
                each((*a).into());
                each((*b).into());
            }
            Question::Runs { selection, .. } => selection.each_type(each),
            Question::Defined { operands, .. } => operands.iter().for_each(|ty| each(*ty)),
            Question::Declared { path, owner } => {
                each((*path).into());
                each((*owner).into());
            }
            Question::IsFunction { ty } => each((*ty).into()),
            Question::Closed { ty } => each(*ty),
            Question::Outranks { a, b, .. } => {
                a.each_type(each);
                b.each_type(each);
            }
            Question::Overlaps {
                registered,
                against,
            } => {
                each((*registered).into());
                for builtin in against.iter() {
                    each(Parametric::from(*builtin).into());
                }
            }
            Question::Arms { choice, .. } => choice.each_type(each),
        }
    }

    /// This question with its slices laid again through `lay`.
    pub fn laid<'to>(&self, lay: impl Lays<'to>) -> Question<'to> {
        match *self {
            Question::Verdict {
                shape,
                arguments,
                solved,
            } => Question::Verdict {
                shape: shape.laid(lay),
                arguments: collect(lay, arguments.iter().copied()),
                solved,
            },
            Question::NeverSatisfies { value, wanted } => {
                Question::NeverSatisfies { value, wanted }
            }
            Question::Satisfies { value, wanted } => Question::Satisfies { value, wanted },
            Question::Fits { a, b } => Question::Fits { a: a.laid(lay), b },
            Question::Same { a, b } => Question::Same { a, b },
            Question::Kind { ty } => Question::Kind { ty },
            Question::Module { ty } => Question::Module { ty },
            Question::Restamp { declared } => Question::Restamp { declared },
            Question::Under { a, b } => Question::Under { a, b },
            Question::Runs {
                selection,
                candidate,
            } => Question::Runs {
                selection: selection.laid(lay),
                candidate,
            },
            Question::Arms { choice, arm } => Question::Arms {
                choice: choice.laid(lay),
                arm,
            },
            Question::Overlaps {
                registered,
                against,
            } => Question::Overlaps {
                registered,
                against: collect(lay, against.iter().copied()),
            },
            Question::Defined { rule, operands } => Question::Defined {
                rule,
                operands: collect(lay, operands.iter().copied()),
            },
            Question::Declared { path, owner } => Question::Declared { path, owner },
            Question::IsFunction { ty } => Question::IsFunction { ty },
            Question::Closed { ty } => Question::Closed { ty },
            Question::Outranks { a, b, class } => Question::Outranks {
                a: a.laid(lay),
                b: b.laid(lay),
                class,
            },
        }
    }

    /// This question with `binds` written into every type it names, beside whether any was.
    pub fn substituted<'x>(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'x>,
        binds: &dyn Binds,
    ) -> (Question<'x>, bool) {
        let mut changed = false;
        let mut declared = |ty: DeclaredType<Parametric>| match rebound(types, scratch, ty, binds) {
            Closed::Same => ty,
            Closed::Type(closed) => {
                changed = true;
                closed.into()
            }
            Closed::Partial(partial) => {
                changed = true;
                partial
            }
        };
        let substituted = self.mapped(scratch, &mut declared).rebuilt(types, scratch);
        (substituted, changed)
    }

    /// This question with each scheme whose bounds over names are all closed rebuilt with them
    /// written in ([`Shaped::rebuilt`]), so no closed door reads a scheme beside its bounds.
    fn rebuilt<'x>(self, types: &Chain<'_, '_, '_, '_>, scratch: BumpAllocator<'x>) -> Question<'x>
    where
        'a: 'x,
    {
        match self {
            Question::Verdict {
                shape,
                arguments,
                solved,
            } => Question::Verdict {
                shape: shape.rebuilt(types, scratch),
                arguments,
                solved,
            },
            Question::Fits { a, b } => Question::Fits {
                a: a.rebuilt(types, scratch),
                b,
            },
            Question::Outranks { a, b, class } => Question::Outranks {
                a: a.rebuilt(types, scratch),
                b: b.rebuilt(types, scratch),
                class,
            },
            question => question,
        }
    }

    /// This question with every type it names mapped by `declared`, its slices laid through
    /// `lay`.
    pub fn mapped<'x>(
        &self,
        lay: impl Lays<'x>,
        mut declared: &mut Substitute<'_>,
    ) -> Question<'x> {
        match *self {
            Question::Verdict {
                shape,
                arguments,
                solved,
            } => {
                let shape = shape.mapped(lay, declared);
                let arguments =
                    lay.fill(arguments.len(), |at| interval(&mut declared, arguments[at]));
                Question::Verdict {
                    shape,
                    arguments,
                    solved,
                }
            }
            Question::NeverSatisfies { value, wanted } => Question::NeverSatisfies {
                value: interval(&mut declared, value),
                wanted: parametric(&mut declared, wanted),
            },
            Question::Satisfies { value, wanted } => Question::Satisfies {
                value: interval(&mut declared, value),
                wanted: parametric(&mut declared, wanted),
            },
            Question::Fits { a, b } => Question::Fits {
                a: a.mapped(lay, declared),
                b: declared(b),
            },
            Question::Same { a, b } => Question::Same {
                a: declared(a),
                b: declared(b),
            },
            Question::Kind { ty } => Question::Kind {
                ty: parametric(&mut declared, ty),
            },
            Question::Module { ty } => Question::Module {
                ty: parametric(&mut declared, ty),
            },
            Question::Restamp { declared: ty } => Question::Restamp {
                declared: parametric(&mut declared, ty),
            },
            Question::Under { a, b } => Question::Under {
                a: parametric(&mut declared, a),
                b: parametric(&mut declared, b),
            },
            Question::Runs {
                selection,
                candidate,
            } => Question::Runs {
                selection: selection.mapped(lay, declared),
                candidate,
            },
            Question::Arms { choice, arm } => Question::Arms {
                choice: choice.mapped(lay, declared),
                arm,
            },
            Question::Overlaps {
                registered,
                against,
            } => Question::Overlaps {
                registered: parametric(&mut declared, registered),
                against: collect(lay, against.iter().copied()),
            },
            Question::Defined { rule, operands } => Question::Defined {
                rule,
                operands: lay.fill(operands.len(), |at| declared(operands[at])),
            },
            Question::Declared { path, owner } => Question::Declared {
                path: parametric(&mut declared, path),
                owner: parametric(&mut declared, owner),
            },
            Question::IsFunction { ty } => Question::IsFunction {
                ty: parametric(&mut declared, ty),
            },
            Question::Closed { ty } => Question::Closed { ty: declared(ty) },
            Question::Outranks { a, b, class } => Question::Outranks {
                a: a.mapped(lay, declared),
                b: b.mapped(lay, declared),
                class,
            },
        }
    }
}

/// What substitutes one type of a question.
pub type Substitute<'f> = dyn FnMut(DeclaredType<Parametric>) -> DeclaredType<Parametric> + 'f;

/// The type `declared` substitutes for `ty`.
pub(super) fn parametric(declared: &mut Substitute<'_>, ty: Parametric) -> Parametric {
    match declared(ty.into()) {
        DeclaredType::Type(ty) => ty,
        DeclaredType::Scheme(_) => unreachable!("a type substitutes to a type"),
    }
}

fn interval(declared: &mut Substitute<'_>, interval: Interval) -> Interval {
    Interval {
        lower: parametric(declared, interval.lower),
        upper: parametric(declared, interval.upper),
    }
}

/// Feed `hasher` an answer.
pub(super) fn answer_fed(hasher: &mut DigestHasher, answer: Answer) {
    match answer {
        Answer::Verdict(verdict) => hasher.count(0).count(verdict_tag(verdict)),
        Answer::Bool(holds) => hasher.count(1).count(usize::from(holds)),
        Answer::Satisfiable => hasher.count(2),
        Answer::Kind(kind) => hasher.count(4).feed(kind),
        Answer::Restamps(how) => hasher.count(6).feed(how),
        Answer::Never => hasher.count(7),
        Answer::Run(run) => hasher.count(8).count(run as usize),
        Answer::Overlaps(at) => hasher
            .count(9)
            .count(at.map_or(0, |at| usize::from(at) + 1)),
    };
}

impl Question<'_> {
    /// Feed `hasher` the question's content, alike across two lays: its variant, a verdict's run
    /// lengths, which variables an operand's bounds are of, then every type it names.
    pub fn fed(&self, hasher: &mut DigestHasher) {
        let variant = match *self {
            Question::Verdict {
                arguments, solved, ..
            } => {
                hasher.count(0).count(arguments.len()).feed(solved);
                None
            }
            Question::NeverSatisfies { .. } => Some(1),
            Question::Satisfies { .. } => Some(4),
            Question::Fits { .. } => Some(2),
            Question::Same { .. } => Some(5),
            Question::Kind { .. } => Some(6),
            Question::Module { .. } => Some(7),
            Question::Restamp { .. } => Some(8),
            Question::Under { .. } => Some(9),
            Question::Runs {
                selection,
                candidate,
            } => {
                hasher.count(10).count(usize::from(candidate.index()));
                selection.fed(hasher);
                return;
            }
            Question::Arms { choice, arm } => {
                hasher.count(11).count(usize::from(arm.index()));
                choice.fed(hasher);
                return;
            }
            Question::Overlaps { against, .. } => {
                hasher.count(12).count(against.len());
                None
            }
            Question::Defined { rule, operands } => {
                hasher.count(13).feed(rule).count(operands.len());
                None
            }
            Question::IsFunction { .. } => Some(14),
            Question::Closed { .. } => Some(16),
            Question::Declared { .. } => Some(17),
            Question::Outranks { class, .. } => {
                hasher.count(15).count(usize::from(class));
                None
            }
        };
        variant.inspect(|variant| {
            hasher.count(*variant);
        });
        match self {
            Question::Verdict { shape, .. } | Question::Fits { a: shape, .. } => {
                shape.places_fed(hasher);
            }
            Question::Outranks { a, b, .. } => {
                a.places_fed(hasher);
                b.places_fed(hasher);
            }
            _ => {}
        }
        self.each_type(&mut |ty| _ = hasher.feed(ty.digest()));
    }
}

fn verdict_tag(verdict: Verdict) -> usize {
    match verdict {
        Verdict::Never => 0,
        Verdict::Always => 1,
        Verdict::Maybe => 2,
    }
}

/// The closed type a binding gives each lexical level it binds: a binding's type names, by the
/// level each is homed at. Module binders bind no level. A derived name is no level: a reader gives
/// one its term with the levels written in ([`Binds`]).
pub struct Levels<'x> {
    dense: BumpVec<'x, Option<KType>>,
}

impl<'x> Levels<'x> {
    /// The levels `binding` binds over `shapes`, kept in `scratch`. A chain's levels are
    /// disjoint, so a level two unknowns are — a slot and a capture of it — is bound alike by both.
    pub fn of(scratch: BumpAllocator<'x>, shapes: &Shapes<'_>, binding: Binding<'_>) -> Self {
        let mut dense = BumpVec::new_in(scratch);
        for (unknown, bound) in binding.entries() {
            let Bound::Type(closed) = bound else {
                continue;
            };
            let Some(level) = shapes.level(unknown.segment, unknown.at) else {
                continue;
            };
            let level = level.node_level();
            if dense.len() <= level {
                dense.resize(level + 1, None);
            }
            debug_assert!(
                dense[level].is_none_or(|held| held == *closed),
                "a level is bound alike by each unknown it is: a slot and its captures"
            );
            dense[level] = Some(*closed);
        }
        Levels { dense }
    }

    /// The levels `bound`, each beside its closed type: a test's binding, with no shapes.
    #[cfg(test)]
    pub(crate) fn from_bound(scratch: BumpAllocator<'x>, bound: &[(usize, KType)]) -> Self {
        let mut dense = BumpVec::new_in(scratch);
        for (level, closed) in bound {
            if dense.len() <= *level {
                dense.resize(level + 1, None);
            }
            dense[*level] = Some(*closed);
        }
        Levels { dense }
    }

    /// The closed type bound at `level`, where one is.
    pub fn bound(&self, level: usize) -> Option<KType> {
        self.dense.get(level).copied().flatten()
    }
}

/// A binding's levels alone name no derived name: a name they meet is left as it is.
impl Binds for Levels<'_> {
    fn level(&self, _: &Chain<'_, '_, '_, '_>, level: usize) -> Option<KType> {
        self.bound(level)
    }
}

/// A store's binding: `levels`, and each derived name's term and name through the store, which
/// lays a term no table holds.
pub struct StoreBinds<'q, 'l, S> {
    levels: &'q Levels<'l>,
    store: &'q S,
}

impl<'q, 'l, S> StoreBinds<'q, 'l, S> {
    /// `store`'s binding at `levels`.
    pub fn of(levels: &'q Levels<'l>, store: &'q S) -> Self {
        StoreBinds { levels, store }
    }
}

impl<'o, S: super::facts::Store<'o>> Binds for StoreBinds<'_, '_, S> {
    fn level(&self, _: &Chain<'_, '_, '_, '_>, level: usize) -> Option<KType> {
        self.levels.bound(level)
    }

    fn term(&self, id: DerivedId) -> Option<DerivedTerm<'_>> {
        self.store.derived_name(id).map(|name| name.term)
    }

    fn name(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        _: BumpAllocator<'_>,
        term: DerivedTerm<'_>,
    ) -> Option<Parametric> {
        Some(self.store.derived(types, term).ty)
    }
}

/// A binding's levels read over the derived names a reader's layers laid, `names` finding each by
/// its id: what a question is judged again under, and a table closed by, outside a walk. A term
/// no table holds is named through `spellings` and handed to `laid`, which keeps it where what the
/// reader closes rests.
pub struct LevelsOver<'q, 'l> {
    pub levels: &'q Levels<'l>,
    pub names: &'q dyn Fn(DerivedId) -> Option<DerivedName<'q>>,
    pub spellings: Spellings<'q>,
    pub laid: &'q dyn Fn(DerivedName<'_>),
}

impl Binds for LevelsOver<'_, '_> {
    fn level(&self, _: &Chain<'_, '_, '_, '_>, level: usize) -> Option<KType> {
        self.levels.bound(level)
    }

    fn term(&self, id: DerivedId) -> Option<DerivedTerm<'_>> {
        (self.names)(id).map(|name| name.term)
    }

    fn name(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        term: DerivedTerm<'_>,
    ) -> Option<Parametric> {
        let id = term.id();
        if let Some(held) = (self.names)(id) {
            return Some(held.ty);
        }
        let name = self.spellings.named((types, scratch), term);
        (self.laid)(name);
        Some(name.ty)
    }
}

/// A use's selection or a `MATCH`'s arms decided whole, which each [`Question::Runs`] or
/// [`Question::Arms`] of it reads one member of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decision {
    Selection(Runs<Asked>),
    Arms(Runs<MatchArm>),
}

impl Decision {
    /// The digest of what `question` reads a member of, the same for every member's question:
    /// `None` for a question of another kind.
    pub fn key(question: &Question<'_>) -> Option<ContentDigest> {
        let mut hasher = DigestHasher::new(Tag::Derived);
        match question {
            Question::Runs { selection, .. } => selection.fed(hasher.count(0)),
            Question::Arms { choice, .. } => choice.fed(hasher.count(1)),
            _ => return None,
        }
        Some(hasher.finished())
    }

    /// What `question` reads a member of, decided with each ask answered rigidly: `None` for a
    /// question of another kind.
    pub fn of(
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        question: &Question<'_>,
    ) -> Option<Self> {
        match question {
            Question::Runs { selection, .. } => {
                Some(Decision::Selection(selection.rigid_runs(types, scratch)))
            }
            Question::Arms { choice, .. } => {
                Some(Decision::Arms(choice.rigid_runs(types, scratch)))
            }
            _ => None,
        }
    }

    /// The answer to `question`, one of the decision's: `None` where a binding decides it.
    pub fn answer(&self, question: &Question<'_>) -> Option<Answer> {
        let run = match (self, question) {
            (Decision::Selection(runs), Question::Runs { candidate, .. }) => runs.of(*candidate),
            (Decision::Arms(runs), Question::Arms { arm, .. }) => runs.of(*arm),
            _ => unreachable!("a decision answers its own questions"),
        };
        run.map(Answer::Run)
    }
}

/// The closed door's answer to `question`: `None` where it cannot be written in the question's
/// rigid terms. A retype not the point at its declared type re-stamps at an end, so it is not
/// written.
pub fn answer(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    question: &Question<'_>,
) -> Option<Answer> {
    match *question {
        // A scheme beside bounds no binding closed has no closed door's answer.
        Question::Verdict { shape, .. }
        | Question::Fits { a: shape, .. }
        | Question::Outranks { a: shape, .. }
            if !shape.rebounds.is_empty() =>
        {
            None
        }
        Question::Outranks { b, .. } if !b.rebounds.is_empty() => None,
        Question::Verdict {
            shape,
            arguments,
            solved,
        } => Some(Answer::Verdict(
            judge_signed(
                types,
                scratch,
                shape,
                solve_read(types, scratch, arguments, solved),
            )
            .verdict,
        )),
        Question::NeverSatisfies { value, wanted } => {
            Some(match unsatisfiable(types, scratch, value, wanted) {
                Some(_) => Answer::Never,
                None => Answer::Satisfiable,
            })
        }
        Question::Satisfies { value, wanted } => Some(
            match crate::type_lattice::fits(types, scratch, value.upper, wanted) {
                true => Answer::Satisfiable,
                false => Answer::Never,
            },
        ),
        Question::Fits { a, b } => Some(Answer::Bool(crate::type_lattice::fits(
            types, scratch, a.ty, b,
        ))),
        Question::Same { a, b } => Some(Answer::Bool(a == b)),
        Question::Kind { ty } => Some(Answer::Kind(
            crate::type_lattice::bound_above(types, scratch, ty).kind_of(types),
        )),
        Question::Module { ty } => types
            .concrete(ty)
            .map(|closed| Answer::Bool(is_module(types, closed))),
        Question::Restamp { declared } => (types.concrete(declared))
            .map(|closed| Answer::Restamps(Restamping::of(types, scratch, closed))),
        Question::Under { a, b } => (types.concrete(a))
            .zip(types.concrete(b))
            .map(|(a, b)| Answer::Bool(crate::type_lattice::is_subtype_of(types, scratch, a, b))),
        Question::Runs { .. } | Question::Arms { .. } => {
            Decision::of(types, scratch, question)?.answer(question)
        }
        Question::Overlaps {
            registered,
            against,
        } => (types.concrete(registered)).map(|registered| {
            Answer::Overlaps(overlapping(types, scratch, registered, against).map(|at| at as u16))
        }),
        Question::Defined { rule, operands } => {
            let mut closed = BumpVec::with_capacity_in(operands.len(), scratch);
            closed.extend(operands.iter().map_while(|ty| types.concrete_declared(*ty)));
            (closed.len() == operands.len())
                .then(|| Answer::Bool(rule.closed(types, scratch, &closed).is_some()))
        }
        Question::Closed { ty } => Some(Answer::Bool(types.concrete_declared(ty).is_some())),
        // A path module substitution resolves is declared; one it refuses, `graph::ask` answers.
        Question::Declared { path, .. } => types.concrete(path).map(|_| Answer::Bool(true)),
        Question::IsFunction { ty } => (types.concrete(ty))
            .map(|ty| Answer::Bool(matches!(types.node(ty), TypeNode::KFunction { .. }))),
        Question::Outranks { a, b, class } => (types.concrete_declared(a.ty))
            .zip(types.concrete_declared(b.ty))
            .map(|(a, b)| {
                Answer::Bool(crate::type_lattice::outranks(
                    types,
                    scratch,
                    a.into(),
                    b.into(),
                    class,
                ))
            }),
    }
}

/// Whether a binder declared at the closed type `ty` is a module binder: `ty` a signature, an
/// application of one, or a union of those, as a call selecting among functors returns.
pub fn is_module(types: &Chain<'_, '_, '_, '_>, ty: KType) -> bool {
    match types.node(ty) {
        TypeNode::Signature { .. } => true,
        TypeNode::SignatureApply { signature, .. } => {
            matches!(types.node(signature), TypeNode::Signature { .. })
        }
        TypeNode::Union { members } => members.iter().all(|member| is_module(types, member)),
        _ => false,
    }
}

/// The first of `against`, the closed builtin overloads at a key, by position, that the closed
/// unquantified `registered` overlaps there: every slot pair meets above `Never`.
pub fn overlapping(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    registered: KType,
    against: &[KType],
) -> Option<usize> {
    against.iter().position(|builtin| {
        (shape_slots(registered, types).zip(shape_slots(*builtin, types)))
            .all(|(own, theirs)| meet(types, scratch, own, theirs) != KType::NEVER)
    })
}

/// Whether the unquantified `registered`, written over names, overlaps none of `against` at every
/// binding: for each, some slot's bound already meets that overload's slot at `Never`.
pub fn never_overlaps(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    registered: Parametric,
    against: &[KType],
) -> bool {
    against.iter().all(|builtin| {
        (shape_slots(registered, types).zip(shape_slots(*builtin, types))).any(
            |(own, theirs): (Parametric, KType)| {
                let bound = crate::type_lattice::bound_above(types, scratch, own);
                meet(types, scratch, bound, theirs) == KType::NEVER
            },
        )
    })
}

/// `value` shown by the end that decides and `wanted` read through its bound, where no value of
/// the static type `value` can ever satisfy `wanted`: its upper end, read through its bound, meets
/// `wanted` at `Never`, or else its lower end lies outside it at every binding
/// ([`lower_end_outside_signed`]), by the lattice or by a member a closed signature `wanted` asks
/// for that the lower end's signature lacks. `None` where one might. The never-satisfies door's
/// judgement, before it marks.
pub fn unsatisfiable(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    value: Interval,
    wanted: Parametric,
) -> Option<(Shown, KType)> {
    let (upper, bound) = (
        crate::type_lattice::bound_above(types, scratch, value.upper),
        crate::type_lattice::bound_above(types, scratch, wanted),
    );
    match meet(types, scratch, upper, bound) == KType::NEVER {
        true => Some((upper.into(), bound)),
        false => lower_end_outside_signed(types, scratch, value, wanted.into()).then(|| {
            let value = Interval {
                upper: upper.into(),
                ..value
            };
            (Shown::at_least(types, scratch, value), bound)
        }),
    }
}

/// `ty` read under a binding: each lexical variable `binds` binds replaced by its type, each path
/// class's variable whose module binder it binds by the path's type off that module, and each
/// derived name whose term reads one by what [`handed`] gives that term with the binding written
/// in — a type, or the name of the term it leaves. Each is read through a point interval at what
/// it is bound to, a scheme as a plain type, so a projection over a bound level reads as its piece,
/// or as its own end where the binding lacks one. Substitution commutes with the binding, so this
/// is no judgement.
pub fn rebound(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    ty: DeclaredType<Parametric>,
    binds: &dyn Binds,
) -> Closed {
    if types.concrete_declared(ty).is_some() {
        return Closed::Same;
    }
    #[cfg(test)]
    REWRITTEN.with(|count| count.set(count.get() + 1));
    let mut changed = false;
    let read = read_through(types, scratch, ty, Side::Above, &mut |variable| {
        let written = bound_variable(types, scratch, variable, binds)?;
        changed = true;
        Some(Interval::point(written))
    });
    match (changed, types.concrete_declared(read)) {
        (false, _) => Closed::Same,
        (true, Some(closed)) => Closed::Type(closed),
        (true, None) => Closed::Partial(read),
    }
}

#[cfg(test)]
thread_local! {
    /// How many types over names a binding was written into ([`rebound`]).
    pub static REWRITTEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What `binds` writes in for `variable`: a bound level's closed type, a derived name's term
/// handed again with the binding written in, or the type a bound module binder gives a path
/// class's variable. `None` where it writes nothing.
fn bound_variable(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    variable: Variable,
    binds: &dyn Binds,
) -> Option<Parametric> {
    if let Some(written) = binds.written(types, variable) {
        return Some(written);
    }
    match variable {
        Variable::Lexical { level, .. } => binds.level(types, level).map(Parametric::from),
        Variable::Derived { term, .. } => bound_derived(types, scratch, term, binds),
        Variable::Path { class, name, bound } => {
            let resolved = binds.class(types, scratch, class)?;
            Some(path_bound(types, resolved, name, bound))
        }
        _ => None,
    }
}

/// The type `resolved`, what a binding makes a path variable named `name` with bound `bound`,
/// writes in: its closed type, or the variable of the class it renames it to.
fn path_bound(
    types: &Chain<'_, '_, '_, '_>,
    resolved: Resolved,
    name: crate::symbols::TypeSymbol,
    bound: KType,
) -> Parametric {
    match resolved {
        Resolved::Closed(closed) => closed.into(),
        Resolved::Over(over) => over,
        Resolved::Class(class) => types.path_variable(class, name, bound),
    }
}

/// What `binds` gives the derived name `id`: its term, with the binding written in, handed again.
/// `None` where no table `binds` reads holds the term, or the binding writes nothing into it.
/// A binding that keeps answers ([`Binds::bound_kept`]) works each name out once.
fn bound_derived(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    id: DerivedId,
    binds: &dyn Binds,
) -> Option<Parametric> {
    // A name whose term is not held yet keeps nothing, so a later read finds its term.
    let term = binds.term(id)?;
    if let Some(kept) = binds.bound_kept(id) {
        return kept;
    }
    let bound = term_bound(types, scratch, term, binds);
    binds.keep_bound(id, bound);
    bound
}

/// What `binds` gives a derived name whose term is `term` ([`bound_derived`]).
fn term_bound(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    term: DerivedTerm<'_>,
    binds: &dyn Binds,
) -> Option<Parametric> {
    let (written, changed) = term.substituted(types, scratch, binds);
    // A carried name is the one type a binding closes both its ends to, else the type the binding
    // binds its binder to, else its bound written over. A union parameter is given no member, so
    // once its ends close it reads as the declared union types it: its lower end.
    if let DerivedTerm::Carried(carried) = written {
        let ends = carried.ends();
        let closed = |end| types.concrete(end).is_some();
        let (closed, given) = (
            closed(ends.lower) && closed(ends.upper),
            binds.carried(carried.binder()),
        );
        match given {
            _ if closed && spelled_point(ends).is_some() => return Some(ends.upper),
            Some(given) => return Some(given.into()),
            None if closed && carried.holds() != Holds::Module => {
                return Some(ends.lower);
            }
            None => {}
        }
    }
    let term = written;
    if !changed {
        return None;
    }
    if let DerivedTerm::Decided {
        decision: Decider::Answer(question),
        arms,
    } = term
    {
        let rigid = &mut |question: &Question<'_>| binds.rigid(types, scratch, question);
        return (decided_arm(&question, arms, rigid)).or_else(|| binds.name(types, scratch, term));
    }
    handed(types, scratch, term, &mut |term| {
        binds.name(types, scratch, term).ok_or(())
    })
    .ok()
    .flatten()
}

/// The free lexical and path variables and derived names `ty` holds, each once: what a mark reads
/// off a type.
pub fn free_variables<'x>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    ty: DeclaredType<Parametric>,
) -> BumpVec<'x, Variable> {
    let body = match ty {
        DeclaredType::Type(ty) => ty,
        DeclaredType::Scheme(scheme) => {
            let group = DeclaredType::<Parametric>::Scheme(scheme).view(types).group;
            crate::type_lattice::instantiate_quantified(types, scratch, scheme, group.bounds)
        }
    };
    let mut found = BumpVec::new_in(scratch);
    if types.concrete(body).is_some() {
        return found;
    }
    read_through(types, scratch, body, Side::Above, &mut |variable| {
        if matches!(
            variable,
            Variable::Lexical { .. } | Variable::Path { .. } | Variable::Derived { .. }
        ) && !found.contains(&variable)
        {
            found.push(variable);
        }
        None
    });
    found
}
