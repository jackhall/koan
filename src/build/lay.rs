//! The **fold to the binding graph's text**: the load's records read as the description the
//! binding graph is laid from ([the binding graph](../../design/binding-graph.md),
//! [the crate](../../bindgraph/README.md)), and the facts the graph keeps beside it
//! ([`GraphFacts`]).
//!
//! - **Bodies** are the bodies that own units: the program, each callable and each quote's code,
//!   nested as their shapes are. A body's statements are its units in order, then one for its
//!   closing record. Before a unit's statement come those the run binds first: a statement of its
//!   own for each part the unit holds in place ([`held`]), inner first then left to right, each
//!   after the inline bodies evaluating it runs; then the inline bodies the unit runs itself. An
//!   inline body — a block, a `MODULE` body — runs in its encloser, and is laid there as an owning
//!   body is: a statement for its entry, then its units', each after what it holds. So no
//!   statement binds two units' names, and no holder's arrival reads a name its own statement
//!   binds.
//! - **Site names** are the unknowns a question or a call's mapping reads: a type name by its
//!   level, read off the chain of the body that reads it, and a module binder's two names
//!   ([`NameKind`]), the type its module carries — by its [`Carried`](DerivedTerm::Carried) term,
//!   or as a path class's recipe reads it — and its content. Each binds where the unknown binds.
//!   Any other derived name but a decided one is no name: a question reading it reads the names
//!   its term is written over. A path class's variable is no name either: a question reading it
//!   reads the names its recipe does, the content name only where the class reads the binder's
//!   identity, under a view or any other tree over the binder; and, of the binders the class is
//!   read off, those the question reads already ([`Fold::under_read`]), so it waits on no other.
//! - **Answered names** are the decided derived names ([`DerivedTerm::Decided`]), one per segment
//!   reading it, since its types are written in that segment's levels: its deciding question is
//!   laid at the segment's closing, and an `AnswersName` edge on each of its arms gives the name
//!   that arm's type. One whose question and arms read no name the chain binds is constant, and
//!   one with an arm written over a path class, which no term spells, is read through its
//!   question and arms.
//! - **Questions** are the stored site questions whose decision some binding may change: each ask
//!   with no answer at every binding is a `NameQuestion` over the names it reads on the question's
//!   chain. A question all of whose needed asks hold one answer at every binding of its chain is
//!   decided by the text, and is laid as no question; so is one that keeps no ask, each answered
//!   as at the load. One reading a name no binding writes in — a level no body homes — is left
//!   out, and counted ([`GraphFacts::left`]): the load lays none.
//! - **Calls**: each candidate of a use's selection question passes its callee what its laid
//!   mapping says, on the candidate's arm; a call the text selects, where the question is decided
//!   by the text or the walk traced the use, passes it at the call's site. A module parameter's
//!   carried and content names are mapped by two terms over the content tree the call passes, a
//!   bare leaf on a binder by the binder's two names, and a holder by its carried name alone. One
//!   typed at a bare `FOR ALL` name binds the name, where nothing else maps it, to the type the
//!   module carries ([`TreeReading::Type`]).
//! - **Holders** ([`held`]): a `LET` binder holding a call's value whole binds at its statement.
//!   Where an answer through the call gives its type, its arrival — a callable result's answered
//!   name or closed term — is what an onward call gives it, so the instance that follows the call
//!   makes the holder's too.
//! - A body's entry is **open to callers** outside the text where its name escapes, where it is a
//!   quote's code, and where an `EVAL` offers it to the code it runs. Composed code's own body is
//!   one, inside a root that binds nothing.
//!
//! [`Layout`] places each node's handle in its body's slab, the words a frame of the body holds, and
//! [`Instances`] is the agent's: the crate's `Bound` over the program's graph, which every step
//! borrows to make and read the instances its frames reach.
//!
//! [`GraphAnswers`] is the answer function: the site question's own [`decide`], each ask a binding
//! may change asked through the crate's doors and every other answered as at the load; and a
//! deciding question's ask, its answer's index the arm.

mod calls;
mod held;

use bindgraph::{
    Answers, BodyId, Bounds, Doors, EdgeId, Facts, Kept, NameId, Nesting, NodeId, QuestionId,
    Site as GraphSite, Text,
};

use self::calls::{CallAt, LaidCall};
use crate::memory::{BumpAllocator, BumpBackedMap, BumpVec, Lays, bump_table, collect};
use crate::scope::Summary;
use crate::scope::{
    Address, Answer, Asks, Binder, BinderAt, BinderPart, Called, Decider, DerivedName, DerivedTerm,
    Fixed, Holding, Leaf, LexicalLevel, LoadFacts, NameAddress, PartAt, Passes, Passing, PathEntry,
    Payload, PointAsk, Question, Reach, Resolution, Resolved, Rule, Run, Segment, Selectable,
    Selecting, ShapeKind, Shapes, Site, SiteAnswer, SiteLayout, SiteQuestion, SiteRule, Slot,
    Target, Tree, UnitIndex, Unknown, Visit, below_every, decide, fixes_member, free_variables,
    tree_own_types,
};
use crate::source::SourceRef;
use crate::type_lattice::{
    DeclaredType, DerivedId, Interval, KKind, KType, Parametric, PathClass, TypeNode, Variable,
    bound_above,
};
use crate::values::{Chain, ContentDigest};

/// The name of the part at `at`, read off the binder `of`.
fn part_name(of: Unknown, at: PartAt) -> Unknown {
    Unknown {
        segment: of.segment,
        at: Address::Part(at),
    }
}

/// Where a name stands in the types written over it: a site name's lexical level, a derived name
/// by its term's id, or a path class's variable.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum NameVariable {
    Level(usize),
    Derived(DerivedId),
    Path(PathClass),
}

impl NameVariable {
    /// The name `variable` is, where it is one.
    pub fn of(variable: Variable) -> Option<NameVariable> {
        match variable {
            Variable::Lexical { level, .. } => Some(NameVariable::Level(level)),
            Variable::Derived { term, .. } => Some(NameVariable::Derived(term)),
            Variable::Path { class, .. } => Some(NameVariable::Path(class)),
            _ => None,
        }
    }
}

/// A stored site question's key: its body, its site and its rule.
pub type SiteKey = (Segment, crate::scope::Site, SiteRule);

/// A term of the graph's text, by its index among the fold's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TermId(u32);

/// A `NameQuestion`: one ask of a stored site question, by its index among the fold's.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AskId(u32);

/// Which of the names an unknown binds a name of the graph is: a type name, or one of a module
/// binder's two names, the type its module carries and its content.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum NameKind {
    Type,
    Carried,
    Content,
}

/// The ends of a name no reader knows narrower ends of.
const WIDEST: Interval<KType> = Interval {
    lower: KType::NEVER,
    upper: KType::ANY,
};

/// One name of the graph: its address, which of the names there it is, and the closed types it is
/// declared to lie between, the ends its readers' variables lie between.
/// The variable it is in the types written over it is the reader's: a capture crossing into a
/// quote's code is the name its source reads, spelled by a variable of the code's own.
#[derive(Clone, Copy, Debug)]
pub struct GraphName {
    pub address: NameAddress,
    pub kind: NameKind,
    pub lower: KType,
    pub upper: KType,
}

impl GraphName {
    /// The bound the graph keeps the name's content under, by the order: a type minted at the run
    /// *fits* the porous type a name is declared at, itself or as a union's member, but the order
    /// never looks at a signature's members, at any depth. So a module lies there under `Module`
    /// alone, and any other such type under `Any`; what is declared still bounds the name left open.
    pub fn under(&self, types: &Chain<'_, '_, '_, '_>, scratch: BumpAllocator<'_>) -> KType {
        let one = |ty: KType| match ty.kind_of(types) {
            KKind::Signature => KType::EMPTY_SIGNATURE,
            _ if types.porous(ty) => KType::ANY,
            _ => ty,
        };
        let TypeNode::Union { members } = types.node(self.upper) else {
            return one(self.upper);
        };
        let mut under = BumpVec::with_capacity_in(members.len(), scratch);
        under.extend(members.iter().map(one));
        match members.iter().eq(under.iter().copied()) {
            true => self.upper,
            false => types.union_of(scratch, &under),
        }
    }
}

/// What a call maps a callee's name to.
#[derive(Clone, Copy, Debug)]
pub enum GraphTerm<'g> {
    /// A type written over names, beside each name it mentions and how, and the variable each
    /// such name is in it.
    Type {
        ty: DeclaredType<Parametric>,
        mentions: &'g [(NameId, Nesting)],
        variables: &'g [(NameId, NameVariable)],
    },
    /// What the variable `ty` of the path class `class`, read in `segment`, is under a binding of
    /// the names its recipe reads (module substitution): each name's type
    /// written into the types the recipe holds, each module binder's read by its content tree.
    Path {
        ty: Parametric,
        class: PathClass,
        segment: Segment,
        mentions: &'g [(NameId, Nesting)],
        variables: &'g [(NameId, NameVariable)],
    },
    /// A name of the caller's, passed on bare.
    Name(NameId),
    /// The type a module the text fixes carries into its callee, or a callable's result carries:
    /// its carried name's. Its ends are written over names as a `Type`
    /// term is; where they close to one type, that is the carried content a frame binds.
    Carried {
        typed: Interval,
        mentions: &'g [(NameId, Nesting)],
        variables: &'g [(NameId, NameVariable)],
    },
    /// A module a call passes by its content tree, written at `site` of `segment` over the names
    /// `mentions` lists, `variables` the variable each type name among them is: the content a
    /// binding gives the callee's carried name (`carried`) or its content name, read off the tree
    /// with the binding written in by tree application, where it fits `declared`, the parameter's
    /// closed declared type, or, `None` for a parameter typed at a bare `FOR ALL` name, where it
    /// is a module's. With `part`, a part of the callee's parameter, the content is that of what
    /// the tree holds there, where it is a module's. Read as a type, the carried type is what the
    /// call binds that `FOR ALL` name to.
    Tree {
        tree: &'g Tree<'g>,
        segment: Segment,
        site: Site,
        declared: Option<KType>,
        mentions: &'g [(NameId, Nesting)],
        variables: &'g [(NameId, NameVariable)],
        part: Option<BinderPart<'g>>,
        reading: TreeReading,
    },
}

impl<'g> GraphTerm<'g> {
    /// Each name the term mentions, beside how.
    fn mentions(&self) -> impl Iterator<Item = (NameId, Nesting)> + use<'g> {
        let (mentions, passed) = match *self {
            GraphTerm::Type { mentions, .. }
            | GraphTerm::Path { mentions, .. }
            | GraphTerm::Carried { mentions, .. }
            | GraphTerm::Tree { mentions, .. } => (mentions, None),
            GraphTerm::Name(name) => (&[][..], Some((name, Nesting::Bare))),
        };
        mentions.iter().copied().chain(passed)
    }
}

/// What a [`GraphTerm::Tree`] gives the name it maps: the type the passed module carries, as a
/// carried name's content or as a type name's, or its content.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TreeReading {
    Carried,
    Type,
    Content,
}

/// One ask of a question of `segment`'s, over the names it reads in order, beside the variable
/// each is in its question, by its name's index among `names`: a name a path class's recipe reads
/// is in no variable.
#[derive(Clone, Copy, Debug)]
pub struct GraphAsk<'g> {
    pub question: Question<'g>,
    pub segment: Segment,
    pub names: &'g [NameId],
    pub variables: &'g [(u16, NameVariable)],
}

/// One question of the graph: a stored site question, or the question deciding an answered name.
#[derive(Clone, Copy, Debug)]
pub enum GraphQuestion<'g> {
    /// A stored site question, beside each of its asks' `NameQuestion`, `None` for an ask whose
    /// answer holds at every binding.
    Site {
        question: &'g SiteQuestion<'g>,
        asks: &'g [Option<AskId>],
    },
    /// A decided derived name's question, its answer's index the arm whose type the name takes:
    /// its ask, which reads a name a binding the question's instance sees writes in.
    Decides { question: Question<'g>, ask: AskId },
}

impl<'g> GraphQuestion<'g> {
    /// The stored site question, where it is one.
    pub fn stored(&self) -> Option<&'g SiteQuestion<'g>> {
        match *self {
            GraphQuestion::Site { question, .. } => Some(question),
            GraphQuestion::Decides { .. } => None,
        }
    }
}

/// What the graph of one base keeps: its names, terms, asks and questions, by the ids its text
/// hands the crate.
#[derive(Clone, Copy)]
pub struct GraphFacts<'g> {
    pub names: &'g [GraphName],
    pub terms: &'g [GraphTerm<'g>],
    pub asks: &'g [GraphAsk<'g>],
    pub questions: &'g [GraphQuestion<'g>],
    /// Each stored site question's graph question, by the question's key, in key order.
    pub sites: &'g [(SiteKey, QuestionId)],
    /// Each call, by its edge's id: its callee and where it is written.
    pub calls: &'g [(BodyId, Option<SourceRef>)],
    /// One path of each path class the load resolved, beside its resolution — what the class reads
    /// — in class order.
    pub classes: &'g [(PathClass, PathEntry<'g>, Resolution<'g>)],
    /// Each path of each class rooted at a binder, sorted by class.
    class_paths: &'g [(PathClass, PathEntry<'g>)],
    /// How many stored questions the fold left out, each reading a name no binding writes in.
    pub left: usize,
    /// Each owning body's id, by segment: `None` for an inline body, which runs in its encloser.
    pub bodies: &'g [Option<BodyId>],
    /// Each part held in place, by its segment and site, beside the statement of its own it binds
    /// at, before its unit's ([`held`]).
    pub held: &'g [((Segment, Site), GraphSite)],
    /// The owning body and the unit's run index of each statement laid before that unit's own, a
    /// part's or an inline body's, sorted: what places a unit's statement after them.
    pub before: &'g [(BodyId, u32)],
    /// The answered name each derived name and path class read in a body is, sorted.
    pub answered: &'g [((Segment, NameVariable), NameId)],
    /// The name each path class read in a body has under the binder holding its root, sorted.
    rooted: &'g [((Segment, PathClass), NameId)],
    /// How many names the questions, terms and calls read, laid first.
    asked: usize,
    /// The derived name each module binder's carried name is, where its declared ends are written
    /// over names, sorted.
    bounded: &'g [(NameId, DerivedId)],
    /// `bounded`, the other way round.
    bounded_names: &'g [(DerivedId, NameId)],
    /// Each part of a record or a newtype the graph's sites read, by its place ([`PartAt`]).
    pub parts: &'g [BinderPart<'g>],
    /// Each part's place, by the name of the binder it is read off, sorted.
    parts_of: &'g [(Unknown, PartAt)],
    /// Each unit of an inline body, by segment and unit, beside the statement of its own it sits
    /// at, sorted.
    pub inline: &'g [((Segment, UnitIndex), GraphSite)],
}

impl<'g> GraphFacts<'g> {
    /// Hand `each` every type these facts name: each name's bounds, each term's type, each ask's
    /// and question's, and each path class's entry and resolution.
    pub fn each_type(&self, each: &mut dyn FnMut(DeclaredType<Parametric>)) {
        use crate::scope::Named;
        for name in self.names {
            each(name.lower.into());
            each(name.upper.into());
        }
        for term in self.terms {
            match *term {
                GraphTerm::Type { ty, .. } => each(ty),
                GraphTerm::Path { ty, .. } => each(ty.into()),
                GraphTerm::Carried { typed, .. } => {
                    each(typed.lower.into());
                    each(typed.upper.into());
                }
                GraphTerm::Tree { tree, declared, .. } => {
                    crate::scope::tree_types(tree, each);
                    if let Some(declared) = declared {
                        each(declared.into());
                    }
                }
                GraphTerm::Name(_) => {}
            }
        }
        for ask in self.asks {
            ask.question.each_type(each);
        }
        for question in self.questions {
            match question {
                GraphQuestion::Site { question, .. } => question.each_type(each),
                GraphQuestion::Decides { question, .. } => question.each_type(each),
            }
        }
        for (_, entry, resolution) in self.classes {
            entry.each_named(each);
            resolution.each_named(each);
        }
    }

    pub fn name(&self, name: NameId) -> &'g GraphName {
        &self.names[name.index()]
    }

    /// The parts read off the binder `of`, each beside its name.
    pub fn parts(&self, of: Unknown) -> impl Iterator<Item = (Unknown, BinderPart<'g>)> + use<'g> {
        let (parts, from) = (
            self.parts,
            self.parts_of.partition_point(|(held, _)| *held < of),
        );
        let named = self.parts_of[from..]
            .iter()
            .take_while(move |(held, _)| *held == of);
        named.map(move |(_, at)| (part_name(of, *at), parts[at.0 as usize]))
    }

    /// The part `unknown` names, `None` for any other name.
    pub fn part(&self, unknown: Unknown) -> Option<BinderPart<'g>> {
        match unknown.at {
            Address::Part(at) => Some(self.parts[at.0 as usize]),
            _ => None,
        }
    }

    /// The binder `unknown` is read off, where it names a part; any other name, itself.
    pub fn root(&self, unknown: Unknown) -> Unknown {
        self.part(unknown).map_or(unknown, |part| part.of.unknown())
    }

    /// The answered name the variable `read`, met in a type `segment` reads, is: `None` for a type
    /// name, and for one constant or read through what it is written over.
    pub fn answered(&self, segment: Segment, read: NameVariable) -> Option<NameId> {
        let key = (segment, read);
        let at = (self.answered)
            .binary_search_by_key(&key, |(held, _)| *held)
            .ok()?;
        Some(self.answered[at].1)
    }

    /// The name the path class `class`, read in `segment` or the nearest body around it that reads
    /// it, has under the binder holding its root: `None` where no open tree is held there.
    pub fn rooted(
        &self,
        shapes: &Shapes<'_>,
        mut segment: Segment,
        class: PathClass,
    ) -> Option<NameId> {
        loop {
            let key = (segment, class);
            if let Ok(at) = self.rooted.binary_search_by_key(&key, |(held, _)| *held) {
                return Some(self.rooted[at].1);
            }
            segment = shapes.parent(segment)?.0;
        }
    }

    /// Whether a question, a term or a call reads `name`. An instance is made, and filed, under
    /// these alone: any other name only a frame reads, closing a type of a record.
    pub fn asked(&self, name: NameId) -> bool {
        name.index() < self.asked
    }

    /// The derived name the carried name `name` is, where its declared ends are written over names.
    pub fn bounded(&self, name: NameId) -> Option<DerivedId> {
        let at = (self.bounded).binary_search_by_key(&name, |(held, _)| *held);
        at.ok().map(|at| self.bounded[at].1)
    }

    /// The carried name whose derived name `id` is ([`bounded`](Self::bounded)).
    pub fn bounded_name(&self, id: DerivedId) -> Option<NameId> {
        let at = (self.bounded_names).binary_search_by_key(&id, |(held, _)| *held);
        at.ok().map(|at| self.bounded_names[at].1)
    }

    /// [`answered`](Self::answered) where `segment` or the nearest body around it reads the
    /// variable: a callable is born at a type its encloser's use gives it.
    pub fn answered_around(
        &self,
        shapes: &Shapes<'_>,
        mut segment: Segment,
        read: NameVariable,
    ) -> Option<NameId> {
        loop {
            if let Some(name) = self.answered(segment, read) {
                return Some(name);
            }
            segment = shapes.parent(segment)?.0;
        }
    }

    pub fn term(&self, term: TermId) -> &'g GraphTerm<'g> {
        &self.terms[term.0 as usize]
    }

    pub fn ask(&self, ask: AskId) -> &'g GraphAsk<'g> {
        &self.asks[ask.0 as usize]
    }

    pub fn question(&self, question: QuestionId) -> &'g GraphQuestion<'g> {
        &self.questions[question.index()]
    }

    /// Where a load walking the text meets the call `edge`, as a key sorting a caller's calls into
    /// that order as [`refusal_order`](Self::refusal_order) sorts refusals: by the end of the span
    /// it is written at, the narrower first, then by the edge's id. A call written nowhere sorts
    /// after every call written.
    pub fn call_order(&self, edge: EdgeId) -> (u32, std::cmp::Reverse<u32>, EdgeId) {
        let written = self.calls.get(edge.index()).and_then(|(_, at)| *at);
        let (start, end) = written.map_or((0, u32::MAX), |at| (at.span.start, at.span.end));
        (end, std::cmp::Reverse(start), edge)
    }

    /// Where a load walking the text meets the refusal at `arm` of the stored question `question`,
    /// as a key sorting the refusals one instance answers into that order. The walk refuses what
    /// lies inside an expression before the expression, so the key is the span of the refusal's
    /// `at` widened to the node its question sits at, where the walk raises it: by its end, the
    /// narrower first, then by the question's id, which orders a site's rules as they are asked.
    pub fn refusal_order(
        &self,
        shapes: &Shapes<'_>,
        question: QuestionId,
        arm: u16,
    ) -> (u32, std::cmp::Reverse<u32>, QuestionId) {
        let stored = (self.question(question).stored()).expect("a refused question is stored");
        let Payload::Refusal(template) = stored.arms[usize::from(arm)] else {
            unreachable!("a refused answer names its refusal's template");
        };
        let at = template.at().span;
        let shape = shapes.shape_at(stored.segment);
        let (start, end) = (shape.body().iter())
            .find_map(|node| crate::scope::source_of(shape, node, stored.site))
            .map_or((at.start, at.end), |site| {
                (at.start.min(site.span.start), at.end.max(site.span.end))
            });
        (end, std::cmp::Reverse(start), question)
    }

    /// The graph question the stored site question of `rule` at `site` of `segment` is laid as:
    /// `None` where the text decides it, or the fold left it out.
    pub fn question_at(
        &self,
        segment: Segment,
        site: crate::scope::Site,
        rule: SiteRule,
    ) -> Option<QuestionId> {
        let key = (segment, site, rule);
        let at = (self.sites)
            .binary_search_by_key(&key, |(held, _)| *held)
            .ok()?;
        Some(self.sites[at].1)
    }

    /// One path of `class` beside its resolution, where the load resolved one.
    pub fn class(&self, class: PathClass) -> Option<(PathEntry<'g>, Resolution<'g>)> {
        let at = (self.classes)
            .binary_search_by_key(&class, |(held, _, _)| *held)
            .ok()?;
        let (_, entry, resolution) = self.classes[at];
        Some((entry, resolution))
    }

    /// Each path of `class` rooted at a binder, beside what it is read off: all one type in a run.
    pub fn class_paths(
        &self,
        class: PathClass,
    ) -> impl Iterator<Item = (BinderPart<'g>, PathEntry<'g>)> + use<'g> {
        paths_of(self.class_paths, class)
    }

    /// Where the call `edge` is written.
    pub fn call(&self, edge: EdgeId) -> Option<SourceRef> {
        self.calls[edge.index()].1
    }

    /// The site of the graph the unit `unit` of `segment`, one of `shapes`'s, sits at.
    pub fn site(&self, shapes: &Shapes<'_>, segment: Segment, unit: UnitIndex) -> GraphSite {
        site_of(shapes, self.bodies, self.before, self.inline, segment, unit)
    }

    /// The statement the part at `site` of `segment` binds at, where it is held in place.
    pub fn held_site(&self, segment: Segment, site: Site) -> Option<GraphSite> {
        let at = (self.held)
            .binary_search_by_key(&(segment, site), |(held, _)| *held)
            .ok()?;
        Some(self.held[at].1)
    }

    /// The first call in text order into `body`.
    pub fn first_call(&self, body: BodyId) -> Option<SourceRef> {
        (self.calls.iter())
            .filter(|(callee, _)| *callee == body)
            .filter_map(|(_, call)| *call)
            .min_by_key(|call| (call.file.0, call.span.start))
    }
}

/// What koan's binding graphs keep: borrowing nothing, so a graph is one type whatever facts it
/// is laid over, and a composition's graph is borrowed as its facts are.
#[derive(Clone, Copy, Debug)]
pub struct GraphKept;

impl Kept for GraphKept {
    type Term = TermId;
    type NameQuestion = AskId;
    /// An ask's answer, `None` where it is undecided: the last of its question's answers.
    type NameAnswer = Option<Answer>;
    type SiteAnswer = SiteAnswer;
}

impl Facts for GraphFacts<'_> {
    type Kept = GraphKept;

    fn mentions(&self, term: TermId, visit: &mut impl FnMut(NameId, Nesting)) {
        (self.term(term).mentions()).for_each(|(name, nesting)| visit(name, nesting));
    }

    fn arm(&self, answer: SiteAnswer) -> Option<u32> {
        answer.arm().map(u32::from)
    }

    /// A selection left to the run takes no candidate it did not keep, nor a `MATCH` an arm it did
    /// not, each found at its arm through the question's layout. Every other arm, a refusal's
    /// included, and every other answer say nothing of which arm.
    fn may_take(&self, question: QuestionId, answer: SiteAnswer, arm: u32) -> bool {
        let (Some(stored), Ok(arm)) = (self.question(question).stored(), u16::try_from(arm)) else {
            return true;
        };
        match (answer, stored.layout) {
            (SiteAnswer::Kept { kept, .. }, SiteLayout::Selection(layout)) => {
                layout.candidate_of(arm).is_none_or(|at| kept.contains(at))
            }
            (SiteAnswer::ArmsKept { kept, .. }, SiteLayout::ArmsRun(layout)) => {
                layout.match_arm_of(arm).is_none_or(|at| kept.contains(at))
            }
            _ => true,
        }
    }

    /// The closed `Never` below and `Any` above: no type lies outside them.
    fn widest(&self, bounds: Bounds<TermId>) -> bool {
        let closed = |term: TermId, end: KType| matches!(*self.term(term), GraphTerm::Type { ty, .. } if ty == end.into());
        closed(bounds.lower, KType::NEVER) && closed(bounds.upper, KType::ANY)
    }

    /// An ask settles where it is answered: `None` stands for undecided.
    fn settles(&self, _: AskId, answer: Option<Answer>) -> bool {
        answer.is_some()
    }

    fn answer_count(&self, ask: AskId) -> u32 {
        self.ask(ask).question.answer_count() + 1
    }

    fn answer_index(&self, ask: AskId, answer: Option<Answer>) -> u32 {
        let question = &self.ask(ask).question;
        answer.map_or(question.answer_count(), |answer| answer.index_in(question))
    }

    fn nth_answer(&self, ask: AskId, index: u32) -> Option<Answer> {
        let question = &self.ask(ask).question;
        (index < question.answer_count()).then(|| question.nth_answer(index))
    }
}

/// The answer function: a site question's own decision, each ask a binding may change asked
/// through the doors, every other answered as the load's door answered it.
pub struct GraphAnswers<'f, 'g> {
    pub facts: &'f GraphFacts<'g>,
}

impl<'g> Answers<GraphFacts<'g>> for GraphAnswers<'_, 'g> {
    fn answer(
        &mut self,
        question: QuestionId,
        doors: &mut Doors<'_, GraphFacts<'g>>,
    ) -> SiteAnswer {
        match *self.facts.question(question) {
            GraphQuestion::Site { question, asks } => {
                let mut through = Through {
                    question,
                    asks,
                    facts: self.facts,
                    doors,
                };
                decide(question, &mut through)
            }
            // A decided name's question has no answer at the load, else its type would be the arm.
            GraphQuestion::Decides { question, ask } => {
                match doors.ask(self.facts.ask(ask).names, ask) {
                    Some(answer) => SiteAnswer::Arm(answer.index_in(&question) as u16),
                    None => SiteAnswer::Undecided,
                }
            }
        }
    }
}

/// The answer function, counting its runs under test.
struct Counted<'f, 'g, 'x> {
    answers: GraphAnswers<'f, 'g>,
    #[cfg(test)]
    runs: &'x std::cell::Cell<u64>,
    #[cfg(not(test))]
    runs: std::marker::PhantomData<&'x ()>,
}

impl<'g> Answers<GraphFacts<'g>> for Counted<'_, 'g, '_> {
    fn answer(
        &mut self,
        question: QuestionId,
        doors: &mut Doors<'_, GraphFacts<'g>>,
    ) -> SiteAnswer {
        #[cfg(test)]
        self.runs.set(self.runs.get() + 1);
        Answers::answer(&mut self.answers, question, doors)
    }
}

/// A question's asks answered through the doors where a binding may change them.
struct Through<'x, 'd, 'g> {
    question: &'g SiteQuestion<'g>,
    asks: &'g [Option<AskId>],
    facts: &'x GraphFacts<'g>,
    doors: &'x mut Doors<'d, GraphFacts<'g>>,
}

impl Asks for Through<'_, '_, '_> {
    fn ask(&mut self, index: u16) -> Option<Answer> {
        let at = usize::from(index);
        match self.asks[at] {
            None => self.question.asks[at].posed.rigid,
            Some(ask) => self.doors.ask(self.facts.ask(ask).names, ask),
        }
    }
}

/// A question's asks answered as the load's doors answered them, noting whether the decision
/// asked one with no answer at every binding.
struct Rigid<'q> {
    question: &'q SiteQuestion<'q>,
    open: bool,
}

impl Asks for Rigid<'_> {
    fn ask(&mut self, index: u16) -> Option<Answer> {
        let rigid = self.question.asks[usize::from(index)].posed.rigid;
        self.open |= rigid.is_none();
        rigid
    }
}

/// One base's [binding graph](../../design/binding-graph.md) — the program's or a composition's —
/// the facts it keeps, the instances its load made of it, and where each node's handle sits in a
/// frame of its body. The graph and the instances are laid in one bump of their owner's, released
/// whole with the base.
#[derive(Clone, Copy)]
pub struct BindingGraph<'g> {
    pub graph: &'g bindgraph::Graph<'g, GraphKept>,
    pub facts: &'g GraphFacts<'g>,
    pub frozen: &'g bindgraph::Frozen<'g, GraphKept>,
    pub layout: Layout<'g>,
    /// What making the load's instances asked and ran.
    #[cfg(feature = "perf")]
    pub counts: bindgraph::Counts,
}

/// Where each node's handle sits in its body's **handle slab**, the words a frame of the body
/// holds: each node of a body at the next offset, in site order, a word marking whether the frame
/// made its instance, then its handle's width.
#[derive(Clone, Copy, Debug)]
pub struct Layout<'g> {
    /// Each node's offset in its body's slab, by node.
    pub offsets: &'g [u32],
    /// Each body's slab width, by body.
    pub widths: &'g [u32],
}

impl<'g> Layout<'g> {
    /// The layout of `graph`'s nodes, laid through `lay`, counted in `scratch`.
    pub fn of(
        graph: &bindgraph::Graph<'_, GraphKept>,
        lay: impl Lays<'g>,
        scratch: BumpAllocator<'_>,
    ) -> Layout<'g> {
        let mut widths: BumpVec<'_, u32> = BumpVec::new_in(scratch);
        let offsets = lay.fill(graph.nodes().len(), |index| {
            let node = &graph.nodes()[index];
            let body = node.site().body().index();
            if widths.len() <= body {
                widths.resize(body + 1, 0);
            }
            let offset = widths[body];
            widths[body] += 1 + node.handle_width() as u32;
            offset
        });
        let widths = collect(lay, widths.iter().copied());
        Layout { offsets, widths }
    }

    /// Where the word marking whether a frame made `node`'s instance sits in its body's slab.
    pub fn made(&self, node: NodeId) -> usize {
        self.offsets[node.index()] as usize
    }

    /// The words of `node`'s handle among its body's slab, after its mark.
    pub fn range(
        &self,
        graph: &bindgraph::Graph<'_, GraphKept>,
        node: NodeId,
    ) -> std::ops::Range<usize> {
        let start = self.made(node) + 1;
        start..start + graph.node(node).handle_width()
    }

    /// The width of `body`'s slab.
    pub fn width(&self, body: BodyId) -> usize {
        self.widths
            .get(body.index())
            .map_or(0, |width| *width as usize)
    }
}

/// A type a frame's binding closed, by the body it was read in, the type, and each name the
/// binding binds beside its type, or its module's carried type and content digest.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClosedKey<'k> {
    pub segment: Segment,
    pub ty: DeclaredType<Parametric>,
    pub binding: &'k [(Unknown, KType, Option<ContentDigest>)],
}

impl ClosedKey<'_> {
    /// The word a table of kept closed types homes this key at.
    fn word(&self) -> u64 {
        use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
        BuildHasherDefault::<DefaultHasher>::default().hash_one(self)
    }
}

/// How many views a node of a binding graph keeps that do not last as long as its base's load:
/// views over types the run made, or modules it built.
pub const INSTANCE_SLOTS: usize = 8;

/// The instances run cells make of one base's binding graph — the program's, which the agent
/// keeps, or a composition's, which its depot slot keeps — beside the graph: the crate's `Bound`
/// over the frozen part its load made, its views kept in a bump lent it, and its answers resting
/// there within a budget. A step reaches it through its door and borrows it for one call at a
/// time, since a reader reaches answers through a shared door.
pub struct Instances<'g> {
    pub binding: BindingGraph<'g>,
    /// The load the graph was folded from, and how a name minted over it is spelled.
    pub load: &'g LoadFacts<'g>,
    pub spellings: crate::scope::Spellings<'g>,
    rebind: Rebind<'g>,
    unread: Unread<'g>,
    make: Make<'g>,
    bound: std::cell::RefCell<bindgraph::Bound<'g, 'g, 'g, GraphFacts<'g>>>,
    resting: &'g bindgraph::Resting<'g, GraphKept>,
    /// What a frame's binding closed each type to, by [`ClosedKey`]: kept where the type, what the
    /// binding binds and what it closed to each last as long as the load, as a view is.
    closed: crate::memory::DigestTable<'g, (ClosedKey<'g>, crate::scope::Closed)>,
    lend: &'g crate::memory::Bump,
    /// How many times the answer function ran, for a test to read.
    #[cfg(test)]
    runs: std::cell::Cell<u64>,
}

impl crate::scope::SiteAnswers for Instances<'_> {
    fn answered(
        &self,
        segment: Segment,
        site: crate::scope::Site,
        rule: SiteRule,
        handles: crate::scope::Handles<'_>,
    ) -> Option<SiteAnswer> {
        if handles.slab.is_empty() && handles.enclosers.is_empty() {
            return None;
        }
        let laid = self.binding;
        let question = laid.facts.question_at(segment, site, rule)?;
        let owner = laid.graph.question(question).owner();
        let body = laid.graph.node(owner).site().body();
        let owned = |segment: Segment| {
            laid.facts
                .bodies
                .get(segment.index() as usize)
                .copied()
                .flatten()
                == Some(body)
        };
        // A question the frame's own node owns is answered through its slab; one an encloser's
        // node owns, through the words that encloser held when the callable was born.
        if owned(self.load.shapes().owner(segment)) {
            let slab = handles.slab;
            return self.held_answer(owner, |at| slab.get(at).map(std::cell::Cell::get), question);
        }
        let held = (handles.enclosers.iter()).find(|held| owned(held.body))?;
        self.held_answer(owner, |at| held.words.get(at).copied(), question)
    }
}

/// The door a frame's binding is written into a base record's type through, the language's
/// monomorphized in: [`Rebinds`](crate::scope::Rebinds) over these instances.
pub type Rebind<'g> = fn(
    &Instances<'g>,
    &Chain<'_, '_, '_, '_>,
    BumpAllocator<'_>,
    Segment,
    crate::scope::Binding<'_>,
    DeclaredType<Parametric>,
) -> crate::scope::Closed;

/// The door the module a path class with no type under a frame's binding is read off comes through,
/// the language's monomorphized in: [`Rebinds::unread`](crate::scope::Rebinds::unread).
pub type Unread<'g> = fn(
    &Instances<'g>,
    &Chain<'_, '_, '_, '_>,
    BumpAllocator<'_>,
    Segment,
    crate::scope::Binding<'_>,
    PathClass,
) -> Option<KType>;

/// The door a bind site's instance is made through, the language's monomorphized in: `node`'s
/// instance under what `bound` binds its names to, its handle written into `into`, and the first
/// question it owns that it answers with a refusal, by its arm.
pub type Make<'g> = fn(
    &Instances<'g>,
    NodeId,
    &[(bindgraph::NameId, crate::scope::Bound<'_>)],
    &Chain<'_, '_, '_, '_>,
    BumpAllocator<'_>,
    &mut [u64],
) -> Option<(QuestionId, u16)>;

/// One base's instances as a step borrows them, whichever base they are of: a frame's bind sites
/// make instances through it, and its readers reach their answers and the frame's binding written
/// into a base record's type through it.
pub trait BaseInstances: crate::scope::SiteAnswers + crate::scope::Rebinds {
    /// The base's binding graph.
    fn graph(&self) -> BindingGraph<'_>;

    /// `node`'s instance under what `bound` binds its names to, found filed or made, its handle
    /// written into `into`: and, of the questions it owns that it answers with a refusal, the one
    /// a load walking the text meets first ([`GraphFacts::refusal_order`]), by its arm.
    fn make(
        &self,
        node: NodeId,
        bound: &[(bindgraph::NameId, crate::scope::Bound<'_>)],
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        into: &mut [u64],
    ) -> Option<(QuestionId, u16)>;

    /// How many times the answer function ran for an instance.
    #[cfg(test)]
    fn runs(&self) -> u64;

    /// What the run's instances asked and ran.
    #[cfg(feature = "perf")]
    fn counts(&self) -> bindgraph::Counts;
}

impl BaseInstances for Instances<'_> {
    fn graph(&self) -> BindingGraph<'_> {
        self.binding
    }

    #[cfg(test)]
    fn runs(&self) -> u64 {
        self.runs.get()
    }

    #[cfg(feature = "perf")]
    fn counts(&self) -> bindgraph::Counts {
        self.bound.borrow().counts()
    }

    fn make(
        &self,
        node: NodeId,
        bound: &[(bindgraph::NameId, crate::scope::Bound<'_>)],
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        into: &mut [u64],
    ) -> Option<(QuestionId, u16)> {
        (self.make)(self, node, bound, types, scratch, into)
    }
}

impl crate::scope::Rebinds for Instances<'_> {
    fn rebound(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        segment: Segment,
        binding: crate::scope::Binding<'_>,
        ty: DeclaredType<Parametric>,
    ) -> crate::scope::Closed {
        (self.rebind)(self, types, scratch, segment, binding, ty)
    }

    fn unread(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        segment: Segment,
        binding: crate::scope::Binding<'_>,
        class: PathClass,
    ) -> Option<KType> {
        (self.unread)(self, types, scratch, segment, binding, class)
    }

    #[cfg(test)]
    fn foreign(&self, types: &Chain<'_, '_, '_, '_>, ty: DeclaredType<Parametric>) -> bool {
        let scratch = crate::memory::Bump::new();
        (crate::scope::free_variables(types, &scratch, ty).iter()).any(|variable| {
            matches!(variable, lattice::types::Variable::Derived { term, .. }
                if self.load.derived_name(*term).is_none())
        })
    }
}

impl<'g> Instances<'g> {
    /// The instances of `binding`, folded from `load`, kept in `lend`, answers resting there
    /// within `budget` bytes, each node keeping [`INSTANCE_SLOTS`] views that do not last. A
    /// frame's binding is written into a type through `rebind`, a fault's module read through
    /// `unread`, and an instance made through `make`.
    pub fn new(
        binding: BindingGraph<'g>,
        (load, spellings): (&'g LoadFacts<'g>, crate::scope::Spellings<'g>),
        (rebind, unread, make): (Rebind<'g>, Unread<'g>, Make<'g>),
        lend: &'g crate::memory::Bump,
        budget: usize,
    ) -> Self {
        let bound = bindgraph::Bound::new(
            binding.graph,
            binding.facts,
            binding.frozen,
            lend,
            Some(INSTANCE_SLOTS),
        );
        Instances {
            binding,
            load,
            spellings,
            rebind,
            unread,
            make,
            bound: std::cell::RefCell::new(bound),
            resting: bindgraph::Resting::new(lend, Some(budget)),
            closed: crate::memory::DigestTable::new(lend),
            lend,
            #[cfg(test)]
            runs: std::cell::Cell::new(0),
        }
    }

    /// The handle of `node`'s instance under `binding`, asked through `domain`, written into
    /// `into`: found filed, or made. Of the questions `node` owns that the instance answers with a
    /// refusal, the one a load walking the text meets first ([`GraphFacts::refusal_order`]), by
    /// its arm: the refusal its bind site faults with.
    pub fn instance<D: bindgraph::Domain<Facts = GraphFacts<'g>>>(
        &self,
        node: NodeId,
        binding: &bindgraph::Binding<D>,
        (domain, scratch): (&D, BumpAllocator<'_>),
        into: &mut [u64],
    ) -> Option<(QuestionId, u16)> {
        let mut answers = self.counted();
        let bound = &mut *self.bound.borrow_mut();
        let mut binding = binding.clone();
        let over = (domain, scratch);
        self.give_answered(bound, node, &mut binding, over, &mut answers);
        let handle = bound.instance(self.resting, node, &binding, domain, &mut answers, into);
        let owns = self.binding.graph.node(node).owns();
        let (facts, shapes) = (self.binding.facts, self.load.shapes());
        (owns.iter())
            .filter_map(|&question| {
                match bindgraph::Bound::answer(bound, self.resting, handle, question, &mut answers)
                {
                    Some(SiteAnswer::Refused(arm)) => Some((question, arm)),
                    _ => None,
                }
            })
            .min_by_key(|(question, arm)| facts.refusal_order(shapes, *question, *arm))
    }

    /// What the answered name `name` is under `binding`, a frame's site names, as the node binding
    /// it derives it: `None` where the binding leaves it open.
    pub fn content<D: bindgraph::Domain<Facts = GraphFacts<'g>>>(
        &self,
        name: NameId,
        binding: &bindgraph::Binding<D>,
        (domain, scratch): (&D, BumpAllocator<'_>),
    ) -> Option<D::Content> {
        let graph = self.binding.graph;
        let node = graph.node_at(graph.name_site(name))?;
        let mut answers = self.counted();
        let bound = &mut *self.bound.borrow_mut();
        let mut binding = binding.clone();
        let over = (domain, scratch);
        self.give_answered(bound, node, &mut binding, over, &mut answers);
        match bound.content(self.resting, node, &binding, name, domain, &mut answers) {
            bindgraph::Known::Content(content) => Some(content),
            bindgraph::Known::Between { .. } | bindgraph::Known::Nothing => None,
        }
    }

    fn counted(&self) -> Counted<'g, 'g, '_> {
        Counted {
            answers: GraphAnswers {
                facts: self.binding.facts,
            },
            #[cfg(test)]
            runs: &self.runs,
            #[cfg(not(test))]
            runs: std::marker::PhantomData,
        }
    }

    /// Gives `binding` what is known of each answered name `node` reads that an earlier node binds,
    /// as that node's view of `binding` derives it: a frame binds site names alone, and the crate
    /// reads a name left out at its declared bounds. A node derives all of its names under one
    /// view, so its evaluation is made for the first and found filed for the rest.
    fn give_answered<D: bindgraph::Domain<Facts = GraphFacts<'g>>>(
        &self,
        bound: &mut bindgraph::Bound<'g, 'g, 'g, GraphFacts<'g>>,
        node: NodeId,
        binding: &mut bindgraph::Binding<D>,
        (domain, scratch): (&D, BumpAllocator<'_>),
        answers: &mut impl Answers<GraphFacts<'g>>,
    ) {
        let mut earlier = BumpVec::new_in(scratch);
        self.earlier(node, binding, &mut earlier);
        for (at, names) in earlier {
            let mut derived = binding.clone();
            for name in names {
                let known = bound.content(self.resting, at, binding, name, domain, answers);
                derived.know(name, known);
            }
            *binding = derived;
        }
    }

    /// Lists in `earlier` each earlier node binding an answered name `node` reads and `binding`
    /// leaves out, beside those names, after the nodes it reads itself.
    fn earlier<'x, D: bindgraph::Domain<Facts = GraphFacts<'g>>>(
        &self,
        node: NodeId,
        binding: &bindgraph::Binding<D>,
        earlier: &mut BumpVec<'x, (NodeId, BumpVec<'x, NameId>)>,
    ) {
        let graph = self.binding.graph;
        for &name in graph.relevant(node) {
            if !graph.is_answered(name) || binding.get(name).is_some() {
                continue;
            }
            let at = graph.node_at(graph.name_site(name));
            let Some(at) = at.filter(|at| *at != node) else {
                continue;
            };
            match earlier.iter_mut().find(|(held, _)| *held == at) {
                Some((_, names)) if names.contains(&name) => {}
                Some((_, names)) => names.push(name),
                None => {
                    self.earlier(at, binding, earlier);
                    let mut names = BumpVec::new_in(*earlier.allocator());
                    names.push(name);
                    earlier.push((at, names));
                }
            }
        }
    }

    /// What a frame's binding closed a type to, under `key`, where a frame kept it.
    pub fn kept_closed(&self, key: ClosedKey<'_>) -> Option<crate::scope::Closed> {
        let found = self.closed.find(key.word(), |(held, _)| *held == key);
        found.map(|(_, closed)| *closed)
    }

    /// Keeps what a frame's binding closed a type to, under `key`; every part of both lasts. The
    /// entries rest in the lent bump outside the instances' budget: a caller keeps one only where
    /// the type, the binding and the closed type are all the load's, so there are finitely many,
    /// as there are views.
    pub fn keep_closed(&self, key: ClosedKey<'_>, closed: crate::scope::Closed) {
        let binding =
            crate::memory::LaysRuns::lay(self.lend, key.binding.len(), |at| key.binding[at]);
        let kept = ClosedKey { binding, ..key };
        let entry = &crate::memory::LaysRuns::lay(self.lend, 1, |_| (kept, closed))[0];
        self.closed.insert_at(self.lend, key.word(), entry);
    }

    /// The answer to `question` of the instance of `node` whose handle is `words`: `None` where
    /// the question reads a name with no content, code no run under that instance reaches.
    pub fn answer_of(
        &self,
        node: NodeId,
        words: &[u64],
        question: QuestionId,
    ) -> Option<SiteAnswer> {
        let mut answers = GraphAnswers {
            facts: self.binding.facts,
        };
        let handle = bindgraph::Handle::new(node, words);
        let bound = &mut *self.bound.borrow_mut();
        bindgraph::Bound::answer(bound, self.resting, handle, question, &mut answers)
    }

    /// The answer `node`'s instance, held in the slab whose word at each offset is `word`, gives
    /// `question`: `None` where the frame holding the slab made no instance of it, or where the
    /// instance gives the question no answer, since a name it reads has no content.
    fn held_answer(
        &self,
        node: NodeId,
        word: impl Fn(usize) -> Option<u64>,
        question: QuestionId,
    ) -> Option<SiteAnswer> {
        let laid = self.binding;
        if word(laid.layout.made(node))? == 0 {
            return None;
        }
        let words: smallvec::SmallVec<[u64; 8]> = (laid.layout.range(laid.graph, node))
            .map(&word)
            .collect::<Option<_>>()?;
        // An instance's question with no answer reads a name no content fits, code no run under
        // that instance reaches: as where no instance was made, the load's record stands.
        self.answer_of(node, &words, question)
    }

    /// How many edges the instances have walked.
    pub fn walked(&self) -> u64 {
        self.bound.borrow().walked()
    }
}

/// The text of one base's graph beside the facts it keeps.
pub struct Folded<'g> {
    pub text: Text<GraphKept>,
    pub facts: GraphFacts<'g>,
    /// A call on a recursion that gives a name a type built over itself, where one is left to
    /// refuse, and a name of that recursion it passes.
    pub grows: Option<(NameId, SourceRef)>,
}

/// The text of the binding graph of the base `load` holds, its tables laid through `lay`.
pub fn folded<'g>(
    load: &LoadFacts<'g>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    lay: impl Lays<'g>,
) -> Folded<'g> {
    let shapes = load.shapes();
    let mut fold = Fold {
        shapes,
        load,
        types,
        scratch,
        lay,
        text: Text::new(),
        bodies: BumpVec::new_in(scratch),
        held: BumpVec::new_in(scratch),
        before: BumpVec::new_in(scratch),
        inline: BumpVec::new_in(scratch),
        enclosers: BumpVec::new_in(scratch),
        names: BumpVec::new_in(scratch),
        named: bump_table(scratch),
        answered: bump_table(scratch),
        followed: bump_table(scratch),
        bounding: false,
        declaring: false,
        given: bump_table(scratch),
        bounded: bump_table(scratch),
        ends: BumpVec::new_in(scratch),
        asked: 0,
        parts: BumpVec::new_in(scratch),
        placed: bump_table(scratch),
        paths: bump_table(scratch),
        classes: bump_table(scratch),
        class_paths: BumpVec::new_in(scratch),
        holders: BumpVec::new_in(scratch),
        recipes: bump_table(scratch),
        under: bump_table(scratch),
        rooted: BumpVec::new_in(scratch),
        roots: BumpVec::new_in(scratch),
        terms: BumpVec::new_in(scratch),
        asks: BumpVec::new_in(scratch),
        questions: BumpVec::new_in(scratch),
        sites: BumpVec::new_in(scratch),
        calls: BumpVec::new_in(scratch),
        typing: BumpVec::new_in(scratch),
        left: 0,
    };
    fold.lay_bodies();
    for (_, (facts, _)) in load.own_units() {
        for ((root, _), (entry, resolution)) in facts.paths.iter() {
            if let Some(class) = resolution.recipe_of(*root, entry) {
                fold.classes.entry(class).or_insert((*entry, *resolution));
            }
            // An alias, which reads another path's class off a pin, is that type too.
            if let Resolved::Class(class) = resolution.resolved
                && root_part(entry).is_some()
            {
                let own = resolution.recipe_of(*root, entry).is_some();
                let through = match entry.through {
                    Some(through) if !own => match unpinned(types, scratch, through) {
                        Some(bare) => Some(bare),
                        None => continue,
                    },
                    through => through,
                };
                fold.class_paths
                    .push((class, PathEntry { through, ..*entry }));
            }
        }
    }
    for (_, (facts, _)) in load.own_units() {
        for (segment, typed) in facts.typed.entries() {
            for (at, giver) in typed.givers.entries() {
                let identity = giver.tree_held().map(|tree| tree.identity());
                if let Some(open @ crate::scope::Identity::Open(_)) = identity {
                    let (segment, at) = (*segment, *at);
                    fold.holders.push((open, Unknown { segment, at }));
                }
            }
        }
    }
    fold.holders.sort_unstable();
    (fold.class_paths).sort_by_key(|(class, entry)| (*class, entry.name));
    (fold.class_paths).dedup_by_key(|(class, entry)| (*class, entry.name));
    let stored = fold.stored();
    // Every name a question reads first, so a call's mapping finds a callee's name with its bound.
    for (_, question) in stored.iter() {
        for ask in question.asks {
            ask.posed.question.each_type(&mut |ty| {
                let (mut read, mut through) = (BumpVec::new_in(scratch), BumpVec::new_in(scratch));
                let mut walk = Walk::new(scratch);
                fold.reads(
                    question.segment,
                    ty,
                    &mut read,
                    Some(&mut through),
                    &mut walk,
                );
            });
        }
    }
    let mut selections = BumpVec::new_in(scratch);
    for (site, question) in stored.iter() {
        if question.rule() == SiteRule::Selection {
            selections.push((question.segment, question.site));
        }
        fold.question(*site, question);
    }
    let typed = (load.own_units()).flat_map(|(unit, (facts, _))| {
        (facts.typed.entries().iter()).map(move |(segment, typed)| (unit, *segment, typed))
    });
    for (unit, segment, typed) in typed {
        for (site, traced) in typed.traced.entries() {
            if selections.contains(&(segment, *site)) {
                continue;
            }
            let Some(callee) = fold.body(traced.callee) else {
                continue;
            };
            let (mapping, _) =
                fold.slots_mapped((segment, *site), traced.callee, traced.passes, None);
            let at = fold.call_site((segment, *site), unit);
            fold.calls.push(LaidCall {
                callee,
                written: Some(traced.call),
                at: CallAt::Site(at),
                mapping,
            });
        }
    }
    fold.lay_holders();
    fold.lay_framed();
    fold.lay_rooted();
    fold.lay_bounds();
    let grows = fold.lay_calls();
    for shape in shapes.bodies() {
        let segment = shape.segment();
        let Some(body) = fold.body(segment) else {
            continue;
        };
        let offered = (shapes.calls_into(segment).iter()).any(|call| call.offered);
        if shape.kind() == ShapeKind::Code || shapes.escapes(segment) || offered {
            fold.text.open_caller(body);
        }
    }
    let facts =
        GraphFacts {
            names: collect(lay, fold.names.iter().copied()),
            terms: collect(lay, fold.terms.iter().copied()),
            asks: collect(lay, fold.asks.iter().copied()),
            questions: collect(lay, fold.questions.iter().copied()),
            sites: {
                let mut sites = BumpVec::with_capacity_in(fold.sites.len(), scratch);
                sites.extend(fold.sites.iter().copied());
                sites.sort_by_key(|(key, _)| *key);
                collect(lay, sites.iter().copied())
            },
            calls: collect(
                lay,
                (fold.calls.iter()).map(|call| (call.callee, call.written)),
            ),
            classes: {
                let mut classes = BumpVec::with_capacity_in(fold.classes.len(), scratch);
                classes.extend(
                    (fold.classes.iter())
                        .map(|(class, (entry, resolution))| (*class, *entry, *resolution)),
                );
                classes.sort_by_key(|(class, _, _)| *class);
                collect(lay, classes.iter().copied())
            },
            class_paths: collect(lay, fold.class_paths.iter().copied()),
            answered: {
                let derived = (fold.answered.iter()).map(|((segment, term), answered)| {
                    ((*segment, NameVariable::Derived(*term)), *answered)
                });
                let paths = (fold.paths.iter()).map(|((segment, class), answered)| {
                    ((*segment, NameVariable::Path(*class)), *answered)
                });
                let mut answered = BumpVec::new_in(scratch);
                answered.extend(derived.chain(paths).filter_map(
                    |(read, answered)| match answered? {
                        Answered::Name(name) => Some((read, name)),
                        Answered::Constant => None,
                    },
                ));
                answered.sort_unstable_by_key(|(read, _)| *read);
                collect(lay, answered.iter().copied())
            },
            rooted: {
                fold.roots.sort_unstable_by_key(|(read, _)| *read);
                collect(lay, fold.roots.iter().copied())
            },
            asked: fold.asked,
            bounded: {
                let mut bounded = BumpVec::with_capacity_in(fold.bounded.len(), scratch);
                bounded.extend(fold.bounded.iter().map(|(name, id)| (*name, *id)));
                bounded.sort_unstable_by_key(|(name, _)| *name);
                collect(lay, bounded.iter().copied())
            },
            bounded_names: {
                let mut names = BumpVec::with_capacity_in(fold.bounded.len(), scratch);
                names.extend(fold.bounded.iter().map(|(name, id)| (*id, *name)));
                names.sort_unstable();
                collect(lay, names.iter().copied())
            },
            parts: collect(lay, fold.parts.iter().map(|(part, _)| *part)),
            parts_of: {
                let mut placed = BumpVec::with_capacity_in(fold.parts.len(), scratch);
                placed.extend(
                    (fold.parts.iter().enumerate())
                        .map(|(at, (part, _))| (part.of.unknown(), PartAt(at as u32))),
                );
                placed.sort_unstable();
                collect(lay, placed.iter().copied())
            },
            left: fold.left,
            bodies: collect(lay, fold.bodies.iter().copied()),
            held: collect(lay, fold.held.iter().copied()),
            before: collect(lay, fold.before.iter().copied()),
            inline: collect(lay, fold.inline.iter().copied()),
        };
    Folded {
        text: fold.text,
        facts,
        grows,
    }
}

/// What a derived name or a path class is to the graph: an answered name, or constant at every
/// binding the chain reading it sees.
#[derive(Clone, Copy, Debug)]
enum Answered {
    Name(NameId),
    Constant,
}

/// The names a tree a call passes is written over, each once with how the tree holds it, beside the
/// variable each type name among them is there.
struct TreeNames<'x> {
    mentions: BumpVec<'x, (NameId, Nesting)>,
    variables: BumpVec<'x, (NameId, NameVariable)>,
}

impl<'x> TreeNames<'x> {
    fn new(scratch: BumpAllocator<'x>) -> Self {
        TreeNames {
            mentions: BumpVec::new_in(scratch),
            variables: BumpVec::new_in(scratch),
        }
    }

    /// Note `name`, held as `nesting` says, or as deep as it is noted already.
    fn mention(&mut self, name: NameId, nesting: Nesting) {
        match self.mentions.iter_mut().find(|(held, _)| *held == name) {
            Some((_, held)) if depth_rank(nesting) > depth_rank(*held) => *held = nesting,
            Some(_) => {}
            None => self.mentions.push((name, nesting)),
        }
    }
}

/// A call's callee, what it maps the callee's names to, and the names the mapping reads.
type Mapped<'x> = (BodyId, BumpVec<'x, (NameId, TermId)>, BumpVec<'x, NameId>);

/// The fold's state: the text so far, and the tables its ids index.
struct Fold<'f, 'g, 'x, 'tier, 'pair, 'reg, 'door, L> {
    shapes: &'g Shapes<'g>,
    load: &'f LoadFacts<'g>,
    types: &'f Chain<'tier, 'pair, 'reg, 'door>,
    scratch: BumpAllocator<'x>,
    /// Where the facts the graph keeps are laid.
    lay: L,
    text: Text<GraphKept>,
    /// Each owning body's id, by segment.
    bodies: BumpVec<'x, Option<BodyId>>,
    /// Each part held in place, by segment and site, beside its statement; the owning body and
    /// unit run index of each statement laid before a unit's own; and each inline body's unit
    /// beside its statement: all sorted ([`GraphFacts::held`], [`GraphFacts::before`],
    /// [`GraphFacts::inline`]).
    held: BumpVec<'x, ((Segment, Site), GraphSite)>,
    before: BumpVec<'x, (BodyId, u32)>,
    inline: BumpVec<'x, ((Segment, UnitIndex), GraphSite)>,
    /// Each laid body's encloser, by its id.
    enclosers: BumpVec<'x, Option<BodyId>>,
    names: BumpVec<'x, GraphName>,
    /// Each name by its unknown and which name there it is.
    named: BumpBackedMap<'x, (Unknown, NameKind), NameId>,
    /// What each decided derived name is to the graph, by the segment reading it — whose levels
    /// its types are written in — and its id; `None` where its question reads a name no binding
    /// writes in.
    answered: BumpBackedMap<'x, (Segment, DerivedId), Option<Answered>>,
    /// One path of each path class beside its resolution: what the class reads.
    classes: BumpBackedMap<'x, PathClass, (PathEntry<'g>, Resolution<'g>)>,
    /// Each path of each class rooted at a binder, sorted by class: all are one type in a run,
    /// whichever of their roots a frame binds.
    class_paths: BumpVec<'x, (PathClass, PathEntry<'g>)>,
    /// Each binder the load holds an open content tree for, by the tree's identity, sorted.
    holders: BumpVec<'x, (crate::scope::Identity, Unknown)>,
    /// The term giving each path class's name.
    recipes: BumpBackedMap<'x, NameId, TermId>,
    /// Each name a class has in the questions reading a binder it is read off
    /// ([`Fold::under_read`]), by its own name and what they read.
    under: BumpBackedMap<'x, (NameId, &'x [NameId]), NameId>,
    /// What each term or class a read followed reads in full, by its visit and whether the read
    /// gathers `through` ([`Fold::followed`]): what a term or a class reads is the same wherever a
    /// read meets it, so a load follows each once.
    followed: BumpBackedMap<'x, (Visit, bool, bool, bool), FollowedReads<'x>>,
    /// Whether a bound's term is being laid: a bound reads only names bound before the name it
    /// bounds, so each derived name in it is read through its operands, never as a name answered
    /// where the bounded name is bound.
    bounding: bool,
    /// Whether a question asking if a path's member is declared is being posed: it reads the
    /// module the path is read off, so the names its class's recipe reads, never the path's own.
    /// A derived name met there is laid once for every reader, so its own operands are read as
    /// outside such a question.
    declaring: bool,
    /// What each answered name is answered over: the names its term reads, or its question and
    /// each arm's type.
    given: BumpBackedMap<'x, NameId, &'x [NameId]>,
    /// The derived name of each carried name whose declared ends are written over names.
    bounded: BumpBackedMap<'x, NameId, DerivedId>,
    /// Those ends, each beside the body it is read in.
    ends: BumpVec<'x, (Segment, Parametric)>,
    /// How many names were laid before those a frame alone reads ([`GraphFacts::asked`]).
    asked: usize,
    /// Each part laid, beside the one laid before it off its binder; and each binder's last.
    parts: BumpVec<'x, (BinderPart<'g>, Option<PartAt>)>,
    placed: BumpBackedMap<'x, Unknown, PartAt>,
    /// What each path class read in a body is to the graph, `None` while it is being laid.
    paths: BumpBackedMap<'x, (Segment, PathClass), Option<Answered>>,
    /// Each path class laid whose root is held as an open tree, beside its variable, the binder at
    /// the root and the tree it holds; and the name each has under its holders
    /// ([`Fold::lay_rooted`]).
    rooted: BumpVec<'x, RootedClass<'g>>,
    roots: BumpVec<'x, ((Segment, PathClass), NameId)>,
    terms: BumpVec<'x, GraphTerm<'g>>,
    asks: BumpVec<'x, GraphAsk<'g>>,
    questions: BumpVec<'x, GraphQuestion<'g>>,
    sites: BumpVec<'x, (SiteKey, QuestionId)>,
    /// Each call met, laid last ([`calls`]).
    calls: BumpVec<'x, LaidCall<'x>>,
    /// Each term that gives a name its type or bounds it, beside the name.
    typing: BumpVec<'x, (NameId, TermId)>,
    left: usize,
}

/// A path class read in a body, its variable, and the open tree its paths are read off.
type RootedClass<'g> = ((Segment, PathClass), Variable, Tree<'g>);

/// What a term or a class reads in full: the names a read gathers into its `into` and its
/// `through`, in walk order; `None` where it reads a name no binding writes in.
type FollowedReads<'x> = Option<(&'x [(NameId, NameVariable)], &'x [NameId])>;

#[cfg(test)]
thread_local! {
    /// `test`-only: how many terms and classes the lay's reads have followed.
    pub static FOLLOWED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One read's walk: the terms and classes it is inside, outermost first, and the depth from which
/// a cycle cut the visits on it, `usize::MAX` where none is cut.
struct Walk<'x> {
    stack: BumpVec<'x, Visit>,
    cut: usize,
}

impl<'x> Walk<'x> {
    fn new(scratch: BumpAllocator<'x>) -> Self {
        Walk {
            stack: BumpVec::new_in(scratch),
            cut: usize::MAX,
        }
    }
}

impl<'g, 'x, L: Lays<'g>> Fold<'_, 'g, 'x, '_, '_, '_, '_, L> {
    /// Lays each owning body, an encloser before what it encloses, with its statements: one per
    /// unit, then one for its closing.
    fn lay_bodies(&mut self) {
        let shapes = self.shapes;
        self.bodies.extend((0..shapes.bodies().len()).map(|_| None));
        // A body's segment exceeds every body's it encloses, so the root comes first from the end.
        for shape in shapes.bodies().iter().rev() {
            let segment = shape.segment();
            let (body, encloser) = match (shape.kind(), shapes.parent(segment)) {
                (ShapeKind::Block | ShapeKind::Module, _) => continue,
                // Composed code is entered from outside the text, its entry binding its captures
                // and parameters: a body open to callers inside a root that binds nothing.
                (ShapeKind::Code, None) => {
                    let root = self.text.root();
                    (self.text.body(root), Some(root))
                }
                (_, None) => (self.text.root(), None),
                (_, Some((parent, _))) => {
                    let encloser = self.body(shapes.owner(parent));
                    let encloser = encloser.expect("an encloser is laid first");
                    (self.text.body(encloser), Some(encloser))
                }
            };
            let at = body.index();
            if self.enclosers.len() <= at {
                self.enclosers.resize(at + 1, None);
            }
            self.enclosers[at] = encloser;
            self.bodies[segment.index() as usize] = Some(body);
            // A quote's code runs where an `EVAL` runs it: what it asks is asked at its entry.
            if shape.kind() == ShapeKind::Code {
                self.text.staged(body);
            }
            for run in 0..shape.units().len() as u32 {
                self.lay_before(body, run, segment, UnitIndex::of_run(run as usize));
                self.text.statement(body);
            }
            self.text.statement(body);
        }
        self.held.sort_unstable_by_key(|(part, _)| *part);
        self.before.sort_unstable();
        self.inline.sort_unstable_by_key(|(unit, _)| *unit);
    }

    /// Lays, in `body`, each statement the run binds before the unit `unit` of `segment`, which
    /// the owning body's unit `run` runs: each part the unit holds in place, inner first then left
    /// to right, after the inline bodies evaluating it runs; then the inline bodies the unit runs
    /// itself.
    fn lay_before(&mut self, body: BodyId, run: u32, segment: Segment, unit: UnitIndex) {
        let shape = self.shapes.shape_at(segment);
        // Each inline body the unit runs, by its site, beside whether it is laid yet.
        let mut inline = BumpVec::new_in(self.scratch);
        for statement in shape.holds(unit).statements {
            for (site, nested) in shape.nested_in(*statement as usize) {
                if let ShapeKind::Block | ShapeKind::Module = nested.kind() {
                    inline.push((*site, nested.segment(), false));
                }
            }
        }
        let mut parts = BumpVec::new_in(self.scratch);
        parts.extend(self.load.held_by(shape, unit).map(|(_, site)| site));
        // Sites number an outer part before the parts inside it: each part closes once the next
        // lies outside it.
        let mut open = BumpVec::<Site>::new_in(self.scratch);
        for at in 0..=parts.len() {
            while let Some(&top) = open.last() {
                if parts.get(at).is_some_and(|site| shape.within(top, *site)) {
                    break;
                }
                for (site, nested, laid) in inline.iter_mut() {
                    if !*laid && shape.within(top, *site) {
                        *laid = true;
                        self.lay_inline(body, run, *nested);
                    }
                }
                let statement = self.text.statement(body);
                self.held.push(((segment, top), statement));
                self.before.push((body, run));
                open.pop();
            }
            if let Some(site) = parts.get(at) {
                open.push(*site);
            }
        }
        for (_, nested, laid) in inline.iter() {
            if !*laid {
                self.lay_inline(body, run, *nested);
            }
        }
    }

    /// Lays the inline body `segment`, a block or a `MODULE` body the owning body's unit `run`
    /// runs, in `body`, as an owning body is laid: a statement for its entry, then each unit's
    /// after what the run binds before it.
    fn lay_inline(&mut self, body: BodyId, run: u32, segment: Segment) {
        let statement = |fold: &mut Self, unit: UnitIndex| {
            let at = fold.text.statement(body);
            fold.before.push((body, run));
            fold.inline.push(((segment, unit), at));
        };
        statement(self, UnitIndex::ENTRY);
        for unit in 0..self.shapes.shape_at(segment).units().len() {
            let unit = UnitIndex::of_run(unit);
            self.lay_before(body, run, segment, unit);
            statement(self, unit);
        }
    }

    fn body(&self, segment: Segment) -> Option<BodyId> {
        self.bodies[segment.index() as usize]
    }

    /// Whether a question at `asked` may read the name `name`: one bound no later in its body, or
    /// in a body enclosing it, as the crate reads a chain. A name a term gives is read where every
    /// name its term reads is.
    fn visible(&self, name: NameId, asked: GraphSite) -> bool {
        self.every_binding(name, |bound| self.bound_before(bound, asked))
    }

    /// Whether what `name` is known as rests on a name bound at `site`, through each term giving
    /// a name it reads.
    fn rests_on(&self, name: NameId, site: GraphSite) -> bool {
        !self.every_binding(name, |bound| bound != site)
    }

    /// Whether `holds` answers for the site of each name bound at one that `name` is known by:
    /// its own, or through the term giving it, each name read once.
    fn every_binding(&self, name: NameId, holds: impl Fn(GraphSite) -> bool) -> bool {
        let (mut met, mut at) = (BumpVec::new_in(self.scratch), 0);
        met.push(name);
        while let Some(&name) = met.get(at) {
            at += 1;
            match self.names[name.index()].address {
                NameAddress::Site(unknown) => {
                    if !holds(self.bound_at(unknown)) {
                        return false;
                    }
                }
                _ => {
                    for read in self.given.get(&name).copied().unwrap_or_default() {
                        push_name(&mut met, *read);
                    }
                }
            }
        }
        true
    }

    /// Whether a name bound at `bound` is one a question at `asked` may read.
    fn bound_before(&self, bound: GraphSite, asked: GraphSite) -> bool {
        let rank = |site: GraphSite| match site {
            GraphSite::Entry(_) => 0,
            GraphSite::Statement(_, index) => index + 1,
        };
        if bound.body() == asked.body() {
            return rank(bound) <= rank(asked);
        }
        let mut body = self.enclosers[asked.body().index()];
        while let Some(encloser) = body {
            if encloser == bound.body() {
                return true;
            }
            body = self.enclosers[encloser.index()];
        }
        false
    }

    /// Every stored site question of the base, beside the site of the graph it sits at: a unit's
    /// at its statement, a closing's at its body's last.
    fn stored(&self) -> BumpVec<'x, (GraphSite, &'g SiteQuestion<'g>)> {
        let mut stored = BumpVec::new_in(self.scratch);
        for (unit, (facts, _)) in self.load.own_units() {
            let site = self.site(unit.segment, unit.unit);
            stored.extend(
                facts
                    .questions
                    .entries()
                    .iter()
                    .map(|question| (site, question)),
            );
        }
        for (segment, (closing, _)) in self.load.own_closings() {
            let site = self.closing_site(segment);
            stored.extend(
                closing
                    .questions
                    .entries()
                    .iter()
                    .map(|question| (site, question)),
            );
        }
        stored
    }

    /// The site of the graph the unit `unit` of `segment` sits at.
    fn site(&self, segment: Segment, unit: UnitIndex) -> GraphSite {
        site_of(
            self.shapes,
            &self.bodies,
            &self.before,
            &self.inline,
            segment,
            unit,
        )
    }

    /// The site of the graph `unknown` binds at: a part held in place at its own statement, any
    /// other at its unit's.
    fn bound_at(&self, unknown: Unknown) -> GraphSite {
        let unknown = self.rooted(unknown);
        if let Address::Held(site) = unknown.at
            && let Ok(at) =
                (self.held).binary_search_by_key(&(unknown.segment, site), |(held, _)| *held)
        {
            return self.held[at].1;
        }
        let bound = self.bind_site(unknown);
        self.site(bound.segment, bound.unit)
    }

    /// The site of the graph a call at `site` of `segment`, run by `unit`, is laid at: the
    /// statement of the innermost part held in place that holds it, else its unit's.
    fn call_site(&self, (segment, site): (Segment, Site), unit: crate::scope::UnitId) -> GraphSite {
        let shape = self.shapes.shape_at(segment);
        let held = (self.held.iter())
            .filter(|((at, part), _)| *at == segment && shape.within(*part, site))
            .max_by_key(|((_, part), _)| *part);
        match held {
            Some((_, statement)) => *statement,
            None => self.site(unit.segment, unit.unit),
        }
    }

    /// The site of `segment`'s closing record: its body's last statement.
    fn closing_site(&self, segment: Segment) -> GraphSite {
        match self.body(segment) {
            Some(body) => {
                let units = self.shapes.shape_at(segment).units().len();
                let from = self.before.partition_point(|(each, _)| *each < body);
                let holders = self.before[from..]
                    .iter()
                    .take_while(|(each, _)| *each == body);
                GraphSite::Statement(body, (units + holders.count()) as u32)
            }
            None => {
                let running =
                    (self.shapes.birth_unit(segment)).expect("an inline body has an encloser");
                self.site(running.segment, running.unit)
            }
        }
    }

    /// The unknown `unknown` is where it is a capture crossing into a quote's code: the one its
    /// source reads where the code is born.
    fn source(&self, mut unknown: Unknown) -> Unknown {
        while let Some(source) = self.shapes.crossed(unknown) {
            unknown = source;
        }
        unknown
    }

    /// The name `kind` of those `unknown` binds, laid at the site it binds at on first sight,
    /// between the ends a reader's variable lies between. A capture crossing into a quote's code is
    /// the name its source reads where the code is born. A name first laid where no end is known
    /// takes the ends a reader knows.
    fn site_name(&mut self, mut unknown: Unknown, kind: NameKind, ends: Interval<KType>) -> NameId {
        unknown = self.source(unknown);
        if let Some(&name) = self.named.get(&(unknown, kind)) {
            let held = &mut self.names[name.index()];
            if held.upper == KType::ANY {
                held.upper = ends.upper;
            }
            if held.lower == KType::NEVER {
                held.lower = ends.lower;
            }
            return name;
        }
        let name = self.text.name(self.bound_at(unknown));
        self.names.push(GraphName {
            address: NameAddress::Site(unknown),
            kind,
            lower: ends.lower,
            upper: ends.upper,
        });
        self.named.insert((unknown, kind), name);
        name
    }

    /// Lays each name a type the base's records name is written over, and each a module binder's
    /// declared ends are: what a frame closing such a type reads, beside the names the questions
    /// read ([`GraphFacts::asked`]).
    fn lay_framed(&mut self) {
        self.asked = self.names.len();
        let load = self.load;
        for (_, (facts, _)) in load.own_units() {
            crate::scope::read_types(facts, &mut |segment, ty| self.framed(segment, ty));
        }
        for (segment, (closing, _)) in load.own_closings() {
            closing.each_type(&mut |ty| self.framed(segment, ty));
        }
        let mut ended = 0;
        while ended < self.ends.len() {
            let (segment, end) = self.ends[ended];
            ended += 1;
            self.framed(segment, end.into());
        }
    }

    /// Each binder holding the open content tree of `identity`: all hold one module in a run.
    fn holders_of(&self, identity: crate::scope::Identity) -> impl Iterator<Item = Unknown> + '_ {
        let from = (self.holders).partition_point(|(held, _)| *held < identity);
        (self.holders[from..].iter())
            .take_while(move |(held, _)| *held == identity)
            .map(|(_, holder)| *holder)
    }

    /// The name the path class `class`, which `name` names, has in a question reading `names`:
    /// where the question already reads a binder the class is read off that `name`'s recipe does
    /// not, a name whose recipe reads it too. It waits on nothing the question does not.
    fn under_read(
        &mut self,
        segment: Segment,
        class: PathClass,
        name: NameId,
        names: &[NameId],
    ) -> NameId {
        let Some(&(_, resolution)) = self.classes.get(&class) else {
            return name;
        };
        let given = self.given.get(&name).copied().unwrap_or_default();
        let mut off: BumpVec<'x, NameId> = BumpVec::new_in(self.scratch);
        let roots = paths_of(&self.class_paths, class).map(|(root, _)| root.of.unknown());
        for binder in roots.chain(self.holders_of(resolution.tree.identity())) {
            for kind in [NameKind::Carried, NameKind::Content] {
                let held = self.named.get(&(self.source(binder), kind)).copied();
                off.extend(held.filter(|held| names.contains(held) && !given.contains(held)));
            }
        }
        off.sort_unstable();
        off.dedup();
        if off.is_empty() {
            return name;
        }
        let off: &'x [NameId] = off.leak();
        if let Some(&held) = self.under.get(&(name, off)) {
            return held;
        }
        let Some(&GraphTerm::Path {
            ty,
            mentions,
            variables,
            ..
        }) = (self.recipes.get(&name)).map(|term| &self.terms[term.0 as usize])
        else {
            return name;
        };
        let mut read = BumpVec::new_in(self.scratch);
        read.extend_from_slice(mentions);
        read.extend(off.iter().map(|held| (*held, Nesting::Bare)));
        let content = self.term(GraphTerm::Path {
            ty,
            class,
            segment,
            mentions: collect(self.lay, read.iter().copied()),
            variables,
        });
        let held = self.names[name.index()];
        let under = self.text.answered_name();
        self.names.push(held);
        self.gives(self.closing_site(segment), (under, content), &read);
        self.under.insert((name, off), under);
        under
    }

    /// Lays a second name for each path class whose root is held as an open tree, whose content is
    /// its recipe under what the binding gives each binder holding that tree or a part of it: the
    /// binders of one open tree hold one module in a run.
    /// A question reads the class through the names its tree reads, so no question waits on a
    /// holder; a frame holds the module itself ([`GraphFacts::rooted`]).
    fn lay_rooted(&mut self) {
        if self.rooted.is_empty() {
            return;
        }
        for at in 0..self.rooted.len() {
            let ((segment, class), variable, tree) = self.rooted[at];
            let Variable::Path { name, bound, .. } = variable else {
                unreachable!("a path class's variable is read here")
            };
            let site = self.closing_site(segment);
            let mut held = BumpVec::new_in(self.scratch);
            let mut roots = BumpVec::new_in(self.scratch);
            roots.extend(paths_of(&self.class_paths, class).map(|(root, _)| root));
            for root in roots {
                self.push_names(root.of.unknown(), true, &mut held);
                self.push_read(root, true, &mut held);
            }
            tree.reach(|part| {
                let mut same = BumpVec::new_in(self.scratch);
                same.extend(self.holders_of(part.identity()));
                for holder in same {
                    self.push_names(holder, true, &mut held);
                }
                Reach::Enter
            });
            held.retain(|name| self.visible(*name, site));
            if held.is_empty() {
                continue;
            }
            let variables = self.pins_over(segment, class);
            for (name, _) in &variables {
                push_name(&mut held, *name);
            }
            let mentions = collect(self.lay, held.iter().map(|name| (*name, Nesting::Bare)));
            let content = self.term(GraphTerm::Path {
                ty: self.types.path_variable(class, name, bound),
                class,
                segment,
                mentions,
                variables: collect(self.lay, variables.iter().copied()),
            });
            let ends = variable.interval();
            let name = self.text.answered_name();
            self.names.push(GraphName {
                address: NameAddress::Path(class),
                kind: NameKind::Type,
                lower: ends.lower,
                upper: ends.upper,
            });
            self.gives(site, (name, content), mentions);
            self.roots.push(((segment, class), name));
        }
    }

    /// Lays each name `ty`, read in `segment`, is written over.
    fn framed(&mut self, segment: Segment, ty: DeclaredType<Parametric>) {
        let (mut read, mut walk) = (BumpVec::new_in(self.scratch), Walk::new(self.scratch));
        self.reads(segment, ty, &mut read, None, &mut walk);
    }

    /// Declares the bounds of every name laid, each a closed type's term but the upper bound of a
    /// `FOR ALL` name written over an encloser's names, which is that bound's term
    /// ([`rebound_term`](Self::rebound_term)): run once every name has the bound its readers know
    /// ([`site_name`](Self::site_name)). A bound's term may lay the names it reads.
    fn lay_bounds(&mut self) {
        let mut over_names: BumpBackedMap<'x, NameId, (Option<TermId>, Option<TermId>)> =
            bump_table(self.scratch);
        let mut seen = 0;
        while seen < self.names.len() {
            let fresh: BumpVec<'x, NameId> = {
                let mut fresh = BumpVec::new_in(self.scratch);
                fresh.extend(self.text.names().skip(seen));
                fresh
            };
            seen += fresh.len();
            for name in fresh {
                let held = self.names[name.index()];
                let NameAddress::Site(unknown) = held.address else {
                    continue;
                };
                self.bounding = true;
                let ends = match held.kind {
                    NameKind::Type => (None, self.rebound_term(unknown)),
                    NameKind::Carried => self.carried_ends(unknown),
                    NameKind::Content => (None, None),
                };
                self.bounding = false;
                if ends != (None, None) {
                    over_names.insert(name, ends);
                }
            }
        }
        let mut closed: BumpBackedMap<'x, KType, TermId> = bump_table(self.scratch);
        for name in self.text.names() {
            let held = self.names[name.index()];
            let (lower, upper) = (held.lower, held.under(self.types, self.scratch));
            let mut bounds = Bounds { lower, upper }.map(|end| {
                *closed.entry(end).or_insert_with(|| {
                    self.term(GraphTerm::Type {
                        ty: end.into(),
                        mentions: &[],
                        variables: &[],
                    })
                })
            });
            if let Some(&(lower, upper)) = over_names.get(&name) {
                bounds.lower = lower.unwrap_or(bounds.lower);
                bounds.upper = upper.unwrap_or(bounds.upper);
            }
            self.typing
                .extend([(name, bounds.lower), (name, bounds.upper)]);
            self.text.bound(name, bounds);
        }
    }

    /// The upper bound the `FOR ALL` name `unknown` is written with over an encloser's names, as a
    /// term: `Tee: Elt` names `Elt`. `None` for a name whose bound names none, and for one that
    /// reads a name no binding writes in, which keeps its closed bound.
    fn rebound_term(&mut self, unknown: Unknown) -> Option<TermId> {
        let bound = self.load.rebound(self.types, unknown)?;
        let (term, _) = self.type_term(unknown.segment, DeclaredType::Type(bound))?;
        Some(term)
    }

    /// The ends, over names, the carried name of `unknown` is written with, where it is a
    /// parameter a call gives its type: `x :Elt`'s are what a retype to `Elt` re-stamps at and
    /// `Elt`. `None` for an end that reads a name no binding writes in, and for a module's, which
    /// keeps its closed bounds.
    fn carried_ends(&mut self, unknown: Unknown) -> (Option<TermId>, Option<TermId>) {
        let Some(ends) = self.solved_ends(unknown) else {
            return (None, None);
        };
        let mut end = |ty: Parametric| {
            let (term, _) = self.carried_term(unknown.segment, Interval::point(ty))?;
            Some(term)
        };
        (end(ends.lower), end(ends.upper))
    }

    /// The ends of `unknown`'s carried term, where its call gives its type.
    fn solved_ends(&self, unknown: Unknown) -> Option<Interval> {
        let shape = self.shapes.shape_at(unknown.segment);
        self.load.solved_ends(self.types, shape, unknown.at)
    }

    /// The name a call into `callee` maps at `target`: a type name bound at its entry.
    fn entry_name(&mut self, callee: Segment, target: Target) -> Option<NameId> {
        let unknown = Unknown {
            segment: callee,
            at: target.into(),
        };
        self.shapes.level(callee, unknown.at)?;
        let entry = self.bind_site(unknown).unit == UnitIndex::ENTRY;
        entry.then(|| self.site_name(unknown, NameKind::Type, WIDEST))
    }

    /// The carried and content names a call into `callee` maps at its slot `slot`, beside its
    /// closed declared type: a module parameter's, bound at its entry, whose declared type is a
    /// signature, or a bare `FOR ALL` name, whose call passes a module at the type it carries and
    /// binds the name to that type: the name's slot.
    fn entry_module(
        &mut self,
        callee: Segment,
        slot: Slot,
    ) -> Option<(NameId, NameId, Result<KType, Slot>)> {
        let unknown = Unknown {
            segment: callee,
            at: Address::Slot(slot),
        };
        if self.bind_site(unknown).unit != UnitIndex::ENTRY {
            return None;
        }
        // A parameter whose declared type holds a scheme variable, other than one bare `FOR ALL`
        // name, maps no module names.
        let shape = self.shapes.shape_at(callee);
        let declared = self.load.parameter_declared(self.types, shape, slot)?;
        if declared.is_ok_and(|declared| declared.kind_of(self.types) != KKind::Signature) {
            return None;
        }
        Some((
            self.site_name(unknown, NameKind::Carried, WIDEST),
            self.site_name(unknown, NameKind::Content, WIDEST),
            declared,
        ))
    }

    /// Each name `ty`, read in `segment`, is written over, gathered into `into` once each: a type
    /// name by its level, a module binder's carried name, and through any other derived name the
    /// names its term reads. A path class's variable stands for no name: where `through` gathers
    /// them, the names its recipe reads ([`class_reads`](Self::class_reads)). `false` where it reads
    /// a name no binding writes in. Each term or class is followed through the load's memo
    /// ([`followed`](Self::followed)).
    fn reads(
        &mut self,
        segment: Segment,
        ty: DeclaredType<Parametric>,
        into: &mut BumpVec<'_, (NameId, NameVariable)>,
        mut through: Option<&mut BumpVec<'_, NameId>>,
        walk: &mut Walk<'_>,
    ) -> bool {
        let push = |into: &mut BumpVec<'_, (NameId, NameVariable)>, read| {
            if !into.contains(&read) {
                into.push(read);
            }
        };
        for variable in free_variables(self.types, self.scratch, ty).iter() {
            match *variable {
                Variable::Lexical { level, .. } => {
                    let level = LexicalLevel::of_node(level);
                    let Some(unknown) = self.shapes.unknown_of_level(segment, level) else {
                        return false;
                    };
                    let name = self.site_name(unknown, NameKind::Type, variable.interval());
                    push(into, (name, NameVariable::Level(level.node_level())));
                }
                Variable::Derived { term, bound, .. } => {
                    let ends = variable.interval();
                    let Some(name) = self.load.derived_name(term) else {
                        return false;
                    };
                    match name.term {
                        DerivedTerm::Carried(carried) => {
                            let name = self.site_name(carried.binder(), NameKind::Carried, ends);
                            let declared = carried.ends();
                            let over_names = [declared.lower, declared.upper]
                                .iter()
                                .any(|end| self.types.concrete(*end).is_none());
                            if over_names && self.bounded.insert(name, term).is_none() {
                                let within = carried.binder().segment;
                                self.ends.push((within, declared.lower));
                                self.ends.push((within, declared.upper));
                            }
                            push(into, (name, NameVariable::Derived(term)));
                            continue;
                        }
                        DerivedTerm::Rigid { .. } => return false,
                        // A name a quote's code is run with: its entry gives it, no binding does.
                        DerivedTerm::Open { .. } => continue,
                        DerivedTerm::Decided {
                            decision: Decider::Answer(question),
                            arms,
                        } => match self.answered(segment, (term, bound), question, arms) {
                            Some(Answered::Name(name)) => {
                                push(into, (name, NameVariable::Derived(term)));
                                continue;
                            }
                            Some(Answered::Constant) => continue,
                            None => return false,
                        },
                        _ if self.bounding => {}
                        _ => match self.derived(segment, (term, ends), name.term) {
                            Some(Answered::Name(name)) => {
                                push(into, (name, NameVariable::Derived(term)));
                                continue;
                            }
                            Some(Answered::Constant) => continue,
                            None => return false,
                        },
                    }
                    let visit = Visit::Derived(segment, term);
                    let read = self.followed(
                        visit,
                        into,
                        through.as_deref_mut(),
                        walk,
                        |fold, into, mut through, walk| {
                            let mut read = true;
                            name.term.each_type(&mut |operand| {
                                read = read
                                    && fold.reads(
                                        segment,
                                        operand,
                                        into,
                                        through.as_deref_mut(),
                                        walk,
                                    );
                            });
                            read
                        },
                    );
                    if !read {
                        return false;
                    }
                }
                Variable::Path { class, .. } => {
                    if !self.bounding && !self.declaring {
                        match self.path(segment, class, *variable, walk) {
                            Some(Answered::Name(name)) => {
                                push(into, (name, NameVariable::Path(class)));
                                continue;
                            }
                            Some(Answered::Constant) => continue,
                            None => return false,
                        }
                    }
                    let Some(through) = through.as_deref_mut() else {
                        return false;
                    };
                    let visit = Visit::Class(segment, class);
                    let read = self.followed(
                        visit,
                        into,
                        Some(through),
                        walk,
                        |fold, into, through, walk| {
                            let through = through.expect("a class is read where `through` gathers");
                            fold.class_reads(segment, class, into, through, walk)
                        },
                    );
                    if !read {
                        return false;
                    }
                }
                Variable::Quantified { .. }
                | Variable::Parameter { .. }
                | Variable::Projection { .. } => {}
            }
        }
        true
    }

    /// Follow `visit` within a read, merging what it reads in full into `into` and `through`: from
    /// the load's memo where a read followed it already, else by `follow` over lists of its own,
    /// recorded once its walk is whole. A visit already on the walk's stack is a cycle: it is
    /// skipped, and each visit above it is cut, unrecorded, since what it read lacks the cycle's
    /// part, which the visit on the stack gathers itself. `false` where it reads a name no binding
    /// writes in, which is recorded whole or cut.
    fn followed<'w>(
        &mut self,
        visit: Visit,
        into: &mut BumpVec<'_, (NameId, NameVariable)>,
        through: Option<&mut BumpVec<'_, NameId>>,
        walk: &mut Walk<'w>,
        follow: impl FnOnce(
            &mut Self,
            &mut BumpVec<'x, (NameId, NameVariable)>,
            Option<&mut BumpVec<'x, NameId>>,
            &mut Walk<'w>,
        ) -> bool,
    ) -> bool {
        let key = (visit, through.is_some(), self.bounding, self.declaring);
        let held = match self.followed.get(&key).copied() {
            Some(held) => held,
            None if let Some(at) = walk.stack.iter().position(|on| *on == visit) => {
                walk.cut = walk.cut.min(at + 1);
                return true;
            }
            None => {
                #[cfg(test)]
                FOLLOWED.with(|followed| followed.set(followed.get() + 1));
                let depth = walk.stack.len();
                walk.stack.push(visit);
                let (mut own, mut own_through) =
                    (BumpVec::new_in(self.scratch), BumpVec::new_in(self.scratch));
                let read = follow(
                    self,
                    &mut own,
                    through.is_some().then_some(&mut own_through),
                    walk,
                );
                walk.stack.pop();
                let whole = depth < walk.cut;
                if walk.cut > depth {
                    walk.cut = usize::MAX;
                }
                let held: FollowedReads<'x> = read.then(|| (&*own.leak(), &*own_through.leak()));
                if whole || held.is_none() {
                    self.followed.insert(key, held);
                }
                held
            }
        };
        let Some((own, own_through)) = held else {
            return false;
        };
        for read in own {
            if !into.contains(read) {
                into.push(*read);
            }
        }
        if let Some(through) = through {
            for name in own_through {
                push_name(through, *name);
            }
        }
        true
    }

    /// Each name the class `class`, read in `segment`, reads, gathered into `into` as [`reads`]
    /// gathers them and into `through` where no variable spells it: the names its application is
    /// written over, and those its root's content tree reads ([`tree_reads`](Self::tree_reads)) —
    /// a root binder the run binds is its tree's bare leaf. `false` where it reads a name no binding writes in,
    /// or the load holds no path of the class.
    ///
    /// [`reads`]: Self::reads
    fn class_reads(
        &mut self,
        segment: Segment,
        class: PathClass,
        into: &mut BumpVec<'_, (NameId, NameVariable)>,
        through: &mut BumpVec<'_, NameId>,
        walk: &mut Walk<'_>,
    ) -> bool {
        let Some(&(entry, resolution)) = self.classes.get(&class) else {
            return false;
        };
        if let Some(application) = entry.through
            && !self.reads(segment, application.into(), into, Some(through), walk)
        {
            return false;
        }
        self.tree_reads(segment, resolution.tree, into, through, walk)
    }

    /// Each name the content tree `tree`, read in `segment`, reads, gathered as
    /// [`class_reads`](Self::class_reads) gathers them: a bound binder's carried name, and its
    /// content name too where the tree reads the binder's identity — anywhere but a leaf that is the
    /// binder itself, since the type a module carries states a member at its declared type; each name the types it holds are written over; and the names a call leaf's selection and arguments
    /// read where every candidate [unfolds](Self::unfolds), so a binding that selects one reads the
    /// result off its summary, else its holder's alone: the run binds the holder whole at its seam,
    /// where the question is answered.
    fn tree_reads(
        &mut self,
        segment: Segment,
        tree: Tree<'g>,
        into: &mut BumpVec<'_, (NameId, NameVariable)>,
        through: &mut BumpVec<'_, NameId>,
        walk: &mut Walk<'_>,
    ) -> bool {
        let bare =
            matches!(tree, Tree::Leaf(Leaf::Bound { chain, within: None, .. }) if chain.is_empty());
        !tree.reach(|tree| {
            let mut at = segment;
            match *tree {
                // A module a frame binds, whose types are the frame's own.
                Tree::Digest(..) => return Reach::Skip,
                // A binder of another run is what that run's captures or call make it.
                Tree::Leaf(Leaf::Bound {
                    binder,
                    chain,
                    within: None,
                    ..
                }) => {
                    self.push_read(BinderPart { of: binder, chain }, !bare, through);
                    return Reach::Skip;
                }
                Tree::Leaf(Leaf::Call { call, holder, .. }) => {
                    if let Some(holder) = holder.filter(|_| !self.unfolds(call)) {
                        self.push_names(holder.unknown(), true, through);
                        return Reach::Skip;
                    }
                    at = call.at;
                }
                _ => {}
            }
            let mut read = true;
            tree_own_types(tree, &mut |ty| {
                read = read && self.reads(at, ty, into, Some(through), walk);
            });
            match read {
                true => Reach::Enter,
                false => Reach::Stop,
            }
        })
    }

    /// Whether every candidate of `call` some binding may run leaves the run no module to bind, so
    /// that a binding deciding its selection reads the result off the callee's summary: a builtin,
    /// which returns no module, or a callable body outside a recursion, with no `FOR ALL` group
    /// and a summary holding no call only an answer selects, which may be the callee's own.
    fn unfolds(&self, call: &Called<'_>) -> bool {
        let selection = call.selection;
        let runs = selection.rigid_runs(self.types, self.scratch);
        selection.asked().all(|(at, candidate)| {
            let callee = call.callees[usize::from(candidate.position.0)];
            candidate.builtin
                || runs.of(at) == Some(Run::Never)
                || !callee.quantified
                    && callee.body.body().is_some_and(|body| {
                        self.load.closing(body).is_some_and(|(closing, _)| {
                            matches!(closing.summary, Summary::Last(summary) if !holds_call(summary))
                        })
                    })
        })
    }

    /// The term `ty`, read in `segment`, beside the names it reads; `None` where it reads a name no
    /// binding writes in.
    fn type_term(
        &mut self,
        segment: Segment,
        ty: DeclaredType<Parametric>,
    ) -> Option<(TermId, BumpVec<'x, NameId>)> {
        let (mentions, variables, names) = self.written_over(segment, &[ty])?;
        let term = self.term(GraphTerm::Type {
            ty,
            mentions,
            variables,
        });
        Some((term, names))
    }

    /// The names `tys`, read in `segment`, mention and how, the variable each is in them, and the
    /// names they read; `None` where one reads a name no binding writes in.
    #[allow(clippy::type_complexity)]
    fn written_over(
        &mut self,
        segment: Segment,
        tys: &[DeclaredType<Parametric>],
    ) -> Option<(
        &'g [(NameId, Nesting)],
        &'g [(NameId, NameVariable)],
        BumpVec<'x, NameId>,
    )> {
        let (mut read, mut walk) = (BumpVec::new_in(self.scratch), Walk::new(self.scratch));
        for ty in tys {
            if !self.reads(segment, *ty, &mut read, None, &mut walk) {
                return None;
            }
        }
        let variables: BumpVec<'_, NameVariable> = {
            let mut variables = BumpVec::with_capacity_in(read.len(), self.scratch);
            variables.extend(read.iter().map(|(_, variable)| *variable));
            variables
        };
        let load = self.load;
        let terms = |id| load.derived_name(id);
        // A name two variables spell, or two types, is mentioned as the deeper.
        let mut by_name: BumpVec<'_, (NameId, Nesting)> = BumpVec::new_in(self.scratch);
        for ty in tys {
            let found = mentions(self.types, self.scratch, &terms, *ty, &variables);
            for (at, how) in found.iter() {
                let name = read[*at].0;
                match by_name.iter_mut().find(|(held, _)| *held == name) {
                    Some((_, held)) if depth_rank(*how) > depth_rank(*held) => *held = *how,
                    Some(_) => {}
                    None => by_name.push((name, *how)),
                }
            }
        }
        let mut names = BumpVec::with_capacity_in(read.len(), self.scratch);
        for (name, _) in read.iter() {
            if !names.contains(name) {
                names.push(*name);
            }
        }
        Some((
            collect(self.lay, by_name.iter().copied()),
            collect(self.lay, read.iter().copied()),
            names,
        ))
    }

    /// The term a call passes where the walk fixed a type: a closed type, or a type name of the
    /// caller's `caller` passed on bare.
    fn fixed_term(
        &mut self,
        caller: Segment,
        fixed: Fixed,
    ) -> Option<(TermId, BumpVec<'x, NameId>)> {
        match fixed {
            Fixed::Type(ty) => self.type_term(caller, DeclaredType::Type(Parametric::from(ty))),
            Fixed::Passed(slot) => {
                self.shapes.level(caller, Address::Slot(slot))?;
                let unknown = Unknown {
                    segment: caller,
                    at: Address::Slot(slot),
                };
                let name = self.site_name(unknown, NameKind::Type, WIDEST);
                let mut names = BumpVec::new_in(self.scratch);
                names.push(name);
                Some((self.term(GraphTerm::Name(name)), names))
            }
        }
    }

    /// The terms a call written at `site` of `segment` maps a module parameter of the closed
    /// declared type `declared` (`None` at a bare `FOR ALL` name) to, its carried name's then its
    /// content name's, beside the names they read: at a closed type, a bare leaf on a binder, its
    /// two names passed on; else two terms over the passed tree, which pass only a module where
    /// the name is bound to one. `None` where the tree reads a binder the fold names no module of.
    fn module_terms(
        &mut self,
        (segment, site): (Segment, Site),
        tree: &'g Tree<'g>,
        declared: Option<KType>,
    ) -> Option<([TermId; 2], TreeNames<'x>)> {
        if let Tree::Leaf(Leaf::Bound {
            binder,
            chain: [],
            within: None,
            ..
        }) = *tree
            && declared.is_some()
        {
            let names = [NameKind::Carried, NameKind::Content]
                .map(|kind| self.site_name(binder.unknown(), kind, WIDEST));
            let mut reads = TreeNames::new(self.scratch);
            names
                .iter()
                .for_each(|name| reads.mention(*name, Nesting::Bare));
            return Some((names.map(|name| self.term(GraphTerm::Name(name))), reads));
        }
        let reads = self.passed_names(segment, *tree)?;
        let terms = [TreeReading::Carried, TreeReading::Content].map(|reading| {
            self.tree_term((segment, site), tree, declared, &reads, (None, reading))
        });
        Some((terms, reads))
    }

    /// The term reading the module tree `tree` a call written at `site` of `segment` passes, over
    /// its binders' names `reads`, as `reading` says.
    fn tree_term(
        &mut self,
        (segment, site): (Segment, Site),
        tree: &'g Tree<'g>,
        declared: Option<KType>,
        reads: &TreeNames<'x>,
        (part, reading): (Option<BinderPart<'g>>, TreeReading),
    ) -> TermId {
        let mentions = collect(self.lay, reads.mentions.iter().copied());
        let variables = collect(self.lay, reads.variables.iter().copied());
        self.term(GraphTerm::Tree {
            tree,
            segment,
            site,
            declared,
            mentions,
            variables,
            part,
            reading,
        })
    }

    /// The names the passed tree `tree` reads: every leaf's binder's carried then content name, an
    /// answer's holder's carried name alone, and none for load content. `None` for a tree the walk
    /// does not follow.
    fn passed_names(&mut self, segment: Segment, tree: Tree<'g>) -> Option<TreeNames<'x>> {
        let mut names = TreeNames::new(self.scratch);
        (self.passed_into(segment, tree, &mut names)).then_some(names)
    }

    /// Gather into `names` what [`passed_names`](Self::passed_names) gathers for `tree`: `false`
    /// where the walk does not follow it.
    fn passed_into(&mut self, segment: Segment, tree: Tree<'g>, names: &mut TreeNames<'x>) -> bool {
        !tree.reach(|tree| {
            let (binder, chain, content) = match *tree {
                _ if tree.closed() => return Reach::Skip,
                Tree::Retyped { .. } | Tree::Arm { .. } | Tree::Building { .. } => {
                    return Reach::Enter;
                }
                // A view is its application over what it views: the names its pins are written
                // over are built into it, and what it views is no deeper for it.
                Tree::View {
                    application,
                    admitted,
                    ..
                } => {
                    let written = [application, admitted].map(DeclaredType::Type);
                    let Some((mentions, variables, _)) = self.written_over(segment, &written)
                    else {
                        return Reach::Stop;
                    };
                    for (name, nesting) in mentions {
                        names.mention(*name, *nesting);
                    }
                    for variable in variables {
                        if !names.variables.contains(variable) {
                            names.variables.push(*variable);
                        }
                    }
                    return Reach::Enter;
                }
                Tree::Leaf(Leaf::Bound {
                    binder,
                    chain,
                    within: None,
                    ..
                }) => (binder, chain, true),
                // An answer gives a holder its carried name alone.
                Tree::Leaf(Leaf::Call {
                    holder: Some(holder),
                    ..
                }) => (holder, &[][..], false),
                _ => return Reach::Stop,
            };
            let mut read = BumpVec::new_in(self.scratch);
            self.push_read(BinderPart { of: binder, chain }, content, &mut read);
            (read.iter()).for_each(|name| names.mention(*name, Nesting::Bare));
            Reach::Skip
        })
    }

    /// Gather into `names` the names a read of `part` reads: a part's own, laid on first sight,
    /// save where its binder is a module whose type fixes that member's; and a module binder's,
    /// whose type gives each member it pins. Its content name only where `content`, or where it is
    /// a part's.
    fn push_read(&mut self, part: BinderPart<'g>, content: bool, names: &mut BumpVec<'_, NameId>) {
        let binder = part.of.unknown();
        if part.chain.is_empty() || self.binds_module(part.of) {
            self.push_names(binder, content, names);
            if part.chain.is_empty() || self.fixes_member(part) {
                return;
            }
        }
        let laid = (self.parts_off(binder)).find(|(_, laid)| laid.chain == part.chain);
        let at = laid.map(|(at, _)| at).unwrap_or_else(|| {
            let at = PartAt(self.parts.len() as u32);
            self.parts.push((part, self.placed.insert(binder, at)));
            at
        });
        self.push_names(part_name(binder, at), true, names);
    }

    /// The parts laid off the binder `of`.
    fn parts_off(&self, of: Unknown) -> impl Iterator<Item = (PartAt, BinderPart<'g>)> + '_ {
        let (parts, last) = (&self.parts, self.placed.get(&of).copied());
        std::iter::successors(last, |at| parts[at.0 as usize].1)
            .map(|at| (at, parts[at.0 as usize].0))
    }

    /// The unit `unknown` binds at: a part's is that of the binder it is read off.
    fn bind_site(&self, unknown: Unknown) -> crate::scope::BindSite {
        self.shapes.bind_site(self.rooted(unknown))
    }

    /// The binder `unknown` is read off, where it names a part; any other name, itself.
    fn rooted(&self, unknown: Unknown) -> Unknown {
        match unknown.at {
            Address::Part(at) => self.parts[at.0 as usize].0.of.unknown(),
            _ => unknown,
        }
    }

    /// Whether the type the load holds `part`'s binder at fixes the type of the member there.
    fn fixes_member(&self, part: BinderPart<'_>) -> bool {
        (self.held_under(part.of))
            .is_some_and(|held| fixes_member(self.types, self.scratch, held, part.chain))
    }

    /// Whether the load types `binder` at a signature.
    fn binds_module(&self, binder: Binder) -> bool {
        (self.held_under(binder)).is_some_and(|held| held.kind_of(self.types) == KKind::Signature)
    }

    /// The closed type the load holds `binder` under: `None` for a scheme.
    fn held_under(&self, binder: Binder) -> Option<KType> {
        let shape = self.shapes.shape_at(binder.body);
        let typed = match binder.at {
            BinderAt::Slot(slot) => match self.load.binder_type(self.types, shape, slot) {
                Some(Holding::Type(typed)) => typed,
                _ => return None,
            },
            BinderAt::Held(site) => self.load.value_type(self.types, shape, site)?,
        };
        Some(bound_above(self.types, self.scratch, typed.upper))
    }

    /// Gather into `names` the carried name of `binder`, and its content name where `content`.
    fn push_names(&mut self, binder: Unknown, content: bool, names: &mut BumpVec<'_, NameId>) {
        let content = content.then_some(NameKind::Content);
        for kind in std::iter::once(NameKind::Carried).chain(content) {
            let name = self.site_name(binder, kind, WIDEST);
            push_name(names, name);
        }
    }

    /// Where the use `question` sits at is written: the node at its site.
    fn written(&self, question: &SiteQuestion<'_>) -> Option<SourceRef> {
        let shape = self.shapes.shape_at(question.segment);
        match shape.located(question.site) {
            crate::scope::Located::Node(node) => Some(node.source),
            crate::scope::Located::Part(_) => shape.node_at(question.site).map(|node| node.source),
        }
    }

    fn term(&mut self, term: GraphTerm<'g>) -> TermId {
        self.terms.push(term);
        TermId(self.terms.len() as u32 - 1)
    }

    /// What `candidate`'s call, written in `segment`, maps its callee's names to by what it
    /// `passes`, beside the names the mapping reads: `None` where it calls no callable body of the
    /// text.
    fn mapping(
        &mut self,
        segment: Segment,
        site: Site,
        candidate: &Selectable<'g>,
        passes: Passes<'g>,
    ) -> Option<Mapped<'x>> {
        let callee = self.body(passes.callee)?;
        let (mapping, reads) = self.slots_mapped(
            (segment, site),
            passes.callee,
            passes.slots,
            candidate.points,
        );
        Some((callee, mapping, reads))
    }

    /// Maps each part `callee`'s own sites read of its parameter `slot`, which a call at `site` of
    /// `segment` passes `tree`: to the caller's own part, where the tree is a leaf on a binder
    /// whose part there the caller's sites read, else to what the tree holds there. A caller
    /// passing a record or a newtype on without reading the part maps nothing, so a recursion down
    /// a chain of values lays no part past those its text reads; the callee's frame binds it.
    fn parts_mapped(
        &mut self,
        (segment, site): (Segment, Site),
        (callee, slot): (Segment, Slot),
        tree: &'g Tree<'g>,
        mapping: &mut BumpVec<'x, (NameId, TermId)>,
        reads: &mut BumpVec<'x, NameId>,
    ) {
        let holder = Binder::at_slot(callee, slot).unknown();
        let mut placed = BumpVec::new_in(self.scratch);
        placed.extend(self.parts_off(holder));
        for (at, part) in placed {
            let name = part_name(holder, at);
            let names = [NameKind::Carried, NameKind::Content]
                .map(|kind| self.site_name(name, kind, WIDEST));
            // The caller's own part, at the type the callee declares: retyped, it is another.
            let leaf = match tree.bare() {
                Tree::Leaf(Leaf::Bound {
                    binder,
                    chain,
                    within: None,
                    ..
                }) => Some((binder, chain)),
                _ => None,
            };
            let own = leaf.and_then(|(binder, chain)| {
                let own = (self.parts_off(binder.unknown())).find(|(_, held)| {
                    held.chain.strip_prefix(chain) == Some(part.chain)
                        && tree.bare().identity() == tree.identity()
                });
                own.map(|(held, _)| part_name(binder.unknown(), held))
            });
            let (terms, read) = match (own, leaf) {
                (Some(held), _) => {
                    let passed = [NameKind::Carried, NameKind::Content]
                        .map(|kind| self.site_name(held, kind, WIDEST));
                    let mut read = TreeNames::new(self.scratch);
                    (passed.iter()).for_each(|name| read.mention(*name, Nesting::Bare));
                    (passed.map(|name| self.term(GraphTerm::Name(name))), read)
                }
                (None, Some((binder, _))) if !self.binds_module(binder) => continue,
                _ => {
                    let Some(read) = self.passed_names(segment, *tree) else {
                        continue;
                    };
                    let terms = [TreeReading::Carried, TreeReading::Content].map(|reading| {
                        self.tree_term((segment, site), tree, None, &read, (Some(part), reading))
                    });
                    (terms, read)
                }
            };
            mapping.extend(names.into_iter().zip(terms));
            for (name, _) in read.mentions {
                if !reads.contains(&name) {
                    reads.push(name);
                }
            }
        }
    }

    /// What a call written at `site` of `segment` into `callee` maps its names to, slot by slot,
    /// beside the names the mapping reads: each type name its entry binds, and each module
    /// parameter's carried and content names, by two terms over the tree it passes. A point passes
    /// where `points`, the selected candidate's, solves it closed. A `FOR ALL` name a module
    /// parameter is typed at, which nothing else maps, is the type the module carries: the walk
    /// passes a module there only where the name is bound to that type.
    fn slots_mapped(
        &mut self,
        (segment, site): (Segment, Site),
        callee: Segment,
        slots: &[(Target, Passing<'g>)],
        points: Option<&[PointAsk]>,
    ) -> (BumpVec<'x, (NameId, TermId)>, BumpVec<'x, NameId>) {
        let caller = self.shapes.owner(segment);
        let (mut mapping, mut reads) =
            (BumpVec::new_in(self.scratch), BumpVec::new_in(self.scratch));
        let mut carrying = BumpVec::new_in(self.scratch);
        for (target, passing) in slots {
            if let Passing::Module(tree) = *passing {
                if let Target::Local(slot) = *target
                    && let Some((carried, content, declared)) = self.entry_module(callee, slot)
                    && let Some(([carried_term, content_term], read)) =
                        self.module_terms((segment, site), tree, declared.ok())
                {
                    mapping.push((carried, carried_term));
                    mapping.push((content, content_term));
                    for (name, _) in read.mentions.iter() {
                        if !reads.contains(name) {
                            reads.push(*name);
                        }
                    }
                    if let Err(named) = declared {
                        carrying.push((named, tree));
                    }
                }
                if let Target::Local(slot) = *target {
                    self.parts_mapped(
                        (segment, site),
                        (callee, slot),
                        tree,
                        &mut mapping,
                        &mut reads,
                    );
                }
                continue;
            }
            let Some(name) = self.entry_name(callee, *target) else {
                continue;
            };
            let term = match *passing {
                Passing::Type(ty) => self.type_term(segment, ty.into()),
                Passing::Point(at) => match points.map(|points| points[usize::from(at)]) {
                    Some(point) if point.carried.is_none() => {
                        self.type_term(segment, point.upper.into())
                    }
                    _ => None,
                },
                Passing::Fixed(fixed) => self.fixed_term(caller, fixed),
                Passing::Module(_) => None,
            };
            if let Some((term, read)) = term {
                mapping.push((name, term));
                for name in read.iter() {
                    if !reads.contains(name) {
                        reads.push(*name);
                    }
                }
            }
        }
        for (named, tree) in carrying.iter() {
            let Some(name) = self.entry_name(callee, Target::Local(*named)) else {
                continue;
            };
            if mapping.iter().any(|(mapped, _)| *mapped == name) {
                continue;
            }
            let Some(read) = self.passed_names(segment, **tree) else {
                continue;
            };
            let term = self.tree_term(
                (segment, site),
                tree,
                None,
                &read,
                (None, TreeReading::Type),
            );
            mapping.push((name, term));
            for (name, _) in read.mentions.iter() {
                if !reads.contains(name) {
                    reads.push(*name);
                }
            }
        }
        (mapping, reads)
    }

    /// Lays `question`, sitting at `site`: no question where the text decides it or it keeps no
    /// ask, its taken arm's call passed at the site; else a question over the names its asks read,
    /// its candidates' calls on their arms; and left out where it reads a name no binding writes
    /// in.
    fn question(&mut self, site: GraphSite, question: &'g SiteQuestion<'g>) {
        let mut rigid = Rigid {
            question,
            open: false,
        };
        let taken = decide(question, &mut rigid);
        let candidate_at = |arm: u16| match question.layout {
            crate::scope::SiteLayout::Selection(layout) => arms_candidate(question, layout, arm),
            _ => None,
        };
        if !rigid.open {
            if let Some((candidate, Some(passes))) = taken.arm().and_then(candidate_at)
                && let Some((callee, mapping, _)) =
                    self.mapping(question.segment, question.site, candidate, passes)
            {
                self.calls.push(LaidCall {
                    callee,
                    written: self.written(question),
                    at: CallAt::Site(site),
                    mapping,
                });
            }
            return;
        }
        let mut reads = BumpVec::new_in(self.scratch);
        let mut asks = BumpVec::with_capacity_in(question.asks.len(), self.scratch);
        for posed in question.asks.iter().map(|ask| ask.posed) {
            if posed.rigid.is_some() {
                asks.push(None);
                continue;
            }
            match self.posed(question.segment, site, posed.question, &mut reads) {
                Some(ask) => asks.push(ask),
                None => {
                    self.left += 1;
                    return;
                }
            }
        }
        let mut calls = BumpVec::new_in(self.scratch);
        for arm in 0..question.arms.len() as u16 {
            let Some((candidate, Some(passes))) = candidate_at(arm) else {
                continue;
            };
            if let Some((callee, mapping, read)) =
                self.mapping(question.segment, question.site, candidate, passes)
            {
                for name in read.iter() {
                    if !reads.contains(name) {
                        reads.push(*name);
                    }
                }
                calls.push((u32::from(arm), callee, mapping));
            }
        }
        // Reading no name its chain binds, the question decides at every binding as at the load,
        // and each candidate's call passes what no binding changes.
        if reads.is_empty() {
            return;
        }
        let arms = (question.arms.len() as u32).max(4);
        let mut draft = self.text.asking(site, arms);
        for ask in asks.iter().flatten() {
            self.text
                .keep(&mut draft, self.asks[ask.0 as usize].names, *ask);
        }
        // Keeping no ask, every ask is answered as at the load, so it decides at every binding
        // as the load did: the text decides it, and its taken arm's call passes at the site.
        let Some(id) = self.text.question(draft) else {
            let taken = taken.arm().map(u32::from);
            if let Some((_, callee, mapping)) =
                (calls.into_iter()).find(|(arm, ..)| Some(*arm) == taken)
            {
                self.calls.push(LaidCall {
                    callee,
                    written: self.written(question),
                    at: CallAt::Site(site),
                    mapping,
                });
            }
            return;
        };
        let written = self.written(question);
        for (arm, callee, mapping) in calls {
            self.calls.push(LaidCall {
                callee,
                written,
                at: CallAt::Arm(id, arm),
                mapping,
            });
        }
        self.questions.push(GraphQuestion::Site {
            question,
            asks: collect(self.lay, asks.iter().copied()),
        });
        let key = (question.segment, question.site, question.rule());
        self.sites.push((key, id));
    }

    /// The ask `question`, posed in `segment` at `site`, over the names it reads on the site's
    /// chain, each gathered into `reads` too: `Some(None)` where it reads none the chain binds,
    /// so it is answered as at the load, and `None` where it reads a name no binding writes in.
    fn posed(
        &mut self,
        segment: Segment,
        site: GraphSite,
        question: Question<'g>,
        reads: &mut BumpVec<'_, NameId>,
    ) -> Option<Option<AskId>> {
        let (mut read, mut through) =
            (BumpVec::new_in(self.scratch), BumpVec::new_in(self.scratch));
        let (mut mapped, mut walk) = (true, Walk::new(self.scratch));
        let declaring = matches!(question, Question::Declared { .. });
        let outer = std::mem::replace(&mut self.declaring, declaring);
        question.each_type(&mut |ty| {
            mapped = mapped && self.reads(segment, ty, &mut read, Some(&mut through), &mut walk);
        });
        self.declaring = outer;
        if !mapped {
            return None;
        }
        if read.is_empty() && !through.iter().any(|name| self.visible(*name, site)) {
            return Some(None);
        }
        let mut names = BumpVec::new_in(self.scratch);
        let mut variables = BumpVec::with_capacity_in(read.len(), self.scratch);
        for (name, variable) in read.iter() {
            let at = match names.iter().position(|held| held == name) {
                Some(at) => at,
                None => {
                    names.push(*name);
                    names.len() - 1
                }
            };
            variables.push((at as u16, *variable));
        }
        // A name of another body's chain is no binding's the question's instance sees: the
        // class reads it as the load does.
        for name in through.iter() {
            if self.visible(*name, site) {
                push_name(&mut names, *name);
            }
        }
        for (at, variable) in variables.iter() {
            if let NameVariable::Path(class) = *variable {
                let at = usize::from(*at);
                names[at] = self.under_read(segment, class, names[at], &names);
            }
        }
        for name in names.iter() {
            push_name(reads, *name);
        }
        self.asks.push(GraphAsk {
            question,
            segment,
            names: collect(self.lay, names.iter().copied()),
            variables: collect(self.lay, variables.iter().copied()),
        });
        Some(Some(AskId(self.asks.len() as u32 - 1)))
    }

    /// What the decided derived name `id`, read in `segment` under `upper`, is to the graph: an
    /// answered name, its deciding question laid at the segment's closing, each arm's type the
    /// content an `AnswersName` edge on that arm gives it. It is constant where neither the
    /// question nor an arm reads a name the chain binds. `None` where its question or an arm reads
    /// a name no binding writes in.
    fn answered(
        &mut self,
        segment: Segment,
        (id, upper): (DerivedId, KType),
        question: Question<'g>,
        arms: &'g [Parametric],
    ) -> Option<Answered> {
        if let Some(&held) = self.answered.get(&(segment, id)) {
            return held;
        }
        let mut reads = BumpVec::new_in(self.scratch);
        let mut contents = BumpVec::with_capacity_in(arms.len(), self.scratch);
        for arm in arms {
            let outer = std::mem::take(&mut self.declaring);
            let term = self.type_term(segment, (*arm).into());
            self.declaring = outer;
            let Some((content, read)) = term else {
                self.answered.insert((segment, id), None);
                return None;
            };
            for name in read.iter() {
                push_name(&mut reads, *name);
            }
            contents.push(content);
        }
        let site = self.closing_site(segment);
        let Some(ask) = self.posed(segment, site, question, &mut reads) else {
            self.answered.insert((segment, id), None);
            return None;
        };
        let answered = if reads.is_empty() {
            Answered::Constant
        } else {
            let name = self.text.answered_name();
            self.names.push(GraphName {
                address: NameAddress::Answered(id),
                kind: NameKind::Type,
                lower: below_every(self.types, self.scratch, arms),
                upper,
            });
            // A question whose ask reads no name a binding writes in decides no arm at any
            // binding: the name is its own rigid between its bounds, and nothing is laid for it.
            if let Some(ask) = ask {
                let mut draft = self.text.asking(site, arms.len() as u32);
                self.text
                    .keep(&mut draft, self.asks[ask.0 as usize].names, ask);
                let decides = self.text.question(draft).expect("an ask is kept");
                self.questions
                    .push(GraphQuestion::Decides { question, ask });
                for (arm, content) in contents.iter().enumerate() {
                    self.typing.push((name, *content));
                    self.text.answers(decides, arm as u32, name, *content);
                }
            }
            let read = collect(self.scratch, reads.iter().copied());
            self.given.insert(name, read);
            Answered::Name(name)
        };
        self.answered.insert((segment, id), Some(answered));
        Some(answered)
    }

    /// What the derived name `id` no question decides, read in `segment` between `ends`, is to the
    /// graph: an answered name whose content is its one rule over the names its operands read,
    /// given where the last of them is bound. It is constant where they read none. `None` where an
    /// operand reads a name no binding writes in.
    fn derived(
        &mut self,
        segment: Segment,
        (id, ends): (DerivedId, Interval<KType>),
        term: DerivedTerm<'g>,
    ) -> Option<Answered> {
        if let Some(&held) = self.answered.get(&(segment, id)) {
            return held;
        }
        let mut operands = BumpVec::new_in(self.scratch);
        term.each_type(&mut |operand| operands.push(operand));
        let outer = std::mem::take(&mut self.declaring);
        let written = self.written_over(segment, &operands);
        self.declaring = outer;
        let answered = match written {
            None => None,
            Some((_, [], _)) => Some(Answered::Constant),
            Some((mentions, variables, _)) => {
                let ty = (self.load.derived_name(id))
                    .expect("a read name is held")
                    .ty;
                let mentions = self.rule_mentions(ty, variables, mentions);
                let content = self.term(GraphTerm::Type {
                    ty: ty.into(),
                    mentions,
                    variables,
                });
                let name = self.text.answered_name();
                self.names.push(GraphName {
                    address: NameAddress::Answered(id),
                    kind: NameKind::Type,
                    lower: ends.lower,
                    upper: ends.upper,
                });
                let site = self.closing_site(segment);
                self.gives(site, (name, content), mentions);
                Some(Answered::Name(name))
            }
        };
        self.answered.insert((segment, id), answered);
        answered
    }

    /// Gives `name` the content `content`, a term read at `site` over the names `mentions` lists.
    fn gives(
        &mut self,
        site: GraphSite,
        (name, content): (NameId, TermId),
        mentions: &[(NameId, Nesting)],
    ) {
        let read = collect(self.scratch, mentions.iter().map(|(name, _)| *name));
        self.given.insert(name, read);
        self.typing.push((name, content));
        self.text.answers_at(site, name, content);
    }

    /// What the variable `variable` of the path class `class`, read in `segment`, is to the graph:
    /// an answered name whose content is its recipe under what a binding gives the names it reads,
    /// constant where it reads none a binding of `segment`'s chain writes in. `None` where it reads
    /// a name no binding writes in, or the class is being laid: no recipe reads its own class.
    fn path(
        &mut self,
        segment: Segment,
        class: PathClass,
        variable: Variable,
        walk: &mut Walk<'_>,
    ) -> Option<Answered> {
        if let Some(held) = self.paths.get(&(segment, class)) {
            return *held;
        }
        self.paths.insert((segment, class), None);
        let Variable::Path { name, bound, .. } = variable else {
            unreachable!("a path class's variable is read here")
        };
        let (mut read, mut through) =
            (BumpVec::new_in(self.scratch), BumpVec::new_in(self.scratch));
        if !self.class_reads(segment, class, &mut read, &mut through, walk) {
            self.paths.remove(&(segment, class));
            return None;
        }
        let site = self.closing_site(segment);
        // A type the recipe is written over is built into what the path is read through; a module
        // is read for a part of it.
        let mut mentions: BumpVec<'_, (NameId, Nesting)> = BumpVec::new_in(self.scratch);
        for (name, _) in read.iter() {
            if !mentions.iter().any(|(held, _)| held == name) {
                mentions.push((*name, Nesting::Built));
            }
        }
        for name in through.iter() {
            // A name of another body's chain is no binding's the reader sees: the class reads it
            // as the load does.
            if self.visible(*name, site) && !mentions.iter().any(|(held, _)| held == name) {
                mentions.push((*name, Nesting::Bare));
            }
        }
        // A body's own member is the type it is written at, whose names it mentions as they lie.
        let own = self.classes.get(&class).and_then(|(entry, resolution)| {
            let (load, types, shapes) = (self.load, self.types, self.shapes);
            shapes.own_member(
                (entry, resolution),
                segment,
                (types, self.scratch),
                |body, slot| load.declared_type(types, shapes.shape_at(body), slot),
            )
        });
        if let Some((written, variables, _)) =
            own.and_then(|own| self.written_over(segment, &[own.into()]))
        {
            for (name, nesting) in written {
                if self.visible(*name, site) && !mentions.iter().any(|(held, _)| held == name) {
                    mentions.push((*name, *nesting));
                }
            }
            for variable in variables {
                if self.visible(variable.0, site) && !read.contains(variable) {
                    read.push(*variable);
                }
            }
        }
        for variable in self.pins_over(segment, class) {
            if !read.contains(&variable) {
                read.push(variable);
                if !mentions.iter().any(|(held, _)| *held == variable.0) {
                    mentions.push((variable.0, Nesting::Bare));
                }
            }
        }
        let answered = if mentions.is_empty() {
            Answered::Constant
        } else {
            let content = self.term(GraphTerm::Path {
                ty: self.types.path_variable(class, name, bound),
                class,
                segment,
                mentions: collect(self.lay, mentions.iter().copied()),
                variables: collect(self.lay, read.iter().copied()),
            });
            let ends = variable.interval();
            let name = self.text.answered_name();
            self.names.push(GraphName {
                address: NameAddress::Path(class),
                kind: NameKind::Type,
                lower: ends.lower,
                upper: ends.upper,
            });
            self.gives(site, (name, content), &mentions);
            self.recipes.insert(name, content);
            Answered::Name(name)
        };
        if let Some(&(_, resolution)) = self.classes.get(&class)
            && matches!(resolution.tree.identity(), crate::scope::Identity::Open(_))
            && paths_of(&self.class_paths, class).any(|(root, _)| {
                !matches!(resolution.tree, Tree::Leaf(Leaf::Bound { binder, within: None, .. }) if binder == root.of)
            })
        {
            (self.rooted).push(((segment, class), variable, resolution.tree));
        }
        self.paths.insert((segment, class), Some(answered));
        Some(answered)
    }

    /// The names what the module of `class` was written to be pinned at is written over, each
    /// beside the variable it is there: they decide only whether a path of the class has a type.
    fn pins_over(
        &mut self,
        segment: Segment,
        class: PathClass,
    ) -> BumpVec<'x, (NameId, NameVariable)> {
        let mut over = BumpVec::new_in(self.scratch);
        let Some(&(entry, resolution)) = self.classes.get(&class) else {
            return over;
        };
        let (types, site) = (self.types, self.closing_site(segment));
        let mut pins: BumpVec<'_, DeclaredType<Parametric>> = BumpVec::new_in(self.scratch);
        let of = (class, &entry, resolution.tree);
        (self.load).each_written_pin(types, self.scratch, of, &mut |pin| pins.push(pin.into()));
        for pin in &pins {
            if let Some((_, variables, _)) = self.written_over(segment, &[*pin]) {
                over.extend((variables.iter()).filter(|(name, _)| self.visible(*name, site)));
            }
        }
        over
    }

    /// How the derived name `ty` mentions each of `held`, the names its operands read: as its rule
    /// takes them, bare where it takes a part of one.
    fn rule_mentions(
        &self,
        ty: Parametric,
        variables: &[(NameId, NameVariable)],
        held: &[(NameId, Nesting)],
    ) -> &'g [(NameId, Nesting)] {
        let mut spelled = BumpVec::with_capacity_in(variables.len(), self.scratch);
        spelled.extend(variables.iter().map(|(_, variable)| *variable));
        let terms = |id| self.load.derived_name(id);
        let found = mentions(self.types, self.scratch, &terms, ty.into(), &spelled);
        let mut by_name: BumpVec<'_, (NameId, Nesting)> = BumpVec::new_in(self.scratch);
        for (name, _) in held {
            let deepest = (found.iter())
                .filter(|(at, _)| variables[*at].0 == *name)
                .map(|(_, how)| *how)
                .max_by_key(|how| depth_rank(*how));
            by_name.extend(deepest.map(|how| (*name, how)));
        }
        collect(self.lay, by_name.iter().copied())
    }
}

/// The site of the graph the unit `unit` of `segment` sits at, `bodies` each owning body's id by
/// segment: an inline body's unit at its own statement ([`GraphFacts::inline`]), or, in an inline
/// body no laid unit runs, at the unit of its encloser that runs it.
fn site_of(
    shapes: &Shapes<'_>,
    bodies: &[Option<BodyId>],
    before: &[(BodyId, u32)],
    inline: &[((Segment, UnitIndex), GraphSite)],
    mut segment: Segment,
    mut unit: UnitIndex,
) -> GraphSite {
    while let ShapeKind::Block | ShapeKind::Module = shapes.shape_at(segment).kind() {
        if let Ok(at) = inline.binary_search_by_key(&(segment, unit), |(held, _)| *held) {
            return inline[at].1;
        }
        let running = (shapes.birth_unit(segment)).expect("an inline body has an encloser");
        (segment, unit) = (running.segment, running.unit);
    }
    let body = bodies[segment.index() as usize].expect("an owning body is laid");
    match unit.run_index() {
        None => GraphSite::Entry(body),
        // After every statement laid before it or an earlier unit.
        Some(index) => {
            let index = index as u32;
            let held = before.partition_point(|at| *at <= (body, index))
                - before.partition_point(|(each, _)| *each < body);
            GraphSite::Statement(body, index + held as u32)
        }
    }
}

/// Gather `name` into `names`, once.
fn push_name(names: &mut BumpVec<'_, NameId>, name: NameId) {
    if !names.contains(&name) {
        names.push(name);
    }
}

/// The candidate the arm `arm` of the selection question `question`, laid out by `layout`, holds,
/// where it holds one, beside what its call passes.
fn arms_candidate<'a>(
    question: &SiteQuestion<'a>,
    layout: Selecting,
    arm: u16,
) -> Option<(&'a Selectable<'a>, Option<Passes<'a>>)> {
    layout.candidate_of(arm)?;
    match question.arms[usize::from(arm)] {
        Payload::Candidate { candidate, passes } => Some((candidate, passes)),
        _ => None,
    }
}

/// Each of `names` that `term` mentions, by index, beside how: **bare** where the term is the name
/// itself or a rule that only takes a part of what it reads, an **alternative** where it is one
/// member of a union the term builds, and **built** everywhere else. A name mentioned more than
/// one way is classed by the deepest: built over bare over alternative. `terms` finds a derived
/// name's term.
pub fn mentions<'x, 'n>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    terms: &dyn Fn(DerivedId) -> Option<DerivedName<'n>>,
    term: DeclaredType<Parametric>,
    names: &[NameVariable],
) -> BumpVec<'x, (usize, Nesting)> {
    let mut found = BumpVec::new_in(scratch);
    let mut note =
        |index: usize, nesting: Nesting| match found.iter_mut().find(|(held, _)| *held == index) {
            Some((_, held)) if depth_rank(nesting) > depth_rank(*held) => *held = nesting,
            Some(_) => {}
            None => found.push((index, nesting)),
        };
    classed(types, scratch, terms, term, names, Nesting::Bare, &mut note);
    found.sort_by_key(|(index, _)| *index);
    found
}

/// The order mentions are classed by: an alternative adds the least.
fn depth_rank(nesting: Nesting) -> u8 {
    match nesting {
        Nesting::Alternative => 0,
        Nesting::Bare => 1,
        Nesting::Built => 2,
    }
}

/// Note each of `names` `ty` mentions, `at` the nesting the position it lies at gives: bare for
/// the term itself or a part-taking rule's operand, built under a type the term builds.
fn classed<'n>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    terms: &dyn Fn(DerivedId) -> Option<DerivedName<'n>>,
    ty: DeclaredType<Parametric>,
    names: &[NameVariable],
    at: Nesting,
    note: &mut dyn FnMut(usize, Nesting),
) {
    let DeclaredType::Type(typed) = ty else {
        return every(types, scratch, terms, ty, names, Nesting::Built, note);
    };
    if types.concrete(typed).is_some() {
        return;
    }
    match types.node(typed) {
        TypeNode::Lexical { level, .. } => {
            if let Some(index) = position_of(names, NameVariable::Level(level)) {
                note(index, at);
            }
        }
        TypeNode::Derived { term, .. } => {
            if let Some(index) = position_of(names, NameVariable::Derived(term)) {
                return note(index, at);
            }
            let Some(name) = terms(term) else {
                return;
            };
            match name.term {
                DerivedTerm::Output { rule, operands, .. } if takes_a_part(rule) => {
                    for operand in operands {
                        classed(types, scratch, terms, *operand, names, at, note);
                    }
                }
                _ => every(types, scratch, terms, ty, names, Nesting::Built, note),
            }
        }
        TypeNode::Union { members } => {
            for member in members.iter() {
                let alternative = match types.node(member) {
                    TypeNode::Lexical { level, .. } => {
                        position_of(names, NameVariable::Level(level))
                    }
                    TypeNode::Derived { term, .. } => {
                        position_of(names, NameVariable::Derived(term))
                    }
                    _ => None,
                };
                match alternative {
                    Some(index) => note(index, Nesting::Alternative),
                    None => classed(types, scratch, terms, member.into(), names, at, note),
                }
            }
        }
        _ => every(types, scratch, terms, ty, names, Nesting::Built, note),
    }
}

/// Note every one of `names` `ty` reads, itself or through a derived name's term, `as` the
/// nesting given: built under a type the term builds, bare where it only decides.
fn every<'n>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    terms: &dyn Fn(DerivedId) -> Option<DerivedName<'n>>,
    ty: DeclaredType<Parametric>,
    names: &[NameVariable],
    nesting: Nesting,
    note: &mut dyn FnMut(usize, Nesting),
) {
    for variable in free_variables(types, scratch, ty).iter() {
        if let Some(index) = NameVariable::of(*variable).and_then(|name| position_of(names, name)) {
            note(index, nesting);
        } else if let Variable::Derived { term, .. } = *variable
            && let Some(name) = terms(term)
        {
            name.term.each_type(&mut |operand| {
                every(types, scratch, terms, operand, names, nesting, note);
            });
        }
    }
}

fn position_of(names: &[NameVariable], name: NameVariable) -> Option<usize> {
    names.iter().position(|held| *held == name)
}

/// The part of a binder's value the path `entry` is read off, where a binder roots it.
fn root_part<'g>(entry: &PathEntry<'g>) -> Option<BinderPart<'g>> {
    let crate::scope::Root::Binder(of) = entry.root else {
        return None;
    };
    let chain = entry.chain;
    Some(BinderPart { of, chain })
}

/// The signature `through` applies, its pins dropped, or the meet of those a meet's parts apply:
/// what an alias of a class is read through, since a pin may name the class itself. The module
/// at its root fits the one as it fits the other, and gives each head parameter one type under
/// both. `None` for any other type.
fn unpinned(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    through: Parametric,
) -> Option<Parametric> {
    Some(match types.node(through) {
        TypeNode::Signature { .. } => through,
        TypeNode::SignatureApply { signature, .. } => signature.into(),
        TypeNode::SignatureMeet { members } => {
            let mut parts = BumpVec::with_capacity_in(members.len(), scratch);
            for part in members.iter() {
                parts.push(unpinned(types, scratch, part)?);
            }
            types.signature_meet(scratch, &parts)
        }
        _ => return None,
    })
}

/// The paths `paths`, sorted by class, lists for `class`, each beside what it is read off.
fn paths_of<'p, 'g>(
    paths: &'p [(PathClass, PathEntry<'g>)],
    class: PathClass,
) -> impl Iterator<Item = (BinderPart<'g>, PathEntry<'g>)> + use<'p, 'g> {
    let from = paths.partition_point(|(held, _)| *held < class);
    (paths[from..].iter())
        .take_while(move |(held, _)| *held == class)
        .filter_map(|(_, entry)| Some((root_part(entry)?, *entry)))
}

/// Whether `rule`'s output is a part of its first operand, never deeper than it: a piece, a member
/// or variant read, a payload, a field read, or a signature's value or type member.
fn takes_a_part(rule: Rule) -> bool {
    matches!(
        rule,
        Rule::Piece(_)
            | Rule::Member(_)
            | Rule::Variant(_)
            | Rule::Payload(_)
            | Rule::FieldAbove(_)
            | Rule::FieldUnder(_)
            | Rule::SignatureValue(_)
            | Rule::PathThrough(_)
            | Rule::Meet
    )
}

/// Whether `tree` holds the leaf of a call only an answer selects among.
fn holds_call(tree: Tree<'_>) -> bool {
    tree.reach(|tree| match tree {
        Tree::Leaf(Leaf::Call { .. }) => Reach::Stop,
        _ => Reach::Enter,
    })
}
