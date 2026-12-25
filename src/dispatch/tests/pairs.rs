//! Uses of many candidates and `MATCH`es of many arms: ranking `n` of them asks of `n²` pairs, and
//! what the load and the run do over one grows no faster, however many types and calls read its
//! decision. Modules each built from two of the ones before cost a frame no more than their number.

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

/// Each candidate's shape but the one taking anything is written over a name the call binds, so a
/// binding ranks every pair.
#[test]
fn a_use_of_candidates_over_a_name_costs_no_more_than_their_pairs() {
    let source = |n: usize| {
        let types: String = (0..n)
            .map(|at| format!("NEWTYPE Ty{at} = Number\n"))
            .collect();
        let overloads: String = (1..n)
            .map(|at| format!("  (EXPR #(PICK z :{{a :Other, b :Ty{at}}}) -> Number = #({at}))\n"))
            .collect();
        format!(
            "{types}EXPR FOR ALL #[Elt Other] #(TRY x :Elt AND y :Other) -> Number = \
             #(\n  (EXPR FOR ALL #[Rest] #(PICK z :Rest) -> Number = #(0))\n{overloads}  (PICK x)\n)\nPRINT (TRY {{a = 1, b = (Ty5 3)}} AND 1)"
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

/// Each step holds two modules, each built from both of the step before, so a frame that read a
/// module it holds through the ends of the ones it is built from would read twice as many at each
/// step.
#[test]
fn modules_each_built_from_the_two_before_are_closed_once_each() {
    let source = |steps: usize| {
        let later: String = (1..steps)
            .map(|at| {
                let before = at - 1;
                format!(
                    "  LET a{at} = (PICK a{before} b{before})\n  \
                     LET b{at} = (PICK b{before} a{before})\n"
                )
            })
            .collect();
        let last = steps - 1;
        format!(
            "SIG Holds FOR ALL #[Zero] = #[(VAL zero :Zero)]\n\
             EXPR #(MK x :Number) -> (Holds WITH {{Zero = Number}}) = #(\n  \
             MODULE built OVER #[x] = (LET zero = x)\n  built\n)\n\
             EXPR #(MK x :Str) -> (Holds WITH {{Zero = Str}}) = #(\n  \
             MODULE built OVER #[x] = (LET zero = x)\n  built\n)\n\
             EXPR FOR ALL #[Kind] #(MK x :Kind) -> (Holds WITH {{Zero = Kind}}) = #(\n  \
             MODULE built OVER #[x] = (LET zero = x)\n  built\n)\n\
             EXPR FOR ALL #[Left Right] #(PICK l :Left r :Right) -> (Left | Right) = #(l)\n\
             EXPR FOR ALL #[Elt] #(GO x :Elt) -> Str = #(\n  \
             LET a0 = (MK x)\n  LET b0 = (MK x)\n{later}  PRINT a{last}.zero\n)\n\
             GO 1"
        )
    };
    let [at4, at8, at16] = [4, 8, 16].map(|steps| halves(&source(steps), "1")[1].closed);
    assert!(
        at8 <= 3 * at4 && at16 <= 3 * at8,
        "the run closes more types than the modules it holds: {at4} at 4 steps, {at8} at 8, \
         {at16} at 16"
    );
}
