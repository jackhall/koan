//! Instance sites: a quantified function made concrete where the type it is wanted at fixes its
//! group — an annotation, an ascription, a body's declared return, a container's element type —
//! and refused where nothing does.

use crate::scope::ShapeKind;

use super::generic::expressed;
use super::run;
use super::statics::{binder, body, interval, loaded, module_body, top};

const PICK: &str = "(LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)))";

/// `MODULE lib = (<pick> <rest>)`: `rest` beside the quantified member `pick`.
fn module(rest: &str) -> String {
    format!("MODULE lib = ({PICK} {rest})")
}

const UNFIXED: &str = "nothing fixes `Elt` here: a quantified function is read only at the head of \
                       a call, held by a `LET` whose value its body does not return, or where the \
                       type it is wanted at solves its group";

/// A plain `LET` holds a quantified value in any body, and each call of it solves; one whose
/// value its body returns is wanted at what the body is wanted at.
#[test]
fn a_quantified_binding_outside_a_module_is_held_and_each_call_solves() {
    let pick = "LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))";
    assert_eq!(run(pick), "");
    assert_eq!(
        run(&format!(
            "{pick}\nPRINT (pick {{x = 1}})\nPRINT (pick {{x = \"s\"}})"
        )),
        "1\ns"
    );
    assert_eq!(
        run(&format!(
            "EXPR #(USE z :Number) -> Number = #(\n  {pick}\n  LET kept = pick\n  \
             PRINT (kept {{x = \"s\"}})\n  kept {{x = z}}\n)\nPRINT (USE 5)"
        )),
        "s\n5"
    );
    assert_eq!(
        run(&format!("EXPR #(USE z :Number) -> Number = #({pick})")),
        "load: <test>:1:36: Number does not fix `Elt`"
    );
    assert_eq!(run(&module("(PRINT \"loaded\")")), "loaded");
}

#[test]
fn an_annotated_binding_instantiates_its_quantified_value() {
    let inc =
        "LET inc :(FN :{x :Number} -> Number) = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))\n";
    assert_eq!(run(&format!("{inc}PRINT (inc {{x = 1}})")), "1");
    assert_eq!(top(inc, "inc"), ":(FN :{x :Number} -> Number)");
    assert_eq!(
        run(&format!("{inc}PRINT (inc {{x = \"s\"}})")),
        "load: <test>:2:7: this argument is :{x :Str}, which can never satisfy the parameters :{x \
         :Number} of :(FN :{x :Number} -> Number)"
    );
    assert_eq!(
        run(&format!(
            "LET f = (FN :{{}} -> Number = #(({}) (inc {{x = 5}})))\nPRINT (f {{}})",
            inc.trim_end()
        )),
        "5"
    );
}

#[test]
fn a_module_member_is_instantiated_where_it_is_wanted() {
    assert_eq!(
        run(&module(
            "(LET inc :(FN :{x :Number} -> Number) = pick) \
             (LET keep :(LIST OF (FN :{x :Number} -> Number)) = [pick]) \
             (PRINT (inc {x = 1})) \
             (PRINT keep)"
        )),
        "1\n[:(FN :{x :Number} -> Number)]"
    );
    assert_eq!(
        run(&module(
            "(LET s = (pick :! :(FN :{x :Str} -> Str))) (PRINT s) (PRINT (s {x = \"a\"}))"
        )),
        ":(FN :{x :Str} -> Str)\na"
    );
}

/// An instance wanted at a type a binding may make a function type is each binding's to solve:
/// one wanted at the `:Type` parameter `Elt` is solved where `Elt` is a function type, and refused
/// `Unfixed` where it is none, at the call.
#[test]
fn an_instance_wanted_at_a_bound_variable_is_solved_at_each_binding() {
    let give = "EXPR #(GIVE x :Elt AT Elt :Type) -> Elt = #(\n  \
                (FN FOR ALL #[Que] :{n :Que} -> Que = #(n)))\n\
                LET inc = (FN :{n :Number} -> Number = #(n + 1))\n\
                LET got = (GIVE inc AT :(FN :{n :Number} -> Number))\n\
                PRINT (got {n = 3})";
    assert_eq!(run(give), "3");
    assert_eq!(
        run(&format!("{give}\nPRINT (GIVE 5 AT Number)")),
        "load: <test>:2:3: Number does not fix `Que`\n  in (GIVE 5 AT Number) at <test>:6:7"
    );
    assert_eq!(
        run(
            "EXPR #(CAST AS Ty :Type) -> Ty = #((FN FOR ALL #[Que] :{n :Que} -> Que = #(n)))\n\
             LET inc = (CAST AS :(FN :{n :Number} -> Number))\n\
             PRINT (inc {n = 3})"
        ),
        "3"
    );
    // At a candidate's slot, likewise: the candidate is at most *maybe* at the load.
    let same = "EXPR FOR ALL #[Ty] #(SAME x :Ty AS y :Ty) -> Str = #(\"same\")\n\
                EXPR #(GIVE x :Elt AT Elt :Type) -> Str = #(\n  \
                SAME x AS (FN FOR ALL #[Que] :{n :Que} -> Que = #(n)))\n\
                LET inc = (FN :{n :Number} -> Number = #(n + 1))\n\
                PRINT (GIVE inc AT :(FN :{n :Number} -> Number))";
    assert_eq!(run(same), "same");
    assert_eq!(
        run(&format!("{same}\nPRINT (GIVE 5 AT Number)")),
        "load: <test>:3:13: Number does not fix `Que`\n  in (GIVE 5 AT Number) at <test>:6:7"
    );
}

/// With two `SAME` overloads, `GIVE`'s use keeps both where `Elt` is open, each wanting the
/// function at its own type: each binding picks the overload, and with it the instance.
///
/// ```text
/// EXPR FOR ALL #[Ty] #(SAME x :Ty AS y :Ty) -> Str = #("same")
/// EXPR #(SAME x :Number AS y :(FN :{n :Str} -> Str)) -> Str = #("number")
/// EXPR #(GIVE x :Elt AT Elt :Type) -> Str = #(
///   SAME x AS (FN FOR ALL #[Que] :{n :Que} -> Que = #(n))
/// )
/// LET inc = (FN :{n :Number} -> Number = #(n + 1))
/// PRINT (GIVE 5 AT Number)
/// PRINT (GIVE inc AT :(FN :{n :Number} -> Number))
/// ```
#[test]
fn an_instance_wanted_at_a_bound_variable_by_two_overloads_is_each_binding_s() {
    let same = "EXPR FOR ALL #[Ty] #(SAME x :Ty AS y :Ty) -> Str = #(\"same\")\n\
                EXPR #(SAME x :Number AS y :(FN :{n :Str} -> Str)) -> Str = #(\"number\")\n\
                EXPR #(GIVE x :Elt AT Elt :Type) -> Str = #(\n  \
                SAME x AS (FN FOR ALL #[Que] :{n :Que} -> Que = #(n)))\n\
                LET inc = (FN :{n :Number} -> Number = #(n + 1))\n\
                PRINT (GIVE 5 AT Number)\n\
                PRINT (GIVE inc AT :(FN :{n :Number} -> Number))";
    assert_eq!(run(same), "number\nsame");
}

/// `APPLY`'s overloads want `pick` at different types. Inside `BOTH` the binding of the `:Type`
/// parameter `Elt` picks the overload, so it picks the instance too, whether `pick` is named or
/// written in place; a binding to a union no overload takes whole is refused at the use, beneath the
/// call making it; and the same body over `a :(Number | Str)` is refused where it is declared.
///
/// ```text
/// EXPR #(APPLY f :(FN :{n :Number} -> Number) TO x :Number) -> Str = #("number")
/// EXPR #(APPLY f :(FN :{n :Str} -> Str) TO x :Str) -> Str = #("string")
/// LET pick = (FN FOR ALL #[Que] :{n :Que} -> Que = #(n))
/// EXPR #(BOTH a :Elt AT Elt :Type) -> Str = #(APPLY pick TO a)
/// PRINT (BOTH 1 AT Number)
/// PRINT (BOTH "s" AT Str)
/// ```
#[test]
fn candidates_wanting_an_instance_at_different_types_are_each_binding_s() {
    let apply = "EXPR #(APPLY f :(FN :{n :Number} -> Number) TO x :Number) -> Str = #(\"number\")\n\
                 EXPR #(APPLY f :(FN :{n :Str} -> Str) TO x :Str) -> Str = #(\"string\")\n\
                 LET pick = (FN FOR ALL #[Que] :{n :Que} -> Que = #(n))\n";
    let both = format!(
        "{apply}EXPR #(BOTH a :Elt AT Elt :Type) -> Str = #(APPLY pick TO a)\n\
         PRINT (BOTH 1 AT Number)\nPRINT (BOTH \"s\" AT Str)"
    );
    assert_eq!(run(&both), "number\nstring");
    let literal = format!(
        "{apply}EXPR #(BOTH a :Elt AT Elt :Type) -> Str = \
         #(APPLY (FN FOR ALL #[Que] :{{n :Que}} -> Que = #(n)) TO a)\n\
         PRINT (BOTH 1 AT Number)\nPRINT (BOTH \"s\" AT Str)"
    );
    assert_eq!(run(&literal), "number\nstring");
    let refusal = "no overload of `APPLY _ TO _` admits these arguments:\n  \
                   (:(FN FOR ALL #[Que] :{n :Que} -> Que), :(Number | Str)), which may not satisfy \
                   :(EXPR #(APPLY _ :(FN :{n :Str} -> Str) TO _ :Str) -> Str)\n  \
                   (:(FN FOR ALL #[Que] :{n :Que} -> Que), :(Number | Str)), which may not satisfy \
                   :(EXPR #(APPLY _ :(FN :{n :Number} -> Number) TO _ :Number) -> Str)";
    assert_eq!(
        run(&format!(
            "{both}\nEXPR #(MIXED v :(Number | Str)) -> Str = \
             #(BOTH v AT :(Number | Str))"
        )),
        format!("load: <test>:4:44: {refusal}\n  in (BOTH v AT :(Number | Str)) at <test>:7:43")
    );
    assert_eq!(
        run(&format!(
            "{apply}EXPR #(BOTH a :(Number | Str)) -> Str = #(APPLY pick TO a)\nPRINT (BOTH 1)"
        )),
        format!("load: <test>:4:42: {refusal}")
    );
}

/// A binding that makes the wanted type reach no variable of the group refuses the stored instance
/// in the words a fresh load refuses it in.
#[test]
fn an_instance_a_binding_leaves_unreached_is_worded_as_a_fresh_load() {
    let refused = ":(FN FOR ALL #[Que] :{} -> :{a :Number b :(LIST OF Que)}) has no instance under \
                   :(FN :{} -> :{a :Number})";
    assert_eq!(
        run(
            "EXPR #(GIVE x :Elt AT Elt :Type) -> :(FN :{} -> Elt) = #(\n  \
               (FN FOR ALL #[Que] :{} -> :{a :Number, b :(LIST OF Que)} = #({a = 1, b = []})))\n\
             LET f = (GIVE {a = 1} AT :{a :Number})\n\
             PRINT ((f {}).a)"
        ),
        format!(
            "load: <test>:2:3: {refused}\n  in (GIVE {{a = 1}} AT :{{a :Number}}) at <test>:3:9"
        )
    );
    assert_eq!(
        run("LET f :(FN :{} -> :{a :Number}) = \
             (FN FOR ALL #[Que] :{} -> :{a :Number, b :(LIST OF Que)} = #({a = 1, b = []}))"),
        format!("load: <test>:1:1: {refused}")
    );
}

#[test]
fn a_member_nothing_fixes_is_refused_and_named() {
    assert_eq!(
        run(&module("(LET keep = [pick])")),
        format!("load: <test>:1:84: {UNFIXED}")
    );
    assert_eq!(
        run(
            "LET f :(FN :{x :Number} -> Number) = (FN FOR ALL #[Elt] :{x :Number} -> Number = #(x))"
        ),
        "load: <test>:1:1: :(FN FOR ALL #[Elt] :{x :Number} -> Number) has no instance under \
         :(FN :{x :Number} -> Number)"
    );
    for wanted in [":(FN :{} -> Null)", ":(FN :{x :Number} -> Str)"] {
        let source = module(&format!("(LET f {wanted} = pick)"));
        let column = source.rfind("pick").expect("the read is written") + 1;
        assert_eq!(
            run(&source),
            format!(
                "load: <test>:1:{column}: :(FN FOR ALL #[Elt] :{{x :Elt}} -> Elt) has no instance \
                 under {wanted}"
            )
        );
    }
}

#[test]
fn a_body_s_declared_return_instantiates_its_last_binding() {
    let source = "LET f = (FN :{} -> :(FN :{x :Number} -> Number) = \
                  #(LET g = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))))\n";
    assert_eq!(
        run(&format!(
            "{source}PRINT (f {{}})\nPRINT ((f {{}}) {{x = 7}})"
        )),
        ":(FN :{x :Number} -> Number)\n7"
    );
}

#[test]
fn an_instance_is_used_like_any_unquantified_function() {
    let kind = "EXPR #(KIND f :(FN :{x :Number} -> Number)) -> Str = #(\"numbers\")\n\
                EXPR FOR ALL #[Elt] #(KIND f :Elt) -> Str = #(\"any\")\n";
    assert_eq!(
        run(&format!(
            "{kind}{}",
            module(
                "(LET inc :(FN :{x :Number} -> Number) = pick) \
                 (PRINT inc) (PRINT (KIND inc)) (PRINT ((FN :{} -> :(FN :{x :Number} -> Number) = #(inc)) {}))"
            )
        )),
        ":(FN :{x :Number} -> Number)\nnumbers\n:(FN :{x :Number} -> Number)"
    );
}

#[test]
fn a_quantified_literal_is_born_as_its_instance() {
    assert_eq!(
        run(
            "LET s = ((FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)) :! :(FN :{x :Str} -> Str))\n\
             PRINT s\nPRINT (s {x = \"b\"})"
        ),
        ":(FN :{x :Str} -> Str)\nb"
    );
    assert_eq!(
        run("LET keep = [(FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))]"),
        format!("load: <test>:1:13: {UNFIXED}")
    );
}

#[test]
fn an_instance_solving_a_run_bound_type_is_made_at_each_call() {
    assert_eq!(
        run(
            "EXPR FOR ALL #[Outer] #(WRAP y :Outer) -> :(FN :{x :Outer} -> Outer) = #(\n  \
             LET f :(FN :{x :Outer} -> Outer) = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))\n)\n\
             PRINT (WRAP 1)\n\
             PRINT ((WRAP \"s\") {x = \"t\"})"
        ),
        ":(FN :{x :Number} -> Number)\nt"
    );
}

/// `WRAP`, binding `Outer` at each call, returning `ret` from `body`.
fn wrap(ret: &str, body: &str) -> String {
    format!("(EXPR FOR ALL #[Outer] #(WRAP a :Outer) -> {ret} = #({body}))")
}

#[test]
fn a_name_is_instantiated_at_a_type_each_run_binds() {
    assert_eq!(
        run(&module(&format!(
            "{} (PRINT (WRAP 1)) (PRINT (WRAP \"s\")) (PRINT ((WRAP 1) {{x = 5}}))",
            wrap(":(FN :{x :Outer} -> Outer)", "pick")
        ))),
        ":(FN :{x :Number} -> Number)\n:(FN :{x :Str} -> Str)\n5"
    );
}

#[test]
fn an_instance_over_a_run_bound_type_is_exactly_that_instance() {
    let source = module(&format!(
        "{} (PRINT (WRAP true))",
        wrap(
            ":(FN :{x :Outer} -> Outer)",
            "(LET f = (pick :! :(FN :{x :Outer} -> Outer))) (f)"
        )
    ));
    loaded(&source, |program| {
        let wrap = expressed(program, module_body(program, "lib"), "WRAP");
        let typed = interval(program, wrap, "f");
        assert_eq!(typed.lower, typed.upper, "the instance is exact");
        assert_eq!(binder(program, wrap, "f"), ":(FN :{x :Outer} -> Outer)");
    });
    assert_eq!(run(&source), ":(FN :{x :Bool} -> Bool)");
}

#[test]
fn a_literal_written_in_place_is_born_at_a_type_each_run_binds() {
    assert_eq!(
        run(&format!(
            "{}\nPRINT (WRAP true)",
            wrap(
                ":(FN :{x :Outer} -> Outer)",
                "(FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)) :! :(FN :{x :Outer} -> Outer)"
            )
        )),
        ":(FN :{x :Bool} -> Bool)"
    );
}

#[test]
fn a_keyworded_argument_is_instantiated_at_a_type_each_run_binds() {
    let using = |argument: &str, call: &str| {
        run(&module(&format!(
            "{} (PRINT {call})",
            wrap(
                "Outer",
                &format!(
                    "(EXPR #(USE f :(FN :{{x :Outer}} -> Outer)) -> Outer = #(f {{x = a}})) \
                     (USE {argument})"
                )
            )
        )))
    };
    assert_eq!(using("pick", "(WRAP 5)"), "5");
    assert_eq!(
        using(
            "(FN FOR ALL #[Item] :{x :Item} -> Item = #(x))",
            "(WRAP \"s\")"
        ),
        "s"
    );
}

#[test]
fn a_call_by_name_and_a_container_instantiate_at_a_type_each_run_binds() {
    assert_eq!(
        run(&module(&format!(
            "{} (PRINT (WRAP 7))",
            wrap(
                "Outer",
                "(LET use = (FN :{f :(FN :{x :Outer} -> Outer)} -> Outer = #(f {x = a}))) \
                 (use {f = pick})"
            )
        ))),
        "7"
    );
    assert_eq!(
        run(&module(&format!(
            "{} (PRINT (WRAP 1))",
            wrap(
                ":(LIST OF (FN :{x :Outer} -> Outer))",
                "(LET fs :(LIST OF (FN :{x :Outer} -> Outer)) = [pick]) (fs)"
            )
        ))),
        "[:(FN :{x :Number} -> Number)]"
    );
}

#[test]
fn a_nested_callable_reads_an_instance_s_variable_through_a_type_capture() {
    let returns = ":(FN :{x :Outer} -> Outer)";
    let go = format!("(LET go = (FN :{{}} -> {returns} = #(pick))) (go {{}})");
    let source = module(&format!("{} (PRINT (WRAP 1))", wrap(returns, &go)));
    loaded(&source, |program| {
        let wrap = expressed(program, module_body(program, "lib"), "WRAP");
        assert_eq!(
            (program.facts().type_captures(body(program, wrap, "go"))).len(),
            1
        );
    });
    assert_eq!(run(&source), ":(FN :{x :Number} -> Number)");
    let inner = format!("(LET inner = (FN :{{}} -> {returns} = #(pick))) (inner {{}})");
    let go = format!("(LET go = (FN :{{}} -> {returns} = #({inner}))) (go {{}})");
    assert_eq!(
        run(&module(&format!("{} (PRINT (WRAP 1))", wrap(returns, &go)))),
        ":(FN :{x :Number} -> Number)",
        "a callable between the site and the variable's home passes the capture on"
    );
}

#[test]
fn a_block_between_an_instance_site_and_the_variables_home_is_a_hop() {
    let source = module(
        "(EXPR FOR ALL #{Outer: Number} #(MID x :Outer) -> Bool = \
         #(0 < ((pick :! :(FN :{x :Outer} -> Outer)) {x = x}) < 3)) \
         (PRINT (MID 1))",
    );
    loaded(&source, |program| {
        let mid = expressed(program, module_body(program, "lib"), "MID");
        assert!(
            mid.nested_shapes()
                .iter()
                .any(|(_, nested)| nested.kind() == ShapeKind::Block),
            "the run's shared operand is hoisted into a block"
        );
    });
    assert_eq!(run(&source), "true");
}

#[test]
fn instances_made_under_one_binding_are_equal() {
    assert_eq!(
        run(&module(&format!(
            "{} (PRINT ((WRAP 1) == (WRAP 2))) (PRINT ((WRAP 1) == (WRAP \"s\")))",
            wrap(":(FN :{x :Outer} -> Outer)", "pick")
        ))),
        "true\nfalse"
    );
    let returns = ":(FN :{x :Outer} -> Outer)";
    assert_eq!(
        run(&module(&format!(
            "(EXPR FOR ALL #[Outer] #(MAKE a :Outer) -> :(FN :{{}} -> {returns}) = \
             #(FN :{{}} -> {returns} = #(pick))) \
             (PRINT ((MAKE 1) == (MAKE 2))) (PRINT ((MAKE 1) == (MAKE \"s\")))"
        ))),
        "true\nfalse"
    );
}

#[test]
fn an_instance_body_reads_its_solution_and_calls_its_siblings() {
    let source = "MODULE lib = (\
                  (LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #((PRINT Elt) (other {x = x})))) \
                  (LET other = (FN FOR ALL #[Item] :{x :Item} -> Item = \
                  #((LET unused = (FN :{} -> Number = #(pick {x = 1}))) (x)))) \
                  (LET inc :(FN :{x :Number} -> Number) = pick) \
                  (PRINT (inc {x = 9})))";
    assert_eq!(run(source), "Number\n9");
}

#[test]
fn instances_are_equal_at_one_solution() {
    assert_eq!(
        run(&module(
            "(LET a :(FN :{x :Number} -> Number) = pick) \
             (LET b :(FN :{x :Number} -> Number) = pick) \
             (LET c :(FN :{x :Str} -> Str) = pick) \
             (PRINT (a == b)) (PRINT (a == c))"
        )),
        "true\nfalse"
    );
}

#[test]
fn a_keyworded_argument_is_instantiated_at_its_slot() {
    let twice = "EXPR #(TWICE f :(FN :{x :Number} -> Number) AT y :Number) -> Number = \
                 #(f {x = (f {x = y})})\n";
    assert_eq!(
        run(&format!(
            "{twice}{}",
            module("(PRINT (TWICE pick AT 1)) (PRINT (TWICE (pick) AT 2))")
        )),
        "1\n2"
    );
    let apply = "EXPR FOR ALL #[Elt] #(APPLY f :(FN :{x :Elt} -> Elt) TO y :Elt) -> Elt = \
                 #(f {x = y})\n";
    assert_eq!(
        run(&format!(
            "{apply}{}\nPRINT (APPLY (FN FOR ALL #[Item] :{{x :Item}} -> Item = #(x)) TO 3)",
            module("(PRINT (APPLY pick TO 1))")
        )),
        "1\n3"
    );
}

#[test]
fn a_quantified_slot_is_solved_from_the_other_arguments_first() {
    let map = "EXPR FOR ALL #[Elt Out] #(MAP f :(FN :{x :Elt} -> Out) AT y :Elt) -> Out = \
               #(f {x = y})\n";
    let source = format!("{map}{}", module("(LET m = (MAP pick AT 1)) (PRINT m)"));
    assert_eq!(run(&source), "1");
    loaded(&source, |program| {
        assert_eq!(binder(program, module_body(program, "lib"), "m"), "Number");
    });
    let apply = "EXPR FOR ALL #[Elt] #(APPLY f :(FN :{x :Elt} -> Elt) TO y :Elt) -> Elt = \
                 #(f {x = y})\n";
    let source = format!(
        "{apply}{}",
        module("(LET g = (FN :{y :(Number | Str)} -> :(Number | Str) = #(APPLY pick TO y)))")
    );
    let column = source.rfind("pick").expect("the argument is written") + 1;
    assert_eq!(
        run(&source),
        format!(
            "load: <test>:2:{}: {UNFIXED}",
            column - source.rfind('\n').unwrap() - 1
        )
    );
}

#[test]
fn candidates_take_an_instance_argument_at_their_own_slots() {
    let using = "EXPR #(USE f :(FN :{x :Number} -> Number) WITH y :Number) -> Str = #(\"numbers\")\n\
                 EXPR #(USE f :(FN :{x :Str} -> Str) WITH y :Str) -> Str = #(\"strings\")\n";
    assert_eq!(
        run(&format!("{using}{}", module("(PRINT (USE pick WITH 1))"))),
        "numbers"
    );
    let take = "EXPR #(TAKE f :(FN :{x :Number} -> Number) AND y :Number) -> Str = #(\"n\")\n\
                EXPR #(TAKE f :(FN :{x :Str} -> Str) AND y :Str) -> Str = #(\"s\")\n";
    assert_eq!(
        run(&format!(
            "{take}{}",
            module("(LET g = (FN :{y :(Number | Str)} -> Str = #(TAKE pick AND y)))")
        )),
        "load: <test>:3:116: no overload of `TAKE _ AND _` admits these arguments:\n  \
         (:(FN FOR ALL #[Elt] :{x :Elt} -> Elt), :(Number | Str)), which may not satisfy \
         :(EXPR #(TAKE _ :(FN :{x :Str} -> Str) AND _ :Str) -> Str)\n  \
         (:(FN FOR ALL #[Elt] :{x :Elt} -> Elt), :(Number | Str)), which may not satisfy \
         :(EXPR #(TAKE _ :(FN :{x :Number} -> Number) AND _ :Number) -> Str)"
    );
}

#[test]
fn a_container_argument_takes_no_wanted_type_unless_ascribed() {
    let keep = "EXPR #(KEEP fs :(LIST OF (FN :{x :Number} -> Number))) -> Str = #(\"kept\")\n";
    assert_eq!(
        run(&format!("{keep}{}", module("(KEEP [pick])"))),
        format!("load: <test>:2:78: {UNFIXED}")
    );
    assert_eq!(
        run(&format!(
            "{keep}{}",
            module("(PRINT (KEEP ([pick] :! :(LIST OF (FN :{x :Number} -> Number)))))")
        )),
        "kept"
    );
}

#[test]
fn a_call_by_name_pushes_its_parameters_to_its_record() {
    assert_eq!(
        run(&module(
            "(LET use = (FN :{f :(FN :{g :(FN :{x :Number} -> Number)} -> Number)} -> Number = \
             #(f {g = pick}))) \
             (PRINT (use {f = (FN :{g :(FN :{x :Number} -> Number)} -> Number = #(g {x = 3}))}))"
        )),
        "3"
    );
    assert_eq!(
        run(&module(
            "(LET apply = (FN FOR ALL #[Item] :{f :(FN :{x :Item} -> Item), y :Item} -> Item = \
             #(f {x = y}))) \
             (PRINT (apply {f = pick, y = 4}))"
        )),
        "4"
    );
}

/// A Miri slate test: an instance of a member of a two-member knot whose closure holds an edge to
/// its sibling and a captured string, made at a frame's last statement and called after the frame
/// hands it back.
#[test]
fn an_instance_made_in_a_frame_is_called_where_it_lands() {
    let source = "MODULE lib = (\
                  (LET tag = \"seen\") \
                  (LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #((PRINT tag) (other {x = x})))) \
                  (LET other = (FN FOR ALL #[Item] :{x :Item} -> Item = \
                  #((LET unused = (FN :{} -> Number = #(pick {x = 1}))) (x)))) \
                  (LET mk = (FN :{} -> :(FN :{x :Number} -> Number) = #(pick))) \
                  (LET got = (mk {})) \
                  (PRINT (got {x = 9})))";
    assert_eq!(run(source), "seen\n9");
}

#[test]
fn a_shared_variable_another_argument_leaves_open_is_refused() {
    let map = "EXPR FOR ALL #[Elt Out] #(MAP f :(FN :{x :Elt} -> Out) AT y :Elt) -> Out = \
               #(f {x = y})\n";
    let source = format!(
        "{map}{}",
        module("(LET g = (FN :{y :(Number | Str)} -> :(Number | Str) = #(MAP pick AT y)))")
    );
    let line = &source[source.rfind('\n').unwrap() + 1..];
    let column = line.rfind("pick").expect("the argument is written") + 1;
    assert_eq!(run(&source), format!("load: <test>:2:{column}: {UNFIXED}"));
}

#[test]
fn other_arguments_that_never_fit_drop_the_candidate() {
    let pair = "EXPR FOR ALL #[Elt] #(PAIR f :(FN :{x :Elt} -> Elt) WITH y :(LIST OF Elt)) -> Str = \
                #(\"paired\")\n";
    // The quantified argument is listed at its scheme: no instance of it is made.
    assert_eq!(
        run(&format!("{pair}{}", module("(PAIR pick WITH 1)"))),
        "load: <test>:2:72: no overload of `PAIR _ WITH _` admits these arguments:\n  \
         (:(FN FOR ALL #[Elt] :{x :Elt} -> Elt), Number), which can never satisfy \
         :(EXPR FOR ALL #[Elt] #(PAIR _ :(FN :{x :Elt} -> Elt) WITH _ :(LIST OF Elt)) -> Str)"
    );
}

#[test]
fn an_instance_bound_by_name_keeps_its_exact_type() {
    let source = module("(LET inc :(FN :{x :Number} -> Number) = pick) (PRINT (inc {x = \"s\"}))");
    let column = source.rfind("(inc").expect("the call is written") + 1;
    assert_eq!(
        run(&source),
        format!(
            "load: <test>:1:{column}: this argument is :{{x :Str}}, which can never satisfy the \
             parameters :{{x :Number}} of :(FN :{{x :Number}} -> Number)"
        )
    );
}

#[test]
fn a_union_wanted_type_fixes_nothing_and_renders_as_written() {
    let source = module("(LET f :((FN :{x :Number} -> Number) | Null) = pick)");
    let column = source.rfind("pick").expect("the read is written") + 1;
    assert_eq!(
        run(&source),
        format!(
            "load: <test>:1:{column}: :((FN :{{x :Number}} -> Number) | Null) does not fix `Elt`"
        )
    );
}

const RANKED_APPLY: &str = "EXPR #(APPLY 2 TO 1)\n\
                            EXPR FOR ALL #[Elt] #(APPLY f :(FN :{x :Elt} -> Elt) TO y :Elt) -> Elt = \
                            #(f {x = y})\n";

/// `g` calls `call` over a parameter `b` declared `Number | Str`, once with each.
fn over_b(call: &str) -> String {
    module(&format!(
        "(LET g = (FN :{{b :(Number | Str)}} -> :(Number | Str) = #({call}))) \
         (PRINT (g {{b = 1}})) (PRINT (g {{b = \"s\"}}))"
    ))
}

#[test]
fn an_instance_argument_ranked_after_its_variables_solve_takes_their_solution() {
    assert_eq!(
        run(&format!("{RANKED_APPLY}{}", over_b("APPLY pick TO b"))),
        "1\ns"
    );
}

#[test]
fn a_written_order_instance_argument_after_its_variables_solve_takes_their_solution() {
    let with = "EXPR FOR ALL #[Elt] #(WITH y :Elt DO f :(FN :{x :Elt} -> Elt)) -> Elt = \
                #(f {x = y})\n";
    assert_eq!(run(&format!("{with}{}", over_b("WITH b DO pick"))), "1\ns");
}

#[test]
fn a_variable_the_instance_arguments_own_class_solves_keeps_the_closed_point_rule() {
    let map = "EXPR #(MAP 2 AT 1)\n\
               EXPR FOR ALL #[Elt Out] #(MAP f :(FN :{x :Elt} -> Out) AT y :Elt) -> Out = \
               #(f {x = y})\n";
    assert_eq!(run(&format!("{map}{}", over_b("MAP pick AT b"))), "1\ns");
}

/// `pick` shares `x`'s class, and `x` contributes `Number | Str`: the solve reads that type exactly,
/// so `pick` is made at it.
#[test]
fn an_instance_argument_sharing_a_class_with_a_contribution_takes_it() {
    let pair = "EXPR #(PAIR 1 WITH 1)\n\
                EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH f :(FN :{x :Elt} -> Elt)) -> Elt = \
                #(f {x = x})\n";
    assert_eq!(
        run(&format!("{pair}{}", over_b("PAIR b WITH pick"))),
        "1\ns"
    );
}

/// [`over_b`] with the quantified member `member` beside `pick`.
fn beside_over_b(member: &str, call: &str) -> String {
    over_b(call).replacen(" (LET g", &format!(" {member} (LET g"), 1)
}

/// By name, `pick` shares the one class with `x`, which contributes `Number | Str`: made at it, as
/// `PAIR b WITH pick` is.
#[test]
fn an_instance_field_sharing_the_class_with_a_contribution_takes_it() {
    let h =
        "(LET h = (FN FOR ALL #[Elt] :{x :Elt, f :(FN :{x :Elt} -> Elt)} -> Elt = #(f {x = x})))";
    assert_eq!(run(&beside_over_b(h, "h {x = b, f = pick}")), "1\ns");
}

/// `y = 1` can never fit `LIST OF Item`, so no call of `ap` admits.
#[test]
fn an_instance_field_whose_other_fields_never_fit_refuses_the_call() {
    let ap = "(LET ap = (FN FOR ALL #[Item] :{f :(FN :{x :Item} -> Item), y :(LIST OF Item)} -> \
              :(FN :{x :Item} -> Item) = #(f)))";
    let refused = run(&beside_over_b(ap, "ap {f = pick, y = 1}"));
    assert!(
        refused.starts_with("load:") && refused.contains("which can never satisfy the parameters"),
        "{refused}"
    );
}

#[test]
fn an_earlier_argument_over_a_lexical_variable_fixes_the_instance_at_each_binding() {
    let source = format!(
        "{RANKED_APPLY}{}",
        module(
            "(EXPR FOR ALL #[Outer] #(WRAP xs :(LIST OF Outer)) -> :(LIST OF Outer) = \
             #((LET r = (APPLY pick TO xs)) (r))) \
             (PRINT (WRAP [1])) (PRINT (WRAP [\"s\"]))"
        )
    );
    // `pick` is made at `Elt = LIST OF Outer`, which the call returns exactly.
    loaded(&source, |program| {
        let wrap = expressed(program, module_body(program, "lib"), "WRAP");
        let typed = interval(program, wrap, "r");
        assert_eq!(typed.lower, typed.upper, "the call is exact");
        assert_eq!(binder(program, wrap, "r"), ":(LIST OF Outer)");
    });
    assert_eq!(run(&source), "[1]\n[s]");
}

/// `Outer`'s element fixes the instance: the solve over `xs :Outer` reads no end, so `pick` is
/// made at `Elt = (ELEMENT OF Outer)`, which each binding of `Outer` reduces to its own element.
#[test]
fn an_earlier_argument_over_a_lexical_variables_element_fixes_the_instance() {
    let apply = "EXPR #(APPLY 2 TO 1)\n\
                 EXPR FOR ALL #[Elt] #(APPLY f :(FN :{x :Elt} -> Elt) TO y :(LIST OF Elt)) -> \
                 :(LIST OF Elt) = \
                 #(MATCH (y 0) UNDER Result WITH #{Ok: ([(f {x = it})]), Error: (y)})\n";
    let source = format!(
        "{apply}{}",
        module(
            "(EXPR FOR ALL #{Outer: :(LIST OF Number)} #(WRAP xs :Outer) -> :(LIST OF Number) = \
             #(APPLY pick TO xs)) (PRINT (WRAP [1])) (PRINT (WRAP [2, 3]))"
        )
    );
    assert_eq!(run(&source), "[1]\n[2]");
}

/// A function has no piece to read, so `Outer` is read through its bound, which a run binding it
/// lower does not reproduce: the solve is stored whole, and `Elt` is the name its solution types.
/// The instance is fixed at that name, and each run solves it under its own binding of `Outer`.
#[test]
fn an_earlier_argument_read_through_a_lexical_bound_fixes_the_instance_at_its_solve() {
    let apply = "EXPR #(APPLY 2 TO 1)\n\
                 EXPR FOR ALL #[Elt] #(APPLY f :(FN :{x :Elt} -> Elt) TO y :(FN :{x :Number} -> Elt)) \
                 -> Elt = #(f {x = (y {x = 1})})\n";
    let source = format!(
        "{apply}{}",
        module(
            "(EXPR #(WRAP g :Outer AT Outer :Type) -> Number = #(APPLY pick TO g)) \
             (PRINT (WRAP (FN :{x :Number} -> Number = #(x)) AT :(FN :{x :Number} -> Number)))"
        )
    );
    assert_eq!(run(&source), "1");
}

/// A piece of a solve stored whole is opaque, so whether an instance argument wanted at it is wanted
/// at a function type is each binding's: an instance lies under every binding's piece of
/// `{v :Number}` here, and the call runs; none of `pick`'s, over `{x :Elt}`, does, and the load
/// refuses the call.
#[test]
fn an_instance_argument_at_a_piece_of_a_stored_solve_is_solved_at_each_binding() {
    let apply = "EXPR FOR ALL #{Holder: :{size :(FN :{v :Number} -> Number)}, Res: Any} \
                 #(APPLY x :Holder AND h :(FN :{v :Number} -> Res) WITH f :(Holder.size)) -> \
                 :(Holder.size) = #(f)\n";
    let go = |read: &str| {
        format!(
            "(EXPR #(GO g :Outer AT Outer :Type) -> Number = \
             #((LET k = (APPLY {{size = (FN :{{v :Number}} -> Number = #(v + 1))}} AND g WITH \
             {read})) (k {{v = 1}}))) (PRINT (GO (FN :{{v :Number}} -> Number = #(v)) \
             AT :(FN :{{v :Number}} -> Number)))"
        )
    };
    let solved = format!(
        "{apply}MODULE lib = ({})",
        go("(FN FOR ALL #[Elt] :{v :Elt} -> Elt = #(v))")
    );
    assert_eq!(run(&solved), "1");
    let refused = run(&format!("{apply}{}", module(&go("pick"))));
    assert!(
        refused.starts_with("load: ")
            && refused.contains("no overload of `APPLY _ AND _ WITH _` admits these arguments"),
        "{refused}"
    );
}

#[test]
fn a_candidate_over_a_lexical_variable_fixes_an_instance_argument() {
    let source = module(&format!(
        "{} (PRINT (WRAP 1)) (PRINT (WRAP \"s\"))",
        wrap(
            "Outer",
            "(EXPR #(APPLY 2 TO 1)) \
             (EXPR FOR ALL #[Elt] #(APPLY f :(FN :{x :Elt} -> Elt) TO y :Elt) -> Elt = \
             #(f {x = y})) \
             (APPLY pick TO a)"
        )
    ));
    assert_eq!(run(&source), "1\ns");
}

#[test]
fn a_shared_variable_a_reproducible_solve_fixes_takes_its_point() {
    let map = "EXPR FOR ALL #[Elt Out] #(MAP f :(FN :{x :Elt} -> Out) AT y :Elt) -> Out = \
               #(f {x = y})\n";
    let source = format!(
        "{map}{}",
        module(
            "(EXPR FOR ALL #[Outer] #(WRAP xs :(LIST OF Outer)) -> :(LIST OF Outer) = #(MAP pick AT xs)) \
             (PRINT (WRAP [1])) (PRINT (WRAP [\"s\"]))"
        )
    );
    assert_eq!(run(&source), "[1]\n[s]");
}

#[test]
fn an_earlier_contribution_that_never_admits_drops_the_candidate() {
    let apply = "EXPR #(APPLY 2 TO 1)\n\
                 EXPR FOR ALL #[Elt] #(APPLY f :(FN :{x :Elt} -> Elt) TO y :(LIST OF Elt)) -> Str = \
                 #(\"applied\")\n";
    let refused = run(&format!(
        "{apply}{}",
        module("(LET g = (FN :{m :((LIST OF Number) | Null)} -> Str = #(APPLY pick TO m)))")
    ));
    assert!(
        refused.starts_with("load:") && refused.contains("no overload of `APPLY _ TO _`"),
        "{refused}"
    );
}

#[test]
fn an_instance_argument_after_two_earlier_classes_takes_each_class_s_solution() {
    // `y` solves `Elt` at class 0; `h`, at class 1, solves `Key` and reads `Elt` again.
    let pick3 = "EXPR #(PICK 3 AT 1 OR 2)\n\
                 EXPR FOR ALL #[Elt Key] \
                 #(PICK f :(FN :{x :Elt} -> Elt) AT y :Elt OR h :(FN :{x :Elt} -> Key)) -> Elt = \
                 #(f {x = y})\n";
    let source = format!(
        "{pick3}{}",
        module(
            "(LET h = (FN :{x :(Number | Str)} -> Bool = #(true))) \
             (LET g = (FN :{b :(Number | Str)} -> :(Number | Str) = #(PICK pick AT b OR h))) \
             (PRINT (g {b = 1})) (PRINT (g {b = \"s\"}))"
        )
    );
    assert_eq!(run(&source), "1\ns");
}

#[test]
fn a_later_earlier_class_checks_what_an_earlier_one_solved() {
    // `y` solves `Elt` to `Number | Str` at class 0, reaching it only from above; `h` at class 1
    // is admitted against that, and its `a = 1` gives `Elt` no lower end.
    let source = concat!(
        "EXPR #(PICK 3 AT 1 OR 2)\n",
        "EXPR FOR ALL #[Elt Key] #(PICK f :(FN :{x :Elt} -> Elt) AT y :(FN :{x :Elt} -> Null) ",
        "OR h :{a :Elt, b :Key}) -> Elt = #(f {x = h.a})\n",
        "MODULE lib = ((LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))) ",
        "(LET g = (FN :{y :(FN :{x :(Number | Str)} -> Null)} -> :(Number | Str) = ",
        "#(PICK pick AT y OR {a = 1, b = true}))) ",
        "(PRINT (g {y = (FN :{x :(Number | Str)} -> Null = #(null))})))",
    );
    assert_eq!(run(source), "1");
}

/// `APPLY`, quantified, beside `lib`, whose `WRAP` passes `pick` and its own `a` declared at
/// `wrapped` to `APPLY`, and returns `ret`. `ranked` ranks `APPLY`'s `y` before `f`.
fn applied_through(ranked: bool, wrapped: &str, ret: &str) -> String {
    let ranking = match ranked {
        true => "EXPR #(APPLY 2 TO 1)\n",
        false => "",
    };
    format!(
        r#"{ranking}EXPR FOR ALL #[Elt] #(APPLY f :(FN :{{x :Elt}} -> Elt) TO y :Elt) -> Elt = #(
  f {{x = y}}
)
MODULE lib = (
  LET pick = (FN FOR ALL #[Elt] :{{x :Elt}} -> Elt = #(x))
  EXPR {wrapped} -> {ret} = #(
    APPLY pick TO a
  )
  PRINT (WRAP 1)
)
"#
    )
}

/// An argument declared at `Any` among those that solve an instance site's variables is refused at
/// load, whatever `APPLY` ranks; declared at a `FOR ALL` name, the same site loads. `APPLY` ranks
/// `y` first, so `y` solves `Elt` before `f` is made.
#[test]
fn an_argument_declared_any_beside_an_instance_site_is_refused() {
    for ranked in [true, false] {
        let line = if ranked { 7 } else { 6 };
        assert_eq!(
            run(&applied_through(ranked, "#(WRAP a :Any)", "Number")),
            format!(
                "load: <test>:{line}:18: Any erases what it holds, so no slot is declared at it; \
                 declare a `FOR ALL` name for this slot"
            )
        );
    }
    let loaded = run(&applied_through(
        true,
        "FOR ALL #[Tee] #(WRAP a :Tee)",
        "Tee",
    ));
    assert_eq!(loaded, "1");
}

/// An argument a binding may make one type, at a slot ranked after the instance site's, fixes the
/// site where it is: the load keeps the candidate, and the binding of `Tee`, the type `a`'s value
/// carries, makes `a` and `[a, 1]` one type.
#[test]
fn a_later_argument_a_binding_makes_one_type_fixes_the_instance_site() {
    assert_eq!(
        run(&applied_through(
            false,
            "FOR ALL #[Tee] #(WRAP a :Tee)",
            "Tee"
        )),
        "1"
    );
    let listed = r#"EXPR FOR ALL #[Elt] #(APPLY f :(FN :{x :Elt} -> Elt) TO y :(LIST OF Elt)) -> :(LIST OF Elt) = #(
  MATCH (y 0) UNDER Result WITH #{Ok: ([(f {x = it})]), Error: (y)}
)
MODULE lib = (
  LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))
  EXPR FOR ALL #[Tee] #(WRAP a :Tee) -> :(LIST OF :(Tee | Number)) = #(
    APPLY pick TO [a, 1]
  )
  PRINT (WRAP 1)
  PRINT (WRAP "s")
)
"#;
    assert_eq!(run(listed), "[1]\n[s]");
}

/// Whether loading `source` refuses with a diagnostic ending in `message`; a refused load prints
/// nothing.
fn refuses(source: &str, message: &str) -> bool {
    let printed = run(source);
    printed.starts_with("load: ") && printed.ends_with(message)
}

/// The refusal of a call-only `name` read as a value.
fn call_only(name: &str) -> String {
    format!(
        "`{name}` is quantified, so it is read only at the head of a call; wrap it in an \
         unquantified `FN` to pass it"
    )
}

/// The refusal of a quantified function `name` a splice or an `EVAL`'s offer passes into code.
fn passed(name: &str) -> String {
    format!(
        "`{name}` is quantified, and a splice or an `EVAL`'s offer passes its value into code, \
         where no instance of it is made; wrap it in an unquantified `FN` to pass it"
    )
}

/// The refusal of a quantified `name` read as a value by a fellow member of its own component.
fn fellow(name: &str) -> String {
    format!(
        "`{name}` is generic, and a binding in the same cycle reads it as a value before any \
         instance of it exists; call it inside a `FN` that writes its types instead"
    )
}

/// A keyworded form's name and a surfaced quantified member are read only at the head of a call,
/// a `$` read included; a splice or an `EVAL`'s offer passes any quantified function's value, and
/// refuses it. Any other read of a plain `LET` is an instance site, in a module body or not.
#[test]
fn a_call_only_quantified_function_is_read_only_at_the_head_of_a_call() {
    let pick = "LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))";
    let in_module = "MODULE m = (LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)))";
    let identity = "MODULE n = (LET identity = (FN FOR ALL #[Item] :{x :Item} -> Item = #(x)))\n\
                    SIG Ident = #[(VAL identity :(FN FOR ALL #[Item] :{x :Item} -> Item))]";
    let member = |rest: &str| format!("MODULE lib = (({pick}) ({rest}))");
    for (source, name) in [
        (
            "LET pick = FN EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Elt = #(x)\nLET keep = [pick]"
                .to_string(),
            "pick",
        ),
        (
            "(LET pick = FN EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Elt = #(x))\nLET keep = [pick]"
                .to_string(),
            "pick",
        ),
        (format!("{in_module}\nUSING m SCOPE (pick)"), "pick"),
        (
            format!("{identity}\nUSING (n :! Ident) SCOPE (identity)"),
            "identity",
        ),
    ] {
        assert!(
            refuses(&source, &call_only(name)),
            "`{source}` refuses the read: {}",
            run(&source)
        );
    }
    // An `EVAL` offering the name passes its value into the code.
    let offered = member(
        "LET run = (FN :{body :(Expression NEEDING #[pick])} -> Number = #(EVAL body -> Number))",
    );
    assert!(
        refuses(&offered, &passed("pick")),
        "`{offered}` refuses the offer: {}",
        run(&offered)
    );
    for source in [
        format!("{pick}\nLET keep = [(FN :{{x :Number}} -> Number = #(pick {{x = x}}))]"),
        format!("{pick}\nPRINT (pick {{x = 1}})"),
        format!("{pick}\nPRINT ((pick) {{x = 1}})"),
        format!("{pick}\nLET keep :(LIST OF (FN :{{x :Number}} -> Number)) = [pick]"),
        member("LET keep :(LIST OF (FN :{x :Number} -> Number)) = [pick]"),
        member("LET f = (FN :{} -> :(LIST OF (FN :{x :Number} -> Number)) = #([pick]))"),
        format!("{in_module}\nUSING m SCOPE (pick {{x = 1}})"),
        format!("{identity}\nUSING (n :! Ident) SCOPE (identity {{x = 1}})"),
        // A quantified function calling itself by name.
        "LET loop = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(loop {x = x}))".to_string(),
        // A `$` read of a plain `LET` is an instance site inside the code.
        member("LET q = #($pick)"),
        member("LET q = #($pick {x = 1})"),
        "LET keep :(LIST OF (FN :{x :Number} -> Number)) = [(FN FOR ALL #[Elt] :{x :Elt} -> Elt = \
         #(x))]"
            .to_string(),
        "PRINT ((FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)) {x = 1})".to_string(),
    ] {
        let printed = run(&source);
        assert!(
            !printed.starts_with("load: "),
            "`{source}` loads: {printed}"
        );
    }
}

/// A body whose value is read takes its last statement's, so one binding a quantified function by a
/// keyworded form there would hand on a value read only at a call's head; a plain `LET` there is
/// instantiated at the body's return.
#[test]
fn a_body_s_value_binds_no_keyworded_quantified_function() {
    let expression = "EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)";
    let combined = "LET id = FN EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)";
    let refusal = "this keyworded form binds a quantified function as the body's value, which is \
                   read only at the head of a call; end the body with another statement";
    for source in [
        format!("LET f = (FN :{{}} -> Number = #({expression}))"),
        format!("LET f = (FN :{{}} -> Number = #({combined}))"),
        format!("LET f = (FN :{{}} -> Number = #(\n  LET y = 1\n  {expression}\n))"),
        format!("LET f = (FN :{{}} -> Number = #(\n  LET y = 1\n  (({combined}))\n))"),
    ] {
        assert!(
            refuses(&source, refusal),
            "`{source}` refuses the body's value: {}",
            run(&source)
        );
    }
    let pick = "LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))";
    for source in [
        pick.to_string(),
        format!("LET f = (FN :{{}} -> Number = #(\n  {pick}\n  pick {{x = 1}}\n))"),
        format!("LET f = (FN :{{}} -> :(FN :{{x :Number}} -> Number) = #({pick}))"),
        format!("MODULE m = ({pick})"),
    ] {
        let printed = run(&source);
        assert!(
            !printed.starts_with("load: "),
            "`{source}` loads: {printed}"
        );
    }
}

/// A quantified function read as a value by a binding in its own cycle refuses the load, at the
/// top level, in a callable body and in a module alike; an alias in the cycle reads eagerly, and
/// refuses as the cycle it is.
#[test]
fn a_quantified_read_inside_its_own_cycle_refuses_at_load() {
    let pick = "LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(\n  LET h = holder\n  x\n))";
    let holder = "LET holder :(LIST OF (FN :{x :Number} -> Number)) = [pick]";
    for source in [
        format!("{pick}\n{holder}\nPRINT ((pick {{x = 3}}))"),
        format!(
            "EXPR #(RUN n :Number) -> Number = #(\n{}\n  {holder}\n  (pick {{x = n}})\n)\n\
             PRINT (RUN 3)",
            indented(pick)
        ),
        format!("MODULE lib = (\n{}\n  {holder}\n)\nPRINT 1", indented(pick)),
    ] {
        assert!(
            refuses(&source, &fellow("pick")),
            "`{source}` refuses the fellow read: {}",
            run(&source)
        );
    }
    let alias = "MODULE lib = (\n  LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(\n    \
                 LET h = also\n    x\n  ))\n  LET also = pick\n)\nPRINT 1";
    assert!(
        refuses(
            alias,
            "these bindings need each other's values before any of them exists: `pick` `also`"
        ),
        "{}",
        run(alias)
    );
}

/// `source` with each line indented two spaces deeper.
fn indented(source: &str) -> String {
    let lines: Vec<String> = source.lines().map(|line| format!("  {line}")).collect();
    lines.join("\n")
}

/// A module member is read as an instance by a member written before it.
#[test]
fn a_module_member_is_instantiated_by_an_earlier_member() {
    assert_eq!(
        run("MODULE lib = (\n  \
             LET holder :(LIST OF (FN :{x :Number} -> Number)) = [pick]\n  \
             LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))\n\
             )\nPRINT 1"),
        "1"
    );
}

/// A `$` read of a call-only name refuses the load as the program's error; one of a plain `LET`
/// is an instance site inside the code.
#[test]
fn a_dollar_read_of_a_call_only_name_refuses_the_load() {
    let source = "LET pick = FN EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Elt = #(x)\n\
                  LET q = #([$pick])\nPRINT 1";
    assert!(refuses(source, &call_only("pick")), "{}", run(source));
    assert_eq!(
        run("LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))\n\
             LET q = #(\n  LET keep :(LIST OF (FN :{x :Number} -> Number)) = [$pick]\n  keep\n)\n\
             PRINT (EVAL q -> :(LIST OF (FN :{x :Number} -> Number)))"),
        "[:(FN :{x :Number} -> Number)]"
    );
}

/// A splice passes its operand's value, where no instance is wanted: a quantified function there
/// refuses the load, whatever binds it.
#[test]
fn a_splice_of_a_generic_function_refuses_the_load() {
    for pick in [
        "LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))",
        "LET pick = FN EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Elt = #(x)",
    ] {
        let source = format!("{pick}\nLET q = #($..pick)\nPRINT 1");
        assert!(refuses(&source, &passed("pick")), "{}", run(&source));
    }
}

/// An `EVAL`'s offer passes the name's value into the code: a quantified function's refuses the
/// load.
#[test]
fn an_offered_generic_function_refuses_the_load() {
    let source = "LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))\n\
                  EXPR #(RUN body :(Expression NEEDING #[pick])) -> Number = \
                  #(EVAL body -> Number)\n\
                  PRINT (RUN #(\\pick {x = 1}))";
    assert!(refuses(source, &passed("pick")), "{}", run(source));
}

/// A body's last statement written in parentheses is typed as the statement inside them.
#[test]
fn a_parenthesised_tail_is_typed_as_its_statement() {
    let refusal = ":(FN FOR ALL #[Elt] :{x :Elt} -> Elt) has no instance under \
                   :(FN :{x :Number} -> Str)";
    for tail in [
        "LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))",
        "((LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))))",
    ] {
        let source = format!(
            "LET f = (FN :{{}} -> :(FN :{{x :Number}} -> Str) = #(\n  LET y = 1\n  {tail}\n))\n\
             LET g = (f {{}})\nPRINT (g {{x = 3}})"
        );
        assert!(refuses(&source, refusal), "{}", run(&source));
    }
}

/// A module's alias of a generic function is typed at the function's scheme: a member read of it
/// is an instance site, and a surfaced read of it is call-only.
#[test]
fn a_module_alias_of_a_generic_function_keeps_its_scheme() {
    let m = "MODULE m = (\n  LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))\n  \
             LET also = pick\n)";
    assert_eq!(
        run(&format!(
            "{m}\nLET keep :(LIST OF (FN :{{x :Number}} -> Number)) = [m.also]\nPRINT keep"
        )),
        "[:(FN :{x :Number} -> Number)]"
    );
    let surfaced = format!("{m}\nUSING m SCOPE (\n  LET keep = [also]\n  PRINT 1\n)");
    assert!(refuses(&surfaced, &call_only("also")), "{}", run(&surfaced));
}
