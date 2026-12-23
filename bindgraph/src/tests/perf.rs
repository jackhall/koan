//! The `perf` counters: what one evaluation asks and runs, what a repeated call and a replay add,
//! and what the search for knots stacks and closes, against the reference.

use bumpstorage::Bump;
use proptest::prelude::*;

use super::case_share;
use super::cases::{Case, bind};
use super::harness::{EMPTY, Kept, Lent, handle, read};
use super::laws::laid;
use super::reference::reference;
use super::toy::{Draw, Probe, Toy, atom, list, raw, toy_binding_with_answered, toy_text};
use crate::{Bound, Counts, Handle, NodeId, Resting, Site};

#[test]
fn counts_asks_and_runs() {
    let mut case = Case::new();
    let body = case.text.body(case.text.root());
    let x = case.text.name(Site::Entry(body));
    case.ask(
        Site::Entry(body),
        &[x],
        &[(x, Probe::Leaf), (x, Probe::Depth)],
        0,
    );
    case.ask(Site::Entry(body), &[x], &[(x, Probe::Depth)], 0);
    let lent = Lent::default();
    let (graph, mut answers) = case.lay(&lent);
    let entry = graph.entry(body);
    let binding = bind(&[(x, list(atom(2)))]);

    let lend = Bump::new();
    let mut bound = Bound::new(&graph, &Toy, &EMPTY, &lend, None);
    let run = Bump::new();
    let resting = Resting::new(&run, Some(0));
    let words = handle(&mut bound, resting, entry, &binding, &mut answers);
    // The second question's ask is the first's: it reads its field and asks nothing.
    assert_eq!(
        bound.counts(),
        Counts {
            asks: 2,
            runs: 2,
            ..Counts::default()
        }
    );
    handle(&mut bound, resting, entry, &binding, &mut answers);
    assert_eq!(
        bound.counts(),
        Counts {
            asks: 2,
            runs: 2,
            ..Counts::default()
        }
    );
    read(&mut bound, resting, entry, &words, &mut answers);
    assert_eq!(
        bound.counts(),
        Counts {
            asks: 2,
            runs: 4,
            ..Counts::default()
        }
    );
    // One answer replays its question alone.
    let first = graph.node(entry).owns()[0];
    bound.answer(resting, Handle::new(entry, &words), first, &mut answers);
    assert_eq!(
        bound.counts(),
        Counts {
            asks: 2,
            runs: 5,
            ..Counts::default()
        }
    );
}

/// Where every answer rests, one answer and an answered name of a filed view run nothing.
#[test]
fn a_rested_read_runs_nothing() {
    let mut case = Case::new();
    let body = case.text.body(case.text.root());
    let x = case.text.name(Site::Entry(body));
    let tagged = case.text.answered_name();
    let tag = case.ask(Site::Entry(body), &[x], &[(x, Probe::Leaf)], 2);
    case.text.answers(tag, 0, tagged, atom(0));
    case.text.answers(tag, 1, tagged, list(atom(0)));
    let lent = Lent::default();
    let (graph, mut answers) = case.lay(&lent);
    let entry = graph.entry(body);
    let binding = bind(&[(x, atom(2))]);

    let bump = Bump::new();
    let mut kept = Kept::new(&graph, &bump);
    let words = kept.instance(entry, &binding, &mut answers);
    let counts = kept.bound.counts();
    kept.bound
        .answer(kept.resting, Handle::new(entry, &words), tag, &mut answers);
    kept.bound
        .content(kept.resting, entry, &binding, tagged, &Toy, &mut answers);
    assert_eq!(kept.bound.counts(), counts);
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: case_share(1, 1),
        ..ProptestConfig::default()
    })]

    /// Over one `instance` call on a fresh `Bound`, the demands put on Tarjan's stack are the
    /// reference's unknowns whose name or question lies in a text component, and the knots closed
    /// are the reference's, carrying one type and of any other kind.
    #[test]
    fn knots_are_counted_as_the_reference_resolves_them(raw in raw()) {
        let mut draw = Draw::new(raw);
        let text = toy_text(&mut draw, false);
        let lent = Lent::default();
        let Some((graph, mut answers)) = laid(&text, &lent) else { return Ok(()) };
        let node = NodeId::new(draw.pick(graph.nodes().len()));
        let binding = toy_binding_with_answered(&mut draw, &text);
        let bump = Bump::new();
        let mut kept = Kept::new(&graph, &bump);
        kept.instance(node, &binding, &mut answers);
        let counts = kept.bound.counts();
        let run = reference(&graph, &mut answers, node, &binding);
        let one_type = run.knots.iter().filter(|knot| knot.one_type).count() as u64;
        prop_assert_eq!(counts.stacked, run.in_components as u64);
        prop_assert_eq!(counts.knots_of_one_type, one_type);
        prop_assert_eq!(counts.other_knots, run.knots.len() as u64 - one_type);
    }
}

/// A chain of `n` names, each the result of calling `same`, whose result is its argument, with the
/// name before. Asked along, one ask over each, in order, is answered from its narrowed bounds;
/// otherwise the last name is described first, so each link's edges are laid before the link
/// before it. Returns what the closes and the lay cost and how long the build took.
fn chain(n: usize, asked_along: bool) -> (crate::Built, crate::Laid, std::time::Duration) {
    use crate::{Bounds, Describe, Known, NameId, Text};

    use super::toy::{Span, Step, Term, ToyAnswers, name, wide};

    struct Chain {
        answers: ToyAnswers,
        names: Vec<NameId>,
        sites: Vec<Site>,
        same: crate::BodyId,
    }
    impl Describe<Toy> for Chain {
        type Answers = ToyAnswers;
        fn reading(&mut self) -> (&Toy, &Toy, &mut ToyAnswers) {
            (&Toy, &Toy, &mut self.answers)
        }
        fn describe(&mut self, text: &mut Text<Toy>, described: NameId) {
            let (a, r) = (self.names[0], self.names[1]);
            if described == a {
                text.describe_site(a, Site::Entry(self.same), wide());
            } else if described == r {
                text.describe_answered(r, Bounds::point(name(a)));
            } else {
                let link = described.index() - 2;
                if link == 0 {
                    text.describe_site(described, self.sites[0], Bounds::point(atom(1)));
                    return;
                }
                text.describe_answered(described, wide());
                let before = self.names[link + 1];
                let call = text.passes_at(self.sites[link], self.same, vec![(a, name(before))]);
                text.answers_through(call, described, r);
            }
        }
        // `same` binds only its entry name and the edgeless `r`: nothing to lay.
        fn describe_body(&mut self, _: &mut Text<Toy>, _: crate::BodyId) {}
        fn narrowed(&mut self, _: NameId, known: Known<Term>) -> Option<Bounds<Term>> {
            match known {
                Known::Content(content) => Some(Bounds::point(content)),
                _ => None,
            }
        }
    }

    let mut text: Text<Toy> = Text::new();
    let root = text.root();
    let same = text.body(root);
    let sites: Vec<Site> = (0..n).map(|_| text.statement(root)).collect();
    let names: Vec<NameId> = (0..n + 2).map(|_| text.later()).collect();
    let mut chain = Chain {
        answers: ToyAnswers { plans: Vec::new() },
        names,
        sites,
        same,
    };
    for link in (1..n).filter(|_| asked_along) {
        let at = chain.sites[link];
        let mut draft = text.asking(at, 1);
        let asked = chain.names[link + 2];
        let given = text.ask(&mut chain, &mut draft, &[asked], Probe::Leaf);
        assert_eq!(given, Some(Span::exact(1)), "link {link} is answered");
        if let Some(_question) = text.question(draft) {
            let step = Step {
                names: vec![asked],
                probe: Probe::Leaf,
                guarded: false,
            };
            chain.answers.plans.push((vec![step], 1));
        }
    }
    if !asked_along {
        let last = chain.names[n + 1];
        text.describe(&mut chain, last);
    }
    let built = text.built();
    // The window holds the lay and the release of its scratch.
    let lend = Bump::new();
    let start = std::time::Instant::now();
    let scratch = Bump::new();
    let graph = text
        .finish_described(&mut chain, &lend, &scratch)
        .expect("the chain lays");
    drop(scratch);
    let took = start.elapsed();
    (built, graph.laid(), took)
}

/// Asking along a chain of described names closes each once, and lays one scratch per name typed
/// through a call, holding what that name's component reads and not the text: closing costs
/// what it reads.
#[test]
fn asking_along_a_chain() {
    for n in [32, 64, 128, 256] {
        let (built, _, took) = chain(n, true);
        eprintln!("chain {n}: {built:?} in {took:?}");
        assert_eq!(
            built.scratches,
            n as u64 - 1,
            "one scratch per name typed through a call"
        );
        // Each holds the link, the one before it, and the callee's two names: not the text.
        assert_eq!(
            built.scratch_names,
            4 * built.scratches,
            "a scratch holds what its component reads"
        );
    }
}

/// Laying a chain recomputes each part of its fixpoints a fixed number of times, whichever end
/// the chain was described from: twice the links, twice the work.
#[test]
fn laying_a_chain_costs_each_link_alike() {
    for asked_along in [true, false] {
        let [short, long] = [128, 256].map(|n| chain(n, asked_along).1);
        eprintln!("asked along {asked_along}: {short:?}, {long:?}");
        assert!(
            long.recomputed <= 2 * short.recomputed + 16,
            "the bases fixpoint grows with the chain: {short:?} then {long:?}"
        );
        assert!(
            long.inherited <= 2 * short.inherited + 16,
            "the inherited names grow with the chain: {short:?} then {long:?}"
        );
        assert!(
            long.summarized <= 2 * short.summarized + 16,
            "the growth summaries grow with the chain: {short:?} then {long:?}"
        );
    }
}

/// `n` bodies, each calling the next with its own entry name and taking the next's result as its
/// own, the last result being its entry name or a name bound at the root. Each call is written
/// before the call it reaches, so what a callee inherits and what its result reaches flow against
/// the order the calls were written in. Returns what the lay cost and how long it took.
fn calling_down(n: usize) -> (crate::Laid, std::time::Duration) {
    use super::toy::{name, union};

    let mut case = Case::new();
    let root = case.text.root();
    let top = case.text.statement(root);
    let outer = case.text.name(top);
    let bodies: Vec<_> = (0..=n).map(|_| case.text.body(root)).collect();
    let entries: Vec<_> = bodies
        .iter()
        .map(|&body| case.text.name(Site::Entry(body)))
        .collect();
    let results: Vec<_> = (0..=n).map(|_| case.text.answered_name()).collect();
    for link in 0..n {
        let mapping = vec![(entries[link + 1], name(entries[link]))];
        let call = case.call(Site::Entry(bodies[link]), bodies[link + 1], mapping);
        case.text
            .answers_through(call, results[link], results[link + 1]);
    }
    let last = union(&[name(outer), name(entries[n])]);
    case.text
        .answers_at(Site::Entry(bodies[n]), results[n], last);
    let lend = Bump::new();
    let start = std::time::Instant::now();
    let scratch = Bump::new();
    let (graph, _) = case.lay_in(&lend, &scratch);
    drop(scratch);
    let took = start.elapsed();
    (graph.laid(), took)
}

/// Laying calls down a chain recomputes each part of its fixpoints a fixed number of times,
/// though each step of what they propagate runs against the order the calls were written in.
#[test]
fn laying_calls_down_a_chain_costs_each_link_alike() {
    let [short, long] = [128, 256].map(|n| calling_down(n).0);
    eprintln!("calling down: {short:?}, {long:?}");
    assert!(
        long.recomputed <= 2 * short.recomputed + 16,
        "the bases fixpoint grows with the chain: {short:?} then {long:?}"
    );
    assert!(
        long.inherited <= 2 * short.inherited + 16,
        "the inherited names grow with the chain: {short:?} then {long:?}"
    );
    assert!(
        long.summarized <= 2 * short.summarized + 16,
        "the growth summaries grow with the chain: {short:?} then {long:?}"
    );
}

/// The lay of each chain at 4096 links, best of five runs: the timing the graph's storage is
/// held to. Run it in release: `cargo test -p bindgraph --release --features perf lay_at_4096 --
/// --ignored --nocapture`.
#[test]
#[ignore]
fn lay_at_4096() {
    let best = |lay: &dyn Fn() -> std::time::Duration| (0..5).map(|_| lay()).min().unwrap();
    let along = best(&|| chain(4096, true).2);
    let described = best(&|| chain(4096, false).2);
    let down = best(&|| calling_down(4096).1);
    eprintln!("lay at 4096: asked along {along:?}, described {described:?}, calling down {down:?}");
}
