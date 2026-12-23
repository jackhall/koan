//! Laying a text into its graph, step by step, returning the first error in step order.
//!
//! 1. A site name at the root's entry is malformed, and (2) so is a kept ask over no name. A
//!    question's reads are the names its asks mention, then those its arms' edges mention.
//! 3. Each call is checked alone: its arm, and its mapped names (bound at its target: the
//!    callee's entry, or an onward call's statement).
//! 4. Each `AnswersName` edge is checked alone: what it types, its arm, that the edges typing one
//!    name hang on different arms of one question, and the name it takes. An answered name no edge
//!    types is its own rigid between its bounds, placed by what they mention.
//! 5. Each name has bounds, over names of the text: a site name's bounds mention no site name its
//!    site does not see, and no name's mention the name itself, through other names' bounds or
//!    not. An answered name whose deciding question, call mapping or term on a site reads the name
//!    itself, directly or through other answered names, is malformed. A cycle through what a
//!    callee returns is no such read: it is a knot, which evaluation resolves.
//! 6. **Bases**, a fixpoint over sets of site names that only grow: a site name's base is itself;
//!    an answered name's is the union over its edges of its question's reads' bases (on an arm),
//!    its call's inputs' bases, and its term's mentions' bases (on a site): its **edge base**.
//!    A part of the fixpoint is recomputed only when a set it reads grows, so its cost is linear
//!    in the text whatever order the text was written in.
//!    Every name's base holds the bases of what its bounds mention too. A call's inputs are
//!    its mentions, its question's reads, each site name its callee **captures** that the call's
//!    site sees, what the bounds of the names it binds mention, bound before its target and
//!    seen at its site, and the base of each name taken through it from outside its callee, which
//!    is no read of the callee's body. A body captures the site names bound outside it in the
//!    base of a name some reader inside it waits on, an edge reading the bounds of the name it
//!    types.
//! 7. Every base a name's bounds mention is bound no later than the name, an answered name they
//!    mention strictly earlier, so bounds move no placement: an answered name is measured from the
//!    latest site of its edge base. Every base a question reads, or a call or a term on a site
//!    mentions, is visible at its site.
//! 8. The captures order each inner entry among its encloser's statements.
//! 9. Every entry is a `BindingNode`, and so is every statement in some reader's base, a term on
//!    a site and an answered name's bounds among the readers.
//! 10. A question's owner, a call's owner and an answered name's node are each the latest site
//!     in the relevant base, or the root's entry where it is empty.
//! 11. A name is read with every name its bounds mention, directly or through others' bounds, and
//!     a call with what the bounds of the names it binds mention, as its inputs take them.
//!     Each body's inherited names, a fixpoint that recomputes a call only when what its callee
//!     inherits grows; a name taken through a call from outside its callee is that call's alone,
//!     so no other call into the callee passes it; each node's relevant names and borrowed
//!     questions. Then each **onward call**, the latest target first: it passes its mentions and
//!     each name its target reads that is bound before the target, and is owned at the latest of
//!     those, strictly before its target. One whose target is no node is dropped; one owned at
//!     its own target, or binding a statement another binds, is malformed. Last, what each name
//!     typed through a call reads where it takes off what the call passes: the call's mentions
//!     and the taken name, with what their bounds and the mapped names' bounds mention, among
//!     what the call passes.
//! 12. Each edge is filed on its arm, its call or its node.
//! 13. [`grows`] refuses a closed walk that builds a name over itself; an onward call's mapping
//!     draws arcs into the names it maps, as a term on a site does, and a name's bounds draw one
//!     into the name from each name they mention. Each statement node's chain
//!     of onward calls from its body's entry, or from before it, is recorded for taking.
//! 14. The text components ([`needs`](super::needs)): where a knot can form, the strongly
//!     connected components of the arcs of need that hold a cycle.
//! 15. Each node's handle takes one field per distinct ask its owned questions declare, in
//!     `QuestionId` then declaration order, an ask told also by which of its names lie in the
//!     question's own text component, then one bit per owned question: set, it has no answer.
//!
//! The graph is laid in the bump the embedder lends only past step 13, the last that refuses a
//! text, so a refused text leaves nothing there. Until then each working set lies in the scratch
//! bump: laid whole at a known length, grown at its end only as a [`Lists`], or counted before it
//! is filled as an [`Index`]. Kept on the heap are the sets that grow in place: the fixpoints'
//! sorted name sets (bases, edge bases, inputs, captures, inherited, relevant and passed names,
//! and the bases read off them), [`grows`]' arcs into each name and the searches watching them,
//! each node's follows, which an onward call inserts into, and each node's map of asks to fields.
//!
//! See [the crate's README](../../README.md#order-and-ownership).

use std::collections::HashMap;

use bumpstorage::{Bump, BumpVec, Sorted};

use super::grows::{self, Arc, Through};
use super::lists::{Index, Lists, laid_from, lay_lists, lay_runs};
use super::worklist::Worklist;
use super::{
    AnswerBranch, Answered, AnswersName, Ask, BindingNode, BindsAfter, Chains, Edge, Field, Graph,
    LayError, On, OpenCaller, PassesName, SiteQuestion, Source,
};
use crate::domain::{Bounds, Facts, Kept, Nesting};
use crate::id::{AnswersId, BodyId, EdgeId, NameId, NodeId, QuestionId, Site};
use crate::text::{AnswersText, EdgeText, Malformed, NameText, OnText, SourceText, Text};

/// A set of names, sorted and without repeats.
type Names = Vec<NameId>;

/// Adds `name` to `into`; whether it was new.
fn insert(into: &mut Names, name: NameId) -> bool {
    match into.binary_search(&name) {
        Ok(_) => false,
        Err(at) => {
            into.insert(at, name);
            true
        }
    }
}

/// Adds every name of `from` to `into`; whether any was new.
fn union_into(into: &mut Names, from: &[NameId]) -> bool {
    let mut changed = false;
    for &name in from {
        changed |= insert(into, name);
    }
    changed
}

/// The union of the bases of `reads`.
fn reads_base(base: &[Names], reads: impl IntoIterator<Item = NameId>) -> Names {
    let mut set = Names::new();
    for read in reads {
        union_into(&mut set, &base[read.index()]);
    }
    set
}

/// Whether `name` is bound in `body` or a body inside it, by its base: a name lies wherever the
/// latest site of its base does, and every site of a base lies on one chain.
fn based_in(
    chains: &Chains,
    base: &[Names],
    site_of: impl Fn(NameId) -> Site,
    body: BodyId,
    name: NameId,
) -> bool {
    (base[name.index()].iter()).any(|&held| chains.within(body, site_of(held).body()))
}

/// Adds to `body`'s set, and to each encloser's, each of `names` bound outside that body.
fn mark_outside(
    chains: &Chains,
    sets: &mut [Names],
    site_of: impl Fn(NameId) -> Site,
    body: BodyId,
    names: &[NameId],
) -> bool {
    let mut changed = false;
    let mut at = Some(body);
    while let Some(ancestor) = at {
        for &name in names {
            if !chains.within(ancestor, site_of(name).body()) {
                changed |= insert(&mut sets[ancestor.index()], name);
            }
        }
        at = chains.encloser[ancestor.index()];
    }
    changed
}

/// Adds to `question`'s reads each name `mentioned`, a term's mentions on one of its arms in
/// `edge`, holds. A name of no text is visible nowhere.
fn read_mentions<K: Kept>(
    questions: &mut [crate::text::QuestionText<K>],
    names: usize,
    question: QuestionId,
    mentioned: &[(NameId, Nesting)],
    edge: Edge,
) -> Result<(), LayError> {
    for &(name, _) in mentioned {
        if name.index() >= names {
            return Err(Malformed::MentionsOffChain { edge, name }.into());
        }
        let reads = &mut questions[question.index()].reads;
        if !reads.contains(&name) {
            reads.push(name);
        }
    }
    Ok(())
}

/// Every term's mentions, as the lay asks the facts for them once: one list per mapped term of
/// each call, in call then mapping order, so a call's lists run end to end.
struct CallMentions<'s> {
    lists: Lists<'s, (NameId, Nesting)>,
    /// Per call, its first list; after the last call, the number of lists.
    firsts: &'s [usize],
}

impl CallMentions<'_> {
    /// Everything `call`'s mapped terms mention, term by term.
    fn all(&self, call: usize) -> &[(NameId, Nesting)] {
        self.lists.span(self.firsts[call]..self.firsts[call + 1])
    }

    /// What each of `call`'s mapped terms mentions, in mapping order.
    fn mapped(&self, call: usize) -> impl Iterator<Item = &[(NameId, Nesting)]> + Clone {
        (self.firsts[call]..self.firsts[call + 1]).map(|list| self.lists.get(list))
    }

    /// What `call`'s mapped term at `at` mentions.
    fn at(&self, call: usize, at: usize) -> &[(NameId, Nesting)] {
        self.lists.get(self.firsts[call] + at)
    }
}

/// Writes `term`'s mentions into `lists`, then closes the list.
fn mentions_into<F: Facts>(
    facts: &F,
    lists: &mut Lists<'_, (NameId, Nesting)>,
    terms: impl IntoIterator<Item = <F::Kept as Kept>::Term>,
) {
    for term in terms {
        facts.mentions(term, &mut |name, nesting| lists.push((name, nesting)));
    }
    lists.close();
}

impl<K: Kept> Text<K> {
    /// Finishes the text into its graph: checks the description, computes each question's reads
    /// and each name's base, orders the sites, picks each question's and call's owner, binds each
    /// answered name, files the edges, fixes each node's handle fields, refuses a recursion that
    /// grows, and finds where a knot can form. Reads no binding.
    ///
    /// The graph is laid in `graph`, which it borrows; the lay's working sets go in `scratch`,
    /// which nothing holds once it returns. A refused text lays nothing in `graph`.
    ///
    /// # Panics
    ///
    /// Where a name [`Text::later`] minted is not described: [`Text::finish_described`]
    /// describes each first.
    pub fn finish<'g, F: Facts<Kept = K>>(
        self,
        facts: &F,
        graph: &'g Bump,
        scratch: &Bump,
    ) -> Result<Graph<'g, K>, LayError> {
        if let Some(index) = (self.names.iter()).position(|name| *name == NameText::Pending) {
            panic!("{:?} is not described", NameId::new(index));
        }
        self.lay(facts, graph, scratch, false)
    }

    /// Lays the graph in `bump`, as [`Text::finish`] does. `partial`, for a scratch text, lays a
    /// name declared no bounds, which nothing may read.
    pub(crate) fn lay<'g, F: Facts<Kept = K>>(
        self,
        facts: &F,
        bump: &'g Bump,
        scratch: &Bump,
        partial: bool,
    ) -> Result<Graph<'g, K>, LayError> {
        let Text {
            bodies,
            names: name_texts,
            bounds,
            narrowed,
            mut questions,
            edges,
            answers,
            closes,
            ..
        } = self;
        let root = BodyId::new(0);
        // Nothing is laid in `bump` until the text is known to lay: until then each set lies in
        // `scratch`.
        let encloser: &[Option<BodyId>] =
            scratch.alloc_slice_fill_iter(bodies.iter().map(|body| body.encloser));
        let depth: &mut [u32] = scratch.alloc_slice_fill_copy(bodies.len(), 0);
        for (body, up) in encloser.iter().enumerate() {
            // A body is made after its encloser, so the encloser's depth is already known.
            if let Some(up) = up {
                depth[body] = depth[up.index()] + 1;
            }
        }
        let depth: &[u32] = depth;
        // Nothing reads the captures before step 8 lays them.
        let chains = Chains {
            encloser,
            depth,
            captured_upto: scratch.alloc_slice_fill_copy(bodies.len(), None),
        };
        let site_name = |name: NameId| match name_texts.get(name.index()) {
            Some(NameText::Site(site)) => Some(*site),
            _ => None,
        };

        // What each term mentions, asked of the facts once: each call's mapped terms, each
        // `AnswersName` edge's content on an arm or a site, and each name's bounds.
        let mentions = {
            let mut lists = Lists::new(scratch);
            for edge in &edges {
                for (_, term) in &edge.mapping {
                    mentions_into(facts, &mut lists, [*term]);
                }
            }
            let mut first = 0;
            let firsts = scratch.alloc_slice_fill_with(edges.len() + 1, |index| {
                if index > 0 {
                    first += edges[index - 1].mapping.len();
                }
                first
            });
            CallMentions { lists, firsts }
        };
        let mut content_mentions = Lists::new(scratch);
        for answer in &answers {
            let content = match &answer.source {
                SourceText::Arm { content, .. } | SourceText::Site { content, .. } => {
                    Some(*content)
                }
                SourceText::Call { .. } => None,
            };
            mentions_into(facts, &mut content_mentions, content);
        }

        // 1 and 2.
        for (index, name) in name_texts.iter().enumerate() {
            if *name == NameText::Site(Site::Entry(root)) {
                let name = NameId::new(index);
                return Err(Malformed::RootBindsName { name }.into());
            }
        }
        for (index, question) in questions.iter_mut().enumerate() {
            for (names, _) in &question.asks {
                if names.is_empty() {
                    let question = QuestionId::new(index);
                    return Err(Malformed::AsksNoName { question }.into());
                }
                for &name in names {
                    if !question.reads.contains(&name) {
                        question.reads.push(name);
                    }
                }
            }
        }
        // A question's reads: the names its asks mention, then those its arms' edges mention.
        for (index, edge_text) in edges.iter().enumerate() {
            if let OnText::Arm { question, .. } = edge_text.on {
                let edge = Edge::Passes(EdgeId::new(index));
                for mentioned in mentions.mapped(index) {
                    read_mentions(&mut questions, name_texts.len(), question, mentioned, edge)?;
                }
            }
        }
        for (index, answer) in answers.iter().enumerate() {
            if let SourceText::Arm { question, .. } = answer.source {
                let edge = Edge::Answers(AnswersId::new(index));
                let mentioned = content_mentions.get(index);
                read_mentions(&mut questions, name_texts.len(), question, mentioned, edge)?;
            }
        }

        // 3. Calls alone. Each mapped term's mentions are kept for the bases and the arcs.
        for (index, edge_text) in edges.iter().enumerate() {
            let edge = EdgeId::new(index);
            let on_arm = match edge_text.on {
                OnText::Arm { question, arm } => {
                    let question = &questions[question.index()];
                    if arm >= question.arms {
                        let edge = Edge::Passes(edge);
                        return Err(Malformed::ArmOutOfRange { edge }.into());
                    }
                    true
                }
                OnText::Site(_) => false,
            };
            for (at, (name, _)) in edge_text.mapping.iter().enumerate() {
                let name = *name;
                let target = edge_text.target;
                if site_name(name) != Some(target) {
                    return Err(Malformed::MapsUnboundName { edge, name }.into());
                }
                if edge_text.mapping[..at]
                    .iter()
                    .any(|(earlier, _)| *earlier == name)
                {
                    return Err(Malformed::MapsNameTwice { edge, name }.into());
                }
                // A name of no text is visible nowhere; one on an arm is among its question's reads.
                for &(name, _) in mentions.at(index, at) {
                    if !on_arm && name.index() >= name_texts.len() {
                        let edge = Edge::Passes(edge);
                        return Err(Malformed::MentionsOffChain { edge, name }.into());
                    }
                }
            }
        }

        // 4. `AnswersName` edges alone. Each term on a site's names, sorted.
        let mut site_names = Lists::new(scratch);
        for (answer, mentioned) in answers.iter().zip(content_mentions.iter()) {
            if let SourceText::Site { .. } = answer.source {
                mentioned
                    .iter()
                    .for_each(|&(name, _)| site_names.push(name));
            }
            site_names.close_set();
        }
        let hang = |answer: &AnswersText<K>| match answer.source {
            SourceText::Arm { question, arm, .. } => Some((question, arm)),
            SourceText::Call { edge, .. } => match edges[edge.index()].on {
                OnText::Arm { question, arm } => Some((question, arm)),
                OnText::Site(_) => None,
            },
            SourceText::Site { .. } => None,
        };
        // Each name's `AnswersName` edges, in `AnswersId` order.
        let typed = (answers.iter().enumerate())
            .map(|(index, answer)| (answer.name.index(), AnswersId::new(index)));
        let typed = Index::new(scratch, name_texts.len(), typed);
        for (index, answer) in answers.iter().enumerate() {
            let edge = AnswersId::new(index);
            let name = answer.name;
            if site_name(name).is_some() {
                return Err(Malformed::AnswersSiteName { edge, name }.into());
            }
            if let SourceText::Arm { question, arm, .. } = &answer.source
                && *arm >= questions[question.index()].arms
            {
                let edge = Edge::Answers(edge);
                return Err(Malformed::ArmOutOfRange { edge }.into());
            }
            // A name of no text is visible nowhere.
            if let Some(&name) =
                (site_names.get(index).iter()).find(|name| name.index() >= name_texts.len())
            {
                let edge = Edge::Answers(edge);
                return Err(Malformed::MentionsOffChain { edge, name }.into());
            }
            let here = hang(answer);
            let earlier = typed.get(name.index()).iter();
            for earlier in earlier.take_while(|earlier| earlier.index() < index) {
                let earlier = &answers[earlier.index()];
                let apart = matches!(
                    (here, hang(earlier)),
                    (Some((question, arm)), Some((other, other_arm)))
                        if question == other && arm != other_arm
                );
                if !apart {
                    return Err(Malformed::AnswersNameTwice { edge, name }.into());
                }
            }
        }
        for (index, answer) in answers.iter().enumerate() {
            if let SourceText::Call { edge, takes } = answer.source
                && let Some(site) = site_name(takes)
            {
                let callee = edges[edge.index()].callee();
                if site.body() != callee && !chains.visible(site, Site::Entry(callee)) {
                    let edge = AnswersId::new(index);
                    return Err(Malformed::TakesOffCallee { edge, name: takes }.into());
                }
            }
        }
        let deciding: &[Option<QuestionId>] =
            scratch.alloc_slice_fill_iter((0..name_texts.len()).map(|name| {
                let first = typed.get(name).first()?;
                hang(&answers[first.index()]).map(|(question, _)| question)
            }));

        // 5. Bounds alone: each name has them, over names visible at a site name's site, and none
        // bounds itself.
        if let Some(index) = bounds.iter().position(Option::is_none)
            && !partial
        {
            let name = NameId::new(index);
            return Err(Malformed::Unbounded { name }.into());
        }
        let declared: &[Option<Bounds<K::Term>>] = &bounds;
        let mut bound_mentions = Lists::new(scratch);
        for bounds in declared {
            let ends = bounds
                .iter()
                .flat_map(|bounds| [bounds.lower, bounds.upper]);
            mentions_into(facts, &mut bound_mentions, ends);
        }
        for (index, mentioned) in bound_mentions.iter().enumerate() {
            let bounded = NameId::new(index);
            let at = site_name(bounded);
            for &(name, _) in mentioned {
                let off = name.index() >= name_texts.len()
                    || matches!((site_name(name), at), (Some(name), Some(at)) if !chains.visible(name, at));
                if off {
                    let edge = Edge::Bound(bounded);
                    return Err(Malformed::MentionsOffChain { edge, name }.into());
                }
            }
        }
        // An arc from each mentioned name to the name it bounds.
        let bounding = (bound_mentions.iter().enumerate()).flat_map(|(index, mentioned)| {
            mentioned.iter().map(move |(name, _)| (name.index(), index))
        });
        let bounding = Index::new(scratch, name_texts.len(), bounding);
        // Components are numbered so that each comes after every one with an arc into it.
        let bound_order = grows::components(scratch, name_texts.len(), |name| bounding.get(name));
        let members: &mut [usize] = scratch.alloc_slice_fill_copy(name_texts.len(), 0);
        for &member in bound_order {
            members[member] += 1;
        }
        for index in 0..name_texts.len() {
            if members[bound_order[index]] > 1 || bounding.get(index).contains(&index) {
                let name = NameId::new(index);
                return Err(Malformed::BoundsItself { name }.into());
            }
        }

        // Own reads: a cycle among the answered names each answered name reads directly.
        let mut direct = BumpVec::new_in(scratch);
        for (index, answer) in answers.iter().enumerate() {
            let asked = hang(answer).map(|(question, _)| &questions[question.index()].reads[..]);
            let called = match answer.source {
                SourceText::Call { edge, .. } => mentions.all(edge.index()),
                SourceText::Arm { .. } | SourceText::Site { .. } => &[],
            };
            let reads = (asked.unwrap_or(&[]).iter().copied())
                .chain(called.iter().map(|(name, _)| *name))
                .chain(site_names.get(index).iter().copied());
            for read in reads {
                if site_name(read).is_none() {
                    direct.push((read.index(), answer.name.index()));
                }
            }
        }
        let direct = Index::new(scratch, name_texts.len(), direct.iter().copied());
        let component = grows::components(scratch, name_texts.len(), |name| direct.get(name));
        let size: &mut [usize] = scratch.alloc_slice_fill_copy(name_texts.len(), 0);
        for &member in component {
            size[member] += 1;
        }
        for name in 0..name_texts.len() {
            if size[component[name]] > 1 || direct.get(name).contains(&name) {
                let name = NameId::new(name);
                return Err(Malformed::AnswersOwnRead { name }.into());
            }
        }

        // Adds to `names` every name their bounds mention, and those names' bounds.
        let with_bounds = |names: &mut Names| {
            let mut pending: Vec<NameId> = names.clone();
            while let Some(name) = pending.pop() {
                for &(mentioned, _) in bound_mentions.get(name.index()) {
                    if insert(names, mentioned) {
                        pending.push(mentioned);
                    }
                }
            }
        };

        // 6. Bases, the calls' inputs and the bodies' captures, together to a fixpoint.
        let site_of = |name: NameId| site_name(name).expect("a base holds only site names");
        let call_site = |edge: &EdgeText<K>| match edge.on {
            OnText::Arm { question, .. } => questions[question.index()].site,
            OnText::Site(site) => site,
        };
        let mut base: Vec<Names> = (0..name_texts.len())
            .map(|index| {
                let name = NameId::new(index);
                site_name(name).map_or_else(Vec::new, |_| vec![name])
            })
            .collect();
        // Where an `AnswersName` edge is written.
        let edge_body = |answer: &AnswersText<K>| match answer.source {
            SourceText::Arm { question, .. } => questions[question.index()].site.body(),
            SourceText::Call { edge, .. } => call_site(&edges[edge.index()]).body(),
            SourceText::Site { site, .. } => site.body(),
        };
        let mut edge_base: Vec<Names> = vec![Names::new(); name_texts.len()];
        let edgeless =
            |index: usize| name_texts[index] == NameText::Answered && typed.get(index).is_empty();
        let bounds_base = |base: &[Names], name: usize| {
            let mut set = Names::new();
            for (mentioned, _) in bound_mentions.get(name) {
                union_into(&mut set, &base[mentioned.index()]);
            }
            set
        };
        let mut inputs: Vec<Names> = vec![Names::new(); edges.len()];
        let mut captured: Vec<Names> = vec![Names::new(); bodies.len()];
        // The fixpoint's parts, by index: each call's inputs, each `AnswersName` edge, each
        // name's bounds, each question's reads. A part is recomputed only when a base or a
        // capture it reads grows, so a base travels a chain of calls in one visit per link,
        // whatever order the text was written in.
        let (calls, typings, named) = (edges.len(), answers.len(), name_texts.len());
        let typing_part = |answer: usize| calls + answer;
        let bounds_part = |name: usize| calls + typings + name;
        let reads_part = |question: usize| calls + typings + named + question;
        // Per name, the parts that read its base; per body, the calls that read its captures;
        // per call, the edges typed through it.
        let mut readers = BumpVec::new_in(scratch);
        for (index, edge) in edges.iter().enumerate() {
            for &(name, _) in mentions.all(index) {
                readers.push((name.index(), index));
            }
            if let OnText::Arm { question, .. } = edge.on {
                for read in &questions[question.index()].reads {
                    readers.push((read.index(), index));
                }
            }
            for &(mapped, _) in &edge.mapping {
                for &(name, _) in bound_mentions.get(mapped.index()) {
                    readers.push((name.index(), index));
                }
            }
        }
        for (index, answer) in answers.iter().enumerate() {
            let read: &[NameId] = match &answer.source {
                SourceText::Arm { question, .. } => &questions[question.index()].reads,
                SourceText::Call { edge, takes } => {
                    // A take from outside the callee is its own call's input.
                    readers.push((takes.index(), edge.index()));
                    std::slice::from_ref(takes)
                }
                SourceText::Site { .. } => site_names.get(index),
            };
            for read in read {
                readers.push((read.index(), typing_part(index)));
            }
        }
        for (index, mentioned) in bound_mentions.iter().enumerate() {
            for &(name, _) in mentioned {
                readers.push((name.index(), bounds_part(index)));
            }
        }
        for (index, question) in questions.iter().enumerate() {
            for read in &question.reads {
                readers.push((read.index(), reads_part(index)));
            }
        }
        let readers = Index::new(scratch, named, readers.iter().copied());
        let callers = (edges.iter().enumerate())
            .filter(|(_, edge)| edge.onward().is_none())
            .map(|(index, edge)| (edge.callee().index(), index));
        let callers = Index::new(scratch, bodies.len(), callers);
        let through =
            (answers.iter().enumerate()).filter_map(|(index, answer)| match answer.source {
                SourceText::Call { edge, .. } => Some((edge.index(), typing_part(index))),
                SourceText::Arm { .. } | SourceText::Site { .. } => None,
            });
        let through = Index::new(scratch, calls, through);
        // Per call, the names taken through it.
        let call_takes = (answers.iter()).filter_map(|answer| match answer.source {
            SourceText::Call { edge, takes } => Some((edge.index(), takes)),
            SourceText::Arm { .. } | SourceText::Site { .. } => None,
        });
        let call_takes = Index::new(scratch, calls, call_takes);
        let mut work = Worklist::new(scratch, calls + typings + named + questions.len());
        #[cfg(feature = "perf")]
        let mut recomputed: u64 = 0;
        while let Some(part) = work.next() {
            #[cfg(feature = "perf")]
            {
                recomputed += 1;
            }
            if part < calls {
                let (index, edge) = (part, &edges[part]);
                let mentioned = mentions.all(index).iter().map(|(name, _)| *name);
                let mut set = reads_base(&base, mentioned);
                if let OnText::Arm { question, .. } = edge.on {
                    union_into(
                        &mut set,
                        &reads_base(&base, questions[question.index()].reads.iter().copied()),
                    );
                }
                let at = call_site(edge);
                if edge.onward().is_none() {
                    for &name in &captured[edge.callee().index()] {
                        if chains.visible(site_of(name), at) {
                            insert(&mut set, name);
                        }
                    }
                    // What a name taken from outside the callee is based on, which no other
                    // call into the callee reads.
                    for &takes in call_takes.get(index) {
                        if based_in(&chains, &base, site_of, edge.callee(), takes) {
                            continue;
                        }
                        for &name in &base[takes.index()] {
                            if chains.visible(site_of(name), at) {
                                insert(&mut set, name);
                            }
                        }
                    }
                }
                // What the bounds of the names it binds mention, bound before its target.
                for &(mapped, _) in &edge.mapping {
                    for &name in &bounds_base(&base, mapped.index()) {
                        if site_of(name) != edge.target && chains.visible(site_of(name), at) {
                            insert(&mut set, name);
                        }
                    }
                }
                if union_into(&mut inputs[index], &set) {
                    let body = at.body();
                    if mark_outside(&chains, &mut captured, site_of, body, &inputs[index]) {
                        work.wake_calls_into(&chains, &callers, body);
                    }
                    work.wake(through.get(index));
                }
            } else if part < calls + typings {
                let index = part - calls;
                let answer = &answers[index];
                let set = match &answer.source {
                    SourceText::Arm { question, .. } => {
                        reads_base(&base, questions[question.index()].reads.iter().copied())
                    }
                    SourceText::Call { edge, .. } => inputs[edge.index()].clone(),
                    SourceText::Site { .. } => {
                        reads_base(&base, site_names.get(index).iter().copied())
                    }
                };
                let name = answer.name.index();
                union_into(&mut edge_base[name], &set);
                if union_into(&mut base[name], &set) {
                    work.wake(readers.get(name));
                }
                let (body, set) = match answer.source {
                    SourceText::Site { site, .. } => (site.body(), &set),
                    // The callee's body reads only a name it binds; one bound outside it is
                    // based on no site inside it.
                    SourceText::Call { edge, takes } => {
                        let callee = edges[edge.index()].callee();
                        if !based_in(&chains, &base, site_of, callee, takes) {
                            continue;
                        }
                        (callee, &base[takes.index()])
                    }
                    SourceText::Arm { .. } => continue,
                };
                if mark_outside(&chains, &mut captured, site_of, body, set) {
                    work.wake_calls_into(&chains, &callers, body);
                }
            } else if part < calls + typings + named {
                let index = part - calls - typings;
                if bound_mentions.get(index).is_empty() {
                    continue;
                }
                let set = bounds_base(&base, index);
                if union_into(&mut base[index], &set) {
                    work.wake(readers.get(index));
                }
                let bodies =
                    (typed.get(index).iter()).map(|answer| edge_body(&answers[answer.index()]));
                // An answered name with no edge is placed by its bounds alone, and reads them
                // where the deepest of them is bound.
                let mut deepest = None;
                if edgeless(index) {
                    union_into(&mut edge_base[index], &set);
                    deepest = (set.iter())
                        .max_by_key(|&&name| chains.depth[site_of(name).body().index()])
                        .map(|&deepest| site_of(deepest).body());
                }
                for body in bodies.chain(deepest) {
                    if mark_outside(&chains, &mut captured, site_of, body, &set) {
                        work.wake_calls_into(&chains, &callers, body);
                    }
                }
            } else {
                let question = &questions[part - calls - typings - named];
                let set = reads_base(&base, question.reads.iter().copied());
                let body = question.site.body();
                if mark_outside(&chains, &mut captured, site_of, body, &set) {
                    work.wake_calls_into(&chains, &callers, body);
                }
            }
        }

        // 7. Every base a name's bounds mention is bound no later than the name, then the
        // visibility of every base a question reads, or a call or a term on a site mentions.
        let site_bound = |name: NameId| {
            let edges = edge_base[name.index()].iter().map(|&name| site_of(name));
            site_name(name)
                .or_else(|| chains.latest(edges))
                .unwrap_or(Site::Entry(root))
        };
        for (index, mentioned) in bound_mentions.iter().enumerate() {
            let bounded = NameId::new(index);
            for &(name, _) in mentioned {
                let at = site_bound(bounded);
                // An answered name with no edge, its content its bounds, may read one bound
                // where it is, at that one's declared bounds.
                let late = (base[name.index()].iter())
                    .any(|&bound| !chains.visible(site_of(bound), at))
                    || (site_name(name).is_none() && site_bound(name) == at && !edgeless(index));
                if late {
                    let edge = Edge::Bound(bounded);
                    return Err(Malformed::MentionsOffChain { edge, name }.into());
                }
            }
        }
        for (index, question) in questions.iter().enumerate() {
            for &name in &question.reads {
                if base[name.index()]
                    .iter()
                    .any(|&bound| !chains.visible(site_of(bound), question.site))
                {
                    let question = QuestionId::new(index);
                    return Err(Malformed::ReadOffChain { question, name }.into());
                }
            }
        }
        for (index, edge) in edges.iter().enumerate() {
            if let OnText::Site(at) = edge.on {
                for &(name, _) in mentions.all(index) {
                    if base[name.index()]
                        .iter()
                        .any(|&bound| !chains.visible(site_of(bound), at))
                    {
                        let edge = Edge::Passes(EdgeId::new(index));
                        return Err(Malformed::MentionsOffChain { edge, name }.into());
                    }
                }
            }
        }
        for (index, answer) in answers.iter().enumerate() {
            if let SourceText::Site { site: at, .. } = answer.source {
                for &name in site_names.get(index) {
                    if base[name.index()]
                        .iter()
                        .any(|&bound| !chains.visible(site_of(bound), at))
                    {
                        let edge = Edge::Answers(AnswersId::new(index));
                        return Err(Malformed::MentionsOffChain { edge, name }.into());
                    }
                }
            }
        }

        // 8. Each inner body's latest captured statement of its encloser.
        let captured_upto: &[Option<u32>] =
            scratch.alloc_slice_fill_iter(captured.iter().enumerate().map(|(body, captured)| {
                let up = chains.encloser[body]?;
                (captured.iter())
                    .filter_map(|&name| match site_of(name) {
                        Site::Statement(at, index) if at == up => Some(index),
                        _ => None,
                    })
                    .max()
            }));
        let chains = Chains {
            encloser,
            depth,
            captured_upto,
        };

        // 9. Every entry is a node, then every statement in some reader's base, in (body, index)
        // order.
        let question_bases: Vec<Names> = questions
            .iter()
            .map(|question| reads_base(&base, question.reads.iter().copied()))
            .collect();
        let takes_bases = answers.iter().filter_map(|answer| match answer.source {
            SourceText::Call { takes, .. } => Some(&base[takes.index()]),
            SourceText::Arm { .. } | SourceText::Site { .. } => None,
        });
        // A term on a site is a reader: its name is placed at the latest site of its base.
        let site_bases = (answers.iter())
            .filter(|answer| matches!(answer.source, SourceText::Site { .. }))
            .map(|answer| &base[answer.name.index()]);
        // So are an answered name's bounds, wherever nothing reads the name itself.
        let bounds_bases: Vec<Names> = (answers.iter())
            .map(|answer| bounds_base(&base, answer.name.index()))
            .collect();
        let edgeless_bases = (0..name_texts.len())
            .filter(|&index| edgeless(index))
            .map(|index| &edge_base[index]);
        let mut statement_sites: BumpVec<'_, Site> = BumpVec::new_in(scratch);
        statement_sites.extend(
            (question_bases.iter().chain(&inputs))
                .chain(takes_bases)
                .chain(site_bases)
                .chain(&bounds_bases)
                .chain(edgeless_bases)
                .flatten()
                .map(|&name| site_of(name))
                .filter(|site| matches!(site, Site::Statement(..))),
        );
        statement_sites.sort_unstable_by_key(|site| (site.body(), site.rank()));
        statement_sites.dedup();
        let entries = (0..bodies.len()).map(|body| Site::Entry(BodyId::new(body)));
        let sites: &[Site] = laid_from(
            scratch,
            bodies.len() + statement_sites.len(),
            entries.chain(statement_sites.iter().copied()),
        );
        // A body's statement nodes, in index order: a site finds its node through its body's.
        let statements: &[Sorted<'_, (u32, NodeId)>] = {
            let by_body = (sites.iter().enumerate()).filter_map(|(index, site)| match *site {
                Site::Statement(body, statement) => {
                    Some((body.index(), (statement, NodeId::new(index))))
                }
                Site::Entry(_) => None,
            });
            let by_body = Index::new(scratch, bodies.len(), by_body);
            let by_body = (0..bodies.len()).map(|body| Sorted::new(by_body.get(body)));
            scratch.alloc_slice_fill_iter(by_body)
        };
        let node_at = |site: Site| super::node_at(statements, site);
        let entry = |body: BodyId| NodeId::new(body.index());
        // The latest statement node of `body` at or before `upto`, else `body`'s entry.
        let latest = |body: BodyId, upto: Option<u32>| {
            let before = upto.map_or(&[][..], |upto| statements[body.index()].upto(upto));
            before.last().map_or(entry(body), |&(_, node)| node)
        };
        let binds_after: &[Option<BindsAfter>] =
            scratch.alloc_slice_fill_iter(sites.iter().map(|&site| {
                let earlier = match site {
                    Site::Entry(body) => chains.encloser[body.index()]
                        .map(|up| latest(up, chains.captured_upto[body.index()])),
                    Site::Statement(body, 0) => Some(entry(body)),
                    Site::Statement(body, index) => Some(latest(body, Some(index - 1))),
                };
                earlier.map(|earlier| BindsAfter { earlier })
            }));
        let node_names = (name_texts.iter().enumerate()).filter_map(|(index, name)| match name {
            NameText::Site(site) => Some((node_at(*site)?.index(), NameId::new(index))),
            NameText::Answered | NameText::Pending => None,
        });
        let node_names = Index::new(scratch, sites.len(), node_names);

        // 10. Owners and placement: the latest site in a base, or the root's entry; for what is
        // asked or called at `at` inside a staged body, no earlier than that body's entry.
        let staged_entry = |at: Site| {
            std::iter::successors(Some(at.body()), |body| chains.encloser[body.index()])
                .find(|body| bodies[body.index()].staged)
                .map(Site::Entry)
        };
        let owner_of = |set: &Names, at: Option<Site>| {
            let sites = set.iter().map(|&name| site_of(name));
            let site = chains.latest(sites.chain(at.and_then(staged_entry)));
            let site = site.unwrap_or(Site::Entry(root));
            debug_assert!(
                set.iter()
                    .all(|&name| chains.before(site_of(name), site, false)),
            );
            node_at(site).expect("the latest site of a base is a node")
        };
        let question_owners: &[NodeId] = scratch.alloc_slice_fill_iter(
            (question_bases.iter().zip(&questions))
                .map(|(set, question)| owner_of(set, Some(question.site))),
        );
        let call_owners: &mut [NodeId] = scratch.alloc_slice_fill_iter(
            (inputs.iter().zip(&edges)).map(|(set, edge)| owner_of(set, Some(call_site(edge)))),
        );
        // `finish` lays no name `later` minted that is not described.
        let answered: &[Option<Answered<'_>>] =
            scratch.alloc_slice_fill_iter(name_texts.iter().enumerate().map(|(index, name)| {
                match name {
                    NameText::Site(_) => None,
                    NameText::Answered | NameText::Pending => Some(Answered {
                        node: owner_of(&edge_base[index], None),
                        deciding: deciding[index],
                        edges: typed.get(index),
                    }),
                }
            }));
        let names: &[Site] =
            scratch.alloc_slice_fill_iter(name_texts.iter().zip(answered).map(|(name, placed)| {
                match (name, placed) {
                    (NameText::Site(site), _) => *site,
                    (_, placed) => sites[placed.expect("an answered name is placed").node.index()],
                }
            }));
        // A scratch text's name declared no bounds is read by nothing, so no evaluation of its
        // node types it.
        let node_answered = (answered.iter().enumerate()).filter_map(|(index, placed)| {
            let placed = (*placed)?;
            declared[index]
                .is_some()
                .then(|| (placed.node.index(), NameId::new(index)))
        });
        let node_answered = Index::new(scratch, sites.len(), node_answered);
        for (index, answer) in answers.iter().enumerate() {
            if let SourceText::Call { edge, takes } = answer.source
                && site_name(takes).is_none()
            {
                let callee = edges[edge.index()].callee();
                let site = names[takes.index()];
                if site.body() != callee && !chains.visible(site, Site::Entry(callee)) {
                    let edge = AnswersId::new(index);
                    return Err(Malformed::TakesOffCallee { edge, name: takes }.into());
                }
            }
        }

        // 11. Inherited names, a fixpoint: what a reader inside a body reads from outside it,
        // and what a callee inherits that a call inside sees.
        let named = |name: NameId| names[name.index()];
        let wide = |names: &[NameId]| {
            let mut wide = Names::new();
            union_into(&mut wide, names);
            with_bounds(&mut wide);
            wide
        };
        // What the bounds of the names a call binds mention, bound before its target and seen at
        // the call's site `at`.
        let mapped_bounds = |mapping: &[(NameId, K::Term)], target: Site, at: Site| -> Names {
            let mut bounded = Names::new();
            for &(name, _) in mapping {
                insert(&mut bounded, name);
            }
            with_bounds(&mut bounded);
            bounded.retain(|&name| named(name) != target && chains.visible(named(name), at));
            bounded
        };
        // Per call, each name taken through it from outside its callee that its site sees: an
        // input of that call alone.
        let taken_outside: Vec<Names> = (edges.iter().enumerate())
            .map(|(index, edge)| {
                let mut taken = Names::new();
                if edge.onward().is_some() {
                    return taken;
                }
                let at = call_site(edge);
                for &takes in call_takes.get(index) {
                    if !based_in(&chains, &base, site_of, edge.callee(), takes)
                        && chains.visible(named(takes), at)
                    {
                        insert(&mut taken, takes);
                    }
                }
                taken
            })
            .collect();
        let mut inherits: Vec<Names> = vec![Names::new(); bodies.len()];
        // What each reader reads that no body's inherited names change, marked outside its body.
        let mut reads = |body: BodyId, read: &[NameId]| {
            mark_outside(&chains, &mut inherits, named, body, read);
        };
        for question in &questions {
            reads(question.site.body(), &wide(&question.reads));
        }
        for (index, answer) in answers.iter().enumerate() {
            let body = edge_body(answer);
            let bounds = bound_mentions.get(answer.name.index()).iter();
            let bounds: Vec<NameId> = bounds.map(|(name, _)| *name).collect();
            reads(body, &wide(&bounds));
            match answer.source {
                SourceText::Call { edge, takes } => {
                    let callee = edges[edge.index()].callee();
                    if based_in(&chains, &base, site_of, callee, takes) {
                        reads(callee, &wide(&[takes]));
                    }
                }
                SourceText::Site { .. } => reads(body, &wide(site_names.get(index))),
                SourceText::Arm { .. } => {}
            }
        }
        // A call reads its mentions, each name taken through it from outside its callee and what
        // the bounds of the names it binds mention, which no body's inherited names change, and
        // what its callee inherits that its site sees.
        for (index, edge) in edges.iter().enumerate() {
            let at = call_site(edge);
            let mut read: Names = Names::new();
            for &(name, _) in mentions.all(index) {
                insert(&mut read, name);
            }
            union_into(&mut read, &taken_outside[index]);
            with_bounds(&mut read);
            union_into(&mut read, &mapped_bounds(&edge.mapping, edge.target, at));
            reads(at.body(), &read);
        }
        let calls_into =
            (edges.iter().enumerate()).map(|(index, edge)| (edge.callee().index(), index));
        let calls_into = Index::new(scratch, bodies.len(), calls_into);
        // A call is recomputed only when what its callee inherits grows.
        let mut work = Worklist::new(scratch, edges.len());
        #[cfg(feature = "perf")]
        let mut inherited: u64 = 0;
        while let Some(index) = work.next() {
            #[cfg(feature = "perf")]
            {
                inherited += 1;
            }
            let at = call_site(&edges[index]);
            let callee = inherits[edges[index].callee().index()].iter();
            let read: Names = callee
                .copied()
                .filter(|&name| chains.visible(named(name), at))
                .collect();
            if mark_outside(&chains, &mut inherits, named, at.body(), &read) {
                work.wake_calls_into(&chains, &calls_into, at.body());
            }
        }

        // 12. Filing: each question on its owner, each call on its arm and its owner, each
        // `AnswersName` edge on its arm or its call.
        let node_owns = (question_owners.iter().enumerate())
            .map(|(index, owner)| (owner.index(), QuestionId::new(index)));
        let node_owns = Index::new(scratch, sites.len(), node_owns);
        // Each question's first branch, one per arm, and after the last question, every branch.
        let mut branches = 0;
        let first_branch: &[usize] = scratch.alloc_slice_fill_with(questions.len() + 1, |index| {
            let first = branches;
            branches += questions
                .get(index)
                .map_or(0, |question| question.arms as usize);
            first
        });
        let branch_count = first_branch[questions.len()];
        let branch = |question: QuestionId, arm: u32| first_branch[question.index()] + arm as usize;
        let branch_follows = (edges.iter().enumerate()).filter_map(|(index, edge)| match edge.on {
            OnText::Arm { question, arm } => Some((branch(question, arm), EdgeId::new(index))),
            OnText::Site(_) => None,
        });
        let branch_follows = Index::new(scratch, branch_count, branch_follows);
        let branch_binds =
            (answers.iter().enumerate()).filter_map(|(index, answer)| match answer.source {
                SourceText::Arm { question, arm, .. } => {
                    Some((branch(question, arm), AnswersId::new(index)))
                }
                SourceText::Call { .. } | SourceText::Site { .. } => None,
            });
        let branch_binds = Index::new(scratch, branch_count, branch_binds);
        let call_answers =
            (answers.iter().enumerate()).filter_map(|(index, answer)| match answer.source {
                SourceText::Call { edge, .. } => Some((edge.index(), AnswersId::new(index))),
                SourceText::Arm { .. } | SourceText::Site { .. } => None,
            });
        let call_answers = Index::new(scratch, edges.len(), call_answers);
        // Each node's calls, in `EdgeId` order: those into an entry now, and each onward call
        // once it is owned.
        let mut follows: Vec<Vec<EdgeId>> = vec![Vec::new(); sites.len()];
        for (index, (edge, owner)) in edges.iter().zip(call_owners.iter()).enumerate() {
            if edge.onward().is_none() {
                follows[owner.index()].push(EdgeId::new(index));
            }
        }

        // Each node's relevant names and borrowed questions, now that calls have owners.
        let call_inherits = |edge: &EdgeText<K>| -> Vec<NameId> {
            if edge.onward().is_some() {
                return Vec::new();
            }
            let at = call_site(edge);
            let inherited = inherits[edge.callee().index()].iter().copied();
            inherited
                .filter(|&name| chains.visible(named(name), at))
                .collect()
        };
        let passes: Vec<Names> = (edges.iter().enumerate())
            .map(|(index, edge)| {
                let mut passed = Names::new();
                for &(name, _) in mentions.all(index) {
                    insert(&mut passed, name);
                }
                for name in call_inherits(edge) {
                    insert(&mut passed, name);
                }
                union_into(&mut passed, &taken_outside[index]);
                for name in mapped_bounds(&edge.mapping, edge.target, call_site(edge)) {
                    insert(&mut passed, name);
                }
                with_bounds(&mut passed);
                passed
            })
            .collect();
        let mut relevant: Vec<Names> = vec![Names::new(); sites.len()];
        let mut borrows = Lists::new(scratch);
        for index in 0..sites.len() {
            let set = &mut relevant[index];
            for &question in node_owns.get(index) {
                union_into(set, &questions[question.index()].reads);
            }
            let call = |set: &mut Names, edge: EdgeId| {
                union_into(set, &passes[edge.index()]);
                if let OnText::Arm { question, .. } = edges[edge.index()].on {
                    union_into(set, &questions[question.index()].reads);
                }
            };
            for &edge in &follows[index] {
                call(set, edge);
                if let OnText::Arm { question, .. } = edges[edge.index()].on
                    && question_owners[question.index()].index() != index
                {
                    borrows.push(question);
                }
            }
            for &name in node_answered.get(index) {
                insert(set, name);
                let placed = answered[name.index()].expect("an answered name");
                if let Some(question) = placed.deciding {
                    union_into(set, &questions[question.index()].reads);
                    if question_owners[question.index()].index() != index {
                        borrows.push(question);
                    }
                }
                for &typed in placed.edges {
                    match answers[typed.index()].source {
                        SourceText::Call { edge, .. } => call(set, edge),
                        SourceText::Site { .. } => {
                            union_into(set, site_names.get(typed.index()));
                        }
                        SourceText::Arm { .. } => {}
                    }
                }
            }
            with_bounds(set);
            borrows.close_set();
        }
        let mut passes = passes;
        let onward_into: &mut [Option<EdgeId>] = scratch.alloc_slice_fill_copy(sites.len(), None);
        // Onward calls, the latest target first: each passes what its mapping mentions
        // and what its target's evaluation reads from before it, and is owned where the last of
        // those is bound. One whose target is no node is dropped.
        let mut onward: BumpVec<'_, (usize, Site, NodeId)> = BumpVec::new_in(scratch);
        onward.extend((edges.iter().enumerate()).filter_map(|(index, edge)| {
            let target = edge.onward()?;
            Some((index, target, node_at(target)?))
        }));
        // Calls onto one target keep their `EdgeId` order.
        onward.sort_unstable_by_key(|&(index, site, _)| {
            let latest = std::cmp::Reverse((chains.depth[site.body().index()], site.rank()));
            (latest, index)
        });
        for &(index, target, node) in onward.iter() {
            let mut passed = passes[index].clone();
            for &name in &relevant[node.index()] {
                if named(name) != target {
                    insert(&mut passed, name);
                }
            }
            let bound = passed.iter().map(|&name| named(name));
            let owner_site = chains.latest(bound).unwrap_or(Site::Entry(root));
            let owner = node_at(owner_site).expect("a name is bound at a node");
            if owner == node {
                return Err(Malformed::ArrivesThroughItself {
                    edge: EdgeId::new(index),
                }
                .into());
            }
            if onward_into[node.index()].is_some() {
                return Err(Malformed::ArrivesTwice {
                    edge: EdgeId::new(index),
                }
                .into());
            }
            onward_into[node.index()] = Some(EdgeId::new(index));
            call_owners[index] = owner;
            let follows = &mut follows[owner.index()];
            let at = follows.partition_point(|held| held.index() < index);
            follows.insert(at, EdgeId::new(index));
            union_into(&mut relevant[owner.index()], &passed);
            passes[index] = passed;
        }
        // A take read off what its call passes reads only the call's mentions and the taken name,
        // with what their bounds and the mapped names' bounds mention, among what the call passes.
        let mut answer_mentions = Lists::new(scratch);
        for (index, answer) in answers.iter().enumerate() {
            let SourceText::Call { edge: call, takes } = answer.source else {
                site_names
                    .get(index)
                    .iter()
                    .for_each(|&name| answer_mentions.push(name));
                answer_mentions.close();
                continue;
            };
            let call = call.index();
            let mut read: Names = vec![takes];
            for &(mapped, _) in &edges[call].mapping {
                insert(&mut read, mapped);
            }
            for &(name, _) in mentions.all(call) {
                insert(&mut read, name);
            }
            with_bounds(&mut read);
            read.retain(|name| passes[call].binary_search(name).is_ok());
            read.iter().for_each(|&name| answer_mentions.push(name));
            answer_mentions.close();
        }

        // 13. Growth: mapping arcs, content arcs on arms and sites, and summary arcs, in edge
        // order.
        let mut arcs = BumpVec::new_in(scratch);
        for (index, edge) in edges.iter().enumerate() {
            for ((to, _), mentioned) in edge.mapping.iter().zip(mentions.mapped(index)) {
                for &(from, nesting) in mentioned {
                    arcs.push(Arc {
                        from,
                        to: *to,
                        nesting,
                        edge: Edge::Passes(EdgeId::new(index)),
                    });
                }
            }
        }
        let mut content_arcs = Lists::new(scratch);
        let mut throughs = BumpVec::new_in(scratch);
        for (index, answer) in answers.iter().enumerate() {
            let edge = AnswersId::new(index);
            match answer.source {
                SourceText::Arm { .. } | SourceText::Site { .. } => {
                    for &(from, nesting) in content_mentions.get(index) {
                        content_arcs.push(Arc {
                            from,
                            to: answer.name,
                            nesting,
                            edge: Edge::Answers(edge),
                        });
                    }
                }
                SourceText::Call { edge: call, takes } => {
                    let mapping = edges[call.index()].mapping.iter();
                    let mapped = mapping
                        .zip(mentions.mapped(call.index()))
                        .map(|((name, _), mentioned)| (*name, mentioned));
                    throughs.push(Through {
                        edge,
                        name: answer.name,
                        takes,
                        callee: edges[call.index()].callee(),
                        mapped: laid_from(scratch, edges[call.index()].mapping.len(), mapped),
                    });
                }
            }
            content_arcs.close();
        }
        let mut bound_arcs: BumpVec<'_, Arc> = BumpVec::new_in(scratch);
        for (index, mentioned) in bound_mentions.iter().enumerate() {
            let to = NameId::new(index);
            let edge = Edge::Bound(to);
            bound_arcs.extend(mentioned.iter().map(|&(from, nesting)| Arc {
                from,
                to,
                nesting,
                edge,
            }));
        }
        let mut flat: BumpVec<'_, Arc> = BumpVec::new_in(scratch);
        flat.extend_from_slice(content_arcs.span(0..answers.len()));
        flat.extend_from_slice(&bound_arcs);
        // An onward call's mapping types a name of its own body, as a term on a site does.
        for (index, edge) in edges.iter().enumerate() {
            if edge.onward().is_none() {
                continue;
            }
            for ((to, _), mentioned) in edge.mapping.iter().zip(mentions.mapped(index)) {
                for &(from, nesting) in mentioned {
                    flat.push(Arc {
                        from,
                        to: *to,
                        nesting,
                        edge: Edge::Passes(EdgeId::new(index)),
                    });
                }
            }
        }
        let outside = |through: &Through<'_>, name: NameId| {
            !chains.within(through.callee, named(name).body())
        };
        let (summaries, summarized) =
            grows::summaries(scratch, names.len(), &flat, &throughs, outside);
        #[cfg(not(feature = "perf"))]
        let _ = summarized;
        let mut summarized_through = summaries.iter();
        for (index, answer) in answers.iter().enumerate() {
            let typing = match answer.source {
                SourceText::Arm { .. } | SourceText::Site { .. } => content_arcs.get(index),
                SourceText::Call { .. } => summarized_through.next().expect("one per through"),
            };
            arcs.extend_from_slice(typing);
        }
        arcs.extend_from_slice(&bound_arcs);
        if let Some(arc) = grows::first_growth(scratch, names.len(), &arcs) {
            debug_assert_eq!(arc.nesting, Nesting::Built);
            return Err(LayError::Grows {
                edge: arc.edge,
                name: arc.to,
            });
        }

        // Each statement node's chain of onward calls, from its body's entry or from before it.
        let mut chains_to = Lists::new(scratch);
        let mut reaches = BumpVec::with_capacity_in(sites.len(), scratch);
        let mut chain = BumpVec::new_in(scratch);
        for (index, site) in sites.iter().enumerate() {
            chain.clear();
            let mut at = index;
            let reached = loop {
                let Some(edge) = onward_into[at] else {
                    break false;
                };
                chain.push(edge);
                let owner = sites[call_owners[edge.index()].index()];
                if owner.body() != site.body() || matches!(owner, Site::Entry(_)) {
                    break true;
                }
                at = call_owners[edge.index()].index();
            };
            if reached {
                chain.iter().rev().for_each(|&edge| chains_to.push(edge));
            }
            chains_to.close();
            reaches.push(reached);
        }

        // The graph, each list laid in `bump` at its exact length: past the growth check, the
        // text lays.
        let chains = Chains {
            encloser: bump.alloc_slice_copy(chains.encloser),
            depth: bump.alloc_slice_copy(chains.depth),
            captured_upto: bump.alloc_slice_copy(chains.captured_upto),
        };
        let by_body = statements.iter().map(|body| body.entries().iter().copied());
        let statements: &'g [Sorted<'g, (u32, NodeId)>] = laid_from(
            bump,
            statements.len(),
            lay_runs(bump, by_body).map(Sorted::new),
        );
        let answered: &'g [Option<Answered<'g>>] = laid_from(
            bump,
            answered.len(),
            (answered.iter().zip(typed.laid(bump)))
                .map(|(placed, edges)| placed.map(|placed| Answered { edges, ..placed })),
        );
        let reached = (lay_runs(bump, chains_to.iter().map(|chain| chain.iter().copied())))
            .zip(&reaches)
            .map(|(chain, &reached)| reached.then_some(chain));
        let reached = laid_from(bump, sites.len(), reached);
        let closed = closes
            .iter()
            .map(|&(site, term)| (site.body().index(), (site, term)));
        let closed = Index::new(scratch, bodies.len(), closed).laid(bump);
        let closed = laid_from(bump, bodies.len(), closed);
        let mut narrowed_mentions = Lists::new(scratch);
        for bounds in &narrowed {
            let ends = bounds
                .iter()
                .flat_map(|bounds| [bounds.lower, bounds.upper]);
            mentions_into(facts, &mut narrowed_mentions, ends);
        }
        let names_only = |lists: &Lists<'_, (NameId, Nesting)>| {
            lay_lists(
                bump,
                (lists.iter()).map(|list| list.iter().map(|&(name, _)| name)),
            )
        };

        let mut node_names = node_names.laid(bump);
        let mut node_answered = node_answered.laid(bump);
        let mut node_owns = node_owns.laid(bump);
        let mut node_follows = lay_runs(bump, follows.iter().map(|edges| edges.iter().copied()));
        let nodes: &[BindingNode<'g>] = scratch.alloc_slice_fill_with(sites.len(), |index| {
            let site = sites[index];
            let open = matches!(site, Site::Entry(body) if bodies[body.index()].open_caller);
            BindingNode {
                site,
                names: node_names.next().expect("a run per node"),
                answered: node_answered.next().expect("a run per node"),
                owns: node_owns.next().expect("a run per node"),
                follows: node_follows.next().expect("a run per node"),
                binds_after: binds_after[index],
                open_caller: open.then_some(OpenCaller),
                fields: &[],
                width: 0,
            }
        });

        let mut follows_on = branch_follows.laid(bump);
        let mut binds_on = branch_binds.laid(bump);
        let branches: &'g [AnswerBranch<'g>] =
            bump.alloc_slice_fill_with(branch_count, |_| AnswerBranch {
                follows: follows_on.next().expect("a run per branch"),
                binds: binds_on.next().expect("a run per branch"),
            });
        let declared_asks = || questions.iter().flat_map(|question| &question.asks);
        let mut ask_names = lay_runs(
            bump,
            declared_asks().map(|(names, _)| names.iter().copied()),
        );
        let mut asked = declared_asks();
        let asks: &'g [Ask<'g, K>] = bump.alloc_slice_fill_with(declared_asks().count(), |_| {
            let (_, question) = asked.next().expect("as many asks as counted");
            Ask::new(ask_names.next().expect("a run per ask"), *question)
        });
        let mut declared_so_far = 0;
        let first_ask: &[usize] = scratch.alloc_slice_fill_with(questions.len() + 1, |index| {
            let first = declared_so_far;
            declared_so_far += questions
                .get(index)
                .map_or(0, |question| question.asks.len());
            first
        });
        let mut reads = lay_runs(
            bump,
            (questions.iter()).map(|question| question.reads.iter().copied()),
        );
        let sited: &[SiteQuestion<'g, K>] =
            scratch.alloc_slice_fill_with(questions.len(), |index| SiteQuestion {
                site: questions[index].site,
                reads: reads.next().expect("a run per question"),
                owner: question_owners[index],
                branches: &branches[first_branch[index]..first_branch[index + 1]],
                asks: &asks[first_ask[index]..first_ask[index + 1]],
                fields: &[],
                unanswered: 0,
            });

        let mapped_terms = names_only(&mentions.lists);
        let mut mappings = lay_runs(bump, edges.iter().map(|edge| edge.mapping.iter().copied()));
        let mut call_answers = call_answers.laid(bump);
        let mut call_passes = lay_runs(bump, passes.iter().map(|names| names.iter().copied()));
        let calls = edges.iter().enumerate().map(|(index, edge)| PassesName {
            on: match edge.on {
                OnText::Arm { question, arm } => On::Arm { question, arm },
                OnText::Site(site) => On::Site(site),
            },
            owner: call_owners[index],
            target: edge.target,
            mapping: mappings.next().expect("a run per call"),
            mentions: &mapped_terms[mentions.firsts[index]..mentions.firsts[index + 1]],
            answers: call_answers.next().expect("a run per call"),
            passes: call_passes.next().expect("a run per call"),
        });
        let calls: &'g [PassesName<'g, K>] = laid_from(bump, edges.len(), calls);
        let mut waits = lay_runs(
            bump,
            answer_mentions.iter().map(|names| names.iter().copied()),
        );
        let typing = answers.iter().map(|answer| AnswersName {
            name: answer.name,
            source: match answer.source {
                SourceText::Arm {
                    question,
                    arm,
                    content,
                } => Source::Arm {
                    question,
                    arm,
                    content,
                },
                SourceText::Call { edge, takes } => Source::Call { edge, takes },
                SourceText::Site { site, content } => Source::Site { site, content },
            },
            mentions: waits.next().expect("a run per edge"),
        });
        let typing: &'g [AnswersName<'g, K>] = laid_from(bump, answers.len(), typing);

        let mut graph = Graph {
            #[cfg(feature = "perf")]
            laid: super::Laid {
                recomputed,
                inherited,
                summarized,
            },
            closes: closed,
            reached,
            chains,
            names: bump.alloc_slice_copy(names),
            bounds: bump.alloc_slice_copy(declared),
            bound_mentions: names_only(&bound_mentions),
            narrowed: bump.alloc_slice_copy(&narrowed),
            narrowed_mentions: names_only(&narrowed_mentions),
            widest: bump.alloc_slice_fill_iter((declared.iter().zip(&narrowed)).map(
                |(declared, narrowed)| {
                    narrowed.is_none() && declared.is_some_and(|bounds| facts.widest(bounds))
                },
            )),
            bound_order: bump.alloc_slice_copy(bound_order),
            answered,
            nodes: &[],
            statements,
            questions: &[],
            edges: calls,
            answers: typing,
            relevant: lay_lists(bump, relevant.iter().map(|names| names.iter().copied())),
            borrows: lay_lists(bump, borrows.iter().map(|asked| asked.iter().copied())),
            name_components: &[],
            question_components: &[],
        };
        // 14 and 15. The text components and the handles, read off the graph as laid so far.
        let unfielded = Graph {
            nodes,
            questions: sited,
            ..graph
        };
        let components = super::needs::text_components(scratch, &unfielded);
        let handles = handles(scratch, &unfielded, &components, first_ask, facts);
        let mut node_fields = lay_runs(bump, handles.fields.iter().map(|run| run.iter().copied()));
        graph.nodes = laid_from(
            bump,
            nodes.len(),
            (nodes.iter().zip(handles.widths)).map(|(node, &width)| BindingNode {
                fields: node_fields.next().expect("a run per node"),
                width,
                ..*node
            }),
        );
        let ask_fields: &'g [u32] = bump.alloc_slice_copy(handles.asks);
        graph.questions = laid_from(
            bump,
            sited.len(),
            sited
                .iter()
                .enumerate()
                .map(|(index, question)| SiteQuestion {
                    fields: &ask_fields[first_ask[index]..first_ask[index + 1]],
                    unanswered: handles.unanswered[index],
                    ..*question
                }),
        );
        graph.name_components = bump.alloc_slice_copy(components.names);
        graph.question_components = bump.alloc_slice_copy(components.questions);
        Ok(graph)
    }
}

/// What tells one ask from another in a node's handle: its names, its `NameQuestion`, and which
/// of the names lie in the asking question's own text component.
type AskKey<'a, K> = (&'a [NameId], <K as Kept>::NameQuestion, Vec<bool>);

/// Every node's handle layout, and each question's place in its owner's, laid in the lay's
/// scratch bump.
struct Handles<'s> {
    /// Per node, its fields: one per distinct ask its owned questions declare, then a bit per
    /// owned question.
    fields: Lists<'s, Field>,
    /// Per node, the words its handle takes.
    widths: &'s [usize],
    /// Per declared ask, in `QuestionId` then declaration order, its field among its owner's.
    asks: &'s [u32],
    /// Per question, its own bit among its owner's.
    unanswered: &'s [u32],
}

/// Lays out each node's handle: a field per distinct ask its owned questions declare. A question
/// reads an unresolved name of its own text component at its declared bounds, where any other
/// reads what its arms give, so the two make different asks of it.
fn handles<'s, K: Kept>(
    scratch: &'s Bump,
    graph: &Graph<'_, K>,
    components: &super::needs::TextComponents<'_>,
    first_ask: &[usize],
    facts: &impl Facts<Kept = K>,
) -> Handles<'s> {
    let mut fields = Lists::new(scratch);
    let widths: &mut [usize] = scratch.alloc_slice_fill_copy(graph.nodes.len(), 0);
    let asks: &mut [u32] = scratch.alloc_slice_fill_copy(first_ask[graph.questions.len()], 0);
    let unanswered: &mut [u32] = scratch.alloc_slice_fill_copy(graph.questions.len(), 0);
    let mut field_of: HashMap<AskKey<'_, K>, u32> = HashMap::new();
    let mut counts = Vec::new();
    for (node, width) in graph.nodes.iter().zip(widths.iter_mut()) {
        field_of.clear();
        counts.clear();
        for &question in node.owns {
            let component = components.questions[question.index()];
            let inside =
                |name: &NameId| component.is_some() && components.names[name.index()] == component;
            let asked = graph.questions[question.index()].asks.iter();
            for (position, ask) in asked.enumerate() {
                let reads = ask.names.iter().map(inside).collect();
                let field = *field_of
                    .entry((ask.names, ask.question, reads))
                    .or_insert_with(|| {
                        counts.push(facts.answer_count(ask.question));
                        u32::try_from(counts.len() - 1).expect("a node's fields fit u32")
                    });
                asks[first_ask[question.index()] + position] = field;
            }
        }
        // Each owned question's bit, after the asks' fields.
        let asked = counts.len();
        for (position, &question) in node.owns.iter().enumerate() {
            let bit = u32::try_from(asked + position).expect("a node's fields fit u32");
            unanswered[question.index()] = bit;
        }
        counts.extend(node.owns.iter().map(|_| 1));
        *width = Field::packed(counts.iter().copied(), |field| fields.push(field));
        fields.close();
    }
    Handles {
        fields,
        widths,
        asks,
        unanswered,
    }
}
