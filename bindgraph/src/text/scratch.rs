//! The scratch text a closed recursion is evaluated in, to narrow its names' bounds
//! ([asked.rs](asked.rs)), laid over only what the evaluation reads.
//!
//! The scratch holds the component's own names with the edges that type them, the calls and
//! questions those hang on, and every name they need, each other name an answered name with no
//! edge, declared at its narrowed bounds where it has some and at its declared ones otherwise, so a
//! recursion through what they mention grows where the text's does. Since such a name is read only
//! at its bounds, what it brings in is what its bounds mention, not what its own edges need: a
//! close costs about what the component reads, not the size of the text.
//!
//! Its names and questions are numbered apart from the text's, in the text's order, so placement
//! is the same. Its terms are the text's own: [`ScratchFacts`] gives each term's mentions as
//! scratch names, and [`ScratchDomain`] and [`Renumbered`] give the domain and the answer function
//! text names, so the embedder never sees a scratch name and needs no door to rename a term.
//! Contents mention only text names, so what the evaluation makes known goes back as it is, the
//! unknown a [`Known::Between`] names renamed.

use std::collections::BTreeSet;

use bumpstorage::Bump;

use super::{AnswersText, EdgeText, NameText, OnText, QuestionText, SourceText, State, Text};
use crate::bound::{Bound, Frozen, Resting};
use crate::domain::{
    Answers, Binding, Bounds, Domain, Doors, End, Facts, Kept, Known, NameAnswer, NameQuestion,
    Nesting, Read, Term,
};
use crate::id::{EdgeId, NameId, QuestionId};

/// What each scratch name and question stands for in the text.
struct Renaming {
    /// Per scratch name, the text's name, ascending.
    names: Vec<NameId>,
    /// Per scratch question, the text's question it copies, ascending.
    questions: Vec<QuestionId>,
}

impl Renaming {
    /// The scratch name for the text's `name`. A name the scratch does not hold is given an id
    /// past its names, which laying refuses.
    fn scratch(&self, name: NameId) -> NameId {
        match self.names.binary_search(&name) {
            Ok(at) => NameId::new(at),
            Err(_) => NameId::new(self.names.len() + name.index()),
        }
    }

    /// The text's name for the scratch `name`.
    fn text(&self, name: NameId) -> NameId {
        self.names[name.index()]
    }

    /// `known` with the unknown it names given its text name.
    fn known<C>(&self, known: Known<C>) -> Known<C> {
        match known {
            Known::Between { name, bounds } => Known::Between {
                name: self.text(name),
                bounds,
            },
            other => other,
        }
    }
}

/// The text's facts as the scratch reads them: each term's mentions are scratch names.
struct ScratchFacts<'a, F> {
    facts: &'a F,
    renaming: &'a Renaming,
}

impl<F> Clone for ScratchFacts<'_, F> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<F> Copy for ScratchFacts<'_, F> {}

impl<F: Facts> Facts for ScratchFacts<'_, F> {
    type Kept = F::Kept;

    fn mentions(&self, term: <F::Kept as Kept>::Term, visit: &mut impl FnMut(NameId, Nesting)) {
        (self.facts).mentions(term, &mut |name, nesting| {
            visit(self.renaming.scratch(name), nesting);
        });
    }

    fn arm(&self, answer: <F::Kept as Kept>::SiteAnswer) -> Option<u32> {
        self.facts.arm(answer)
    }

    fn may_take(
        &self,
        question: QuestionId,
        answer: <F::Kept as Kept>::SiteAnswer,
        arm: u32,
    ) -> bool {
        let question = self.renaming.questions[question.index()];
        self.facts.may_take(question, answer, arm)
    }

    fn settles(
        &self,
        question: <F::Kept as Kept>::NameQuestion,
        answer: <F::Kept as Kept>::NameAnswer,
    ) -> bool {
        self.facts.settles(question, answer)
    }

    fn answer_count(&self, question: <F::Kept as Kept>::NameQuestion) -> u32 {
        self.facts.answer_count(question)
    }

    fn answer_index(
        &self,
        question: <F::Kept as Kept>::NameQuestion,
        answer: <F::Kept as Kept>::NameAnswer,
    ) -> u32 {
        self.facts.answer_index(question, answer)
    }

    fn nth_answer(
        &self,
        question: <F::Kept as Kept>::NameQuestion,
        index: u32,
    ) -> <F::Kept as Kept>::NameAnswer {
        self.facts.nth_answer(question, index)
    }
}

/// The embedder's domain as the scratch reads it: every name it is handed is a text name.
struct ScratchDomain<'a, D: Domain> {
    domain: &'a D,
    facts: ScratchFacts<'a, D::Facts>,
}

impl<'a, D: Domain> Domain for ScratchDomain<'a, D> {
    type Facts = ScratchFacts<'a, D::Facts>;
    type Content = D::Content;

    fn ask(&self, question: NameQuestion<Self>, read: &[Read<Self::Content>]) -> NameAnswer<Self> {
        let renaming = self.facts.renaming;
        let read: Vec<Read<D::Content>> = (read.iter())
            .map(|read| match *read {
                Read::Between { name, bounds } => Read::Between {
                    name: renaming.text(name),
                    bounds,
                },
                content => content,
            })
            .collect();
        self.domain.ask(question, &read)
    }

    /// Reads the binding at only the names `term` mentions, which is all applying reads.
    fn apply(&self, term: Term<Self>, binding: &Binding<Self>) -> Option<Bounds<Self::Content>> {
        let renaming = self.facts.renaming;
        let mut written = Binding::new();
        self.facts.facts.mentions(term, &mut |name, _| {
            if let Some(known) = binding.get(renaming.scratch(name)) {
                written.know(name, renaming.known(known));
            }
        });
        self.domain.apply(term, &written)
    }

    fn union(&self, alternatives: &[Self::Content]) -> Self::Content {
        self.domain.union(alternatives)
    }

    fn meet(&self, left: Self::Content, right: Self::Content) -> Self::Content {
        self.domain.meet(left, right)
    }

    fn under(&self, lower: Self::Content, upper: Self::Content) -> bool {
        self.domain.under(lower, upper)
    }

    fn end(&self, content: Self::Content, end: End) -> Self::Content {
        self.domain.end(content, end)
    }

    fn rigid(&self, name: NameId, bounds: Bounds<Self::Content>) -> Self::Content {
        self.domain.rigid(self.facts.renaming.text(name), bounds)
    }

    fn digest(&self, content: Self::Content) -> u128 {
        self.domain.digest(content)
    }

    fn arrives(&self, name: NameId, content: Self::Content) -> bool {
        self.domain.arrives(self.facts.renaming.text(name), content)
    }

    fn lasts(&self, content: Self::Content) -> bool {
        self.domain.lasts(content)
    }
}

/// The embedder's answer function as the scratch reads it: each scratch question is answered as
/// the text's question it copies, through doors over text names.
struct Renumbered<'a, A> {
    inner: &'a mut A,
    renaming: &'a Renaming,
}

impl<'r, F: Facts, A: Answers<F>> Answers<ScratchFacts<'r, F>> for Renumbered<'_, A> {
    fn answer(
        &mut self,
        question: QuestionId,
        doors: &mut Doors<'_, ScratchFacts<'r, F>>,
    ) -> <F::Kept as Kept>::SiteAnswer {
        let renaming = self.renaming;
        let question = renaming.questions[question.index()];
        let inner = &mut *self.inner;
        doors.renamed(
            question,
            |name| renaming.text(name),
            |doors| inner.answer(question, doors),
        )
    }

    fn entering(&mut self, evaluation: u32, by: Option<(EdgeId, u32)>) {
        self.inner.entering(evaluation, by);
    }
}

impl<K: Kept> Text<K> {
    /// What evaluating `members`, a closed component, with nothing bound makes known of each
    /// member the scratch gives an answered node: nothing where the scratch does not lay.
    pub(super) fn evaluate_closed<D: Domain<Facts: Facts<Kept = K>>>(
        &mut self,
        reading: (&D::Facts, &D, &mut impl Answers<D::Facts>),
        members: &[NameId],
    ) -> Vec<(NameId, Known<D::Content>)> {
        let (facts, domain, answers) = reading;
        let (scratch, renaming) = self.scratch(facts, members);
        #[cfg(feature = "perf")]
        {
            self.built.scratches += 1;
            self.built.scratch_names += scratch.names.len() as u64;
        }
        let facts = ScratchFacts {
            facts,
            renaming: &renaming,
        };
        // The scratch's graph and its instances live only for this evaluation.
        let (laid, working) = (Bump::new(), Bump::new());
        let Ok(graph) = scratch.lay(&facts, &laid, &working, true) else {
            return Vec::new();
        };
        drop(working);
        let domain = ScratchDomain { domain, facts };
        let bump = Bump::new();
        let frozen = Frozen::empty();
        let resting = Resting::new(&bump, None);
        let mut bound = Bound::new(&graph, &facts, &frozen, &bump, None);
        let mut answers = Renumbered {
            inner: answers,
            renaming: &renaming,
        };
        let binding = Binding::new();
        (members.iter())
            .filter_map(|&member| {
                let at = renaming.scratch(member);
                let node = graph.answered_at(at)?;
                let known = bound.content(resting, node, &binding, at, &domain, &mut answers);
                Some((member, renaming.known(known)))
            })
            .collect()
    }

    /// The names a scratch for `members` holds: the members and what they need, and what the
    /// bounds of each other name it holds mention, ascending.
    fn scratch_names(&self, facts: &impl Facts<Kept = K>, members: &[NameId]) -> Vec<NameId> {
        let mut held: BTreeSet<NameId> = members.iter().copied().collect();
        let mut reached: Vec<NameId> = members.to_vec();
        while let Some(name) = reached.pop() {
            let needs = match members.contains(&name) {
                true => self.needs(facts, name),
                false => {
                    let bounds = self.bounds[name.index()].into_iter();
                    let ends = (bounds.chain(self.narrowed[name.index()]))
                        .flat_map(|bounds| [bounds.lower, bounds.upper]);
                    let mut needs = Vec::new();
                    for end in ends {
                        facts.mentions(end, &mut |name, _| {
                            if name.index() < self.names.len() {
                                needs.push(name);
                            }
                        });
                    }
                    needs
                }
            };
            for need in needs {
                if held.insert(need) {
                    reached.push(need);
                }
            }
        }
        held.into_iter().collect()
    }

    /// The scratch text `members` are evaluated in, beside what its names and questions stand for:
    /// every body and statement, the names [`Self::scratch_names`] gives at their bounds, the
    /// members' edges with the calls and questions they hang on, and no onward call.
    fn scratch(&self, facts: &impl Facts<Kept = K>, members: &[NameId]) -> (Text<K>, Renaming) {
        let mut questions: BTreeSet<QuestionId> = BTreeSet::new();
        let mut calls: BTreeSet<EdgeId> = BTreeSet::new();
        let mut typing = Vec::new();
        for member in members {
            for &edge in &self.typing[member.index()] {
                typing.push(edge);
                match self.answers[edge.index()].source {
                    SourceText::Arm { question, .. } => {
                        questions.insert(question);
                    }
                    SourceText::Call { edge: call, .. } => {
                        calls.insert(call);
                        if let OnText::Arm { question, .. } = self.edges[call.index()].on {
                            questions.insert(question);
                        }
                    }
                    SourceText::Site { .. } => {}
                }
            }
        }
        typing.sort_unstable();
        let calls: Vec<EdgeId> = calls.into_iter().collect();
        let renaming = Renaming {
            names: self.scratch_names(facts, members),
            questions: questions.into_iter().collect(),
        };
        let name_at = |name: NameId| renaming.scratch(name);
        let question_at = |question: QuestionId| {
            let at = (renaming.questions)
                .binary_search(&question)
                .expect("a copied question");
            QuestionId::new(at)
        };
        let call_at =
            |call: EdgeId| EdgeId::new(calls.binary_search(&call).expect("a copied call"));
        let names_at = |names: &[NameId]| names.iter().map(|&name| name_at(name)).collect();
        let mut text = Text::new();
        text.bodies = self.bodies.clone();
        for &name in &renaming.names {
            let held = match self.names[name.index()] {
                NameText::Site(site) => NameText::Site(site),
                NameText::Answered | NameText::Pending => NameText::Answered,
            };
            let minted = text.mint(held, State::Eager);
            // A name held for its bounds alone is declared at those it was narrowed to: they stand
            // for its edges, so a recursion through them grows where the text's does.
            let narrowed = self.narrowed[name.index()];
            text.bounds[minted.index()] = narrowed.or(self.bounds[name.index()]);
            text.narrowed[minted.index()] = narrowed;
        }
        for &question in &renaming.questions {
            let copied = &self.questions[question.index()];
            text.on_arms.push(Vec::new());
            text.questions.push(QuestionText {
                site: copied.site,
                reads: Vec::new(),
                arms: copied.arms,
                asks: (copied.asks.iter())
                    .map(|(names, asked)| (names_at(names), *asked))
                    .collect(),
            });
        }
        for &call in &calls {
            let copied = &self.edges[call.index()];
            let on = match copied.on {
                OnText::Arm { question, arm } => OnText::Arm {
                    question: question_at(question),
                    arm,
                },
                OnText::Site(site) => OnText::Site(site),
            };
            text.edges.push(EdgeText {
                on,
                target: copied.target,
                mapping: (copied.mapping.iter())
                    .map(|&(mapped, term)| (name_at(mapped), term))
                    .collect(),
            });
        }
        for edge in typing {
            let AnswersText { name, source } = &self.answers[edge.index()];
            let source = match *source {
                SourceText::Arm {
                    question,
                    arm,
                    content,
                } => SourceText::Arm {
                    question: question_at(question),
                    arm,
                    content,
                },
                SourceText::Call { edge: call, takes } => SourceText::Call {
                    edge: call_at(call),
                    takes: name_at(takes),
                },
                SourceText::Site { site, content } => SourceText::Site { site, content },
            };
            text.answers.push(AnswersText {
                name: name_at(*name),
                source,
            });
        }
        (text, renaming)
    }
}
