//! `MATCH`: what the load types each arm's `it` and the `MATCH` itself as, which arms it keeps and
//! selects, what it refuses, and what a run selects and yields.

use crate::scope::Arms;
use crate::type_lattice::{Interval, KType, Verdict};

use super::run;
use super::statics::{body, ends, interval, loaded, top};

const MAYBE: &str = "UNION Maybe = #{Some: Number, None: Null}";

/// The static type of the binder `name` in the body of the top-level `FN` binder `f` of `source`,
/// rendered as its two ends.
fn in_f(source: &str, name: &str) -> String {
    loaded(source, |program| {
        let typed = interval(program, body(program, program.shape(), "f"), name);
        ends(program, typed)
    })
}

/// The load's record of the arms of the `MATCH` bound to the top-level `name`.
fn arms_of(source: &str, name: &str, check: impl FnOnce(Arms<'_>)) {
    loaded(source, |program| {
        let shape = program.shape();
        let slot = super::statics::slot(program, shape, name);
        let Some(crate::parse::ExpressionPart::Expression(node)) = shape.rhs(slot) else {
            panic!("`{name}` is bound to a node");
        };
        let scratch = crate::memory::Bump::new();
        let arms = (program.facts())
            .arms(&scratch, shape, shape.site_of_node(node))
            .expect("the load recorded the arms");
        check(arms);
    });
}

/// An arm passing a module its `it` holds to a call reads the tree of its `MATCH`'s scrutinee,
/// whether or not a group holds the `MATCH` alone.
#[test]
fn an_arm_of_a_grouped_match_passes_the_module_its_it_holds() {
    for group in ["MATCH", "(MATCH", "((MATCH"] {
        let closes = ")".repeat(group.matches('(').count());
        let printed = run(&format!(
            "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
             MODULE ints = (LET zero = 0)\n\
             EXPR #(SHOW m :Counter) -> Str = #(PRINT m.zero)\n\
             LET g = (FN :{{m :Counter}} -> Str = #(\n  \
             {group} m WITH #{{:Counter: (SHOW it), _: \"none\"}}{closes}))\n\
             (g {{m = ints}})"
        ));
        assert_eq!(printed, "0", "{group}");
    }
}

#[test]
fn an_arms_it_is_retyped_to_its_guard() {
    // A field typed by a union is no name a binding closes: the arms' union is the load's alone.
    let f = |scrutinee: &str, guards: &str| {
        format!(
            "LET f = (FN :{{b :{{x :{scrutinee}}}}} -> Number = #((LET m = (MATCH b.x WITH #{{{guards}}})) (1)))"
        )
    };
    assert_eq!(
        in_f(&f("(Number | Str)", "Number: (it), _: (null)"), "m"),
        "[Never, :(Null | Number)]"
    );
    assert_eq!(
        in_f(
            &f(
                "(Number | :(LIST OF Any))",
                ":(LIST OF Any): (it), _: (null)"
            ),
            "m"
        ),
        "[Never, :((LIST OF Any) | Null)]",
        "a list guard retypes `it` exactly"
    );
    assert_eq!(
        in_f(&f("(Number | Str)", "\"a\": (it), _: (null)"), "m"),
        "[Never, :(Null | Str)]"
    );
    assert_eq!(top("LET m = (MATCH 1 WITH #{_: (it)})", "m"), "Number");
    assert_eq!(
        top(
            &format!(
                "{MAYBE}\nLET m = (MATCH (Maybe.Some 1) UNDER Maybe WITH #{{Some: (it), None: (0)}})"
            ),
            "m"
        ),
        "Number",
        "a label's `it` is its variant's payload"
    );
    assert_eq!(
        top(
            &format!(
                "{MAYBE}\nLET m = (MATCH (Maybe.None null) UNDER Maybe WITH #{{Some: (1), _: (it)}})"
            ),
            "m"
        ),
        "Null",
        "`_` binds the payload of a variant no label names"
    );
}

#[test]
fn a_match_spans_the_arms_the_load_keeps() {
    let f = "LET f = (FN :{x :(Number | Str)} -> Number = #((LET m = (MATCH x WITH \
             #{Number: (it), Str: (it), Bool: (it)})) (1)))";
    assert_eq!(
        in_f(f, "m"),
        "[Never, :(Number | Str)]",
        "a `Bool` arm never runs"
    );
    assert_eq!(
        top("LET m = (MATCH 1 WITH #{Number: (\"n\"), Any: (1)})", "m"),
        "Str",
        "the arm the load selects is the `MATCH`'s type"
    );
    let same = "LET f = (FN :{x :(Number | Str)} -> Number = #((LET m = (MATCH x WITH \
                #{Number: (1), Str: (2)})) (m)))";
    assert_eq!(
        in_f(same, "m"),
        "Number",
        "exact where every kept arm is exact at one type"
    );
}

#[test]
fn the_load_keeps_the_arms_a_run_may_take() {
    arms_of(
        "LET x = [1]\nLET m = (MATCH (x 0) WITH #{Number: (1), Str: (2), Any: (3)})",
        "m",
        |arms| {
            let kept: Vec<_> = arms
                .kept
                .iter()
                .map(|(at, verdict)| (at.index(), *verdict))
                .collect();
            assert_eq!(
                kept,
                [(2, Verdict::Always)],
                "only `Any` admits a read's `Result`"
            );
            assert_eq!(arms.chosen.map(|chosen| chosen.index()), Some(2));
        },
    );
    arms_of(
        "LET r = ({v = 1} :! :{v :(Number | Str)})\nLET m = (MATCH r.v WITH #{Number: (1), 0: (2), Any: (3)})",
        "m",
        |arms| {
            let kept: Vec<_> = arms
                .kept
                .iter()
                .map(|(at, verdict)| (at.index(), *verdict))
                .collect();
            assert_eq!(
                kept,
                [
                    (0, Verdict::Maybe),
                    (1, Verdict::Maybe),
                    (2, Verdict::Always)
                ]
            );
            assert_eq!(arms.chosen, None);
        },
    );
}

#[test]
fn a_match_no_arm_of_which_can_run_is_refused() {
    assert_eq!(
        run("MATCH 1 WITH #{Str: (1), Bool: (2)}"),
        "load: <test>:1:1: no arm of `MATCH` admits Number"
    );
    assert_eq!(
        run("MATCH 1 WITH #{:(Number | Str): (1), :(Number | Bool): (2)}"),
        "load: <test>:1:1: ambiguous `MATCH`: 2 arms admit Number and none ranks first"
    );
}

#[test]
fn a_match_under_a_union_is_checked_against_it_where_the_load_closes_it() {
    assert_eq!(
        run(&format!(
            "{MAYBE}\nMATCH (Maybe.Some 1) UNDER Maybe WITH #{{Some: (1), Bogus: (2), None: (3)}}"
        )),
        "load: <test>:2:28: Bogus names no variant of :(None | Some)"
    );
    assert_eq!(
        run(&format!(
            "{MAYBE}\nMATCH (Maybe.Some 1) UNDER Maybe WITH #{{Some: (1)}}"
        )),
        "load: <test>:2:1: this `MATCH … UNDER :(None | Some)` has no arm for None; add a `_` arm \
         to default it"
    );
    assert_eq!(
        run("NEWTYPE Meters = Number\nMATCH (Meters 1) UNDER Meters WITH #{_: (1)}"),
        "load: <test>:2:24: `MATCH … UNDER` takes a union, and Meters is not one; a lone variant is not its \
         union"
    );
    assert_eq!(
        run("MATCH 1 UNDER Number WITH #{_: (1)}"),
        "load: <test>:1:15: `MATCH … UNDER` takes a union, and Number is not one",
        "a structural type is no variant"
    );
    loaded(
        &format!("{MAYBE}\nMATCH (Maybe.None null) UNDER Maybe WITH #{{Some: (1), _: (\"d\")}}"),
        |_| (),
    );
}

#[test]
fn a_match_whose_scrutinee_never_arrives_is_never() {
    let f = "LET f = (FN :{x :Never} -> Number = #((LET m = (MATCH x WITH #{Str: (1)})) (m)))";
    loaded(f, |program| {
        let typed = interval(program, body(program, program.shape(), "f"), "m");
        assert_eq!(typed, Interval::point(KType::NEVER.into()));
    });
}

#[test]
fn a_match_runs_the_most_specific_admitting_arm() {
    let arms = "#{Any: (\"any\"), Number: (\"number\"), :(Number | Str): (\"either\"), _: (\"d\")}";
    assert_eq!(run(&format!("PRINT (MATCH 1 WITH {arms})")), "number");
    assert_eq!(run(&format!("PRINT (MATCH \"s\" WITH {arms})")), "either");
    assert_eq!(
        run(&format!("PRINT (MATCH true WITH {arms})")),
        "any",
        "`_` loses to `Any`"
    );
    assert_eq!(
        run("PRINT (MATCH true WITH #{Number: (1), _: (\"d\")})"),
        "d"
    );
    let f = |arms: &str| {
        format!(
            "LET f = (FN FOR ALL #{{Elt: Number}} :{{x :Elt}} -> Str = #(MATCH x WITH {arms}))\nPRINT (f {{x = 0}})\nPRINT (f {{x = 5}})"
        )
    };
    assert_eq!(
        run(&f("#{0: (\"zero\"), Number: (\"other\")}")),
        "zero\nother"
    );
    assert_eq!(
        run(
            "LET f = (FN FOR ALL #{Elt: Bool} :{x :Elt} -> Str = #(MATCH x WITH #{true: (\"yes\"), false: (\"no\")}))\n\
             PRINT (f {x = true})\nPRINT (f {x = false})"
        ),
        "yes\nno"
    );
    assert_eq!(
        run(
            "NEWTYPE Meters = Number\nPRINT (MATCH (Meters 1) WITH #{1: (\"one\"), _: (\"tagged\")})"
        ),
        "tagged",
        "a tagged value equals no scalar literal"
    );
}

#[test]
fn a_match_with_an_uncovered_member_is_refused_and_tied_arms_fault() {
    // The refusal names the member no arm admits.
    assert_eq!(
        run(
            "LET f = (FN :{b :{x :(Number | Str)}} -> Number = #(MATCH b.x WITH #{Str: (1)}))\nPRINT (f {b = {x = 1}})"
        ),
        "load: <test>:1:52: no arm of `MATCH` admits Number"
    );
    assert_eq!(
        run(
            "LET f = (FN :{b :{x :(Number | Str)}} -> Number = #(MATCH b.x WITH #{:(Number | Str): (1), :(Number | Bool): (2)}))\n\
             PRINT (f {b = {x = 1}})"
        ),
        "error: ambiguous `MATCH`: 2 arms admit Number and none ranks first\n  in :(FN :{b :{x :(Number | Str)}} -> Number) (f {b = {x = 1}}) at <test>:2:7"
    );
    // A parameter typed at a `FOR ALL` name may carry anything its bound allows, whatever the call.
    assert_eq!(
        run(
            "LET f = (FN FOR ALL #[Elt] :{x :Elt} -> Number = #(MATCH x WITH #{Str: (1)}))\nPRINT (f {x = 1})"
        ),
        "load: <test>:1:51: no arm of `MATCH` admits Elt"
    );
    // Its union clause is named as the program wrote it.
    assert_eq!(
        run("EXPR FOR ALL #[Elt] #(KIND y :Elt) -> Str = #(\n  \
             UNION Tree = #{Leaf: Elt, Pair: Null}\n  \
             MATCH y UNDER Tree WITH #{Leaf: \"l\", Pair: \"p\"}\n)"),
        "load: <test>:3:3: no arm of `MATCH … UNDER Tree` admits Elt"
    );
}

#[test]
fn an_arms_it_dispatches_at_its_guard() {
    assert_eq!(
        run(
            "EXPR #(KIND xs :(LIST OF Number)) -> Str = #(\"numbers\")\n\
             EXPR #(KIND xs :(LIST OF Any)) -> Str = #(\"anything\")\n\
             PRINT (MATCH [1] WITH #{:(LIST OF Any): (KIND it)})"
        ),
        "anything"
    );
}

#[test]
fn a_match_under_a_union_unwraps_the_variant() {
    let option = "UNION (Elem -> Option) = #{Some: Elem, None: Null}";
    assert_eq!(
        run(&format!(
            "{option}\nPRINT (MATCH (Option.Some 1) UNDER Option WITH #{{Some: (it), None: (0)}})"
        )),
        "1"
    );
    assert_eq!(
        run(&format!(
            "{option}\nLET f = (FN :{{x :(Number -> Option)}} -> Number = #(MATCH x UNDER (Number -> Option) WITH #{{Some: (it), None: (0)}}))\n\
             PRINT (f {{x = (Option.Some 2)}})\nPRINT (f {{x = (Option.None null)}})"
        )),
        "2\n0"
    );
}

#[test]
fn a_rigid_guard_ranks_at_run() {
    let f = "EXPR FOR ALL #[Elt Other] #(WHICH x :Other y :Elt) -> Str = #(MATCH x WITH #{Elt: (\"elt\"), Number: (\"number\"), _: (\"other\")})";
    assert_eq!(run(&format!("{f}\nPRINT (WHICH 1 \"s\")")), "number");
    assert_eq!(run(&format!("{f}\nPRINT (WHICH \"t\" \"s\")")), "elt");
    let repeated = run(&format!("{f}\nPRINT (WHICH 1 2)"));
    assert!(
        repeated.contains("`Number` guards two arms"),
        "a binding that makes two guards one is refused where it is walked: {repeated}"
    );
}

#[test]
fn an_arm_the_scrutinee_s_lower_end_lies_outside_is_dropped() {
    assert_eq!(
        top(
            &format!(
                "{MAYBE}\nLET m = (MATCH (Maybe.Some 1) UNDER Maybe WITH #{{Some: (it), None: (\"none\")}})"
            ),
            "m"
        ),
        "Number"
    );
}

#[test]
fn a_binding_types_a_match_over_a_for_all_name_exactly() {
    // Two overloads of `KIND` tie at `Number`, which only the call at `Elt := Number`, typing the
    // `MATCH` exactly `Number`, can tell.
    let f = "EXPR #(KIND x :(Number | Bool)) -> Str = #(\"bool\")\n\
             EXPR #(KIND x :(Number | Null)) -> Str = #(\"null\")\n\
             EXPR FOR ALL #[Elt] #(KIND x :Elt) -> Str = #(\"any\")\n\
             EXPR FOR ALL #[Elt] #(ONLY x :Elt) -> Str = #(KIND (MATCH x WITH #{Elt: (it)}))";
    assert_eq!(run(&format!("{f}\nPRINT (ONLY \"s\")")), "any");
    assert_eq!(
        run(&format!("{f}\nPRINT (ONLY 1)")),
        "load: <test>:4:46: ambiguous call of `KIND _`: 2 overloads admit (Number) and none ranks \
         first\n  in (ONLY 1) at <test>:5:7"
    );
}

/// Past the 64 arms which-arms-run holds, a `MATCH` is refused at load, over a scrutinee a
/// binding decides and over a closed one.
#[test]
fn a_match_of_more_arms_than_a_table_holds_is_refused() {
    let values: Vec<String> = (0..70).map(|at| format!("{at}: (\"v{at}\")")).collect();
    let pick = format!(
        "EXPR FOR ALL #[Elt] #(PICKS x :Elt) -> Str = \
         #(MATCH x WITH #{{{}, Number: (\"number\")}})\n",
        values.join(", ")
    );
    assert_eq!(
        run(&format!("{pick}PRINT (PICKS 69)")),
        "load: <test>:1:47: this `MATCH` has 71 arms, but a `MATCH` has at most 64, so which arms \
         run can be stored"
    );
    let guards: Vec<String> = (0..70).map(|at| format!("{at}: (\"v{at}\")")).collect();
    let closed = format!("PRINT (MATCH 1 WITH #{{{}}})", guards.join(", "));
    assert!(
        run(&closed).contains("this `MATCH` has 70 arms, but a `MATCH` has at most 64"),
        "refused at load: {}",
        run(&closed)
    );
}

const OPTION: &str = "UNION (Elem -> Option) = #{Some: Elem, None: Null}";

#[test]
fn a_bare_family_clause_reads_an_arm_off_an_exact_scrutinee() {
    let program = "\
LET o = (Option.Some 2)
PRINT (MATCH o UNDER Option WITH #{
  Some: (it + 1)
  None: (0)
})";
    assert_eq!(run(&format!("{OPTION}\n{program}")), "3");
}

#[test]
fn a_bare_family_clause_reads_an_arm_under_for_all_names() {
    let program = "\
EXPR FOR ALL #[Okay, Bad] #(UNWRAP r :(Result {Ok = Okay, Error = Bad}) OR d :Okay) -> Okay = #(
  MATCH r UNDER Result WITH #{
    Ok: (it)
    Error: (d)
  })
PRINT (UNWRAP ([1, 2] 0) OR 9)
PRINT (UNWRAP ([1, 2] 5) OR 9)";
    assert_eq!(run(program), "1\n9");
}

#[test]
fn a_bare_family_clause_reads_a_reads_result() {
    let program = "\
LET xs = [1, 2]
PRINT (MATCH (xs 0) UNDER Result WITH #{
  Ok: (it + 1)
  Error: (0)
})
PRINT (MATCH (xs 5) UNDER Result WITH #{
  Ok: (it + 1)
  Error: (0)
})";
    assert_eq!(run(program), "2\n0");
}

#[test]
fn a_bare_family_clause_reads_an_exact_records_payload() {
    let program = "\
LET o = (Option.Some {a = 1, b = \"x\"})
PRINT (MATCH o UNDER Option WITH #{
  Some: (it.b)
  None: (\"none\")
})";
    assert_eq!(run(&format!("{OPTION}\n{program}")), "x");
}

#[test]
fn a_bare_family_clause_over_an_erased_payload_refuses_a_read_of_it() {
    let bump = |arm: &str| {
        format!(
            "\
EXPR #(BUMP r :Result) -> Number = #(
  MATCH r UNDER Result WITH #{{
    Ok: ({arm})
    Error: (0)
  }})
PRINT (BUMP ([1, 2] 0))"
        )
    };
    assert_eq!(
        run(&bump("it + 1")),
        "load: <test>:3:9: no overload of `_ + _` admits these arguments:\n  \
         Any, which can never satisfy Number\n  \
         `it` at <test>:3:10 is read at a type that hides what it holds"
    );
    assert_eq!(
        run(&bump("it")),
        "load: <test>:1:37: this body returns Any, which can never satisfy its declared return \
         Number\n  ` MATCH r UNDER Result WITH #{ Ok: (it) Error: (0) }` at <test>:1:37 is read at \
         a type that hides what it holds"
    );
}

#[test]
fn an_erased_arms_it_is_held_at_the_run_as_it_carries() {
    let program = "\
EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> Elt = #(x)
EXPR #(SHOWN r :Result) -> Str = #(
  MATCH r UNDER Result WITH #{
    Ok: (PRINT (KEEP it))
    Error: (\"none\")
  })
PRINT (SHOWN ([1, 2] 0))
PRINT (SHOWN ([(Result.Ok 3)] 0))";
    assert_eq!(
        run(program),
        "1\n1\n:(Ok {Error = Never, Ok = Number})(3)\n:(Ok {Error = Never, Ok = Number})(3)"
    );
}

#[test]
fn a_bare_family_clause_over_an_unknown_scrutinee_is_refused() {
    let nested = |some: &str, none: &str| {
        format!(
            "\
{OPTION}
LET o = (Option.Some (Option.Some 2))
PRINT (MATCH o UNDER Option WITH #{{
  None: (0)
  _: (MATCH it UNDER Option WITH #{{
    Some: ({some})
    None: ({none})
  }})
}})"
        )
    };
    assert_eq!(
        run(&nested("it + 1", "0")),
        "load: <test>:6:11: no overload of `_ + _` admits these arguments:\n  \
         Any, which can never satisfy Number\n  \
         `it` at <test>:6:12 is read at a type that hides what it holds"
    );
    assert_eq!(
        run(&nested("\"some\"", "\"none\"")),
        "load: <test>:5:6: no arm of `MATCH … UNDER Option` admits Any"
    );
}

#[test]
fn an_applied_clause_reads_an_arm_at_the_applications_payload() {
    let program = "\
LET o = (Option.Some 2)
PRINT (MATCH o UNDER (Option {Elem = Number}) WITH #{
  Some: (it + 1)
  None: (0)
})";
    assert_eq!(run(&format!("{OPTION}\n{program}")), "3");
}
