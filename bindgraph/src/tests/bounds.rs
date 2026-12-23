//! What a name's bounds make known: the laws that content lies between bounds, that binding more
//! only narrows them, and that an answer given from bounds holds as more is bound, then the
//! hand-written cases of each way bounds are worked out.
//!
//! The laws read the crate through [`Kept`] over every drawn text and pair of bindings, and skip
//! none. The text's bounds are drawn mostly around what it gives each name (`draw_bounds` in
//! [`toy`](super::toy)), each binding mostly from inside the bounds it fills, read under what is
//! already bound ([`more`]), and every `Which` step asks `Fits` instead ([`fitting`]), since
//! `Which` reads identity and not bounds. What lies outside its bounds has no content, and a
//! question reading it no answer. [`bounds_bite`] pins that the laws meet enough narrowed names,
//! answers decided from bounds and answers lost to a name with no content, inside a recursion and
//! out.

use bumpstorage::Bump;
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;

use super::case_share;
use super::cases::{Case, bind, content_of};
use super::edges::{Looped, looped};
use super::harness::{Kept, Lent};
use super::laws::{laid, nodes};
use super::reference::{Reference, declared, reference};
use super::toy::{
    Draw, Probe, Span, Term, Toy, ToyAnswers, alternatives, any, atom, closed, closed_term, end,
    fitting, list, name, peel, raw, rigid, toy_text, under, union, wide,
};
use crate::{Binding, Bounds, End, Graph, Known, NameId, NodeId, QuestionId, Site};

const NUMBER: u8 = 0;
const STR: u8 = 1;

fn config() -> ProptestConfig {
    ProptestConfig {
        cases: case_share(1, 1),
        ..ProptestConfig::default()
    }
}

/// The closed ends of what is known of a name that has content.
fn ends(known: Known<Term>) -> (Term, Term) {
    match known {
        Known::Content(content) => (end(content, End::Lower), end(content, End::Upper)),
        Known::Between { bounds, .. } => {
            (end(bounds.lower, End::Lower), end(bounds.upper, End::Upper))
        }
        Known::Nothing => unreachable!("no content fits"),
    }
}

/// Whether `larger` lies inside `smaller`: above its lower end and under its upper one, and with
/// no content where `smaller` has none.
pub(super) fn narrows(smaller: Known<Term>, larger: Known<Term>) -> bool {
    match (smaller, larger) {
        (_, Known::Nothing) => true,
        (Known::Nothing, _) => false,
        _ => {
            let ((low, high), (lower, upper)) = (ends(smaller), ends(larger));
            under(low, lower) && under(upper, high)
        }
    }
}

/// Whether the answer `larger` holds to `smaller`: a span inside it, or no answer at all, and no
/// answer where `smaller` has none.
pub(super) fn holds(smaller: Option<Span>, larger: Option<Span>) -> bool {
    match (smaller, larger) {
        (_, None) => true,
        (None, Some(_)) => false,
        (Some(smaller), Some(larger)) => smaller.lo <= larger.lo && larger.hi <= smaller.hi,
    }
}

/// A content for site name `name`, three times in four drawn from inside its declared bounds read
/// under `binding` (its lower bound, one of its upper bound's alternatives, or a closed term
/// between the two), and otherwise any closed term, which may lie outside them.
pub(super) fn drawn_for(
    draw: &mut Draw,
    graph: &Graph<'_, Toy>,
    name: NameId,
    binding: &Binding<Toy>,
) -> Term {
    let known = declared(graph, name, binding);
    if known != Known::Nothing && draw.chance(3, 4) {
        let (lower, upper) = ends(known);
        let mut from = alternatives(upper);
        from.extend([lower, closed_term(draw)]);
        from.retain(|&term| {
            term != any() && term != union(&[]) && under(lower, term) && under(term, upper)
        });
        if !from.is_empty() {
            return from[draw.pick(from.len())];
        }
    }
    closed_term(draw)
}

/// `smaller` with each of the first `sites` names it leaves out bound ([`drawn_for`]), `share` of
/// them, in `NameId` order, so a bound over an earlier name reads what that one was bound to.
pub(super) fn more(
    draw: &mut Draw,
    graph: &Graph<'_, Toy>,
    sites: usize,
    smaller: &Binding<Toy>,
    share: (usize, usize),
) -> Binding<Toy> {
    let mut larger = smaller.clone();
    for index in 0..sites {
        let name = NameId::new(index);
        if smaller.get(name).is_none() && draw.chance(share.0, share.1) {
            let content = drawn_for(draw, graph, name, &larger);
            larger.bind(name, content);
        }
    }
    larger
}

/// What one node is known as under two bindings, one binding more than the other: each answered
/// name it binds, smaller then larger; each answer it gives, smaller then larger; and the
/// reference's run under the smaller.
struct Pair {
    names: Vec<(NameId, Known<Term>, Known<Term>)>,
    answers: Vec<(QuestionId, Option<Span>, Option<Span>)>,
    smaller: Reference,
}

/// The pair of `node` under `smaller` and `larger`, each cut to the sites up to it.
fn pair(
    graph: &Graph<'_, Toy>,
    answers: &mut ToyAnswers,
    node: NodeId,
    (smaller, larger): (&Binding<Toy>, &Binding<Toy>),
) -> Pair {
    let (smaller, larger) = (graph.bound_at(node, smaller), graph.bound_at(node, larger));
    let of_smaller = reference(graph, answers, node, &smaller);
    let bump = Bump::new();
    let mut kept = Kept::new(graph, &bump);
    let mut content = |binding: &Binding<Toy>, name, answers: &mut ToyAnswers| {
        (kept.bound).content(kept.resting, node, binding, name, &Toy, answers)
    };
    let names = (graph.node(node).answered().iter())
        .map(|&name| {
            let known = content(&smaller, name, answers);
            (name, known, content(&larger, name, answers))
        })
        .collect();
    let (before, after) = (
        kept.answers(node, &smaller, answers),
        kept.answers(node, &larger, answers),
    );
    let span = |answer: &Option<_>| answer.map(|verdict: super::toy::Verdict| verdict.span);
    let owns = graph.node(node).owns().iter().copied();
    let answers = (owns.zip(before.iter().zip(&after)))
        .map(|(question, (before, after))| (question, span(before), span(after)))
        .collect();
    Pair {
        names,
        answers,
        smaller: of_smaller,
    }
}

/// A laid text, its answer function, and two bindings of its site names, the second larger.
type Drawn<'l> = (Graph<'l, Toy>, ToyAnswers, Binding<Toy>, Binding<Toy>);

/// A drawn text with its `Which` steps asking `Fits`, laid, with two bindings of its site names:
/// the first binds half of them, and the second also binds what the first leaves out, `share` of
/// it.
fn drawn(raw: Vec<u32>, share: (usize, usize), lent: &Lent) -> Option<Drawn<'_>> {
    let mut draw = Draw::new(raw);
    let mut text = toy_text(&mut draw, false);
    fitting(&mut draw.split(64), &mut text);
    let sites = text.names.len();
    let (graph, answers) = laid(&text, lent)?;
    let smaller = more(&mut draw, &graph, sites, &Binding::new(), (1, 2));
    let larger = more(&mut draw, &graph, sites, &smaller, share);
    Some((graph, answers, smaller, larger))
}

proptest! {
    #![proptest_config(config())]

    /// Content lies between bounds: a closed content an answered name has once every site name is
    /// bound lies between the bounds it had under a smaller binding.
    #[test]
    fn content_lies_between_bounds(raw in raw()) {
        let lent = Lent::default();
        let Some((graph, mut answers, smaller, full)) = drawn(raw, (1, 1), &lent) else { return Ok(()) };
        for node in nodes(&graph) {
            for (name, before, after) in pair(&graph, &mut answers, node, (&smaller, &full)).names {
                if let Known::Content(content) = after && closed(content) {
                    prop_assert!(narrows(before, after), "{name:?}: {content:?} outside {before:?}");
                }
            }
        }
    }

    /// Binding more only narrows: every answered name's bounds under a binding lie inside its
    /// bounds under a smaller one, names of an unresolved knot included, and a name with no
    /// content keeps none.
    #[test]
    fn binding_more_only_narrows(raw in raw()) {
        let lent = Lent::default();
        let Some((graph, mut answers, smaller, larger)) = drawn(raw, (1, 2), &lent) else { return Ok(()) };
        for node in nodes(&graph) {
            for (name, before, after) in pair(&graph, &mut answers, node, (&smaller, &larger)).names {
                prop_assert!(narrows(before, after), "{name:?}: {before:?} widened to {after:?}");
            }
        }
    }

    /// An answer given from bounds holds: each answer under a binding lies inside the answer under
    /// a smaller one, or is none where a name it reads is left with no content, so one decided
    /// stays decided as more is bound, and is the answer once every site name is bound. A
    /// question with no answer gets none as more is bound.
    #[test]
    fn an_answer_from_bounds_holds(raw in raw(), full in proptest::bool::ANY) {
        let share = if full { (1, 1) } else { (1, 2) };
        let lent = Lent::default();
        let Some((graph, mut answers, smaller, larger)) = drawn(raw, share, &lent) else { return Ok(()) };
        for node in nodes(&graph) {
            for (question, before, after) in pair(&graph, &mut answers, node, (&smaller, &larger)).answers {
                prop_assert!(holds(before, after), "{question:?}: {before:?} became {after:?}");
            }
        }
    }
}

/// The laws over bounds bite: over 1,024 drawn texts they narrow names inside a recursion and
/// out, see answers decided while a name they read is open, inside a recursion and out, see
/// names no content fits, and see answers a larger binding leaves with none. Each floor is about
/// half what the generators reach.
#[test]
fn bounds_bite() {
    let mut runner = TestRunner::deterministic();
    let strategy = raw();
    let (mut narrowed, mut narrowed_inside, mut nothing) = (0, 0, 0);
    let (mut decided, mut decided_inside, mut lost) = (0, 0, 0);
    for _ in 0..1024 {
        let raw = strategy
            .new_tree(&mut runner)
            .expect("a raw stream")
            .current();
        let lent = Lent::default();
        let Some((graph, mut answers, smaller, larger)) = drawn(raw, (1, 2), &lent) else {
            continue;
        };
        for node in nodes(&graph) {
            let pair = pair(&graph, &mut answers, node, (&smaller, &larger));
            for &(name, before, after) in &pair.names {
                if before != after && after != Known::Nothing {
                    narrowed += 1;
                    narrowed_inside += usize::from(graph.name_component(name).is_some());
                }
                nothing += usize::from(after == Known::Nothing);
            }
            let full = &pair.smaller.reached[0].full;
            for &(question, before, after) in &pair.answers {
                let reads = graph.question(question).reads().iter();
                let open = reads
                    .filter_map(|&read| full.get(read))
                    .any(|known| !matches!(known, Known::Content(content) if closed(content)));
                if before.is_some_and(|span| span.lo == span.hi) && open {
                    decided += 1;
                    decided_inside += usize::from(graph.question_component(question).is_some());
                }
                lost += usize::from(before.is_some() && after.is_none());
            }
        }
    }
    println!(
        "narrowed {narrowed} ({narrowed_inside} inside), nothing {nothing}, \
         decided from bounds {decided} ({decided_inside} inside), lost {lost}"
    );
    assert!(
        narrowed >= 226 && narrowed_inside >= 28,
        "{narrowed} {narrowed_inside}"
    );
    assert!(
        decided >= 100 && decided_inside >= 6,
        "{decided} {decided_inside}"
    );
    assert!(nothing >= 470 && lost >= 32, "{nothing} {lost}");
}

/// The span `question`'s owner answers it with under `binding`, from a fresh load, or `None`
/// where it has no answer.
fn answer_of(
    graph: &Graph<'_, Toy>,
    answers: &mut ToyAnswers,
    question: QuestionId,
    binding: &Binding<Toy>,
) -> Option<Span> {
    let owner = graph.question(question).owner();
    let position = graph.node(owner).owns().binary_search(&question);
    let bump = Bump::new();
    let mut kept = Kept::new(graph, &bump);
    let answer = kept.answers(owner, binding, answers)[position.expect("owned")];
    answer.map(|verdict| verdict.span)
}

/// `name` known to lie between `lower` and `upper`.
fn between(name: NameId, lower: Term, upper: Term) -> Known<Term> {
    Known::Between {
        name,
        bounds: Bounds { lower, upper },
    }
}

/// Two bindings of `x` that differ only in its lower bound are two views, filed apart, and a
/// probe of `x`'s leaf tells them apart.
#[test]
fn two_names_differing_only_in_a_lower_bound_get_two_views() {
    let mut case = Case::new();
    let body = case.text.body(case.text.root());
    let x = case.text.name(Site::Entry(body));
    let leaf = case.ask(Site::Entry(body), &[x], &[(x, Probe::Leaf)], 0);
    let lent = Lent::default();
    let (graph, mut answers) = case.lay(&lent);
    let entry = graph.entry(body);
    let upper = union(&[atom(1), atom(2)]);
    let [above, below] = [atom(1), union(&[])].map(|lower| {
        let mut binding = Binding::new();
        binding.know(x, between(x, lower, upper));
        binding
    });
    let bump = Bump::new();
    let mut kept = Kept::new(&graph, &bump);
    let spans = [&above, &below].map(|binding| {
        kept.answers(entry, binding, &mut answers)[0]
            .expect("answered")
            .span
    });
    assert_eq!(spans, [Span { lo: 1, hi: 2 }, Span { lo: 0, hi: 2 }]);
    assert_eq!(kept.resting_at(entry), 2);
    assert_eq!(graph.question(leaf).owner(), entry);
}

/// `y` lies under a list of `x`: unbound, its depth is anything; once `x` is bound, at most one
/// more than `x`'s.
#[test]
fn a_bound_narrows_as_its_mention_is_bound() {
    let mut case = Case::new();
    let body = case.text.body(case.text.root());
    let x = case.text.name(Site::Entry(body));
    let y = case.text.name(Site::Entry(body));
    let bounds = Bounds {
        lower: union(&[]),
        upper: list(name(x)),
    };
    case.text.bound(y, bounds);
    let depth = case.ask(Site::Entry(body), &[y], &[(y, Probe::Depth)], 0);
    let lent = Lent::default();
    let (graph, mut answers) = case.lay(&lent);
    let spans = [
        Binding::new(),
        bind(&[(x, atom(0))]),
        bind(&[(x, list(atom(0)))]),
    ]
    .map(|binding| answer_of(&graph, &mut answers, depth, &binding));
    let unbounded = Span {
        lo: 0,
        hi: Span::MAX,
    };
    assert_eq!(
        spans,
        [unbounded, Span { lo: 0, hi: 1 }, Span { lo: 0, hi: 2 }].map(Some)
    );
}

/// A knot's name read inside it is read at its declared bounds, so tight bounds decide what fits
/// them: `inside` asks whether `stepped`, a list of numbers or of strings, is one, and is answered
/// yes, and `stepped` lies above the empty list the two meet at. A name that waits on the run is
/// its own rigid, between both its own bounds.
#[test]
fn a_knot_and_a_rigid_keep_tight_bounds() {
    let lists_of = union(&[list(atom(NUMBER)), list(atom(STR))]);
    let Looped {
        mut case,
        body,
        x,
        call,
    } = looped();
    let entry = Site::Entry(body);
    let [stepped, relayed, next] = [(); 3].map(|_| case.text.answered_name());
    let tight = Bounds {
        lower: union(&[]),
        upper: lists_of,
    };
    case.text.bound(stepped, tight);
    let flip = case.ask(entry, &[next], &[(next, Probe::Leaf)], 2);
    case.text.answers(flip, 0, stepped, list(atom(NUMBER)));
    case.text.answers(flip, 1, stepped, list(atom(STR)));
    let fits = Probe::Fits(lists_of);
    let inside = case.ask(entry, &[stepped], &[(stepped, fits)], 1);
    case.text.answers(inside, 0, relayed, atom(NUMBER));
    case.text.answers_through(call, next, relayed);

    let callee = case.text.body(case.text.root());
    let c = case.text.name(Site::Entry(callee));
    let statement = case.text.statement(callee);
    let u = case.text.name(statement);
    let result = case.text.answered_name();
    let decide = case.ask(statement, &[u], &[(u, Probe::Leaf)], 1);
    case.text.answers(decide, 0, result, name(u));
    let top = case.text.statement(case.text.root());
    let waits = case.call(top, callee, vec![(c, atom(3))]);
    let rigid = case.text.answered_name();
    case.text.answers_through(waits, rigid, result);
    let lists = Bounds {
        lower: list(atom(3)),
        upper: union(&[list(atom(3)), list(list(atom(3)))]),
    };
    case.text.bound(rigid, lists);
    let depth = probe_at(&mut case, top, rigid, Probe::Depth);
    let lent = Lent::default();
    let (graph, mut answers) = case.lay(&lent);
    assert!(graph.question_component(inside).is_some());
    let in_loop = bind(&[(x, atom(NUMBER))]);
    assert_eq!(
        answer_of(&graph, &mut answers, inside, &in_loop),
        Some(Span::exact(1))
    );
    let node = graph.entry(body);
    let knotted = content_of(&graph, &mut answers, node, &in_loop, stepped);
    assert_eq!(ends(knotted), (list(union(&[])), lists_of));
    assert_eq!(
        answer_of(&graph, &mut answers, depth, &Binding::new()),
        Some(Span { lo: 1, hi: 2 })
    );
    let root = graph.root();
    let known = content_of(&graph, &mut answers, root, &Binding::new(), rigid);
    assert_eq!(ends(known), (lists.lower, lists.upper));
}

/// A question at `site` probing `name` with `probe`, deciding nothing.
fn probe_at(case: &mut Case, site: Site, name: NameId, probe: Probe) -> QuestionId {
    case.ask(site, &[name], &[(name, probe)], 0)
}

/// `PICK x` has three candidates, returning `0`, `1` and `5`, and picks by `x`'s leaf, which lies
/// in `0 | 1`: with `x` open the third can never be picked, so `picked` lies under `0 | 1`.
#[test]
fn pick_bounds_its_result_by_the_arms_still_possible() {
    let mut case = Case::new();
    let body = case.text.body(case.text.root());
    let x = case.text.name(Site::Entry(body));
    let zero_or_one = union(&[atom(0), atom(1)]);
    let bounds = Bounds {
        lower: union(&[]),
        upper: zero_or_one,
    };
    case.text.bound(x, bounds);
    let picked = case.text.answered_name();
    let pick = case.ask(Site::Entry(body), &[x], &[(x, Probe::Leaf)], 3);
    for (arm, leaf) in [0, 1, 5].into_iter().enumerate() {
        case.text.answers(pick, arm as u32, picked, atom(leaf));
    }
    let leaf = probe_at(&mut case, Site::Entry(body), picked, Probe::Leaf);
    let lent = Lent::default();
    let (graph, mut answers) = case.lay(&lent);
    let entry = graph.entry(body);
    let open = Binding::new();
    assert_eq!(
        content_of(&graph, &mut answers, entry, &open, picked),
        between(picked, union(&[]), zero_or_one)
    );
    assert_eq!(
        answer_of(&graph, &mut answers, leaf, &open),
        Some(Span { lo: 0, hi: 1 })
    );
    let one = bind(&[(x, atom(1))]);
    assert_eq!(
        answer_of(&graph, &mut answers, leaf, &one),
        Some(Span::exact(1))
    );
}

/// `PING x :Elt` returns what `SEND x` does. `SEND` on a `Number` calls `PING` again, on a `Str`
/// it returns a list of numbers, and each declares that it returns one. With `Elt` open or a
/// `Number`, `PING`'s result is known to lie under a list of numbers, though the recursion never
/// resolves; with `Elt` a `Str`, it is one.
#[test]
fn ping_and_send_keep_what_send_declares() {
    let mut case = Case::new();
    let root = case.text.root();
    let ping = case.text.body(root);
    let send = case.text.body(root);
    let px = case.text.name(Site::Entry(ping));
    let sn = case.text.name(Site::Entry(send));
    let [pinged, sent] = [(); 2].map(|_| case.text.answered_name());
    let elt = Bounds {
        lower: union(&[]),
        upper: union(&[atom(NUMBER), atom(STR)]),
    };
    case.text.bound(px, elt);
    let numbers = list(atom(NUMBER));
    let declared = Bounds {
        lower: union(&[]),
        upper: numbers,
    };
    case.text.bound(sent, declared);
    let to_send = case.call(Site::Entry(ping), send, vec![(sn, name(px))]);
    case.text.answers_through(to_send, pinged, sent);
    let by_type = case.ask(Site::Entry(send), &[sn], &[(sn, Probe::Leaf)], 2);
    let again = case.text.passes(by_type, 0, ping, vec![(px, name(sn))]);
    case.text.answers_through(again, sent, pinged);
    case.text.answers(by_type, 1, sent, numbers);
    let lent = Lent::default();
    let (graph, mut answers) = case.lay(&lent);
    let entry = graph.entry(ping);
    let at_most = between(pinged, union(&[]), numbers);
    for binding in [Binding::new(), bind(&[(px, atom(NUMBER))])] {
        let known = content_of(&graph, &mut answers, entry, &binding, pinged);
        assert_eq!(ends(known), ends(at_most), "under {binding:?}");
    }
    let strs = bind(&[(px, atom(STR))]);
    assert_eq!(
        content_of(&graph, &mut answers, entry, &strs, pinged),
        Known::Content(numbers)
    );
}

/// `b` is `0` on either arm of a question reading `a`, and `a` takes `b` through the self-call:
/// `b` comes to one content through `a`, which is unresolved, so `a` is not given it and stays
/// its own rigid between what `b` declares.
#[test]
fn a_name_that_comes_to_one_content_through_an_unresolved_one_stays_unresolved() {
    let Looped {
        mut case,
        body,
        x,
        call,
    } = looped();
    let entry = Site::Entry(body);
    let [a, b] = [(); 2].map(|_| case.text.answered_name());
    let decide = case.ask(entry, &[a], &[(a, Probe::Leaf)], 2);
    case.text.answers(decide, 0, b, atom(0));
    case.text.answers(decide, 1, b, atom(0));
    case.text.answers_through(call, a, b);
    let of_a = probe_at(&mut case, entry, a, Probe::Leaf);
    let of_b = probe_at(&mut case, entry, b, Probe::Leaf);
    let lent = Lent::default();
    let (graph, mut answers) = case.lay(&lent);
    let node = graph.entry(body);
    let binding = bind(&[(x, atom(NUMBER))]);
    assert_eq!(
        content_of(&graph, &mut answers, node, &binding, b),
        Known::Content(atom(0))
    );
    assert_eq!(
        answer_of(&graph, &mut answers, of_b, &binding),
        Some(Span::exact(0))
    );
    assert_eq!(
        answer_of(&graph, &mut answers, of_a, &binding),
        Some(Span { lo: 0, hi: 255 })
    );
}

/// `a` is `x`, which lies under `0`, and declares that it lies above `1`: no content fits it, nor
/// `b`, a list of `a`, and a probe of `b` has no answer.
#[test]
fn crossed_bounds_leave_no_content() {
    let mut case = Case::new();
    let body = case.text.body(case.text.root());
    let entry = Site::Entry(body);
    let x = case.text.name(entry);
    let under_zero = Bounds {
        lower: union(&[]),
        upper: atom(0),
    };
    case.text.bound(x, under_zero);
    let [a, b] = [(); 2].map(|_| case.text.answered_name());
    case.text.answers_at(entry, a, name(x));
    let above_one = Bounds {
        lower: atom(1),
        upper: any(),
    };
    case.text.bound(a, above_one);
    case.text.answers_at(entry, b, list(name(a)));
    let leaf = probe_at(&mut case, entry, b, Probe::Leaf);
    let lent = Lent::default();
    let (graph, mut answers) = case.lay(&lent);
    let node = graph.entry(body);
    let open = Binding::new();
    for name in [a, b] {
        assert_eq!(
            content_of(&graph, &mut answers, node, &open, name),
            Known::Nothing
        );
    }
    assert_eq!(answer_of(&graph, &mut answers, leaf, &open), None);
}

/// A knot that carries one type gives its members one content, so where one member's bounds
/// leave that content out, no member has one: in `L`, `result` is `Str` or `rest`, and `rest`
/// takes `result` through the tail call. Declared under `Number`, `result` has no content, nor
/// has `rest`, whose own bounds are wide, and a probe of `rest` has no answer; declared under
/// `Number | Str`, both are `Str`.
#[test]
fn a_knot_whose_type_leaves_one_members_bounds_leaves_every_member_no_content() {
    for (upper, content) in [
        (atom(NUMBER), Known::Nothing),
        (union(&[atom(NUMBER), atom(STR)]), Known::Content(atom(STR))),
    ] {
        let Looped {
            mut case,
            body,
            x,
            call,
        } = looped();
        let [result, rest] = [(); 2].map(|_| case.text.answered_name());
        case.text.answers_through(call, rest, result);
        let matched = case.text.statement(body);
        case.text
            .answers_at(matched, result, union(&[atom(STR), name(rest)]));
        let bounds = Bounds {
            lower: union(&[]),
            upper,
        };
        case.text.bound(result, bounds);
        let leaf = probe_at(&mut case, matched, rest, Probe::Leaf);
        let lent = Lent::default();
        let (graph, mut answers) = case.lay(&lent);
        let node = graph.entry(body);
        let binding = bind(&[(x, atom(NUMBER))]);
        for name in [result, rest] {
            let known = content_of(&graph, &mut answers, node, &binding, name);
            assert_eq!(known, content, "{name:?} under {upper:?}");
        }
        let answered = answer_of(&graph, &mut answers, leaf, &binding);
        assert_eq!(answered.is_some(), content != Known::Nothing);
    }
}

/// A call reads what the bounds of the names it maps mention: `c` is `0` at the root, `y`, the
/// entry name of `f`, is declared above `c`, and `f`'s `t` is `y`; `g`'s entry calls `f` with
/// `y` as its own `x`, and `g`'s `r` takes `t`. With `c` given and `x` bound to a list of `0`,
/// `y` does not lie above `c`, so it has no content, the call is not followed and `r` has none;
/// with `x` bound to `0`, `r` is `0`.
#[test]
fn a_call_reads_what_its_mapped_names_bounds_mention() {
    let mut case = Case::new();
    let root = case.text.root();
    let c = case.text.answered_name();
    case.text.answers_at(Site::Entry(root), c, atom(0));
    let f = case.text.body(root);
    let y = case.text.name(Site::Entry(f));
    let above_c = Bounds {
        lower: name(c),
        upper: any(),
    };
    case.text.bound(y, above_c);
    let t = case.text.answered_name();
    case.text.answers_at(Site::Entry(f), t, name(y));
    let g = case.text.body(root);
    let x = case.text.name(Site::Entry(g));
    let call = case.call(Site::Entry(g), f, vec![(y, name(x))]);
    let r = case.text.answered_name();
    case.text.answers_through(call, r, t);
    let lent = Lent::default();
    let (graph, mut answers) = case.lay(&lent);
    assert!(graph.edge(call).passes().contains(&c));
    let node = graph.entry(g);
    for (bound, content) in [
        (list(atom(0)), Known::Nothing),
        (atom(0), Known::Content(atom(0))),
    ] {
        let mut binding = bind(&[(x, bound)]);
        binding.bind(c, atom(0));
        let known = content_of(&graph, &mut answers, node, &binding, r);
        assert_eq!(known, content, "under {binding:?}");
    }
}

/// A mapped name the domain cannot compute is left at its declared bounds: `f`'s entry names are
/// `y`, mapped `Peel` of `g`'s `x`, which the toy cannot apply to a union, and `z`, mapped `0`;
/// `f`'s `t` is `z`, whatever `y` is, and `g`'s `r` takes `t`. With `x` bound to `0 | 1`, `y`
/// declared between `1` and `0` has no content, so the call is not followed and `r` has none;
/// declared wide, `y` is left out and `r` is `0`.
#[test]
fn a_mapping_the_domain_cannot_compute_leaves_its_name_at_its_bounds() {
    let crossed = Bounds {
        lower: atom(1),
        upper: atom(0),
    };
    for (bounds, content) in [(crossed, Known::Nothing), (wide(), Known::Content(atom(0)))] {
        let mut case = Case::new();
        let root = case.text.root();
        let f = case.text.body(root);
        let y = case.text.name(Site::Entry(f));
        case.text.bound(y, bounds);
        let z = case.text.name(Site::Entry(f));
        let t = case.text.answered_name();
        case.text.answers_at(Site::Entry(f), t, name(z));
        let g = case.text.body(root);
        let x = case.text.name(Site::Entry(g));
        let call = case.call(Site::Entry(g), f, vec![(y, peel(name(x))), (z, atom(0))]);
        let r = case.text.answered_name();
        case.text.answers_through(call, r, t);
        let lent = Lent::default();
        let (graph, mut answers) = case.lay(&lent);
        let binding = bind(&[(x, union(&[atom(0), atom(1)]))]);
        let known = content_of(&graph, &mut answers, graph.entry(g), &binding, r);
        assert_eq!(known, content, "y declared {bounds:?}");
    }
}

/// A knot that carries one type has no content where an alternative it reaches from outside
/// mentions a name with none: in `L`, `result` is `y` or `rest`, `rest` takes `result` through
/// the tail call, and `y`, bound outside `L`, lies under `0`. With `y` bound to `1`, `y` has no
/// content, nor have `result` and `rest`; with `y` bound to `0`, both are `0`.
#[test]
fn a_knot_reaching_a_name_with_no_content_has_none() {
    let Looped {
        mut case,
        body,
        x,
        call,
    } = looped();
    let top = case.text.statement(case.text.root());
    let y = case.text.name(top);
    let under_zero = Bounds {
        lower: union(&[]),
        upper: atom(0),
    };
    case.text.bound(y, under_zero);
    let [result, rest] = [(); 2].map(|_| case.text.answered_name());
    case.text.answers_through(call, rest, result);
    let matched = case.text.statement(body);
    case.text
        .answers_at(matched, result, union(&[name(y), name(rest)]));
    let lent = Lent::default();
    let (graph, mut answers) = case.lay(&lent);
    let node = graph.entry(body);
    for (bound, content) in [
        (atom(1), Known::Nothing),
        (atom(0), Known::Content(atom(0))),
    ] {
        let binding = bind(&[(x, atom(NUMBER)), (y, bound)]);
        for name in [result, rest] {
            let known = content_of(&graph, &mut answers, node, &binding, name);
            assert_eq!(known, content, "{name:?} under {binding:?}");
        }
    }
}

/// A name declared at one content is that content, rigids and all, where what is worked out for
/// it holds that content between its ends: the ends alone would lose the rigid. Kept again, it
/// stays so; a declared content outside what is worked out still leaves none.
#[test]
fn a_name_declared_at_one_content_is_that_content() {
    let (site, typed) = (NameId::new(0), NameId::new(1));
    let never = union(&[]);
    let held = Bounds {
        lower: never,
        upper: atom(2),
    };
    let point = list(list(rigid(site, held)));
    let declared = || Known::Content(point);
    let worked_out = between(typed, list(list(never)), list(list(atom(2))));
    let kept = worked_out.within(&Toy, typed, declared);
    assert_eq!(kept, Known::Content(point));
    assert_eq!(kept.within(&Toy, typed, declared), Known::Content(point));
    let outside = between(typed, list(atom(2)), list(atom(2)));
    assert_eq!(outside.within(&Toy, typed, declared), Known::Nothing);
}

/// A name declared at the widest bounds keeps what it is given without reading them, since no
/// content lies outside them; a name declared narrower is checked against its bounds.
#[test]
fn a_name_declared_widest_keeps_what_it_is_given_unread() {
    let mut case = Case::new();
    let body = case.text.body(case.text.root());
    let [widest, narrower] = [(); 2].map(|_| case.text.name(Site::Entry(body)));
    let upper = atom(NUMBER);
    case.text.bound(
        narrower,
        Bounds {
            lower: union(&[]),
            upper,
        },
    );
    let plan = [(widest, Probe::Leaf), (narrower, Probe::Leaf)];
    case.ask(Site::Entry(body), &[widest, narrower], &plan, 0);
    let lent = Lent::default();
    let (graph, _) = case.lay(&lent);
    let given = Known::Content(atom(STR));
    let unread = || panic!("a name declared widest reads no bounds");
    assert_eq!(graph.kept(&Toy, widest, given, unread), given);
    let declared = || {
        Known::between(
            &Toy,
            narrower,
            Bounds {
                lower: union(&[]),
                upper,
            },
        )
    };
    assert_eq!(graph.kept(&Toy, narrower, given, declared), Known::Nothing);
}
