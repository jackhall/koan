//! The graph laid from a text: its bind sites in order, each question's and call's owner, where
//! each answered name binds, and the edges.
//!
//! [`Text::finish`](crate::Text::finish) ([lay.rs](graph/lay.rs)) runs once and reads no binding. It
//! computes each name's **base**, the site names its content depends on, and from the bases the
//! order of sites ([`Graph::site_le`]), the owners, and each answered name's `BindingNode`. Every
//! body's entry is a [`BindingNode`], and a statement is one only where its name is in the base
//! of a name some reader waits on. Each node but the root binds just after one other
//! ([`BindsAfter`]). Then [`grows`] refuses a closed walk of calls that builds a name over itself.
//! Last, [`needs`] finds the text components: where a knot can form under some binding.
//!
//! Laying also fixes each node's **handle** layout: one [`Field`] per distinct [`Ask`] its owned
//! questions declare, wide enough for the ask's answer indices plus a mark that it was not asked,
//! packed into whole `u64` words. A handle is an instance's admission written in those fields.
//!
//! The graph is laid in a bump the embedder lends, each list a slice at its exact length
//! ([lists.rs](graph/lists.rs)), and the lay works in a second, scratch bump the embedder drops
//! once it returns. A refused text lays nothing in the first.
//!
//! The graph also holds the pure functions over bindings that [`Bound`](crate::Bound) and the
//! laws share: what a node sees of a binding ([`Graph::bound_at`]), what a call passes
//! ([`Graph::passed`]), and the oracle that answers a node from scratch ([`Graph::afresh`]), and
//! the facts an evaluation reads: each node's relevant names, each body's inherited names, and
//! the questions a node answers for itself though an earlier node owns them.
//!
//! See [the crate's README](../README.md#order-and-ownership).

mod grows;
mod lay;
mod lists;
mod needs;
mod worklist;

use std::fmt;

use bumpstorage::Sorted;

use crate::domain::{Answers, Binding, Bounds, Domain, Doors, Facts, Kept, Known};
use crate::id::{AnswersId, BodyId, ComponentId, EdgeId, NameId, NodeId, QuestionId, Site};

/// One bind site in the graph: the names bound there, the `SiteQuestion`s it owns, the calls it
/// follows, and its handle's fields.
#[derive(Clone, Copy, Debug)]
pub struct BindingNode<'g> {
    site: Site,
    names: &'g [NameId],
    answered: &'g [NameId],
    owns: &'g [QuestionId],
    follows: &'g [EdgeId],
    binds_after: Option<BindsAfter>,
    open_caller: Option<OpenCaller>,
    /// One per distinct ask its owned questions declare, in declaration order, then a bit per owned
    /// question, in `owns` order.
    pub(crate) fields: &'g [Field],
    width: usize,
}

impl<'g> BindingNode<'g> {
    /// The bind site this node is.
    pub fn site(&self) -> Site {
        self.site
    }

    /// The site names bound at the site.
    pub fn names(&self) -> &'g [NameId] {
        self.names
    }

    /// The answered names bound here: those this node's answers give their content, in `NameId`
    /// order.
    pub fn answered(&self) -> &'g [NameId] {
        self.answered
    }

    /// The questions this node owns, in `QuestionId` order.
    pub fn owns(&self) -> &'g [QuestionId] {
        self.owns
    }

    /// The calls this node owns, in `EdgeId` order: each is followed where it is taken.
    pub fn follows(&self) -> &'g [EdgeId] {
        self.follows
    }

    /// The node that binds just before this one, for every node but the root.
    pub fn binds_after(&self) -> Option<BindsAfter> {
        self.binds_after
    }

    /// The mark of an entry whose callers are not all in the text.
    pub fn open_caller(&self) -> Option<OpenCaller> {
        self.open_caller
    }

    /// The words a handle of this node takes, fixed when the text is laid.
    pub fn handle_width(&self) -> usize {
        self.width
    }
}

/// One declared ask's place in a handle: `bits` bits at `shift` in word `word`, holding 0 where
/// the ask was not made and one more than the answer's index where it was.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) struct Field {
    word: u32,
    shift: u32,
    bits: u32,
}

impl Field {
    /// Hands `field` the fields for answer counts `counts`, in order, packed into words without
    /// straddling one, and returns the words they take.
    pub(crate) fn packed(
        counts: impl IntoIterator<Item = u32>,
        mut field: impl FnMut(Field),
    ) -> usize {
        let (mut word, mut shift) = (0, 0);
        let mut any = false;
        for count in counts {
            assert!(count > 0, "a `NameQuestion` has at least one answer");
            // Enough for 0 ("not asked") through `count` (the last index, plus one).
            let bits = u32::BITS - count.leading_zeros();
            if shift + bits > u64::BITS {
                word += 1;
                shift = 0;
            }
            field(Field { word, shift, bits });
            any = true;
            shift += bits;
        }
        if any { word as usize + 1 } else { 0 }
    }

    /// The value the field holds in `words`.
    pub(crate) fn read(self, words: &[u64]) -> u64 {
        (words[self.word as usize] >> self.shift) & self.mask()
    }

    /// Sets the field to `value` in `words`.
    pub(crate) fn write(self, words: &mut [u64], value: u64) {
        debug_assert!(value <= self.mask(), "a field's value fits its bits");
        let word = &mut words[self.word as usize];
        *word = (*word & !(self.mask() << self.shift)) | (value << self.shift);
    }

    fn mask(self) -> u64 {
        (1 << self.bits) - 1
    }
}

/// An ask a question declares its answer may make: a `NameQuestion` over one or more of its reads,
/// in order.
pub struct Ask<'g, K: Kept> {
    names: &'g [NameId],
    question: K::NameQuestion,
}

impl<K: Kept> Clone for Ask<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Kept> Copy for Ask<'_, K> {}

impl<'g, K: Kept> Ask<'g, K> {
    pub(crate) fn new(names: &'g [NameId], question: K::NameQuestion) -> Self {
        Self { names, question }
    }

    /// The names asked about, in order.
    pub fn names(&self) -> &'g [NameId] {
        self.names
    }

    /// What is asked of them.
    pub fn question(&self) -> K::NameQuestion {
        self.question
    }
}

impl<K: Kept> fmt::Debug for Ask<'_, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ask")
            .field("names", &self.names)
            .field("question", &self.question)
            .finish()
    }
}

/// An edge: this bind site binds just after `earlier`.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct BindsAfter {
    earlier: NodeId,
}

impl BindsAfter {
    /// The node that binds just before.
    pub fn earlier(self) -> NodeId {
        self.earlier
    }
}

/// The mark on a `BindingNode` whose callers the text cannot list. The crate holds it for the
/// embedder; no algorithm here branches on it.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct OpenCaller;

/// What the text asks at one site, with the node that owns it and the asks its answer may make.
pub struct SiteQuestion<'g, K: Kept> {
    site: Site,
    reads: &'g [NameId],
    owner: NodeId,
    branches: &'g [AnswerBranch<'g>],
    asks: &'g [Ask<'g, K>],
    /// Per declared ask, its field among the owner's.
    pub(crate) fields: &'g [u32],
    /// Its own one-bit field among the owner's, set where a name it reads has no content and it
    /// has no answer.
    pub(crate) unanswered: u32,
}

impl<K: Kept> Clone for SiteQuestion<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Kept> Copy for SiteQuestion<'_, K> {}

impl<'g, K: Kept> SiteQuestion<'g, K> {
    /// The site the question sits at.
    pub fn site(&self) -> Site {
        self.site
    }

    /// Every name the question's answer depends on.
    pub fn reads(&self) -> &'g [NameId] {
        self.reads
    }

    /// The node where the last site name in its reads' bases is bound.
    pub fn owner(&self) -> NodeId {
        self.owner
    }

    /// One branch per arm the answer can take, in arm order.
    pub fn branches(&self) -> &'g [AnswerBranch<'g>] {
        self.branches
    }

    /// The asks the answer may make, in declaration order.
    pub fn asks(&self) -> &'g [Ask<'g, K>] {
        self.asks
    }
}

impl<K: Kept> fmt::Debug for SiteQuestion<'_, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SiteQuestion")
            .field("site", &self.site)
            .field("reads", &self.reads)
            .field("owner", &self.owner)
            .field("branches", &self.branches)
            .field("asks", &self.asks)
            .finish()
    }
}

/// An edge: what an answer reaches when it takes this arm.
#[derive(Clone, Copy, Debug, Default)]
pub struct AnswerBranch<'g> {
    follows: &'g [EdgeId],
    binds: &'g [AnswersId],
}

impl<'g> AnswerBranch<'g> {
    /// The calls on this arm.
    pub fn follows(&self) -> &'g [EdgeId] {
        self.follows
    }

    /// The `AnswersName` edges on this arm, each giving one answered name a term.
    pub fn binds(&self) -> &'g [AnswersId] {
        self.binds
    }
}

/// What relates one name to others: a call or an `AnswersName` edge, which gives a name its
/// content, or a name's declared bounds.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Edge {
    Passes(EdgeId),
    Answers(AnswersId),
    Bound(NameId),
}

/// What selects a call.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum On {
    /// The call sits on an arm of a question's answer.
    Arm { question: QuestionId, arm: u32 },
    /// The text selects the call outright at this site.
    Site(Site),
}

/// An edge: a call gives its callee's entry names their content, or an onward call gives a
/// statement's names theirs.
pub struct PassesName<'g, K: Kept> {
    on: On,
    owner: NodeId,
    /// The site whose names the call binds: the callee's entry, or an onward call's statement.
    target: Site,
    mapping: &'g [(NameId, K::Term)],
    /// The names each mapped term mentions, parallel to `mapping`.
    mentions: &'g [&'g [NameId]],
    answers: &'g [AnswersId],
    passes: &'g [NameId],
}

impl<K: Kept> Clone for PassesName<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Kept> Copy for PassesName<'_, K> {}

impl<'g, K: Kept> PassesName<'g, K> {
    /// What selects this call.
    pub fn on(&self) -> On {
        self.on
    }

    /// The node that follows this call: where the last site name in its inputs' bases is bound.
    pub fn owner(&self) -> NodeId {
        self.owner
    }

    /// The body whose names the call binds: the callee, or an onward call's own body.
    pub fn callee(&self) -> BodyId {
        self.target.body()
    }

    /// The site whose names the call binds.
    pub fn target(&self) -> Site {
        self.target
    }

    /// The statement an onward call binds, or `None` for a call into an entry.
    pub fn onward(&self) -> Option<Site> {
        crate::text::onward(self.target)
    }

    /// Each mapped callee entry name, with the term over the caller's names it is given.
    pub fn mapping(&self) -> &'g [(NameId, K::Term)] {
        self.mapping
    }

    /// The `AnswersName` edges through this call, each taking a callee name's content.
    pub fn answers(&self) -> &'g [AnswersId] {
        self.answers
    }

    /// The caller's names the call passes, sorted: its mapping's mentions, and the names its
    /// callee inherits that its site sees.
    pub(crate) fn passes(&self) -> &'g [NameId] {
        self.passes
    }
}

impl<K: Kept> fmt::Debug for PassesName<'_, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PassesName")
            .field("on", &self.on)
            .field("owner", &self.owner)
            .field("target", &self.target)
            .field("mapping", &self.mapping)
            .field("answers", &self.answers)
            .finish()
    }
}

/// An edge: an answer gives an answered name its content.
pub struct AnswersName<'g, K: Kept> {
    name: NameId,
    source: Source<K>,
    /// What its name waits on, sorted and without repeats: for an edge on a site, the names its
    /// term mentions; for one through a call, what reading the taken name off what the call
    /// passes reads ([`Graph::waits_on`]). Empty on an arm.
    mentions: &'g [NameId],
}

impl<K: Kept> Clone for AnswersName<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Kept> Copy for AnswersName<'_, K> {}

impl<'g, K: Kept> AnswersName<'g, K> {
    /// The answered name this edge types.
    pub fn name(&self) -> NameId {
        self.name
    }

    /// Where the content comes from.
    pub fn source(&self) -> &Source<K> {
        &self.source
    }

    /// What its name waits on, sorted: the names an edge on a site's term mentions, or those of
    /// the caller that reading the taken name off what the call passes reads, a subset of the
    /// call's [`passes`](PassesName::passes). Empty for an edge on an arm.
    pub(crate) fn mentions(&self) -> &'g [NameId] {
        self.mentions
    }
}

impl<K: Kept> fmt::Debug for AnswersName<'_, K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AnswersName")
            .field("name", &self.name)
            .field("source", &self.source)
            .finish()
    }
}

/// Where an `AnswersName` edge takes its content from.
pub enum Source<K: Kept> {
    /// Where `question`'s answer takes `arm`, the name gets `content`, a term over the question's
    /// reads applied to the binding.
    Arm {
        question: QuestionId,
        arm: u32,
        content: K::Term,
    },
    /// Where the call `edge` is followed, the name gets the content the callee's evaluation gives
    /// `takes`.
    Call { edge: EdgeId, takes: NameId },
    /// The name gets `content`, a term over names visible at `site` applied to the binding. No
    /// question decides it.
    Site { site: Site, content: K::Term },
}

impl<K: Kept> Clone for Source<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Kept> Copy for Source<K> {}

impl<K: Kept> fmt::Debug for Source<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Source::Arm {
                question,
                arm,
                content,
            } => f
                .debug_struct("Arm")
                .field("question", question)
                .field("arm", arm)
                .field("content", content)
                .finish(),
            Source::Call { edge, takes } => f
                .debug_struct("Call")
                .field("edge", edge)
                .field("takes", takes)
                .finish(),
            Source::Site { site, content } => f
                .debug_struct("Site")
                .field("site", site)
                .field("content", content)
                .finish(),
        }
    }
}

/// Why a text was not laid.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum LayError {
    /// The description contradicts itself.
    Malformed(crate::text::Malformed),
    /// A closed walk of calls gives `name` a type built over itself; `edge` is the edge that
    /// builds it. The name needs a declared recursive type.
    Grows { edge: Edge, name: NameId },
}

impl fmt::Display for LayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayError::Malformed(malformed) => malformed.fmt(f),
            LayError::Grows { edge, name } => {
                write!(
                    f,
                    "a recursion through {edge:?} builds {name:?} over itself"
                )
            }
        }
    }
}

impl std::error::Error for LayError {}

impl From<crate::text::Malformed> for LayError {
    fn from(malformed: crate::text::Malformed) -> Self {
        LayError::Malformed(malformed)
    }
}

/// How the bodies nest, and the captures that order an inner entry among its encloser's
/// statements.
#[derive(Clone, Copy)]
struct Chains<'g> {
    encloser: &'g [Option<BodyId>],
    depth: &'g [u32],
    /// Per body, the latest statement of its encloser in a base it or a body inside it reads.
    captured_upto: &'g [Option<u32>],
}

impl Chains<'_> {
    /// The child of `ancestor` on the way down to `body`, where `ancestor` is a proper ancestor.
    fn child_toward(&self, ancestor: BodyId, body: BodyId) -> Option<BodyId> {
        let mut at = body;
        while let Some(up) = self.encloser[at.index()] {
            if up == ancestor {
                return Some(at);
            }
            at = up;
        }
        None
    }

    /// Whether `body` is `ancestor` or lies inside it.
    fn within(&self, ancestor: BodyId, body: BodyId) -> bool {
        ancestor == body || self.child_toward(ancestor, body).is_some()
    }

    /// Whether a name bound at `bound` is visible to a reader at `asked`: bound in a proper
    /// ancestor of its body, or earlier in the body itself.
    fn visible(&self, bound: Site, asked: Site) -> bool {
        if bound.body() == asked.body() {
            bound.rank() <= asked.rank()
        } else {
            self.child_toward(bound.body(), asked.body()).is_some()
        }
    }

    /// Whether `x` binds no later than `s` along `s`'s chain (`strict`: earlier).
    fn before(&self, x: Site, s: Site, strict: bool) -> bool {
        if x.body() == s.body() {
            return if strict {
                x.rank() < s.rank()
            } else {
                x.rank() <= s.rank()
            };
        }
        match (x, self.child_toward(x.body(), s.body())) {
            (_, None) => false,
            (Site::Entry(_), Some(_)) => true,
            (Site::Statement(_, index), Some(child)) => {
                self.captured_upto[child.index()].is_some_and(|upto| index <= upto)
            }
        }
    }

    /// The latest of `sites` along their chain: the deepest body's, latest within that body.
    fn latest(&self, sites: impl Iterator<Item = Site>) -> Option<Site> {
        sites.max_by_key(|site| (self.depth[site.body().index()], site.rank()))
    }
}

/// Where an answered name is bound and what decides it.
#[derive(Clone, Copy, Debug)]
struct Answered<'g> {
    node: NodeId,
    deciding: Option<QuestionId>,
    edges: &'g [AnswersId],
}

/// What laying a text cost in its three fixpoints, each the measure of how far a growing set
/// travels: linear in the text where every part is recomputed only when what it reads grows.
#[cfg(feature = "perf")]
#[derive(Copy, Clone, PartialEq, Eq, Default, Debug)]
pub struct Laid {
    /// Parts of the bases fixpoint recomputed: a call's inputs, an `AnswersName` edge, a name's
    /// bounds, a question's reads.
    pub recomputed: u64,
    /// Calls recomputed in the inherited names' fixpoint.
    pub inherited: u64,
    /// Names the growth summaries visited, over every name a callee's taken name reaches.
    pub summarized: u64,
}

/// The binding graph: a function of the text alone. Every list it holds is a slice laid in the
/// bump the embedder lent to [`Text::finish`](crate::Text::finish), which it borrows at `'g`; it
/// owns nothing and carries no drop glue, so the bump releases it whole.
pub struct Graph<'g, K: Kept> {
    chains: Chains<'g>,
    /// Each name's site: a site name's own, an answered name's `BindingNode`'s.
    names: &'g [Site],
    /// Each name's declared bounds: `None` only in a scratch text's, for a name nothing reads.
    bounds: &'g [Option<Bounds<K::Term>>],
    /// The names each name's bounds mention.
    bound_mentions: &'g [&'g [NameId]],
    /// Each name's narrowed bounds, where closing its recursion while the text was written gave
    /// some, and the names they mention: site names whose bounds mention none.
    narrowed: &'g [Option<Bounds<K::Term>>],
    narrowed_mentions: &'g [&'g [NameId]],
    /// Per name, whether it was declared at the widest bounds ([`Facts::widest`]) and never
    /// narrowed, so what it is given is kept unchecked.
    widest: &'g [bool],
    /// Each name's place in an order where every name its bounds mention comes before it.
    bound_order: &'g [usize],
    /// Per name, where an answered name is bound; `None` for a site name.
    answered: &'g [Option<Answered<'g>>],
    nodes: &'g [BindingNode<'g>],
    /// Per body, its statement nodes by statement index; a body's entry is the node of its index.
    statements: &'g [Sorted<'g, (u32, NodeId)>],
    questions: &'g [SiteQuestion<'g, K>],
    edges: &'g [PassesName<'g, K>],
    answers: &'g [AnswersName<'g, K>],
    /// Per node, the names its evaluation can read, sorted.
    relevant: &'g [&'g [NameId]],
    /// Per node, the questions an earlier node owns that its evaluation answers itself, sorted.
    borrows: &'g [&'g [QuestionId]],
    /// Per name, the text component it lies in: `None` for a site name, and for an answered name
    /// in none.
    name_components: &'g [Option<ComponentId>],
    /// Per question, the text component it lies in.
    question_components: &'g [Option<ComponentId>],
    /// Per node, the onward calls that reach it from its body's entry or from before
    /// it, the first first: `None` for an entry, and for a statement no such chain reaches.
    pub(crate) reached: &'g [Option<&'g [EdgeId]>],
    /// Per body, the contents its frame closes, each at the site that reads it, in the order given.
    closes: &'g [&'g [(Site, K::Term)]],
    #[cfg(feature = "perf")]
    laid: Laid,
}

impl<'g, K: Kept> Graph<'g, K> {
    /// What laying the text cost in its fixpoints.
    #[cfg(feature = "perf")]
    pub fn laid(&self) -> Laid {
        self.laid
    }

    /// The root body's entry. It binds no site name, owns the calls with no input and the
    /// questions that need only what those calls return.
    pub fn root(&self) -> NodeId {
        NodeId::new(0)
    }

    /// Every node, in `NodeId` order: each body's entry, then the statement nodes.
    pub fn nodes(&self) -> &'g [BindingNode<'g>] {
        self.nodes
    }

    /// The node `node`.
    pub fn node(&self, node: NodeId) -> &'g BindingNode<'g> {
        &self.nodes[node.index()]
    }

    /// The node at `site`, where the site is one: every body's entry, and a statement some
    /// reader's base holds.
    pub fn node_at(&self, site: Site) -> Option<NodeId> {
        node_at(self.statements, site)
    }

    /// `body`'s entry node.
    pub fn entry(&self, body: BodyId) -> NodeId {
        assert!(
            body.index() < self.chains.encloser.len(),
            "{body:?} is not a body of this graph"
        );
        NodeId::new(body.index())
    }

    /// The body `body` nests in, for every body but the root.
    pub fn encloser(&self, body: BodyId) -> Option<BodyId> {
        self.chains.encloser[body.index()]
    }

    /// The contents `body`'s frame closes, each beside the site that reads it, in the order the
    /// text gave them ([`Text::closes`](crate::Text::closes)).
    pub fn closes(&self, body: BodyId) -> &'g [(Site, K::Term)] {
        self.closes[body.index()]
    }

    /// Every question, in `QuestionId` order.
    pub fn questions(&self) -> &'g [SiteQuestion<'g, K>] {
        self.questions
    }

    /// The question `question`.
    pub fn question(&self, question: QuestionId) -> &'g SiteQuestion<'g, K> {
        &self.questions[question.index()]
    }

    /// Every call, in `EdgeId` order.
    pub fn edges(&self) -> &'g [PassesName<'g, K>] {
        self.edges
    }

    /// The call `edge`.
    pub fn edge(&self, edge: EdgeId) -> &'g PassesName<'g, K> {
        &self.edges[edge.index()]
    }

    /// Every `AnswersName` edge, in `AnswersId` order.
    pub fn answers_edges(&self) -> &'g [AnswersName<'g, K>] {
        self.answers
    }

    /// The `AnswersName` edge `edge`.
    pub fn answers_edge(&self, edge: AnswersId) -> &'g AnswersName<'g, K> {
        &self.answers[edge.index()]
    }

    /// Whether `name` is an answered name.
    pub fn is_answered(&self, name: NameId) -> bool {
        self.answered[name.index()].is_some()
    }

    /// The site `name` is bound at: a site name's own, an answered name's `BindingNode`'s.
    ///
    /// # Panics
    ///
    /// Where `name` is not a name of this graph's text, as in a binding made for another.
    pub fn name_site(&self, name: NameId) -> Site {
        let site = self.names.get(name.index());
        *site.unwrap_or_else(|| panic!("{name:?} is not a name of this graph"))
    }

    /// The two terms `name` is declared to lie between.
    pub fn declared(&self, name: NameId) -> Bounds<K::Term> {
        self.bounds[name.index()].expect("a name read is declared bounds")
    }

    /// The bounds closing `name`'s recursion narrowed it to while the text was written, where it
    /// did: `name` lies within these as well as its declared bounds.
    pub fn narrowed(&self, name: NameId) -> Option<Bounds<K::Term>> {
        self.narrowed[name.index()]
    }

    /// The text component `name` lies in: where a knot holding it can form under some binding.
    /// `None` for a site name, and for an answered name no knot can hold.
    pub fn name_component(&self, name: NameId) -> Option<ComponentId> {
        self.name_components[name.index()]
    }

    /// The text component `question` lies in, or `None` where no knot can hold it.
    pub fn question_component(&self, question: QuestionId) -> Option<ComponentId> {
        self.question_components[question.index()]
    }

    /// Whether `x` binds no later than `s` along `s`'s chain. An ancestor's entry binds before
    /// every site below it, and an ancestor's statement before an inner body's entry where the
    /// inner body, or one inside it, captures that statement or a later one.
    pub fn site_le(&self, x: Site, s: Site) -> bool {
        self.chains.before(x, s, false)
    }

    /// Whether `x` binds strictly before `s` along `s`'s chain.
    pub fn site_lt(&self, x: Site, s: Site) -> bool {
        self.chains.before(x, s, true)
    }

    /// What `node` sees of `binding`: the names bound at or before its site.
    pub fn bound_at<D: Domain<Facts: Facts<Kept = K>>>(
        &self,
        node: NodeId,
        binding: &Binding<D>,
    ) -> Binding<D> {
        let site = self.node(node).site;
        binding.filtered(|name| self.site_le(self.name_site(name), site))
    }

    /// `known`, given `name`, kept inside its bounds ([`Known::within`]), `bounded` read only
    /// where the name was not declared widest: nothing lies outside the widest bounds.
    pub(crate) fn kept<D: Domain<Facts: Facts<Kept = K>>>(
        &self,
        domain: &D,
        name: NameId,
        known: Known<D::Content>,
        bounded: impl FnOnce() -> Known<D::Content>,
    ) -> Known<D::Content> {
        match self.widest[name.index()] {
            true => known,
            false => known.within(domain, name, bounded),
        }
    }

    /// What is known of `name` by its declared bounds alone, `binding` written into them, and a name
    /// they mention that `binding` leaves out known by its own; within its narrowed bounds too,
    /// where it has some.
    pub(crate) fn bounded<D: Domain<Facts: Facts<Kept = K>>>(
        &self,
        domain: &D,
        name: NameId,
        binding: &Binding<D>,
    ) -> Known<D::Content> {
        let mentions = self.bound_mentions[name.index()];
        let known = self.between_terms(domain, name, self.declared(name), mentions, binding);
        match self.narrowed[name.index()] {
            None => known,
            Some(terms) => {
                let mentions = self.narrowed_mentions[name.index()];
                let narrowed = self.between_terms(domain, name, terms, mentions, binding);
                narrowed.within(domain, name, || known)
            }
        }
    }

    /// What `name` is known as between `terms`, which mention `mentions`, `binding` written in.
    fn between_terms<D: Domain<Facts: Facts<Kept = K>>>(
        &self,
        domain: &D,
        name: NameId,
        terms: Bounds<K::Term>,
        mentions: &[NameId],
        binding: &Binding<D>,
    ) -> Known<D::Content> {
        let filled = self.filled(domain, mentions, binding);
        let binding = filled.as_ref().unwrap_or(binding);
        if binding.nothing_fits(mentions) {
            return Known::Nothing;
        }
        let at = |term| {
            let applied = domain.apply(term, binding);
            applied.expect("a bound's term applies at every binding")
        };
        let bounds = Bounds {
            lower: at(terms.lower).lower,
            upper: at(terms.upper).upper,
        };
        Known::between(domain, name, bounds)
    }

    /// `binding` with each of `names` it leaves out at its declared bounds; `None` where it leaves
    /// none out.
    fn filled<D: Domain<Facts: Facts<Kept = K>>>(
        &self,
        domain: &D,
        names: &[NameId],
        binding: &Binding<D>,
    ) -> Option<Binding<D>> {
        if names.iter().all(|&name| binding.get(name).is_some()) {
            return None;
        }
        let mut filled = binding.clone();
        for &name in names {
            self.fill(domain, name, &mut filled);
        }
        Some(filled)
    }

    /// Writes `name` into `binding` at its declared bounds, where `binding` leaves it out. A
    /// scratch text's name declared no bounds, which nothing reads, stays out.
    fn fill<D: Domain<Facts: Facts<Kept = K>>>(
        &self,
        domain: &D,
        name: NameId,
        binding: &mut Binding<D>,
    ) {
        if binding.get(name).is_none() && self.bounds[name.index()].is_some() {
            let known = self.bounded(domain, name, binding);
            binding.know(name, known);
        }
    }

    /// `node`'s **view** of `binding`: what is known of each name its evaluation can read, kept
    /// inside its declared bounds, and one `binding` leaves out at those bounds. An answered name
    /// `node` itself binds is left out where `binding` does, for the evaluation to compute.
    pub(crate) fn view<D: Domain<Facts: Facts<Kept = K>>>(
        &self,
        domain: &D,
        node: NodeId,
        binding: &Binding<D>,
    ) -> Binding<D> {
        let relevant = self.relevant(node);
        let mut view = binding.filtered(|name| relevant.binary_search(&name).is_ok());
        // A name's bounds may mention another: that one first.
        let mut order = relevant.to_vec();
        order.sort_by_key(|name| self.bound_order[name.index()]);
        for name in order {
            match view.get(name) {
                Some(known) => {
                    let kept = self.kept(domain, name, known, || self.bounded(domain, name, &view));
                    view.know(name, kept);
                }
                None if self.answered_at(name) != Some(node) => self.fill(domain, name, &mut view),
                None => {}
            }
        }
        view
    }

    /// The binding `edge` passes its callee from a caller bound by `binding`: the names bound
    /// before the callee's entry, plus each mapped name given its applied content, kept inside its
    /// declared bounds. Where the domain cannot compute it, a mapped name is left at its declared
    /// bounds: left out, or given no content where they leave it none, so the call is not
    /// followed. A name the call passes that `binding` leaves out is read at its declared bounds.
    /// The caller's own locals do not pass.
    pub fn passed<D: Domain<Facts: Facts<Kept = K>>>(
        &self,
        domain: &D,
        edge: EdgeId,
        binding: &Binding<D>,
    ) -> Binding<D> {
        let edge = self.edge(edge);
        let entry = edge.target;
        let filled = self.filled(domain, edge.passes, binding);
        let binding = filled.as_ref().unwrap_or(binding);
        let mut passed = binding.filtered(|name| self.site_lt(self.name_site(name), entry));
        // A mapped name's bounds may mention another: that one first.
        let mut order: Vec<usize> = (0..edge.mapping.len()).collect();
        order.sort_by_key(|&index| self.bound_order[edge.mapping[index].0.index()]);
        for index in order {
            let (name, mapping) = edge.mapping[index];
            let known = match binding.nothing_fits(edge.mentions[index]) {
                true => Known::Nothing,
                false => match domain.apply(mapping, binding) {
                    Some(bounds) => Known::between(domain, name, bounds),
                    None if self.bounded(domain, name, &passed) == Known::Nothing => Known::Nothing,
                    None => continue,
                },
            };
            let known = self.kept(domain, name, known, || self.bounded(domain, name, &passed));
            passed.know(name, known);
        }
        passed
    }

    /// The oracle: `node`'s questions answered from scratch under `binding`, which holds every
    /// answered name of `node` they read; any other name it leaves out is read at its declared
    /// bounds. A question that reads a name with no content has no answer. Lays nothing.
    pub fn afresh<D: Domain<Facts: Facts<Kept = K>>>(
        &self,
        domain: &D,
        node: NodeId,
        binding: &Binding<D>,
        answers: &mut impl Answers<D::Facts>,
    ) -> Vec<Option<K::SiteAnswer>> {
        let owns = self.node(node).owns();
        let binding = self.view(domain, node, binding);
        let mut answered = Vec::with_capacity(owns.len());
        for &question in owns {
            let text = self.question(question);
            if binding.nothing_fits(text.reads) {
                answered.push(None);
                continue;
            }
            let mut serve = |declared: usize| {
                let ask = &text.asks[declared];
                let read: Vec<_> = (ask.names.iter())
                    .map(|&name| binding.get(name).and_then(Known::read))
                    .map(|read| read.expect("every name read has content"))
                    .collect();
                domain.ask(ask.question, &read)
            };
            let mut doors = Doors::new(
                question,
                text.reads,
                text.asks,
                &mut serve,
                Default::default(),
            );
            answered.push(Some(answers.answer(question, &mut doors)));
        }
        answered
    }

    /// Whether `passed`, what the call `edge` passes, gives no content to a name the call binds:
    /// such a call is not followed.
    pub(crate) fn passes_nothing<D: Domain<Facts: Facts<Kept = K>>>(
        &self,
        edge: EdgeId,
        passed: &Binding<D>,
    ) -> bool {
        (self.edge(edge).mapping.iter()).any(|(name, _)| passed.get(*name) == Some(Known::Nothing))
    }

    /// The names `node`'s evaluation can read, sorted: a view keeps only these.
    pub fn relevant(&self, node: NodeId) -> &'g [NameId] {
        self.relevant[node.index()]
    }

    /// The questions an earlier node owns that `node`'s evaluation answers itself: deciding
    /// questions of its answered names, and selecting questions of its calls.
    pub(crate) fn borrows(&self, node: NodeId) -> &'g [QuestionId] {
        self.borrows[node.index()]
    }

    /// Whether `name` is bound in `body` or a body inside it.
    pub(crate) fn inside(&self, body: BodyId, name: NameId) -> bool {
        self.chains.within(body, self.name_site(name).body())
    }

    /// Whether a name typed through `call`, taking `takes`, enters the callee's evaluation: where
    /// the callee's entry binds `takes`, or onward calls reach the node that does. Any other take
    /// is read off what the call passes.
    pub(crate) fn enters(&self, call: EdgeId, takes: NameId) -> bool {
        let callee = self.edge(call).callee();
        self.answered_at(takes) == Some(self.entry(callee)) || self.reach(callee, takes).is_some()
    }

    /// The caller's names the name typed through call edge `edge` waits on: all the call passes,
    /// where it enters the callee's evaluation, whose view holds them; otherwise only what reading
    /// the taken name off what the call passes reads.
    pub(crate) fn waits_on(&self, edge: AnswersId) -> &'g [NameId] {
        let typing = self.answers_edge(edge);
        let Source::Call { edge: call, takes } = *typing.source() else {
            unreachable!("an edge through a call")
        };
        match self.enters(call, takes) {
            true => self.edge(call).passes(),
            false => typing.mentions(),
        }
    }

    /// The onward calls that reach the statement node answered `takes` is bound at,
    /// where that node lies in `callee`'s own body.
    pub(crate) fn reach(&self, callee: BodyId, takes: NameId) -> Option<(NodeId, &'g [EdgeId])> {
        let node = self.answered_at(takes)?;
        let site = self.node(node).site;
        if site.body() != callee || matches!(site, Site::Entry(_)) {
            return None;
        }
        Some((node, self.reached[node.index()]?))
    }

    /// Whether onward call `edge`'s owner lies in the body of its target.
    pub(crate) fn owned_inside(&self, edge: EdgeId) -> bool {
        let edge = self.edge(edge);
        self.node(edge.owner).site.body() == edge.callee()
    }

    /// The node an answered name is bound at, or `None` for a site name.
    pub(crate) fn answered_at(&self, name: NameId) -> Option<NodeId> {
        self.answered[name.index()].map(|at| at.node)
    }

    /// The question an answered name's edges hang on, if any.
    pub(crate) fn deciding(&self, name: NameId) -> Option<QuestionId> {
        self.answered[name.index()]?.deciding
    }

    /// The edge typing answered `name` where its deciding question's answer takes `arm`, or its
    /// one edge on a site, through a call or a term, where `arm` is `None`.
    pub(crate) fn typing(&self, name: NameId, arm: Option<u32>) -> Option<AnswersId> {
        let at = self.answered[name.index()]?;
        at.edges.iter().copied().find(|&edge| {
            let on_arm = match self.answers_edge(edge).source {
                Source::Arm { arm, .. } => Some(arm),
                Source::Call { edge, .. } => match self.edge(edge).on {
                    On::Arm { arm, .. } => Some(arm),
                    On::Site(_) => None,
                },
                Source::Site { .. } => None,
            };
            on_arm == arm
        })
    }
}

/// The node at `site` among `statements`, each body's statement nodes: a body's entry is the node
/// of its index, and a statement one only where its body lists it.
fn node_at(statements: &[Sorted<'_, (u32, NodeId)>], site: Site) -> Option<NodeId> {
    match site {
        Site::Entry(body) => (body.index() < statements.len()).then(|| NodeId::new(body.index())),
        Site::Statement(body, index) => {
            let nodes = statements.get(body.index())?;
            nodes.get(index).map(|&(_, node)| node)
        }
    }
}
