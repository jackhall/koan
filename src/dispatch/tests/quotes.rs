//! Keyworded uses in a quote's code: what an unmarked use may select, how `USING` fills its key,
//! where `$(…)` and `\(…)` resolve it, and `EVAL` and `USING` as koan expressions.

use super::run;

/// A definition that runs the code it is handed twice.
const TWICE: &str =
    "EXPR #(TWICE body :Expression) -> Str = #(\n  EVAL body -> Str\n  EVAL body -> Str\n)\n";

#[test]
fn eval_runs_code_to_its_declared_return() {
    assert_eq!(run("PRINT (EVAL #(1 + 2) -> Number)"), "3");
    assert_eq!(
        run("LET q = #([1])\nPRINT (EVAL q -> (LIST OF Number))"),
        "[1]",
        "the return may be spelled bare, as a `FN`'s may"
    );
    assert_eq!(
        run("LET q = #(PRINT 1)\nEVAL q"),
        "load: <test>:2:1: `EVAL _` has no overload visible here",
        "an `EVAL` that declares nothing is no builtin shape"
    );
    assert_eq!(
        run("EXPR #(EVAL c :Code) -> Str = #(\"mine\")\nPRINT (EVAL #(1))"),
        "mine",
        "a program may register at `EVAL _`"
    );
    assert_eq!(
        run("LET q = #(EVAL #(1))\nPRINT \"loaded\"\nEVAL q -> Number"),
        "loaded\nerror: unbound key (EVAL _)",
        "in a quote's code it is a hole, which the `EVAL` running the code reports"
    );
}

#[test]
fn eval_runs_code_whose_dollar_names_bind_where_the_quote_is_written() {
    assert_eq!(run(&format!("{TWICE}TWICE #(PRINT \"hi\")")), "hi\nhi");
    assert_eq!(
        run(&format!("{TWICE}LET x = \"caller\"\nTWICE #(PRINT $x)")),
        "caller\ncaller"
    );
    assert_eq!(
        run(&format!("{TWICE}LET x = \"caller\"\nTWICE #(PRINT x)")),
        "error: unbound name 'x'\n  in :(FN :{body :Expression} -> Str) (TWICE #(PRINT x)) at <test>:6:1"
    );
    assert_eq!(
        run(&format!("{TWICE}TWICE (PRINT \"hi\")")),
        "load: <test>:5:1: no overload of `TWICE _` admits this argument:\n  Str, which can never \
         satisfy Expression"
    );
    assert_eq!(
        run(&format!(
            "{TWICE}EXPR #(LOUD x :Str) -> (Str | Expression) = #(PRINT x)\nTWICE (LOUD \"hi\")"
        )),
        "hi\nerror: no overload of `TWICE _` admits (Str)",
        "the argument evaluated before the call is selected"
    );
}

/// A container literal of filled code, holding a `$` name beside a hole, is built in its home and
/// checked against its static type there, which the fill's instance types reach.
#[test]
fn a_filled_quote_s_container_literal_holds_its_dollar_name_and_its_fill() {
    assert_eq!(
        run("LET x = 3\nLET q = #([$x x])\nPRINT (EVAL (q USING {x = 9}) -> (LIST OF Number))"),
        "[3, 9]"
    );
    assert_eq!(
        run(
            "LET x = 3\nLET q = #({a = $x, b = x})\nPRINT (EVAL (q USING {x = 9}) -> :{a :Number, b :Number})"
        ),
        "{a = 3, b = 9}"
    );
}

#[test]
fn an_unmarked_use_selects_among_builtins_and_what_is_composed_ahead_of_it() {
    assert_eq!(
        run("EXPR #(PRINT x :Number) -> Str = #(\"mine\")\nPRINT (EVAL #(PRINT 1) -> Str)"),
        "1\n1",
        "an overload visible where the quote is written is no candidate"
    );
    assert_eq!(
        run("PRINT (EVAL #((EXPR #(PRINT x :Number) -> Str = #(\"composed\")) (PRINT 1)) -> Str)"),
        "composed"
    );
    assert_eq!(
        run("EXPR #(RUN body :Expression) -> Str = #(\n  \
             EXPR #(PRINT x :Number) -> Str = #(\"runner's\")\n  \
             EVAL body -> Str\n\
             )\n\
             RUN #(PRINT 1)"),
        "1",
        "nor is one visible where the code runs"
    );
}

#[test]
fn using_fills_a_keyworded_hole_with_a_module_s_registrations_at_its_key() {
    let greet = "MODULE m = (EXPR #(GREET x :Str) -> Str = #(\"hello from m\"))\n";
    assert_eq!(
        run(&format!(
            "{greet}PRINT (EVAL (#(GREET \"bob\") USING m) -> Str)"
        )),
        "hello from m"
    );
    assert_eq!(
        run(&format!(
            "{greet}LET filled = (#(GREET \"bob\") USING m)\nPRINT (EVAL filled -> Str)"
        )),
        "hello from m",
        "`USING` is an expression whose value is the filled code"
    );
    assert_eq!(
        run("PRINT (EVAL #(GREET \"bob\") -> Str)"),
        "error: unbound key (GREET _)",
        "a hole some use selects from alone stays required"
    );
}

/// A key's candidates are laid down typed `List<Any>`, so a quantified registration stands at a
/// hole a `USING` fills, and at a key an `EVAL` offers, beside any other.
#[test]
fn a_quantified_registration_fills_a_hole_and_is_offered_at_its_key() {
    let boxed = "EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :(LIST OF Elt) = #([x])";
    assert_eq!(
        run(&format!(
            "MODULE m = ({boxed})
PRINT (EVAL (#(BOX 1) USING m) -> (LIST OF Number))"
        )),
        "[1]"
    );
    assert_eq!(
        run(&format!(
            "EXPR #(RUN body :(Expression NEEDING #[(BOX _)])) -> :(LIST OF Str) = #(\n  \
             {boxed}\n  \
             EVAL body -> :(LIST OF Str)\n\
             )\n\
             PRINT (RUN #(\\(BOX \"a\")))"
        )),
        "[a]"
    );
}

#[test]
fn a_dollar_group_resolves_its_use_where_the_quote_is_written() {
    assert_eq!(
        run("EXPR #(GREET x :Str) -> Str = #(\"hello\")\n\
             LET q = #($(GREET \"bob\"))\n\
             PRINT (EVAL q -> Str)"),
        "hello"
    );
    assert_eq!(
        run("LET q = #($(GREET \"bob\"))"),
        "load: <test>:1:12: `GREET _` has no overload visible here"
    );
}

#[test]
fn a_dollar_group_over_an_operator_run_marks_every_use_the_chain_builds() {
    let words = "{x = \"a\", y = \"b\", z = \"c\"}";
    let less = "OP #(<) OVER Str -> Bool = #(true)\n";
    assert_eq!(
        run(&format!(
            "{less}LET q = #($(x < y < z))\nPRINT (EVAL (q USING {words}) -> Bool)"
        )),
        "true",
        "both `<` uses and the `AND` joining them resolve where the quote is written"
    );
    assert_eq!(
        run(&format!(
            "{less}LET q = #(x < y < z)\nPRINT (EVAL (q USING {words}) -> Bool)"
        )),
        "error: no overload of `_ < _` admits (Str, Str)\n  in `EVAL` (EVAL (q USING {x = \"a\", y = \"b\", z = \"c\"}) -> Bool) at <test>:3:7",
        "unmarked, the `<` uses see only the builtin"
    );
}

#[test]
fn a_backslash_group_takes_its_key_from_the_eval_that_runs_it() {
    let run_it = "EXPR #(RUN body :(Expression NEEDING #[(GREET _)])) -> Str = #(\n  \
                  EXPR #(GREET x :Str) -> Str = #(\"offered\")\n  \
                  EVAL body -> Str\n\
                  )\n";
    assert_eq!(
        run(&format!("{run_it}PRINT (RUN #(\\(GREET \"bob\")))")),
        "offered"
    );
    assert_eq!(
        run(&format!("{run_it}PRINT (RUN #(\\(WAVE \"bob\")))")),
        "load: <test>:5:7: no overload of `RUN _` admits this argument:\n  :(Expression NEEDING \
         #[(WAVE _)]), which can never satisfy :(Expression NEEDING #[(GREET _)])",
        "a parameter admits a quote whose needed keys its list covers"
    );
}

#[test]
fn a_named_hole_offered_by_eval_binds_where_the_eval_is_written() {
    let source = "EXPR #(WITH_FIVE body :(Expression NEEDING #[it])) -> Str = #(\n  \
                  LET it = 5\n  \
                  EVAL body -> Str\n\
                  )\n\
                  WITH_FIVE #(PRINT \\it)";
    assert_eq!(run(source), "5");
}

#[test]
fn a_using_source_fills_only_the_fields_its_type_names() {
    assert_eq!(
        run("LET r = ({x = 1, y = 2} :! :{x :Number})\n\
             EVAL (#(PRINT y) USING r) -> Str"),
        "error: unbound name 'y'"
    );
}

#[test]
fn a_refused_code_hands_nothing_to_the_next_body() {
    assert_eq!(
        run(concat!(
            "LET q = #((SIG Shown = #[(EXPR #(SHOW _ :Number) -> Str)]) ",
            "(USING (m :! Shown) SCOPE (1 + 2 == 3)))\n",
            "LET f = (FN :{} -> Number = #(1))\n",
            "PRINT (f {})",
        )),
        "1"
    );
}

#[test]
fn a_built_use_selects_among_the_codes_registrations_and_the_offered_ones() {
    let source = concat!(
        "EXPR #(RUN body :(Block NEEDING #[(GREET _)])) -> Str = #(\n",
        "  EXPR #(GREET x :Str) -> Str = #(\"offered\")\n",
        "  EVAL body -> Str\n",
        ")\n",
        "PRINT (RUN #((EXPR #(GREET x :Number) -> Str = #(\"own\")) (\\(GREET 1))))\n",
        "PRINT (RUN #((EXPR #(GREET x :Number) -> Str = #(\"own\")) (\\(GREET \"bob\"))))",
    );
    assert_eq!(run(source), "own\noffered");
}

/// A quote's `$` names read their static types where the quote is written (ruling 33): a use in
/// its code over one is admitted at the load, and an annotation it can never satisfy refuses the
/// code, which the `EVAL` running it reports.
#[test]
fn a_quote_reads_its_dollar_names_at_their_static_types() {
    use crate::scope::{BodyShape, Candidate, Narrowing, ShapeKind};
    use crate::type_lattice::Verdict;
    fn code<'graph>(program: &crate::program::Program<'graph>) -> &'graph BodyShape<'graph> {
        let (_, code) = (program.shape().nested_shapes().iter())
            .find(|(_, nested)| nested.kind() == ShapeKind::Code)
            .expect("the program quotes code");
        code
    }
    let selected = "LET n = 1\nLET q = #(PRINT ($n + 2))\nEVAL q -> Str";
    super::statics::loaded(selected, |program| {
        let (facts, code) = (program.facts(), code(program));
        // The code may be offered registrations at `_ + _`, so the builtin is kept beside them,
        // and admitted *always* where `$n`'s static type is `Number`.
        let always = (code.candidate_lists().iter()).any(|(site, _)| {
            let closing = crate::memory::Bump::new();
            let Narrowing::Kept(kept) = facts
                .use_statics(&program.tiers().resting(), &closing, code, *site)
                .narrowing
            else {
                return false;
            };
            (kept.entries.iter()).any(|(candidate, verdict)| {
                matches!(candidate, Candidate::One(_)) && *verdict == Verdict::Always
            })
        });
        assert!(always, "`$n + 2`'s builtin is admitted at the load");
        assert!(
            facts
                .typing_refusal(
                    &program.tiers().resting(),
                    &crate::memory::Bump::new(),
                    code,
                    &mut |_| None,
                )
                .is_none()
        );
    });
    let refused = "LET n = 1\nLET q = #(LET a :Str = $n)\nPRINT \"loaded\"\nEVAL q -> Str";
    super::statics::loaded(refused, |program| {
        let refusal = program.facts().refuses(code(program));
        assert!(refusal, "`a :Str = $n` refuses the code");
    });
    assert_eq!(
        run(refused),
        "loaded\nerror: <test>:2:10: this value is Number, which can never satisfy its annotation Str",
        "the `EVAL` reports the code's refusal"
    );
}

/// The load finds a written quote's overlap and an `EVAL` of it reports what the load found: the
/// run checks no registration the load did not.
#[test]
fn an_eval_of_a_written_quote_runs_no_overlap_check() {
    use crate::program::CellSubstrate;
    use crate::values::BuildBudget;

    let source =
        "LET q = #((OP #(+) OVER Number = #(0)) (1 + 2))\nEVAL q -> Number\nEVAL q -> Number";
    let checks = || super::super::check::CHECKS.with(|checks| checks.get());
    let before = checks();
    let loaded = CellSubstrate::load::<super::Koan>(
        source,
        "<test>",
        8,
        BuildBudget::default(),
        super::output(),
    );
    assert!(loaded.is_ok(), "the program loads");
    let at_load = checks() - before;
    assert!(at_load > 0, "the load checks the quote's registration");
    let before = checks();
    let printed = run(source);
    assert!(
        printed.ends_with("already takes\n  in `EVAL` (EVAL q -> Number) at <test>:2:1"),
        "{printed}"
    );
    assert_eq!(checks() - before, at_load, "the run checks nothing");
}

/// An `EVAL` reports its code's refusal as a load with the call's binding declared words it: the
/// code's `$Elt` reads `SUBJECT`'s `Elt`, which `SUBJECT 1` solves to `Number` and `SUBJECT true`
/// to `Bool`.
#[test]
fn an_eval_words_its_code_s_refusal_under_the_call_s_binding() {
    for (argument, name) in [("1", "Number"), ("true", "Bool")] {
        let source = format!(
            "EXPR FOR ALL #{{Elt: :(Number | Bool)}} #(SUBJECT x :Elt) -> Str = #(\n  \
             LET c = #(LET a :($Elt) = \"a\")\n  \
             EVAL c -> Str\n\
             )\n\
             SUBJECT {argument}"
        );
        let output = run(&source);
        let worded = format!("this value is Str, which can never satisfy its annotation {name}\n");
        assert!(output.contains(&worded), "{output}");
    }
}

/// `PICK`, whose overloads tell a number from a string: what a quote's `$(PICK $x)` selects tells
/// which type name a code's `x` was born under.
const PICK: &str = "EXPR #(PICK x :Number) -> Str = #(\"n\")\n\
                    EXPR #(PICK x :Str) -> Number = #(1)\n";

/// A quote's code lies on its encloser's chain and carries the type names around it, so it keeps
/// the binding it was born under wherever it runs: in another callable, in another call of its
/// own callable that binds the name otherwise, or spliced among fragments born under others.
#[test]
fn a_quote_s_code_keeps_the_binding_it_was_born_under() {
    let made = format!(
        "{PICK}EXPR FOR ALL #{{Elt: :(Number | Str)}} #(MAKE x :Elt) -> Expression = #(\n  \
         #($(PICK $x))\n\
         )\n\
         EXPR FOR ALL #{{Elt: :(Number | Str)}} #(RUN x :Elt code :Expression) -> :(Number | Str) = #(\n  \
         EVAL code -> :(Number | Str)\n\
         )\n\
         LET born = (MAKE 5)\n\
         PRINT (RUN \"s\" born)\n\
         PRINT (RUN 7 (MAKE \"t\"))"
    );
    assert_eq!(run(&made), "n\n1", "a code run in another callable");
    let down = format!(
        "{PICK}EXPR FOR ALL #{{Elt: :(Number | Str)}} \
         #(DOWN x :Elt code :Expression depth :Number) -> :(Number | Str) = #(\n  \
         LET mine = #($(PICK $x))\n  \
         MATCH depth WITH #{{0: (EVAL code -> :(Number | Str)), Number: (DOWN \"s\" mine 0)}}\n\
         )\n\
         PRINT (DOWN 5 #(0) 1)"
    );
    assert_eq!(
        run(&down),
        "n",
        "a code run in a call binding its name otherwise"
    );
    let parts = format!(
        "{PICK}EXPR FOR ALL #{{Elt: :(Number | Str)}} #(MAKE x :Elt) -> Expression = #(\n  \
         #(PRINT $(PICK $x))\n\
         )\n\
         LET parts = [(MAKE 5) (MAKE \"s\")]\n\
         EVAL #($..parts) -> Str"
    );
    assert_eq!(
        run(&parts),
        "n\n1",
        "fragments born under two bindings, spliced"
    );
}

/// A candidate over a name around a quote's code is rigid in the code, and the run instantiates
/// it from the type the code carries.
#[test]
fn a_candidate_over_a_name_around_code_instantiates_from_the_code_s_binding() {
    let source = "EXPR FOR ALL #[Elt] #(ONLY x :Elt) -> Elt = #(x)\n\
                  EXPR FOR ALL #[Outer] #(WRAP a :Outer) -> Expression = #(\n  \
                  #($(ONLY $a))\n\
                  )\n\
                  PRINT (EVAL (WRAP 1) -> :(Number | Str))\n\
                  PRINT (EVAL (WRAP \"s\") -> :(Number | Str))";
    assert_eq!(run(source), "1\ns");
}

/// A quote written in a quote's code reads a name around both through both codes' captures.
#[test]
fn a_quote_in_a_quote_reads_a_name_around_both() {
    let source = "EXPR FOR ALL #{Elt: :(Number | Str)} #(MAKE x :Elt) -> Block = #(\n  \
                  #((LET y = $x) (#(PRINT $y)))\n\
                  )\n\
                  EVAL (EVAL (MAKE 5) -> Block) -> Str\n\
                  EVAL (EVAL (MAKE \"s\") -> Block) -> Str";
    assert_eq!(run(source), "5\ns");
}

/// Code whose content composes a name around it is unequal to the same quote born under another
/// binding of it; code that composes none is one value under every binding.
#[test]
fn code_equals_code_born_under_a_binding_its_content_composes_alike() {
    let source = "EXPR FOR ALL #{Elt: :(Number | Str)} #(KEEP x :Elt) -> Expression = #(\n  \
                  #(PICK $x)\n\
                  )\n\
                  EXPR FOR ALL #{Elt: :(Number | Str)} #(SUM x :Elt) -> Expression = #(\n  \
                  #(1 + 2)\n\
                  )\n\
                  LET v :(Number | Str) = 5\n\
                  PRINT ((KEEP 5) == (KEEP v))\n\
                  PRINT ((KEEP 5) == (KEEP 5))\n\
                  PRINT ((SUM 5) == (SUM v))\n\
                  PRINT ((SUM 5) == (SUM \"s\"))";
    assert_eq!(run(source), "false\ntrue\ntrue\ntrue");
}

#[test]
fn a_refusal_in_a_callable_inside_a_quote_s_code_refuses_the_eval_running_it() {
    // The code's refusal stands for the callable it refused in: the load lays the rest of the
    // program, and the `EVAL` reports it.
    let read = "EXPR FOR ALL #[Elt] #(GO p :Elt) -> Str = #(
  EVAL #(
    (LET r = $p)
    (LET f = (FN :{x :Number} -> Str = #(
      (LET kept :(TYPE OF r) = r)
      (\"done\")
    )))
    (f {x = 1})
  ) -> Str
)
PRINT (GO 1)";
    let refused = run(read);
    assert!(
        refused.starts_with("error: <test>:5:17: `:(TYPE OF r)` reads a value whose type the load does not know exactly"),
        "{refused}"
    );
    let written = "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(GO p :Shaped) -> Str = #(
  EVAL #(
    (LET r1 = ($p :! $Shaped))
    (LET f = (FN :{x :Number} -> Str = #(
      (LET kept :(Shaped WITH {Shape = r1.Shape}) = r1)
      (\"done\")
    )))
    (f {x = 1})
  ) -> Str
)
MODULE ma = (LET s = 1)
PRINT (GO ma)";
    let refused = run(written);
    assert!(
        refused.starts_with("error: <test>:6:17: Shaped is bound where the program runs"),
        "{refused}"
    );
}

#[test]
fn a_callable_inside_a_quote_s_code_reads_a_path_through_a_module_the_code_captures() {
    // `r1` is a view over the code's capture of `p`: `f` binds the capture, and its run binds the
    // binder of `GO` the capture lands at, which the path's class reads through.
    for kept in ["($Shaped WITH {Shape = r1.Shape})", "(TYPE OF r1)"] {
        let source = format!(
            "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(GO p :Shaped) -> Str = #(
  EVAL #(
    (LET r1 = ($p :! $Shaped))
    (LET f = (FN :{{x :Number}} -> Str = #(
      (LET kept :{kept} = r1)
      (\"done\")
    )))
    (f {{x = 1}})
  ) -> Str
)
MODULE ma = (LET s = 1)
PRINT (GO ma)"
        );
        assert_eq!(run(&source), "done", "{source}");
    }
}
