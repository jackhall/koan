//! A text built as it is asked: the toy described on demand, the laws of asking, and the cases.
//!
//! [`Described`] describes a drawn [`ToyText`] through the builder: every name is minted by
//! [`Text::later`], and a name's description lays its bounds and the edges that type it, laying a
//! question the first time a name it types is described. Each step of a question's plan is asked
//! through the builder ([`Mode::asks`]) or kept, and a step answered early becomes a fixed span
//! of the answer function, [`Planned`]. A question with every step answered keeps nothing, and its
//! taken arm's edges are laid on its site. A drawn order of first asks drives the build.
//!
//! The laws build one text three ways: asking and narrowing (early), keeping and narrowing, and
//! keeping without narrowing (late). An answer given early is the one the late graph's answer
//! function gets under every drawn binding of the site names; two orders of first asks give one
//! graph; and narrowing refines what the late graph gives. The texts' `Which` steps ask `Fits`, a
//! probe of bounds ([`fitting`]).

use bumpstorage::Bump;
use proptest::prelude::*;

use super::bounds::{drawn_for, holds, narrows};
use super::case_share;
use super::harness::{Kept, Lent};
use super::toy::{
    Draw, Probe, Span, Step, Term, Toy, ToyAnswer, ToyEdge, ToyOn, ToyQuestion, ToySource, ToyText,
    Verdict, fitting, mentioned, raw, site, toy_text, wide, written_back,
};
use crate::{
    Answers, AnswersId, BodyId, Bounds, Describe, Doors, EdgeId, End, Graph, Known, LayError,
    NameId, NodeId, QuestionId, Site, Text,
};

fn config() -> ProptestConfig {
    ProptestConfig {
        cases: case_share(1, 2),
        ..ProptestConfig::default()
    }
}

/// How a build writes its asks: `asks` asks each through the builder, where otherwise it keeps
/// each; `narrows` gives the builder back what a closed recursion is evaluated to.
#[derive(Copy, Clone, Debug)]
pub(super) struct Mode {
    pub(super) asks: bool,
    pub(super) narrows: bool,
}

const EARLY: Mode = Mode {
    asks: true,
    narrows: true,
};
const NARROWED: Mode = Mode {
    asks: false,
    narrows: true,
};
const LATE: Mode = Mode {
    asks: false,
    narrows: false,
};

/// A plan step as written: kept as an ask, given a span early, or skipped, since the step
/// before it was given nothing.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Written {
    Kept,
    Given(Span),
    Skipped,
}

/// A kept question as the answer function walks it: its toy question, its plan with each step as
/// written, and its arm count.
type Plan = (usize, Vec<(Step, Written)>, u32);

/// What every node answers under a binding, and the content of every answered name.
type Everything = (Vec<Vec<Option<Span>>>, Vec<(NameId, Known<Term>)>);

/// The answer function over a described text: per question kept, its plan; and every ask it
/// made, by question and step.
#[derive(Default)]
pub(super) struct Planned {
    plans: Vec<Plan>,
    pub(super) made: Vec<(QuestionId, usize, Span)>,
}

/// The toy's plan walked over steps as written, `ask` making a kept step's ask: what
/// [`ToyAnswers`](super::toy::ToyAnswers) answers.
fn walk(plan: &[(Step, Written)], arms: u32, mut ask: impl FnMut(usize, &Step) -> Span) -> Verdict {
    let mut total = Span::exact(0);
    let mut previous: Option<Span> = None;
    for (index, (step, written)) in plan.iter().enumerate() {
        let mut asked = || match written {
            Written::Given(span) => *span,
            Written::Kept => ask(index, step),
            Written::Skipped => unreachable!("a skipped step follows one given nothing"),
        };
        let added = match previous {
            Some(before) if step.guarded && before.hi == 0 => Span::exact(0),
            Some(before) if step.guarded && before.lo == 0 => Span {
                lo: 0,
                hi: asked().hi,
            },
            _ => asked(),
        };
        total = total.plus(added);
        previous = Some(added);
    }
    let arm = (arms > 0 && total.lo == total.hi).then(|| total.lo % arms);
    Verdict {
        span: total,
        arm,
        arms,
    }
}

impl Answers<Toy> for Planned {
    fn answer(&mut self, question: QuestionId, doors: &mut Doors<'_, Toy>) -> Verdict {
        let Planned { plans, made } = self;
        let (_, plan, arms) = &plans[question.index()];
        walk(plan, *arms, |index, step| {
            let span = doors.ask(&step.names, step.probe);
            made.push((question, index, span));
            span
        })
    }
}

/// How the asks of one build fell out: given early, kept where a name was not closed, and kept
/// where every name was closed but its bounds left the answer undecided.
#[derive(Copy, Clone, Default, Debug)]
pub(super) struct Tally {
    pub(super) given: usize,
    pub(super) kept_unclosed: usize,
    pub(super) kept_undecided: usize,
    pub(super) narrowed: usize,
}

/// What was laid of a toy question: the question kept, or nothing, every ask answered.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(super) enum Laid {
    Kept(QuestionId),
    Answered,
}

/// The toy's describer: [`ToyText`] described on demand through the builder.
pub(super) struct Described<'t> {
    toy: &'t ToyText,
    mode: Mode,
    pub(super) answers: Planned,
    /// Per toy question, what was laid of it, once it was.
    pub(super) questions: Vec<Option<Laid>>,
    /// Per toy question, each step of its plan as written.
    pub(super) written: Vec<Vec<Written>>,
    /// Per toy call, the call laid.
    pub(super) calls: Vec<Option<EdgeId>>,
    /// Per toy `AnswersName` edge, whether it was laid or dropped, and the edge laid.
    typed: Vec<bool>,
    pub(super) typing: Vec<Option<AnswersId>>,
    pub(super) tally: Tally,
    /// The toy questions being written, each beside its draft.
    drafting: Vec<(usize, crate::DraftId)>,
    /// The names of each component the builder closed.
    pub(super) closings: Vec<Vec<NameId>>,
}

impl<'t> Described<'t> {
    fn new(toy: &'t ToyText, mode: Mode) -> Self {
        Self {
            toy,
            mode,
            answers: Planned::default(),
            questions: vec![None; toy.questions.len()],
            written: vec![Vec::new(); toy.questions.len()],
            calls: vec![None; toy.edges.len()],
            typed: vec![false; toy.answers.len()],
            typing: vec![None; toy.answers.len()],
            tally: Tally::default(),
            drafting: Vec::new(),
            closings: Vec::new(),
        }
    }

    /// Asks or keeps `asked` of `names` for `draft`, counted.
    fn asking(
        &mut self,
        text: &mut Text<Toy>,
        draft: &mut crate::Draft<Toy>,
        names: &[NameId],
        asked: Probe,
    ) -> Option<Span> {
        if !self.mode.asks {
            text.keep(draft, names, asked);
            return None;
        }
        let given = text.ask(self, draft, names, asked);
        match given {
            Some(_) => self.tally.given += 1,
            None if names.iter().all(|&name| text.closed(name)) => self.tally.kept_undecided += 1,
            None => self.tally.kept_unclosed += 1,
        }
        given
    }

    /// Lays toy question `question` where it is not yet laid: asks each step, then the question
    /// with every edge on its arms, or, where every ask was answered and no name its arms type is
    /// bounded over a name, its taken arm's edges on its site.
    fn question(&mut self, text: &mut Text<Toy>, question: usize) {
        if self.questions[question].is_some() {
            return;
        }
        // A name this question types, needed by one of its own asks, waits on it.
        if self.drafting.iter().any(|(held, _)| *held == question) {
            return;
        }
        let ToyQuestion {
            site: at,
            reads,
            plan,
            arms,
        } = &self.toy.questions[question];
        let (at, arms) = (site(*at), *arms);
        let mut draft = text.asking(at, arms);
        self.drafting.push((question, draft.id()));
        let mut written = Vec::with_capacity(plan.len());
        // What the step before added, where it is known: `None` before the first step.
        let mut previous: Option<Option<Span>> = None;
        for step in plan {
            if step.guarded && matches!(previous, Some(Some(before)) if before.hi == 0) {
                written.push(Written::Skipped);
                previous = Some(Some(Span::exact(0)));
                continue;
            }
            let given = self.asking(text, &mut draft, &step.names, step.probe);
            written.push(given.map_or(Written::Kept, Written::Given));
            previous = Some(match previous {
                Some(Some(before)) if step.guarded && before.lo == 0 => {
                    given.map(|span| Span { lo: 0, hi: span.hi })
                }
                Some(None) if step.guarded => None,
                _ => given,
            });
        }
        // A read no step reads keeps a `Depth` ask the plan never makes, as the toy's own does.
        for &read in reads {
            let read = NameId::new(read);
            if !plan.iter().any(|step| step.names.contains(&read)) {
                self.asking(text, &mut draft, &[read], Probe::Depth);
            }
        }
        self.drafting.pop();
        let steps: Vec<(Step, Written)> =
            plan.iter().cloned().zip(written.iter().copied()).collect();
        self.written[question] = written;
        let on_arm = |on: ToyOn, arm: Option<u32>| matches!(on, ToyOn::Arm { question: held, arm: on } if held == question && arm.is_none_or(|arm| arm == on));
        match text.question(draft) {
            Some(id) => {
                assert_eq!(
                    self.answers.plans.len(),
                    id.index(),
                    "questions are kept in order"
                );
                self.answers.plans.push((question, steps, arms));
                self.questions[question] = Some(Laid::Kept(id));
                for (index, edge) in self.toy.edges.iter().enumerate() {
                    if let ToyOn::Arm { arm, .. } = edge.on
                        && edge.onto.is_none()
                        && on_arm(edge.on, None)
                    {
                        let mapping = mapped(edge);
                        let call = text.passes(id, arm, BodyId::new(edge.callee), mapping);
                        self.calls[index] = Some(call);
                    }
                }
                for (index, answer) in self.toy.answers.iter().enumerate() {
                    let typed = NameId::new(answer.name);
                    let edge = match answer.source {
                        ToySource::Arm {
                            question: held,
                            arm,
                            content,
                        } if held == question => text.answers(id, arm, typed, content),
                        ToySource::Call { edge, takes }
                            if on_arm(self.toy.edges[edge].on, None) =>
                        {
                            let call = self.calls[edge].expect("a call on the arm is laid");
                            text.answers_through(call, typed, NameId::new(takes))
                        }
                        _ => continue,
                    };
                    self.typed[index] = true;
                    self.typing[index] = Some(edge);
                }
            }
            None => {
                self.questions[question] = Some(Laid::Answered);
                let taken = walk(&steps, arms, |_, _| unreachable!("every step is given")).arm;
                for (index, edge) in self.toy.edges.iter().enumerate() {
                    if edge.onto.is_none() && on_arm(edge.on, taken) && taken.is_some() {
                        let mapping = mapped(edge);
                        self.calls[index] =
                            Some(text.passes_at(at, BodyId::new(edge.callee), mapping));
                    }
                }
                for (index, answer) in self.toy.answers.iter().enumerate() {
                    let typed = NameId::new(answer.name);
                    let edge = match answer.source {
                        ToySource::Arm {
                            question: held,
                            arm,
                            content,
                        } if held == question => {
                            self.typed[index] = true;
                            if Some(arm) != taken {
                                continue;
                            }
                            text.answers_at(at, typed, content)
                        }
                        ToySource::Call { edge, takes }
                            if on_arm(self.toy.edges[edge].on, None) =>
                        {
                            self.typed[index] = true;
                            let Some(call) = self.calls[edge] else {
                                continue;
                            };
                            text.answers_through(call, typed, NameId::new(takes))
                        }
                        _ => continue,
                    };
                    self.typing[index] = Some(edge);
                }
            }
        }
    }

    /// Lays toy call `edge` on a site, where it is not yet laid.
    fn call(&mut self, text: &mut Text<Toy>, edge: usize) {
        let ToyEdge {
            on, callee, onto, ..
        } = &self.toy.edges[edge];
        if let (ToyOn::Site(at), None, None) = (on, onto, self.calls[edge]) {
            let mapping = mapped(&self.toy.edges[edge]);
            self.calls[edge] = Some(text.passes_at(site(*at), BodyId::new(*callee), mapping));
        }
    }

    /// Lays toy `AnswersName` edge `answer`, where it is not yet laid: its question, or its call
    /// and the edge through it, or its term on a site.
    fn type_by(&mut self, text: &mut Text<Toy>, answer: usize) {
        if self.typed[answer] {
            return;
        }
        let ToyAnswer {
            name: typed,
            source,
        } = &self.toy.answers[answer];
        let typed = NameId::new(*typed);
        match *source {
            ToySource::Arm { question, .. } => self.question(text, question),
            ToySource::Call { edge, takes } => match self.toy.edges[edge].on {
                ToyOn::Arm { question, .. } => self.question(text, question),
                ToyOn::Site(_) => {
                    self.call(text, edge);
                    let call = self.calls[edge].expect("a call on a site is laid");
                    self.typed[answer] = true;
                    self.typing[answer] =
                        Some(text.answers_through(call, typed, NameId::new(takes)));
                }
            },
            ToySource::Site { site: at, content } => {
                self.typed[answer] = true;
                self.typing[answer] = Some(text.answers_at(site(at), typed, content));
            }
        }
    }
}

/// `edge`'s mapping, over the crate's names.
fn mapped(edge: &ToyEdge) -> Vec<(NameId, Term)> {
    (edge.mapping.iter())
        .map(|&(name, term)| (NameId::new(name), term))
        .collect()
}

impl Describe<Toy> for Described<'_> {
    type Answers = Planned;

    fn reading(&mut self) -> (&Toy, &Toy, &mut Planned) {
        (&Toy, &Toy, &mut self.answers)
    }

    fn describe(&mut self, text: &mut Text<Toy>, name: NameId) {
        let index = name.index();
        let bounds = self.toy.bounds.get(index).copied().unwrap_or_else(wide);
        if let Some(&at) = self.toy.names.get(index) {
            text.describe_site(name, site(at), bounds);
            return;
        }
        text.describe_answered(name, bounds);
        // Typed by an arm of a question being written, it is typed once that question is.
        let drafted = (self.toy.answers.iter())
            .filter(|answer| answer.name == index)
            .filter_map(|answer| match answer.source {
                ToySource::Arm { question, .. } => Some(question),
                ToySource::Call { edge, .. } => match self.toy.edges[edge].on {
                    ToyOn::Arm { question, .. } => Some(question),
                    ToyOn::Site(_) => None,
                },
                ToySource::Site { .. } => None,
            })
            .find_map(|question| {
                (self.drafting.iter())
                    .find_map(|&(held, draft)| (held == question).then_some(draft))
            });
        if let Some(draft) = drafted {
            text.awaits(name, draft);
        }
        for answer in 0..self.toy.answers.len() {
            if self.toy.answers[answer].name == index {
                self.type_by(text, answer);
            }
        }
    }

    fn describe_body(&mut self, text: &mut Text<Toy>, body: BodyId) {
        let at_body = |at| site(at).body() == body;
        for question in 0..self.toy.questions.len() {
            if at_body(self.toy.questions[question].site) {
                self.question(text, question);
            }
        }
        for edge in 0..self.toy.edges.len() {
            if matches!(self.toy.edges[edge].on, ToyOn::Site(at) if at_body(at)) {
                self.call(text, edge);
            }
        }
        for answer in 0..self.toy.answers.len() {
            let here = match self.toy.answers[answer].source {
                ToySource::Site { site: at, .. } => at_body(at),
                ToySource::Call { edge, .. } => {
                    matches!(self.toy.edges[edge].on, ToyOn::Site(at) if at_body(at))
                }
                ToySource::Arm { .. } => false,
            };
            if here {
                self.type_by(text, answer);
            }
        }
    }

    fn narrowed(&mut self, _: NameId, known: Known<Term>) -> Option<Bounds<Term>> {
        if !self.mode.narrows {
            return None;
        }
        let sites = self.toy.names.len();
        let keep = |name: NameId| name.index() < sites;
        let bounds = match known {
            Known::Content(content) => Bounds::point(content),
            Known::Between { bounds, .. } => bounds,
            Known::Nothing => return None,
        };
        self.tally.narrowed += 1;
        Some(Bounds {
            lower: written_back(bounds.lower, &keep, End::Lower),
            upper: written_back(bounds.upper, &keep, End::Upper),
        })
    }
}

/// `toy` described in `mode`, its names first asked for in `order`, then every other name, then
/// its questions and calls that type no name, then finished: the graph with its describer, or `None` where the growth
/// check refuses it.
pub(super) fn described<'t, 'l>(
    toy: &'t ToyText,
    mode: Mode,
    order: &[usize],
    lent: &'l Lent,
) -> Option<(Graph<'l, Toy>, Described<'t>)> {
    let mut text = Text::new();
    for (index, &(encloser, statements)) in toy.bodies.iter().enumerate() {
        let body = match index {
            0 => text.root(),
            _ => text.body(BodyId::new(encloser)),
        };
        for _ in 0..statements {
            text.statement(body);
        }
    }
    for _ in 0..toy.names.len() + toy.answered {
        text.later();
    }
    let mut describer = Described::new(toy, mode);
    for (index, edge) in toy.edges.iter().enumerate() {
        if let Some(at) = edge.onto {
            describer.calls[index] = Some(text.arrives(site(at), mapped(edge)));
        }
    }
    for &body in &toy.open_callers {
        text.open_caller(BodyId::new(body));
    }
    for &first in order
        .iter()
        .chain(&(0..toy.names.len() + toy.answered).collect::<Vec<_>>())
    {
        text.describe(&mut describer, NameId::new(first));
    }
    for question in 0..toy.questions.len() {
        describer.question(&mut text, question);
    }
    for edge in 0..toy.edges.len() {
        describer.call(&mut text, edge);
    }
    // Every name is described by now, so finishing closes nothing more.
    describer.closings = text.closings.clone();
    match text.finish_described(&mut describer, &lent.graph, &lent.scratch) {
        Ok(graph) => Some((graph, describer)),
        Err(LayError::Grows { .. }) => None,
        Err(malformed) => panic!("a described text is malformed: {malformed}"),
    }
}

/// An order of first asks over `toy`'s names: a drawn shuffle of some of them.
fn drawn_order(draw: &mut Draw, toy: &ToyText) -> Vec<usize> {
    let mut names: Vec<usize> = (0..toy.names.len() + toy.answered).collect();
    for index in (1..names.len()).rev() {
        names.swap(index, draw.pick(index + 1));
    }
    names.truncate(draw.pick(names.len() + 1));
    names
}

/// Rewrites each answered name's bounds over only the site names every edge typing it mentions:
/// an ask answered early reads nothing, so no bound may lean on what only it reads.
fn lean_on_edges(toy: &mut ToyText) {
    let sites = toy.names.len();
    for name in sites..sites + toy.answered {
        let mut kept: Option<Vec<usize>> = None;
        for answer in toy.answers.iter().filter(|answer| answer.name == name) {
            let mentions: Vec<usize> = match answer.source {
                ToySource::Arm { content, .. } | ToySource::Site { content, .. } => {
                    mentioned(content)
                }
                ToySource::Call { edge, .. } => (toy.edges[edge].mapping.iter())
                    .flat_map(|&(_, term)| mentioned(term))
                    .collect(),
            };
            let mentions = mentions.into_iter().filter(|&read| read < sites);
            kept = Some(match kept {
                None => mentions.collect(),
                Some(kept) => {
                    let mentions: Vec<usize> = mentions.collect();
                    kept.into_iter()
                        .filter(|read| mentions.contains(read))
                        .collect()
                }
            });
        }
        let keep = |read: NameId| {
            kept.as_ref()
                .is_some_and(|kept| kept.contains(&read.index()))
        };
        let bounds = toy.bounds[name];
        toy.bounds[name] = Bounds {
            lower: written_back(bounds.lower, &keep, End::Lower),
            upper: written_back(bounds.upper, &keep, End::Upper),
        };
    }
}

/// A drawn text with its `Which` steps asking `Fits`, and two orders of first asks.
fn drawn_text(raw: Vec<u32>) -> (ToyText, Vec<usize>, Vec<usize>, Draw) {
    let mut draw = Draw::new(raw);
    let mut toy = toy_text(&mut draw, false);
    fitting(&mut draw.split(64), &mut toy);
    lean_on_edges(&mut toy);
    let first = drawn_order(&mut draw.split(64), &toy);
    let second = drawn_order(&mut draw.split(64), &toy);
    (toy, first, second, draw)
}

/// What `graph`, described by `described`, lays, each question, call and `AnswersName` edge told
/// by the toy's index: each node's site, names, owned questions and calls; each question's
/// asks, owner and branches; each call's owner; each name's site and declared bounds; and each
/// plan step as written.
fn fingerprint(graph: &Graph<'_, Toy>, described: &Described<'_>) -> String {
    let toy_question = |id: QuestionId| {
        (described.questions.iter())
            .position(|laid| *laid == Some(Laid::Kept(id)))
            .expect("a kept question")
    };
    let toy_call = |id: EdgeId| {
        (described.calls.iter())
            .position(|laid| *laid == Some(id))
            .expect("a laid call")
    };
    let toy_answer = |id: AnswersId| {
        (described.typing.iter())
            .position(|laid| *laid == Some(id))
            .expect("a laid edge")
    };
    let site_of = |node: NodeId| graph.node(node).site();
    let mut out = Vec::new();
    for node in graph.nodes() {
        let mut owns: Vec<usize> = node.owns().iter().map(|&id| toy_question(id)).collect();
        let mut follows: Vec<usize> = node.follows().iter().map(|&id| toy_call(id)).collect();
        owns.sort_unstable();
        follows.sort_unstable();
        let after = node.binds_after().map(|after| site_of(after.earlier()));
        out.push(format!(
            "node {:?} {:?} {:?} owns {owns:?} follows {follows:?} after {after:?}",
            node.site(),
            node.names(),
            node.answered()
        ));
    }
    for (index, laid) in described.questions.iter().enumerate() {
        let Some(Laid::Kept(id)) = laid else {
            out.push(format!("question {index} {laid:?}"));
            continue;
        };
        let question = graph.question(*id);
        let mut reads = question.reads().to_vec();
        reads.sort_unstable();
        let mut asks: Vec<String> = (question.asks().iter())
            .map(|ask| format!("{:?} {:?}", ask.names(), ask.question()))
            .collect();
        asks.sort_unstable();
        let branches: Vec<(Vec<usize>, Vec<usize>)> = (question.branches().iter())
            .map(|branch| {
                let mut follows: Vec<usize> =
                    branch.follows().iter().map(|&id| toy_call(id)).collect();
                let mut binds: Vec<usize> =
                    branch.binds().iter().map(|&id| toy_answer(id)).collect();
                follows.sort_unstable();
                binds.sort_unstable();
                (follows, binds)
            })
            .collect();
        out.push(format!(
            "question {index} reads {reads:?} asks {asks:?} owner {:?} branches {branches:?}",
            site_of(question.owner())
        ));
    }
    for (index, laid) in described.calls.iter().enumerate() {
        if let Some(id) = laid {
            out.push(format!(
                "call {index} owner {:?}",
                site_of(graph.edge(*id).owner())
            ));
        }
    }
    for index in 0..described.toy.names.len() + described.toy.answered {
        let name = NameId::new(index);
        out.push(format!(
            "name {index} at {:?} bounds {:?} narrowed {:?}",
            graph.name_site(name),
            graph.declared(name),
            graph.narrowed(name)
        ));
    }
    out.push(format!("written {:?}", described.written));
    out.join("\n")
}

/// A binding the text can give: node by node, an earlier node's first, each of its site names
/// drawn (`share` of them) within its bounds under what is bound so far, then each of its
/// answered names typed as `graph` types it; then every site name no node binds.
fn text_given(
    draw: &mut Draw,
    graph: &Graph<'_, Toy>,
    answers: &mut Planned,
    sites: usize,
    share: (usize, usize),
) -> crate::Binding<Toy> {
    let bump = Bump::new();
    let mut kept = Kept::new(graph, &bump);
    let mut given = crate::Binding::new();
    let mut drawn = vec![false; sites];
    let mut draw_at = |draw: &mut Draw, given: &mut crate::Binding<Toy>, at: Option<Site>| {
        for (index, drawn) in drawn.iter_mut().enumerate() {
            let name = NameId::new(index);
            if !*drawn && at.is_none_or(|at| graph.name_site(name) == at) {
                *drawn = true;
                if draw.chance(share.0, share.1) {
                    let content = drawn_for(draw, graph, name, given);
                    given.bind(name, content);
                }
            }
        }
    };
    for node in earliest_first(graph) {
        draw_at(draw, &mut given, Some(graph.node(node).site()));
        for &name in graph.node(node).answered() {
            let known = (kept.bound).content(kept.resting, node, &given, name, &Toy, answers);
            given.know(name, known);
        }
    }
    draw_at(draw, &mut given, None);
    given
}

/// `graph`'s nodes, each after every node it binds after.
fn earliest_first(graph: &Graph<'_, Toy>) -> Vec<NodeId> {
    let depth = |mut node: NodeId| {
        let mut depth = 0;
        while let Some(after) = graph.node(node).binds_after() {
            node = after.earlier();
            depth += 1;
        }
        depth
    };
    let mut nodes: Vec<NodeId> = (0..graph.nodes().len()).map(NodeId::new).collect();
    nodes.sort_by_key(|&node| depth(node));
    nodes
}

/// `binding`'s first `sites` names, the site names, with each answered name typed as `graph`
/// types it, node by node as [`text_given`] types them.
fn retyped(
    graph: &Graph<'_, Toy>,
    answers: &mut Planned,
    binding: &crate::Binding<Toy>,
    sites: usize,
) -> crate::Binding<Toy> {
    let bump = Bump::new();
    let mut kept = Kept::new(graph, &bump);
    let mut given = binding.filtered(|name| name.index() < sites);
    for node in earliest_first(graph) {
        for &name in graph.node(node).answered() {
            let known = (kept.bound).content(kept.resting, node, &given, name, &Toy, answers);
            given.know(name, known);
        }
    }
    given
}

/// The answers of every node of `graph` under `binding`, and the content of every answered name.
fn everything(
    graph: &Graph<'_, Toy>,
    answers: &mut Planned,
    binding: &crate::Binding<Toy>,
) -> Everything {
    let bump = Bump::new();
    let mut kept = Kept::new(graph, &bump);
    let mut given = Vec::new();
    let mut contents = Vec::new();
    for node in 0..graph.nodes().len() {
        let node = NodeId::new(node);
        let read = kept.answers(node, binding, answers);
        given.push(
            read.into_iter()
                .map(|answer| answer.map(|verdict| verdict.span))
                .collect(),
        );
        for &name in graph.node(node).answered() {
            let known = (kept.bound).content(kept.resting, node, binding, name, &Toy, answers);
            contents.push((name, known));
        }
    }
    (given, contents)
}

proptest! {
    #![proptest_config(config())]

    /// Asked early is asked late: under every binding the text can give, its site names drawn and
    /// its answered names typed as the graph types them, each ask that the answer function of the
    /// graph that keeps every ask and narrows makes, of a step the early build answered, gets the
    /// early span.
    #[test]
    fn asked_early_is_asked_late(raw in raw()) {
        let (toy, order, _, mut draw) = drawn_text(raw);
        let lent = Lent::default();
        let Some((late_graph, mut late)) = described(&toy, NARROWED, &order, &lent) else { return Ok(()) };
        let lent_two = Lent::default();
        let (_, early) = described(&toy, EARLY, &order, &lent_two).expect("the early build lays where the late one does");
        let sites = toy.names.len();
        for share in [(1, 1), (1, 2), (0, 1)] {
            let binding = text_given(&mut draw, &late_graph, &mut late.answers, sites, share);
            late.answers.made.clear();
            everything(&late_graph, &mut late.answers, &binding);
            for &(question, step, span) in &late.answers.made {
                let toy_question = late.answers.plans[question.index()].0;
                if let Written::Given(given) = early.written[toy_question][step] {
                    prop_assert_eq!(span, given, "question {} step {} under {:?}", toy_question, step, binding);
                }
            }
        }
    }

    /// Closing holds the knots: built early or late, every answered name of a text component of
    /// the finished graph lies in one component the builder closed.
    #[test]
    fn closing_holds_the_knots(raw in raw()) {
        let (toy, order, _, _) = drawn_text(raw);
        for mode in [EARLY, LATE] {
            let lent = Lent::default();
            let Some((graph, described)) = described(&toy, mode, &order, &lent) else { return Ok(()) };
            if let Err(spans) = knots_closed(&graph, &described.closings) {
                prop_assert!(false, "{mode:?}: {spans}\n{toy:?}");
            }
        }
    }

    /// The order of asking does not matter: two orders of first asks give one graph.
    #[test]
    fn the_order_of_asking_does_not_matter(raw in raw()) {
        let (toy, first, second, _) = drawn_text(raw);
        let lent = Lent::default();
        let Some((graph, described_first)) = described(&toy, EARLY, &first, &lent) else { return Ok(()) };
        let lent_two = Lent::default();
        let (other, described_second) = described(&toy, EARLY, &second, &lent_two).expect("one text lays in every order");
        prop_assert_eq!(fingerprint(&graph, &described_first), fingerprint(&other, &described_second));
    }

    /// Narrowing refines: with the asks kept, under every binding of the site names the text can
    /// give, each graph typing its own answered names, the graph whose closed recursions were
    /// narrowed answers within what the one without gives, and types each answered name within it.
    #[test]
    fn narrowing_refines(raw in raw()) {
        let (toy, order, _, mut draw) = drawn_text(raw);
        let lent = Lent::default();
        let Some((late_graph, mut late)) = described(&toy, LATE, &order, &lent) else { return Ok(()) };
        let lent_two = Lent::default();
        let (narrowed_graph, mut narrowed) = described(&toy, NARROWED, &order, &lent_two).expect("narrowing lays where the late build does");
        let sites = toy.names.len();
        for share in [(1, 1), (1, 2), (0, 1)] {
            let binding = text_given(&mut draw, &late_graph, &mut late.answers, sites, share);
            let (late_answers, late_contents) = everything(&late_graph, &mut late.answers, &binding);
            let typed = retyped(&narrowed_graph, &mut narrowed.answers, &binding, sites);
            let (answers, contents) = everything(&narrowed_graph, &mut narrowed.answers, &typed);
            for (node, (wider, narrower)) in late_answers.iter().zip(&answers).enumerate() {
                for (wider, narrower) in wider.iter().zip(narrower) {
                    prop_assert!(holds(*wider, *narrower), "node {node}: {narrower:?} outside {wider:?}");
                }
            }
            for ((name, wider), (_, narrower)) in late_contents.iter().zip(&contents) {
                prop_assert!(
                    narrows(*wider, *narrower),
                    "{name:?}: {narrower:?} outside {wider:?}; declared {:?} narrowed to {:?} under {binding:?}\n{toy:?}",
                    late_graph.declared(*name),
                    narrowed_graph.declared(*name)
                );
            }
        }
    }
}

/// Where closing holds the knots: every answered name of one text component of `graph` lies in
/// one component of `closings`. `Err` names the first text component that spans two, or holds a
/// name no component closed.
fn knots_closed(graph: &Graph<'_, Toy>, closings: &[Vec<NameId>]) -> Result<(), String> {
    let closed_in = |name: NameId| closings.iter().position(|closed| closed.contains(&name));
    let mut seen: Vec<(crate::ComponentId, Option<usize>, NameId)> = Vec::new();
    // An answered name no edge types has no arc, so it lies in no text component.
    for typing in graph.answers_edges() {
        let name = typing.name();
        let Some(component) = graph.name_component(name) else {
            continue;
        };
        let closing = closed_in(name);
        if closing.is_none() {
            return Err(format!(
                "{name:?} of {component:?} lies in no closed component"
            ));
        }
        match seen.iter().find(|(held, ..)| *held == component) {
            Some(&(_, other, first)) if other != closing => {
                return Err(format!(
                    "{component:?} holds {first:?} and {name:?}, closed apart"
                ));
            }
            Some(_) => {}
            None => seen.push((component, closing, name)),
        }
    }
    Ok(())
}

/// Whether some text component of `graph` holds a name typed through a call that enters its
/// callee.
fn knots_enter(graph: &Graph<'_, Toy>) -> bool {
    (graph.answers_edges().iter()).any(|typing| match *typing.source() {
        crate::Source::Call { edge, takes } => {
            graph.name_component(typing.name()).is_some() && graph.enters(edge, takes)
        }
        _ => false,
    })
}

/// The generators make each way an ask falls out often enough to matter, and narrow.
#[test]
fn asking_bites() {
    let mut totals = Tally::default();
    // The texts whose knots can hold a take that enters its callee.
    let mut entering = 0;
    let mut runner = proptest::test_runner::TestRunner::deterministic();
    for _ in 0..256 {
        use proptest::strategy::ValueTree;
        let raw = raw().new_tree(&mut runner).expect("a tree").current();
        let (toy, order, _, _) = drawn_text(raw);
        let lent = Lent::default();
        if let Some((graph, described)) = described(&toy, EARLY, &order, &lent) {
            entering += usize::from(knots_enter(&graph));
            let Tally {
                given,
                kept_unclosed,
                kept_undecided,
                narrowed,
            } = described.tally;
            totals.given += given;
            totals.kept_unclosed += kept_unclosed;
            totals.kept_undecided += kept_undecided;
            totals.narrowed += narrowed;
        }
    }
    let Tally {
        given,
        kept_unclosed,
        kept_undecided,
        narrowed,
    } = totals;
    for (what, count, floor) in [
        ("answered early", given, 64),
        ("kept for a name not closed", kept_unclosed, 16),
        ("kept as undecided", kept_undecided, 64),
        ("narrowed", narrowed, 16),
        ("knotted through an entering take", entering, 64),
    ] {
        assert!(count >= floor, "{what}: {count} below {floor} ({totals:?})");
    }
}
