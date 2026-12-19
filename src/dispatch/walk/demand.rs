//! Which callable bodies the walk has entered, and what stands between one and its closing
//! ([`Demand`]): Tarjan's bookkeeping over the bodies the walk types, so a call into a body still
//! being typed — itself, or one of a cycle of them — never unfolds, whatever order the bodies are
//! walked in.
//!
//! What must agree here: a callable is on `stack` exactly where its mark says so, and its closing
//! waits in `pending` from where it is computed to where its component is finished. A fellow of a
//! component being typed is not typed on demand, so the component stands while its members are
//! typed and no longer ([`Demand::within`]).

use crate::memory::{BumpAllocator, BumpBackedMap, BumpBackedSet, BumpVec, bump_set, bump_table};
use crate::scope::{Closing, Frontier, Segment, Slot, Summary};

use super::ChainLevel;

/// One callable's place in [`Demand`].
#[derive(Clone, Copy)]
struct Mark {
    index: u32,
    low: u32,
    on_stack: bool,
    /// Whether a kept call of the body reaches the body itself.
    self_edge: bool,
}

/// A callable's closing computed, beside its frontier.
type Closed<'o> = (Segment, Closing<'o>, Frontier<'o>);

/// A component being typed: its shape's level and its members.
type Component<'graph> = (ChainLevel, &'graph [Slot]);

/// The bodies the walk has entered, and the callables among them not yet closed.
pub(super) struct Demand<'p, 'o, 'graph> {
    scratch: BumpAllocator<'p>,
    /// Each body the walk has entered, by segment.
    walked: BumpBackedSet<'p, Segment>,
    /// Each callable's mark, by segment, once the walk enters it.
    marks: BumpBackedMap<'p, Segment, Mark>,
    /// Each callable entered and not yet in a finished component, innermost last.
    stack: BumpVec<'p, Segment>,
    next: u32,
    /// Each closing computed whose component is not finished yet.
    pending: BumpVec<'p, Closed<'o>>,
    /// Each component being typed, outermost first: a fellow's callable is not typed on demand
    /// while its component is, since its body reads the fellows' facts, not their seeds.
    components: BumpVec<'p, Component<'graph>>,
}

impl<'p, 'o, 'graph> Demand<'p, 'o, 'graph> {
    pub(super) fn new(scratch: BumpAllocator<'p>) -> Self {
        Demand {
            scratch,
            walked: bump_set(scratch),
            marks: bump_table(scratch),
            stack: BumpVec::new_in(scratch),
            next: 0,
            pending: BumpVec::new_in(scratch),
            components: BumpVec::new_in(scratch),
        }
    }

    /// Note that the walk walks the body `segment`: whether it had not before.
    pub(super) fn walk(&mut self, segment: Segment) -> bool {
        self.walked.insert(segment)
    }

    /// Whether the walk has entered the body `segment`.
    pub(super) fn walked(&self, segment: Segment) -> bool {
        self.walked.contains(&segment)
    }

    /// Enter the callable `segment` on the stack.
    pub(super) fn enter(&mut self, segment: Segment) {
        let mark = Mark {
            index: self.next,
            low: self.next,
            on_stack: true,
            self_edge: false,
        };
        self.marks.insert(segment, mark);
        self.stack.push(segment);
        self.next += 1;
    }

    /// How many callables are entered and not in a finished component.
    pub(super) fn depth(&self) -> usize {
        self.stack.len()
    }

    /// Whether every closing computed is in a finished component.
    pub(super) fn settled(&self) -> bool {
        self.pending.is_empty()
    }

    /// The innermost callable the walk is typing, where it is typing one.
    pub(super) fn caller(&self) -> Option<Segment> {
        self.stack.last().copied()
    }

    /// Drop each callable a refused quote's code entered and left unfinished, from `depth` of the
    /// stack up: a refusal inside one ended its walk, so none closes, and the code's refusal stands
    /// for them.
    pub(super) fn abandon(&mut self, depth: usize) {
        let dropped = self.taken(depth);
        (self.pending).retain(|(pending, _, _)| !dropped.contains(pending));
    }

    /// Take each callable from `depth` of the stack up off it.
    fn taken(&mut self, depth: usize) -> BumpVec<'p, Segment> {
        let mut taken = BumpVec::new_in(self.scratch);
        taken.extend(self.stack.drain(depth..));
        for member in taken.iter() {
            if let Some(mark) = self.marks.get_mut(member) {
                mark.on_stack = false;
            }
        }
        taken
    }

    /// Finish the callable `segment`, its closing computed: each closing to write now, its whole
    /// component's where it heads one, and none where it does not, when it is kept until its
    /// component is finished. A component of more than one body, or of one that calls itself, is
    /// recursive: none of its bodies keeps a summary.
    pub(super) fn finish(
        &mut self,
        segment: Segment,
        closing: Closing<'o>,
        frontier: Frontier<'o>,
    ) -> BumpVec<'p, Closed<'o>> {
        self.pending.push((segment, closing, frontier));
        let mut finished = BumpVec::new_in(self.scratch);
        let mark = self.marks[&segment];
        if mark.low != mark.index {
            return finished;
        }
        let at = (self.stack.iter())
            .rposition(|held| *held == segment)
            .expect("a callable heads its component on the stack");
        let members = self.taken(at);
        let recursive = members.len() > 1 || mark.self_edge;
        for member in members.iter() {
            let held = (self.pending.iter())
                .position(|(pending, _, _)| pending == member)
                .expect("a component's members are closed before it finishes");
            let (member, mut closing, frontier) = self.pending.remove(held);
            if recursive {
                closing.summary = Summary::Recursive;
            }
            finished.push((member, closing, frontier));
        }
        finished
    }

    /// Whether the callable `segment` is entered and not in a finished component.
    pub(super) fn typing_body(&self, segment: Segment) -> bool {
        (self.marks.get(&segment)).is_some_and(|mark| mark.on_stack)
    }

    /// Note a call from the innermost callable the walk types into `callee`, where that is still on
    /// the stack: whether it is. The caller reaches what `callee` does where the call just walked
    /// it, else `callee` itself.
    pub(super) fn reaches(&mut self, callee: Segment, just_walked: bool) -> bool {
        let Some(mark) = (self.marks.get(&callee)).filter(|mark| mark.on_stack) else {
            return false;
        };
        let low = match just_walked {
            true => mark.low,
            false => mark.index,
        };
        if let Some(caller) = self.caller()
            && let Some(mark) = self.marks.get_mut(&caller)
        {
            mark.low = mark.low.min(low);
            mark.self_edge |= caller == callee;
        }
        true
    }

    /// Run `typing` over `walk` while `component` is being typed, `of` its bookkeeping.
    pub(super) fn within<W, R>(
        walk: &mut W,
        of: impl Fn(&mut W) -> &mut Self,
        component: Component<'graph>,
        typing: impl FnOnce(&mut W) -> R,
    ) -> R {
        of(walk).components.push(component);
        let typed = typing(walk);
        of(walk).components.pop();
        typed
    }

    /// Whether a member of a component being typed, of the shape at `level`, passes `test`.
    pub(super) fn typing(&self, level: ChainLevel, test: impl Fn(Slot) -> bool) -> bool {
        (self.components.iter())
            .any(|(at, members)| *at == level && members.iter().any(|member| test(*member)))
    }
}
