//! Refusing a recursion that grows: the name-level graph of mentions and its strong components.
//!
//! Each mention a term makes is an arc, marked bare, built, or an alternative of a union, which
//! adds no depth, as a bare mention does: from a caller's name to the callee entry name a call
//! maps, and from a question's read to the answered name an arm's content or a term on a site
//! types, and from each name a bound mentions to the name it bounds. A result taken through a call draws a **summary arc** to the taking name from each
//! caller name that reaches the taken name inside the callee ([`summaries`]). No arc runs from a
//! callee's name back to a caller's, since a result returns only to the call that asked for it.
//!
//! A closed walk composes to a name built over itself exactly where a built arc lies inside a
//! strongly connected component: the component's arcs give a walk from the arc's head back to its
//! tail, and the built arc closes it one level deeper. Checking simple cycles alone would miss a
//! swap followed by a wrap, where each call alone repeats. A name a callee inherits unchanged from
//! its lexical chain draws no mapping arc: it joins no two names and builds nothing.
//!
//! The arcs come from every arm the text lays, so the refusal is decided before anything is bound
//! ([the crate's README](../../README.md#refusing-a-recursion-that-grows)). Components are found
//! by Kosaraju's algorithm over explicit stacks, never recursion, since a program may hold
//! thousands of names.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use bumpstorage::{Bump, BumpVec};

use crate::domain::Nesting;
use crate::graph::Edge;
use crate::id::{AnswersId, BodyId, NameId};

use super::lists::{Index, Lists};
use super::worklist::Worklist;

/// One mention: `edge`'s term gives `to` a content mentioning `from`.
#[derive(Copy, Clone, Debug)]
pub(super) struct Arc {
    pub(super) from: NameId,
    pub(super) to: NameId,
    pub(super) nesting: Nesting,
    pub(super) edge: Edge,
}

/// One `AnswersName` edge through a call: `name` takes the callee's `takes`.
pub(super) struct Through<'m> {
    pub(super) edge: AnswersId,
    pub(super) name: NameId,
    pub(super) takes: NameId,
    pub(super) callee: BodyId,
    /// Each callee entry name the call maps, with the caller names its term mentions.
    pub(super) mapped: &'m [(NameId, &'m [(NameId, Nesting)])],
}

/// The summary arcs of every edge through a call, per edge in `throughs` order.
///
/// A summary arc runs to the taking name from each caller name `m` such that a path over
/// `answer_arcs` and the summaries themselves runs from a callee name `s` to the taken name: `s`
/// is an entry name the call maps from a term mentioning `m`, or `m` itself where
/// `outside(through, m)` says the callee does not bind it. It is built where the mapping builds
/// `m` or a step on the path builds. Summaries over recursive bodies are a fixpoint over the
/// distinct taken names: a taken name is searched again only when an arc into a name it reaches
/// is added or upgraded from bare to built, so the fixpoint costs what the searches reach.
pub(super) fn summaries<'s>(
    scratch: &'s Bump,
    names: usize,
    answer_arcs: &[Arc],
    throughs: &[Through<'_>],
    outside: impl Fn(&Through<'_>, NameId) -> bool,
) -> (Lists<'s, Arc>, u64) {
    let mut found: Vec<BTreeMap<NameId, Nesting>> = vec![BTreeMap::new(); throughs.len()];
    // Arcs into each name: the answers' own, then each summary arc as it is found.
    let mut into: Vec<Vec<(NameId, Nesting)>> = vec![Vec::new(); names];
    for arc in answer_arcs {
        into[arc.to.index()].push((arc.from, arc.nesting));
    }
    // Each distinct taken name is one part, with the throughs taking it: they share its search.
    let mut taken: BumpVec<'_, NameId> = BumpVec::new_in(scratch);
    let mut part_of: BTreeMap<NameId, usize> = BTreeMap::new();
    let parts: &[usize] = scratch.alloc_slice_fill_iter(throughs.iter().map(|through| {
        *part_of.entry(through.takes).or_insert_with(|| {
            taken.push(through.takes);
            taken.len() - 1
        })
    }));
    let taking = Index::new(scratch, taken.len(), parts.iter().copied().zip(0..));
    // Per name, the parts whose search has reached it, and per part, what it reached last.
    let mut watching: Vec<Vec<usize>> = vec![Vec::new(); names];
    let mut reached: Vec<BTreeMap<NameId, Nesting>> = vec![BTreeMap::new(); taken.len()];
    let mut work = Worklist::new(scratch, taken.len());
    let mut visited = 0;
    while let Some(part) = work.next() {
        let reach = reaching(&into, taken[part]);
        for name in reach.keys() {
            if !reached[part].contains_key(name) {
                watching[name.index()].push(part);
            }
        }
        visited += reach.len() as u64;
        for &index in taking.get(part) {
            let through = &throughs[index];
            let arcs = &mut found[index];
            let mut grew = false;
            let mut add = |from: NameId, nesting: Nesting| {
                let added = match arcs.get_mut(&from) {
                    None => {
                        arcs.insert(from, nesting);
                        true
                    }
                    Some(held) if *held == Nesting::Bare && nesting == Nesting::Built => {
                        *held = Nesting::Built;
                        true
                    }
                    Some(_) => false,
                };
                if added {
                    into[through.name.index()].push((from, nesting));
                    grew = true;
                }
            };
            for (mapped, mentions) in through.mapped {
                let Some(&path) = reach.get(mapped) else {
                    continue;
                };
                for &(from, nesting) in *mentions {
                    add(from, deeper(path, nesting));
                }
            }
            for (&name, &path) in reach.iter() {
                if outside(through, name) {
                    add(name, path);
                }
            }
            if grew {
                work.wake(&watching[through.name.index()]);
            }
        }
        reached[part] = reach;
    }
    let mut arcs = Lists::new(scratch);
    for (through, found) in throughs.iter().zip(found) {
        for (from, nesting) in found {
            arcs.push(Arc {
                from,
                to: through.name,
                nesting,
                edge: Edge::Answers(through.edge),
            });
        }
        arcs.close();
    }
    (arcs, visited)
}

/// Built where either is: an alternative of a union, like a bare mention, adds no depth.
fn deeper(a: Nesting, b: Nesting) -> Nesting {
    if a == Nesting::Built || b == Nesting::Built {
        Nesting::Built
    } else {
        Nesting::Bare
    }
}

/// Each name with a path to `target` over `into`'s arcs, built where some path has a built step:
/// only the names reached, so a search costs what it reaches, not the text.
fn reaching(into: &[Vec<(NameId, Nesting)>], target: NameId) -> BTreeMap<NameId, Nesting> {
    let mut reach = BTreeMap::from([(target, Nesting::Bare)]);
    let mut pending = vec![target];
    while let Some(at) = pending.pop() {
        let path = reach[&at];
        for &(from, nesting) in &into[at.index()] {
            let through = deeper(path, nesting);
            let grew = match reach.entry(from) {
                Entry::Vacant(vacant) => {
                    vacant.insert(through);
                    true
                }
                Entry::Occupied(mut held) => {
                    let deepens = *held.get() == Nesting::Bare && through == Nesting::Built;
                    if deepens {
                        held.insert(through);
                    }
                    deepens
                }
            };
            if grew {
                pending.push(from);
            }
        }
    }
    reach
}

/// The first built arc, in the order given, whose ends share a strongly connected component.
pub(super) fn first_growth(scratch: &Bump, names: usize, arcs: &[Arc]) -> Option<Arc> {
    let forward = (arcs.iter()).map(|arc| (arc.from.index(), arc.to.index()));
    let forward = Index::new(scratch, names, forward);
    let component = components(scratch, names, |vertex| forward.get(vertex));
    arcs.iter()
        .find(|arc| {
            arc.nesting == Nesting::Built
                && component[arc.from.index()] == component[arc.to.index()]
        })
        .copied()
}

/// Each of `vertices` vertices' strongly connected component, by Kosaraju's algorithm over the
/// arcs `forward` gives from each, numbered so that each component comes after every other with
/// an arc into it. Its stacks and marks are laid in `scratch`.
pub(super) fn components<'s, 'f>(
    scratch: &'s Bump,
    vertices: usize,
    forward: impl Fn(usize) -> &'f [usize] + Copy,
) -> &'s [usize] {
    let arcs = (0..vertices).flat_map(move |from| forward(from).iter().map(move |&to| (to, from)));
    let backward = Index::new(scratch, vertices, arcs);

    // Vertices in the order their depth-first visits finish.
    let mut finished: BumpVec<'_, usize> = BumpVec::with_capacity_in(vertices, scratch);
    let visited: &mut [bool] = scratch.alloc_slice_fill_copy(vertices, false);
    let mut stack: BumpVec<'_, (usize, usize)> = BumpVec::new_in(scratch);
    for start in 0..vertices {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        stack.push((start, 0));
        while let Some((vertex, next)) = stack.last_mut() {
            if let Some(&to) = forward(*vertex).get(*next) {
                *next += 1;
                if !visited[to] {
                    visited[to] = true;
                    stack.push((to, 0));
                }
            } else {
                finished.push(*vertex);
                stack.pop();
            }
        }
    }

    // Over the reversed arcs, latest finish first: each search stays inside one component.
    let component: &'s mut [usize] = scratch.alloc_slice_fill_copy(vertices, usize::MAX);
    let mut count = 0;
    let mut pending: BumpVec<'_, usize> = BumpVec::new_in(scratch);
    for &start in finished.iter().rev() {
        if component[start] != usize::MAX {
            continue;
        }
        component[start] = count;
        pending.push(start);
        while let Some(vertex) = pending.pop() {
            for &from in backward.get(vertex) {
                if component[from] == usize::MAX {
                    component[from] = count;
                    pending.push(from);
                }
            }
        }
        count += 1;
    }
    component
}
