//! Ascription: `:!` over a value, a declared parameter as one, and a call in tail position retyped
//! at each frame's contract — what each retypes a value to, what the run checks, and what the load
//! types, settles and refuses; and what the load types exactly because of the retype: an exact
//! argument a slot does not admit, a call at its callee's return, a nominal type.

use crate::parse::ExpressionPart;
use crate::program::Program;
use crate::scope::BodyShape;
use crate::type_lattice::display_name;

use super::run;
use super::statics::{body, interval, let_narrowing, loaded, module_body, slot};
use crate::memory::Bump;
use crate::values::tests::reading;

/// Both ends of the static type of the binder `name` in `shape`, rendered.
pub(super) fn ends(program: &Program<'_>, shape: &BodyShape<'_>, name: &str) -> (String, String) {
    let typed = interval(program, shape, name);
    let render = |handle| {
        display_name(
            handle,
            &reading(program.tiers(), &Bump::new()),
            program.symbols(),
        )
        .to_string()
    };
    (render(typed.lower), render(typed.upper))
}

/// Whether the load settled the ascription `LET name = <ascription>` in `shape`.
fn settled(program: &Program<'_>, shape: &BodyShape<'_>, name: &str) -> bool {
    let Some(ExpressionPart::Expression(node)) = shape.rhs(slot(program, shape, name)) else {
        panic!("`{name}` is bound to a node");
    };
    program.facts().settled(shape, shape.site_of_node(node))
}

/// The `WHICH` overloads each test dispatches the retyped value through.
pub(super) const WHICH: &str = "EXPR #(WHICH x :(LIST OF Number)) -> Str = #(\"numbers\")\n\
                     EXPR #(WHICH x :(LIST OF (Number | Str))) -> Str = #(\"number or str\")\n\
                     EXPR #(WHICH x :(LIST OF Any)) -> Str = #(\"any\")\n";

/// The aliases the item's criteria ascribe to.
const ALIASES: &str = "LET Loose = :((LIST OF Any) | Null)\n\
                       LET Wide = :((LIST OF (Number | Str | Bool)) | (LIST OF (Number | Str | Null)))\n";

#[test]
fn an_ascription_retypes_its_value() {
    // A `MATCH` guard reads the type the value carries, which a union type leaves at a member.
    let which = |ascribed: &str| {
        format!(
            "PRINT (MATCH ([1] :! {ascribed}) WITH #{{\n  \
             :(LIST OF Number): \"numbers\",\n  \
             :(LIST OF (Number | Str)): \"number or str\",\n  \
             :(LIST OF Any): \"any\",\n  \
             _: \"other\"\n\
             }})\n"
        )
    };
    let source = format!(
        "{ALIASES}{}{}{}{}",
        which("Loose"),
        which("Wide"),
        which("(LIST OF Any)"),
        which(":(LIST OF Any)")
    );
    assert_eq!(run(&source), "any\nnumber or str\nany\nany");
    // `Any` itself retypes to an opaque value, which no overload's slot admits.
    assert_eq!(
        run(
            "EXPR #(WHICH x :(LIST OF Number)) -> Str = #(\"numbers\")\nPRINT (WHICH ([1] :! Any))"
        ),
        "load: <test>:2:7: no overload of `WHICH _` admits this argument:\n  \
         Any, which can never satisfy :(LIST OF Number)\n  \
         `[1] :! Any` at <test>:2:14 is read at a type that hides what it holds"
    );
}

#[test]
fn an_ascription_a_value_may_miss_refuses_the_load() {
    assert_eq!(
        run(
            "LET r = ({v = [1, \"a\"]} :! :{v :((LIST OF (Number | Str)) | Null)})\n\
             PRINT (r.v :! (LIST OF Number))\nPRINT \"after\""
        ),
        "load: <test>:2:7: this value is :((LIST OF :(Number | Str)) | Null), which may not \
         satisfy its ascription :(LIST OF Number)"
    );
}

#[test]
fn a_tagged_value_takes_the_application_it_lies_under() {
    let kind = |ascribed: &str| {
        format!(
            "PRINT (MATCH (b :! {ascribed}) WITH #{{\n  \
             :(Boxed {{Type = :(Number | Str)}}): \"number or str\",\n  \
             :Boxed: \"boxed\"\n\
             }})\n"
        )
    };
    let source = format!(
        "NEWTYPE (Type -> Boxed)\nLET b = (Boxed 7)\n{}{}",
        kind("((Boxed {Type = Bool}) | (Boxed {Type = :(Number | Str)}))"),
        kind("Boxed")
    );
    assert_eq!(run(&source), "number or str\nboxed");
}

/// A module ascribed a type that is no signature is held to it as any value is; `:|` takes only a
/// signature, refused at load where the type is closed.
#[test]
fn a_module_ascribed_no_signature_is_held_to_it_as_a_value() {
    assert_eq!(
        run("MODULE m = (LET x = 1)\nLET n = (m :! Any)\nPRINT n.x"),
        "1"
    );
    assert_eq!(
        run("MODULE m = (LET x = 1)\nPRINT (m :| Any)"),
        "load: <test>:2:7: Any is no signature"
    );
    // A type the load reads only under a binding refuses the load where a call fixes it, naming
    // the call.
    let refused = run("MODULE m = (LET x = 1)\n\
                       EXPR FOR ALL #[Elt] #(VIEW x :Elt) -> Elt = #(m :| Elt)\n\
                       PRINT (VIEW 1)");
    assert!(
        refused.starts_with("load: <test>:2:46: ")
            && refused.ends_with(" is no signature\n  in (VIEW 1) at <test>:3:7"),
        "{refused}"
    );
}

#[test]
fn a_declared_parameter_is_an_ascription() {
    let source = format!(
        "{WHICH}\
         LET show = FN EXPR #(SHOW x :(LIST OF Any)) -> Str = #(WHICH x)\n\
         PRINT (SHOW [1])\n\
         PRINT (show {{x = [1]}})"
    );
    assert_eq!(run(&source), "any\nany");
    // `Elt` solves to `Str`, so `d` is retyped to `MAP Str -> Any`.
    let source = "EXPR #(KEYS d :(MAP Str -> Number)) -> Str = #(\"numbers\")\n\
                  EXPR #(KEYS d :(MAP Str -> Any)) -> Str = #(\"declared\")\n\
                  LET pick = FN EXPR FOR ALL #{Elt: Str} #(PICK d :(MAP Elt -> Any) AT key :Elt) -> Str = \
                  #(KEYS d)\n\
                  PRINT (PICK {\"k\": 1} AT \"k\")\n\
                  PRINT (pick {d = {\"k\": 1}, key = \"k\"})";
    assert_eq!(
        run(source),
        "declared\ndeclared",
        "the call's solution is substituted"
    );
    // By name, `Elt` solves to the larger of `LIST OF Number` and `LIST OF (Number | Str)`.
    let source = format!(
        "{WHICH}\
         LET join = FN EXPR FOR ALL #{{Elt: :(LIST OF Any)}} #(JOIN x :Elt TO y :Elt) -> Str = \
         #(WHICH x)\n\
         PRINT (join {{x = [1], y = [1, \"a\"]}})"
    );
    assert_eq!(run(&source), "number or str");
}

#[test]
fn a_cyclic_value_is_retyped_as_a_plain_one() {
    let source = format!(
        "{WHICH}\
         EXPR #(WHICH x :(LIST OF :(FN :{{}} -> Any))) -> Str = #(\"own\")\n\
         EXPR #(SHOW x :(LIST OF Any)) -> Str = #(WHICH x)\n\
         LET xs = [f]\n\
         LET f = (FN :{{}} -> :(LIST OF :(FN :{{}} -> Any)) = #(xs))\n\
         PRINT (WHICH xs)\n\
         PRINT (SHOW xs)\n\
         PRINT (WHICH (xs :! (LIST OF Any)))\n\
         PRINT xs\n\
         PRINT (xs :! (LIST OF Any))"
    );
    assert_eq!(
        run(&source),
        "own\nany\nany\n[:(FN :{} -> :(LIST OF :(FN :{} -> Any)))]\n[:(FN :{} -> :(LIST OF :(FN :{} -> Any)))]"
    );
}

#[test]
fn a_call_in_tail_position_is_retyped_to_its_callees_return_then_its_frames() {
    let source = format!(
        "{WHICH}\
         LET inner = FN EXPR #(INNER) -> :(LIST OF Number) = #([1])\n\
         EXPR #(OUTER) -> :(LIST OF Any) = #(INNER)\n\
         EXPR #(BY_NAME) -> :(LIST OF Any) = #(inner {{}})\n\
         PRINT (WHICH (OUTER))\n\
         PRINT (WHICH (INNER))\n\
         PRINT (WHICH (BY_NAME))"
    );
    assert_eq!(run(&source), "any\nnumbers\nany");
    assert_eq!(
        run(
            "EXPR #(INNER) -> Number = #(EVAL (#(x) USING {x = \"a\"}) -> Number)\n\
             EXPR #(OUTER) -> Number = #(INNER)\n\
             PRINT (OUTER)"
        ),
        "error: `EVAL`'s code returned Str, which does not satisfy Number\n  in `EVAL` (EVAL (#(x) USING {x = \"a\"}) -> Number) at <test>:1:28\n  in :(FN :{} -> Number) (INNER) at <test>:2:28\n  in :(FN :{} -> Number) (OUTER) at <test>:3:7",
        "a miss names the innermost callee"
    );
}

/// A quantified callee called through a wider type holds its value to its own return at the
/// solution, then to the wider type's: a closure that satisfied both before the first retype still
/// satisfies the second after it, whether the callee returns it or its own closure over `Elt`, and
/// whether a frame asks for it in tail position or not.
#[test]
fn a_quantified_callee_called_through_a_wider_type_returns_what_that_type_shows() {
    for closure in ["FN :{v :Elt} -> Null", "FN :{v :(Number | Str)} -> Null"] {
        let source = format!(
            "LET make = (FN FOR ALL #{{Elt: :(Number | Str)}} :{{x :Elt}} -> :(FN :{{v :Elt}} -> Null) = #(\n  \
             {closure} = #(null)\n\
             ))\n\
             LET shown = (make :! :(FN :{{x :(Number | Str)}} -> :(FN :{{v :(Number | Str)}} -> Null)))\n\
             LET outer = (FN :{{n :Number}} -> :(FN :{{v :(Number | Str)}} -> Null) = #(shown {{x = n}}))\n\
             PRINT ((shown {{x = 1}}) {{v = \"s\"}})\n\
             PRINT ((outer {{n = 1}}) {{v = \"s\"}})"
        );
        assert_eq!(run(&source), "null\nnull", "{closure}");
    }
}

#[test]
fn eval_holds_its_value_to_its_declared_return() {
    assert_eq!(
        run(&format!(
            "{WHICH}PRINT (WHICH (EVAL #([1]) -> :(LIST OF (Number | Str))))"
        )),
        "number or str",
        "the value is retyped to the declared return"
    );
    assert_eq!(
        run("PRINT (EVAL (#(x) USING {x = \"a\"}) -> Number)"),
        "error: `EVAL`'s code returned Str, which does not satisfy Number\n  in `EVAL` (EVAL (#(x) USING {x = \"a\"}) -> Number) at <test>:1:7"
    );
    assert_eq!(
        run(&format!(
            "{WHICH}EXPR #(INNER) -> :(LIST OF Number) = #([1])\n\
             PRINT (WHICH (EVAL #($(INNER)) -> :(LIST OF (Number | Str))))"
        )),
        "number or str",
        "a tail out of the code hands the `EVAL`'s contract on"
    );
    assert_eq!(
        run(
            "EXPR #(RUN b :{c :(Code | Number)}) -> Number = #(EVAL b.c -> Number)\nPRINT \"loaded\"\nRUN {c = 1}"
        ),
        "load: <test>:1:50: this value is :(Code | Number), which may not be code for `EVAL` to run"
    );
    let run_at = "EXPR FOR ALL #[Elt] #(RUN c :Code AT x :Elt) -> Elt = #(EVAL c -> Elt)\n";
    assert_eq!(run(&format!("{run_at}PRINT (RUN #(1) AT 2)")), "1");
    assert_eq!(
        run(&format!("{run_at}PRINT (RUN #(\"a\") AT 2)")),
        "error: <test>:2:13: this `EVAL`'s code returns Str, which can never satisfy its declared \
         return Number\n  in `EVAL` (EVAL c -> Elt) at <test>:1:56\n  in :(FN FOR ALL #[Elt] :{c :Code x :Elt} -> Elt) (RUN #(\"a\") AT 2) at \
         <test>:2:7",
        "the declared return is read under the call's solution"
    );
}

#[test]
fn an_ascription_has_its_type_at_load() {
    let source = format!(
        "{ALIASES}\
         LET exact = ([1] :! (LIST OF Any))\n\
         LET loose = ([1] :! Loose)\n\
         LET any = (1 :! Any)"
    );
    loaded(&source, |program| {
        let top = program.shape();
        let point = ":(LIST OF Any)".to_string();
        assert_eq!(ends(program, top, "exact"), (point.clone(), point));
        assert_eq!(
            ends(program, top, "loose"),
            ("Never".to_string(), ":((LIST OF Any) | Null)".to_string())
        );
        assert_eq!(
            ends(program, top, "any"),
            ("Any".to_string(), "Any".to_string()),
            "`Any` is erasing, so the ascription is exact at it"
        );
    });
}

#[test]
fn an_ascription_the_load_can_decide_is_settled() {
    let source = format!(
        "{ALIASES}\
         LET decided = ([1] :! Loose)\n\
         LET cast = FN EXPR #(CAST y :Number TO Ty :Type) -> Number = #(\n  \
         LET checked = (y :! Ty)\n  \
         y\n\
         )"
    );
    loaded(&source, |program| {
        let top = program.shape();
        assert!(settled(program, top, "decided"));
        assert!(
            !settled(program, body(program, top, "cast"), "checked"),
            "a call names the type `y` is held to"
        );
    });
}

#[test]
fn an_ascription_that_can_never_hold_refuses_the_load() {
    assert_eq!(
        run("PRINT (\"s\" :! Number)"),
        "load: <test>:1:7: this value is Str, which can never satisfy its ascription Number"
    );
    // Load only: `STOP` recurses forever.
    loaded(
        "EXPR #(STOP) -> Never = #(STOP)\nLET z = ((STOP) :! Number)",
        |program| {
            let never = "Never".to_string();
            assert_eq!(
                ends(program, program.shape(), "z"),
                (never.clone(), never),
                "an operand that never arrives is no refusal"
            );
        },
    );
}

#[test]
fn an_exact_argument_a_slot_does_not_admit_drops_its_candidate() {
    let source = format!(
        "{WHICH}LET show = FN EXPR #(SHOW x :(LIST OF Any)) -> Str = #(\n  \
         LET which = (WHICH x)\n  \
         which\n\
         )\n"
    );
    loaded(&source, |program| {
        let shown = body(program, program.shape(), "show");
        assert_eq!(let_narrowing(program, shown, "which"), "selected");
    });
    assert_eq!(run(&format!("{source}PRINT (SHOW [1])")), "any");
}

#[test]
fn a_slot_above_no_type_an_argument_can_carry_refuses_the_load() {
    assert_eq!(
        run("LET r = ({v = 1} :! :{v :(Number | Str)})\n\
             LET rec = {a = r.v}\n\
             EXPR #(GET x :{b :Number}) -> :{b :Number} = #(x)\n\
             PRINT (GET rec)"),
        "load: <test>:4:7: no overload of `GET _` admits this argument:\n  :{a :(Number | Str)}, \
         which can never satisfy :{b :Number}"
    );
}

#[test]
fn a_call_is_exact_at_its_callee_s_return() {
    let source = format!(
        "{WHICH}EXPR #(ANYS) -> :(LIST OF Any) = #([1])\n\
         LET anys = (FN :{{}} -> :(LIST OF Any) = #([1]))\n\
         EXPR FOR ALL #[Elt] #(SAME xs :(LIST OF Elt)) -> :(LIST OF Elt) = #(xs)\n\
         LET ys = ([1] :! (LIST OF (Number | Str)))\n\
         NEWTYPE (Type -> Boxed)\n\
         EXPR #(BOX) -> Boxed = #((Boxed 7))\n\
         LET keyworded = (ANYS)\n\
         LET by_name = (anys {{}})\n\
         LET solved = (SAME ys)\n\
         MODULE lib = (\
         (LET same = (FN FOR ALL #[Elt] :{{xs :(LIST OF Elt)}} -> :(LIST OF Elt) = #(xs))) \
         (LET named = (same {{xs = ys}})))\n\
         LET which = (WHICH keyworded)\n\
         LET box = (BOX)\n"
    );
    loaded(&source, |program| {
        let top = program.shape();
        let point = |rendered: &str| (rendered.to_string(), rendered.to_string());
        assert_eq!(ends(program, top, "keyworded"), point(":(LIST OF Any)"));
        assert_eq!(ends(program, top, "by_name"), point(":(LIST OF Any)"));
        let numbers_or_strs = point(":(LIST OF :(Number | Str))");
        assert_eq!(ends(program, top, "solved"), numbers_or_strs);
        assert_eq!(
            ends(program, module_body(program, "lib"), "named"),
            numbers_or_strs,
            "a call by name whose solve is points is exact"
        );
        assert_eq!(let_narrowing(program, top, "which"), "selected");
        assert_eq!(
            ends(program, top, "box"),
            point("Boxed"),
            "a call is exact at a nominal return"
        );
    });
    assert_eq!(
        run(&format!(
            "{source}PRINT (WHICH (ANYS))\n\
             PRINT (WHICH (anys {{}}))\n\
             PRINT (WHICH (SAME ys))"
        )),
        "any\nany\nnumber or str"
    );
}

#[test]
fn a_call_over_an_opaque_argument_solves_exactly_at_any() {
    let source = "EXPR FOR ALL #[Elt] #(SINGLE x :Elt) -> :(LIST OF Elt) = #([x])\n\
                  LET use = FN EXPR #(USE b :{u :Any} WITH f :(FN :{} -> :(LIST OF Any))) \
                  -> :(LIST OF Any) = #(\n  \
                  LET single = (SINGLE b.u)\n  \
                  LET called = (f {})\n  \
                  single\n\
                  )\n";
    loaded(source, |program| {
        let used = body(program, program.shape(), "use");
        assert_eq!(
            ends(program, used, "single"),
            (":(LIST OF Any)".to_string(), ":(LIST OF Any)".to_string()),
            "`Elt` solves to the opaque `Any` the argument is held at, a point"
        );
        assert_eq!(let_narrowing(program, used, "single"), "selected");
        assert_eq!(
            ends(program, used, "called"),
            (":(LIST OF Any)".to_string(), ":(LIST OF Any)".to_string()),
            "a parameter's function is retyped to its declared type, return included"
        );
    });
    // Each node carries `LIST OF Number`, which the run's check reads against its static type.
    assert_eq!(
        run(&format!(
            "{source}PRINT (USE {{u = 1}} WITH (FN :{{}} -> :(LIST OF Number) = #([1])))"
        )),
        "[1]"
    );
}

#[test]
fn a_call_in_tail_position_is_typed_as_any_call() {
    let source = format!(
        "{WHICH}EXPR #(INNER) -> :(LIST OF Number) = #([1])\n\
         LET outer = FN EXPR #(OUTER) -> :(LIST OF Any) = #(INNER)\n\
         LET which = (WHICH (OUTER))\n"
    );
    loaded(&source, |program| {
        let top = program.shape();
        let tail = (program.facts())
            .statement_type(&program.tiers().resting(), body(program, top, "outer"), 0)
            .expect("the load typed the tail");
        let render = |handle| {
            display_name(
                handle,
                &reading(program.tiers(), &Bump::new()),
                program.symbols(),
            )
            .to_string()
        };
        let numbers = ":(LIST OF Number)".to_string();
        assert_eq!(
            (render(tail.lower), render(tail.upper)),
            (numbers.clone(), numbers),
            "the node never finishes, so nothing contradicts its callee's return"
        );
        assert_eq!(let_narrowing(program, top, "which"), "selected");
    });
    assert_eq!(run(&format!("{source}PRINT which")), "any");
}

#[test]
fn a_container_or_nominal_parameter_is_exact() {
    loaded(
        "NEWTYPE (Type -> Boxed)\n\
         NEWTYPE Distance = Number\n\
         UNION Maybe = #{Some: Number, None: Null}\n\
         LET f = (FN :{xs :(LIST OF Any), r :{x :Number}, d :(MAP Str -> Number), \
         u :(Number | Str), b :(Boxed {Type = Number}), n :Distance, bb :Boxed, \
         s :(Maybe.Some), m :Maybe} -> :(LIST OF Any) = #(xs))",
        |program| {
            let f = body(program, program.shape(), "f");
            for (name, declared) in [
                ("xs", ":(LIST OF Any)"),
                ("r", ":{x :Number}"),
                ("d", ":(MAP Str -> Number)"),
                ("b", ":(Boxed {Type = Number})"),
                ("n", "Distance"),
                ("bb", "Boxed"),
                ("s", "Some"),
            ] {
                let declared = declared.to_string();
                assert_eq!(ends(program, f, name), (declared.clone(), declared));
            }
            // A union parameter's lower end is the name of the type its argument carries.
            assert_eq!(
                ends(program, f, "u"),
                ("(CARRIED BY u)".to_string(), ":(Number | Str)".to_string())
            );
            assert_eq!(
                ends(program, f, "m"),
                ("(CARRIED BY m)".to_string(), ":(None | Some)".to_string()),
                "a union keeps a variant's own type"
            );
        },
    );
}

/// The `KIND` overloads a nominal test dispatches a boxed value through.
const KIND: &str = "NEWTYPE (Type -> Boxed)\n\
                    UNION Maybe = #{Some: Number, None: Null}\n\
                    EXPR #(KIND x :(Boxed {Type = :(Number | Str)})) -> Str = #(\"number or str\")\n\
                    EXPR #(KIND x :Boxed) -> Str = #(\"boxed\")\n";

#[test]
fn a_nominal_ascription_is_exact() {
    let source = format!(
        "{KIND}LET boxed = ((Boxed 7) :! Boxed)\n\
         LET maybe = ((Maybe.Some 1) :! Maybe)\n\
         LET kind = (KIND boxed)"
    );
    loaded(&source, |program| {
        let top = program.shape();
        let boxed = "Boxed".to_string();
        assert_eq!(ends(program, top, "boxed"), (boxed.clone(), boxed));
        assert_eq!(
            ends(program, top, "maybe"),
            ("Never".to_string(), ":(None | Some)".to_string()),
            "a union keeps a variant's own type"
        );
        assert_eq!(
            let_narrowing(program, top, "kind"),
            "selected",
            "the application overload is never over an exact bare family"
        );
    });
}

#[test]
fn a_nominal_parameter_selects_at_load_and_a_union_keeps_its_variant() {
    let source = format!(
        "{KIND}EXPR #(PASS b :Boxed) -> Boxed = #(b)\n\
         LET show = FN EXPR #(SHOW b :Boxed) -> Str = #(\n  \
         LET kind = (KIND b)\n  \
         kind\n\
         )\n\
         EXPR #(DESCRIBE x :(Maybe.Some)) -> Str = #(\"has a value\")\n\
         EXPR #(DESCRIBE x :(Maybe.None)) -> Str = #(\"empty\")\n\
         EXPR #(TAG m :Maybe) -> Maybe = #(m)\n"
    );
    loaded(&source, |program| {
        let shown = body(program, program.shape(), "show");
        assert_eq!(let_narrowing(program, shown, "kind"), "selected");
    });
    // `PASS`'s and `TAG`'s bodies finish with their parameter, so the run's check reads an exact
    // `Boxed` and an at-most `Maybe` against what each carries.
    assert_eq!(
        run(&format!(
            "{source}PRINT (SHOW (Boxed 7))\n\
             PRINT (KIND (PASS (Boxed 7)))\n\
             PRINT (MATCH (TAG (Maybe.Some 1)) WITH #{{\n  \
             :(Maybe.Some): (DESCRIBE it),\n  \
             :(Maybe.None): (DESCRIBE it)\n\
             }})"
        )),
        "boxed\nboxed\nhas a value"
    );
}

#[test]
fn a_generic_use_over_an_exact_parameter_is_selected_at_load() {
    let source = "EXPR FOR ALL #[Elt] #(FLAT rows :(LIST OF (LIST OF Elt))) -> :(LIST OF Elt) = #(\n  \
                  PRINT Elt\n  \
                  []\n\
                  )\n\
                  LET use = FN EXPR #(USE rows :(LIST OF (LIST OF (Number | Str)))) -> \
                  :(LIST OF (Number | Str)) = #(\n  \
                  LET flat = (FLAT rows)\n  \
                  flat\n\
                  )\n";
    loaded(source, |program| {
        let used = body(program, program.shape(), "use");
        assert_eq!(let_narrowing(program, used, "flat"), "selected");
    });
    assert_eq!(
        run(&format!("{source}PRINT (USE [[1]])")),
        ":(Number | Str)\n[]",
        "the argument was retyped: without it, `Elt` solves to `Number`"
    );
}

#[test]
fn a_projection_over_an_exact_record_is_exact() {
    let source = "EXPR #(PICK r :{x :Number, y :Str}) -> Str = #(\"got xy\")\n\
                  EXPR #(PICK r :{x :Number, z :Str}) -> Str = #(\"got xz\")\n\
                  LET both = {x = 1, y = \"a\", z = \"b\"}\n\
                  LET picked = (#[x y] FROM both)\n\
                  LET which = (PICK picked)";
    loaded(source, |program| {
        let top = program.shape();
        let exact = ":{x :Number y :Str}".to_string();
        assert_eq!(ends(program, top, "picked"), (exact.clone(), exact));
        assert_eq!(
            let_narrowing(program, top, "which"),
            "selected",
            "the `{{x, z}}` overload is never: `picked` carries no `z`"
        );
    });
    assert_eq!(run(&format!("{source}\nPRINT which")), "got xy");
}

/// A record seen at a record type keeps at `Null` each field its own type has at exactly `Null`.
#[test]
fn a_record_retyped_keeps_the_nulls_its_own_type_has() {
    let arms = "#{:Gap: \"no y\", _: \"maybe y\"}";
    let gap = "LET Gap = :{x :Number, y :Null}\n";
    let show = format!(
        "{gap}EXPR #(SHOW p :{{x :Number, y :(Number | Null)}}) -> Str = #(MATCH p WITH {arms})\n\
         PRINT (SHOW {{x = 1, y = 2}})\nPRINT (SHOW {{x = 1, y = null}})"
    );
    assert_eq!(run(&show), "maybe y\nno y");
    let ascribed = format!(
        "{gap}PRINT (MATCH ({{x = 1, y = null}} :! :{{x :Number, y :(Number | Null)}}) WITH {arms})"
    );
    assert_eq!(run(&ascribed), "no y");
}

/// The load reads a retype to a record type with a field `Null` lies strictly under as at most
/// that type and at least it with that field at `Null`, and refuses a slot its upper end misses.
#[test]
fn a_record_retype_to_a_nullable_field_is_read_between_its_nulls_and_itself() {
    loaded(
        "LET r = ({x = 1, y = null} :! :{x :Number, y :(Number | Null)})",
        |program| {
            assert_eq!(
                ends(program, program.shape(), "r"),
                (
                    ":{x :Number y :Null}".to_string(),
                    ":{x :Number y :(Null | Number)}".to_string()
                )
            );
        },
    );
    // A slot only the lower end admits may be missed, so the load refuses it.
    let only_null = "EXPR #(ONLY_NULL r :{x :Number, y :Null}) -> Str = #(\"null y\")\n\
                     LET r = ({x = 1, y = 2} :! :{x :Number, y :(Number | Null)})\n\
                     PRINT (ONLY_NULL r)";
    assert_eq!(
        run(only_null),
        "load: <test>:3:7: no overload of `ONLY_NULL _` admits this argument:\n  \
         :{x :Number y :(Null | Number)}, which may not satisfy :{x :Number y :Null}"
    );
    // So is a slot neither end admits.
    let wrong = "EXPR #(STR r :{x :Str}) -> Str = #(\"str\")\n\
                 LET f = (FN :{p :{x :Number, y :(Number | Null)}} -> Str = #(STR p))";
    assert!(run(wrong).starts_with("load:"), "{}", run(wrong));
}
