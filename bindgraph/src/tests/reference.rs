//! The reference evaluation the laws compare [`Bound`](crate::Bound) against. It shares no code
//! with [evaluate.rs](../bound/evaluate.rs) and runs no stack: it keeps a table of evaluations,
//! each answered name and question starting unknown, and repeats two steps until nothing is
//! unknown.
//!
//! 1. **Compute** every question whose reads are all known, and every name whose needs are all
//!    known, entering callees as the bindings they pass become known, but none through a call
//!    binding a name with no content. A question reading a name with no content has no answer. A name whose deciding
//!    question is unknown needs only that question; one typed through a call that enters its
//!    callee needs the caller's names the call passes, then the callee's taken name, and one that
//!    reads what it takes off what the call passes needs only what that reads. One typed on a site
//!    needs the names its term mentions. A question an earlier node owns is answered in the later evaluation that
//!    needs it.
//! 2. **Resolve knots.** Once nothing more is computable, take the strongly connected components,
//!    over and over, of what each unknown still needs. In each component that needs nothing
//!    outside itself, every name is unresolved, unless every member takes or is a union
//!    alternative and the component reaches an alternative from outside, each a closed term over
//!    resolved names: then every name is the union of those alternatives, and none has a content
//!    where one's bounds leave the union out. Its questions are then computable. Each knot is
//!    recorded with its members, whether it carries one type, and whether a union typed it.
//!
//! A name whose question takes no arm, and an **unresolved** one, is bounded by the arms still
//! possible ([`Run::by_arms`]). A name of a recursion is unresolved where one it reads is, or where
//! it takes no one arm. The recursions come from [`recursions`], by reachability over the text.
//!
//! Its components come from repeated reachability over what is still unknown, where the crate's
//! come from Tarjan's algorithm as the demands run.
//!
//! It works out what bounds make of a name over the toy's order directly: [`declared`], [`kept`]
//! and [`passed`].
//!
//! Each evaluation reached lists the asks its node's questions make, with their answers, reading no
//! handle layout: the oracle for when two handles are equal.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::toy::{
    Node, Probe, Span, Term, Toy, ToyAnswers, Verdict, closed, end, meet, node, under, union,
};
use crate::{
    Answers, Binding, Bounds, Domain, Doors, EdgeId, End, Facts, Graph, Known, NameId, Nesting,
    NodeId, On, QuestionId, Read, Source,
};

/// One evaluation the reference reached.
pub(super) struct Reached {
    pub(super) node: NodeId,
    /// The binding it was entered under, restricted to what the node can read.
    pub(super) view: Binding<Toy>,
    /// The view with every answered name of the node.
    pub(super) full: Binding<Toy>,
    /// One answer per question the node owns.
    pub(super) answers: Vec<Option<Verdict>>,
    /// Every ask those questions make, with the answer each took, and each question with no
    /// answer: the instance's admission. An ask is told also by which of its names lie in the
    /// question's own recursion.
    pub(super) admission: (BTreeSet<(Asked, Vec<bool>)>, BTreeSet<QuestionId>),
}

/// What a reference evaluation reached, and counts of what it exercised.
#[derive(Default)]
pub(super) struct Reference {
    pub(super) reached: Vec<Reached>,
    /// Names typed by an arm's content, through a call, and on a site.
    pub(super) on_arm: usize,
    pub(super) through_call: usize,
    pub(super) on_site: usize,
    /// Every knot resolved, in the order resolved.
    pub(super) knots: Vec<Knot>,
    /// Unknowns, at entry, whose name or question lies in a text component: what the crate puts
    /// on Tarjan's stack.
    pub(super) in_components: usize,
    /// Questions that asked `Which` of a rigid, asked of two names at once, and questions an
    /// earlier node owns answered later.
    pub(super) which_on_rigid: usize,
    pub(super) two_names: usize,
    pub(super) borrowed: usize,
    /// Calls on a site followed.
    pub(super) site_calls: usize,
    /// Questions with no answer, for a name they read with no content, and taken calls not
    /// followed, for a name they bind with no content.
    pub(super) unanswered: usize,
    pub(super) unfollowed: usize,
    /// Onward calls followed, onward calls whose holder did not arrive, and names
    /// taken from a statement node onward calls reached.
    pub(super) onward: usize,
    pub(super) waited: usize,
    pub(super) reached_takes: usize,
}

/// A knot the reference resolved: its members, whether it carries one type, and whether a union
/// typed it.
pub(super) struct Knot {
    pub(super) members: Vec<Unknown>,
    /// Whether every member takes or is a union alternative.
    pub(super) one_type: bool,
    /// Whether the union of its alternatives from outside typed it, rather than each name being
    /// known by its declared bounds.
    pub(super) typed: bool,
}

/// One unknown: an answered name's content or a question's answer, in one evaluation.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum Unknown {
    Name(usize, NameId),
    Question(usize, QuestionId),
}

/// What an unknown still needs, and the step it takes toward it.
struct Needs {
    of: Vec<Unknown>,
    step: Step,
}

/// Where an answered name stands in one evaluation.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Stand {
    Unknown,
    /// Unresolved, its bounds not yet worked out: known to a reader of its own recursion, which
    /// reads it at its declared bounds.
    Unresolved,
    /// What is known of it, and whether it is resolved.
    Known(Known<Term>, bool),
}

/// What one look at an unknown name finds.
enum Look {
    Waits(Needs),
    Unresolved,
    Known(Known<Term>, bool),
}

/// The step an unknown name takes toward what it still needs.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Step {
    /// It takes the callee name its call takes, every pass known.
    Takes,
    /// It is typed on a site by a term mentioning each name it still needs only as one
    /// alternative of a union.
    Alternative,
    /// Anything else: a question, a name waiting on a pass, or a term that builds on or reads
    /// bare a name it still needs.
    Other,
}

/// Where the walk of onward calls toward a taken name's node stands.
enum Reach {
    /// An owner on the way still waits on these.
    Waits(Vec<Unknown>),
    /// Some holder on the way does not arrive: the taken name waits on the run.
    Never,
    /// An onward call on the way passes a name with no content: nothing is taken.
    Nothing,
    /// An owner on the way passes an unresolved name, for a name of a recursion.
    Unresolved,
    /// The node's evaluation, and whether every name passed on the way is resolved.
    At(usize, bool),
}

struct Evaluation {
    node: NodeId,
    view: Binding<Toy>,
    names: BTreeMap<NameId, Stand>,
    /// Each question once answered: its answer, or `None` where it has none.
    questions: BTreeMap<QuestionId, Option<Option<Verdict>>>,
    followed: bool,
}

struct Run<'g> {
    graph: &'g Graph<'g, Toy>,
    recursions: Recursions,
    answers: &'g mut ToyAnswers,
    evaluations: Vec<Evaluation>,
    index: HashMap<(NodeId, Binding<Toy>), usize>,
    counts: Reference,
}

/// Evaluates `node` under `binding` and every evaluation that reaches.
///
/// # Panics
///
/// Past 10,000 evaluations, so a test fails rather than hangs, or where no step can be taken.
pub(super) fn reference(
    graph: &Graph<'_, Toy>,
    answers: &mut ToyAnswers,
    node: NodeId,
    binding: &Binding<Toy>,
) -> Reference {
    let mut run = Run {
        graph,
        recursions: recursions(graph),
        answers,
        evaluations: Vec::new(),
        index: HashMap::new(),
        counts: Reference::default(),
    };
    run.enter(node, binding);
    loop {
        if run.compute() {
            continue;
        }
        let unknown = run.unknowns();
        if unknown.is_empty() {
            break;
        }
        assert!(
            run.resolve(&unknown),
            "the reference is stuck on {unknown:?}"
        );
    }
    for at in 0..run.evaluations.len() {
        let evaluation = &run.evaluations[at];
        let node = evaluation.node;
        let (view, full) = (evaluation.view.clone(), binding_of(evaluation));
        let (mut admission, mut answers) = (BTreeSet::new(), Vec::new());
        let mut unanswered = BTreeSet::new();
        for &question in graph.node(node).owns() {
            let under = run.asked_under(at, question);
            let mut asked = Vec::new();
            let answer = answer_recording(graph, run.answers, question, &under, &mut asked);
            let recursion = run.recursions.questions[question.index()];
            admission.extend(asked.into_iter().map(|asked| {
                let inside = |&name: &NameId| recursion.is_some() && run.recurs(name) == recursion;
                let inside = asked.0.iter().map(inside).collect();
                (asked, inside)
            }));
            assert_eq!(run.evaluations[at].questions[&question], Some(answer));
            if answer.is_none() {
                unanswered.insert(question);
            }
            answers.push(answer);
        }
        run.counts.reached.push(Reached {
            node,
            view,
            full,
            answers,
            admission: (admission, unanswered),
        });
    }
    run.counts
}

/// The view with every known answered name.
fn binding_of(evaluation: &Evaluation) -> Binding<Toy> {
    let mut binding = evaluation.view.clone();
    for (&name, stand) in &evaluation.names {
        if let Stand::Known(known, _) = *stand {
            binding.know(name, known);
        }
    }
    binding
}

/// Which recursion each name and question lies in, if any: those that reach each other.
struct Recursions {
    names: Vec<Option<usize>>,
    questions: Vec<Option<usize>>,
}

/// The recursions of `graph`'s text: what each name and question may read, over every arm, and which
/// of them reach themselves.
fn recursions(graph: &Graph<'_, Toy>) -> Recursions {
    let answered = (graph.nodes().iter()).flat_map(|node| node.answered());
    let names = answered.map(|name| name.index() + 1).max().unwrap_or(0);
    let questions = graph.questions().len();
    let mut reads: Vec<Vec<usize>> = vec![Vec::new(); names + questions];
    let bound = |node: NodeId, needs: &[NameId]| -> Vec<usize> {
        let mut needs = needs.to_vec();
        needs.retain(|&need| graph.answered_at(need) == Some(node));
        needs.into_iter().map(NameId::index).collect()
    };
    for (index, read) in reads.iter_mut().enumerate().take(names) {
        let name = NameId::new(index);
        let Some(node) = graph.answered_at(name) else {
            continue;
        };
        let edges: Vec<_> = match graph.deciding(name) {
            None => graph.typing(name, None).into_iter().collect(),
            Some(question) => {
                read.push(names + question.index());
                (0..graph.question(question).branches().len() as u32)
                    .filter_map(|arm| graph.typing(name, Some(arm)))
                    .collect()
            }
        };
        for edge in edges {
            match *graph.answers_edge(edge).source() {
                Source::Arm { question, .. } => {
                    read.extend(bound(node, graph.question(question).reads()));
                }
                Source::Site { .. } => {
                    read.extend(bound(node, graph.answers_edge(edge).mentions()));
                }
                Source::Call { edge: call, takes } => {
                    read.extend(bound(node, graph.waits_on(edge)));
                    let callee = graph.edge(call).callee();
                    let chain = graph.reach(callee, takes).map(|(_, chain)| chain);
                    if chain.is_some() || graph.answered_at(takes) == Some(graph.entry(callee)) {
                        read.push(takes.index());
                    }
                    for &onward in chain.unwrap_or_default() {
                        if graph.owned_inside(onward) {
                            let owner = graph.edge(onward).owner();
                            read.extend(bound(owner, graph.edge(onward).passes()));
                        }
                    }
                }
            }
        }
    }
    for index in 0..questions {
        let question = graph.question(QuestionId::new(index));
        reads[names + index] = bound(question.owner(), question.reads());
    }
    let reach: Vec<Vec<bool>> = (0..reads.len())
        .map(|from| {
            let mut seen = vec![false; reads.len()];
            let mut pending = reads[from].clone();
            while let Some(next) = pending.pop() {
                if !std::mem::replace(&mut seen[next], true) {
                    pending.extend(&reads[next]);
                }
            }
            seen
        })
        .collect();
    // A recursion is named by its first member.
    let mut of: Vec<Option<usize>> = (0..reads.len())
        .map(|at| {
            let member = |&other: &usize| reach[at][other] && reach[other][at];
            (0..reads.len()).find(member)
        })
        .collect();
    let questions = of.split_off(names);
    Recursions {
        names: of,
        questions,
    }
}

/// What is known of `name` between `lower` and `upper`.
fn between(name: NameId, lower: Term, upper: Term) -> Known<Term> {
    let (low, high) = (end(lower, End::Lower), end(upper, End::Upper));
    if lower == upper || low == high {
        Known::Content(if lower == upper { lower } else { low })
    } else if under(low, high) {
        let bounds = Bounds { lower, upper };
        Known::Between { name, bounds }
    } else {
        Known::Nothing
    }
}

/// What `term` over `binding` makes known of `name`: `None` where the toy cannot apply it.
fn applied(name: NameId, term: Term, binding: &Binding<Toy>) -> Option<Known<Term>> {
    let nothing = |(read, _)| binding.get(read) == Some(Known::Nothing);
    if Toy.mentioned(term).into_iter().any(nothing) {
        return Some(Known::Nothing);
    }
    let Bounds { lower, upper } = Toy.apply(term, binding)?;
    Some(between(name, lower, upper))
}

/// What a name `name` that takes `takes` through a call passing `passed` is known as where nothing
/// but what the callee declares `takes` at is known.
fn taken_at_its_bounds(
    graph: &Graph<'_, Toy>,
    name: NameId,
    takes: NameId,
    passed: &Binding<Toy>,
) -> Known<Term> {
    match declared(graph, takes, passed) {
        Known::Between { bounds, .. } => Known::Between { name, bounds },
        known => known,
    }
}

/// What `name`'s declared bounds make known of it under `binding`, each name they mention that
/// `binding` leaves out known by its own.
pub(super) fn declared(
    graph: &Graph<'_, Toy>,
    name: NameId,
    binding: &Binding<Toy>,
) -> Known<Term> {
    let Bounds { lower, upper } = graph.declared(name);
    let mut over = binding.clone();
    for (read, _) in Toy.mentioned(lower).into_iter().chain(Toy.mentioned(upper)) {
        if binding.get(read).is_none() {
            over.know(read, declared(graph, read, binding));
        }
    }
    let ends = [lower, upper].map(|term| applied(name, term, &over).expect("a bound applies"));
    let [lower, upper] = match ends {
        [Known::Content(lower), Known::Content(upper)] => [lower, upper],
        ends if ends.contains(&Known::Nothing) => return Known::Nothing,
        ends => unreachable!("a bound mentions no part of a name: {ends:?}"),
    };
    between(name, lower, upper)
}

/// `known`, worked out for `name` or given it, kept between the bounds `declared` gives: of two
/// ends the narrower, or what both allow where neither is, so a content outside them leaves none.
fn kept(name: NameId, known: Known<Term>, declared: Known<Term>) -> Known<Term> {
    let (name, given) = match known {
        Known::Nothing => return known,
        Known::Content(content) => (name, Bounds::point(content)),
        Known::Between { name, bounds } => (name, bounds),
    };
    let limits = match declared {
        Known::Nothing => return declared,
        Known::Content(content) => Bounds::point(content),
        Known::Between { bounds, .. } => bounds,
    };
    let low = |term| end(term, End::Lower);
    let high = |term| end(term, End::Upper);
    // Declared at one content that lies between what is known: the name is that content.
    if let Known::Content(point) = declared
        && under(low(given.lower), low(point))
        && under(high(point), high(given.upper))
    {
        return declared;
    }
    let lower = if under(low(limits.lower), low(given.lower)) {
        given.lower
    } else if under(low(given.lower), low(limits.lower)) {
        limits.lower
    } else {
        union(&[low(given.lower), low(limits.lower)])
    };
    let upper = if under(high(given.upper), high(limits.upper)) {
        given.upper
    } else if under(high(limits.upper), high(given.upper)) {
        limits.upper
    } else {
        meet(high(given.upper), high(limits.upper))
    };
    match (lower, upper) == (given.lower, given.upper) {
        true => known,
        false => between(name, lower, upper),
    }
}

/// Whether `passed`, what the call `edge` passes, gives no content to a name the call binds: such
/// a call is not followed.
fn passes_nothing(graph: &Graph<'_, Toy>, edge: EdgeId, passed: &Binding<Toy>) -> bool {
    (graph.edge(edge).mapping().iter()).any(|&(name, _)| passed.get(name) == Some(Known::Nothing))
}

/// The binding the call `edge` passes from a caller under `binding`, a name its mapping reads that
/// `binding` leaves out known by its declared bounds. A mapped name the toy cannot apply is left
/// at its declared bounds: out, or with no content where they leave it none.
fn passed(graph: &Graph<'_, Toy>, edge: EdgeId, binding: &Binding<Toy>) -> Binding<Toy> {
    let call = graph.edge(edge);
    let mut passed = Binding::new();
    for (name, known) in binding.iter() {
        if graph.site_lt(graph.name_site(name), call.target()) {
            passed.know(name, known);
        }
    }
    let mut over = binding.clone();
    for &(_, term) in call.mapping() {
        for (read, _) in Toy.mentioned(term) {
            if binding.get(read).is_none() {
                over.know(read, declared(graph, read, binding));
            }
        }
    }
    let mut left = call.mapping().to_vec();
    while !left.is_empty() {
        // One whose bounds mention no other still to map.
        let free = left.iter().position(|&(name, _)| {
            let Bounds { lower, upper } = graph.declared(name);
            let mut read = Toy.mentioned(lower).into_iter().chain(Toy.mentioned(upper));
            read.all(|(read, _)| left.iter().all(|&(other, _)| other != read))
        });
        let (name, term) = left.remove(free.expect("bounds form no cycle"));
        let declared = declared(graph, name, &passed);
        match applied(name, term, &over) {
            Some(known) => passed.know(name, kept(name, known, declared)),
            // Left at its declared bounds: out, unless they leave it no content.
            None if declared == Known::Nothing => passed.know(name, Known::Nothing),
            None => {}
        }
    }
    passed
}

/// One ask an answer made: the names asked about, what was asked, and the answer.
pub(super) type Asked = (Vec<NameId>, Probe, Span);

/// Answers `question` under `binding`, recording each ask into `asked`: `None` where it reads a
/// name with no content.
fn answer_recording(
    graph: &Graph<'_, Toy>,
    answers: &mut ToyAnswers,
    question: QuestionId,
    binding: &Binding<Toy>,
    asked: &mut Vec<Asked>,
) -> Option<Verdict> {
    let text = graph.question(question);
    let known = |name| binding.get(name).expect("a question's reads are known");
    if text
        .reads()
        .iter()
        .any(|&name| known(name) == Known::Nothing)
    {
        return None;
    }
    let mut serve = |declared: usize| {
        let ask = &text.asks()[declared];
        let read: Vec<_> = (ask.names().iter())
            .map(|&name| match known(name) {
                Known::Content(content) => Read::Content(content),
                Known::Between { name, bounds } => Read::Between { name, bounds },
                Known::Nothing => unreachable!("a question reading a name with no content"),
            })
            .collect();
        let answer = Toy.ask(ask.question(), &read);
        asked.push((ask.names().to_vec(), ask.question(), answer));
        answer
    };
    let mut doors = Doors::new(
        question,
        text.reads(),
        text.asks(),
        &mut serve,
        Default::default(),
    );
    Some(answers.answer(question, &mut doors))
}

impl Run<'_> {
    fn enter(&mut self, node: NodeId, binding: &Binding<Toy>) -> usize {
        let view = self.view_of(node, binding);
        if let Some(&at) = self.index.get(&(node, view.clone())) {
            return at;
        }
        let graph = self.graph;
        let binding_node = graph.node(node);
        let given =
            |name| (view.get(name)).map_or(Stand::Unknown, |known| Stand::Known(known, true));
        let names: BTreeMap<NameId, Stand> = (binding_node.answered().iter())
            .map(|&name| (name, given(name)))
            .collect();
        let questions: BTreeMap<QuestionId, Option<Option<Verdict>>> = (binding_node.owns().iter())
            .chain(graph.borrows(node))
            .map(|&question| (question, None))
            .collect();
        let unknown_names = names.iter().filter(|(_, stand)| **stand == Stand::Unknown);
        let names_in = unknown_names.filter(|&(&name, _)| graph.name_component(name).is_some());
        let questions_in =
            (questions.keys()).filter(|&&question| graph.question_component(question).is_some());
        self.counts.in_components += names_in.count() + questions_in.count();
        let at = self.evaluations.len();
        assert!(at < 10_000, "the reference passed 10,000 evaluations");
        self.evaluations.push(Evaluation {
            node,
            view: view.clone(),
            names,
            questions,
            followed: false,
        });
        self.index.insert((node, view), at);
        at
    }

    /// Whether `name` is known in evaluation `at` to a reader in `recursion`; a name the node does
    /// not bind is the view's.
    fn known(&self, at: usize, name: NameId, recursion: Option<usize>) -> bool {
        match self.evaluations[at].names.get(&name) {
            None | Some(Stand::Known(..)) => true,
            Some(Stand::Unresolved) => recursion.is_some() && self.recurs(name) == recursion,
            Some(Stand::Unknown) => false,
        }
    }

    /// The recursion `name` lies in.
    fn recurs(&self, name: NameId) -> Option<usize> {
        self.recursions.names.get(name.index()).copied().flatten()
    }

    /// Those of `names` not yet known in `at` to a reader in `recursion`.
    fn unmet(&self, at: usize, names: &[NameId], recursion: Option<usize>) -> Vec<Unknown> {
        (names.iter())
            .filter(|&&name| !self.known(at, name, recursion))
            .map(|&name| Unknown::Name(at, name))
            .collect()
    }

    /// Whether each of `names`, known in `at`, is resolved or the view's.
    fn resolved(&self, at: usize, names: &[NameId]) -> bool {
        (names.iter()).all(|name| {
            matches!(
                self.evaluations[at].names.get(name),
                None | Some(Stand::Known(_, true))
            )
        })
    }

    /// The full binding of `at` with each of `names` that `declare` picks at its declared bounds.
    fn reading(
        &self,
        at: usize,
        names: &[NameId],
        declare: impl Fn(NameId, Stand) -> bool,
    ) -> Binding<Toy> {
        let evaluation = &self.evaluations[at];
        let mut binding = binding_of(evaluation);
        for &name in names {
            if let Some(&stand) = evaluation.names.get(&name)
                && declare(name, stand)
            {
                binding.know(name, declared(self.graph, name, &evaluation.view));
            }
        }
        binding
    }

    /// What `question` is asked under in `at`: each unresolved name of its own recursion at its
    /// declared bounds.
    fn asked_under(&self, at: usize, question: QuestionId) -> Binding<Toy> {
        let recursion = self.recursions.questions[question.index()];
        self.reading(at, self.graph.question(question).reads(), |name, stand| {
            !matches!(stand, Stand::Known(_, true))
                && recursion.is_some()
                && self.recurs(name) == recursion
        })
    }

    /// Whether `question` reads, in `at`, a name no content fits.
    fn reads_nothing(&self, at: usize, question: QuestionId) -> bool {
        let binding = self.asked_under(at, question);
        let mut reads = self.graph.question(question).reads().iter();
        reads.any(|&read| binding.get(read) == Some(Known::Nothing))
    }

    /// The names a call typing a name of `at` passes that `at`'s node binds: its mentions and
    /// what its callee inherits that its site sees.
    fn passes(&self, at: usize, call: crate::EdgeId) -> Vec<NameId> {
        self.bound_here(at, self.graph.edge(call).passes())
    }

    /// Those of `names` that `at`'s node binds.
    fn bound_here(&self, at: usize, names: &[NameId]) -> Vec<NameId> {
        let node = self.evaluations[at].node;
        let mut names = names.to_vec();
        names.retain(|&name| self.graph.answered_at(name) == Some(node));
        names
    }

    /// One pass computing whatever is computable; whether anything was.
    fn compute(&mut self) -> bool {
        let mut progressed = false;
        let mut at = 0;
        while at < self.evaluations.len() {
            let questions: Vec<QuestionId> = (self.evaluations[at].questions.iter())
                .filter(|(_, answer)| answer.is_none())
                .map(|(&question, _)| question)
                .collect();
            for question in questions {
                let reads = self.graph.question(question).reads();
                let recursion = self.recursions.questions[question.index()];
                if self.unmet(at, reads, recursion).is_empty() {
                    let answer = self.answer(at, question);
                    self.evaluations[at]
                        .questions
                        .insert(question, Some(answer));
                    progressed = true;
                }
            }
            let names: Vec<NameId> = (self.evaluations[at].names.iter())
                .filter(|(_, stand)| !matches!(stand, Stand::Known(..)))
                .map(|(&name, _)| name)
                .collect();
            for name in names {
                let stand = match self.look(at, name) {
                    Look::Waits(_) => continue,
                    Look::Unresolved => Stand::Unresolved,
                    Look::Known(known, resolved) => Stand::Known(known, resolved),
                };
                self.evaluations[at].names.insert(name, stand);
                progressed = true;
            }
            progressed |= self.follow(at);
            at += 1;
        }
        progressed
    }

    fn answer(&mut self, at: usize, question: QuestionId) -> Option<Verdict> {
        let evaluation = &self.evaluations[at];
        let binding = self.asked_under(at, question);
        if self.graph.question(question).owner() != evaluation.node {
            self.counts.borrowed += 1;
        }
        let mut asked = Vec::new();
        let answer = answer_recording(self.graph, self.answers, question, &binding, &mut asked);
        self.counts.unanswered += usize::from(answer.is_none());
        let on_rigid = asked.iter().any(|(names, probe, _)| {
            let unknown = match binding.get(names[0]) {
                Some(Known::Between { name, .. }) => Some(name),
                Some(Known::Content(content)) => match node(content) {
                    Node::Name(name) | Node::Rigid(name, ..) => Some(name),
                    _ => None,
                },
                _ => None,
            };
            *probe == Probe::Which && unknown.is_some_and(|name| self.graph.is_answered(name))
        });
        self.counts.which_on_rigid += usize::from(on_rigid);
        self.counts.two_names += usize::from(asked.iter().any(|(names, ..)| names.len() > 1));
        answer
    }

    /// What `name`, not yet known in `at`, comes to where its needs are known.
    fn look(&mut self, at: usize, name: NameId) -> Look {
        let graph = self.graph;
        if self.evaluations[at].names[&name] == Stand::Unresolved {
            return self.by_arms(at, name);
        }
        let recursion = self.recurs(name);
        let waits = |of: Vec<Unknown>, step: Step| Look::Waits(Needs { of, step });
        let view = self.evaluations[at].view.clone();
        let declared = declared(graph, name, &view);
        let comes = |known, resolved| match resolved || recursion.is_none() {
            true => Look::Known(known, resolved),
            false => Look::Unresolved,
        };
        let (mut arm, mut resolved) = (None, true);
        if let Some(question) = graph.deciding(name) {
            let Some(answer) = self.evaluations[at].questions[&question] else {
                return waits(vec![Unknown::Question(at, question)], Step::Other);
            };
            let reads = graph.question(question).reads();
            let unmet = self.unmet(at, reads, recursion);
            if !unmet.is_empty() {
                return waits(unmet, Step::Other);
            }
            resolved = self.resolved(at, reads);
            arm = answer.and_then(|answer| Toy.arm(answer));
            if recursion.is_some() && (!resolved || arm.is_none()) {
                return Look::Unresolved;
            }
            if self.reads_nothing(at, question) {
                return Look::Known(Known::Nothing, resolved);
            }
            if arm.is_none() {
                return self.by_arms(at, name);
            }
        }
        let Some(edge) = graph.typing(name, arm) else {
            return Look::Known(declared, resolved);
        };
        let typed = |term, binding: &Binding<Toy>| match applied(name, term, binding) {
            Some(known) => kept(name, known, declared),
            None => declared,
        };
        // What a taken name that waits on the run is declared at under the call.
        let waiting = |takes, passed: &Binding<Toy>| {
            kept(
                name,
                taken_at_its_bounds(graph, name, takes, passed),
                declared,
            )
        };
        match graph.answers_edge(edge).source() {
            Source::Arm { content, .. } => {
                self.counts.on_arm += 1;
                let known = typed(*content, &binding_of(&self.evaluations[at]));
                Look::Known(known, resolved)
            }
            &Source::Call { edge: call, takes } => {
                // All the call passes where it enters the callee, else what reading off it reads.
                let passes = self.bound_here(at, graph.waits_on(edge));
                let unmet = self.unmet(at, &passes, recursion);
                if !unmet.is_empty() {
                    return waits(unmet, Step::Other);
                }
                resolved &= self.resolved(at, &passes);
                if recursion.is_some() && !resolved {
                    return Look::Unresolved;
                }
                let passed = passed(graph, call, &binding_of(&self.evaluations[at]));
                if passes_nothing(graph, call, &passed) {
                    return Look::Known(Known::Nothing, resolved);
                }
                let callee = graph.edge(call).callee();
                let entry = graph.entry(callee);
                let into = if graph.answered_at(takes) == Some(entry) {
                    Some((self.enter(entry, &passed), resolved))
                } else if graph.reach(callee, takes).is_some() {
                    match self.reach(call, takes, &passed, recursion) {
                        Reach::Waits(of) => return waits(of, Step::Other),
                        Reach::Unresolved => return Look::Unresolved,
                        Reach::Never => None,
                        Reach::Nothing => return Look::Known(Known::Nothing, resolved),
                        Reach::At(into, reached) => Some((into, resolved && reached)),
                    }
                } else if graph.name_site(takes) == crate::Site::Entry(callee)
                    || !graph.inside(callee, takes)
                {
                    if let Some(known) = passed.get(takes) {
                        self.counts.through_call += 1;
                        return Look::Known(kept(name, known, declared), resolved);
                    }
                    None
                } else {
                    None
                };
                let Some((into, resolved)) = into else {
                    self.counts.through_call += 1;
                    return comes(waiting(takes, &passed), false);
                };
                if !self.known(into, takes, recursion) {
                    return waits(vec![Unknown::Name(into, takes)], Step::Takes);
                }
                let Stand::Known(taken, whole) = self.evaluations[into].names[&takes] else {
                    return Look::Unresolved;
                };
                self.counts.reached_takes += usize::from(graph.answered_at(takes) != Some(entry));
                self.counts.through_call += 1;
                comes(kept(name, taken, declared), resolved && whole)
            }
            Source::Site { content, .. } => {
                let mentions = graph.answers_edge(edge).mentions();
                let unmet = self.unmet(at, mentions, recursion);
                if !unmet.is_empty() {
                    let alternative = (Toy.mentioned(*content).iter())
                        .filter(|(mentioned, _)| unmet.contains(&Unknown::Name(at, *mentioned)))
                        .all(|&(_, nesting)| nesting == Nesting::Alternative);
                    let step = match alternative {
                        true => Step::Alternative,
                        false => Step::Other,
                    };
                    return waits(unmet, step);
                }
                self.counts.on_site += 1;
                let known = typed(*content, &binding_of(&self.evaluations[at]));
                comes(known, resolved && self.resolved(at, mentions))
            }
        }
    }

    /// What the arms `name`'s question leaves possible in `at` make known of it: each arm's term
    /// read at both ends, or what its call's callee declares the taken name at, a name of `name`'s
    /// own recursion at its declared bounds.
    fn by_arms(&mut self, at: usize, name: NameId) -> Look {
        let graph = self.graph;
        let recursion = self.recurs(name);
        let edges: Vec<_> = match graph.deciding(name) {
            None => vec![graph.typing(name, None)],
            Some(question) => {
                let answered = self.evaluations[at].questions[&question].expect("answered");
                let Some(answer) = answered else {
                    return Look::Known(Known::Nothing, false);
                };
                (0..graph.question(question).branches().len() as u32)
                    .filter(|&arm| match Toy.arm(answer) {
                        Some(taken) => arm == taken,
                        None => Toy.may_take(question, answer, arm),
                    })
                    .map(|arm| graph.typing(name, Some(arm)))
                    .collect()
            }
        };
        let needs: Vec<Vec<NameId>> = (edges.iter())
            .map(
                |edge| match edge.map(|edge| (edge, graph.answers_edge(edge).source())) {
                    None => Vec::new(),
                    Some((_, Source::Arm { question, .. })) => {
                        graph.question(*question).reads().to_vec()
                    }
                    Some((edge, Source::Call { .. })) => {
                        self.bound_here(at, graph.answers_edge(edge).mentions())
                    }
                    Some((edge, Source::Site { .. })) => {
                        graph.answers_edge(edge).mentions().to_vec()
                    }
                },
            )
            .collect();
        let own = |need: NameId| recursion.is_some() && self.recurs(need) == recursion;
        let outside: Vec<NameId> = (needs.iter().flatten().copied())
            .filter(|&need| !own(need))
            .collect();
        let of = self.unmet(at, &outside, recursion);
        if !of.is_empty() {
            let step = Step::Other;
            return Look::Waits(Needs { of, step });
        }
        if (graph.deciding(name)).is_some_and(|question| self.reads_nothing(at, question)) {
            return Look::Known(Known::Nothing, false);
        }
        let declared = declared(graph, name, &self.evaluations[at].view);
        let mut joined: Option<(Term, Term)> = None;
        for (edge, needs) in edges.into_iter().zip(&needs) {
            let binding = self.reading(at, needs, |need, _| own(need));
            let known = match edge.map(|edge| graph.answers_edge(edge).source()) {
                None => declared,
                Some(Source::Arm { content, .. } | Source::Site { content, .. }) => {
                    applied(name, *content, &binding).unwrap_or(declared)
                }
                Some(&Source::Call { edge: call, takes }) => {
                    let passed = passed(graph, call, &binding);
                    match passes_nothing(graph, call, &passed) {
                        true => Known::Nothing,
                        false => taken_at_its_bounds(graph, name, takes, &passed),
                    }
                }
            };
            let (lower, upper) = match kept(name, known, declared) {
                Known::Nothing => continue,
                Known::Content(content) => (content, content),
                Known::Between { bounds, .. } => (bounds.lower, bounds.upper),
            };
            let (lower, upper) = (end(lower, End::Lower), end(upper, End::Upper));
            joined = Some(match joined {
                None => (lower, upper),
                Some((low, high)) => (meet(low, lower), union(&[high, upper])),
            });
        }
        let known = joined.map_or(Known::Nothing, |(lower, upper)| between(name, lower, upper));
        Look::Known(kept(name, known, declared), false)
    }

    /// Enters each callee `at` follows, once everything of `at` is known; whether it did.
    fn follow(&mut self, at: usize) -> bool {
        let evaluation = &self.evaluations[at];
        let done = (evaluation.names.values()).all(|stand| matches!(stand, Stand::Known(..)))
            && evaluation.questions.values().all(Option::is_some);
        if evaluation.followed || !done {
            return false;
        }
        let binding = binding_of(evaluation);
        let node = evaluation.node;
        for &call in self.graph.node(node).follows() {
            let taken = match self.graph.edge(call).on() {
                On::Site(_) => {
                    self.counts.site_calls += 1;
                    true
                }
                On::Arm { question, arm } => {
                    let answer = self.evaluations[at].questions[&question].expect("known");
                    answer.and_then(|answer| Toy.arm(answer)) == Some(arm)
                }
            };
            if taken {
                let passed = passed(self.graph, call, &binding);
                if passes_nothing(self.graph, call, &passed) {
                    self.counts.unfollowed += 1;
                    continue;
                }
                if let Some(target) = self.graph.edge(call).onward() {
                    let target = self.graph.node_at(target).expect("a node");
                    if self.arrived(target, &passed) {
                        self.counts.onward += 1;
                        self.enter(target, &passed);
                    } else {
                        self.counts.waited += 1;
                    }
                    continue;
                }
                let callee = self.graph.entry(self.graph.edge(call).callee());
                self.enter(callee, &passed);
            }
        }
        self.evaluations[at].followed = true;
        true
    }

    fn unknowns(&self) -> Vec<Unknown> {
        let mut unknown = Vec::new();
        for (at, evaluation) in self.evaluations.iter().enumerate() {
            for (&name, stand) in &evaluation.names {
                if !matches!(stand, Stand::Known(..)) {
                    unknown.push(Unknown::Name(at, name));
                }
            }
            for (&question, answer) in &evaluation.questions {
                if answer.is_none() {
                    unknown.push(Unknown::Question(at, question));
                }
            }
        }
        unknown
    }

    /// What `unknown` still needs.
    fn needs(&mut self, unknown: Unknown) -> Needs {
        match unknown {
            Unknown::Question(at, question) => {
                let recursion = self.recursions.questions[question.index()];
                Needs {
                    of: self.unmet(at, self.graph.question(question).reads(), recursion),
                    step: Step::Other,
                }
            }
            Unknown::Name(at, name) => match self.look(at, name) {
                Look::Waits(needs) => needs,
                _ => unreachable!("{unknown:?} is computable"),
            },
        }
    }

    /// Whether every name `target` binds and reads is closed in `given`: what a run would bind.
    fn arrived(&self, target: NodeId, given: &Binding<Toy>) -> bool {
        let relevant = self.graph.relevant(target);
        (self.graph.node(target).names().iter())
            .filter(|name| relevant.contains(name))
            .all(|&name| (given.get(name).and_then(Known::content)).is_some_and(closed))
    }

    /// Walks the onward calls reaching the statement node `takes` is bound at, in the callee of
    /// `call` under `passed`, entering each target as its owner's passes become known to a reader in
    /// `recursion`.
    fn reach(
        &mut self,
        call: EdgeId,
        takes: NameId,
        passed: &Binding<Toy>,
        recursion: Option<usize>,
    ) -> Reach {
        let graph = self.graph;
        let mut resolved = true;
        let callee = graph.edge(call).callee();
        let (_, chain) = graph.reach(callee, takes).expect("a reached node");
        let mut owner = match graph.owned_inside(chain[0]) {
            true => Some(self.enter(graph.entry(callee), passed)),
            false => None,
        };
        for &onward in chain {
            let binding = match owner {
                Some(owner) => {
                    let passes = self.passes(owner, onward);
                    let unmet = self.unmet(owner, &passes, recursion);
                    if !unmet.is_empty() {
                        return Reach::Waits(unmet);
                    }
                    resolved &= self.resolved(owner, &passes);
                    if recursion.is_some() && !resolved {
                        return Reach::Unresolved;
                    }
                    binding_of(&self.evaluations[owner])
                }
                None => passed.clone(),
            };
            let given = self::passed(graph, onward, &binding);
            if passes_nothing(graph, onward, &given) {
                return Reach::Nothing;
            }
            let target = graph
                .node_at(graph.edge(onward).onward().expect("onward"))
                .expect("a node");
            if !self.arrived(target, &given) {
                return Reach::Never;
            }
            owner = Some(self.enter(target, &given));
        }
        Reach::At(owner.expect("a chain has a call"), resolved)
    }

    fn view_of(&self, node: NodeId, binding: &Binding<Toy>) -> Binding<Toy> {
        let graph = self.graph;
        let (mut view, mut over) = (Binding::new(), binding.clone());
        let mut left = graph.relevant(node).to_vec();
        while !left.is_empty() {
            // One whose bounds mention no other still to take.
            let free = left.iter().position(|&name| {
                let Bounds { lower, upper } = graph.declared(name);
                let mut read = Toy.mentioned(lower).into_iter().chain(Toy.mentioned(upper));
                read.all(|(read, _)| !left.contains(&read))
            });
            let name = left.remove(free.expect("bounds form no cycle"));
            let known = match binding.get(name) {
                Some(known) => kept(name, known, declared(graph, name, &over)),
                None if graph.answered_at(name) != Some(node) => declared(graph, name, &over),
                None => continue,
            };
            view.know(name, known);
            over.know(name, known);
        }
        view
    }

    /// Closes each knot that needs nothing outside itself: every name is the knot's one type, or
    /// unresolved. Whether there was one.
    fn resolve(&mut self, unknown: &[Unknown]) -> bool {
        let needs: HashMap<Unknown, Needs> = (unknown.iter())
            .map(|&each| (each, self.needs(each)))
            .collect();
        // What each unknown reaches through what it needs, itself excluded unless on a cycle.
        let reach = |from: Unknown| {
            let mut seen: Vec<Unknown> = Vec::new();
            let mut pending = needs[&from].of.clone();
            while let Some(next) = pending.pop() {
                if !seen.contains(&next) {
                    seen.push(next);
                    pending.extend(needs[&next].of.iter().copied());
                }
            }
            seen
        };
        let reaches: HashMap<Unknown, Vec<Unknown>> =
            unknown.iter().map(|&each| (each, reach(each))).collect();
        let mut resolved = false;
        for &each in unknown {
            let component: Vec<Unknown> = (unknown.iter().copied())
                .filter(|&other| {
                    other == each
                        || (reaches[&each].contains(&other) && reaches[&other].contains(&each))
                })
                .collect();
            let sink = component
                .iter()
                .all(|member| needs[member].of.iter().all(|need| component.contains(need)));
            let knot = component.len() > 1 || needs[&each].of.contains(&each);
            // Each component once, from its first member.
            if !sink || !knot || component[0] != each {
                continue;
            }
            let one_type = (component.iter())
                .all(|member| matches!(needs[member].step, Step::Takes | Step::Alternative));
            let typed = if one_type {
                self.knot_type(&component, &needs)
            } else {
                None
            };
            let declared_at = |this: &Self, at: usize, name| {
                declared(this.graph, name, &this.evaluations[at].view)
            };
            // One member's bounds that leave the shared type no content leave every member none.
            let none = typed.is_some_and(|known| {
                let Known::Content(content) = known else {
                    return true;
                };
                component.iter().any(|member| match *member {
                    Unknown::Name(at, name) => {
                        kept(name, Known::Content(content), declared_at(self, at, name))
                            == Known::Nothing
                    }
                    Unknown::Question(..) => false,
                })
            });
            for member in &component {
                if let Unknown::Name(at, name) = *member {
                    let stand = match typed {
                        Some(_) if none => Stand::Known(Known::Nothing, true),
                        Some(known) => {
                            let declared = declared_at(self, at, name);
                            Stand::Known(kept(name, known, declared), true)
                        }
                        None => Stand::Unresolved,
                    };
                    self.evaluations[at].names.insert(name, stand);
                }
            }
            self.counts.knots.push(Knot {
                members: component,
                one_type,
                typed: matches!(typed, Some(Known::Content(_))),
            });
            resolved = true;
        }
        resolved
    }

    /// The one type a knot carries: the union of what each union alternative's term gives with
    /// the names it still needs as the empty union, leaving out the empty union; no content where
    /// one mentions a name with none. `None` where nothing is left, a term cannot apply, or one
    /// gives a term that is not closed or rests on an unresolved name.
    fn knot_type(
        &self,
        component: &[Unknown],
        needs: &HashMap<Unknown, Needs>,
    ) -> Option<Known<Term>> {
        let empty = Toy.union(&[]);
        let mut outside = BTreeSet::new();
        let mut open = false;
        for member in component {
            let (Unknown::Name(at, name), Step::Alternative) = (*member, needs[member].step) else {
                continue;
            };
            let edge = self.graph.typing(name, None).expect("typed on a site");
            let Source::Site { content, .. } = *self.graph.answers_edge(edge).source() else {
                unreachable!("a union alternative is typed on a site")
            };
            let mut binding = binding_of(&self.evaluations[at]);
            for need in &needs[member].of {
                let Unknown::Name(_, knotted) = *need else {
                    unreachable!("a term on a site needs only names")
                };
                binding.bind(knotted, empty);
            }
            let known = |mention: &NameId| !needs[member].of.contains(&Unknown::Name(at, *mention));
            let mentions = self.graph.answers_edge(edge).mentions().iter();
            let rest: Vec<NameId> = mentions.copied().filter(known).collect();
            let mut mentioned = Toy.mentioned(content).into_iter();
            if mentioned.any(|(read, _)| binding.get(read) == Some(Known::Nothing)) {
                return Some(Known::Nothing);
            }
            if !self.resolved(at, &rest) {
                open = true;
                continue;
            }
            let Some(Bounds { lower, upper: left }) = Toy.apply(content, &binding) else {
                open = true;
                continue;
            };
            if lower != left || end(left, End::Lower) != end(left, End::Upper) {
                open = true;
            } else if left != empty {
                outside.insert(left);
            }
        }
        // A term's order is its id, its digest: the crate's order.
        let alternatives: Vec<Term> = outside.into_iter().collect();
        (!open && !alternatives.is_empty()).then(|| Known::Content(Toy.union(&alternatives)))
    }
}
