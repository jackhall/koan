//! `EVAL … EXCEPT`: what its block takes — the refusal its entry makes of its code, before any of
//! it runs, as a `Fault` — what it passes on, and its static type.

use super::run;
use super::statics::{ends, interval, loaded};
use super::tail::peak_of;

const MISSING: &str = "LET code = #((PRINT \"inside\") (PRINT (4 + missing)))\n";

#[test]
fn an_except_block_takes_the_codes_own_refusal() {
    let program = format!(
        "{MISSING}\
PRINT (EVAL code -> Str EXCEPT #(it.message))
PRINT (EVAL code -> Str EXCEPT #(it.kind))
PRINT (EVAL code -> Str EXCEPT #(it.span))"
    );
    assert_eq!(
        run(&program),
        "unbound name 'missing'\nUnbound\n{from = 2, path = [1, 1], to = 3}"
    );
}

#[test]
fn a_fault_is_printed_and_names_its_file() {
    let program = format!(
        "{MISSING}\
PRINT (EVAL code -> Str EXCEPT #(it))
PRINT (EVAL code -> Str EXCEPT #(it.file))
LET parts = [#(PRINT \"inside\"), #(PRINT (4 + missing))]
LET composed = #($..parts)
PRINT (EVAL composed -> Str EXCEPT #(it.file))"
    );
    assert_eq!(
        run(&program),
        "Fault({file = <test>, kind = Unbound, message = unbound name 'missing', \
         span = {from = 2, path = [1, 1], to = 3}})\n<test>\n<test>"
    );
}

#[test]
fn a_fault_type_guard_admits_it() {
    let program = format!(
        "{MISSING}\
PRINT (EVAL code -> Str EXCEPT #(MATCH it WITH #{{Fault: (\"a fault\")}}))"
    );
    assert_eq!(run(&program), "a fault");
}

#[test]
fn a_faults_span_reads_back_the_refused_code() {
    let program = format!(
        "{MISSING}\
PRINT (EVAL code -> Str EXCEPT #(MATCH (code it.span) UNDER Result WITH #{{
  Ok: (it)
  Error: (#(none))
}}))
PRINT (code {{path = [5], from = 0, to = 1}})"
    );
    assert_eq!(
        run(&program),
        "missing\n:(Error {Error = Number, Ok = Never})(5)"
    );
}

#[test]
fn a_fault_raised_while_the_code_runs_is_not_caught() {
    // `x` is filled only once `WHOLE`'s own `EVAL` runs, so the entry refuses nothing.
    let program = "\
LET code = #(
  EXPR #(WHOLE n :Str) -> Number = #(EVAL (#(x) USING {x = n}) -> Number)
  PRINT \"inside\"
  WHOLE \"one\")
PRINT (EVAL code -> Number EXCEPT #(0))";
    assert_eq!(
        run(program),
        "inside\nerror: `EVAL`'s code returned Str, which does not satisfy Number\n  \
         in `EVAL` (EVAL (#(x) USING {x = n}) -> Number) at <test>:2:37\n  \
         in :(FN :{n :Str} -> Number) (WHOLE \"one\") at <test>:4:3\n  \
         in `EVAL` (EVAL code -> Number EXCEPT #(0)) at <test>:5:7"
    );
    // Code its typing refuses never starts, so the block takes it.
    assert_eq!(
        run("\
LET code = #((PRINT \"inside\") (PRINT (4 + \"one\")))
PRINT (EVAL code -> Str EXCEPT #(\"refused\"))"),
        "refused"
    );
}

#[test]
fn a_nested_evals_refusal_is_not_the_outer_blocks() {
    let outer = "\
LET code = #((PRINT \"ran\") (EVAL $inner -> Str))
PRINT (EVAL code -> Str EXCEPT #(\"caught\"))";
    assert_eq!(
        run(&format!("LET inner = #(missing)\n{outer}")),
        "ran\nerror: unbound name 'missing'\n  \
         in `EVAL` (EVAL code -> Str EXCEPT #(\"caught\")) at <test>:3:7"
    );
    // Composed, the inner refusal is its own frame's, which owes a line of its own.
    assert_eq!(
        run(&format!(
            "LET parts = [#(missing)]\nLET inner = #($..parts)\n{outer}"
        )),
        "ran\nerror: unbound name 'missing'\n  \
         in `EVAL` (EVAL $inner -> Str) at <test>:3:28\n  \
         in `EVAL` (EVAL code -> Str EXCEPT #(\"caught\")) at <test>:4:7"
    );
}

/// Each kind an entry refuses by, taken and located; its `message` is the uncaught refusal's text
/// less its leading position.
#[test]
fn each_kind_is_taken_and_located() {
    let taken = |code: &str| {
        run(&format!(
            "{code}\n\
             PRINT (EVAL code -> Str EXCEPT #(JOIN [it.kind \": \" it.message]))\n\
             PRINT (EVAL code -> Str EXCEPT #(it.span))"
        ))
    };
    let uncaught = |code: &str| run(&format!("{code}\nPRINT (EVAL code -> Str)"));
    let programs = [
        (
            "LET parts = [#(PRINT \"inside\"), #(PRINT (4 + missing))]\nLET code = #($..parts)",
            "Unbound",
            "{from = 2, path = [1, 1], to = 3}",
        ),
        (
            "LET code = #((PRINT \"inside\") (PRINT \\x))",
            "Unbound",
            "{from = 1, path = [1], to = 2}",
        ),
        (
            "LET code = #((PRINT \"inside\") (PRINT (FROB 1)))",
            "Unfilled",
            "{from = 1, path = [1], to = 2}",
        ),
        (
            "LET code = #((PRINT \"inside\") (EXPR #(a :Number + b :Number) -> Number = #(a)) (\"done\"))",
            "Overlap",
            "{from = 1, path = [], to = 2}",
        ),
        (
            "LET code = #((PRINT \"inside\") (LET x = 1) (LET x = 2))",
            "Shape",
            "{from = 2, path = [], to = 3}",
        ),
        (
            "LET parts = [#(PRINT \"inside\"), #(LET x = 1), #(LET x = 2)]\nLET code = #($..parts)",
            "Shape",
            "{from = 2, path = [], to = 3}",
        ),
        // A typing refusal the entry makes.
        (
            "LET code = #((PRINT \"inside\") (LET r = {a = 1}) (PRINT r.b))",
            "Shape",
            "{from = 1, path = [2], to = 2}",
        ),
        (
            "LET code = #((PRINT \"inside\") (PRINT (MATCH 1 WITH #{Str: (it)})))",
            "Shape",
            "{from = 1, path = [1], to = 2}",
        ),
        (
            "LET code = #((PRINT \"inside\") (LET x :Number = \"s\"))",
            "Shape",
            "{from = 1, path = [], to = 2}",
        ),
    ];
    for (code, kind, span) in programs {
        // The uncaught refusal's first line, less `error: ` and any leading position.
        let uncaught = uncaught(code);
        let first = uncaught.lines().next().expect("a refusal");
        let first = first.strip_prefix("error: ").expect("an error");
        let message = first.strip_prefix("<test>:").map_or(first, |located| {
            located.split_once(": ").expect("a line and column").1
        });
        assert_eq!(taken(code), format!("{kind}: {message}\n{span}"), "{code}");
    }
}

#[test]
fn a_refusal_in_a_nested_quote_or_a_literal_is_located_at_its_part() {
    let program = "\
LET code = #((LET f = (FN :{} -> Number = #(missing))) (PRINT (f {})))
PRINT (EVAL code -> Str EXCEPT #(it.span))
LET listed = #((PRINT [1, missing]))
PRINT (EVAL listed -> Str EXCEPT #(it.span))";
    assert_eq!(
        run(program),
        "{from = 5, path = [0, 3], to = 6}\n{from = 1, path = [0], to = 2}"
    );
}

#[test]
fn an_except_in_a_generic_callable_runs_per_instance() {
    let program = "\
EXPR FOR ALL #[Elt] #(RECOVER c :Code OR d :Elt) -> Elt = #(EVAL c -> Elt EXCEPT #(d))
PRINT (RECOVER #(missing) OR 5)
PRINT (RECOVER #(3) OR 5)";
    assert_eq!(run(program), "5\n3");
}

#[test]
fn an_except_blocks_binder_is_local_to_it() {
    let program = "\
LET code = #(missing)
PRINT (EVAL code -> Str EXCEPT #((LET note = \"local\") (note)))
PRINT note";
    assert_eq!(
        run(program),
        "load: <test>:3:7: `note` names no binding visible here"
    );
}

#[test]
fn a_fault_in_an_except_block_is_not_caught() {
    let program = "\
EXPR #(GRAB q :Code) -> Number = #(EVAL (q USING {x = \"a\"}) -> Number)
LET code = #(missing)
PRINT \"before\"
PRINT (EVAL code -> Number EXCEPT #(GRAB #(x)))
PRINT \"after\"";
    assert_eq!(
        run(program),
        "before\nerror: `EVAL`'s code returned Str, which does not satisfy Number\n  \
         in `EVAL` (EVAL (q USING {x = \"a\"}) -> Number) at <test>:1:35\n  \
         in :(FN :{q :Code} -> Number) (GRAB #(x)) at <test>:4:36"
    );
}

#[test]
fn a_composed_refusals_span_is_where_its_part_lies() {
    let program = "\
LET ps = [#(4 + missing)]
LET grouped = #((PRINT \"inside\") (PRINT $..ps))
PRINT (EVAL grouped -> Str EXCEPT #(it.span))
LET part = #(LET x = 1)
LET parts = [part, part]
LET twice = #($..parts)
PRINT (EVAL twice -> Str EXCEPT #(it.span))
LET reads = [#(PRINT it)]
LET split = #((MATCH 1 WITH #{Number: ($..reads)}) $..reads)
PRINT (EVAL split -> Str EXCEPT #(it.span))";
    // A splice under a group the composing quote wrote; one code value spliced twice, the rebind's
    // second copy named; and the stated limit: `it` is unbound only in the second copy of `reads`,
    // and the span names the first, inside the arm set.
    assert_eq!(
        run(program),
        "{from = 2, path = [1, 1], to = 3}\n{from = 1, path = [], to = 2}\n\
         {from = 3, path = [0], to = 4}"
    );
}

/// The modules and the `SHOW` overloads the sites an `EVAL` is singled out at are probed over.
const SAMPLED: &str = "\
SIG Sampled FOR ALL #[Sample] = #[(VAL sample :Sample)]
MODULE made = (LET sample = 1)
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
LET good = #(MODULE built = (LET sample = \"hi\"))
LET bad = #(MODULE built = (LET sample = missing))
";

#[test]
fn an_except_on_a_lets_right_side_is_typed_as_a_match_is() {
    let program = format!(
        "{SAMPLED}\
LET m = (EVAL good -> Sampled EXCEPT #(made))
PRINT (MATCH m.sample WITH #{{Number: (SHOW it), Str: (SHOW it), _: \"other\"}})
LET n = (EVAL bad -> Sampled EXCEPT #(made))
PRINT (MATCH n.sample WITH #{{Number: (SHOW it), Str: (SHOW it), _: \"other\"}})"
    );
    assert_eq!(run(&program), "string\nnumber");
}

#[test]
fn an_except_read_by_a_member_is_typed_in_place() {
    let program = format!(
        "{SAMPLED}\
PRINT (MATCH (EVAL good -> Sampled EXCEPT #(made)).sample WITH #{{Number: (SHOW it), Str: (SHOW it), _: \"other\"}})
PRINT (MATCH (EVAL bad -> Sampled EXCEPT #(made)).sample WITH #{{Number: (SHOW it), Str: (SHOW it), _: \"other\"}})"
    );
    assert_eq!(run(&program), "string\nnumber");
}

#[test]
fn an_except_as_a_slots_argument_is_taken_at_its_union() {
    let program = format!(
        "{SAMPLED}\
EXPR #(SHOW v :(Number | Str)) -> Str = #(MATCH v WITH #{{Number: (SHOW it), Str: (SHOW it)}})
PRINT (SHOW (EVAL #(3) -> Number EXCEPT #(\"none\")))
PRINT (SHOW (EVAL #(missing) -> Number EXCEPT #(\"none\")))"
    );
    assert_eq!(run(&program), "number\nstring");
}

#[test]
fn an_except_as_a_callables_last_statement_meets_its_return() {
    let program = "\
EXPR #(RUNS c :Code) -> Number = #(EVAL c -> Number EXCEPT #(\"none\"))
PRINT (RUNS #(3))
PRINT (RUNS #(missing))";
    // The block's value is held to the declared return as any last statement's is.
    assert_eq!(
        run(program),
        "load: <test>:1:35: this body returns :(Number | Str), which may not satisfy its declared \
         return Number"
    );
    assert_eq!(
        run(&program.replace("c :Code) -> Number", "c :Code) -> :(Number | Str)")),
        "3\nnone"
    );
}

/// An `EXCEPT` is the `EVAL`'s static type and its block's spanned, the block's `it` exactly
/// `Fault`.
#[test]
fn an_except_is_its_eval_and_its_block_spanned() {
    let spanned = loaded(
        "LET v = (EVAL #(1) -> Number EXCEPT #(\"refused\"))",
        |program| ends(program, interval(program, program.shape(), "v")),
    );
    assert_eq!(spanned, "[Never, :(Number | Str)]");
    assert_eq!(
        run("PRINT (EVAL #(1) -> Number EXCEPT #(LENGTH it.span.path))"),
        "1"
    );
    // `it` is exactly `Fault` at load.
    assert_eq!(
        run("LET v = (EVAL #(missing) -> Number EXCEPT #(it + 1))"),
        "load: <test>:1:44: no overload of `_ + _` admits these arguments:\n  \
         Fault, which can never satisfy Number"
    );
}

/// The code a handled `EVAL` runs keeps its tail calls: a recursion through it peaks as one
/// through a plain `EVAL` does, however deep.
#[test]
fn a_handled_evals_code_tails_in_constant_cells() {
    let (deep, shallow) = if cfg!(miri) { (3, 2) } else { (1000, 10) };
    let peak = |handled: bool, depth: u32| {
        let except = if handled { " EXCEPT #(0)" } else { "" };
        peak_of(&format!(
            "\
EXPR #(LOOP n :Number) -> Number = #(MATCH n WITH #{{0: (0), Number: (LOOP (n - 1))}})
PRINT (EVAL #($(LOOP {depth})) -> Number{except})"
        ))
    };
    assert_eq!(peak(true, deep), peak(true, shallow));
    assert_eq!(peak(true, deep), peak(false, deep));
}

/// An operator run the load rebuilds is located where a read of the code stops short of it too: at
/// the marked use, the literal or the quoted body holding it.
#[test]
fn a_rebuilt_run_is_located_at_the_part_holding_it() {
    for (statement, span) in [
        ("(PRINT \\(1 != 2))", "{from = 1, path = [1], to = 2}"),
        ("(PRINT \\(1 < 2 < 3))", "{from = 1, path = [1], to = 2}"),
        (
            "(PRINT \\(1 GLUE 2 GLUE 3))",
            "{from = 1, path = [1], to = 2}",
        ),
        ("(PRINT [\\(1 != 2)])", "{from = 1, path = [1], to = 2}"),
        (
            "(PRINT %\"{\\(1 != 2)}\")",
            "{from = 1, path = [1], to = 2}",
        ),
        // The operator run is itself the part that reads the `Str` the first part prints.
        ("\\(1 != 2)", "{from = 1, path = [], to = 2}"),
        (
            "(LET f = (FN :{} -> Str = #((PRINT \"b\") (PRINT (1 GLUE 2 GLUE 3)))))",
            "{from = 5, path = [1, 3], to = 6}",
        ),
        (
            "(LET f = (FN :{} -> Str = #(1 + 2 + \"one\")))",
            "{from = 5, path = [1, 3], to = 6}",
        ),
        // A read steps into a group, so its run is named part by part.
        (
            "(PRINT (1 GLUE 2 GLUE 3))",
            "{from = 0, path = [1, 1], to = 5}",
        ),
    ] {
        let source = format!(
            "LET q = #((PRINT \"a\") {statement})\n\
             PRINT (EVAL q -> Str EXCEPT #(%\"{{it.span}}\"))"
        );
        assert_eq!(run(&source), span, "`{source}`");
    }
}
