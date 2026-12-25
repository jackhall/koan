//! Priority classes: a bucket declaration ranks the definitions that see it, two declarations of
//! one ranking are one, a ranking is part of the shape type, and two rankings that meet are
//! refused wherever they meet.

use std::cell::RefCell;

use crate::memory::Bump;
use crate::program::{CellSubstrate, KBirth, KBundle, KState};
use crate::scheduler::{Action, Step, StepError};
use crate::scope::{Coordinate, Target};
use crate::type_lattice::{FitsFailure, sig_fits};

use super::super::Koan;
use super::{output, run};
use crate::values::BuildBudget;

/// Two `MOVE` definitions that rank opposite ways under the two orders.
const MOVES: &str = "EXPR #(MOVE x :(Number | Str) TO y :Number) -> Str = #(\"to a number\")\n\
                     EXPR #(MOVE x :Number TO y :(Number | Str)) -> Str = #(\"from a number\")\n\
                     PRINT (MOVE 1 TO 1)";

#[test]
fn a_definition_takes_the_ranking_of_the_declaration_it_sees() {
    assert_eq!(run(MOVES), "from a number", "written order ranks `x` first");
    assert_eq!(
        run(&format!("EXPR #(MOVE 2 TO 1)\n{MOVES}")),
        "to a number",
        "the declaration ranks `y` first"
    );
}

#[test]
fn two_declarations_of_one_ranking_are_one() {
    assert_eq!(
        run(&format!(
            "EXPR #(MOVE 2 TO 1)\nEXPR #(MOVE 20 TO 10)\n{MOVES}"
        )),
        "to a number"
    );
}

#[test]
fn a_declaration_is_no_candidate() {
    assert_eq!(
        run("EXPR #(MOVE 2 TO 1)\nMOVE 1 TO 2"),
        "load: <test>:2:1: `MOVE _ TO _` has no overload visible here"
    );
}

#[test]
fn rankings_that_disagree_are_refused_where_they_meet() {
    let refused = |line: u32, column: u32| {
        format!("load: <test>:{line}:{column}: `MOVE _ TO _` is ranked two ways here")
    };
    assert_eq!(
        run(&format!(
            "EXPR #(MOVE 2 TO 1)\nEXPR #(MOVE 1 TO 2)\n{MOVES}"
        )),
        refused(2, 1),
        "a declaration that sees another"
    );
    assert_eq!(
        run(&format!("{MOVES}\nEXPR #(MOVE 2 TO 1)")),
        refused(4, 1),
        "a declaration that sees a definition carrying written order"
    );
    assert_eq!(
        run(
            "EXPR #(OUTER) -> Str = #(\n  EXPR #(MOVE 2 TO 1)\n  MOVE 1 TO 2\n)\n\
             EXPR #(MOVE x :(Number | Str) TO y :(Number | Str)) -> Number = #(1)"
        ),
        refused(2, 3),
        "an inner declaration does not shadow an outer definition"
    );
    assert_eq!(
        run(
            "MODULE m = (EXPR #(MOVE x :(Number | Str) TO y :(Number | Str)) -> :(Number | Str) = #(y))\n\
             LET q = #((EXPR #(MOVE 2 TO 1)) (EXPR #(MOVE x :Str TO y :Str) -> Str = #(x)) \
             (MOVE 1 TO 2))\n\
             PRINT (EVAL (q USING m) -> :(Number | Str))"
        ),
        "error: MOVE _ TO _ is ranked two ways",
        "a `USING` fill"
    );
}

#[test]
fn a_ranking_is_part_of_the_shape_type() {
    let source = "PRINT (:(EXPR #(MOVE 2 :Any TO 1 :Any) -> Any) == \
                  :(EXPR #(MOVE 20 :Any TO 10 :Any) -> Any))\n\
                  PRINT (:(EXPR #(MOVE 2 :Any TO 1 :Any) -> Any) == \
                  :(EXPR #(MOVE _ :Any TO _ :Any) -> Any))\n\
                  PRINT :(EXPR #(MOVE 2 :Any TO 1 :Any) -> Any)";
    assert_eq!(
        run(source),
        "true\nfalse\n:(EXPR #(MOVE 2 :Any TO 1 :Any) -> Any)"
    );
}

thread_local! {
    /// What [`ascribing`] found.
    static ASCRIBED: RefCell<String> = const { RefCell::new(String::new()) };
}

/// A root work over the top level's resting view: whether module `m` satisfies signature `Mover`.
fn ascribing<'graph>(step: Step<'_, 'graph, '_, '_, '_, '_, KBundle>) -> Action<'graph, KBundle> {
    let (step, state) = step.state();
    let KState::Born(birth @ KBirth::Inspect { program, view }) = state else {
        return step.failed(StepError::Refused);
    };
    let read = |name: &str| {
        let slot = program.binding(name).expect("a top-level binding");
        view.read(Coordinate::Activation {
            hops: 0,
            target: Target::Local(slot),
        })
    };
    let types = &step.types();
    let module = read("m").concrete_ktype();
    let mover = read("Mover").as_type().expect("a type").handle();
    let verdict = match sig_fits(types, &Bump::new(), module, mover) {
        Ok(()) => String::from("satisfies"),
        Err(FitsFailure::RankingMismatch { .. }) => String::from("ranked otherwise"),
        Err(_) => String::from("fails otherwise"),
    };
    ASCRIBED.with(|ascribed| *ascribed.borrow_mut() = verdict);
    step.leave(birth)
}

#[test]
fn a_module_ranked_in_written_order_does_not_satisfy_a_member_ranked_otherwise() {
    let verdict = |module: &str| {
        let source = format!(
            "SIG Mover = #[(EXPR #(MOVE 2 :(Number | Str) TO 1 :(Number | Str)) -> :(Number | Str))]\nMODULE m = ({module})"
        );
        let mut substrate =
            CellSubstrate::load::<Koan>(&source, "<test>", 8, BuildBudget::default(), output())
                .unwrap_or_else(|error| panic!("`{source}` loads: {error}"));
        substrate.with(|running| {
            running.ran().expect("the program runs");
            running.inspect(ascribing).expect("the inspection runs");
        });
        ASCRIBED.with(|ascribed| ascribed.borrow().clone())
    };
    let definition =
        "EXPR #(MOVE x :(Number | Str) TO y :(Number | Str)) -> :(Number | Str) = #(x)";
    assert_eq!(verdict(definition), "ranked otherwise");
    assert_eq!(
        verdict(&format!("(EXPR #(MOVE 2 TO 1)) ({definition})")),
        "satisfies"
    );
}

/// Two overloads of `AREA` a call over `m.sample` may meet either of, since only the run of the
/// composed code tells what it is: the load keeps both and records how they rank.
const AREAS: &str = "EXPR #(AREA x :Number) -> Str = #(\"number\")\n\
                     EXPR FOR ALL #[Elt] #(AREA x :Elt) -> Str = #(\"any\")\n\
                     SIG Sampled FOR ALL #[Sample] = #[(VAL sample :Sample)]\n\
                     LET parts = [#(MODULE built = (LET sample = 1))]\n\
                     LET m = (EVAL #($..parts) -> Sampled)\n";

/// Run `source`, counting the pairs of shapes the run ranks, past the load.
fn ranking(source: &str) -> (String, usize) {
    use crate::dispatch::select::RANKED;
    super::WRITTEN.with(|written| written.borrow_mut().clear());
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .unwrap_or_else(|error| panic!("the program loads: {error}"));
    RANKED.with(|ranked| ranked.set(0));
    substrate
        .with(|running| running.ran())
        .expect("the program runs");
    let written = super::WRITTEN.with(|written| written.borrow().join("\n"));
    (written, RANKED.with(std::cell::Cell::get))
}

#[test]
fn a_call_over_closed_candidates_ranks_nothing_at_the_run() {
    let (printed, ranked) = ranking(&format!("{AREAS}PRINT (AREA m.sample)"));
    assert_eq!(printed, "number");
    assert_eq!(ranked, 0, "the load recorded the pair's table");
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig {
        cases: crate::tests::case_share(1, 4),
        ..proptest::prelude::ProptestConfig::default()
    })]

    /// A recorded ranking is the lattice's: at a call over a list the load recorded a table for,
    /// every subset of its candidates as admitted is decided as the class-by-class elimination
    /// decides it.
    #[test]
    fn a_recorded_table_decides_as_elimination_by_class(
        program in super::generate::dispatched(),
    ) {
        use crate::dispatch::select::SUBSETS;
        let rendered = program.render();
        SUBSETS.with(|subsets| subsets.set(Some(0)));
        let _ = run(&rendered.source);
        SUBSETS.with(|subsets| subsets.set(None));
    }
}

#[test]
fn a_cycle_of_pairs_is_decided_whole() {
    // `a` beats `b`, `b` beats `c` and `c` beats `a` pair by pair, yet over all three the
    // elimination at the first class leaves `c`: the table keeps every pair's answer, and a
    // binding of both types to `Number`, which admits `a` and `b`, selects by theirs.
    let source = "EXPR #(PAIR x :Number AND y :(Number | Str | Bool)) -> Str = #(\"a\")\n\
                  EXPR #(PAIR x :(Number | Str) AND y :Number) -> Str = #(\"b\")\n\
                  EXPR #(PAIR x :(Str | Bool) AND y :(Number | Str)) -> Str = #(\"c\")\n\
                  EXPR #(PICK x :Left WITH y :Right AT Left :Type TO Right :Type) -> Str = \
                  #(PAIR x AND y)\n\
                  PRINT (PICK 1 WITH 1 AT Number TO Number)";
    assert_eq!(run(source), "a");
}

/// A class solves a variable only where its argument reaches it: `1` takes `x`'s `Number`
/// member, so `f`'s class solves `Elt`, from a function over `Number`.
#[test]
fn a_variable_its_class_does_not_reach_is_solved_by_the_next_class() {
    let feed = "EXPR FOR ALL #[Elt] #(FEED x :(Number | (LIST OF Elt)) TO f :(FN :{v :Elt} -> Null)) -> Number = #(1)\n\
                LET g = (FN :{v :Number} -> Null = #(null))\n\
                PRINT (FEED 1 TO g)";
    assert_eq!(run(feed), "1");
}

/// `1` leaves `Elt` to `y`'s class, which solves it to `Number`, and `z` then admits only what
/// lies under it.
#[test]
fn a_later_class_solving_a_variable_binds_the_classes_after_it() {
    let trio = "EXPR FOR ALL #[Elt] #(TRIO x :(Number | (FN :{v :Elt} -> Null)) WITH y :Elt AND z :Elt) -> Number = #(1)\n";
    assert_eq!(run(&format!("{trio}PRINT (TRIO 1 WITH 1 AND 2)")), "1");
    let refused = run(&format!("{trio}PRINT (TRIO 1 WITH 1 AND \"s\")"));
    assert!(
        refused.contains("no overload of `TRIO _ WITH _ AND _`"),
        "{refused}"
    );
}
