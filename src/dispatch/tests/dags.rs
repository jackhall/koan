//! Types shaped as DAGs: `r{level}` pairs two `r{level - 1}`, so its type has one node per level
//! and twice the paths. The load's type walks enter each node once, not each path: these count the
//! nodes they enter, through the lattice's counters, at 4, 8 and 12 levels, so a walk that goes
//! back to following paths fails an assertion rather than exhausting memory. The lay's reads, the
//! walk's reads of derived names and derived names' spellings are counted alike: the terms the
//! lay follows, the terms whose leaves the walk works out, and the operands the spellings write.

use std::cell::Cell;
use std::thread::LocalKey;

use super::statics::loaded;
use crate::build::lay::FOLLOWED;
use crate::dispatch::walk::LEAVES_FILLED;
use crate::elaborate::judge::{NEVER_CALLS, NEVER_READS};
use crate::scope::SPELLED;
use crate::type_lattice::{REBUILDS, REBUILT, VISITED};

/// `SIG Counter` and `MODULE ints`, which fits it.
pub(super) const COUNTER: &str = "SIG Counter FOR ALL #[Carrier] = \
                       #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]\n\
                       MODULE ints = ((LET zero = 0) \
                       (LET succ = (FN :{x :Number} -> Number = #(x + 1))))\n";

/// `(LET r0 = <base>)` and `levels` bindings pairing the one before, each indented to sit in a
/// body.
pub(super) fn paired(base: &str, levels: usize) -> String {
    let mut lines = format!("  (LET r0 = {base})\n");
    for level in 1..=levels {
        let below = level - 1;
        lines += &format!("  (LET r{level} = {{a = r{below}, b = r{below}}})\n");
    }
    lines
}

/// `LET Al0 = Number` and `levels` type aliases pairing the one before, and `LET r…` values of
/// those types, at top level.
fn aliased(levels: usize) -> String {
    let mut lines = String::from("LET Al0 = Number\nLET r0 = 1\n");
    for level in 1..=levels {
        let below = level - 1;
        lines += &format!("LET Al{level} = :{{a :Al{below}, b :Al{below}}}\n");
        lines += &format!("LET r{level} = {{a = r{below}, b = r{below}}}\n");
    }
    lines
}

/// A program written at a size: a depth, a count of levels or of bindings.
pub(super) type Source = fn(usize) -> String;

/// What `count` grew by while each of the programs `source` writes at 4, 8 and 12 levels loaded.
fn counted(count: &'static LocalKey<Cell<usize>>, source: impl Fn(usize) -> String) -> [usize; 3] {
    counted_at([4, 8, 12], count, source)
}

/// What `count` grew by while each of the programs `source` writes at `sizes` loaded.
pub(super) fn counted_at(
    sizes: [usize; 3],
    count: &'static LocalKey<Cell<usize>>,
    source: impl Fn(usize) -> String,
) -> [usize; 3] {
    sizes.map(|levels| {
        let source = source(levels);
        let before = count.with(Cell::get);
        loaded(&source, |_| ());
        count.with(Cell::get) - before
    })
}

/// The nodes each rebuild entered, on average, while each program loaded.
fn per_rebuild(source: impl Fn(usize) -> String) -> [usize; 3] {
    let nodes = counted(&REBUILT, &source);
    let rebuilds = counted(&REBUILDS, &source);
    [0, 1, 2].map(|at| nodes[at] / rebuilds[at].max(1))
}

fn assert_flat(what: &str, [at4, at8, at12]: [usize; 3]) {
    assert!(
        at4 == at8 && at8 == at12,
        "{what} grow with the levels: {at4} at 4, {at8} at 8, {at12} at 12"
    );
}

pub(super) fn assert_linear(what: &str, [at4, at8, at12]: [usize; 3]) {
    let (first, second) = (at8 - at4, at12 - at8);
    assert!(
        second <= first + first / 8,
        "{what} grow faster than linearly: {at4} at 4, {at8} at 8, {at12} at 12"
    );
}

/// `f`'s body pairs values over `m.zero`, and the call closes it under `m`'s binding. Each
/// closing rebuilds a type of one node per level; the closings grow by one per level, so the
/// total is quadratic and the guard reads each rebuild's share.
#[test]
fn a_call_over_values_sharing_a_subtree_rebuilds_each_node_once() {
    assert_linear(
        "nodes per rebuild",
        per_rebuild(|levels| {
            format!(
                "{COUNTER}LET f = (FN :{{m :Counter}} -> Str = #(\n{}  \"done\"))\n\
                 PRINT (f {{m = ints}})",
                paired("m.zero", levels)
            )
        }),
    );
}

/// The same pairing over a generic expression shape's own variable.
#[test]
fn a_generic_body_sharing_a_subtree_rebuilds_each_node_once() {
    assert_linear(
        "nodes per rebuild",
        per_rebuild(|levels| {
            format!(
                "EXPR FOR ALL #[Elt] #(TRY x :Elt) -> Str = #(\n{}  \"done\")\nPRINT (TRY 3)",
                paired("x", levels)
            )
        }),
    );
}

/// A slot typed at an alias DAG beside one typed at a variable: no walk that seeks variables
/// enters the alias.
#[test]
fn a_call_beside_a_closed_dag_enters_none_of_it() {
    let source = |levels| {
        format!(
            "{}EXPR FOR ALL #[Elt] #(TRY x :Elt WITH y :Al{levels}) -> Elt = #(x)\n\
             PRINT (TRY 3 WITH r{levels})",
            aliased(levels)
        )
    };
    assert_flat("nodes rebuilt", counted(&REBUILT, source));
    assert_flat("nodes visited", counted(&VISITED, source));
}

/// A parameter typed at applications nested in each other's pins, over `m.Carrier`: each pin is
/// read from both sides once, not once per path down the pins above it.
#[test]
fn nested_applications_read_each_pin_once() {
    assert_linear(
        "nodes rebuilt",
        counted(&REBUILT, |levels| {
            let mut pin = "(m.Carrier)".to_string();
            for _ in 0..levels {
                pin = format!("(Holder WITH {{Elem = {pin}}})");
            }
            format!(
                "{COUNTER}SIG Holder FOR ALL #[Elem] = #[(VAL zero :Elem)]\n\
                 LET f = (FN :{{m :Counter, x :{pin}}} -> Str = #(\"done\"))\nPRINT 1"
            )
        }),
    );
}

/// A view whose member is typed at an alias DAG: the probe for an unpinned signature has no flag
/// to stop on, so it enters each shared node once.
#[test]
fn a_view_over_a_closed_dag_enters_each_node_once() {
    assert_linear(
        "nodes visited",
        counted(&VISITED, |levels| {
            format!(
                "{}SIG Holder = #[(VAL item :Al{levels})]\nMODULE h = ((LET item = r{levels}))\n\
                 LET v = (h :| Holder)\nLET q = v.item\nPRINT 1",
                aliased(levels)
            )
        }),
    );
}

/// `outer`'s body nests `depth` modules over its parameter `m`, the innermost a view of it, and
/// reads a value through every module.
fn nested_modules(depth: usize) -> String {
    let mut body = String::from("(LET v = (m :| Counter))");
    for level in (0..depth).rev() {
        body = format!("(MODULE b{level} OVER #[m] = {body})");
    }
    let path = (0..depth)
        .map(|level| format!("b{level}"))
        .collect::<Vec<_>>();
    format!(
        "{COUNTER}LET outer = (FN :{{m :Counter}} -> Str = #(\n  {body}\n  \
         (LET x0 = {}.v.zero)\n  \"done\"))\nPRINT 1",
        path.join(".")
    )
}

/// `f`'s body pairs `m.zero` through a generic expression shape, `levels` times.
fn paired_through_a_shape(levels: usize) -> String {
    let mut lines = String::from("  (LET d0 = m.zero)\n");
    for level in 1..=levels {
        let below = level - 1;
        lines += &format!("  (LET d{level} = (PAIR d{below} AND d{below}))\n");
    }
    format!(
        "{COUNTER}EXPR FOR ALL #[Elt] #(PAIR a :Elt AND b :Elt) -> :{{a :Elt, b :Elt}} = \
         #({{a = a, b = b}})\n\
         LET f = (FN :{{m :Counter}} -> Str = #(\n{lines}  \"done\"))\nPRINT 1"
    )
}

/// A slot typed at a record holding an alias DAG beside `m.Carrier`.
fn beside_an_alias(levels: usize) -> String {
    format!(
        "{COUNTER}{}LET f = (FN :{{m :Counter, x :{{big :Al{levels}, c :(m.Carrier)}}}} -> Str = \
         #(\"done\"))\nPRINT 1",
        aliased(levels)
    )
}

/// The lay follows each derived term once per load, not once per read that meets it, the walk
/// works out each term's leaves once, and a derived name's spelling writes each type it reads
/// once, as an operand, so all three grow linearly in a program's depth or bindings; beside an alias DAG, a spelling's operands do not grow.
#[test]
fn the_lay_and_the_spellings_meet_each_derived_term_once() {
    let programs: [(&str, [usize; 3], Source); 2] = [
        ("nested modules", [2, 4, 6], nested_modules),
        (
            "values paired through a shape",
            [4, 8, 12],
            paired_through_a_shape,
        ),
    ];
    for (what, sizes, source) in programs {
        assert_linear(
            &format!("terms the lay follows over {what}"),
            counted_at(sizes, &FOLLOWED, source),
        );
        assert_linear(
            &format!("operands the spellings write over {what}"),
            counted_at(sizes, &SPELLED, source),
        );
        assert_linear(
            &format!("terms whose leaves the walk works out over {what}"),
            counted_at(sizes, &LEAVES_FILLED, source),
        );
    }
    assert_flat(
        "operands the spellings write beside an alias DAG",
        counted(&SPELLED, beside_an_alias),
    );
}

/// Whether a type is `Never` wherever a binding makes a bound `Never` reads each type below it
/// once per read: the terms of nested modules share the terms they read, so a read down every
/// path doubles per level. The reads grow by a few per level, so the total is quadratic and the
/// guard reads each read's share, as [`per_rebuild`] does.
#[test]
fn a_read_of_whether_a_type_is_never_reads_each_term_once() {
    let sizes = [8, 16, 24];
    let nodes = counted_at(sizes, &NEVER_READS, nested_modules);
    let reads = counted_at(sizes, &NEVER_CALLS, nested_modules);
    assert_linear(
        "nodes each read of `Never` reads over nested modules",
        [0, 1, 2].map(|at| nodes[at] / reads[at].max(1)),
    );
}
