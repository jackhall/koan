//! Whole programs over what dispatch evaluates: literals, containers, names, combined definitions,
//! lambdas, type parameters, frames' contracts, record access, construction, blocks, faults,
//! and programs nested to the syntax depth limit, run on the stack the interpreter sizes for it.

use super::{output, run};
use crate::values::BuildBudget;

#[test]
fn the_builtin_library_runs_over_literals_containers_and_names() {
    let source = "LET x = 4\n\
                  PRINT (x - 1)\n\
                  PRINT (6 / 4 * 2)\n\
                  PRINT (1 < 2 < 3)\n\
                  PRINT ((1 < 2) AND (NOT (2 < 1)))\n\
                  PRINT ([1, 2, 3] == [1, 2, 3])\n\
                  PRINT (1 != 2)\n\
                  PRINT [x, \"a\"]\n\
                  PRINT {\"width\": x}\n\
                  PRINT {n = x, s = \"a\"}\n\
                  PRINT (Number | Str)\n\
                  PRINT (Number & Any)";
    assert_eq!(
        run(source),
        "3\n3\ntrue\ntrue\ntrue\ntrue\n[4, a]\n{\"width\": 4}\n{n = 4, s = a}\n\
         :(Number | Str)\nNumber"
    );
}

#[test]
fn print_returns_the_string_it_printed() {
    assert_eq!(run("PRINT (PRINT 1)"), "1\n1");
}

#[test]
fn a_pairwise_run_hoists_an_operand_into_a_block_it_evaluates_once() {
    let source = "EXPR #(NOISY x :Number) -> Number = #((PRINT \"once\") (x))\n\
                  PRINT (1 < (NOISY 2) < 3)";
    assert_eq!(run(source), "once\ntrue");
}

#[test]
fn a_combined_definition_binds_its_name_and_registers_its_shape() {
    assert_eq!(
        run(
            "LET double = FN EXPR #(DOUBLE x :Number) -> Number = #(x * 2)\n\
             PRINT (DOUBLE 2)\n\
             PRINT (double {x = 3})"
        ),
        "4\n6"
    );
    assert_eq!(
        run("LET plus = OP #(+) OVER Str = #(\"joined\")\n\
             PRINT (\"a\" + \"b\")\n\
             PRINT (plus {left = \"a\", right = \"b\"})"),
        "joined\njoined"
    );
}

#[test]
fn a_function_no_binder_names_is_born_where_it_is_evaluated() {
    let source = "EXPR #(CONSTANTLY value :Str) -> :(FN :{} -> Str) = #(\n  \
                  FN :{} -> Str = #(value)\n\
                  )\n\
                  LET always_hi = (CONSTANTLY \"hi\")\n\
                  PRINT (always_hi {})";
    assert_eq!(run(source), "hi");
}

#[test]
fn a_keyworded_call_binds_each_type_parameter_to_its_solution() {
    let source = "EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #((PRINT Elt) ([x]))\n\
                  PRINT (WRAP 1)\n\
                  PRINT (WRAP \"s\")";
    assert_eq!(run(source), "Number\n[1]\nStr\n[s]");
}

#[test]
fn a_frame_s_value_carries_its_declared_return() {
    let source = "EXPR #(NUMS) -> :(LIST OF Any) = #([1, 2])\n\
                  EXPR #(WHICH x :(LIST OF Number)) -> Str = #(\"numbers\")\n\
                  EXPR #(WHICH x :(LIST OF Any)) -> Str = #(\"any\")\n\
                  PRINT (WHICH (NUMS))\n\
                  PRINT (WHICH [1])";
    assert_eq!(run(source), "any\nnumbers", "a container is retyped");
    let source = "UNION Maybe = #{Some: Number, None: Null}\n\
                  EXPR #(WRAP x :Number) -> Maybe = #(Maybe.Some x)\n\
                  PRINT (MATCH (WRAP 1) WITH #{:(Maybe.Some): \"some\", :Maybe: \"maybe\"})";
    assert_eq!(
        run(source),
        "some",
        "a tagged value takes the member naming its constructor"
    );
}

#[test]
fn a_return_that_may_miss_its_declared_type_refuses_the_load() {
    assert_eq!(
        run(
            "LET r = ({v = \"s\"} :! :{v :(Number | Str)})\nEXPR #(BAD) -> Number = #(r.v)\nPRINT (BAD)\nPRINT \"after\""
        ),
        "load: <test>:2:26: this body returns :(Number | Str), which may not satisfy its declared \
         return Number"
    );
    assert_eq!(
        run("EXPR #(BAD) -> Number = #(\"s\")\nPRINT (BAD)"),
        "load: <test>:1:26: this body returns Str, which can never satisfy its declared return \
         Number",
        "a body that can never return its declared type refuses the load"
    );
}

#[test]
fn a_lone_keyword_is_a_call_of_its_key() {
    assert_eq!(run("EXPR #(ONE) -> Number = #(1)\nONE\nPRINT (ONE)"), "1");
    assert_eq!(
        run("PRINT (NOPE)"),
        "load: <test>:1:7: `NOPE` has no overload visible here"
    );
}

#[test]
fn attr_reads_a_field_by_a_label_written_bare_or_quoted() {
    let source = "LET p = {x = 1, y = \"a\"}\n\
                  PRINT (ATTR p y)\n\
                  PRINT p.y\n\
                  LET which = #(y)\n\
                  PRINT (ATTR p (which))";
    assert_eq!(run(source), "a\na\na");
    assert_eq!(
        run("LET p = {x = 1, y = \"a\"}\nPRINT (ATTR p z)"),
        "load: <test>:2:7: :{x :Number y :Str} has no field z",
        "every record `p` can carry lacks `z`"
    );
    assert_eq!(
        run(
            "LET r = ({v = {x = 1, y = \"a\"}} :! :{v :(:{x :Number, y :Str} | Number)})\n\
             PRINT (ATTR r.v z)"
        ),
        "load: <test>:2:7: :(:{x :Number y :Str} | Number) may have no field z; read it through a \
         `MATCH`",
        "a member of `r.v`'s type is no record"
    );
    assert_eq!(
        run("LET p = {y = 1}\nPRINT (ATTR p \"y\")"),
        "load: <test>:2:7: no overload of `ATTR _ _` admits these arguments:\n  :{y :Number}, which \
         can never satisfy Module\n  Str, which can never satisfy Name\n  :{y :Number}, which can \
         never satisfy Type"
    );
    assert_eq!(
        run("NEWTYPE Point = :{x :Number, y :Number}\n\
             LET p = (Point {x = 1, y = 2})\n\
             PRINT p.y"),
        "2",
        "through the newtype over the record"
    );
    assert_eq!(
        run("UNION Maybe = #{Some: Number, None: Null}\nPRINT Maybe.Some"),
        "Some"
    );
    assert_eq!(
        run("UNION Maybe = #{Some: Number, None: Null}\nPRINT Maybe.Many"),
        "load: <test>:2:7: :(None | Some) has no member Many",
        "a closed projection naming no member refuses the load"
    );
    assert_eq!(run("MODULE m = (LET x = 1)\nPRINT m.x"), "1");
}

#[test]
fn a_call_by_name_admits_its_arguments_and_solves_its_own_group() {
    assert_eq!(
        run("LET f = (FN :{x :Number} -> Str = #(\"ran\"))\nPRINT (f {x = \"s\"})"),
        "load: <test>:2:7: this argument is :{x :Str}, which can never satisfy the parameters :{x \
         :Number} of :(FN :{x :Number} -> Str)",
        "an exact callee its argument can never satisfy refuses the load"
    );
    assert_eq!(
        run(
            "LET call = (FN :{f :(FN :{x :Number} -> Str), b :{y :(Number | Str)}} -> Str = #(f {x = b.y}))\n\
             PRINT (call {f = (FN :{x :Number} -> Str = #(\"ran\")), b = {y = \"s\"}})"
        ),
        "load: <test>:1:81: this argument is :{x :(Number | Str)}, which may not satisfy the \
         parameters :{x :Number} of :(FN :{x :Number} -> Str)",
        "a callee the load knows at most takes what its type says"
    );
    let pair = |call: &str| {
        run(&format!(
            "MODULE lib = ((LET f = (FN FOR ALL #[Elt] :{{x :Elt, y :Elt}} -> Str = \
             #((PRINT Elt) (\"ran\")))) (PRINT {call}))"
        ))
    };
    assert_eq!(pair("(f {x = 1, y = 2})"), "Number\nran");
    assert_eq!(
        pair("(f {x = 1, y = 2, Elt = Str})"),
        "load: <test>:1:102: this argument is :{x :Number y :Number Elt :ProperType}, which can \
         never satisfy the parameters of :(FN FOR ALL #[Elt] :{x :Elt y :Elt} -> Str)",
        "a type parameter is solved, never written"
    );
}

#[test]
fn a_type_s_field_is_the_type_its_record_declares() {
    let source = "NEWTYPE Point = :{x :Number, y :Str}\n\
                  NEWTYPE Boxed = Point\n\
                  PRINT Point.y\n\
                  PRINT Boxed.x\n\
                  LET which = #(y)\n\
                  PRINT (ATTR Point (which))\n\
                  PRINT Point.z";
    assert_eq!(run(source), "Str\nNumber\nStr\nerror: Point has no field z");
    assert_eq!(
        run("PRINT Number.y"),
        "error: Number has no field y",
        "a type with no record under it"
    );
}

#[test]
fn from_projects_a_record_to_the_fields_it_names() {
    let source = "EXPR #(PICK r :{x :Number, y :Str}) -> Str = #(\"got xy\")\n\
                  EXPR #(PICK r :{x :Number, z :Str}) -> Str = #(\"got xz\")\n\
                  LET both = {x = 1, y = \"a\", z = \"b\"}\n\
                  PRINT (#[x y] FROM both)\n\
                  PRINT (PICK (#[x y] FROM both))";
    assert_eq!(run(source), "{x = 1, y = a}\ngot xy");
    assert_eq!(
        run("LET both = {x = 1, y = \"a\", z = \"b\"}\nPRINT (#[x q] FROM both)"),
        "load: <test>:2:7: :{x :Number y :Str z :Str} has no field q",
        "every record `both` can carry lacks `q`"
    );
    assert_eq!(
        run(
            "LET r = ({v = {x = 1, y = \"a\", z = \"b\"}} :! :{v :(:{x :Number, y :Str, z :Str} | Number)})\n\
             PRINT (#[x q] FROM r.v)"
        ),
        "load: <test>:2:7: no overload of `_ FROM _` admits these arguments:\n  (:(LIST OF \
         Identifier), :(:{x :Number y :Str z :Str} | Number)), which may not satisfy (:(LIST OF \
         Name), :{})",
        "a member of `r.v`'s type is no record"
    );
}

#[test]
fn a_type_headed_application_is_a_construction() {
    let source = "UNION Maybe = #{Some: Number, None: Null}\n\
                  NEWTYPE Meters = Number\n\
                  PRINT (Maybe.Some 42)\n\
                  PRINT (Meters 3)";
    assert_eq!(run(source), "Some(42)\nMeters(3)");
    assert_eq!(
        run(&format!("{source}\nPRINT (Maybe.Some \"s\")")),
        "load: <test>:5:7: Some cannot wrap Str: its representation is Number"
    );
}

#[test]
fn eval_over_a_number_refuses_the_load() {
    assert_eq!(
        run("LET n = 1\nPRINT (EVAL n -> Number)"),
        "load: <test>:2:7: this value is Number, which can never be code for `EVAL` to run"
    );
}

#[test]
fn an_uncaught_error_ends_the_program_with_its_message() {
    assert_eq!(
        run("PRINT \"before\"\nPRINT (EVAL (#(x) USING {x = \"a\"}) -> Number)\nPRINT \"after\""),
        "before\nerror: `EVAL`'s code returned Str, which does not satisfy Number\n  \
         in `EVAL` (EVAL (#(x) USING {x = \"a\"}) -> Number) at <test>:2:7"
    );
}

#[test]
fn every_evaluation_passes_a_fault_it_receives_through_unchanged() {
    assert_eq!(
        run("EXPR #(ONE x :Number) -> Number = #(x)\n\
             PRINT [1, (ONE (ONE (EVAL (#(x) USING {x = \"s\"}) -> Number)))]"),
        "error: `EVAL`'s code returned Str, which does not satisfy Number\n  \
         in `EVAL` (EVAL (#(x) USING {x = \"s\"}) -> Number) at <test>:2:21"
    );
    assert_eq!(
        run(
            "EXPR #(DEEP) -> Number = #(1 + (EVAL (#(x) USING {x = \"s\"}) -> Number))\nPRINT {n = (DEEP)}"
        ),
        "error: `EVAL`'s code returned Str, which does not satisfy Number\n  \
         in `EVAL` (EVAL (#(x) USING {x = \"s\"}) -> Number) at <test>:1:32\n  \
         in :(FN :{} -> Number) (DEEP) at <test>:2:12",
        "through a frame's contract"
    );
}

#[test]
fn a_dict_key_that_is_no_scalar_refuses_the_load() {
    assert_eq!(
        run("LET k = [1]\nPRINT {k: 1}"),
        "load: <test>:2:7: :(LIST OF Number) cannot be a dict key"
    );
}

/// A program at `depth` in each nesting shape, beside what it prints: `depth` is the stored depth
/// of its deepest statement, and each shape's count of groups or operators is read off how the
/// parse counts it.
fn nested_programs(depth: usize) -> Vec<(&'static str, String, String)> {
    let parens = |n: usize| format!("{}1{}", "(".repeat(n), ")".repeat(n));
    let records = |n: usize| format!("{}1{}", "{a = ".repeat(n), "}".repeat(n));
    // One level for `PRINT` or `LET`, the rest for what it holds.
    let inner = depth - 1;
    // A run of `k` operators counts `k + 3` above its deepest operand.
    let folded = inner - 3;
    let pairwise = inner - 3 - 1;
    let operands = (0..=pairwise)
        .map(|index| format!("(0 + {})", 1 + index % 2))
        .collect::<Vec<_>>()
        .join(" != ");
    vec![
        (
            "parentheses",
            format!("PRINT {}", parens(inner)),
            "1".into(),
        ),
        (
            "a quote",
            format!("LET q = #{}\nPRINT (q == q)\nPRINT q", parens(inner)),
            // A quote prints its code with the parentheses written inside its own.
            format!("true\n{}", parens(inner - 1)),
        ),
        (
            "a list literal",
            format!("PRINT {}1{}", "[".repeat(inner), "]".repeat(inner)),
            format!("{}1{}", "[".repeat(inner), "]".repeat(inner)),
        ),
        (
            "a record literal",
            format!("PRINT {}", records(inner)),
            records(inner),
        ),
        (
            "a dotted chain",
            format!("LET r = {}\nPRINT r{}", records(inner), ".a".repeat(inner)),
            "1".into(),
        ),
        (
            "a folded operator run",
            format!("PRINT (1{})", " + 1".repeat(folded)),
            (folded + 1).to_string(),
        ),
        (
            "a pairwise operator run",
            format!("PRINT ({operands})"),
            "true".into(),
        ),
    ]
}

#[test]
fn a_program_nested_to_the_limit_runs_and_one_level_more_is_refused() {
    use crate::memory::program_storage;
    use crate::parse::{MAX_SYNTAX_DEPTH, parse};
    use crate::program::STACK_BYTES;
    use crate::symbols::SymbolInterner;

    let deepest = |source: &str| {
        let program = program_storage();
        let symbols = SymbolInterner::new();
        let statements = parse(program.brand(), &symbols, source).expect("parses");
        statements.iter().map(|s| s.depth()).max()
    };
    let check = move || {
        for (shape, source, printed) in nested_programs(MAX_SYNTAX_DEPTH) {
            assert_eq!(deepest(&source), Some(MAX_SYNTAX_DEPTH), "{shape}");
            assert_eq!(run(&source), printed, "{shape} at the limit");
        }
        for (shape, source, _) in nested_programs(MAX_SYNTAX_DEPTH + 1) {
            let refused = run(&source);
            assert!(
                refused.starts_with("load: ") && refused.contains(&MAX_SYNTAX_DEPTH.to_string()),
                "{shape} past the limit: {refused}"
            );
        }
    };
    std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(check)
        .expect("spawn")
        .join()
        .expect("runs within the stack");
}

#[test]
fn a_type_expression_runs_as_its_load_time_type() {
    assert_eq!(run("PRINT :(LIST OF Number)"), ":(LIST OF Number)");
    let source = "EXPR FOR ALL #[Elt] #(TWIN x :Elt AND y :Elt) -> Type = #(:(LIST OF Elt))\n\
                  PRINT (TWIN 1 AND 2)\n\
                  PRINT (TWIN \"a\" AND \"b\")";
    assert_eq!(
        run(source),
        ":(LIST OF Number)\n:(LIST OF Str)",
        "a rigid type takes each call's solution"
    );
}

#[test]
fn a_type_parameter_binds_the_argument_its_call_passes() {
    let body = "-> Type = #((PRINT Elt) (:(LIST OF Elt)))";
    assert_eq!(
        run(&format!(
            "EXPR #(MAKESET Elt :Type) {body}\nPRINT (MAKESET Number)"
        )),
        "Number\n:(LIST OF Number)",
        "by keyword"
    );
    assert_eq!(
        run(&format!(
            "LET make = FN EXPR #(MAKESET Elt :Type) {body}\nPRINT (make {{Elt = Str}})"
        )),
        "Str\n:(LIST OF Str)",
        "by name"
    );
}

#[test]
fn a_closed_type_that_does_not_elaborate_refuses_the_load() {
    assert_eq!(
        run("NEWTYPE Bad = :(Number.z)"),
        "load: <test>:1:15: Number has no member z"
    );
    assert_eq!(
        run("LET f = (FN :{} -> Type = #(:(Number.z)))"),
        "load: <test>:1:29: Number has no member z",
        "in the body of a callable no one calls"
    );
    assert_eq!(
        run("LET q = #(PRINT :(Number.z))\nPRINT \"loaded\"\nEVAL q -> Str"),
        "loaded\nerror: <test>:1:17: Number has no member z",
        "in a quote's code, reported by the `EVAL` that runs it"
    );
}

#[test]
fn the_overlap_check_reads_declared_types() {
    assert_eq!(
        run("LET Num = Number\nOP #(+) OVER Num = #(0)"),
        "load: <test>:2:1: this overload of `_ + _` takes operands the builtin \
         :(EXPR #(_ :Number + _ :Number) -> Number) already takes"
    );
}

#[test]
fn a_callable_over_a_run_bound_type_is_born_with_the_solution() {
    let source = "MODULE lib = (\
                  (LET mk = (FN FOR ALL #[Elt] :{x :Elt} -> :(FN :{y :Elt} -> Elt) = \
                  #(FN :{y :Elt} -> Elt = #(y)))) \
                  (LET g = (mk {x = 1})) \
                  (PRINT g) \
                  (PRINT (g {y = 2})))";
    assert_eq!(run(source), ":(FN :{y :Number} -> Number)\n2");
    let misfit = source.replace("(PRINT (g {y = 2}))", "(PRINT (g {y = \"s\"}))");
    assert!(
        run(&misfit).contains(
            "this argument is :{y :Str}, which can never satisfy the parameters :{y :Number} of \
             :(FN :{y :Number} -> Number)"
        ),
        "the solution makes `g` exact, so the load refuses the misfit"
    );
}

#[test]
fn a_captured_type_parameter_reads_the_enclosing_call_s_solution() {
    let source = "MODULE lib = (\
                  (LET mk = (FN FOR ALL #[Elt] :{x :Elt, y :Elt} -> :(FN :{} -> Type) = \
                  #(FN :{} -> Type = #(:(LIST OF Elt))))) \
                  (PRINT ((mk {x = 1, y = 2}) {})) \
                  (PRINT ((mk {x = \"s\", y = \"t\"}) {})))";
    assert_eq!(run(source), ":(LIST OF Number)\n:(LIST OF Str)");
}

#[test]
fn a_nominal_over_a_run_bound_type_is_declared_per_call() {
    let source = "MODULE lib = (\
                  (LET mk = (FN FOR ALL #[Elt] :{x :Elt, y :Elt} -> Str = \
                  #((NEWTYPE Boxed = :{v :Elt}) (PRINT (Boxed {v = x}))))) \
                  (mk {x = 1, y = 2}) \
                  (mk {x = \"a\", y = \"b\"}))";
    assert_eq!(run(source), "Boxed({v = 1})\nBoxed({v = a})");
}

/// A variable one argument reaches is solved from it by each call, by keyword and by name.
#[test]
fn a_variable_used_once_is_solved_by_each_call() {
    let source = "EXPR FOR ALL #[Elt] #(KIND x :Elt) -> Type = #(Elt)\n\
                  MODULE lib = (\
                  (LET kind = (FN FOR ALL #[Elt] :{x :Elt} -> Type = #(Elt))) \
                  (PRINT (KIND 1)) (PRINT (kind {x = \"s\"})))";
    assert_eq!(run(source), "Number\nStr");
}

/// A module's quantified member runs through a call: by name, written at a call's head — in
/// parentheses or not — or wrapped in an unquantified `FN` that calls it. A body binding one where
/// nothing fixes its group is refused where it is written, not when its value is read.
#[test]
fn a_quantified_function_runs_through_a_call() {
    let pick = "(LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)))";
    let module = |rest: &str| format!("MODULE lib = ({pick} {rest})");
    assert_eq!(run(&module("(PRINT (pick {x = 1}))")), "1");
    assert_eq!(run(&module("(PRINT ((pick) {x = 2}))")), "2");
    assert_eq!(
        run(
            "LET f = (FN :{} -> Number = #(LET g = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))))\n\
             PRINT (f {})"
        ),
        "load: <test>:1:30: Number does not fix `Elt`"
    );
    assert_eq!(
        run(
            "LET q = #(LET g = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)))\nPRINT (EVAL q -> Number)"
        ),
        "error: <test>:1:10: nothing fixes `Elt` here: a quantified function is read only at the \
         head of a call, held by a `LET` whose value its body does not return, or where the type \
         it is wanted at solves its group"
    );
    assert_eq!(
        run(&module(
            "(LET wrap = (FN :{x :Number} -> Number = #(pick {x = x}))) \
             (LET keep = [wrap]) \
             (PRINT (wrap {x = 2}))"
        )),
        "2"
    );
    assert_eq!(
        run("PRINT ((FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)) {x = 3})"),
        "3"
    );
    assert_eq!(
        run(
            "MODULE lib = ((LET loop = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(loop {x = x}))) \
             (PRINT \"loaded\"))"
        ),
        "loaded"
    );
    // A `$` read of a plain `LET` is an instance site inside the code: nothing there fixes `Elt`,
    // which is the quote's refusal, reported where it is run.
    assert_eq!(
        run(&module(
            "(LET q = #($pick)) (LET keep = [(EVAL q -> Number)])"
        )),
        "error: <test>:1:83: nothing fixes `Elt` here: a quantified function is read only at the \
         head of a call, held by a `LET` whose value its body does not return, or where the type \
         it is wanted at solves its group"
    );
    assert_eq!(
        run(&module(
            "(LET q = #($pick {x = 4})) (PRINT (EVAL q -> Number))"
        )),
        "4"
    );
}

/// A quantified function type is spelled only as a signature's member: a parameter's type, a
/// return type and an ascription refuse the load.
#[test]
fn a_spelled_quantified_type_refuses_the_load() {
    let quantified = ":(FN FOR ALL #[Elt] :{x :Elt} -> Elt)";
    for source in [
        "LET f = (FN :{g :(FN FOR ALL #[Elt] :{x :Elt} -> Elt)} -> Null = #(null))".to_string(),
        format!("LET f = (FN :{{}} -> {quantified} = #(null))"),
        format!("LET v = (1 :! {quantified})"),
    ] {
        let printed = run(&source);
        assert!(
            printed
                .contains("a quantified type is written only as a signature's `VAL` member type"),
            "`{source}`: {printed}"
        );
    }
}

/// A meet over a `FOR ALL` variable or a head parameter refuses the load where it is written unless
/// every operand is a signature type: each call solves the variable, so the meet cannot be taken
/// there. A meet of concrete types still elaborates.
#[test]
fn a_meet_over_a_variable_refuses_the_load() {
    assert_eq!(
        run("EXPR FOR ALL #[Elt] #(PICK x :(Elt & Number)) -> Elt = #(x)"),
        "load: <test>:1:36: a meet over a `FOR ALL` variable or head parameter meets signature types only"
    );
    assert_eq!(
        run("SIG Sg FOR ALL #[Elt] = #[(VAL x :(Elt & Number))]"),
        "load: <test>:1:40: a meet over a `FOR ALL` variable or head parameter meets signature types only"
    );
    assert_eq!(
        run("EXPR FOR ALL #[Elt] #(PICK x :(Number & Elt & Str)) -> Elt = #(x)"),
        "load: <test>:1:39: a meet over a `FOR ALL` variable or head parameter meets signature types only"
    );
    assert_eq!(run("PRINT :(Number & (Number | Str))"), "Number");
}

/// `SIG Boxes`, a `MODULE` its `BOX` fits and one it does not, and a function taking a `Boxes`.
const BOXES: &str = "SIG Boxes = #[(EXPR FOR ALL #[Elt] #(BOX _ :Elt) -> :(LIST OF Elt))]\n\
                     MODULE poly = (EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :(LIST OF Elt) = #([x]))\n\
                     MODULE mono = (EXPR #(BOX x :Number) -> :(LIST OF Number) = #([x]))\n\
                     EXPR #(TAKE m :Boxes) -> Str = #(\"fits\")\n";

#[test]
fn a_module_whose_member_is_as_general_fits_a_quantified_head() {
    assert_eq!(run(&format!("{BOXES}PRINT (TAKE poly)")), "fits");
    // A `MODULE` binder is exactly its signature at load, so the miss refuses the load.
    assert_eq!(
        run(&format!("{BOXES}PRINT (TAKE mono)")),
        "load: <test>:5:7: no overload of `TAKE _` admits this argument:\n  SIG (#(BOX _ :Number) \
         -> :(LIST OF Number)), which can never satisfy SIG (FOR ALL #[Elt] #(BOX _ :Elt) -> :(LIST \
         OF Elt))"
    );
}

#[test]
fn a_module_fits_each_application_its_overloads_answer() {
    let source = "SIG Stack FOR ALL #{Elt: Any} = #[(EXPR #(PUSH _ :Elt) -> :(LIST OF Elt))]\n\
                  LET Numbers = :(Stack WITH {Elt = Number})\n\
                  LET Strings = :(Stack WITH {Elt = Str})\n\
                  MODULE one = (EXPR #(PUSH x :Number) -> :(LIST OF Number) = #([x]))\n\
                  MODULE two = (\
                  (EXPR #(PUSH x :Number) -> :(LIST OF Number) = #([x])) \
                  (EXPR #(PUSH x :Str) -> :(LIST OF Str) = #([x])))\n\
                  EXPR #(ANY m :Stack) -> Str = #(\"stack\")\n\
                  EXPR #(NUMBERS m :Numbers) -> Str = #(\"numbers\")\n\
                  EXPR #(STRINGS m :Strings) -> Str = #(\"strings\")\n\
                  EXPR #(BOTH m :(Numbers & Strings)) -> Str = #(\"both\")\n";
    // A `MODULE` binder is exactly its signature at load, so each miss refuses the load.
    let fits = |call: &str| run(&format!("{source}PRINT ({call})"));
    assert_eq!(fits("ANY one"), "stack");
    assert_eq!(fits("NUMBERS one"), "numbers");
    assert_eq!(
        fits("STRINGS one"),
        "load: <test>:10:7: no overload of `STRINGS _` admits this argument:\n  SIG (#(PUSH _ \
         :Number) -> :(LIST OF Number)), which can never satisfy SIG FOR ALL #{Elt: Any} (#(PUSH _ \
         :Elt) -> :(LIST OF Elt)) WITH {Elt = Str}"
    );
    assert_eq!(fits("ANY two"), "stack");
    assert_eq!(fits("NUMBERS two"), "numbers");
    assert_eq!(fits("STRINGS two"), "strings");
    assert_eq!(fits("BOTH two"), "both");
    assert_eq!(
        fits("BOTH one"),
        "load: <test>:10:7: no overload of `BOTH _` admits this argument:\n  SIG (#(PUSH _ :Number) \
         -> :(LIST OF Number)), which can never satisfy (SIG FOR ALL #{Elt: Any} (#(PUSH _ :Elt) -> \
         :(LIST OF Elt)) WITH {Elt = Str}) & (SIG FOR ALL #{Elt: Any} (#(PUSH _ :Elt) -> :(LIST OF \
         Elt)) WITH {Elt = Number})"
    );
}

#[test]
fn a_signature_prints_its_head_parameters_and_a_meet_its_applications() {
    let source = "SIG Stack FOR ALL #{Elt: Any} = #[(VAL top :Elt)]\n\
                  SIG Short FOR ALL #{Size: Number} = #[(VAL size :Size)]\n\
                  PRINT Short\n\
                  PRINT :((Stack WITH {Elt = Number}) & (Stack WITH {Elt = Str}))";
    assert_eq!(
        run(source),
        "SIG FOR ALL #{Size: Number} (size: Size)\n\
         (SIG FOR ALL #{Elt: Any} (top: Elt) WITH {Elt = Number}) & \
         (SIG FOR ALL #{Elt: Any} (top: Elt) WITH {Elt = Str})"
    );
}

/// The walk reports the first refusal in walk order: a value statement's ahead of a later
/// declaration's (D4), and the other way round where the declaration comes first.
#[test]
fn the_first_refusal_in_walk_order_is_reported() {
    assert_eq!(
        run("LET a :Number = \"s\"\nNEWTYPE Bad = :(Number.z)"),
        "load: <test>:1:1: this value is Str, which can never satisfy its annotation Number"
    );
    assert_eq!(
        run("NEWTYPE Bad = :(Number.z)\nLET a :Number = \"s\""),
        "load: <test>:1:15: Number has no member z"
    );
}

/// A load over many units keys only the facts its shape cannot place, so its records index is no
/// larger than the site, path and through facts it keys.
#[test]
fn the_records_index_is_no_larger_than_the_facts_it_keys() {
    let mut source = String::from(
        "SIG Counter FOR ALL #[Carrier] = \
         #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]\n\
         EXPR FOR ALL #[Elt] #(SAME a :Elt AND b :Elt) -> Elt = #(a)\n",
    );
    for at in 0..32 {
        source.push_str(&format!("LET n{at} = {at}\n"));
    }
    for at in 0..16 {
        source.push_str(&format!(
            "LET step{at} = (FN :{{m :Counter}} -> :(m.Carrier) = \
             #(LET s = (SAME m.zero AND (m.succ {{x = m.zero}}))))\n"
        ));
    }
    let (index, facts) = super::statics::loaded(&source, |program| {
        (
            program.facts().index_bytes(),
            program.facts().keyed_fact_bytes(),
        )
    });
    eprintln!("records index: {index} bytes; the facts it keys: {facts} bytes");
    assert!(facts > 0);
    assert!(index <= facts);
}

#[test]
fn printed_code_reads_back() {
    let source = "LET q = #((LET x = 4) (PRINT \"a 'b'\" 'c'))\nPRINT q\nPRINT (q == #((LET x = 4) (PRINT \"a 'b'\" \"c\")))";
    assert_eq!(run(source), "(LET x = 4) (PRINT \"a 'b'\" \"c\")\ntrue");
}

/// Each runnable tutorial snippet — a `koan` block followed directly by a `text` block of its
/// output, as `tools/verify_snippets.py` runs them — beside its file's name.
fn tutorial_snippets() -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tutorial");
    let mut files: Vec<_> = (std::fs::read_dir(&root).expect("the tutorial is readable"))
        .map(|entry| entry.expect("a tutorial entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
        .collect();
    files.sort();
    let mut snippets = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).expect("a tutorial file is readable");
        // Each fenced block, its language beside its body and the text after it.
        let mut blocks = Vec::new();
        let mut rest = text.as_str();
        while let Some(open) = rest.find("```") {
            let after = &rest[open + 3..];
            let Some(line) = after.find('\n') else {
                break;
            };
            let language = after[..line].trim().to_string();
            let body = &after[line + 1..];
            let Some(close) = body.find("\n```") else {
                break;
            };
            rest = &body[close + 4..];
            blocks.push((language, body[..close].to_string(), rest));
        }
        for pair in blocks.windows(2) {
            let [(language, code, between), (next, _, _)] = pair else {
                continue;
            };
            let gap = between.find("```").map_or(*between, |at| &between[..at]);
            if language == "koan" && next == "text" && gap.trim().is_empty() {
                let name = file
                    .file_name()
                    .expect("a file name")
                    .to_string_lossy()
                    .to_string();
                snippets.push((name, code.clone()));
            }
        }
    }
    snippets
}

/// Every door that leaves a judgement undecided poses its question whole first: each load checks
/// that an open mark judges the types of the undecided question its door last posed, and the
/// tutorial's loads pose some.
#[test]
fn every_open_mark_poses_its_question_whole() {
    use crate::program::CellSubstrate;
    let snippets = tutorial_snippets();
    let mut posed = 0;
    for (_, code) in &snippets {
        let source = format!("{code}\n");
        let (_, counts) = crate::dispatch::walk::counted(|| {
            CellSubstrate::load::<super::Koan>(
                &source,
                "<test>",
                8,
                BuildBudget::default(),
                output(),
            )
            .map(drop)
        });
        posed += counts.posed;
    }
    assert!(posed > 0, "the tutorial's doors pose questions");
}

/// A unit record holding an undecided mark of its own lays an undecided question it posed: over
/// every tutorial program, the record keeps each door's question whole beside the marks.
#[test]
fn a_unit_record_marked_undecided_lays_its_question() {
    use crate::program::CellSubstrate;
    let mut bare = Vec::new();
    let mut laid = 0;
    for (file, code) in &tutorial_snippets() {
        let source = format!("{code}\n");
        let Ok(mut substrate) = CellSubstrate::load::<super::Koan>(
            &source,
            "<test>",
            8,
            BuildBudget::default(),
            output(),
        ) else {
            continue;
        };
        substrate.with(|running| {
            for (unit, (facts, frontier)) in running.program().facts().own_units() {
                let undecided = (frontier.own().iter())
                    .any(|noted| matches!(noted.mark, crate::scope::Mark::Open(_)));
                let posed = facts.posed.iter().any(|posed| posed.rigid.is_none());
                laid += facts.posed.len();
                if undecided && !posed {
                    bare.push(format!("{file}: {unit:?}"));
                }
            }
        });
    }
    assert!(laid > 0, "the tutorial's records lay questions");
    assert!(bare.is_empty(), "{bare:#?}");
}

/// Every derived name and path the tutorial's programs, and those reading a path through a module
/// each way one is held, read is answered by the crate: over each program's load and run, no question is
/// left out of the graph, and every reduction the domain makes over the contents it is handed is
/// what working each name out where it is met gives.
#[test]
fn no_name_is_worked_out_outside_the_crate() {
    use crate::dispatch::graph::COMPARED;
    use crate::program::CellSubstrate;
    COMPARED.with(|compared| compared.set(Some((0, 0))));
    let mut left = Vec::new();
    let snippets = tutorial_snippets();
    let snippets = (snippets.iter()).map(|(file, code)| (file.to_string(), format!("{code}\n")));
    let built = super::held_modules::one_to_each_hold_and_place().into_iter();
    for (file, source) in snippets.chain(built.map(|source| ("built".to_string(), source))) {
        let budget = BuildBudget::default();
        if let Ok(mut substrate) =
            CellSubstrate::load::<super::Koan>(&source, "<test>", 8, budget, output())
        {
            let laid = substrate.with(|running| running.binding_graph().facts.left);
            if laid > 0 {
                left.push(format!("{file}: {laid}"));
            }
        }
        run(&source);
    }
    let counts = COMPARED.with(|compared| compared.replace(None));
    let (seen, apart) = counts.expect("the test set it");
    assert!(left.is_empty(), "questions left out: {left:?}");
    assert!(seen > 0, "the tutorial's programs reduce names");
    assert_eq!(
        apart, 0,
        "of {seen} reductions, some read a name the crate gave nothing for"
    );
}
