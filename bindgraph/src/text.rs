//! The description of a program's text the graph is laid from.
//!
//! The embedder names bodies and how they nest, each body's statements, the site names bound at
//! each site and the answered names that take their content from an answer, each with the two bounds
//! it lies between ([`Text::bound`]), the questions at each site, written as a [`Draft`] that keeps
//! the asks its answer may make, with the arms it can take, the calls (`PassesName` edges on an arm
//! or on a site, and onward calls into a statement's own node), the `AnswersName` edges that type
//! each answered name (on an arm, through a call, or on a site), the contents a body's frame closes
//! ([`Text::closes`]), and the `OpenCaller` and staged marks ([`Text::staged`]: a body a frame
//! enters only where the program runs it later). A question is kept only where an ask is, and its
//! reads are the names its kept asks and the edges on its arms mention: an ask answered early is
//! no read. Edges may come in any order, until a body is described whole
//! ([asked.rs](text/asked.rs)): its sites then take no more.
//! Nothing here reads a binding: [`Text::finish`] turns the description into a
//! [`Graph`](crate::Graph), checking it, binding each answered name and refusing a recursion that
//! grows ([lay.rs](graph/lay.rs)).

mod asked;
mod scratch;

use std::fmt;

pub use asked::Describe;

use crate::domain::{Bounds, Kept};
use crate::graph::Edge;
use crate::id::{AnswersId, BodyId, EdgeId, NameId, QuestionId, Site};

/// A body as described: where it nests, how many statements it has, whether its callers are open,
/// whether it is staged.
#[derive(Copy, Clone)]
pub(crate) struct BodyText {
    pub(crate) encloser: Option<BodyId>,
    pub(crate) statements: u32,
    pub(crate) open_caller: bool,
    pub(crate) staged: bool,
}

/// A name as described: bound at a site, given its content by an answer, or minted by
/// [`Text::later`] and not yet described.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum NameText {
    Site(Site),
    Answered,
    Pending,
}

/// Where a name stands in the builder's walk of what each name needs.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum State {
    /// Minted whole by [`Text::name`] or [`Text::answered_name`]: closed only when the text is
    /// finished, so nothing is answered from it before.
    Eager,
    /// Minted by [`Text::later`] and not yet needed.
    Pending,
    /// On the builder's stack: its description under way, or done while what it needs is not
    /// closed. `open` where something it needs is eager or open.
    Stacked {
        index: usize,
        lowlink: usize,
        described: bool,
        open: bool,
    },
    /// Everything it needs is described, and none of it is being described. `open` where some of
    /// it is eager, so nothing is answered from it.
    Closed { open: bool },
}

/// A question as described.
pub(crate) struct QuestionText<K: Kept> {
    pub(crate) site: Site,
    /// The names its asks and the edges on its arms mention: empty until the text is finished.
    pub(crate) reads: Vec<NameId>,
    pub(crate) arms: u32,
    /// The asks its answer may make, each over names in order, without repeats.
    pub(crate) asks: Vec<(Vec<NameId>, K::NameQuestion)>,
}

/// What a text built as it is asked spent closing recursions: the measure a cache would cut.
#[cfg(feature = "perf")]
#[derive(Copy, Clone, PartialEq, Eq, Default, Debug)]
pub struct Built {
    /// Components closed.
    pub closes: u64,
    /// Scratch texts laid to narrow a closed component.
    pub scratches: u64,
    /// The names those scratch texts held, together.
    pub scratch_names: u64,
}

/// A question being written: its site, the arms its answer can take and the asks kept for it so
/// far. [`Text::question`] keeps it where an ask was kept.
pub struct Draft<K: Kept> {
    /// Its place among the drafts being written.
    key: usize,
    site: Site,
    arms: u32,
    asks: Vec<(Vec<NameId>, K::NameQuestion)>,
}

/// A draft being written, told apart from the others: what a description that a draft's arm
/// types names it by ([`Text::awaits`]), while the draft itself is borrowed by the ask that led
/// there.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub struct DraftId(usize);

impl<K: Kept> Draft<K> {
    /// The draft, told apart from the others being written.
    pub fn id(&self) -> DraftId {
        DraftId(self.key)
    }

    /// The site the question sits at.
    pub fn site(&self) -> Site {
        self.site
    }

    /// Whether an ask was kept for it.
    pub fn keeps(&self) -> bool {
        !self.asks.is_empty()
    }
}

/// What selects a call, as described.
#[derive(Copy, Clone, Debug)]
pub(crate) enum OnText {
    Arm { question: QuestionId, arm: u32 },
    Site(Site),
}

/// A `PassesName` edge as described.
pub(crate) struct EdgeText<K: Kept> {
    pub(crate) on: OnText,
    /// The site whose names the call binds: a callee's entry, or an onward call's statement.
    pub(crate) target: Site,
    pub(crate) mapping: Vec<(NameId, K::Term)>,
}

impl<K: Kept> EdgeText<K> {
    /// The body the call binds names of.
    pub(crate) fn callee(&self) -> BodyId {
        self.target.body()
    }

    /// The statement an onward call binds, or `None` for a call into an entry.
    pub(crate) fn onward(&self) -> Option<Site> {
        onward(self.target)
    }
}

/// `target`, where it is a statement's site: the target of an onward call.
pub(crate) fn onward(target: Site) -> Option<Site> {
    (!matches!(target, Site::Entry(_))).then_some(target)
}

/// An `AnswersName` edge as described.
pub(crate) struct AnswersText<K: Kept> {
    pub(crate) name: NameId,
    pub(crate) source: SourceText<K>,
}

/// Where an `AnswersName` edge takes its content from, as described.
pub(crate) enum SourceText<K: Kept> {
    /// A term over the question's reads, given where its answer takes the arm.
    Arm {
        question: QuestionId,
        arm: u32,
        content: K::Term,
    },
    /// The content the callee's evaluation gives `takes`, where the call is followed.
    Call { edge: EdgeId, takes: NameId },
    /// A term over names visible at `site`, with no question deciding it.
    Site { site: Site, content: K::Term },
}

/// A builder for the description of a program's text.
pub struct Text<K: Kept> {
    pub(crate) bodies: Vec<BodyText>,
    pub(crate) names: Vec<NameText>,
    /// Each name's bounds, parallel to `names`; `None` until the embedder gives them.
    pub(crate) bounds: Vec<Option<Bounds<K::Term>>>,
    /// Each name's narrowed bounds, where closing its recursion gave some: a name lies within
    /// these as well as its declared ones.
    pub(crate) narrowed: Vec<Option<Bounds<K::Term>>>,
    pub(crate) questions: Vec<QuestionText<K>>,
    pub(crate) edges: Vec<EdgeText<K>>,
    pub(crate) answers: Vec<AnswersText<K>>,
    /// The contents a body's frame closes, each at the site that reads it.
    pub(crate) closes: Vec<(Site, K::Term)>,
    /// Each name's place in the walk, parallel to `names`.
    pub(crate) states: Vec<State>,
    /// Per name, the `AnswersName` edges typing it.
    pub(crate) typing: Vec<Vec<AnswersId>>,
    /// Per name, the names the asks kept while it was described read.
    pub(crate) asked: Vec<Vec<NameId>>,
    /// Per question, the edges on its arms.
    pub(crate) on_arms: Vec<Vec<Edge>>,
    /// Each body's place in the walk, parallel to `bodies`: a body is a node of the walk once a
    /// name typed through a call into it needs it ([asked.rs](text/asked.rs)).
    pub(crate) body_states: Vec<State>,
    /// Per body, what is written at its sites, as it is laid.
    pub(crate) parts: Vec<BodyParts>,
    /// Each starter that needs a body once its description ends, where the body was needed
    /// while a draft it started at one of the body's sites was being written.
    pub(crate) folded: Vec<(Walked, BodyId)>,
    /// The names, drafts and bodies on the walk's stack, the last pushed last.
    pub(crate) stack: Vec<Walked>,
    /// The names and bodies being described, the innermost last.
    pub(crate) describing: Vec<Walked>,
    /// The next index the walk gives a name it reaches.
    pub(crate) next_index: usize,
    /// The drafts being written, and those written whose node is still on the walk's stack, in
    /// the order they were started.
    pub(crate) drafts: Vec<DraftWalk>,
    pub(crate) next_draft: usize,
    /// What closing recursions has cost so far.
    #[cfg(feature = "perf")]
    pub(crate) built: Built,
    /// Per name, the draft it waits on, by key: one being written that is to type it.
    pub(crate) awaits: Vec<Option<usize>>,
    /// The names of each component the walk closed, in the order closed: what the laws read.
    #[cfg(test)]
    pub(crate) closings: Vec<Vec<NameId>>,
}

/// What lies on the walk's stack: a name, the node of a draft started in a description, or a
/// body described whole.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum Walked {
    Name(NameId),
    Draft(usize),
    Body(BodyId),
}

/// What is written at a body's sites, each in the order it was laid: the bodies it directly
/// encloses, the questions kept there, the calls there, and the `AnswersName` edges there.
#[derive(Default)]
pub(crate) struct BodyParts {
    pub(crate) bodies: Vec<BodyId>,
    pub(crate) questions: Vec<QuestionId>,
    pub(crate) calls: Vec<EdgeId>,
    pub(crate) typed: Vec<AnswersId>,
}

/// A draft as the walk sees it. One started in a description is a node of the walk, once the
/// walk next steps: every name waiting on it needs it, and so does the name that started it.
/// Once written, it needs what its question reads and what each name waiting on it needs, typed
/// by then ([asked.rs](text/asked.rs)).
pub(crate) struct DraftWalk {
    pub(crate) key: usize,
    /// The site its question sits at.
    pub(crate) site: Site,
    /// The name or body whose description started it; `None` outside every description, where it
    /// is no node and no name waits on it.
    pub(crate) starter: Option<Walked>,
    /// Its place on the walk's stack, once it has one.
    pub(crate) node: Option<DraftNode>,
    /// The names that wait on it.
    pub(crate) waiters: Vec<NameId>,
    /// `None` while it is being written.
    pub(crate) written: Option<DraftWritten>,
    /// Whether its needs, written, were walked.
    pub(crate) completed: bool,
    /// Whether they are being walked.
    pub(crate) walking: bool,
}

/// A draft's place on the walk's stack, as a name's [`State::Stacked`].
#[derive(Copy, Clone, Debug)]
pub(crate) struct DraftNode {
    pub(crate) index: usize,
    pub(crate) lowlink: usize,
    pub(crate) open: bool,
}

/// What a draft wrote: the question it kept, or that it kept none, every ask answered.
pub(crate) enum DraftWritten {
    Kept(QuestionId),
    Answered,
}

impl<K: Kept> Text<K> {
    /// A text holding only the root body, [`Text::root`].
    pub fn new() -> Self {
        let root = BodyText {
            encloser: None,
            statements: 0,
            open_caller: false,
            staged: false,
        };
        Self {
            bodies: vec![root],
            names: Vec::new(),
            bounds: Vec::new(),
            narrowed: Vec::new(),
            questions: Vec::new(),
            edges: Vec::new(),
            answers: Vec::new(),
            closes: Vec::new(),
            states: Vec::new(),
            typing: Vec::new(),
            asked: Vec::new(),
            on_arms: Vec::new(),
            body_states: vec![State::Pending],
            parts: vec![BodyParts::default()],
            folded: Vec::new(),
            stack: Vec::new(),
            describing: Vec::new(),
            next_index: 0,
            drafts: Vec::new(),
            next_draft: 0,
            #[cfg(feature = "perf")]
            built: Built::default(),
            awaits: Vec::new(),
            #[cfg(test)]
            closings: Vec::new(),
        }
    }

    /// The root body, whose entry is the root `BindingNode`.
    pub fn root(&self) -> BodyId {
        BodyId::new(0)
    }

    /// A body nested in `encloser`.
    pub fn body(&mut self, encloser: BodyId) -> BodyId {
        self.check_body(encloser);
        self.check_open_body(encloser);
        let body = BodyId::new(self.bodies.len());
        self.parts[encloser.index()].bodies.push(body);
        self.parts.push(BodyParts::default());
        self.body_states.push(State::Pending);
        self.bodies.push(BodyText {
            encloser: Some(encloser),
            statements: 0,
            open_caller: false,
            staged: false,
        });
        body
    }

    /// Appends the next statement of `body`.
    pub fn statement(&mut self, body: BodyId) -> Site {
        self.check_body(body);
        let statements = &mut self.bodies[body.index()].statements;
        let site = Site::Statement(body, *statements);
        *statements += 1;
        site
    }

    /// A site name: one bound at `site`, whose content the binding gives.
    pub fn name(&mut self, site: Site) -> NameId {
        self.check_site(site);
        self.mint(NameText::Site(site), State::Eager)
    }

    /// An answered name: one an `AnswersName` edge gives its content. Finishing binds it at the
    /// `BindingNode` whose answer gives that content. No ask is answered from it before the
    /// text is finished.
    pub fn answered_name(&mut self) -> NameId {
        self.mint(NameText::Answered, State::Eager)
    }

    /// A name described when it is first needed: by an ask over it, by an ask over a name that
    /// needs it, or when the text is finished. The [`Describe`]r then describes it, once, through
    /// [`Text::describe_site`] or [`Text::describe_answered`].
    pub fn later(&mut self) -> NameId {
        self.mint(NameText::Pending, State::Pending)
    }

    /// Describes `name`, minted by [`Text::later`] and being described, as a site name bound at
    /// `site` between `bounds`.
    pub fn describe_site(&mut self, name: NameId, site: Site, bounds: Bounds<K::Term>) {
        self.check_site(site);
        self.fill(name, NameText::Site(site), bounds);
    }

    /// Describes `name`, minted by [`Text::later`] and being described, as an answered name
    /// between `bounds`, typed by the edges the description lays.
    pub fn describe_answered(&mut self, name: NameId, bounds: Bounds<K::Term>) {
        self.fill(name, NameText::Answered, bounds);
    }

    fn fill(&mut self, name: NameId, text: NameText, bounds: Bounds<K::Term>) {
        self.check_name(name);
        assert_eq!(
            self.names[name.index()],
            NameText::Pending,
            "{name:?} is described once, and only where `later` minted it"
        );
        self.names[name.index()] = text;
        self.bound(name, bounds);
    }

    fn mint(&mut self, text: NameText, state: State) -> NameId {
        let name = NameId::new(self.names.len());
        self.names.push(text);
        self.bounds.push(None);
        self.narrowed.push(None);
        self.states.push(state);
        self.typing.push(Vec::new());
        self.asked.push(Vec::new());
        self.awaits.push(None);
        name
    }

    /// Every name declared so far, in declaration order.
    pub fn names(&self) -> impl Iterator<Item = NameId> + use<K> {
        (0..self.names.len()).map(NameId::new)
    }

    /// Declares the two bounds `name` lies between, each a term over names bound no later than it:
    /// for a site name, names visible at its site; for an answered name, names bound at or before
    /// the node its edges place it at. An answered name a bound mentions is bound strictly
    /// earlier. A later declaration replaces an earlier one, and laying refuses a name with none.
    /// An ask answered early, or never made, is no read, so no bound may lean on what only it
    /// would read: the site names a name's own edges mention are always bound in time. Finishing
    /// refuses a bound that mentions a name not bound before the one it bounds.
    pub fn bound(&mut self, name: NameId, bounds: Bounds<K::Term>) {
        self.check_open(name);
        self.bounds[name.index()] = Some(bounds);
    }

    /// Says `name`, being described, is typed by an arm of `draft`, which is still being written,
    /// so its edges come once the draft's question is: it waits on the draft, so nothing is
    /// answered from it before, and needs what the draft reads.
    ///
    /// # Panics
    ///
    /// Where `name` is not being described, or `draft` is not being written or was started
    /// outside every description.
    pub fn awaits(&mut self, name: NameId, draft: DraftId) {
        self.check_name(name);
        assert!(
            self.describing.last() == Some(&Walked::Name(name)),
            "{name:?} is not the name being described"
        );
        let walk = (self.drafts.iter_mut())
            .find(|walk| walk.key == draft.0 && walk.written.is_none())
            .unwrap_or_else(|| panic!("{draft:?} is not being written"));
        let starter = (walk.starter)
            .unwrap_or_else(|| panic!("{draft:?} was started outside every description"));
        if starter != Walked::Name(name) && self.awaits[name.index()].is_none() {
            self.awaits[name.index()] = Some(draft.0);
            walk.waiters.push(name);
        }
    }

    /// Starts writing a `SiteQuestion` at `site`, whose answer can take one of `arms` arms.
    pub fn asking(&mut self, site: Site, arms: u32) -> Draft<K> {
        self.check_site(site);
        self.check_open_body(site.body());
        let key = self.next_draft;
        self.next_draft += 1;
        self.drafts.push(DraftWalk {
            key,
            site,
            starter: self.describing.last().copied(),
            node: None,
            waiters: Vec::new(),
            written: None,
            completed: false,
            walking: false,
        });
        Draft {
            key,
            site,
            arms,
            asks: Vec::new(),
        }
    }

    /// Keeps the ask `asked` of `names`, in order, for `draft` without asking it: its answer may
    /// make it under a binding. An ask kept twice counts once.
    pub fn keep(&mut self, draft: &mut Draft<K>, names: &[NameId], asked: K::NameQuestion) {
        for &name in names {
            self.check_name(name);
        }
        // What a description keeps an ask over, the name described needs.
        if let Some(&Walked::Name(described)) = self.describing.last() {
            let needs = &mut self.asked[described.index()];
            for &name in names {
                if !needs.contains(&name) {
                    needs.push(name);
                }
            }
        }
        let asks = &mut draft.asks;
        if !asks
            .iter()
            .any(|(declared, question)| declared == names && *question == asked)
        {
            asks.push((names.to_vec(), asked));
        }
    }

    /// The question `draft` wrote, where it kept an ask; `None` where every ask was answered, so
    /// nothing of it is kept. Its reads are the names its asks and the edges on its arms mention.
    pub fn question(&mut self, draft: Draft<K>) -> Option<QuestionId> {
        let Draft {
            key,
            site,
            arms,
            asks,
        } = draft;
        self.check_open_body(site.body());
        let at = (self.drafts.iter())
            .position(|walk| walk.key == key)
            .expect("a draft is written once");
        if asks.is_empty() {
            match self.drafts[at].starter {
                Some(_) => self.drafts[at].written = Some(DraftWritten::Answered),
                None => drop(self.drafts.remove(at)),
            }
            return None;
        }
        let question = QuestionId::new(self.questions.len());
        match self.drafts[at].starter {
            Some(_) => self.drafts[at].written = Some(DraftWritten::Kept(question)),
            None => drop(self.drafts.remove(at)),
        }
        let reads = Vec::new();
        self.parts[site.body().index()].questions.push(question);
        self.on_arms.push(Vec::new());
        self.questions.push(QuestionText {
            site,
            reads,
            arms,
            asks,
        });
        Some(question)
    }

    /// Records that `site`'s body's frame closes `term`, a term over names visible at `site`.
    /// It is no question: it joins no base, read, capture or arc, and moves no owner.
    pub fn closes(&mut self, site: Site, term: K::Term) {
        self.check_site(site);
        self.closes.push((site, term));
    }

    /// A call on `question`'s arm `arm` into `callee`'s entry. Each pair maps one of the callee's
    /// entry names to a term over the question's reads; a callee entry name with no pair is left
    /// open.
    pub fn passes(
        &mut self,
        question: QuestionId,
        arm: u32,
        callee: BodyId,
        mapping: Vec<(NameId, K::Term)>,
    ) -> EdgeId {
        self.check_question(question);
        self.check_open_body(self.questions[question.index()].site.body());
        self.call(OnText::Arm { question, arm }, callee, mapping)
    }

    /// A call at `site` that the text selects outright, into `callee`'s entry. Each pair maps one
    /// of the callee's entry names to a term over names visible at `site`.
    pub fn passes_at(
        &mut self,
        site: Site,
        callee: BodyId,
        mapping: Vec<(NameId, K::Term)>,
    ) -> EdgeId {
        self.check_site(site);
        self.check_open_body(site.body());
        self.call(OnText::Site(site), callee, mapping)
    }

    /// An **onward call** at statement `site` into that statement's own node: each pair maps one
    /// of the site's names to a term over names bound before it, the content an answer gives it.
    /// It is followed where every name it gives arrives ([`Domain::arrives`]).
    ///
    /// [`Domain::arrives`]: crate::Domain::arrives
    pub fn arrives(&mut self, site: Site, mapping: Vec<(NameId, K::Term)>) -> EdgeId {
        assert!(
            onward(site).is_some(),
            "an onward call binds a statement's names"
        );
        self.check_site(site);
        self.check_open_body(site.body());
        self.edge(OnText::Site(site), site, mapping)
    }

    /// An `AnswersName` edge on `question`'s arm `arm`: where the answer takes the arm, `name` gets
    /// `content`, a term over the question's reads.
    pub fn answers(
        &mut self,
        question: QuestionId,
        arm: u32,
        name: NameId,
        content: K::Term,
    ) -> AnswersId {
        self.check_question(question);
        self.check_open_body(self.questions[question.index()].site.body());
        self.check_open(name);
        let source = SourceText::Arm {
            question,
            arm,
            content,
        };
        self.answers_edge(name, source)
    }

    /// An `AnswersName` edge through `call`: where the call is followed, `name` gets the content
    /// the callee's evaluation gives `takes`, a name bound in the callee's body or visible at its
    /// entry.
    pub fn answers_through(&mut self, call: EdgeId, name: NameId, takes: NameId) -> AnswersId {
        assert!(
            call.index() < self.edges.len(),
            "{call:?} is not a call of this text"
        );
        self.check_open_body(self.call_body(call));
        self.check_open(name);
        self.check_name(takes);
        self.answers_edge(name, SourceText::Call { edge: call, takes })
    }

    /// An `AnswersName` edge on `site`, with no question: `name` gets `content`, a term over names
    /// visible at `site`. Laying binds `name` at the latest site in the base of what `content`
    /// mentions.
    pub fn answers_at(&mut self, site: Site, name: NameId, content: K::Term) -> AnswersId {
        self.check_site(site);
        self.check_open_body(site.body());
        self.check_open(name);
        self.answers_edge(name, SourceText::Site { site, content })
    }

    /// Marks `body` staged: a frame enters it only where the program runs it later, so whatever
    /// is asked or called inside it is owned no earlier than its entry.
    pub fn staged(&mut self, body: BodyId) {
        self.check_body(body);
        self.bodies[body.index()].staged = true;
    }

    /// Marks `body`'s entry `OpenCaller`: its callers are not all in the text.
    pub fn open_caller(&mut self, body: BodyId) {
        self.check_body(body);
        self.bodies[body.index()].open_caller = true;
    }

    fn call(&mut self, on: OnText, callee: BodyId, mapping: Vec<(NameId, K::Term)>) -> EdgeId {
        self.check_body(callee);
        self.edge(on, Site::Entry(callee), mapping)
    }

    fn edge(&mut self, on: OnText, target: Site, mapping: Vec<(NameId, K::Term)>) -> EdgeId {
        for (name, _) in &mapping {
            self.check_name(*name);
        }
        let edge = EdgeId::new(self.edges.len());
        if let OnText::Arm { question, .. } = on {
            self.on_arms[question.index()].push(Edge::Passes(edge));
        }
        self.edges.push(EdgeText {
            on,
            target,
            mapping,
        });
        let body = self.call_body(edge);
        self.parts[body.index()].calls.push(edge);
        edge
    }

    /// The body whose site selects `call`.
    pub(crate) fn call_body(&self, call: EdgeId) -> BodyId {
        match self.edges[call.index()].on {
            OnText::Arm { question, .. } => self.questions[question.index()].site.body(),
            OnText::Site(site) => site.body(),
        }
    }

    fn answers_edge(&mut self, name: NameId, source: SourceText<K>) -> AnswersId {
        let edge = AnswersId::new(self.answers.len());
        if let SourceText::Arm { question, .. } = source {
            self.on_arms[question.index()].push(Edge::Answers(edge));
        }
        let body = match source {
            SourceText::Arm { question, .. } => self.questions[question.index()].site.body(),
            SourceText::Call { edge: call, .. } => self.call_body(call),
            SourceText::Site { site, .. } => site.body(),
        };
        self.parts[body.index()].typed.push(edge);
        self.typing[name.index()].push(edge);
        self.answers.push(AnswersText { name, source });
        edge
    }

    fn check_body(&self, body: BodyId) {
        assert!(
            body.index() < self.bodies.len(),
            "{body:?} is not a body of this text"
        );
    }

    fn check_name(&self, name: NameId) {
        assert!(
            name.index() < self.names.len(),
            "{name:?} is not a name of this text"
        );
    }

    /// Checks that `name` may still be bounded or typed: it is eager, or not yet described, or
    /// being described.
    fn check_open(&self, name: NameId) {
        self.check_name(name);
        let open = match self.states[name.index()] {
            State::Eager | State::Pending => true,
            // A name waiting on a draft is typed once the draft is written.
            State::Stacked { described, .. } => !described || self.awaits[name.index()].is_some(),
            State::Closed { .. } => false,
        };
        assert!(
            open,
            "{name:?} is described: nothing more bounds or types it"
        );
    }

    /// Checks that `body` is not described whole, so its sites still take questions, calls and
    /// edges.
    fn check_open_body(&self, body: BodyId) {
        assert!(
            !self.whole(body),
            "{body:?} is described whole: nothing more is written at its sites"
        );
    }

    /// Whether `body` is described whole ([`Describe::describe_body`]).
    pub(crate) fn whole(&self, body: BodyId) -> bool {
        matches!(
            self.body_states[body.index()],
            State::Stacked {
                described: true,
                ..
            } | State::Closed { .. }
        )
    }

    fn check_question(&self, question: QuestionId) {
        assert!(
            question.index() < self.questions.len(),
            "{question:?} is not a question of this text"
        );
    }

    fn check_site(&self, site: Site) {
        self.check_body(site.body());
        if let Site::Statement(body, index) = site {
            let statements = self.bodies[body.index()].statements;
            assert!(
                index < statements,
                "{site:?} is not a statement of this text"
            );
        }
    }
}

impl<K: Kept> Default for Text<K> {
    fn default() -> Self {
        Self::new()
    }
}

/// A description the graph cannot be laid from.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Malformed {
    /// The question reads a name whose content depends on a site name bound neither on its body's
    /// lexical chain nor earlier in its own body.
    ReadOffChain { question: QuestionId, name: NameId },
    /// The edge sits on an arm its question's answer cannot take.
    ArmOutOfRange { edge: Edge },
    /// The call maps a name not bound at its target: the callee's entry, or an onward call's
    /// statement.
    MapsUnboundName { edge: EdgeId, name: NameId },
    /// The call maps one callee name twice.
    MapsNameTwice { edge: EdgeId, name: NameId },
    /// A site name is bound at the root's entry, which binds none.
    RootBindsName { name: NameId },
    /// The call or `AnswersName` edge on a site mentions a name whose content depends on a site
    /// name not visible there, or the bound mentions a name not bound before the one it bounds.
    MentionsOffChain { edge: Edge, name: NameId },
    /// The `AnswersName` edge types a site name.
    AnswersSiteName { edge: AnswersId, name: NameId },
    /// The edge types a name another edge types, but not on another arm of the same question.
    AnswersNameTwice { edge: AnswersId, name: NameId },
    /// The answered name's deciding question, its call's mapping or its term on a site reads the
    /// name itself, directly or through other answered names.
    AnswersOwnRead { name: NameId },
    /// The edge takes a name neither bound in the callee's body nor visible at its entry.
    TakesOffCallee { edge: AnswersId, name: NameId },
    /// The question declares an ask over no name.
    AsksNoName { question: QuestionId },
    /// The onward call's inputs hold a name its own target binds: the arrival depends on the
    /// statement it arrives at.
    ArrivesThroughItself { edge: EdgeId },
    /// A second onward call binds the statement another binds.
    ArrivesTwice { edge: EdgeId },
    /// The name is declared no bounds.
    Unbounded { name: NameId },
    /// The name's bounds mention the name itself, directly or through other names' bounds.
    BoundsItself { name: NameId },
}

impl fmt::Display for Malformed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Malformed::ReadOffChain { question, name } => write!(
                f,
                "{question:?} reads {name:?}, which is not bound before it on its chain"
            ),
            Malformed::ArmOutOfRange { edge } => {
                write!(f, "{edge:?} sits on an arm its question cannot take")
            }
            Malformed::MapsUnboundName { edge, name } => {
                write!(f, "{edge:?} maps {name:?}, which its target does not bind")
            }
            Malformed::MapsNameTwice { edge, name } => write!(f, "{edge:?} maps {name:?} twice"),
            Malformed::RootBindsName { name } => {
                write!(f, "{name:?} is bound at the root's entry, which binds none")
            }
            Malformed::MentionsOffChain { edge, name } => write!(
                f,
                "{edge:?} mentions {name:?}, which is not bound before it on its chain"
            ),
            Malformed::AnswersSiteName { edge, name } => {
                write!(f, "{edge:?} types {name:?}, which is a site name")
            }
            Malformed::AnswersNameTwice { edge, name } => write!(
                f,
                "{edge:?} types {name:?}, which another edge types off its question's other arms"
            ),
            Malformed::AnswersOwnRead { name } => {
                write!(f, "what types {name:?} reads {name:?} itself")
            }
            Malformed::TakesOffCallee { edge, name } => write!(
                f,
                "{edge:?} takes {name:?}, which is neither bound in the callee's body nor \
                 visible at its entry"
            ),
            Malformed::AsksNoName { question } => {
                write!(f, "{question:?} declares an ask over no name")
            }
            Malformed::ArrivesThroughItself { edge } => {
                write!(f, "{edge:?} reads a name the statement it arrives at binds")
            }
            Malformed::ArrivesTwice { edge } => {
                write!(f, "{edge:?} binds a statement another onward call binds")
            }
            Malformed::Unbounded { name } => write!(f, "{name:?} is declared no bounds"),
            Malformed::BoundsItself { name } => {
                write!(f, "the bounds of {name:?} mention {name:?} itself")
            }
        }
    }
}

impl std::error::Error for Malformed {}
