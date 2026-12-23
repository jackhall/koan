//! Where a knot can form: the text's arcs of need and their strongly connected components.
//!
//! Each need a demand can read is an arc between two vertices of the text, whatever the view:
//! its answered names and its questions. An evaluation waits only on the answered names its own
//! node binds, and on a callee name only where the callee's entry binds it, so the arcs run
//! from a question to each answered name it reads that its owner binds; from an answered name
//! to its deciding question; from a name typed on an arm to each answered name its deciding
//! question reads that the name's node binds; from a name typed on a site to each answered name
//! its term mentions that the name's node binds; and from a name typed through a call that enters
//! the callee, where the callee's entry binds the name it takes or a chain of onward calls reaches
//! the node that does, to each answered name the call passes that the name's node binds, to the
//! callee name, and to each answered name an onward call on that chain passes that its owner
//! binds. A name that reads what it takes off what the call passes waits only on the answered
//! names that reading reads, its node binding them: the call's mentions and the taken name, with
//! what their bounds and the mapped names' bounds mention ([`Graph::waits_on`]).
//!
//! A name taken through a call from outside its callee is passed by that call alone
//! ([lay.rs](lay.rs)), so no other call's take waits on it.
//!
//! The arcs come from every arm the text lays, so every knot under every binding lies in one
//! component that holds a cycle: a **text component**. Where a text is built as it is asked, a
//! name the builder closes is closed with every answered name of its text component
//! ([asked.rs](../text/asked.rs)). The evaluation keeps a demand outside every text component
//! out of Tarjan's books ([evaluate.rs](../bound/evaluate.rs)). A text component bounds where a
//! knot can form, never what it is ([the crate's README](../../README.md#instances)).
//! Components are [`grows`]'s Kosaraju.

use bumpstorage::Bump;

use super::lists::Lists;
use super::{Graph, Source, grows};
use crate::domain::Kept;
use crate::id::{ComponentId, NameId, NodeId};

/// Each name's and each question's text component, laid in the lay's scratch bump.
pub(super) struct TextComponents<'s> {
    pub(super) names: &'s [Option<ComponentId>],
    pub(super) questions: &'s [Option<ComponentId>],
}

/// The text components of `graph`'s arcs of need, numbered in order of each one's first vertex:
/// names in `NameId` order, then questions in `QuestionId` order. The arcs, written vertex by
/// vertex, and the walk's marks are laid in `scratch`.
pub(super) fn text_components<'s, K: Kept>(
    scratch: &'s Bump,
    graph: &Graph<'_, K>,
) -> TextComponents<'s> {
    // Vertices: each name at its index, then each question after every name.
    let names = graph.names.len();
    let vertices = names + graph.questions.len();
    let question = |question: crate::id::QuestionId| names + question.index();
    // An arc to each of `reads` bound at `at`.
    let waited = |forward: &mut Lists<'_, usize>, at: NodeId, reads: &[NameId]| {
        let bound_there = reads
            .iter()
            .filter(|&&read| graph.answered_at(read) == Some(at));
        bound_there.for_each(|read| forward.push(read.index()));
    };
    let mut forward: Lists<'_, usize> = Lists::new(scratch);
    for placed in graph.answered {
        let Some(placed) = placed else {
            forward.close();
            continue;
        };
        if let Some(deciding) = placed.deciding {
            forward.push(question(deciding));
        }
        for &edge in placed.edges {
            match *graph.answers_edge(edge).source() {
                Source::Arm { question, .. } => {
                    waited(&mut forward, placed.node, graph.question(question).reads());
                }
                Source::Site { .. } => {
                    waited(
                        &mut forward,
                        placed.node,
                        graph.answers_edge(edge).mentions(),
                    );
                }
                Source::Call { edge: call, takes } => {
                    waited(&mut forward, placed.node, graph.waits_on(edge));
                    if !graph.enters(call, takes) {
                        continue;
                    }
                    let callee = graph.edge(call).callee();
                    let entry = graph.entry(callee);
                    if graph.answered_at(takes) == Some(entry) {
                        forward.push(takes.index());
                    }
                    // A name taken from a statement node waits on it, and on what each
                    // onward call on the way passes that its owner binds.
                    if let Some((_, chain)) = graph.reach(callee, takes) {
                        forward.push(takes.index());
                        for &onward in chain {
                            if graph.owned_inside(onward) {
                                let owner = graph.edge(onward).owner();
                                waited(&mut forward, owner, graph.edge(onward).passes());
                            }
                        }
                    }
                }
            }
        }
        forward.close();
    }
    for asked in graph.questions {
        waited(&mut forward, asked.owner(), asked.reads());
        forward.close();
    }

    let component = grows::components(scratch, vertices, |vertex| forward.get(vertex));
    // A component holds a cycle where it has two members, or one with an arc to itself.
    let members: &mut [usize] = scratch.alloc_slice_fill_copy(vertices, 0);
    let looped: &mut [bool] = scratch.alloc_slice_fill_copy(vertices, false);
    for (vertex, arcs) in forward.iter().enumerate() {
        members[component[vertex]] += 1;
        looped[component[vertex]] |= arcs.contains(&vertex);
    }
    // Number the text components densely, by first vertex.
    let ids: &mut [Option<ComponentId>] = scratch.alloc_slice_fill_copy(vertices, None);
    let mut count = 0;
    let of: &'s [Option<ComponentId>] =
        scratch.alloc_slice_fill_iter((0..vertices).map(|vertex| {
            let at = component[vertex];
            let cycles = members[at] > 1 || looped[at];
            cycles.then(|| {
                *ids[at].get_or_insert_with(|| {
                    count += 1;
                    ComponentId::new(count - 1)
                })
            })
        }));
    let (names, questions) = of.split_at(names);
    TextComponents { names, questions }
}
