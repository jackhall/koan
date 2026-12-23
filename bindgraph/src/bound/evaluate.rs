//! Evaluation: one `BindingNode` under one view, computed demand by demand on an explicit stack,
//! within one `instance` call.
//!
//! An **evaluation** answers its node's questions, gives its answered names their content, and
//! follows the calls its node owns that its answers take, entering each callee's evaluation under
//! the binding the call passes; a call that binds a name no content fits is not followed. It ends
//! in a handle: each declared ask its owned questions made, written in its field as the answer's
//! index plus one, and each owned question's bit, set where the question reads a name no content
//! fits, has no answer and asks nothing. A [`Session`] holds the evaluations of one
//! call, indexed by node and **view**: the digests of the binding restricted to the names the
//! node can read ([`Graph::relevant`](crate::Graph)). Content lives only here, for one call.
//!
//! An evaluation whose view the `Bound` has filed is entered **filed**: it holds its handle, is not
//! finished, and follows nothing. Where a caller takes a name from it, the name is derived again:
//! its deciding question's answer is read through the handle (from where it rests, or by replay),
//! and the arm's term is applied to the question's reads, each computed as a demand
//! ([`Phase::Apply`]). A name typed on a site applies its term to the names it mentions, as in
//! any evaluation ([`Phase::Term`]).
//!
//! A **demand** is a question's answer or an answered name's content within one evaluation. A
//! name's content comes from its deciding question's arm, from its term on a site (`Term`), or
//! through a call from a name of the callee's evaluation (`Take`), which may enter a callee before
//! the caller finishes. A callee name bound at a statement's node is taken from that node's
//! evaluation, reached by following the chain of onward calls into it from the callee's entry
//! (`Onward`); where a holder on the way does not arrive, the taker has what the taken name is
//! declared at under the call.
//!
//! What a demand of a name computes is a [`Known`]: a content, or the two bounds the name lies
//! between. A name whose deciding question takes no arm lies between the bounds of the arms still
//! possible ([`Session::by_arms`], [`Phase::Arms`]): each arm's term read at both ends, or the
//! bounds its call's callee declares the taken name at, entering no callee. A name an arm gives
//! nothing has its **declared bounds** ([`Session::declared`]), and whatever is worked out for a
//! name that is not closed is kept inside them ([`Session::within`]). A name takes nothing at all
//! where its deciding question reads a name no content fits, where what types it mentions one, or
//! where the call it takes through binds one.
//!
//! **Resolved names.** Beside what is known of it, each name keeps whether it is **resolved**
//! ([`Settled`]): it takes one arm and every need it read is resolved, or its knot carries one type.
//! In a text component a name that is not has the bounds of its arms, whatever its arm would give,
//! so it stays put where binding more closes a knot or cuts one. Such an arm reads a name of the
//! same text component at its declared bounds, and a question there reads an unresolved name of it
//! so too ([`Session::asking`]). An unresolved name is never read off what it came to.
//!
//! An **onward call** the node owns is followed, like a call, where every name its target binds
//! and reads arrives ([`Domain::arrives`]): the evaluation that types a holder also makes the
//! holder's own node's evaluation. A question an earlier node owns that this evaluation needs is answered
//! here under its binding and written in no field ("borrowed"); no demand enters an earlier node's
//! evaluation.
//!
//! **Knots.** Demands that need each other form a strongly connected component, found by Tarjan's
//! algorithm as the demands run, never by recursion. Only a demand whose name or question lies in
//! a **text component** ([needs.rs](../graph/needs.rs)) can lie in one, so only such a demand gets
//! an index and goes on Tarjan's stack; any other reads only final demands and is final when it
//! completes. A demand read while still on Tarjan's stack lies in the reader's component: a name
//! read there reads at its declared bounds, and a name whose deciding question is there, or that
//! waits on a name there through its call, is unresolved: all the call passes where it enters the
//! callee, and only what reading the taken name off the call reads otherwise. A name whose content waits
//! on a callee name there **takes** ([`Value::Takes`]), and a name typed on a site whose term
//! mentions each name there only as one alternative of a union is a **union alternative**
//! ([`Value::Alternative`]). When a component closes, a lone name that did not need itself keeps
//! what it computed. A knot whose every member takes or is a union alternative **carries one
//! type**: every name is the union of the alternatives the knot reaches from outside
//! ([`Session::knot_type`]), where it reaches one, and each is a content with no open name and
//! rests on resolved names. The members share that content, so where one's bounds leave it out,
//! or an alternative mentions a name with no content, no member has a content. Every name of any other knot is unresolved. The names a closed
//! component leaves unresolved are bounded next, reading only names outside their text component,
//! which lie in no knot with them. Under `perf`, a closed knot counts as carrying one type or as
//! another. Each need is fixed by the text and final values, so the components, and
//! every answer, are the same from every start. A filed evaluation's owned
//! question is final at once, and a name it decides reads what the question read before taking
//! an arm, and is unresolved where one of those lies in its knot: contracting the question out of
//! the graph of needs keeps every cycle among the names, so the knots come out the same.
//!
//! See [the crate's README](../../README.md#instances).

use std::collections::HashMap;

use super::Bound;
use super::store::{Resting, ViewKey, view_word};
use crate::domain::{
    Answering, Answers, Binding, Bounds, Domain, Doors, Facts, Kept, Known, NameAnswer, Nesting,
    Term,
};
use crate::graph::{On, Source};
use crate::id::{AnswersId, ComponentId, EdgeId, NameId, NodeId, QuestionId, Site};

/// The evaluations of one `instance` call, and the demands under way.
pub(super) struct Session<'s, 'g, 'f, 'a, 'b, F: Facts, D: Domain<Facts = F>> {
    bound: &'s mut Bound<'g, 'f, 'a, F>,
    resting: &'s Resting<'b, F::Kept>,
    domain: &'s D,
    answers: &'s mut dyn Answers<F>,
    evaluations: Vec<Evaluation<D>>,
    /// Each evaluation by node and view.
    index: HashMap<(NodeId, ViewKey), usize>,
    /// Entered evaluations not yet finished.
    to_finish: Vec<usize>,
    /// The demands under way, innermost last. Empty between settles.
    waiting: Vec<Waiting>,
    /// Tarjan's stack: demands whose component is not yet closed, still waiting or done.
    component: Vec<Demand>,
    /// Each demand on Tarjan's stack. A demand absent here is final if its evaluation holds its
    /// value, and not yet started otherwise.
    unclosed: HashMap<Demand, Unclosed<D>>,
    next_index: usize,
}

/// One node under one view.
struct Evaluation<D: Domain> {
    node: NodeId,
    view: Binding<D>,
    key: ViewKey,
    /// The key's content word.
    word: u64,
    /// Whether every content and bound of the view lasts.
    lasting: bool,
    /// Whether the view was filed when entered: the handle is known, and nothing is finished.
    filed: bool,
    /// Whether a filed evaluation's owned answers have been read through its handle.
    loaded: bool,
    /// Each answered name of the node, once final, parallel to its `answered`.
    names: Vec<Option<Settled<D::Content>>>,
    /// Each owned question's answer, once final, parallel to `owns`.
    answers: Vec<Option<Answered<D>>>,
    /// Each borrowed question's answer, once final, parallel to the graph's `borrows`.
    borrowed: Vec<Option<Answered<D>>>,
    /// The handle, written as owned questions are answered.
    words: Vec<u64>,
    /// The call whose edge first entered it, where one did.
    entered: Option<EdgeId>,
}

/// What is known of a final name, and whether it is resolved: it takes one arm and every need it
/// read is resolved, its knot carries one type, or its view gives it.
#[derive(Copy, Clone)]
struct Settled<C> {
    known: Known<C>,
    resolved: bool,
}

/// A domain's `SiteAnswer`.
type SiteAnswer<D> = <<<D as Domain>::Facts as Facts>::Kept as Kept>::SiteAnswer;

/// A question's answer, `None` where it reads a name with no content.
type Answered<D> = Option<SiteAnswer<D>>;

/// One step of an evaluation: a name's content or a question's answer.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
enum Demand {
    Name(usize, NameId),
    Question(usize, QuestionId),
}

/// Where a demand under way has got to.
#[derive(Copy, Clone, Debug)]
enum Phase {
    /// A question, reading its answered names from `next` on.
    Reads { next: usize },
    /// A name, waiting on its deciding question. In a filed evaluation whose node owns the
    /// question, reading the question's reads from `next` on first.
    Decide { next: usize },
    /// A name on the arm `edge` gives, reading its question's reads from `next` on, to apply the
    /// arm's term to them.
    Apply { edge: AnswersId, next: usize },
    /// A name typed through a call by `edge`, reading the caller's names it waits on from `next`
    /// on ([`Graph::waits_on`](crate::Graph)).
    View { edge: AnswersId, next: usize },
    /// A name taking `takes` from the callee's evaluation `callee`, reached over calls that pass
    /// only resolved names where `resolved`.
    Take {
        callee: usize,
        takes: NameId,
        resolved: bool,
    },
    /// A name typed through `call`, taking `takes` from a statement node of the
    /// callee: about to follow onward call `step` of the chain that reaches it, whose owner's
    /// evaluation is `from` past the first, reading what that call passes from `next` on. The calls
    /// before it pass only resolved names where `resolved`.
    Onward {
        call: EdgeId,
        takes: NameId,
        step: usize,
        from: Option<usize>,
        next: usize,
        resolved: bool,
    },
    /// A name typed on a site by `edge`'s term, reading the names it mentions from `next` on, to
    /// apply the term to them.
    Term { edge: AnswersId, next: usize },
    /// A name bounded by the arms still possible, reading what the one at position `arm` among them
    /// needs from `next` on.
    Arms { arm: usize, next: usize },
    /// A name no edge types: its own rigid between its declared bounds.
    Declared,
}

/// One demand under way.
#[derive(Copy, Clone, Debug)]
struct Waiting {
    demand: Demand,
    phase: Phase,
    /// Its place in Tarjan's algorithm, where its name or question lies in a text component.
    /// A demand in none lies in no knot: it reads only final demands, and is final once done.
    books: Option<Books>,
}

/// A demand's place in Tarjan's algorithm.
#[derive(Copy, Clone, Debug)]
struct Books {
    index: usize,
    lowlink: usize,
}

/// A demand on Tarjan's stack, kept until its component closes.
struct Unclosed<D: Domain> {
    index: usize,
    /// Whether it read itself: a knot of one demand.
    needs_itself: bool,
    /// What it computed, once done.
    value: Option<Value<D>>,
}

/// What a demand computed.
enum Value<D: Domain> {
    Name(Settled<D::Content>),
    /// A name of a text component that is not resolved: it is bounded by its arms once its
    /// component closes.
    Unresolved,
    /// A name whose content waits on a callee name of its own knot: it takes. Once the knot
    /// closes, it is the knot's one type, or unresolved.
    Takes,
    /// A name typed on a site whose term mentions each name of its own knot only as one
    /// alternative of a union. Once the knot closes, it is the knot's one type, or unresolved.
    Alternative,
    Question(Answered<D>),
}

/// Where a needed demand stands.
enum Lookup {
    Final,
    OnStack(usize),
    Fresh,
}

impl<'s, 'g, 'f, 'a, 'b, F: Facts, D: Domain<Facts = F>> Session<'s, 'g, 'f, 'a, 'b, F, D> {
    pub(super) fn new(
        bound: &'s mut Bound<'g, 'f, 'a, F>,
        resting: &'s Resting<'b, F::Kept>,
        domain: &'s D,
        answers: &'s mut dyn Answers<F>,
    ) -> Self {
        Self {
            bound,
            resting,
            domain,
            answers,
            evaluations: Vec::new(),
            index: HashMap::new(),
            to_finish: Vec::new(),
            waiting: Vec::new(),
            component: Vec::new(),
            unclosed: HashMap::new(),
            next_index: 0,
        }
    }

    /// Makes `node`'s evaluation under `view`, whose key `key` homed at `word` the caller has
    /// found unfiled, finishes every evaluation that reaches, and returns `node`'s
    /// handle words.
    pub(super) fn evaluate(
        mut self,
        node: NodeId,
        view: Binding<D>,
        key: ViewKey,
        word: u64,
    ) -> Vec<u64> {
        let words = vec![0; self.bound.graph.node(node).handle_width()];
        let entered = self.entered(node, view, (key, word), words, false, None);
        while let Some(next) = self.to_finish.pop() {
            self.finish(next);
        }
        std::mem::take(&mut self.evaluations[entered].words)
    }

    /// What is known of answered `name` of `binding`'s view of `node`: its evaluation entered, filed
    /// or made, the name settled, and every evaluation that reaches finished.
    pub(super) fn content(
        mut self,
        node: NodeId,
        binding: &Binding<D>,
        name: NameId,
    ) -> Known<D::Content> {
        let at = self.enter(node, binding, None);
        self.settle(Demand::Name(at, name));
        while let Some(next) = self.to_finish.pop() {
            self.finish(next);
        }
        let settled = self.evaluations[at].names[self.position(at, name)];
        settled.expect("a settled name is final").known
    }

    /// The evaluation of `binding`'s view of `node`, entered by the call `by` made from the
    /// evaluation beside it, where one enters it: found in this session, entered filed where the
    /// `Bound` files the view, and otherwise made and queued to finish.
    fn enter(&mut self, node: NodeId, binding: &Binding<D>, by: Option<(EdgeId, usize)>) -> usize {
        let view = self.bound.graph.view(self.domain, node, binding);
        let probe = (node, self.bound.view_key(node, &view, self.domain));
        if let Some(&at) = self.index.get(&probe) {
            return at;
        }
        let (node, key) = probe;
        let word = view_word(node, &key);
        let mut words = vec![0; self.bound.graph.node(node).handle_width()];
        let filed = self.bound.filed(node, &key, word, &mut words);
        self.entered(node, view, (key, word), words, filed, by)
    }

    /// Adds the evaluation of `node` under `view`, keyed `key` and homed at `word`,
    /// holding `words` and entered by the call `by` made from the evaluation beside it: filed, or
    /// queued to finish. Each answered name the view types is final at once.
    fn entered(
        &mut self,
        node: NodeId,
        view: Binding<D>,
        (key, word): (ViewKey, u64),
        words: Vec<u64>,
        filed: bool,
        by: Option<(EdgeId, usize)>,
    ) -> usize {
        let graph = self.bound.graph;
        let binding_node = graph.node(node);
        let lasting = view.iter().all(|(_, known)| match known {
            Known::Content(content) => self.domain.lasts(content),
            Known::Between { bounds, .. } => {
                self.domain.lasts(bounds.lower) && self.domain.lasts(bounds.upper)
            }
            Known::Nothing => true,
        });
        let given = |&name: &NameId| {
            let known = view.get(name)?;
            let resolved = true;
            Some(Settled { known, resolved })
        };
        let names = binding_node.answered().iter().map(given);
        let names = names.collect();
        let at = self.evaluations.len();
        self.evaluations.push(Evaluation {
            node,
            view,
            key: key.clone(),
            word,
            lasting,
            filed,
            loaded: false,
            names,
            answers: vec![None; binding_node.owns().len()],
            borrowed: vec![None; graph.borrows(node).len()],
            words,
            entered: by.map(|(call, _)| call),
        });
        self.index.insert((node, key), at);
        (self.answers).entering(at as u32, by.map(|(call, from)| (call, from as u32)));
        if !filed {
            self.to_finish.push(at);
        }
        at
    }

    /// Settles every demand of evaluation `at`, follows each call it takes, rests its answers and
    /// files its view.
    fn finish(&mut self, at: usize) {
        let graph = self.bound.graph;
        let node = self.evaluations[at].node;
        let binding_node = graph.node(node);
        for &question in binding_node.owns() {
            self.settle(Demand::Question(at, question));
        }
        for &name in binding_node.answered() {
            self.settle(Demand::Name(at, name));
        }
        for &question in graph.borrows(node) {
            self.settle(Demand::Question(at, question));
        }
        self.follow(at);

        let evaluation = &self.evaluations[at];
        let answered: Vec<Answered<D>> = (evaluation.answers.iter())
            .map(|answer| answer.expect("every owned question is settled"))
            .collect();
        self.bound
            .keep(self.resting, node, &evaluation.words, &answered);
        self.bound.file(
            node,
            &evaluation.key,
            evaluation.word,
            evaluation.lasting,
            &evaluation.words,
        );
    }

    /// Enters each callee's evaluation along the calls `at`'s node owns that its answers take.
    fn follow(&mut self, at: usize) {
        let graph = self.bound.graph;
        let node = self.evaluations[at].node;
        let binding = self.binding_of(at);
        for &call in graph.node(node).follows() {
            let taken = match graph.edge(call).on() {
                On::Site(_) => true,
                On::Arm { question, arm } => {
                    let answer = self.answer_of(at, question);
                    answer.and_then(|answer| self.bound.facts.arm(answer)) == Some(arm)
                }
            };
            if taken {
                let passed = graph.passed(self.domain, call, &binding);
                // A call that passes a name no content fits is not followed.
                if graph.passes_nothing(call, &passed) {
                    continue;
                }
                // An onward call is followed where every name its target binds and
                // reads arrives.
                if let Some(target) = graph.edge(call).onward() {
                    let node = graph
                        .node_at(target)
                        .expect("an onward call's target is a node");
                    if self.arrive(node, &passed) {
                        self.bound.walked += 1;
                        self.enter(node, &passed, Some((call, at)));
                    }
                    continue;
                }
                self.bound.walked += 1;
                let entry = graph.entry(graph.edge(call).callee());
                self.enter(entry, &passed, Some((call, at)));
            }
        }
    }

    /// Reads a filed evaluation's owned answers through its handle.
    fn load(&mut self, at: usize) {
        let evaluation = &self.evaluations[at];
        let mut answered = Vec::new();
        self.bound.read(
            self.resting,
            evaluation.node,
            &evaluation.words,
            self.answers,
            &mut answered,
        );
        let evaluation = &mut self.evaluations[at];
        evaluation.answers = answered.into_iter().map(Some).collect();
        evaluation.loaded = true;
    }

    /// The position of answered `name` among `at`'s node's.
    fn position(&self, at: usize, name: NameId) -> usize {
        let node = self.bound.graph.node(self.evaluations[at].node);
        (node.answered().binary_search(&name)).expect("an answered name of the evaluation's node")
    }

    /// Whether every name statement node `node` binds and reads is given, in `given`, a content
    /// that arrives: so an onward call into it is followed.
    fn arrive(&self, node: NodeId, given: &Binding<D>) -> bool {
        let graph = self.bound.graph;
        let relevant = graph.relevant(node);
        graph.node(node).names().iter().all(|&name| {
            relevant.binary_search(&name).is_err()
                || (given.get(name).and_then(Known::content))
                    .is_some_and(|content| self.domain.arrives(name, content))
        })
    }

    /// The view of evaluation `at` with every final answered name of its node.
    fn binding_of(&self, at: usize) -> Binding<D> {
        let evaluation = &self.evaluations[at];
        let answered = self.bound.graph.node(evaluation.node).answered();
        let mut binding = evaluation.view.clone();
        for (&name, settled) in answered.iter().zip(&evaluation.names) {
            if let Some(settled) = settled {
                binding.know(name, settled.known);
            }
        }
        binding
    }

    /// [`Self::binding_of`] kept to `needs`, with each that is an answered name of the node read
    /// at its declared bounds where `declared` says so of what it has settled to, or where it has
    /// not: it lies in the reader's knot.
    fn reading(
        &self,
        at: usize,
        needs: &[NameId],
        declared: impl Fn(NameId, Settled<D::Content>) -> bool,
    ) -> Binding<D> {
        let evaluation = &self.evaluations[at];
        let mut binding = Binding::new();
        for &name in needs {
            let known = if self.bound.graph.answered_at(name) == Some(evaluation.node) {
                let settled = evaluation.names[self.position(at, name)];
                let settled = settled.filter(|&settled| !declared(name, settled));
                settled.map_or_else(|| self.declared(at, name), |settled| settled.known)
            } else {
                (evaluation.view.get(name)).expect("a view holds every name its node reads")
            };
            binding.know(name, known);
        }
        binding
    }

    /// What `question` is asked of in evaluation `at`: an unresolved name of its own text
    /// component is read at its declared bounds.
    fn asking(&self, at: usize, question: QuestionId) -> Binding<D> {
        let graph = self.bound.graph;
        let component = graph.question_component(question);
        self.reading(at, graph.question(question).reads(), |read, settled| {
            !settled.resolved && self.shares(read, component)
        })
    }

    /// What a term or a call that types a name of text component `component` reads of `needs` in
    /// evaluation `at`, to bound it: a name of that component at its declared bounds.
    fn bounding(&self, at: usize, needs: &[NameId], component: Option<ComponentId>) -> Binding<D> {
        self.reading(at, needs, |need, _| self.shares(need, component))
    }

    /// Whether `name` lies in text component `component`.
    fn shares(&self, name: NameId, component: Option<ComponentId>) -> bool {
        component.is_some() && self.bound.graph.name_component(name) == component
    }

    /// Whether every one of `needs` that is an answered name of evaluation `at`'s node is final and
    /// resolved.
    fn resolved(&self, at: usize, needs: &[NameId]) -> bool {
        let node = self.evaluations[at].node;
        (needs.iter())
            .filter(|&&need| self.bound.graph.answered_at(need) == Some(node))
            .all(|&need| {
                let settled = self.evaluations[at].names[self.position(at, need)];
                settled.is_some_and(|settled| settled.resolved)
            })
    }

    /// Whether `name` takes one arm in evaluation `at` over resolved names alone, where its call or
    /// its term reads `needs`, each of them settled or in its knot.
    fn rests_resolved(&self, at: usize, name: NameId, needs: &[NameId]) -> bool {
        let graph = self.bound.graph;
        let reads = (graph.deciding(name)).map_or(&[][..], |by| graph.question(by).reads());
        self.resolved(at, reads) && self.resolved(at, needs)
    }

    /// What `name`, typed by what makes it known as `known`, has computed: unresolved where it lies
    /// in a text component and is not `resolved`.
    fn typed(&self, name: NameId, known: Known<D::Content>, resolved: bool) -> Value<D> {
        match resolved || self.bound.graph.name_component(name).is_none() {
            true => Value::Name(Settled { known, resolved }),
            false => Value::Unresolved,
        }
    }

    /// Whether `name` lies in a text component, so that it is unresolved where a need is.
    fn recurs(&self, name: NameId) -> bool {
        self.bound.graph.name_component(name).is_some()
    }

    /// The edges typing `name` on the arms its deciding question's answer leaves possible in
    /// evaluation `at`, each `None` where the arm gives the name nothing: the one taken, or each
    /// the answer may take. For a name no question decides, its one edge.
    fn possible(&self, at: usize, name: NameId) -> Vec<Option<AnswersId>> {
        let (graph, facts) = (self.bound.graph, self.bound.facts);
        let Some(question) = graph.deciding(name) else {
            return vec![graph.typing(name, None)];
        };
        let Some(answer) = self.answer_of(at, question) else {
            return Vec::new();
        };
        let arms = match facts.arm(answer) {
            Some(arm) => arm..arm + 1,
            None => 0..graph.question(question).branches().len() as u32,
        };
        arms.filter(|&arm| facts.arm(answer).is_some() || facts.may_take(question, answer, arm))
            .map(|arm| graph.typing(name, Some(arm)))
            .collect()
    }

    /// The names of the caller that what `edge` gives a name reads, entering no callee: its
    /// question's reads, what reading the taken name off what its call passes reads, or the names
    /// its term mentions.
    fn arm_needs(&self, edge: AnswersId) -> &'g [NameId] {
        let graph = self.bound.graph;
        match *graph.answers_edge(edge).source() {
            Source::Arm { question, .. } => graph.question(question).reads(),
            Source::Call { .. } | Source::Site { .. } => graph.answers_edge(edge).mentions(),
        }
    }

    /// What is known of answered `name` of evaluation `at` by the arms still possible, each need of
    /// theirs outside its text component final: under the union of their upper bounds and above the
    /// meet of their lower ones, kept inside its declared bounds. An arm no content fits drops out,
    /// and where every one does, or the deciding question reads a name no content fits, none fits
    /// `name`.
    fn by_arms(&self, at: usize, name: NameId) -> Known<D::Content> {
        let graph = self.bound.graph;
        if let Some(question) = graph.deciding(name)
            && self.answer_of(at, question).is_none()
        {
            return Known::Nothing;
        }
        let component = graph.name_component(name);
        let (mut lowers, mut uppers) = (Vec::new(), Vec::new());
        for edge in self.possible(at, name) {
            let known = match edge {
                None => self.declared(at, name),
                Some(edge) => {
                    let reading = self.bounding(at, self.arm_needs(edge), component);
                    match *graph.answers_edge(edge).source() {
                        Source::Arm { content, .. } | Source::Site { content, .. } => {
                            self.applied(at, name, content, &reading)
                        }
                        Source::Call { edge: call, takes } => {
                            let mut binding = self.evaluations[at].view.clone();
                            for (read, known) in reading.iter() {
                                binding.know(read, known);
                            }
                            let passed = graph.passed(self.domain, call, &binding);
                            match graph.passes_nothing(call, &passed) {
                                true => Known::Nothing,
                                false => self.waiting_on(at, name, takes, &passed),
                            }
                        }
                    }
                }
            };
            let bounds = match known {
                Known::Nothing => continue,
                Known::Content(content) => Bounds::point(content),
                Known::Between { bounds, .. } => bounds,
            };
            let ends = bounds.ends(self.domain);
            for (held, end) in [(&mut lowers, ends.lower), (&mut uppers, ends.upper)] {
                let digest = |&content: &D::Content| self.domain.digest(content);
                if !held.iter().map(digest).any(|held| held == digest(&end)) {
                    held.push(end);
                }
            }
        }
        let met = (lowers.into_iter()).reduce(|left, right| self.domain.meet(left, right));
        let (Some(lower), Some(&first)) = (met, uppers.first()) else {
            return Known::Nothing;
        };
        // One content alone is no union: it may be no alternative of one.
        let upper = match uppers.len() {
            1 => first,
            _ => self.domain.union(&uppers),
        };
        let joined = Known::between(self.domain, name, Bounds { lower, upper });
        self.within(at, name, joined)
    }

    /// What is known of answered `name` of evaluation `at` by its declared bounds alone.
    fn declared(&self, at: usize, name: NameId) -> Known<D::Content> {
        let view = &self.evaluations[at].view;
        self.bound.graph.bounded(self.domain, name, view)
    }

    /// `known`, worked out for answered `name` of evaluation `at`, kept inside its declared bounds.
    fn within(&self, at: usize, name: NameId, known: Known<D::Content>) -> Known<D::Content> {
        (self.bound.graph).kept(self.domain, name, known, || self.declared(at, name))
    }

    /// What `term`, over `binding`, makes known of answered `name` of evaluation `at`: nothing
    /// where no content fits a name the term mentions, and the name's declared bounds where the
    /// domain cannot apply it.
    fn applied(
        &self,
        at: usize,
        name: NameId,
        term: Term<D>,
        binding: &Binding<D>,
    ) -> Known<D::Content> {
        let mut nothing = false;
        (self.bound.facts).mentions(term, &mut |mentioned, _| {
            nothing |= binding.get(mentioned) == Some(Known::Nothing);
        });
        if nothing {
            return Known::Nothing;
        }
        match self.domain.apply(term, binding) {
            Some(bounds) => self.within(at, name, Known::between(self.domain, name, bounds)),
            None => self.declared(at, name),
        }
    }

    /// What is known of answered `name` of evaluation `at`, which takes `takes` through a call that
    /// passes `passed`, where `takes` waits on the run: what `takes` is declared at under the call.
    fn waiting_on(
        &self,
        at: usize,
        name: NameId,
        takes: NameId,
        passed: &Binding<D>,
    ) -> Known<D::Content> {
        let taken = self.bound.graph.bounded(self.domain, takes, passed);
        // The unknown is this name's: the callee's is another at every call.
        let taken = match taken {
            Known::Between { bounds, .. } => Known::Between { name, bounds },
            known => known,
        };
        self.within(at, name, taken)
    }

    /// The final answer to `question` in evaluation `at`, owned or borrowed.
    fn answer_of(&self, at: usize, question: QuestionId) -> Answered<D> {
        let evaluation = &self.evaluations[at];
        let graph = self.bound.graph;
        let answer = match graph.node(evaluation.node).owns().binary_search(&question) {
            Ok(position) => evaluation.answers[position],
            Err(_) => {
                let borrows = graph.borrows(evaluation.node);
                let position = borrows
                    .binary_search(&question)
                    .expect("a borrowed question");
                evaluation.borrowed[position]
            }
        };
        answer.expect("a question is settled before its answer is read")
    }

    fn is_final(&self, demand: Demand) -> bool {
        match demand {
            Demand::Name(at, name) => self.evaluations[at].names[self.position(at, name)].is_some(),
            Demand::Question(at, question) => {
                let evaluation = &self.evaluations[at];
                let graph = self.bound.graph;
                match graph.node(evaluation.node).owns().binary_search(&question) {
                    Ok(position) => evaluation.answers[position].is_some(),
                    Err(_) => {
                        let borrows = graph.borrows(evaluation.node);
                        let position = borrows.binary_search(&question);
                        evaluation.borrowed[position.expect("a borrowed question")].is_some()
                    }
                }
            }
        }
    }

    fn lookup(&self, demand: Demand) -> Lookup {
        if self.is_final(demand) {
            Lookup::Final
        } else if let Some(unclosed) = self.unclosed.get(&demand) {
            Lookup::OnStack(unclosed.index)
        } else {
            Lookup::Fresh
        }
    }

    /// Runs demands until `demand` is final.
    fn settle(&mut self, demand: Demand) {
        if self.is_final(demand) {
            return;
        }
        self.push(demand);
        while !self.waiting.is_empty() {
            self.step();
        }
    }

    /// Starts `demand`, fresh, on top of the stack. Only a demand whose name or question lies in
    /// a text component goes on Tarjan's stack and into `unclosed`.
    fn push(&mut self, demand: Demand) {
        let graph = self.bound.graph;
        let phase = match demand {
            Demand::Question(..) => Phase::Reads { next: 0 },
            Demand::Name(_, name) => match graph.deciding(name) {
                Some(_) => Phase::Decide { next: 0 },
                None => match graph.typing(name, None) {
                    None => Phase::Declared,
                    Some(edge) => match *graph.answers_edge(edge).source() {
                        Source::Call { .. } => Phase::View { edge, next: 0 },
                        Source::Site { .. } => Phase::Term { edge, next: 0 },
                        Source::Arm { .. } => unreachable!("an edge on no arm is on a site"),
                    },
                },
            },
        };
        let can_knot = match demand {
            Demand::Name(_, name) => graph.name_component(name).is_some(),
            Demand::Question(_, question) => graph.question_component(question).is_some(),
        };
        if !can_knot {
            debug_assert!(
                self.waiting.iter().all(|waiting| waiting.demand != demand),
                "{demand:?} reached itself, though it lies in no text component"
            );
            let books = None;
            self.waiting.push(Waiting {
                demand,
                phase,
                books,
            });
            return;
        }
        #[cfg(feature = "perf")]
        {
            self.bound.counts.stacked += 1;
        }
        let index = self.next_index;
        self.next_index += 1;
        let books = Some(Books {
            index,
            lowlink: index,
        });
        self.waiting.push(Waiting {
            demand,
            phase,
            books,
        });
        self.component.push(demand);
        let unclosed = Unclosed {
            index,
            needs_itself: false,
            value: None,
        };
        self.unclosed.insert(demand, unclosed);
    }

    /// The top demand reads one on Tarjan's stack: the two lie in one component.
    fn lower(&mut self, index: usize, read: Demand) {
        let top = self.waiting.last_mut().expect("a demand under way");
        // A demand outside every text component that read one on Tarjan's stack would lie in
        // its knot.
        let books = (top.books.as_mut())
            .expect("a demand outside every text component reads only final demands");
        books.lowlink = books.lowlink.min(index);
        if top.demand == read {
            let unclosed = self.unclosed.get_mut(&read).expect("on the stack");
            unclosed.needs_itself = true;
        }
    }

    /// Reads each of `needs`, an answered name of `at`'s node, from `next` on. Returns the
    /// position of the first not yet started, after pushing it, or `None` once all are read.
    fn read_needs(&mut self, at: usize, needs: &[NameId], next: usize) -> Option<usize> {
        let node = self.evaluations[at].node;
        for (position, &name) in needs.iter().enumerate().skip(next) {
            if self.bound.graph.answered_at(name) != Some(node) {
                continue;
            }
            let demand = Demand::Name(at, name);
            match self.lookup(demand) {
                Lookup::Final => {}
                Lookup::OnStack(index) => self.lower(index, demand),
                Lookup::Fresh => {
                    self.push(demand);
                    return Some(position);
                }
            }
        }
        None
    }

    /// Answers `question` in evaluation `at` under what it is asked of ([`Self::asking`]), asking the domain
    /// each declared ask not yet answered in this answer or in a field, and writes each ask an
    /// owned question made in its field. A question that reads a name with no content asks
    /// nothing and has no answer, an owned one setting its own field.
    fn answer(&mut self, at: usize, question: QuestionId) -> Option<SiteAnswer<D>> {
        let graph = self.bound.graph;
        let facts = self.bound.facts;
        let text = graph.question(question);
        let reading = self.asking(at, question);
        let node = graph.node(self.evaluations[at].node);
        let owned = text.owner() == self.evaluations[at].node;
        if reading.nothing_fits(text.reads()) {
            if owned {
                let words = &mut self.evaluations[at].words;
                node.fields[text.unanswered as usize].write(words, 1);
            }
            return None;
        }
        let mut taken: Vec<Option<NameAnswer<D>>> = vec![None; text.asks().len()];
        #[cfg(feature = "perf")]
        let mut asked = 0;
        let domain = self.domain;
        let (words, entered) = (&self.evaluations[at].words, self.evaluations[at].entered);
        let mut serve = |declared: usize| {
            if let Some(answer) = taken[declared] {
                return answer;
            }
            let ask = &text.asks()[declared];
            // A field is the owner's: a borrowed question writes and reads none.
            let held = match owned {
                true => node.fields[text.fields[declared] as usize].read(words),
                false => 0,
            };
            let answer = match held {
                0 => {
                    let read: Vec<_> = (ask.names().iter())
                        .map(|&name| reading.get(name).and_then(Known::read))
                        .map(|read| read.expect("a question reads what it asks of, with content"))
                        .collect();
                    let answer = domain.ask(ask.question(), &read);
                    let index = facts.answer_index(ask.question(), answer);
                    assert!(
                        index < facts.answer_count(ask.question()),
                        "{question:?} asked {:?}, whose answer's index {index} is past its count",
                        ask.question(),
                    );
                    #[cfg(feature = "perf")]
                    {
                        asked += 1;
                    }
                    answer
                }
                held => facts.nth_answer(ask.question(), held as u32 - 1),
            };
            taken[declared] = Some(answer);
            answer
        };
        let answering = Answering {
            entered,
            own: owned.then_some(at as u32),
        };
        let mut doors = Doors::new(question, text.reads(), text.asks(), &mut serve, answering);
        let answer = self.answers.answer(question, &mut doors);
        #[cfg(feature = "perf")]
        {
            self.bound.counts.asks += asked;
            self.bound.counts.runs += 1;
        }
        if owned {
            let words = &mut self.evaluations[at].words;
            for (declared, answer) in taken.iter().enumerate() {
                if let Some(answer) = answer {
                    let question = text.asks()[declared].question();
                    let field = node.fields[text.fields[declared] as usize];
                    let index = facts.answer_index(question, *answer);
                    field.write(words, u64::from(index) + 1);
                }
            }
        }
        Some(answer)
    }

    /// Advances the top demand by one step.
    fn step(&mut self) {
        let graph = self.bound.graph;
        let facts = self.bound.facts;
        let top = *self.waiting.last().expect("a demand under way");
        let set_phase = |this: &mut Self, phase: Phase| {
            let at = this.waiting.len() - 2;
            this.waiting[at].phase = phase;
        };
        match (top.demand, top.phase) {
            (Demand::Question(at, question), Phase::Reads { next }) => {
                let reads = graph.question(question).reads();
                if let Some(position) = self.read_needs(at, reads, next) {
                    set_phase(self, Phase::Reads { next: position });
                    return;
                }
                let answer = self.answer(at, question);
                if let Some(arm) = answer.and_then(|answer| facts.arm(answer)) {
                    assert!(
                        (arm as usize) < graph.question(question).branches().len(),
                        "the answer to {question:?} took arm {arm}, which the text does not lay"
                    );
                }
                self.complete(Value::Question(answer));
            }
            (Demand::Name(at, name), Phase::Decide { next }) => {
                let question = graph.deciding(name).expect("a deciding question");
                let evaluation = &self.evaluations[at];
                let node = evaluation.node;
                if evaluation.filed && graph.question(question).owner() == node {
                    if !evaluation.loaded {
                        self.load(at);
                    }
                    // The question is final at once, so the name reads what it read, and is
                    // unresolved where one of those lies in its knot, as where the question does.
                    let reads = graph.question(question).reads();
                    if let Some(position) = self.read_needs(at, reads, next) {
                        set_phase(self, Phase::Decide { next: position });
                        return;
                    }
                }
                let demand = Demand::Question(at, question);
                match self.lookup(demand) {
                    Lookup::Fresh => self.push(demand),
                    // Its deciding question lies in this name's knot.
                    Lookup::OnStack(index) => {
                        self.lower(index, demand);
                        self.complete(Value::Unresolved);
                    }
                    Lookup::Final => {
                        let resolved = self.rests_resolved(at, name, &[]);
                        let answer = self.answer_of(at, question);
                        let arm = answer.and_then(|answer| facts.arm(answer));
                        if self.recurs(name) && (!resolved || arm.is_none()) {
                            self.complete(Value::Unresolved);
                            return;
                        }
                        // A question that reads a name no content fits has no answer.
                        if answer.is_none() {
                            self.complete(self.typed(name, Known::Nothing, resolved));
                            return;
                        }
                        let Some(arm) = arm else {
                            let top = self.waiting.last_mut().expect("under way");
                            top.phase = Phase::Arms { arm: 0, next: 0 };
                            return;
                        };
                        let Some(edge) = graph.typing(name, Some(arm)) else {
                            self.complete(self.typed(name, self.declared(at, name), resolved));
                            return;
                        };
                        let top = self.waiting.last_mut().expect("under way");
                        top.phase = match *graph.answers_edge(edge).source() {
                            Source::Arm { .. } => Phase::Apply { edge, next: 0 },
                            Source::Call { .. } => Phase::View { edge, next: 0 },
                            Source::Site { .. } => {
                                unreachable!("a name with a deciding question is typed on its arms")
                            }
                        };
                    }
                }
            }
            (Demand::Name(at, name), Phase::Declared) => {
                self.complete(self.typed(name, self.declared(at, name), true));
            }
            (Demand::Name(at, name), Phase::Apply { edge, next }) => {
                let Source::Arm {
                    question, content, ..
                } = *graph.answers_edge(edge).source()
                else {
                    unreachable!("an applied edge sits on an arm")
                };
                let reads = graph.question(question).reads();
                if let Some(position) = self.read_needs(at, reads, next) {
                    set_phase(
                        self,
                        Phase::Apply {
                            edge,
                            next: position,
                        },
                    );
                    return;
                }
                let reading = self.reading(at, reads, |_, _| false);
                let known = self.applied(at, name, content, &reading);
                self.complete(self.typed(name, known, self.rests_resolved(at, name, &[])));
            }
            (Demand::Name(at, name), Phase::Arms { arm, next }) => {
                let component = graph.name_component(name);
                let mut next = next;
                for (position, edge) in self.possible(at, name).into_iter().enumerate().skip(arm) {
                    // A name of its own text component is read at its declared bounds.
                    let needs: Vec<NameId> = (edge.iter())
                        .flat_map(|&edge| self.arm_needs(edge))
                        .filter(|&&need| !self.shares(need, component))
                        .copied()
                        .collect();
                    if let Some(next) = self.read_needs(at, &needs, next) {
                        let arm = position;
                        set_phase(self, Phase::Arms { arm, next });
                        return;
                    }
                    next = 0;
                }
                let known = self.by_arms(at, name);
                let resolved = false;
                self.complete(Value::Name(Settled { known, resolved }));
            }
            (Demand::Name(at, name), Phase::Term { edge, next }) => {
                let mentions = graph.answers_edge(edge).mentions();
                if let Some(position) = self.read_needs(at, mentions, next) {
                    set_phase(
                        self,
                        Phase::Term {
                            edge,
                            next: position,
                        },
                    );
                    return;
                }
                let Source::Site { content, .. } = *graph.answers_edge(edge).source() else {
                    unreachable!("a term sits on a site")
                };
                // The names it mentions still on Tarjan's stack lie in its knot.
                let node = self.evaluations[at].node;
                let knotted: Vec<NameId> = (mentions.iter().copied())
                    .filter(|&mentioned| {
                        graph.answered_at(mentioned) == Some(node)
                            && !self.is_final(Demand::Name(at, mentioned))
                    })
                    .collect();
                if knotted.is_empty() {
                    let reading = self.reading(at, mentions, |_, _| false);
                    let known = self.applied(at, name, content, &reading);
                    let resolved = self.rests_resolved(at, name, mentions);
                    self.complete(self.typed(name, known, resolved));
                    return;
                }
                // A union alternative mentions each name of its knot only as one alternative.
                let mut alternative = true;
                facts.mentions(content, &mut |mentioned, nesting| {
                    if knotted.contains(&mentioned) {
                        alternative &= nesting == Nesting::Alternative;
                    }
                });
                let value = match alternative {
                    true => Value::Alternative,
                    false => Value::Unresolved,
                };
                self.complete(value);
            }
            (Demand::Name(at, name), Phase::View { edge, next }) => {
                let Source::Call { edge: call, takes } = *graph.answers_edge(edge).source() else {
                    unreachable!("a name typed through a call")
                };
                let needs = graph.waits_on(edge);
                if let Some(position) = self.read_needs(at, needs, next) {
                    let phase = Phase::View {
                        edge,
                        next: position,
                    };
                    set_phase(self, phase);
                    return;
                }
                // A passed name still on Tarjan's stack puts this name in its knot.
                let resolved = self.rests_resolved(at, name, needs);
                if self.recurs(name) && !resolved {
                    self.complete(Value::Unresolved);
                    return;
                }
                let passed = graph.passed(self.domain, call, &self.binding_of(at));
                // A call that passes a name no content fits is not entered: nothing is taken.
                if graph.passes_nothing(call, &passed) {
                    self.complete(self.typed(name, Known::Nothing, resolved));
                    return;
                }
                let callee = graph.edge(call).callee();
                let entry = graph.entry(callee);
                if graph.answered_at(takes) == Some(entry) {
                    self.bound.walked += 1;
                    let callee = self.enter(entry, &passed, Some((call, at)));
                    let top = self.waiting.last_mut().expect("under way");
                    top.phase = Phase::Take {
                        callee,
                        takes,
                        resolved,
                    };
                    return;
                }
                if graph.reach(callee, takes).is_some() {
                    let top = self.waiting.last_mut().expect("under way");
                    top.phase = Phase::Onward {
                        call,
                        takes,
                        step: 0,
                        from: None,
                        next: 0,
                        resolved,
                    };
                    return;
                }
                let given =
                    graph.name_site(takes) == Site::Entry(callee) || !graph.inside(callee, takes);
                let (known, resolved) = match passed.get(takes) {
                    Some(known) if given => (self.within(at, name, known), resolved),
                    // A name the call leaves open, or the callee binds later, waits on the run.
                    _ => (self.waiting_on(at, name, takes, &passed), false),
                };
                self.complete(self.typed(name, known, resolved));
            }
            (
                Demand::Name(at, name),
                Phase::Onward {
                    call,
                    takes,
                    step,
                    from,
                    next,
                    mut resolved,
                },
            ) => {
                let callee = graph.edge(call).callee();
                let (_, chain) = graph.reach(callee, takes).expect("a reached node");
                if step == chain.len() {
                    let callee = from.expect("the chain's last target");
                    let top = self.waiting.last_mut().expect("under way");
                    top.phase = Phase::Take {
                        callee,
                        takes,
                        resolved,
                    };
                    return;
                }
                let onward = chain[step];
                // The owner's evaluation: the callee's entry's or an earlier target's; an owner
                // before the callee's entry is read off what the call passes.
                let passed = |this: &Self| graph.passed(this.domain, call, &this.binding_of(at));
                let owner = match (step, graph.owned_inside(onward)) {
                    (0, true) => {
                        let passed = passed(self);
                        self.bound.walked += 1;
                        Some(self.enter(graph.entry(callee), &passed, Some((call, at))))
                    }
                    (0, false) => None,
                    _ => from,
                };
                let binding = match owner {
                    Some(owner) => {
                        let needs = graph.edge(onward).passes();
                        if let Some(position) = self.read_needs(owner, needs, next) {
                            let phase = Phase::Onward {
                                call,
                                takes,
                                step,
                                from,
                                next: position,
                                resolved,
                            };
                            set_phase(self, phase);
                            return;
                        }
                        resolved &= self.resolved(owner, needs);
                        if self.recurs(name) && !resolved {
                            self.complete(Value::Unresolved);
                            return;
                        }
                        self.binding_of(owner)
                    }
                    None => passed(self),
                };
                let target = graph.edge(onward).onward().expect("an onward call");
                let node = graph
                    .node_at(target)
                    .expect("an onward call's target is a node");
                let given = graph.passed(self.domain, onward, &binding);
                if graph.passes_nothing(onward, &given) {
                    self.complete(self.typed(name, Known::Nothing, resolved));
                    return;
                }
                if !self.arrive(node, &given) {
                    let known = self.waiting_on(at, name, takes, &passed(self));
                    self.complete(self.typed(name, known, false));
                    return;
                }
                self.bound.walked += 1;
                let by = (onward, owner.unwrap_or(at));
                let entered = self.enter(node, &given, Some(by));
                let top = self.waiting.last_mut().expect("under way");
                top.phase = Phase::Onward {
                    call,
                    takes,
                    step: step + 1,
                    from: Some(entered),
                    next: 0,
                    resolved,
                };
            }
            (
                Demand::Name(at, name),
                Phase::Take {
                    callee,
                    takes,
                    resolved,
                },
            ) => {
                let demand = Demand::Name(callee, takes);
                match self.lookup(demand) {
                    Lookup::Fresh => self.push(demand),
                    // In this name's knot: it takes, and is typed once the knot closes.
                    Lookup::OnStack(index) => {
                        self.lower(index, demand);
                        self.complete(Value::Takes);
                    }
                    Lookup::Final => {
                        let position = self.position(callee, takes);
                        let taken = self.evaluations[callee].names[position];
                        let taken = taken.expect("a final name");
                        let known = self.within(at, name, taken.known);
                        self.complete(self.typed(name, known, resolved && taken.resolved));
                    }
                }
            }
            (demand, phase) => unreachable!("{demand:?} has no phase {phase:?}"),
        }
    }

    /// The top demand is done. One outside every text component is final at once. One on
    /// Tarjan's stack closes its component where it is the component's root: a knot that carries
    /// one type gives every name that type ([`Self::knot_type`]), and any other leaves each
    /// unresolved. A name left unresolved is next to be bounded by its arms.
    fn complete(&mut self, value: Value<D>) {
        let done = self.waiting.pop().expect("a demand under way");
        let Some(books) = done.books else {
            self.finalize(done.demand, value);
            return;
        };
        let unclosed = self.unclosed.get_mut(&done.demand).expect("on the stack");
        unclosed.value = Some(value);
        if let Some(parent) = self.waiting.last_mut() {
            match &mut parent.books {
                Some(parent) => parent.lowlink = parent.lowlink.min(books.lowlink),
                // A demand in no knot pushes only demands whose components close under it.
                None => debug_assert_eq!(books.lowlink, books.index),
            }
        }
        if books.lowlink != books.index {
            return;
        }
        let root = (self.component.iter())
            .rposition(|&demand| demand == done.demand)
            .expect("the root is on Tarjan's stack");
        let members: Vec<Demand> = self.component.drain(root..).collect();
        let alone = members.len() == 1;
        let knot = !alone || self.unclosed[&members[0]].needs_itself;
        let one_type = knot
            && (members.iter()).all(|member| {
                matches!(
                    self.unclosed[member].value,
                    Some(Value::Takes | Value::Alternative)
                )
            });
        #[cfg(feature = "perf")]
        {
            match (knot, one_type) {
                (true, true) => self.bound.counts.knots_of_one_type += 1,
                (true, false) => self.bound.counts.other_knots += 1,
                (false, _) => {}
            }
        }
        let typed = if one_type {
            self.knot_type(&members)
        } else {
            None
        };
        // Each member's share of the one content, kept inside its bounds: the members share it, so
        // where one's bounds leave it none, every member has none.
        let kept: Option<Vec<Known<D::Content>>> = typed.map(|known| {
            let mut kept: Vec<_> = (members.iter())
                .map(|member| match *member {
                    Demand::Name(at, name) => self.within(at, name, known),
                    Demand::Question(..) => known,
                })
                .collect();
            if kept.contains(&Known::Nothing) {
                kept.fill(Known::Nothing);
            }
            kept
        });
        for (index, member) in members.into_iter().enumerate() {
            let unclosed = self.unclosed.remove(&member).expect("on the stack");
            let value = unclosed
                .value
                .expect("every member of a closed component is done");
            // A name keeps what it computed only where it closed alone and did not need itself.
            let value = match (member, value, &kept) {
                (Demand::Question(..), value, _) => value,
                (Demand::Name(..), Value::Name(settled), _) if !knot => Value::Name(settled),
                (Demand::Name(..), _, Some(kept)) => Value::Name(Settled {
                    known: kept[index],
                    resolved: true,
                }),
                // It reads only names outside its text component, which lie in no knot with it.
                (Demand::Name(..), ..) => {
                    self.waiting.push(Waiting {
                        demand: member,
                        phase: Phase::Arms { arm: 0, next: 0 },
                        books: None,
                    });
                    continue;
                }
            };
            self.finalize(member, value);
        }
    }

    /// The one type a knot of takes and union alternatives carries: the union of the alternatives
    /// it reaches from outside. Each union alternative's term is applied with every name of the
    /// knot it mentions bound to the empty union, and what is left, unless it is the empty union,
    /// is one alternative, kept once and in digest order. No content where an alternative mentions
    /// a name outside the knot with none, which no member then has. `None` where none is left,
    /// where the domain cannot apply a term, or where an alternative rests on an unresolved name or
    /// mentions an open one, whose content may yet be another: each name is then unresolved.
    fn knot_type(&self, members: &[Demand]) -> Option<Known<D::Content>> {
        let graph = self.bound.graph;
        let empty = self.domain.union(&[]);
        let nothing = self.domain.digest(empty);
        let mut outside: Vec<(u128, D::Content)> = Vec::new();
        let mut open = false;
        for &member in members {
            let Demand::Name(at, name) = member else {
                unreachable!("a knot that carries one type holds only names")
            };
            if !matches!(self.unclosed[&member].value, Some(Value::Alternative)) {
                continue;
            }
            let edge = graph
                .typing(name, None)
                .expect("a union alternative is typed on a site");
            let Source::Site { content, .. } = *graph.answers_edge(edge).source() else {
                unreachable!("a union alternative is typed on a site")
            };
            let mentions = graph.answers_edge(edge).mentions();
            let node = self.evaluations[at].node;
            let mut binding = self.reading(at, mentions, |_, _| false);
            for &mentioned in mentions {
                // A name of this node not yet final lies in the knot: every need outside a
                // closing component is final.
                if graph.answered_at(mentioned) == Some(node)
                    && !self.is_final(Demand::Name(at, mentioned))
                {
                    binding.bind(mentioned, empty);
                } else if !self.resolved(at, &[mentioned]) {
                    open = true;
                }
            }
            if binding.nothing_fits(mentions) {
                return Some(Known::Nothing);
            }
            let Some(Bounds { lower, upper: left }) = self.domain.apply(content, &binding) else {
                open = true;
                continue;
            };
            let ends = Bounds { lower, upper: left }.ends(self.domain);
            let digest = self.domain.digest(left);
            let one = |left, right| self.domain.digest(left) == self.domain.digest(right);
            if !one(lower, left) || !one(ends.lower, ends.upper) {
                open = true;
            } else if digest != nothing && outside.iter().all(|&(held, _)| held != digest) {
                outside.push((digest, left));
            }
        }
        outside.sort_unstable_by_key(|&(digest, _)| digest);
        let alternatives: Vec<D::Content> = (outside.into_iter()).map(|(_, left)| left).collect();
        (!open && !alternatives.is_empty())
            .then(|| Known::Content(self.domain.union(&alternatives)))
    }

    /// Writes `demand`'s final `value` into its evaluation.
    fn finalize(&mut self, demand: Demand, value: Value<D>) {
        let graph = self.bound.graph;
        match (demand, value) {
            (Demand::Question(at, question), Value::Question(answer)) => {
                let evaluation = &mut self.evaluations[at];
                match graph.node(evaluation.node).owns().binary_search(&question) {
                    Ok(position) => evaluation.answers[position] = Some(answer),
                    Err(_) => {
                        let borrows = graph.borrows(evaluation.node);
                        let position = borrows.binary_search(&question);
                        let position = position.expect("a borrowed question");
                        evaluation.borrowed[position] = Some(answer);
                    }
                }
            }
            (Demand::Name(at, name), Value::Name(settled)) => {
                let position = self.position(at, name);
                self.evaluations[at].names[position] = Some(settled);
            }
            _ => unreachable!("a final value is a name's content or a question's answer"),
        }
    }
}
