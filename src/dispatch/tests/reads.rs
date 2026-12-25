//! Reads: a list, a dict or a string at an application's head read by its argument, the builtin
//! `Result` every read answers, the load's typing and refusals, and `LENGTH`.

use super::run;
use super::statics::{binder, loaded};

#[test]
fn the_builtin_result_is_bound_and_its_variants_construct() {
    assert_eq!(
        run("PRINT (Result.Ok 1)\nPRINT (Result.Error \"boom\")"),
        ":(Ok {Error = Never, Ok = Number})(1)\n:(Error {Error = Str, Ok = Never})(boom)"
    );
}

#[test]
fn a_result_slot_admits_either_variant_and_refuses_a_payload_outside_it() {
    let declared = "LET f = (FN :{r :(Result {Ok = Number, Error = Str})} -> Str = #(\"yes\"))\n";
    assert_eq!(
        run(&format!(
            "{declared}PRINT (f {{r = (Result.Ok 1)}})\nPRINT (f {{r = (Result.Error \"x\")}})"
        )),
        "yes\nyes"
    );
    assert!(
        run(&format!("{declared}PRINT (f {{r = (Result.Error 1)}})"))
            .starts_with("load: <test>:2:7:")
    );
}

/// The rendered `Ok` and `Error` of a read, as `PRINT` writes them.
pub(super) fn ok(ok: &str, payload: &str) -> String {
    format!(":(Ok {{Error = Never, Ok = {ok}}})({payload})")
}

fn error(error: &str, payload: &str) -> String {
    format!(":(Error {{Error = {error}, Ok = Never}})({payload})")
}

#[test]
fn a_list_or_a_string_applied_to_a_number_reads_the_element_there() {
    let source = "LET xs = [10 20 30]\n\
                  PRINT (xs 0)\nPRINT (xs 2)\nPRINT (xs 3)\nPRINT (xs -1)\nPRINT (xs 1.5)\n\
                  PRINT (\"héllo\" 1)\nPRINT (\"héllo\" 5)";
    let expected = [
        ok("Number", "10"),
        ok("Number", "30"),
        error("Number", "3"),
        error("Number", "-1"),
        error("Number", "1.5"),
        ok("Str", "é"),
        error("Number", "5"),
    ];
    assert_eq!(run(source), expected.join("\n"));
}

#[test]
fn a_slice_record_slices_forward_or_backward_and_answers_the_first_bound_out_of_range() {
    let list = ":(LIST OF Number)";
    let source = "LET xs = [10 20 30]\n\
                  PRINT (xs {from = 1})\n\
                  PRINT (xs {to = 2})\n\
                  PRINT (xs {from = 1, to = 2, other = \"ignored\"})\n\
                  PRINT (xs {from = (LENGTH xs)})\n\
                  PRINT ([7] {from = 1})\n\
                  PRINT (xs {from = 2, to = -1})\n\
                  PRINT (xs {from = ((LENGTH xs) - 1), to = -1})\n\
                  PRINT ([] {from = -1, to = -1})\n\
                  PRINT (xs {from = -1, to = -1})\n\
                  PRINT (xs {from = 2, to = 0})\n\
                  PRINT (xs {from = -1, to = 2})\n\
                  PRINT (xs {from = 3, to = 0})\n\
                  PRINT (xs {from = 0, to = 4})\n\
                  PRINT (xs {from = 0.5, to = 9.5})\n\
                  PRINT (\"héllo\" {from = 4, to = -1})\n\
                  PRINT (\"\" {from = -1, to = -1})\n\
                  PRINT (\"héllo\" {from = 1, to = 3})";
    let expected = [
        ok(list, "[20, 30]"),
        ok(list, "[10, 20]"),
        ok(list, "[20]"),
        ok(list, "[]"),
        ok(list, "[]"),
        ok(list, "[30, 20, 10]"),
        ok(list, "[30, 20, 10]"),
        ok(":(LIST OF Never)", "[]"),
        ok(list, "[]"),
        ok(list, "[30, 20]"),
        error("Number", "-1"),
        error("Number", "3"),
        error("Number", "4"),
        error("Number", "0.5"),
        ok("Str", "olléh"),
        ok("Str", ""),
        ok("Str", "él"),
    ];
    assert_eq!(run(source), expected.join("\n"));
}

#[test]
fn a_record_naming_neither_bound_is_refused_alone_or_as_a_member() {
    assert_eq!(
        run("PRINT ([1 2] {x = 1})"),
        "load: <test>:1:7: :(LIST OF Number) can never be read by :{x :Number}"
    );
    assert_eq!(
        run("PRINT ([1] {from = \"a\"})"),
        "load: <test>:1:7: :(LIST OF Number) can never be read by :{from :Str}"
    );
    assert_eq!(
        run("LET f = (FN :{b :{v :(:{x :Number} | Number)}} -> \
             (Result {Ok = :((LIST OF Number) | Number), Error = Number}) = #([1 2] b.v))\nPRINT (f {b = {v = {x = 1}}})"),
        "load: <test>:1:115: :(LIST OF Number) may not be read by :(:{x :Number} | Number)"
    );
}

#[test]
fn a_dict_applied_to_a_key_looks_it_up() {
    let source = "LET d = {\"a\": 1, \"b\": 2}\n\
                  PRINT (d \"b\")\nPRINT (d \"z\")\n\
                  LET mixed = {\"a\": 1, 7: 3}\n\
                  LET f = (FN :{b :{k :(Number | Str)}} -> \
                  (Result {Ok = Number, Error = :(Number | Str)}) = \
                  #(mixed b.k))\n\
                  PRINT (f {b = {k = 8}})\nPRINT (f {b = {k = \"a\"}})";
    let expected = [
        ok("Number", "2"),
        error("Str", "z"),
        ":(Error {Ok = Number, Error = :(Number | Str)})(8)".to_string(),
        ":(Ok {Ok = Number, Error = :(Number | Str)})(1)".to_string(),
    ];
    assert_eq!(run(source), expected.join("\n"));
    assert_eq!(
        run(
            "LET d = {\"a\": 1}\nLET f = (FN :{b :{k :(Str | (LIST OF Number))}} -> \
             (Result {Ok = Number, Error = :(Str | (LIST OF Number))}) = #(d b.k))"
        ),
        "load: <test>:2:113: :(MAP Str -> Number) may not be read by :((LIST OF Number) | Str)",
        "every member of the argument's type is a key of the dict"
    );
    // A slot declared `Any` is refused at load: it erases what it holds.
    assert_eq!(
        run("LET d = {\"a\": 1}\nLET f = (FN :{k :Any} -> Number = #(1))\nPRINT (f {k = 7})"),
        "load: <test>:2:18: Any erases what it holds, so no slot is declared at it; declare a \
         `FOR ALL` name for this slot"
    );
    assert_eq!(
        run("PRINT ({\"a\": 1} 5)"),
        "load: <test>:1:7: :(MAP Str -> Number) can never be read by Number"
    );
    assert_eq!(
        run("PRINT ({\"a\": 1} [1])"),
        "load: <test>:1:7: :(MAP Str -> Number) can never be read by :(LIST OF Number)"
    );
}

#[test]
fn length_counts_elements_entries_and_code_points() {
    let source = "LET xs = [1 2 3]\n\
                  PRINT (LENGTH xs)\nPRINT (LENGTH [])\nPRINT (LENGTH {\"a\": 1})\n\
                  PRINT (LENGTH \"héllo\")\n\
                  LET r = (xs {from = 1})\n\
                  PRINT r";
    assert_eq!(
        run(source),
        format!("3\n0\n1\n5\n{}", ok(":(LIST OF Number)", "[2, 3]"))
    );
}

#[test]
fn the_load_types_a_read_from_both_ends_of_its_head() {
    use super::statics::top;
    let read = |source: &str| {
        top(
            &format!("LET xs = [1 \"a\"]\nLET d = {{\"k\": 1}}\n{source}"),
            "r",
        )
    };
    let result = |ok: &str, error: &str| {
        format!("(Error {{Error = {error}, Ok = {ok}}}) | (Ok {{Error = {error}, Ok = {ok}}})")
    };
    let element = ":(Number | Str)";
    assert_eq!(
        read("LET r = (xs 0)"),
        format!(":({})", result(element, "Number"))
    );
    assert_eq!(
        read("LET r = (xs {from = 1})"),
        format!(":({})", result(":(LIST OF :(Number | Str))", "Number"))
    );
    assert_eq!(
        read("LET r = (d \"k\")"),
        format!(":({})", result("Number", "Str"))
    );
    assert_eq!(
        read("LET f = (FN :{k :Str} -> Str = #(k))\nLET r = (d (f {k = \"k\"}))"),
        format!(":({})", result("Number", "Str"))
    );
}

#[test]
fn a_read_s_result_satisfies_its_declared_result_and_a_list_no_function_type() {
    assert_eq!(
        run(
            "LET f = (FN :{r :(Result {Ok = Number, Error = Number})} -> Str = #(\"yes\"))\n\
             PRINT (f {r = ([1 2] 0)})"
        ),
        "yes"
    );
    assert!(
        run(
            "LET g = (FN :{f :(FN :{x :Number} -> Number)} -> Str = #(\"called\"))\n\
             PRINT (g {f = [1 2]})"
        )
        .starts_with("load: <test>:2:7:")
    );
}

#[test]
fn a_list_holding_a_function_that_captures_it_is_read_through_its_knot() {
    let source = "LET xs = [(FN :{} -> Number = #(LENGTH xs)) 2 3]\n\
                  PRINT (LENGTH xs)\nPRINT (xs 1)\nPRINT (xs {from = 2, to = -1})";
    let list = ":(LIST OF :((FN :{} -> Number) | Number))";
    assert_eq!(
        run(source),
        format!(
            "3\n{}\n{}",
            ok("Number", "2"),
            ok(list, "[3, 2, :(FN :{} -> Number)]")
        )
    );
}

#[test]
fn a_read_of_a_flat_string_scans_its_bytes_once() {
    use crate::values::SCANS;
    let scans = |read: &str| {
        let before = SCANS.with(|scans| scans.get());
        let printed = run(&format!("LET s = \"héllo wörld\"\nPRINT (s {read})"));
        (printed, SCANS.with(|scans| scans.get()) - before)
    };
    assert_eq!(scans("4"), (ok("Str", "o"), 1));
    assert_eq!(scans("40"), (error("Number", "40"), 1));
    assert_eq!(scans("{from = 1, to = 4}"), (ok("Str", "éll"), 1));
    assert_eq!(scans("{from = 10, to = -1}"), (ok("Str", "dlröw olléh"), 1));
}

/// Code is read as a list is: a part by index — a group part as the node it wraps — and a slice by
/// its bounds, each unbuilt code; an index past the last is an error; `LENGTH` counts its root's
/// parts.
#[test]
fn code_is_read_by_its_parts_as_unbuilt_code() {
    let source = "LET k = 2\nLET q = #((LET x = 1) (PRINT (x + $k)) 7)\n\
                  PRINT (LENGTH q)\nPRINT (q 1)\nPRINT (q 2)\nPRINT (q 3)\n\
                  PRINT (q {from = 1})\nPRINT (q {from = 2, to = -1})\nPRINT (q {from = 1, to = 1})";
    assert_eq!(
        run(source),
        [
            "3".to_string(),
            ok(":(UNBUILT Expression)", "PRINT (x + $k)"),
            ok(":(UNBUILT Literal)", "7"),
            ":(Error {Error = Number, Ok = Never})(3)".to_string(),
            ok(":(UNBUILT Expression)", "(PRINT (x + $k)) 7"),
            ok(":(UNBUILT Expression)", "7 (PRINT (x + $k)) (LET x = 1)"),
            ok(":(UNBUILT Expression)", ""),
        ]
        .join("\n")
    );
}

/// The load types a read of code as code, whatever part it names.
#[test]
fn the_load_types_a_read_of_code_as_code() {
    use super::statics::top;
    let result = "(Error {Error = Number, Ok = Code}) | (Ok {Error = Number, Ok = Code})";
    for read in ["(q 0)", "(q {from = 1})"] {
        assert_eq!(
            top(
                &format!("LET q = #((PRINT 1) (PRINT 2))\nLET r = {read}"),
                "r"
            ),
            format!(":({result})")
        );
    }
}

/// A read of code crosses its frame laid flat, its `$` names' bindings beside it, and reads and
/// compares as it did.
#[test]
fn a_read_of_code_crosses_its_frame_flat() {
    let source = "LET k = 2\nLET f = (FN :{} -> (Result {Ok = Code, Error = Number}) = \
                  #((LET q = #((PRINT 1) (PRINT $k))) (q {from = 1})))\n\
                  LET r = (f {})\nPRINT r\nPRINT (r == (f {}))";
    assert_eq!(
        run(source),
        [
            ":(Ok {Ok = Code, Error = Number})((PRINT $k))".to_string(),
            "true".to_string()
        ]
        .join("\n")
    );
}

/// A part read out of a quote is the code of that part alone, a name its binder filled a hole
/// again: it equals a splice of the quote written of it, which is unbuilt as the read is.
#[test]
fn a_part_of_code_equals_the_quote_written_of_it_alone() {
    let source = "LET q = #((LET x = 4) (PRINT x))\nLET xs = [#(PRINT x)]\n\
                  PRINT ((q 1) == (Result.Ok #($..xs)))\n\
                  LET ys = [#(PRINT y)]\nPRINT ((q 1) == (Result.Ok #($..ys)))";
    assert_eq!(run(source), "true\nfalse");
}

/// A read's static type over a variable's container, as its two variants: `Result` over a variable
/// renders by its members.
fn result(error: &str, ok: &str) -> String {
    format!(":((Error {{Error = {error}, Ok = {ok}}}) | (Ok {{Error = {error}, Ok = {ok}}}))")
}

/// `body`, the body of `EXPR FOR ALL #{<bound>} #(AT xs :<variable>) -> Number`, each of its binders
/// rendered by `inspect`.
fn over_variable<R>(
    bound: &str,
    body: &str,
    inspect: impl FnOnce(&dyn Fn(&str) -> String) -> R,
) -> R {
    let source = format!(
        "EXPR FOR ALL #{{{bound}}} #(AT xs :{}) -> Number = #(\n  {body}\n  1\n)",
        bound.split(':').next().expect("a variable")
    );
    loaded(&source, |program| {
        let at = super::frontiers::quantified(program);
        inspect(&|name| binder(program, at, name))
    })
}

/// A head typed by a lexical variable whose bound is a list is read as that list, its element the
/// variable's projection; an argument the bound refuses refuses the load, worded as over it.
#[test]
fn a_head_typed_by_a_list_bounded_variable_reads_its_element() {
    over_variable("Ll: :(LIST OF Number)", "LET y = (xs 0)", |binder| {
        assert_eq!(binder("y"), result("Number", "(ELEMENT OF Ll)"));
    });
    let refusal = |argument: &str| {
        run(&format!(
            "EXPR FOR ALL #{{Ll: :(LIST OF Number)}} #(AT xs :Ll) -> \
             (Result {{Ok = Number, Error = Number}}) = #((xs {argument}))"
        ))
    };
    assert_eq!(
        refusal("\"a\""),
        "load: <test>:1:98: :(LIST OF Number) can never be read by Str"
    );
    assert_eq!(
        refusal("{x = 1}"),
        "load: <test>:1:98: :(LIST OF Number) can never be read by :{x :Number}"
    );
    // Over a closed list the refusal reads alike.
    assert_eq!(
        run("LET ys = [1]\nPRINT (ys \"a\")"),
        "load: <test>:2:7: :(LIST OF Number) can never be read by Str"
    );
    assert_eq!(
        run("EXPR FOR ALL #{Ll: :(LIST OF Number)} #(AT xs :Ll) -> \
             (Result {Ok = Number, Error = Number}) = #((xs 0))\n\
             PRINT (AT [5, 6])"),
        ":(Ok {Ok = Number, Error = Number})(5)"
    );
}

/// A head typed by a dict-bounded lexical variable is read as that dict: its key refusal reads the
/// bound's key, which every binding's lies under, and the lookup's `Error` is the decided name on
/// whether the argument fits the variable's key: the key alone where it does, the key beside the
/// argument where it may lie outside it.
#[test]
fn a_head_typed_by_a_dict_bounded_variable_reads_its_value() {
    over_variable("Dd: :(MAP Str -> Number)", "LET y = (xs \"k\")", |binder| {
        assert_eq!(
            binder("y"),
            result(
                "(ONE OF :((KEY OF Dd) | Str), (KEY OF Dd))",
                "(VALUE OF Dd)"
            )
        );
    });
    assert_eq!(
        run("EXPR FOR ALL #{Dd: :(MAP Str -> Number)} #(AT d :Dd) -> \
             (Result {Ok = Number, Error = Str}) = #((d 1))"),
        "load: <test>:1:97: :(MAP Str -> Number) can never be read by Number"
    );
    assert_eq!(
        run("EXPR FOR ALL #{Dd: :(MAP Str -> Number)} #(AT d :Dd) -> \
             (Result {Ok = Number, Error = Str}) = #((d \"k\"))\n\
             PRINT (AT {\"k\": 3})"),
        ":(Ok {Ok = Number, Error = Str})(3)"
    );
}

/// A read of a field of a variable is itself read through: the element of the field.
#[test]
fn a_head_typed_by_a_projection_reads_its_element() {
    over_variable(
        "Elt: :{f :(LIST OF Number)}",
        "LET y = ((xs.f) 0)",
        |binder| {
            assert_eq!(
                binder("y"),
                result("Number", "(ELEMENT OF (FIELD f OF Elt))")
            );
        },
    );
}

/// A head no bound makes a container is refused where it is applied: a variable bounded by a record
/// or a signature is read by nothing. A signature's head parameter bounded by a list is read as one,
/// so an argument that reads no list is refused.
#[test]
fn a_head_no_bound_makes_a_container_is_refused_where_it_is_applied() {
    let refuses = |source: &str, at: &str, argument: &str| {
        let printed = run(source);
        assert!(
            printed.starts_with(&format!("load: <test>:{at}: "))
                && printed.ends_with(&format!(" be read by {argument}")),
            "{printed}"
        );
    };
    refuses(
        "EXPR FOR ALL #{Rec: :{x :Number}} #(RR r :Rec) -> Number = #((r 0))",
        "1:62",
        "Number",
    );
    refuses(
        "SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]\n\
         EXPR FOR ALL #{Mod: Counter} #(MM m :Mod) -> Number = #((m 0))",
        "2:57",
        "Number",
    );
    let lists = |argument: &str| {
        format!(
            "SIG Lists FOR ALL #{{Xs: :(LIST OF Number)}} = #[(VAL xs :Xs)]\n\
             EXPR #(LL l :Lists) -> Number = #(\n  LET y = ((l.xs) {argument})\n  1\n)"
        )
    };
    refuses(&lists("\"a\""), "3:11", "Str");
    loaded(&lists("0"), |_| ());
}

#[test]
fn fault_is_a_nominal_over_its_record() {
    let program = "\
EXPR #(KIND fault :Fault) -> Str = #(fault.kind)
LET f = (Fault {message = \"m\", kind = \"Shape\", file = \"f\", span = {path = [0], from = 0, to = 1}})
PRINT f.kind
PRINT (KIND f)
PRINT f.span.path";
    assert_eq!(run(program), "Shape\nShape\n[0]");
}

#[test]
fn a_record_is_no_fault_without_construction() {
    let program = "\
EXPR #(KIND fault :Fault) -> Str = #(fault.kind)
PRINT (KIND {message = \"m\", kind = \"Shape\", file = \"f\", span = {path = [0], from = 0, to = 1}})";
    assert_eq!(
        run(program),
        "load: <test>:2:7: no overload of `KIND _` admits this argument:\n  \
         :{message :Str kind :Str file :Str span :{path :(LIST OF Number) from :Number to :Number}}, \
         which can never satisfy Fault"
    );
}

#[test]
fn code_read_by_a_path_reads_each_index_then_slices() {
    let program = "\
LET code = #((PRINT \"inside\") (PRINT (4 + missing)))
PRINT (MATCH (code {path = [1, 1], from = 2, to = 3}) UNDER Result WITH #{
  Ok: (it)
  Error: (#(none))
})
PRINT (code {path = [5], from = 0, to = 1})
PRINT (code {path = [-1], from = 0, to = 1})";
    assert_eq!(
        run(program),
        "missing\n:(Error {Error = Number, Ok = Never})(5)\n:(Error {Error = Number, Ok = Never})(-1)"
    );
}

#[test]
fn a_path_that_is_no_list_of_numbers_refuses_the_load() {
    assert_eq!(
        run("LET code = #(a)\nPRINT (code {path = \"x\", from = 0, to = 1})"),
        "load: <test>:2:7: Identifier can never be read by :{path :Str from :Number to :Number}"
    );
}

#[test]
fn a_path_beside_a_list_is_ignored() {
    assert_eq!(
        run("PRINT ([1, 2, 3] {path = [9], from = 0, to = 1})"),
        run("PRINT ([1, 2, 3] {from = 0, to = 1})")
    );
}
