//! Uses of many candidates and `MATCH`es of many arms: ranking `n` of them asks of `n²` pairs, and
//! what the load and the run do over one grows no faster, however many types and calls read its
//! decision.

use crate::program::{CellSubstrate, Ran};
use crate::scope::{PAIRING, REBOUND, REWRITTEN};
use crate::values::BuildBudget;

use super::selection::overloads;
use super::{Koan, WRITTEN, output};

/// What one of a program's two halves did: the bytes it asked the heap for, the types it read and
/// the pairs' asks it built over selections and arm choices, and the types it closed.
#[derive(Clone, Copy, Debug)]
struct Did {
    bytes: usize,
    read: usize,
    paired: usize,
    closed: usize,
}

/// What running `work` did, beside what it gave.
fn did<R>(work: impl FnOnce() -> R) -> (Did, R) {
    PAIRING.set([0; 2]);
    REWRITTEN.set(0);
    REBOUND.set(0);
    let before = crate::tests::allocated_bytes();
    let given = work();
    let bytes = (crate::tests::allocated_bytes() - before) as usize;
    let [read, paired] = PAIRING.get();
    let closed = REWRITTEN.get() + REBOUND.get();
    (
        Did {
            bytes,
            read,
            paired,
            closed,
        },
        given,
    )
}

/// What the load of `source` did, then its run, which writes `expected`.
fn halves(source: &str, expected: &str) -> [Did; 2] {
    WRITTEN.take();
    let (load, loaded) =
        did(|| CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output()));
    let mut substrate = loaded.unwrap_or_else(|error| panic!("the program loads: {error}"));
    let (run, outcome) = did(|| substrate.with(|running| running.ran()));
    assert!(matches!(outcome, Ok(Ran::Completed)));
    assert_eq!(WRITTEN.take(), [expected]);
    [load, run]
}

/// Assert that each half of `source`, writing `expected`, grows at most quadratically over 16 to 64:
/// it asks of each pair at most four times, and each other count grows by 4.5 times or less at
/// each doubling.
fn assert_quadratic(source: impl Fn(usize) -> String, expected: &str) {
    let sizes = [16, 32, 64].map(|n| halves(&source(n), expected));
    for (n, halves) in [16, 32, 64].into_iter().zip(sizes) {
        let [load, run] = halves.map(|did| did.paired);
        assert!(
            load <= 4 * n * n && run <= 4 * n * n,
            "each half asks of a pair a few times: {load} and {run} asks over {n}"
        );
    }
    for (half, name) in ["load", "run"].into_iter().enumerate() {
        for (count, what) in [
            (|did: &Did| did.bytes) as fn(&Did) -> usize,
            |did| did.read,
            |did| did.closed,
        ]
        .into_iter()
        .zip(["bytes", "types read", "types closed"])
        {
            let [at16, at32, at64] = sizes.map(|halves| count(&halves[half]));
            assert!(
                2 * at32 <= 9 * at16 && 2 * at64 <= 9 * at32,
                "the {name}'s {what} grow faster than quadratically: {at16} at 16, {at32} at 32, \
                 {at64} at 64"
            );
        }
    }
}

#[test]
fn a_use_of_open_candidates_costs_no_more_than_their_pairs() {
    assert_quadratic(overloads, "5");
}

/// Each candidate's shape is written over a name the call binds, so a binding ranks every pair.
#[test]
fn a_use_of_candidates_over_a_name_costs_no_more_than_their_pairs() {
    let source = |n: usize| {
        let types: String = (0..n)
            .map(|at| format!("NEWTYPE Ty{at} = Number\n"))
            .collect();
        let overloads: String = (0..n)
            .map(|at| format!("  (EXPR #(PICK z :{{a :Other, b :Ty{at}}}) -> Number = #({at}))\n"))
            .collect();
        format!(
            "{types}EXPR FOR ALL #[Elt Other] #(TRY x :Elt AND y :Other) -> Number = \
             #(\n{overloads}  (PICK x)\n)\nPRINT (TRY {{a = 1, b = (Ty5 3)}} AND 1)"
        )
    };
    assert_quadratic(source, "5");
}

/// A `MATCH` holds at most 64 arms, its default's among them.
#[test]
fn a_match_of_open_arms_costs_no_more_than_their_pairs() {
    let source = |n: usize| {
        let types: String = (0..n)
            .map(|at| format!("NEWTYPE Ty{at} = Number\n"))
            .collect();
        let arms: String = (0..n - 1).map(|at| format!(":Ty{at}: ({at}), ")).collect();
        format!(
            "{types}EXPR FOR ALL #[Elt] #(TRY x :Elt) -> Number = #(\n  \
             MATCH x WITH #{{{arms}_: (0)}}\n)\nPRINT (TRY (Ty5 3))"
        )
    };
    assert_quadratic(source, "5");
}
