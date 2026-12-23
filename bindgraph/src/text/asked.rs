//! A text built as it is asked: names described when first needed, asks answered from bounds, and
//! the bounds of a closed recursion narrowed by evaluating it once.
//!
//! A name [`Text::later`] mints is described when something first needs it: an ask over it or
//! over a name that needs it ([`Text::ask`]), a first need the embedder names ([`Text::describe`]),
//! or the finish ([`Text::finish_described`]). What a name **needs** is what its content can
//! depend on: the names its bounds mention, its edges' terms mention and its deciding question
//! reads, through a call the call's mapped names and mentions, its selecting question's reads,
//! the callee name it takes and the callee's body, and the names every ask kept while it was
//! described reads.
//!
//! The builder walks those needs as it describes, by Tarjan's algorithm over an explicit stack of
//! steps, so a chain of needs as long as the text takes no native stack. A description is a step
//! of the walk: a name asked for while it is being described lies on the walk's stack, so the two
//! lie in one component, a knot. Only an ask the describer makes inside a description runs a walk
//! nested in that description. When a component's root finishes, the component is
//! **closed**: everything its names need is described, and none of it is being described. A
//! component that reaches an eager name ([`Text::name`], [`Text::answered_name`]) is closed open.
//!
//! **A question being written** in a description is a node of the walk too, from the walk's next
//! step: a name the describer says it is to type ([`Text::awaits`]) needs it, as does the name
//! whose description started it, and once it is written, at the walk's next step, it needs what
//! it reads and what each name waiting on it needs, typed by then. So the names a question types
//! close with what they read, whichever of them started it, and the components are those every
//! edge known at once would give. Drafts are written innermost first.
//!
//! **A callee's body** is a node of the walk too, described whole ([`Describe::describe_body`])
//! when a name typed through a call into it first needs it: a take that enters the callee waits
//! on every name the callee inherits, and a question written there later could add one. Once
//! described, it needs each body it encloses or calls and every name its sites type or read, and
//! nothing more is written at its sites ([`Text::whole`]). While a question is being written at
//! one of its sites, the body waits: the visit folds into the question's starter, which needs the
//! body once its own description ends. Where no description started the question, the name
//! that needs the body is never closed, as one that needs an eager name is not. A body is never a
//! member a closing narrows.
//!
//! **An ask** over names each closed and not open is answered from their declared bounds, by
//! [`Graph::bounded`](crate::Graph)'s rule: the domain is asked with each name read at its bounds,
//! and the answer is given where it [settles](crate::Facts::settles). Otherwise the ask is kept for
//! the question being written. Since no name leaves its declared bounds, an answer from them is
//! the one every binding the text can give makes.
//!
//! **Closing narrows.** A closed component that is not open, and holds a name typed through a call
//! or a cycle, is laid in a scratch text once and evaluated with nothing bound: its own names with
//! their edges, the calls and questions those hang on, and every name they reach an answered name
//! with no edge, at its bounds ([scratch.rs](scratch.rs)). Each member's result goes back to the
//! describer ([`Describe::narrowed`]), whose bounds, written over site names the member's edges
//! and bounds mention, narrow the member's own. So a knot that carries one type is answered from
//! that type, and a call's result from its callee's result with the argument written in. Under
//! every binding the text can give, a member lies within what the scratch gives it, since every
//! name it reads lies within its declared bounds and binding more only narrows
//! ([the crate's README](../../README.md#built-as-it-is-asked)).

use std::collections::BTreeSet;

use bumpstorage::Bump;

use super::{Draft, DraftNode, DraftWritten, NameText, OnText, SourceText, State, Text, Walked};
use crate::domain::{Answers, Binding, Bounds, Domain, Facts, Kept, Known, Read};
use crate::graph::{Edge, Graph, LayError};
use crate::id::{BodyId, NameId, QuestionId};

/// The embedder's describer: what describes a name [`Text::later`] minted when it is first needed,
/// and what the builder reads to answer an ask and to close a recursion.
pub trait Describe<D: Domain> {
    /// The answer function a closing evaluation runs.
    type Answers: Answers<D::Facts>;

    /// The facts the text is laid over, the domain asks are answered in, and the answer function.
    fn reading(&mut self) -> (&D::Facts, &D, &mut Self::Answers);

    /// Describes `name`: [`Text::describe_site`] or [`Text::describe_answered`], then the edges
    /// that type it and the question that decides it, asking through `text` what it needs to.
    fn describe(&mut self, text: &mut Text<<D::Facts as Facts>::Kept>, name: NameId);

    /// Describes `body` whole: writes every question at its sites, and lays every call, onward
    /// call and `AnswersName` edge there, asking through `text` what it needs to. The names they
    /// type need not be described. Once it returns, nothing more is written at `body`'s sites.
    fn describe_body(&mut self, text: &mut Text<<D::Facts as Facts>::Kept>, body: BodyId);

    /// The bounds `name`, a member of a closed recursion or typed through a call, is declared at
    /// again, given what evaluating its closed part with nothing bound makes known of it. They
    /// may mention the site names its edges and bounds mention, so a call writes its argument in.
    /// `None` keeps the bounds it has.
    fn narrowed(
        &mut self,
        name: NameId,
        known: Known<D::Content>,
    ) -> Option<Bounds<<<D::Facts as Facts>::Kept as Kept>::Term>>;
}

/// One step of the describe walk, on the walk's own stack.
enum Step {
    /// Walks the written drafts' needs, then numbers the drafts being written.
    Settle,
    /// Describes a name where it is pending.
    Visit(NameId),
    /// Describes a body whole where it is pending and no question is being written at its sites.
    VisitBody(BodyId),
    /// A name described at its index: what it needs is opened.
    Described(NameId, usize),
    /// A body described whole at its index: what it needs is opened.
    BodyDescribed(BodyId, usize),
    /// A node whose needs are being walked.
    Needs(Needs),
}

/// What a node of the walk needs: a name, or a body described whole.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Need {
    Name(NameId),
    Body(BodyId),
}

/// A node of the walk, a name, a written draft or a body, with what it needs and how far they
/// are walked.
struct Needs {
    node: Walked,
    index: usize,
    lowlink: usize,
    open: bool,
    needs: Vec<Need>,
    /// The next need to visit; the one before it was the last visited.
    next: usize,
}

impl<K: Kept> Text<K> {
    /// Asks `asked` of `names`, in order, for `draft`. Each name not yet described is described
    /// now. Where every name is closed, none reaching an eager name, and the answer read off
    /// their declared bounds settles, gives it and keeps nothing. Otherwise keeps the ask for the
    /// question `draft` writes, and gives `None`.
    pub fn ask<D, X>(
        &mut self,
        describer: &mut X,
        draft: &mut Draft<K>,
        names: &[NameId],
        asked: K::NameQuestion,
    ) -> Option<K::NameAnswer>
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        for &name in names {
            self.check_name(name);
        }
        self.settle(describer);
        for &name in names {
            self.visit(describer, name);
        }
        let closed = |name: &NameId| self.states[name.index()] == State::Closed { open: false };
        if names.iter().all(closed) {
            let (facts, domain, _) = describer.reading();
            let mut binding = Binding::new();
            let read: Option<Vec<Read<D::Content>>> = (names.iter())
                .map(|&name| self.at_bounds(facts, domain, name, &mut binding)?.read())
                .collect();
            if let Some(read) = read {
                let answer = domain.ask(asked, &read);
                if facts.settles(asked, answer) {
                    return Some(answer);
                }
            }
        }
        self.keep(draft, names, asked);
        None
    }

    /// Describes `name` where it is not yet described: its first need, which the embedder names.
    pub fn describe<D, X>(&mut self, describer: &mut X, name: NameId)
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        self.check_name(name);
        self.visit(describer, name);
    }

    /// Describes every name not yet described, in `NameId` order, then finishes the text into
    /// `graph`, working in `scratch` ([`Text::finish`]).
    pub fn finish_described<'g, D, X>(
        mut self,
        describer: &mut X,
        graph: &'g Bump,
        scratch: &Bump,
    ) -> Result<Graph<'g, K>, LayError>
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        for index in 0..self.names.len() {
            self.visit(describer, NameId::new(index));
        }
        let (facts, _, _) = describer.reading();
        self.finish(facts, graph, scratch)
    }

    /// What closing recursions has cost so far.
    #[cfg(feature = "perf")]
    pub fn built(&self) -> crate::text::Built {
        self.built
    }

    /// Whether `name` is closed, everything it needs described, none of it eager.
    pub fn closed(&self, name: NameId) -> bool {
        self.states[name.index()] == State::Closed { open: false }
    }

    /// Visits `name`: describes it where it is pending, then walks what it needs, and closes its
    /// component where it is the component's root.
    fn visit<D, X>(&mut self, describer: &mut X, name: NameId)
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        self.walk(describer, vec![Step::Visit(name), Step::Settle]);
    }

    /// Runs the walk's steps, the last pushed first, until none is left. Each step runs to its
    /// end or pushes what it waits on above itself, so a chain of needs as long as the text takes
    /// no stack of its own; only an ask the describer makes inside a description nests a walk.
    fn walk<D, X>(&mut self, describer: &mut X, mut steps: Vec<Step>)
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        while let Some(step) = steps.pop() {
            match step {
                Step::Settle => self.settle_step(describer, &mut steps),
                Step::Visit(name) => self.describe_step(describer, name, &mut steps),
                Step::VisitBody(body) => self.body_step(describer, body, &mut steps),
                Step::Described(name, index) => {
                    let node = self.described(describer, name, index);
                    steps.push(Step::Needs(node));
                }
                Step::BodyDescribed(body, index) => {
                    let node = self.body_described(describer, body, index);
                    steps.push(Step::Needs(node));
                }
                Step::Needs(mut node) => {
                    // Back from visiting the need before the next: fold in what it gave.
                    if let Some(&need) = node.next.checked_sub(1).map(|at| &node.needs[at]) {
                        self.reached(need, &mut node.lowlink, &mut node.open);
                    }
                    match node.needs.get(node.next) {
                        Some(&need) => {
                            node.next += 1;
                            let visit = match need {
                                Need::Name(name) => Step::Visit(name),
                                Need::Body(body) => Step::VisitBody(body),
                            };
                            steps.extend([Step::Needs(node), visit, Step::Settle]);
                        }
                        None => self.leave(describer, node),
                    }
                }
            }
        }
    }

    /// Describes `name` where it is pending, its first settle done, and pushes what follows.
    fn describe_step<D, X>(&mut self, describer: &mut X, name: NameId, steps: &mut Vec<Step>)
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        if self.states[name.index()] != State::Pending {
            return;
        }
        let index = self.next_index;
        self.next_index += 1;
        self.states[name.index()] = State::Stacked {
            index,
            lowlink: index,
            described: false,
            open: false,
        };
        self.stack.push(Walked::Name(name));
        self.describing.push(Walked::Name(name));
        describer.describe(self, name);
        self.describing.pop();
        steps.extend([Step::Described(name, index), Step::Settle]);
    }

    /// The drafts being written at `body`'s sites.
    fn writing_at(&self, body: BodyId) -> impl Iterator<Item = &super::DraftWalk> {
        (self.drafts.iter()).filter(move |walk| walk.written.is_none() && walk.site.body() == body)
    }

    /// Describes `body` whole where it is pending, its first settle done, and pushes what follows.
    /// Where a question is being written at one of its sites, the body waits for it: the visit
    /// folds into the question's starter, which needs the body once its own description ends.
    fn body_step<D, X>(&mut self, describer: &mut X, body: BodyId, steps: &mut Vec<Step>)
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        if self.body_states[body.index()] != State::Pending {
            return;
        }
        let writing: Vec<Option<Walked>> = self.writing_at(body).map(|walk| walk.starter).collect();
        if !writing.is_empty() {
            for starter in writing.into_iter().flatten() {
                if !self.folded.contains(&(starter, body)) {
                    self.folded.push((starter, body));
                }
            }
            return;
        }
        let index = self.next_index;
        self.next_index += 1;
        self.body_states[body.index()] = State::Stacked {
            index,
            lowlink: index,
            described: false,
            open: false,
        };
        self.stack.push(Walked::Body(body));
        self.describing.push(Walked::Body(body));
        describer.describe_body(self, body);
        self.describing.pop();
        assert!(
            (self.drafts.iter())
                .all(|walk| walk.starter != Some(Walked::Body(body)) || walk.written.is_some()),
            "a draft started describing {body:?} is written before the description ends"
        );
        let State::Stacked { lowlink, open, .. } = self.body_states[body.index()] else {
            unreachable!("{body:?} stays on the stack while it is described")
        };
        self.body_states[body.index()] = State::Stacked {
            index,
            lowlink,
            described: true,
            open,
        };
        steps.extend([Step::BodyDescribed(body, index), Step::Settle]);
    }

    /// The node `body`, described whole at `index`, its second settle done: every body it encloses
    /// or calls, and every name its sites type or read, with the drafts it started folded in.
    fn body_described<D, X>(&mut self, describer: &mut X, body: BodyId, index: usize) -> Needs
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        let State::Stacked { lowlink, open, .. } = self.body_states[body.index()] else {
            unreachable!("{body:?} stays on the stack while it is walked")
        };
        let (mut lowlink, mut open) = (lowlink, open);
        for walk in &self.drafts {
            if walk.starter == Some(Walked::Body(body))
                && let Some(node) = walk.node
            {
                lowlink = lowlink.min(node.lowlink);
                open |= node.open;
            }
        }
        let mut needs = self.body_needs(describer.reading().0, body);
        self.unfold(Walked::Body(body), &mut needs);
        Needs {
            node: Walked::Body(body),
            index,
            lowlink,
            open,
            needs,
            next: 0,
        }
    }

    /// Adds to `needs` each body `starter` needs once its description ends, and forgets them.
    fn unfold(&mut self, starter: Walked, needs: &mut Vec<Need>) {
        self.folded.retain(|&(held, body)| {
            if held != starter {
                return true;
            }
            if !needs.contains(&Need::Body(body)) {
                needs.push(Need::Body(body));
            }
            false
        });
    }

    /// What `body`, described whole, needs: each body it directly encloses and the callee of each
    /// call at its sites, each name typed there, and every name read there: each question's
    /// reads, each call's mapped names and what its terms mention, and each name taken.
    fn body_needs(&self, facts: &impl Facts<Kept = K>, body: BodyId) -> Vec<Need> {
        let mut needs: Vec<Need> = Vec::new();
        // A body's needs can be many, so repeats are told by set.
        let mut seen: BTreeSet<Need> = BTreeSet::new();
        let mut add = |need: Need| {
            let off = matches!(need, Need::Name(name) if name.index() >= self.names.len());
            if !off && seen.insert(need) {
                needs.push(need);
            }
        };
        let parts = &self.parts[body.index()];
        for &inner in &parts.bodies {
            add(Need::Body(inner));
        }
        for &call in &parts.calls {
            let call = &self.edges[call.index()];
            if call.onward().is_none() {
                add(Need::Body(call.callee()));
            }
            for &(mapped, term) in &call.mapping {
                add(Need::Name(mapped));
                facts.mentions(term, &mut |name, _| add(Need::Name(name)));
            }
        }
        for &question in &parts.questions {
            for read in self.reads_now(facts, question) {
                add(Need::Name(read));
            }
        }
        for &typed in &parts.typed {
            let answer = &self.answers[typed.index()];
            add(Need::Name(answer.name));
            if let SourceText::Call { takes, .. } = answer.source {
                add(Need::Name(takes));
            }
        }
        needs
    }

    /// The node `name`, described at `index`, its second settle done: what it needs, with the
    /// drafts it waits on or started folded in.
    fn described<D, X>(&mut self, describer: &mut X, name: NameId, index: usize) -> Needs
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        assert!(
            (self.drafts.iter())
                .all(|walk| walk.starter != Some(Walked::Name(name)) || walk.written.is_some()),
            "a draft started describing {name:?} is written before the description ends"
        );
        assert_ne!(
            self.names[name.index()],
            NameText::Pending,
            "describing {name:?} gives it a site or makes it answered"
        );
        let State::Stacked { lowlink, open, .. } = self.states[name.index()] else {
            unreachable!("{name:?} stays on the stack while it is described")
        };
        let (mut lowlink, mut open) = (lowlink, open);
        // A name waiting on a draft needs it, and so does the name that started one.
        let awaited = self.awaits[name.index()];
        for walk in &self.drafts {
            if (awaited == Some(walk.key) || walk.starter == Some(Walked::Name(name)))
                && let Some(node) = walk.node
            {
                lowlink = lowlink.min(node.lowlink);
                open |= node.open;
            }
        }
        let mut needs = self.walk_needs(describer.reading().0, name);
        self.unfold(Walked::Name(name), &mut needs);
        Needs {
            node: Walked::Name(name),
            index,
            lowlink,
            open,
            needs,
            next: 0,
        }
    }

    /// Leaves `node`, its needs walked: records what it reached, and closes its component where
    /// it is the root.
    fn leave<D, X>(&mut self, describer: &mut X, node: Needs)
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        let Needs {
            index,
            lowlink,
            open,
            ..
        } = node;
        match node.node {
            Walked::Name(name) => {
                self.states[name.index()] = State::Stacked {
                    index,
                    lowlink,
                    described: true,
                    open,
                };
            }
            Walked::Draft(key) => {
                let walk = (self.drafts.iter_mut())
                    .find(|walk| walk.key == key)
                    .expect("a draft being completed stays walked");
                walk.node = Some(DraftNode {
                    index,
                    lowlink,
                    open,
                });
                walk.walking = false;
            }
            Walked::Body(body) => {
                self.body_states[body.index()] = State::Stacked {
                    index,
                    lowlink,
                    described: true,
                    open,
                };
            }
        }
        if lowlink == index {
            self.pop(describer, node.node);
        }
    }

    /// Folds what the walk knows of `need`, just visited, into a node's lowlink and openness. A
    /// body left pending waits for the questions being written at its sites: it is reached
    /// through their starters, and leaves the node open, never closed, where one was started
    /// outside every description.
    fn reached(&self, need: Need, lowlink: &mut usize, open: &mut bool) {
        let state = match need {
            Need::Name(name) => self.states[name.index()],
            Need::Body(body) => self.body_states[body.index()],
        };
        match state {
            State::Stacked { lowlink: low, .. } => *lowlink = (*lowlink).min(low),
            State::Closed { open: reaches } => *open |= reaches,
            State::Eager => *open = true,
            State::Pending => {
                let Need::Body(body) = need else {
                    unreachable!("{need:?} was just visited")
                };
                for walk in self.writing_at(body) {
                    let starter = match walk.starter {
                        Some(Walked::Name(name)) => self.states[name.index()],
                        Some(Walked::Body(body)) => self.body_states[body.index()],
                        Some(Walked::Draft(_)) => unreachable!("a draft starts no draft"),
                        None => {
                            *open = true;
                            continue;
                        }
                    };
                    let State::Stacked { lowlink: low, .. } = starter else {
                        unreachable!("a draft's starter is described while the draft is written")
                    };
                    *lowlink = (*lowlink).min(low);
                }
            }
        }
    }

    /// Pops the component `root` roots off the walk's stack and closes its names, open where one
    /// of its names or drafts is.
    fn pop<D, X>(&mut self, describer: &mut X, root: Walked)
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        let at = (self.stack.iter())
            .rposition(|&held| held == root)
            .expect("a root is on the stack");
        let popped = self.stack.split_off(at);
        let mut members = Vec::with_capacity(popped.len());
        let mut bodies = Vec::new();
        let mut open = false;
        for held in popped {
            match held {
                Walked::Body(body) => {
                    open |= matches!(
                        self.body_states[body.index()],
                        State::Stacked { open: true, .. }
                    );
                    bodies.push(body);
                }
                Walked::Name(member) => {
                    open |= matches!(
                        self.states[member.index()],
                        State::Stacked { open: true, .. }
                    );
                    members.push(member);
                }
                Walked::Draft(key) => {
                    let at = (self.drafts.iter())
                        .position(|walk| walk.key == key)
                        .expect("a draft on the stack is walked");
                    let walk = self.drafts.remove(at);
                    assert!(
                        walk.completed,
                        "a draft is written before every draft started before it in a description"
                    );
                    open |= walk.node.is_some_and(|node| node.open);
                }
            }
        }
        for member in &members {
            self.states[member.index()] = State::Closed { open };
        }
        for body in bodies {
            self.body_states[body.index()] = State::Closed { open };
        }
        #[cfg(test)]
        if !members.is_empty() {
            self.closings.push(members.clone());
        }
        if !open && !members.is_empty() {
            self.close(describer, &members);
        }
    }

    /// What the walk does first at each step: walks each written draft's needs, the latest
    /// first, then gives each draft being written in a description its node. Since the describer
    /// lays a question's edges before it next asks, a written draft's names are typed by then,
    /// and what the walk pushed since the draft's node is what the draft's asks reached.
    fn settle<D, X>(&mut self, describer: &mut X)
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        self.walk(describer, vec![Step::Settle]);
    }

    /// One step of settling: starts walking the latest written draft's needs, to settle again
    /// once they are walked, or where none is left, numbers the drafts being written.
    fn settle_step<D, X>(&mut self, describer: &mut X, steps: &mut Vec<Step>)
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        if let Some(at) =
            (self.drafts.iter()).rposition(|walk| walk.written.is_some() && !walk.completed)
        {
            steps.push(Step::Settle);
            if self.drafts[at].node.is_none() {
                // Nothing was asked while it was written, so it is no node.
                self.drafts.remove(at);
                return;
            }
            let node = self.completing(describer, at);
            steps.push(Step::Needs(node));
            return;
        }
        // A draft started after one whose needs are being walked is not reached by them.
        if self.drafts.iter().any(|walk| walk.walking) {
            return;
        }
        for walk in &mut self.drafts {
            if walk.starter.is_some() && walk.node.is_none() && walk.written.is_none() {
                let index = self.next_index;
                self.next_index += 1;
                walk.node = Some(DraftNode {
                    index,
                    lowlink: index,
                    open: false,
                });
                self.stack.push(Walked::Draft(walk.key));
            }
        }
    }

    /// The written draft at `at` as a node whose needs are to be walked: what its question reads,
    /// where it kept one, and what each name waiting on it needs, now typed. Its waiters take no
    /// more edges.
    fn completing<D, X>(&mut self, describer: &mut X, at: usize) -> Needs
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        self.drafts[at].completed = true;
        self.drafts[at].walking = true;
        let facts = describer.reading().0;
        let mut needs: Vec<Need> = match &self.drafts[at].written {
            Some(DraftWritten::Kept(question)) => (self.reads_now(facts, *question).into_iter())
                .filter(|read| read.index() < self.names.len())
                .map(Need::Name)
                .collect(),
            Some(DraftWritten::Answered) => Vec::new(),
            None => unreachable!("only a written draft is completed"),
        };
        let waiters = std::mem::take(&mut self.drafts[at].waiters);
        for &waiter in &waiters {
            needs.extend(self.walk_needs(facts, waiter));
            self.awaits[waiter.index()] = None;
        }
        let node = self.drafts[at].node.expect("a completed draft is a node");
        Needs {
            node: Walked::Draft(self.drafts[at].key),
            index: node.index,
            lowlink: node.lowlink,
            open: node.open,
            needs,
            next: 0,
        }
    }

    /// The names `name` needs, described as it is now, in the order found and without repeats:
    /// what its bounds, edges and kept asks need.
    pub(super) fn needs(&self, facts: &impl Facts<Kept = K>, name: NameId) -> Vec<NameId> {
        let mut needs: Vec<NameId> = Vec::new();
        let mut add = |name: NameId| {
            if !needs.contains(&name) {
                needs.push(name);
            }
        };
        let mentions = |term: K::Term, add: &mut dyn FnMut(NameId)| {
            facts.mentions(term, &mut |name, _| add(name));
        };
        if let Some(bounds) = self.bounds[name.index()] {
            mentions(bounds.lower, &mut add);
            mentions(bounds.upper, &mut add);
        }
        for &edge in &self.typing[name.index()] {
            match self.answers[edge.index()].source {
                SourceText::Arm { question, .. } => {
                    self.reads_now(facts, question)
                        .into_iter()
                        .for_each(&mut add);
                }
                SourceText::Site { content, .. } => mentions(content, &mut add),
                SourceText::Call { edge: call, takes } => {
                    let call = &self.edges[call.index()];
                    for &(mapped, term) in &call.mapping {
                        add(mapped);
                        mentions(term, &mut add);
                    }
                    if let OnText::Arm { question, .. } = call.on {
                        self.reads_now(facts, question)
                            .into_iter()
                            .for_each(&mut add);
                    }
                    add(takes);
                }
            }
        }
        self.asked[name.index()].iter().copied().for_each(&mut add);
        needs.retain(|need| need.index() < self.names.len());
        needs
    }

    /// What the walk takes `name` to need: the names [`Text::needs`] gives, and the callee's
    /// body of each call it is typed through, described whole, since a take that enters the
    /// callee waits on every name the callee inherits.
    fn walk_needs(&self, facts: &impl Facts<Kept = K>, name: NameId) -> Vec<Need> {
        let mut needs: Vec<Need> = (self.needs(facts, name).into_iter())
            .map(Need::Name)
            .collect();
        for &edge in &self.typing[name.index()] {
            if let SourceText::Call { edge: call, .. } = self.answers[edge.index()].source {
                let callee = Need::Body(self.edges[call.index()].callee());
                if !needs.contains(&callee) {
                    needs.push(callee);
                }
            }
        }
        needs
    }

    /// `question`'s reads as the text stands: the names its asks and its arms' edges mention.
    fn reads_now(&self, facts: &impl Facts<Kept = K>, question: QuestionId) -> Vec<NameId> {
        let text = &self.questions[question.index()];
        let asked = text.asks.iter().flat_map(|(names, _)| names);
        let mut reads: Vec<NameId> = asked.copied().collect();
        let mut mentioned = |term: K::Term| facts.mentions(term, &mut |name, _| reads.push(name));
        for edge in &self.on_arms[question.index()] {
            match *edge {
                Edge::Passes(call) => {
                    for &(_, term) in &self.edges[call.index()].mapping {
                        mentioned(term);
                    }
                }
                Edge::Answers(answer) => {
                    if let SourceText::Arm { content, .. } = self.answers[answer.index()].source {
                        mentioned(content);
                    }
                }
                Edge::Bound(_) => {}
            }
        }
        reads
    }

    /// What is known of `name` by its declared bounds alone, each name they mention known by its
    /// own and written into `binding`: `Graph::bounded`'s rule. `None` where a bound is missing,
    /// runs through itself, or does not apply. The names are followed on an explicit stack, each
    /// frame one name whose mentions are known one by one, so a long chain of bounds takes none.
    fn at_bounds<D: Domain<Facts: Facts<Kept = K>>>(
        &self,
        facts: &D::Facts,
        domain: &D,
        name: NameId,
        binding: &mut Binding<D>,
    ) -> Option<Known<D::Content>> {
        /// A name whose bounds are being read: the names to know first, and how far they are known.
        /// `declared` is what its declared bounds gave, once its narrowed bounds' names are next.
        struct Frame<C> {
            name: NameId,
            mentioned: Vec<NameId>,
            next: usize,
            declared: Option<Known<C>>,
        }
        let mentions = |ends: [K::Term; 2]| -> Vec<NameId> {
            let mut mentioned = Vec::new();
            for end in ends {
                facts.mentions(end, &mut |name, _| mentioned.push(name));
            }
            mentioned
        };
        // The frame for `name`, or what is known of it already.
        let open = |name: NameId, binding: &Binding<D>| match binding.get(name) {
            Some(known) => Some(Err(known)),
            None => {
                let bounds = self.bounds[name.index()]?;
                let mentioned = mentions([bounds.lower, bounds.upper]);
                if mentioned
                    .iter()
                    .any(|other| other.index() >= self.names.len())
                {
                    return None;
                }
                let (next, declared) = (0, None);
                Some(Ok(Frame {
                    name,
                    mentioned,
                    next,
                    declared,
                }))
            }
        };
        let mut frames = match open(name, binding)? {
            Ok(frame) => vec![frame],
            Err(known) => return Some(known),
        };
        loop {
            let frame = frames
                .last_mut()
                .expect("a frame is open until the first is known");
            if let Some(&other) = frame.mentioned.get(frame.next) {
                frame.next += 1;
                match open(other, binding)? {
                    // A chain of bounds longer than the text runs through itself.
                    Ok(_) if frames.len() > self.names.len() => return None,
                    Ok(frame) => frames.push(frame),
                    Err(known) => binding.know(other, known),
                }
                continue;
            }
            let name = frame.name;
            let known = match frame.declared {
                None => {
                    let bounds = self.bounds[name.index()]?;
                    if binding.nothing_fits(&frame.mentioned) {
                        Known::Nothing
                    } else {
                        let lower = domain.apply(bounds.lower, binding)?.lower;
                        let upper = domain.apply(bounds.upper, binding)?.upper;
                        let known = Known::between(domain, name, Bounds { lower, upper });
                        // Narrowed bounds mention only site names whose bounds mention none.
                        if let Some(narrowed) = self.narrowed[name.index()] {
                            frame.mentioned = mentions([narrowed.lower, narrowed.upper]);
                            frame.next = 0;
                            frame.declared = Some(known);
                            continue;
                        }
                        known
                    }
                }
                Some(known) => {
                    let narrowed = self.narrowed[name.index()].expect("narrowed bounds are read");
                    let lower = domain.apply(narrowed.lower, binding)?.lower;
                    let upper = domain.apply(narrowed.upper, binding)?.upper;
                    let within = Known::between(domain, name, Bounds { lower, upper });
                    within.within(domain, name, || known)
                }
            };
            frames.pop();
            if frames.is_empty() {
                return Some(known);
            }
            binding.know(name, known);
        }
    }

    /// Closes the component `members`, which reaches no eager name: where it holds a cycle or a
    /// name typed through a call, evaluates it once in a scratch text and declares each answered
    /// member at the bounds the describer gives back.
    fn close<D, X>(&mut self, describer: &mut X, members: &[NameId])
    where
        D: Domain<Facts: Facts<Kept = K>>,
        X: Describe<D>,
    {
        #[cfg(feature = "perf")]
        {
            self.built.closes += 1;
        }
        let through_call = |member: &NameId| {
            (self.typing[member.index()].iter())
                .any(|edge| matches!(self.answers[edge.index()].source, SourceText::Call { .. }))
        };
        let cycles = members.len() > 1
            || (members.first())
                .is_some_and(|&member| self.needs(describer.reading().0, member).contains(&member));
        if !cycles && !members.iter().any(through_call) {
            return;
        }
        let known = self.evaluate_closed::<D>(describer.reading(), members);
        for (member, known) in known {
            let Some(bounds) = describer.narrowed(member, known) else {
                continue;
            };
            let facts = describer.reading().0;
            let allowed = self.written_over(facts, member);
            let mut fits = true;
            for end in [bounds.lower, bounds.upper] {
                facts.mentions(end, &mut |name, _| fits &= allowed.contains(&name));
            }
            if fits {
                self.narrowed[member.index()] = Some(bounds);
            }
        }
    }

    /// The site names `member`'s edges and bounds mention whose own bounds mention no name: what
    /// its narrowed bounds may be written over.
    fn written_over(&self, facts: &impl Facts<Kept = K>, member: NameId) -> BTreeSet<NameId> {
        let mut terms: Vec<K::Term> = Vec::new();
        if let Some(bounds) = self.bounds[member.index()] {
            terms.extend([bounds.lower, bounds.upper]);
        }
        for &edge in &self.typing[member.index()] {
            match self.answers[edge.index()].source {
                SourceText::Arm { content, .. } | SourceText::Site { content, .. } => {
                    terms.push(content);
                }
                SourceText::Call { edge: call, .. } => {
                    terms.extend(
                        self.edges[call.index()]
                            .mapping
                            .iter()
                            .map(|(_, term)| *term),
                    );
                }
            }
        }
        let mentions_none = |end: K::Term| {
            let mut none = true;
            facts.mentions(end, &mut |_, _| none = false);
            none
        };
        let mut over = BTreeSet::new();
        for term in terms {
            facts.mentions(term, &mut |name, _| {
                let site = matches!(self.names.get(name.index()), Some(NameText::Site(_)));
                let bare = (self.bounds[name.index()].into_iter())
                    .flat_map(|bounds| [bounds.lower, bounds.upper])
                    .all(mentions_none);
                if site && bare {
                    over.insert(name);
                }
            });
        }
        over
    }
}
