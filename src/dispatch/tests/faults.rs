//! Faults ([README § Errors](../README.md#errors)): no expression shape catches one, so a fault
//! anywhere stops the program with its message and trace, a part that faults stops the parts after
//! it, and the frames an uncaught fault passed through stay
//! unreleased until the host drops the outcome holding them. An uncaught fault prints its trace,
//! innermost first, a chain of tail hops counted per callee and call site.

use crate::program::{CellSubstrate, Outcome};
use crate::values::BuildBudget;

use super::tail::peak_of;
use super::{Koan, output, run};

/// A value of declared type `Number | Str` that holds the string `"s"`: code an `EVAL` runs over
/// it faults where that code needs a number.
const ANY_STR: &str = "LET r = ({v = \"s\"} :! :{v :(Number | Str)})\n";

/// `r`, a record that holds a module at `Any`: `r == r` passes the load, and the run faults on it
/// with [`UNEQUATABLE`], since a module compares with nothing.
const HELD_MODULE: &str = "MODULE m = (LET x = 1)\nLET r = ({v = m} :! :{v :Any})\n";

/// The fault `r == r` raises over [`HELD_MODULE`].
const UNEQUATABLE: &str = "error: :{v :Any} and :{v :Any} cannot be compared";

/// No builtin expression shape catches a fault, and no builtin type names one: `Error` names no
/// binding, while `Result` keeps its `Error` variant.
#[test]
fn no_expression_shape_catches_and_error_is_no_type() {
    let catching = ["TRY", "CATCH"];
    for shape in crate::parse::BUILTIN_SHAPES {
        for element in shape.elements {
            if let crate::parse::ShapeElement::Keyword(name) = element {
                assert!(!catching.contains(&name.text()), "{:?}", shape.id);
            }
        }
    }
    assert_eq!(
        run("LET e = Error"),
        "load: <test>:1:9: `Error` names no binding visible here"
    );
    assert_eq!(
        run("PRINT (Result.Error 1)"),
        ":(Error {Error = Number, Ok = Never})(1)"
    );
}

#[test]
fn the_question_mark_is_no_suffix() {
    assert_eq!(
        run("LET x = 1\nPRINT x?"),
        "load: parse error at <test>:2:7: identifier `x?` contains invalid character '?'; \
         identifiers use letters, digits, and `_`"
    );
    // A `?` between operands is an operator keyword, which no overload names.
    assert_eq!(
        run("LET x = 1\nPRINT (x ? 1)"),
        "load: <test>:2:7: `_ ? _` has no overload visible here"
    );
}

#[test]
fn a_fault_anywhere_stops_the_program_with_its_trace() {
    let grab = format!("{HELD_MODULE}EXPR #(GRAB box :{{v :Any}}) -> Bool = #(box == r)");
    let in_an_arm = format!(
        "\
{grab}
EXPR #(OUTER box :{{v :Any}}) -> Bool = #(GRAB box)
PRINT \"before\"
PRINT (MATCH 1 WITH #{{Number: (OUTER r)}})
PRINT \"after\""
    );
    assert_eq!(
        run(&in_an_arm),
        format!(
            "before\n{UNEQUATABLE}\n  \
             in :(FN :{{box :{{v :Any}}}} -> Bool) (GRAB box) at <test>:4:40\n  \
             in :(FN :{{box :{{v :Any}}}} -> Bool) (OUTER r) at <test>:6:31"
        )
    );
    let in_a_block = format!(
        "\
{grab}
MODULE lib = (LET h = 1)
PRINT \"before\"
PRINT (USING lib SCOPE (GRAB r))
PRINT \"after\""
    );
    assert_eq!(
        run(&in_a_block),
        format!(
            "before\n{UNEQUATABLE}\n  \
             in :(FN :{{box :{{v :Any}}}} -> Bool) (GRAB r) at <test>:6:24"
        )
    );
}

#[test]
fn a_part_that_faults_stops_the_parts_after_it() {
    assert_eq!(
        run(&format!(
            "{HELD_MODULE}EXPR FOR ALL #[Elt Other Rest] #(THREE a :Elt b :Other c :Rest) -> Elt = #(a)\n\
             PRINT (THREE (PRINT \"a\") (r == r) (PRINT \"b\"))"
        )),
        format!("a\n{UNEQUATABLE}")
    );
}

#[test]
fn an_eager_part_of_a_tie_that_faults_stops_the_parts_after_it() {
    assert_eq!(
        run(&format!(
            "{HELD_MODULE}LET d = {{f = (FN :{{}} -> :{{f :(FN :{{}} -> Any) a :Str b :Bool c :Str}} = #(d)), \
             a = (PRINT \"a\"), \
             b = (r == r), c = (PRINT \"b\")}}"
        )),
        format!("a\n{UNEQUATABLE}")
    );
}

#[test]
fn an_uncaught_fault_keeps_its_frames_until_its_outcome_drops() {
    let source = format!(
        "{HELD_MODULE}EXPR #(INNER) -> Bool = #((LET n = (r == r)) (n))\n\
         EXPR #(MIDDLE) -> Bool = #((LET m = (INNER)) (m))\n\
         EXPR #(OUTER) -> Bool = #((LET o = (MIDDLE)) (o))\n\
         PRINT (OUTER)"
    );
    let mut substrate =
        CellSubstrate::load::<Koan>(&source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    substrate.with(|running| {
        let Ok(Outcome::Uncaught(uncaught)) = running.run() else {
            panic!("the fault reaches the top level");
        };
        assert!(
            uncaught.kept_live() >= 3,
            "every frame the fault passed through is kept: {}",
            uncaught.kept_live()
        );
        drop(uncaught);
        assert!(running.emptied(), "the drop released every kept cell");
    });
}

#[test]
fn a_fault_keeps_the_values_it_names() {
    // Two records holding a module, built in a frame and compared there: the fault holds both
    // records where they lie, in the frame's kept region, until the outcome drops.
    let source = "MODULE m = (LET x = 1)\n\
         EXPR #(SAME) -> Bool = \
         #((LET a = ({k = m} :! :{k :Any})) (LET b = ({k = m} :! :{k :Any})) (a == b))\n\
         PRINT (SAME)";
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    substrate.with(|running| {
        let Ok(Outcome::Uncaught(uncaught)) = running.run() else {
            panic!("the fault reaches the top level");
        };
        assert!(
            uncaught.kept_live() >= 1,
            "the frame holding the records is kept"
        );
        drop(uncaught);
        assert!(running.emptied(), "the drop released every kept cell");
    });
}

/// The fault an `EVAL` of `1 + x` raises over [`ANY_STR`]'s `r.v`.
const PLUS: &str = "error: no overload of `_ + _` admits (Number, Str)";

#[test]
fn a_trace_names_each_frame_innermost_first() {
    assert_eq!(
        run(&format!(
            "{HELD_MODULE}EXPR #(INNER) -> Bool = #((LET n = (r == r)) (n))\n\
             EXPR #(OUTER) -> Bool = #((LET o = (INNER)) (o))\n\
             PRINT (OUTER)"
        )),
        format!(
            "{UNEQUATABLE}\n  in :(FN :{{}} -> Bool) (INNER) at <test>:4:36\n  \
             in :(FN :{{}} -> Bool) (OUTER) at <test>:5:7"
        )
    );
}

#[test]
fn a_fault_outside_any_call_prints_no_line() {
    assert_eq!(run(&format!("{HELD_MODULE}PRINT (r == r)")), UNEQUATABLE);
}

#[test]
fn a_frames_last_statement_owes_its_line() {
    // The frame runs its last statement in its own step, owing it the frame's line.
    assert_eq!(
        run(&format!(
            "{HELD_MODULE}EXPR #(LAST) -> Bool = #((PRINT \"in\") (r == r))\nPRINT (LAST)"
        )),
        format!("in\n{UNEQUATABLE}\n  in :(FN :{{}} -> Bool) (LAST) at <test>:4:7")
    );
}

#[test]
fn a_tail_arm_owes_its_frames_line() {
    assert_eq!(
        run(&format!(
            "{HELD_MODULE}EXPR FOR ALL #[Elt] #(ARM x :Elt) -> Bool = \
             #(MATCH x WITH #{{:Number: (r == r), _: (false)}})\n\
             PRINT (ARM 1)"
        )),
        format!(
            "{UNEQUATABLE}\n  in :(FN FOR ALL #[Elt] :{{x :Elt}} -> Bool) (ARM 1) at <test>:4:7"
        )
    );
}

#[test]
fn an_eval_frame_names_eval() {
    assert_eq!(
        run(&format!(
            "{ANY_STR}PRINT (EVAL (#(1 + x) USING {{x = r.v}}) -> Number)"
        )),
        format!("{PLUS}\n  in `EVAL` (EVAL (#(1 + x) USING {{x = r.v}}) -> Number) at <test>:2:7")
    );
}

#[test]
fn a_return_miss_is_traced_from_the_frame_that_missed() {
    // The load reads nothing of the code `LIFT` is handed, so `bad`'s return is checked as it runs.
    assert_eq!(
        run(
            "EXPR #(LIFT code :Code) -> :(FN :{} -> Number) = #(FN :{} -> Number = code)\n\
             LET bad = (LIFT #(\"s\"))\n\
             EXPR #(CALLS) -> Number = #((LET b = (bad {})) (b))\n\
             PRINT (CALLS)"
        ),
        "error: :(FN :{} -> Number) returned Str, which does not satisfy Number\n  \
         in :(FN :{} -> Number) (bad {}) at <test>:3:38\n  \
         in :(FN :{} -> Number) (CALLS) at <test>:4:7"
    );
}

/// A self tail loop of `depth` hops whose last frame faults.
fn down(depth: u32) -> String {
    format!(
        "{HELD_MODULE}EXPR #(DOWN n :Number) -> Bool = \
         #(MATCH (n == 0) WITH #{{true: (r == r), false: (DOWN (n - 1))}})\n\
         PRINT (DOWN {depth})"
    )
}

#[test]
fn a_tail_loop_counts_its_hops_at_its_tail_site_in_constant_cells() {
    // The live frame is folded into its own line's count: 1000 frames at the tail site.
    assert_eq!(
        run(&down(1000)),
        format!(
            "{UNEQUATABLE}\n  in :(FN :{{n :Number}} -> Bool) (DOWN (n - 1)) at <test>:3:81 ×1000\n  \
             in :(FN :{{n :Number}} -> Bool) (DOWN 1000) at <test>:4:7"
        )
    );
    let (deep, shallow) = if cfg!(miri) { (3, 2) } else { (1000, 4) };
    assert_eq!(peak_of(&down(deep)), peak_of(&down(shallow)));
}

#[test]
fn mutual_tail_recursion_prints_a_line_per_callee_and_call_most_recent_first() {
    assert_eq!(
        run(&format!(
            "{HELD_MODULE}EXPR #(ODD n :Number) -> Bool = \
             #(MATCH (n == 0) WITH #{{true: (r == r), false: (EVEN (n - 1))}})\n\
             EXPR #(EVEN n :Number) -> Bool = \
             #(MATCH (n == 0) WITH #{{true: (r == r), false: (ODD (n - 1))}})\n\
             PRINT (EVEN 5)"
        )),
        format!(
            "{UNEQUATABLE}\n  in :(FN :{{n :Number}} -> Bool) (ODD (n - 1)) at <test>:4:81 ×3\n  \
             in :(FN :{{n :Number}} -> Bool) (EVEN (n - 1)) at <test>:3:80 ×2\n  \
             in :(FN :{{n :Number}} -> Bool) (EVEN 5) at <test>:5:7"
        )
    );
}

#[test]
fn a_recursion_outside_tail_position_merges_into_one_line() {
    assert_eq!(
        run(&format!(
            "{HELD_MODULE}EXPR #(DEEP n :Number) -> Bool = \
             #(MATCH (n == 0) WITH #{{true: (r == r), false: (true == (DEEP (n - 1)))}})\n\
             PRINT (DEEP 49)"
        )),
        format!(
            "{UNEQUATABLE}\n  in :(FN :{{n :Number}} -> Bool) (DEEP (n - 1)) at <test>:3:90 ×49\n  \
             in :(FN :{{n :Number}} -> Bool) (DEEP 49) at <test>:4:7"
        )
    );
}
