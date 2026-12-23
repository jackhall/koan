//! What the embedder supplies: the facts the graph keeps, the domain one call reads, the answer
//! function, and the bindings it reads.
//!
//! The crate decides ownership, edges and reuse, and never an answer's content. The domain comes
//! in two parts. [`Kept`] names what the graph and its instances keep: a term of a call's mapping
//! or of an `AnswersName` edge on an arm or a site, a `NameQuestion`, a `NameAnswer` and a
//! `SiteAnswer`, each `Copy`, naming no content and borrowing nothing, so a graph is one type
//! whatever facts it is laid over. [`Facts`] names its `Kept` and answers about them: each term's
//! mentions, and each `NameQuestion`'s count of answers and each answer's index below it. [`Domain`] is handed to each `instance` call and names the
//! **content** a binding holds, which may borrow that call: what a `NameQuestion` asks of
//! contents, how a term applies, the **union** and **meet** of contents and whether one lies under
//! another, the **rigid** a term writes for a name with no content, a content's digest and whether
//! it lasts as long as the graph.
//!
//! What is known of a name is a [`Known`]: its content, two [`Bounds`] it lies between, or that no
//! content fits it. [`Known::between`] makes every pair of bounds, and [`Known::within`] keeps a
//! name inside the ones it is declared at.
//!
//! Since no kept type names a content, holding one does not compile. An [`Answers`] answers one
//! `SiteQuestion`, reaching the binding only through the [`Doors`] it is handed and making only
//! the asks its question declares, so every ask lands in the instance's admission.
//!
//! The embedder keeps these contracts, which the crate's correctness rests on:
//!
//! - **Answers are counted.** A `NameQuestion` has [`Facts::answer_count`] answers, at least one,
//!   and every answer [`Domain::ask`] gives has an index below it.
//! - **A digest is its content.** Two contents with one [`Domain::digest`] are one content, and a
//!   content that [`Domain::lasts`] stays readable for the graph's life.
//! - **Applying never grows unreported.** [`Domain::apply`]'s result is no deeper than the
//!   term's `Built` depth plus the deepest content it substitutes. A part of a caller's name,
//!   such as an element solved out of a list, is reported [`Nesting::Bare`], and where `apply`
//!   cannot compute the part, over open content for one, it gives the part at the content's two
//!   ends, or returns `None` and leaves the callee's name at its declared bounds. Without that, a self-call taking a part of its own name nests forever. A union is
//!   no deeper than its deepest alternative, and holds each alternative once, a union's
//!   alternatives among them, so a recursion that adds an alternative already there repeats.
//! - **The empty union is no alternative.** Applying a term with a name it mentions only as an
//!   alternative bound to `union(&[])` leaves that alternative out. Where no alternative is
//!   left, it gives `union(&[])` itself, so its digest tells the crate nothing is left.
//! - **The order is the domain's own.** [`Domain::under`] is reflexive and transitive,
//!   [`Domain::union`] gives a content above each it is given and under every other such, and
//!   [`Domain::meet`] one under both and above every other such. [`Domain::end`] gives a content
//!   that mentions no name, under every content `content` can stand for at [`End::Lower`] and above
//!   them at [`End::Upper`]. A bound's term applies at every binding.
//! - **Undecided is said.** An ask of a name known by its bounds gives the answer every content
//!   between them has, and the answer that stands for undecided where they differ.
//! - **Answering is deterministic.** The same answers to the same asks in the same order give the
//!   same asks and the same `SiteAnswer`.
//! - **Reads name what an answer depends on.** A question's reads are every name its answer
//!   depends on. An earlier answer reaches it through an answered name, which it reads as any
//!   other name, and the crate computes the site names behind it.
//! - **Open names and rigids stay apart.** A name left open inside passed content stands for its
//!   own unknown, even where the callee binds a name with the same id. So does each occurrence of
//!   a rigid: no judgement relates two. An ask over several names answers as for unrelated
//!   unknowns where one of them is open or a rigid.
//!
//! See [the crate's README](../README.md#the-domains-contract).

use std::collections::BTreeMap;
use std::fmt;
use std::hash::{Hash, Hasher};

use crate::graph::Ask;
use crate::id::{EdgeId, NameId, QuestionId};

/// How a term mentions one of the names it is over.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Nesting {
    /// The name itself, or a part of it.
    Bare,
    /// Inside a type the mapping builds.
    Built,
    /// One alternative of a union the term builds: the name itself, beside the union's other
    /// alternatives. A union adds no depth.
    Alternative,
}

/// The two ends a name lies between: every content it can hold lies above `lower` and under
/// `upper`.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Bounds<T> {
    pub lower: T,
    pub upper: T,
}

impl<T> Bounds<T> {
    /// Both ends at `at`.
    pub fn point(at: T) -> Self
    where
        T: Copy,
    {
        Self {
            lower: at,
            upper: at,
        }
    }

    /// Each end through `each`.
    pub fn map<U>(self, mut each: impl FnMut(T) -> U) -> Bounds<U> {
        Bounds {
            lower: each(self.lower),
            upper: each(self.upper),
        }
    }
}

/// One end of what a content can stand for.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum End {
    Lower,
    Upper,
}

/// What is known of a name under a binding.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Known<C> {
    /// Its content, which may mention names left open.
    Content(C),
    /// It lies between two contents. `name` is the unknown itself: the name that has no content,
    /// wherever it has been taken to.
    Between { name: NameId, bounds: Bounds<C> },
    /// No content fits it: its bounds cross, or it takes or mentions a name that has none.
    Nothing,
}

/// What an ask reads of a name: its content, or the two contents it lies between. A name with no
/// content is never read, so its question has no answer.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Read<C> {
    Content(C),
    Between { name: NameId, bounds: Bounds<C> },
}

impl<C> From<Read<C>> for Known<C> {
    fn from(read: Read<C>) -> Self {
        match read {
            Read::Content(content) => Known::Content(content),
            Read::Between { name, bounds } => Known::Between { name, bounds },
        }
    }
}

impl<C: Copy> Read<C> {
    /// Each content through `each`.
    pub fn map<U>(self, mut each: impl FnMut(C) -> U) -> Read<U> {
        match self {
            Read::Content(content) => Read::Content(each(content)),
            Read::Between { name, bounds } => Read::Between {
                name,
                bounds: bounds.map(each),
            },
        }
    }
}

impl<C: Copy> Known<C> {
    /// What an ask reads of the name, `None` where it has no content.
    pub fn read(self) -> Option<Read<C>> {
        match self {
            Known::Content(content) => Some(Read::Content(content)),
            Known::Between { name, bounds } => Some(Read::Between { name, bounds }),
            Known::Nothing => None,
        }
    }

    /// The content, where there is one.
    pub fn content(self) -> Option<C> {
        match self {
            Known::Content(content) => Some(content),
            Known::Between { .. } | Known::Nothing => None,
        }
    }

    /// Each content through `each`.
    pub fn map<U>(self, mut each: impl FnMut(C) -> U) -> Known<U> {
        match self {
            Known::Content(content) => Known::Content(each(content)),
            Known::Between { name, bounds } => Known::Between {
                name,
                bounds: bounds.map(each),
            },
            Known::Nothing => Known::Nothing,
        }
    }

    /// What is known of the unknown `name` that lies between `bounds`: the content both ends are, or
    /// read as, nothing where the lower end does not lie under the upper, and otherwise the two.
    pub(crate) fn between<D: Domain<Content = C>>(
        domain: &D,
        name: NameId,
        bounds: Bounds<C>,
    ) -> Self {
        if domain.digest(bounds.lower) == domain.digest(bounds.upper) {
            return Known::Content(bounds.lower);
        }
        let ends = bounds.ends(domain);
        if domain.digest(ends.lower) == domain.digest(ends.upper) {
            return Known::Content(ends.lower);
        }
        match domain.under(ends.lower, ends.upper) {
            true => Known::Between { name, bounds },
            false => Known::Nothing,
        }
    }

    /// What is known of `name` where this is worked out for it or given it and `declared` gives
    /// what it is declared at: kept inside the declared bounds, so that binding more never takes
    /// the name outside them. A content that does not lie between them leaves no content, and a
    /// name declared at one content lying between what was worked out is that content. Bounds are
    /// cut by their ends alone, so a content with a rigid or an open name that they cut becomes the
    /// range between the cut ends: keeping its shape would be solving, the domain's own, and the
    /// identity the cut drops is one no judgement relates to another
    /// ([bounds](../README.md#bounds)).
    pub(crate) fn within<D: Domain<Content = C>>(
        self,
        domain: &D,
        name: NameId,
        declared: impl FnOnce() -> Self,
    ) -> Self {
        let (name, bounds) = match self {
            Known::Nothing => return self,
            Known::Content(content) => (name, Bounds::point(content)),
            Known::Between { name, bounds } => (name, bounds),
        };
        let ends = bounds.ends(domain);
        let declared = declared();
        let limits = match declared {
            Known::Nothing => return Known::Nothing,
            Known::Content(content) => Bounds::point(content),
            Known::Between { bounds, .. } => bounds,
        };
        let closed = limits.ends(domain);
        // Declared at one content that lies between what was worked out: the name is that content,
        // with the rigids it mentions, which the ends alone would lose.
        if matches!(declared, Known::Content(_))
            && domain.under(ends.lower, closed.lower)
            && domain.under(closed.upper, ends.upper)
        {
            return declared;
        }
        let above = domain.under(closed.lower, ends.lower);
        let below = domain.under(ends.upper, closed.upper);
        if above && below {
            return self;
        }
        // An end that lies within the other is kept as it is, with the open names it mentions.
        let lower = match above {
            true => bounds.lower,
            false if domain.under(ends.lower, closed.lower) => limits.lower,
            false => domain.union(&[ends.lower, closed.lower]),
        };
        let upper = match below {
            true => bounds.upper,
            false if domain.under(closed.upper, ends.upper) => limits.upper,
            false => domain.meet(ends.upper, closed.upper),
        };
        Known::between(domain, name, Bounds { lower, upper })
    }
}

impl<C: Copy> Bounds<C> {
    /// The contents every content between these lies between, each mentioning no name.
    pub fn ends<D: Domain<Content = C>>(self, domain: &D) -> Self {
        Bounds {
            lower: domain.end(self.lower, End::Lower),
            upper: domain.end(self.upper, End::Upper),
        }
    }
}

/// What the graph and its instances keep: the text's terms and the asks and answers an instance
/// is made of, each `Copy`, naming no content and borrowing nothing, so a graph is laid over
/// facts that borrow without borrowing them.
pub trait Kept: 'static {
    /// What a call maps a callee's name to, and what an `AnswersName` edge on an arm or a site
    /// gives an answered name: a term over names, each left open where it appears.
    type Term: Copy + Eq + fmt::Debug;
    /// One judgement about one or more bound names.
    type NameQuestion: Copy + Eq + Hash + fmt::Debug;
    /// A `NameQuestion`'s answer.
    type NameAnswer: Copy + Eq + fmt::Debug;
    /// One `SiteQuestion` answered under a binding.
    type SiteAnswer: Copy + PartialEq + fmt::Debug;
}

/// The facts a graph is laid over and its instances read: what each kept term mentions, and each
/// kept ask's answers.
pub trait Facts {
    /// The types the graph and its instances keep.
    type Kept: Kept;

    /// Hands `visit` each name `term` mentions, with how: bare, inside a type it builds, or as one
    /// alternative of a union it builds. The caller keeps what it is handed.
    fn mentions(&self, term: <Self::Kept as Kept>::Term, visit: &mut impl FnMut(NameId, Nesting));

    /// The arm an answer takes, if it decides one.
    fn arm(&self, answer: <Self::Kept as Kept>::SiteAnswer) -> Option<u32>;

    /// Whether `answer`, `question`'s and deciding no arm, leaves `arm` possible: some binding of
    /// what is open takes it. Read only where [`Self::arm`] gives `None`. The bounds of a name
    /// come from the arms this leaves.
    fn may_take(
        &self,
        question: QuestionId,
        answer: <Self::Kept as Kept>::SiteAnswer,
        arm: u32,
    ) -> bool {
        let _ = (question, answer, arm);
        true
    }

    /// Whether `answer` to `question` is one every content gives: an answer, not the one that
    /// stands for undecided. The builder gives an answer while the text is written only where it
    /// settles.
    fn settles(
        &self,
        question: <Self::Kept as Kept>::NameQuestion,
        answer: <Self::Kept as Kept>::NameAnswer,
    ) -> bool;

    /// Whether `bounds` are the widest a name can be declared at, so no content lies outside
    /// them: a name declared so keeps whatever it is given unchecked. `false` by default, which
    /// checks every name.
    fn widest(&self, bounds: Bounds<<Self::Kept as Kept>::Term>) -> bool {
        let _ = bounds;
        false
    }

    /// How many answers `question` has: at least one.
    fn answer_count(&self, question: <Self::Kept as Kept>::NameQuestion) -> u32;

    /// `answer`'s index among `question`'s answers, below [`Self::answer_count`].
    fn answer_index(
        &self,
        question: <Self::Kept as Kept>::NameQuestion,
        answer: <Self::Kept as Kept>::NameAnswer,
    ) -> u32;

    /// The answer at `index` among `question`'s answers: [`Self::answer_index`]'s inverse.
    fn nth_answer(
        &self,
        question: <Self::Kept as Kept>::NameQuestion,
        index: u32,
    ) -> <Self::Kept as Kept>::NameAnswer;
}

/// What one `instance` call reads: the content a binding holds, and the judgements over it.
pub trait Domain: Sized {
    /// The facts the graph this domain reads is laid over.
    type Facts: Facts;
    /// What a name is bound to: a term that may mention names, each left open where it appears.
    /// It may borrow the call it is read in.
    type Content: Copy + Eq + Hash + fmt::Debug;

    /// The answer to `question` about names read as `read` says, in the ask's order: where a name
    /// has no content, the answer every content between its bounds gives, and the answer that
    /// stands for undecided where they differ.
    fn ask(&self, question: NameQuestion<Self>, read: &[Read<Self::Content>]) -> NameAnswer<Self>;

    /// `term` with what each name it mentions is written as ([`Binding::written`]) in its place:
    /// both ends one content, or the term read at each end where a part of a name that has no
    /// content is known only there. `None` leaves the name it is for at its declared bounds, and is
    /// owed wherever a part cannot be computed: the result is never deeper than the term's `Built`
    /// depth plus the deepest content substituted. No name `term` mentions is known to have no
    /// content that fits it.
    fn apply(&self, term: Term<Self>, binding: &Binding<Self>) -> Option<Bounds<Self::Content>>;

    /// The union of `alternatives`: a content holding each once, a union's alternatives among
    /// them. The union of none is the **empty union**, which applying leaves out wherever a name
    /// bound to it is one alternative of a union.
    fn union(&self, alternatives: &[Self::Content]) -> Self::Content;

    /// The greatest content under `left` and `right`, which mention no name.
    fn meet(&self, left: Self::Content, right: Self::Content) -> Self::Content;

    /// Whether `lower` lies under `upper`, neither mentioning a name.
    fn under(&self, lower: Self::Content, upper: Self::Content) -> bool;

    /// `content` read at one end of each name it mentions: itself where it mentions none.
    fn end(&self, content: Self::Content, end: End) -> Self::Content;

    /// What a term writes for `name` where it has no content: one term per name and `bounds`,
    /// standing for whatever the run binds there. The bounds mention no name.
    fn rigid(&self, name: NameId, bounds: Bounds<Self::Content>) -> Self::Content;

    /// `content`'s digest: two contents with one digest are one content.
    fn digest(&self, content: Self::Content) -> u128;

    /// Whether `content`, given site name `name` by an onward call, is what a run binding `name`
    /// at its site would bind: never a rigid, nor a bound standing for several contents.
    fn arrives(&self, name: NameId, content: Self::Content) -> bool;

    /// Whether `content` stays readable for the graph's life.
    fn lasts(&self, content: Self::Content) -> bool;
}

/// A domain's term.
pub(crate) type Term<D> = <<<D as Domain>::Facts as Facts>::Kept as Kept>::Term;
/// A domain's `NameQuestion`.
pub(crate) type NameQuestion<D> = <<<D as Domain>::Facts as Facts>::Kept as Kept>::NameQuestion;
/// A domain's `NameAnswer`.
pub(crate) type NameAnswer<D> = <<<D as Domain>::Facts as Facts>::Kept as Kept>::NameAnswer;

/// The embedder's answer function.
pub trait Answers<F: Facts> {
    /// Answers `question`, reading the binding only through `doors`. Must be deterministic: the
    /// same answers to the same asks in the same order give the same asks and the same answer.
    fn answer(
        &mut self,
        question: QuestionId,
        doors: &mut Doors<'_, F>,
    ) -> <F::Kept as Kept>::SiteAnswer;

    /// Told of each evaluation an `instance` call enters, by its index within the call
    /// ([`Doors::own_evaluation`]), beside the call that entered it and the evaluation that made
    /// that call; `None` for the evaluation asked for. What the embedder's report reads to place an
    /// evaluation among those the call reaches; it must not change an answer.
    fn entering(&mut self, evaluation: u32, by: Option<(EdgeId, u32)>) {
        let _ = (evaluation, by);
    }
}

/// What each name is known as: its content, where an embedder binds it, and in a binding the crate
/// hands out, its bounds too. A name an embedder's binding leaves out is open, and is read at its
/// declared bounds. A call's input, never kept.
pub struct Binding<D: Domain> {
    names: BTreeMap<NameId, Known<D::Content>>,
}

impl<D: Domain> Binding<D> {
    /// The binding that leaves every name open.
    pub fn new() -> Self {
        Self {
            names: BTreeMap::new(),
        }
    }

    /// Binds `name` to `content`, replacing what it held.
    pub fn bind(&mut self, name: NameId, content: D::Content) {
        self.know(name, Known::Content(content));
    }

    /// Records what is known of `name`, replacing what was.
    pub fn know(&mut self, name: NameId, known: Known<D::Content>) {
        self.names.insert(name, known);
    }

    /// What is known of `name`, or `None` where the binding leaves it out.
    pub fn get(&self, name: NameId) -> Option<Known<D::Content>> {
        self.names.get(&name).copied()
    }

    /// What a term writes for `name`: its content, or its rigid between the bounds it is known by.
    /// `None` where the binding leaves it out, or no content fits it.
    pub fn written(&self, domain: &D, name: NameId) -> Option<D::Content> {
        match self.get(name)? {
            Known::Content(content) => Some(content),
            Known::Between { name, bounds } => Some(domain.rigid(name, bounds.ends(domain))),
            Known::Nothing => None,
        }
    }

    /// Whether no content fits one of `names`.
    pub(crate) fn nothing_fits(&self, names: &[NameId]) -> bool {
        (names.iter()).any(|&name| self.get(name) == Some(Known::Nothing))
    }

    /// The names the binding holds and what is known of each, in `NameId` order.
    pub fn iter(&self) -> impl Iterator<Item = (NameId, Known<D::Content>)> {
        self.names.iter().map(|(name, known)| (*name, *known))
    }

    /// The binding with only the names `keep` admits.
    pub(crate) fn filtered(&self, mut keep: impl FnMut(NameId) -> bool) -> Self {
        let names = self.names.iter().filter(|(name, _)| keep(**name));
        Self {
            names: names.map(|(name, known)| (*name, *known)).collect(),
        }
    }
}

impl<D: Domain> Default for Binding<D> {
    fn default() -> Self {
        Self::new()
    }
}

impl<D: Domain> Clone for Binding<D> {
    fn clone(&self) -> Self {
        Self {
            names: self.names.clone(),
        }
    }
}

impl<D: Domain> PartialEq for Binding<D> {
    fn eq(&self, other: &Self) -> bool {
        self.names == other.names
    }
}

impl<D: Domain> Eq for Binding<D> {}

impl<D: Domain> Hash for Binding<D> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.names.hash(state);
    }
}

impl<D: Domain> fmt::Debug for Binding<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.names.iter()).finish()
    }
}

/// The one way an answer function reaches the binding: each ask goes through here, checked
/// against the asks its question declares, and is served by whatever the caller supplies — the
/// domain over a binding, or a handle's fields in a replay.
pub struct Doors<'a, F: Facts> {
    question: QuestionId,
    reads: &'a [NameId],
    asks: &'a [Ask<'a, F::Kept>],
    serve: &'a mut dyn FnMut(usize) -> <F::Kept as Kept>::NameAnswer,
    answering: Answering,
}

/// Which evaluation answers a question, within the `instance` call that makes it: what the
/// embedder's report reads to say where an answer was made, which must not change the answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Answering {
    /// The call whose edge first entered the instance answering; `None` at the instance asked
    /// for, and in a replay.
    pub entered: Option<EdgeId>,
    /// The evaluation answering, by its index within the `instance` call, where the question is
    /// its node's own; `None` for a question it borrows, and in a replay.
    pub own: Option<u32>,
}

impl<'a, F: Facts> Doors<'a, F> {
    /// Doors for answering `question`, which reads `reads` and declares `asks`; `serve` answers
    /// the declared ask at a position. `answering` says which evaluation answers.
    pub(crate) fn new(
        question: QuestionId,
        reads: &'a [NameId],
        asks: &'a [Ask<'a, F::Kept>],
        serve: &'a mut dyn FnMut(usize) -> <F::Kept as Kept>::NameAnswer,
        answering: Answering,
    ) -> Self {
        Self {
            question,
            reads,
            asks,
            serve,
            answering,
        }
    }

    /// Runs `answer` on doors for `question` over facts `G` that keep what `F` keeps, each read
    /// and each declared ask's names through `rename`, each ask served as these serve it: how a
    /// scratch text's answer function is handed the text's names.
    pub(crate) fn renamed<G: Facts<Kept = F::Kept>, R>(
        &mut self,
        question: QuestionId,
        rename: impl Fn(NameId) -> NameId,
        answer: impl FnOnce(&mut Doors<'_, G>) -> R,
    ) -> R {
        let reads: Vec<NameId> = self.reads.iter().map(|&name| rename(name)).collect();
        // Every ask's renamed names end to end, each ask keeping its own run.
        let names: Vec<NameId> = (self.asks.iter())
            .flat_map(|ask| ask.names().iter().map(|&name| rename(name)))
            .collect();
        let mut start = 0;
        let asks: Vec<Ask<'_, F::Kept>> = (self.asks.iter())
            .map(|ask| {
                let run = &names[start..start + ask.names().len()];
                start += ask.names().len();
                Ask::new(run, ask.question())
            })
            .collect();
        let mut serve = |declared: usize| (self.serve)(declared);
        answer(&mut Doors::new(
            question,
            &reads,
            &asks,
            &mut serve,
            self.answering,
        ))
    }

    /// The call whose edge first entered the instance answering, within the `instance` call that
    /// makes it; `None` at the instance asked for, and in a replay. It says where an answer was
    /// made, for the embedder's report, and must not change the answer.
    pub fn entered(&self) -> Option<EdgeId> {
        self.answering.entered
    }

    /// The evaluation answering, by its index within the `instance` call that makes it, where the
    /// question is its node's own ([`Answering::own`]). Two answers carrying one index were made
    /// by one instance; like [`entered`](Self::entered), it must not change the answer.
    pub fn own_evaluation(&self) -> Option<u32> {
        self.answering.own
    }

    /// Asks `question` of `names`, in order, and returns the answer.
    ///
    /// # Panics
    ///
    /// Where a name is not among the reads the text declared for the question being answered, or
    /// the question does not declare this ask: the description and the answer function disagree.
    pub fn ask(
        &mut self,
        names: &[NameId],
        question: <F::Kept as Kept>::NameQuestion,
    ) -> <F::Kept as Kept>::NameAnswer {
        for name in names {
            assert!(
                self.reads.contains(name),
                "{:?} asked about {name:?}, which it does not read",
                self.question,
            );
        }
        let declared = self
            .asks
            .iter()
            .position(|ask| ask.names() == names && ask.question() == question);
        let Some(declared) = declared else {
            panic!(
                "{:?} makes an ask it does not declare: {question:?} of {names:?}",
                self.question
            );
        };
        (self.serve)(declared)
    }
}
