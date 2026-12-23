//! Hand-written texts built as they are asked: an early answer leaves nothing behind, a closing
//! record moves no owner, a call's result narrows to its argument, a knot's outer ask is answered
//! from its narrowed bounds while its inner one is kept, an answered name with no edge is its own
//! rigid, and a name no question being written types waits on none. The drawn laws live in [`super::asked`].

use bumpstorage::Bump;

use super::harness::{Kept, Lent};
use super::toy::{
    Probe, Span, Step, Term, Toy, ToyAnswers, atom, list, name, union, wide, written_back,
};
use crate::{BodyId, Bounds, Describe, End, Graph, Known, NameId, QuestionId, Site, Text};

/// A describer for one case: `script` describes a name from what the case set up.
struct Script {
    answers: ToyAnswers,
    script: fn(&mut Script, &mut Text<Toy>, NameId),
    /// Describes a body whole: by default, everything at its sites is laid by then.
    whole: fn(&mut Script, &mut Text<Toy>, BodyId),
    /// Whether a closed recursion's result is given back as narrower bounds.
    narrows: bool,
    /// The case's names, sites and bodies, in the order it made them.
    names: Vec<NameId>,
    sites: Vec<Site>,
    bodies: Vec<BodyId>,
    /// What each ask made while describing gave.
    inner: Vec<Option<Span>>,
}

impl Script {
    fn new(script: fn(&mut Script, &mut Text<Toy>, NameId), narrows: bool) -> Self {
        Self {
            answers: ToyAnswers { plans: Vec::new() },
            script,
            whole: |_, _, _| {},
            narrows,
            names: Vec::new(),
            sites: Vec::new(),
            bodies: Vec::new(),
            inner: Vec::new(),
        }
    }

    /// Lays a question at `at` with one arm, asking `probe` of `names` through the builder, and
    /// files its plan where it is kept: what the ask gave.
    fn question(
        &mut self,
        text: &mut Text<Toy>,
        at: Site,
        names: &[NameId],
        probe: Probe,
    ) -> Option<Span> {
        let mut draft = text.asking(at, 1);
        let given = text.ask(self, &mut draft, names, probe);
        if let Some(question) = text.question(draft) {
            assert_eq!(
                question,
                QuestionId::new(self.answers.plans.len()),
                "kept in order"
            );
            let step = Step {
                names: names.to_vec(),
                probe,
                guarded: false,
            };
            self.answers.plans.push((vec![step], 1));
        }
        given
    }

    /// Writes a question at `at` with one arm that keeps a `Leaf` ask over `reads`, and files
    /// its plan.
    fn kept(&mut self, text: &mut Text<Toy>, at: Site, reads: &[NameId]) -> QuestionId {
        let mut draft = text.asking(at, 1);
        text.keep(&mut draft, reads, Probe::Leaf);
        let question = text.question(draft).expect("a kept ask lays its question");
        let step = Step {
            names: reads.to_vec(),
            probe: Probe::Leaf,
            guarded: false,
        };
        self.answers.plans.push((vec![step], 1));
        question
    }
}

/// Whether one component the builder closed holds both `x` and `y`.
fn closed_together(text: &Text<Toy>, x: NameId, y: NameId) -> bool {
    (text.closings.iter()).any(|closed| closed.contains(&x) && closed.contains(&y))
}

impl Describe<Toy> for Script {
    type Answers = ToyAnswers;

    fn reading(&mut self) -> (&Toy, &Toy, &mut ToyAnswers) {
        (&Toy, &Toy, &mut self.answers)
    }

    fn describe(&mut self, text: &mut Text<Toy>, name: NameId) {
        (self.script)(self, text, name);
    }

    fn describe_body(&mut self, text: &mut Text<Toy>, body: BodyId) {
        (self.whole)(self, text, body);
    }

    fn narrowed(&mut self, _: NameId, known: Known<Term>) -> Option<Bounds<Term>> {
        let bounds = match known {
            _ if !self.narrows => return None,
            Known::Content(content) => Bounds::point(content),
            Known::Between { bounds, .. } => bounds,
            Known::Nothing => return None,
        };
        let keep = |_: NameId| false;
        Some(Bounds {
            lower: written_back(bounds.lower, &keep, End::Lower),
            upper: written_back(bounds.upper, &keep, End::Upper),
        })
    }
}

/// What `name` is known as at its node of `graph` with nothing bound.
fn known(graph: &Graph<'_, Toy>, answers: &mut ToyAnswers, name: NameId) -> Known<Term> {
    let bump = Bump::new();
    let mut kept = Kept::new(graph, &bump);
    let node = graph
        .answered_at(name)
        .expect("an answered name has a node");
    let binding = crate::Binding::new();
    (kept.bound).content(kept.resting, node, &binding, name, &Toy, answers)
}

/// An ask answered early leaves no question, node or call: `x`, a site name at the root's first
/// statement declared at 2, is asked `Leaf` at its second, and `y` is typed there by a closed
/// term. Keeping the same ask lays the question and the node that owns it.
#[test]
fn an_early_answer_leaves_nothing() {
    fn script(script: &mut Script, text: &mut Text<Toy>, name: NameId) {
        let [x, _] = script.names[..] else {
            unreachable!()
        };
        if name == x {
            text.describe_site(x, script.sites[0], Bounds::point(atom(2)));
        } else {
            text.describe_answered(name, wide());
        }
    }
    for asks in [true, false] {
        let mut text: Text<Toy> = Text::new();
        let root = text.root();
        let mut script = Script::new(script, true);
        script.sites = vec![text.statement(root), text.statement(root)];
        script.names = vec![text.later(), text.later()];
        let [x, y] = script.names[..] else {
            unreachable!()
        };
        let at = script.sites[1];
        let mut draft = text.asking(at, 1);
        let given = if asks {
            text.ask(&mut script, &mut draft, &[x], Probe::Leaf)
        } else {
            text.keep(&mut draft, &[x], Probe::Leaf);
            None
        };
        match text.question(draft) {
            None => {
                assert_eq!(
                    given,
                    Some(Span::exact(2)),
                    "the ask is answered from x's bounds"
                );
                text.answers_at(at, y, atom(0));
            }
            Some(question) => {
                assert!(!asks, "a kept ask lays its question");
                let step = Step {
                    names: vec![x],
                    probe: Probe::Leaf,
                    guarded: false,
                };
                script.answers.plans.push((vec![step], 1));
                text.answers(question, 0, y, atom(0));
            }
        }
        let lent = Lent::default();
        let graph = text
            .finish_described(&mut script, &lent.graph, &lent.scratch)
            .expect("the text lays");
        if asks {
            assert!(graph.questions().is_empty(), "no question");
            assert!(graph.edges().is_empty(), "no call");
            let sites: Vec<Site> = graph.nodes().iter().map(|node| node.site()).collect();
            assert_eq!(
                sites,
                vec![Site::Entry(root)],
                "no node but the root's entry"
            );
        } else {
            assert_eq!(graph.questions().len(), 1);
            let owner = script.sites[0];
            assert!(
                graph.nodes().iter().any(|node| node.site() == owner),
                "the question's node"
            );
        }
    }
}

/// A closing record is no question: a text with the root's frame closing `x` lays the nodes,
/// questions and owners the same text without it does, and the graph gives the record back.
#[test]
fn a_closing_record_moves_no_owner() {
    let lent = Lent::default();
    let laid = |closes: bool| {
        let mut text: Text<Toy> = Text::new();
        let root = text.root();
        let first = text.statement(root);
        let second = text.statement(root);
        let x = text.name(first);
        text.bound(x, wide());
        let mut draft = text.asking(second, 2);
        text.keep(&mut draft, &[x], Probe::Depth);
        let question = text.question(draft).expect("a kept ask lays its question");
        let y = text.answered_name();
        text.bound(y, wide());
        text.answers(question, 0, y, atom(0));
        text.answers(question, 1, y, name(x));
        if closes {
            text.closes(second, union(&[name(x), atom(1)]));
        }
        (
            text.finish(&Toy, &lent.graph, &lent.scratch)
                .expect("the text lays"),
            root,
            second,
            x,
        )
    };
    let (plain, root, second, x) = laid(false);
    let (closed, ..) = laid(true);
    let shape = |graph: &Graph<'_, Toy>| {
        let nodes: Vec<Site> = graph.nodes().iter().map(|node| node.site()).collect();
        let owners: Vec<_> = graph
            .questions()
            .iter()
            .map(|question| question.owner())
            .collect();
        (nodes, owners)
    };
    assert_eq!(shape(&plain), shape(&closed));
    assert!(plain.closes(root).is_empty());
    assert_eq!(closed.closes(root), &[(second, union(&[name(x), atom(1)]))]);
}

/// `SAME ints`: a callee `same` whose result `r` is declared at its entry name `a` alone. The
/// root calls it with `a` at 1, and `y` takes `r`: closing `y` narrows it to 1, so `Leaf` of `y`
/// is answered. Unnarrowed, `y` keeps its wide bounds and the ask is kept.
#[test]
fn a_call_narrows_to_its_argument() {
    fn script(script: &mut Script, text: &mut Text<Toy>, name_id: NameId) {
        let [a, r, y] = script.names[..] else {
            unreachable!()
        };
        let [same] = script.bodies[..] else {
            unreachable!()
        };
        if name_id == a {
            text.describe_site(a, Site::Entry(same), wide());
        } else if name_id == r {
            text.describe_answered(r, Bounds::point(name(a)));
        } else if name_id == y {
            text.describe_answered(y, wide());
            let call = text.passes_at(script.sites[0], same, vec![(a, atom(1))]);
            text.answers_through(call, y, r);
        }
    }
    for narrows in [true, false] {
        let mut text: Text<Toy> = Text::new();
        let root = text.root();
        let mut script = Script::new(script, narrows);
        script.bodies = vec![text.body(root)];
        script.sites = vec![text.statement(root), text.statement(root)];
        script.names = vec![text.later(), text.later(), text.later()];
        let y = script.names[2];
        let given = script.question(&mut text, script.sites[1], &[y], Probe::Leaf);
        let expected = narrows.then_some(Span::exact(1));
        assert_eq!(given, expected, "narrowed {narrows}");
        let lent = Lent::default();
        let graph = text
            .finish_described(&mut script, &lent.graph, &lent.scratch)
            .expect("the text lays");
        if narrows {
            assert_eq!(graph.narrowed(y), Some(Bounds::point(atom(1))));
        }
    }
}

/// `AGAIN`'s knot: in a body `again`, the entry name `m` is declared at 2 and `r` is typed by `m`
/// or `rec`, which `again` calling itself with `m` gives; the root calls it with `m` at 2. Describing `r` asks `Leaf` of `rec`, which needs `r`: that inner
/// ask is kept. The knot carries one type, so closing it narrows `r` to 2, and the root's `Leaf`
/// of `y`, which takes `r`, is answered.
#[test]
fn a_knot_answers_its_outer_ask() {
    fn script(script: &mut Script, text: &mut Text<Toy>, name_id: NameId) {
        let [m, r, rec, _] = script.names[..] else {
            unreachable!()
        };
        let [again] = script.bodies[..] else {
            unreachable!()
        };
        let [second, third, outer, _] = script.sites[..] else {
            unreachable!()
        };
        if name_id == m {
            text.describe_site(m, Site::Entry(again), Bounds::point(atom(2)));
        } else if name_id == r {
            text.describe_answered(r, wide());
            let inner = script.question(text, third, &[rec], Probe::Leaf);
            script.inner.push(inner);
            text.answers_at(second, r, union(&[name(m), name(rec)]));
        } else if name_id == rec {
            text.describe_answered(rec, wide());
            let call = text.passes_at(second, again, vec![(m, name(m))]);
            text.answers_through(call, rec, r);
        } else {
            text.describe_answered(name_id, wide());
            let call = text.passes_at(outer, again, vec![(m, atom(2))]);
            text.answers_through(call, name_id, r);
        }
    }
    // `again` is described whole by describing what its sites type.
    fn whole(script: &mut Script, text: &mut Text<Toy>, _: BodyId) {
        let [_, r, rec, _] = script.names[..] else {
            unreachable!()
        };
        text.describe(script, r);
        text.describe(script, rec);
    }
    for narrows in [true, false] {
        let mut text: Text<Toy> = Text::new();
        let root = text.root();
        let mut script = Script::new(script, narrows);
        script.whole = whole;
        let again = text.body(root);
        script.bodies = vec![again];
        let inside: Vec<Site> = (0..2).map(|_| text.statement(again)).collect();
        script.sites = inside;
        script
            .sites
            .extend([text.statement(root), text.statement(root)]);
        script.names = (0..4).map(|_| text.later()).collect();
        let y = script.names[3];
        let given = script.question(&mut text, script.sites[3], &[y], Probe::Leaf);
        assert_eq!(
            script.inner,
            vec![None],
            "the ask made inside the knot is kept"
        );
        assert_eq!(
            given,
            narrows.then_some(Span::exact(2)),
            "narrowed {narrows}"
        );
        let lent = Lent::default();
        text.finish_described(&mut script, &lent.graph, &lent.scratch)
            .expect("the text lays");
    }
}

/// A name asked for while it is described is kept, and asked again once it is closed is
/// answered: `x`, declared at 3, asks `Leaf` of itself as it is described.
#[test]
fn reentry_keeps_the_inner_ask() {
    fn script(script: &mut Script, text: &mut Text<Toy>, name: NameId) {
        text.describe_site(name, script.sites[0], Bounds::point(atom(3)));
        let inner = script.question(text, script.sites[1], &[name], Probe::Leaf);
        script.inner.push(inner);
    }
    let mut text: Text<Toy> = Text::new();
    let root = text.root();
    let mut script = Script::new(script, true);
    script.sites = vec![text.statement(root), text.statement(root)];
    let x = text.later();
    script.names = vec![x];
    let given = script.question(&mut text, script.sites[1], &[x], Probe::Leaf);
    assert_eq!(
        script.inner,
        vec![None],
        "the ask made while x is described is kept"
    );
    assert_eq!(
        given,
        Some(Span::exact(3)),
        "the ask made once x is closed is answered"
    );
    let lent = Lent::default();
    let graph = text
        .finish_described(&mut script, &lent.graph, &lent.scratch)
        .expect("the text lays");
    assert_eq!(graph.questions().len(), 1, "the kept ask's question alone");
}

/// An answered name with no edge is its own rigid between its declared bounds, or their one
/// content where they meet.
#[test]
fn an_edgeless_name_is_its_own_rigid() {
    for bounds in [
        Bounds {
            lower: atom(1),
            upper: union(&[atom(1), atom(2)]),
        },
        Bounds::point(atom(2)),
    ] {
        let mut text: Text<Toy> = Text::new();
        let root = text.root();
        let first = text.statement(root);
        let x = text.name(first);
        text.bound(x, wide());
        let z = text.answered_name();
        text.bound(z, bounds);
        let mut draft = text.asking(first, 1);
        text.keep(&mut draft, &[x, z], Probe::Same);
        text.question(draft).expect("a kept ask lays its question");
        let lent = Lent::default();
        let graph = text
            .finish(&Toy, &lent.graph, &lent.scratch)
            .expect("the text lays");
        let mut answers = ToyAnswers {
            plans: vec![(Vec::new(), 1)],
        };
        assert_eq!(
            known(&graph, &mut answers, z),
            Known::between(&Toy, z, bounds)
        );
    }
}

/// A name described while a question is being written waits on that question only where the
/// describer says the question types it: `y`, typed by nothing and declared at 2, is described by
/// an ask the question `x`'s description writes, and is answered from its bounds at once.
#[test]
fn an_untyped_name_waits_on_no_draft() {
    fn script(script: &mut Script, text: &mut Text<Toy>, name: NameId) {
        let [x, y] = script.names[..] else {
            unreachable!()
        };
        if name == x {
            text.describe_site(x, script.sites[0], wide());
            let inner = script.question(text, script.sites[1], &[y], Probe::Leaf);
            script.inner.push(inner);
        } else {
            text.describe_answered(y, Bounds::point(atom(2)));
        }
    }
    let mut text: Text<Toy> = Text::new();
    let root = text.root();
    let mut script = Script::new(script, true);
    script.sites = vec![text.statement(root), text.statement(root)];
    script.names = vec![text.later(), text.later()];
    let x = script.names[0];
    text.describe(&mut script, x);
    assert_eq!(
        script.inner,
        vec![Some(Span::exact(2))],
        "the ask over y is answered while x's question is written"
    );
    let lent = Lent::default();
    let graph = text
        .finish_described(&mut script, &lent.graph, &lent.scratch)
        .expect("the text lays");
    assert!(graph.questions().is_empty(), "no question is kept");
}

/// A chain of needs as long as the text takes no stack of its own: in a chain of 20000 names,
/// the first a site name at the root's first statement declared at 1 and each other answered at
/// the one before, an ask over the last at the root's second statement describes the whole
/// chain through its bounds and reads each at its own, and is answered 1.
#[test]
fn a_long_chain_of_needs_is_walked_without_recursion() {
    fn script(script: &mut Script, text: &mut Text<Toy>, described: NameId) {
        match script.names.iter().position(|&held| held == described) {
            Some(0) => text.describe_site(described, script.sites[0], Bounds::point(atom(1))),
            Some(link) => {
                let before = script.names[link - 1];
                text.describe_answered(described, Bounds::point(name(before)));
            }
            None => unreachable!("only the chain is described"),
        }
    }
    let mut text: Text<Toy> = Text::new();
    let root = text.root();
    let mut script = Script::new(script, true);
    script.sites = vec![text.statement(root), text.statement(root)];
    script.names = (0..20000).map(|_| text.later()).collect();
    let last = *script.names.last().expect("a chain");
    let mut draft = text.asking(script.sites[1], 1);
    let given = text.ask(&mut script, &mut draft, &[last], Probe::Leaf);
    assert_eq!(
        given,
        Some(Span::exact(1)),
        "the last is read at its bounds"
    );
    assert!(
        text.question(draft).is_none(),
        "an answered ask keeps nothing"
    );
}

/// A take that enters its callee waits on what the callee inherits: body `c` encloses `f`, whose
/// entry binds `p` and `r`, decided by a question there over `p`, and a second question there
/// reads `a`, so `f` inherits `a`. In `c`, `t` takes `r` through a call into `f` mapping `p` to
/// `x`, and `a` is decided by a question over `t`. The graph knots `t` and `a`, and the builder,
/// describing `f` whole before `t` closes, closes them together.
#[test]
fn a_take_into_a_callee_closes_with_what_the_callee_inherits() {
    fn script(script: &mut Script, text: &mut Text<Toy>, name_id: NameId) {
        let [x, p, r, a, t] = script.names[..] else {
            unreachable!()
        };
        let [c, f] = script.bodies[..] else {
            unreachable!()
        };
        let at = script.sites[0];
        if name_id == x {
            text.describe_site(x, Site::Entry(c), wide());
        } else if name_id == p {
            text.describe_site(p, Site::Entry(f), wide());
        } else if name_id == r {
            text.describe_answered(r, wide());
            let decides = script.kept(text, Site::Entry(f), &[p]);
            text.answers(decides, 0, r, name(p));
        } else if name_id == a {
            text.describe_answered(a, wide());
            let decides = script.kept(text, at, &[t]);
            text.answers(decides, 0, a, name(t));
        } else {
            text.describe_answered(t, wide());
            let call = text.passes_at(at, f, vec![(p, name(x))]);
            text.answers_through(call, t, r);
        }
    }
    fn whole(script: &mut Script, text: &mut Text<Toy>, body: BodyId) {
        let [_, _, r, a, t] = script.names[..] else {
            unreachable!()
        };
        let [c, f] = script.bodies[..] else {
            unreachable!()
        };
        if body == f {
            text.describe(script, r);
            script.kept(text, Site::Entry(f), &[a]);
        } else if body == c {
            text.describe(script, t);
            text.describe(script, a);
        }
    }
    let mut text: Text<Toy> = Text::new();
    let root = text.root();
    let mut script = Script::new(script, true);
    script.whole = whole;
    let c = text.body(root);
    let f = text.body(c);
    script.bodies = vec![c, f];
    script.sites = vec![text.statement(c)];
    script.names = (0..5).map(|_| text.later()).collect();
    let [_, _, _, a, t] = script.names[..] else {
        unreachable!()
    };
    text.describe(&mut script, t);
    assert!(text.closed(t), "nothing t needs is eager");
    assert!(closed_together(&text, t, a), "{:?}", text.closings);
    let lent = Lent::default();
    let graph = text
        .finish_described(&mut script, &lent.graph, &lent.scratch)
        .expect("the text lays");
    assert!(graph.name_component(t).is_some());
    assert_eq!(graph.name_component(t), graph.name_component(a));
}

/// A take off the callee's chain is read off its own call alone: `g`'s entry binds `p` and `r`,
/// decided there over `p`. At the root's statement, `t` takes `r` through a call into `g`, `w` is
/// built over `t`, and `u` takes `w` through a second call into `g`. Nothing in `g` reads `w`, so
/// `t` closes apart from `w`, and the graph holds no knot.
#[test]
fn a_take_off_the_callees_chain_closes_apart() {
    fn script(script: &mut Script, text: &mut Text<Toy>, name_id: NameId) {
        let [p, r, t, w, u] = script.names[..] else {
            unreachable!()
        };
        let [g] = script.bodies[..] else {
            unreachable!()
        };
        let at = script.sites[0];
        if name_id == p {
            text.describe_site(p, Site::Entry(g), wide());
        } else if name_id == r {
            text.describe_answered(r, wide());
            let decides = script.kept(text, Site::Entry(g), &[p]);
            text.answers(decides, 0, r, name(p));
        } else if name_id == t {
            text.describe_answered(t, wide());
            let call = text.passes_at(at, g, vec![(p, atom(0))]);
            text.answers_through(call, t, r);
        } else if name_id == w {
            text.describe_answered(w, wide());
            text.answers_at(at, w, list(name(t)));
        } else {
            text.describe_answered(u, wide());
            let call = text.passes_at(at, g, vec![(p, atom(1))]);
            text.answers_through(call, u, w);
        }
    }
    fn whole(script: &mut Script, text: &mut Text<Toy>, _: BodyId) {
        let r = script.names[1];
        text.describe(script, r);
    }
    let mut text: Text<Toy> = Text::new();
    let root = text.root();
    let mut script = Script::new(script, true);
    script.whole = whole;
    script.bodies = vec![text.body(root)];
    script.sites = vec![text.statement(root)];
    script.names = (0..5).map(|_| text.later()).collect();
    let [_, r, t, w, u] = script.names[..] else {
        unreachable!()
    };
    text.describe(&mut script, u);
    assert!(!closed_together(&text, t, w), "{:?}", text.closings);
    let lent = Lent::default();
    let graph = text
        .finish_described(&mut script, &lent.graph, &lent.scratch)
        .expect("the text lays");
    for named in [r, t, w, u] {
        assert_eq!(graph.name_component(named), None, "{named:?}");
    }
}
