//! Static types of generic code: lexical variables in a body's static types, intervals, verdicts,
//! ranking at load, an `EVAL`'s declared type, returns read through a group's intervals, and a
//! union in a group's parameter: its members tried most specific first, and every member that ties
//! keeping what it contributes.

use crate::memory::Bump;
use crate::parse::{ExpressionPart, KExpression};
use crate::program::Program;
use crate::scope::{BodyShape, Narrowing, ShapeKind, Static};
use crate::type_lattice::{DeclaredType, KType, Parametric, shape_slots};
use crate::values::tests::reading;

use super::run;
use super::statics::{
    binder, body, ends, interval, let_narrowing, lexical, loaded, module_body, rendered, top,
    typed_parts, upper,
};

/// The body the registration of `shape` whose key leads with the keyword `lead` births.
pub(super) fn expressed<'graph>(
    program: &Program<'graph>,
    shape: &'graph BodyShape<'graph>,
    lead: &str,
) -> &'graph BodyShape<'graph> {
    let registration = (shape.registrations().iter())
        .find(|registration| {
            registration
                .elements
                .iter()
                .find_map(|element| element.keyword())
                .is_some_and(|keyword| {
                    program.symbols().display(keyword.symbol()).to_string() == lead
                })
        })
        .unwrap_or_else(|| panic!("`{lead}` is registered here"));
    shape
        .births(registration.slot)
        .expect("the registration births a body")
}

/// The narrowing of the keyworded use written as the statement `index` of `shape`.
fn statement(program: &Program<'_>, shape: &BodyShape<'_>, index: usize) -> String {
    rendered(
        (program.facts())
            .use_statics(
                &program.tiers().resting(),
                &crate::memory::Bump::new(),
                shape,
                shape.site_of_node(&shape.body()[index]),
            )
            .narrowing,
    )
}

/// The narrowing of the keyworded use written as the last statement of the body the `index`th
/// registration of `source`'s top level leading with `lead` births.
pub(super) fn last_in(source: &str, lead: &str) -> String {
    loaded(source, |program| {
        let body = expressed(program, program.shape(), lead);
        statement(program, body, body.body().len() - 1)
    })
}

/// The one quote's code nested in `shape`.
fn code<'graph>(shape: &'graph BodyShape<'graph>) -> &'graph BodyShape<'graph> {
    let mut codes = (shape.nested_shapes().iter())
        .filter(|(_, nested)| nested.kind() == ShapeKind::Code)
        .map(|(_, nested)| *nested);
    codes.next().expect("the shape holds a quote")
}

/// Whether the static type of the binder `name` in `shape` is exact.
fn exact_in(program: &Program<'_>, shape: &BodyShape<'_>, name: &str) -> bool {
    interval(program, shape, name).is_exact()
}

/// Whether the static type of the top-level binder `name` of `source` is exact.
fn exact(source: &str, name: &str) -> bool {
    loaded(source, |program| exact_in(program, program.shape(), name))
}

/// A `FOR ALL` callable whose body declares an unquantified overload over its own name.
const OUTER: &str = "EXPR FOR ALL #[Elt] #(OUTER x :Elt) -> Elt = #(\n  \
                     EXPR #(INNER y :Elt) -> Elt = #(y)\n  \
                     INNER x\n\
                     )\n";

#[test]
fn a_nested_callable_substitutes_its_enclosing_names_by_level() {
    assert_eq!(
        run(
            "MODULE lib = ((LET f = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(\n  \
             EXPR FOR ALL #[Tee] #(GEE t :Tee) -> Elt = #(x)\n  \
             GEE \"s\"\n\
             ))) \
             (PRINT (f {x = 1})))"
        ),
        "1"
    );
}

#[test]
fn typing_a_quote_s_code_a_second_time_interns_only_its_own_parameter_s_name() {
    let quote = "#(MODULE lib = (LET f = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(\n  \
                 LET g = (FN :{} -> Elt = #(x))\n  \
                 PRINT y\n  \
                 x\n\
                 ))))";
    let count = |source: &str| loaded(source, |program| program.tiers().frozen.len());
    let twice = |quote: &str| {
        count(&format!("LET q = {quote}\nLET r = {quote}")) - count(&format!("LET q = {quote}"))
    };
    // Each code's `x` is a binder of its own, so carries a name of its own.
    assert_eq!(twice(&quote.replace("PRINT y\n  ", "")), 1);
    // So is its hole `y`, over which `PRINT y` is typed: `y`'s name and the types written over it.
    assert_eq!(twice(quote), 4);
}

#[test]
fn an_overload_over_an_enclosing_name_is_rigid_and_selected_without_a_solve() {
    loaded(OUTER, |program| {
        let outer = expressed(program, program.shape(), "OUTER");
        let registered = match (program.facts()).registered_type(
            &program.tiers().resting(),
            outer,
            outer.registrations()[0].slot,
        ) {
            Static::Rigid { value, .. } => value.shape,
            _ => panic!("`INNER` is rigid over `Elt`"),
        };
        let bump = Bump::new();
        let types = &reading(program.tiers(), &bump);
        let DeclaredType::Type(registered) = registered else {
            panic!("an overload over an enclosing name binds no group of its own")
        };
        assert_eq!(
            shape_slots(registered, types).collect::<Vec<_>>(),
            [lexical(program, 0, "Elt", KType::ANY)]
        );
        assert_eq!(
            statement(program, outer, outer.body().len() - 1),
            "selected"
        );
    });
}

#[test]
fn a_nested_quantified_callable_reads_its_own_names_and_checks_its_return() {
    loaded(
        "MODULE lib = (LET f = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(\n  \
         MODULE inner OVER #[Elt] = (LET h = (FN FOR ALL #[Tee] :{t :Tee, u :Elt} -> Tee = #(t)))\n  \
         x\n\
         )))",
        |program| {
            let f = body(program, module_body(program, "lib"), "f");
            let h = body(program, body(program, f, "inner"), "h");
            assert_eq!(
                upper(program, h, "t"),
                lexical(program, 1, "Tee", KType::ANY)
            );
        },
    );
    assert_eq!(
        run(
            "MODULE lib = (LET f = (FN FOR ALL #{Elt: Number} :{x :Elt} -> Elt = #(\n  \
             MODULE inner OVER #[Elt] = (LET h = (FN FOR ALL #[Tee] :{t :Tee} -> Elt = #(\"no\")))\n  \
             x\n\
             )))"
        ),
        "load: <test>:2:78: this body returns Str, which can never satisfy its declared return Elt"
    );
}

#[test]
fn a_callable_born_in_a_generic_body_agrees_with_its_load_time_type() {
    assert_eq!(run(&format!("{OUTER}PRINT (OUTER 1)")), "1");
    let direct = "EXPR FOR ALL #[Elt] #(OUTER x :Elt) -> Elt = #(\n  \
                  EXPR #(INNER y :Elt) -> Elt = #(y)\n  \
                  x\n\
                  )\n\
                  PRINT (OUTER 1)";
    assert_eq!(run(direct), "1");
}

#[test]
fn a_static_type_is_exact_where_the_load_knows_the_carried_type() {
    for (source, name) in [
        ("LET n = 1", "n"),
        ("LET xs = [1, 2]", "xs"),
        ("LET q = #(x)", "q"),
        ("LET f = (FN :{} -> Number = #(1))", "f"),
    ] {
        assert!(exact(source, name), "`{source}` is exact");
    }
    let parameters = "LET f = (FN :{x :(Number | Str)} -> :(Number | Str) = #(x))\n\
                      LET g = (FN :{x :Number} -> Number = #(x))";
    loaded(parameters, |program| {
        let f = body(program, program.shape(), "f");
        assert!(!exact_in(program, f, "x"), "a union is not exact");
        let g = body(program, program.shape(), "g");
        assert!(exact_in(program, g, "x"), "a scalar is");
    });
    assert!(
        exact(
            "EXPR #(NUMBERS) -> :(LIST OF Number) = #([1])\nLET l = (NUMBERS)",
            "l"
        ),
        "a call running a frame is exact at its return"
    );
}

#[test]
fn a_crossing_into_code_reads_over_the_encloser_s_name() {
    loaded(
        "MODULE lib = (LET f = (FN FOR ALL #{Elt: Number} :{x :Elt} -> Elt = #(\n  \
         LET q = #(PRINT $x)\n  \
         x\n\
         )))",
        |program| {
            let f = body(program, module_body(program, "lib"), "f");
            let [read] = typed_parts(program, code(f))[..] else {
                panic!("the code reads one part")
            };
            assert_eq!(ends(program, read), "[(CARRIED BY x), Elt]");
        },
    );
    assert_eq!(
        run("LET q = #(FN :{t :Tee} -> Tee = #(t))\nLET f = (EVAL q -> Number)"),
        "load: <test>:2:9: this `EVAL`'s code returns :(FN :{t :Never} -> Any), which can never \
         satisfy its declared return Number"
    );
}

/// The keyworded use leading with the keyword `lead` written anywhere in `node`, wrapped or marked.
fn use_leading<'graph>(
    program: &Program<'graph>,
    node: &'graph KExpression<'graph>,
    lead: &str,
) -> Option<&'graph KExpression<'graph>> {
    let leads = node
        .cache()
        .stored_key()
        .iter()
        .find_map(|element| element.keyword())
        .is_some_and(|keyword| program.symbols().display(keyword.symbol()).to_string() == lead);
    if leads {
        return Some(node);
    }
    node.parts.iter().find_map(|part| match &part.value {
        ExpressionPart::Expression(inner) | ExpressionPart::MarkedUse(_, inner) => {
            use_leading(program, inner, lead)
        }
        _ => None,
    })
}

#[test]
fn a_candidate_over_a_variable_outside_code_is_rigid_in_it() {
    // `GREET`'s registered shape names `Outer`, a variable of the chain the code lies on: in the
    // code it is rigid, so the load selects `GREET` over it.
    let wrap = |quoted: &str| {
        format!(
            "EXPR FOR ALL #[Elt] #(ONLY x :Elt) -> Elt = #(x)\n\
             EXPR FOR ALL #[Outer] #(WRAP a :Outer) -> Outer = #(\n  \
             EXPR #(GREET x :Outer) -> Outer = #(x)\n  \
             EVAL #({quoted}) -> Outer\n\
             )"
        )
    };
    for quoted in ["$(ONLY $(GREET $a))", "$(GREET $a)"] {
        let source = wrap(quoted);
        loaded(&source, |program| {
            let wrapped = expressed(program, program.shape(), "WRAP");
            let code = code(wrapped);
            let greet = use_leading(program, &code.body()[0], "GREET").expect("a `GREET` use");
            assert_eq!(
                rendered(
                    program
                        .facts()
                        .use_statics(
                            &program.tiers().resting(),
                            &crate::memory::Bump::new(),
                            code,
                            code.site_of_node(greet)
                        )
                        .narrowing
                ),
                "selected",
                "`{source}`"
            );
        });
        assert_eq!(run(&format!("{source}\nPRINT (WRAP 1)")), "1", "`{source}`");
    }
}

#[test]
fn eval_is_its_declared_type() {
    let named = "LET q = #(1 + 2)\nLET m = ((EVAL q -> Number) + 1)";
    loaded(named, |program| {
        assert_eq!(let_narrowing(program, program.shape(), "m"), "selected");
        assert_eq!(
            (program.facts())
                .statement_type(&program.tiers().resting(), code(program.shape()), 0)
                .map(|typed| typed.upper),
            Some(Parametric::from(KType::NUMBER)),
            "a hole holds nothing, so `1 + 2` is the builtin's `Number`"
        );
    });
    assert_eq!(run(&format!("{named}\nPRINT m")), "4");
    assert_eq!(
        run("LET q = #(1 + 2)\nLET m = ((EVAL q -> Any) + 1)"),
        "load: <test>:2:21: Any erases what it holds, so no `EVAL` result is declared at it; \
         declare the type the code returns"
    );
    assert!(exact(
        "LET l = (EVAL #([1]) -> :(LIST OF (Number | Str)))",
        "l"
    ));
    assert!(
        !exact("LET u = (EVAL #(1) -> (Number | Str))", "u"),
        "a union is not exact"
    );
}

#[test]
fn a_quantified_candidate_is_selected_where_its_static_solve_is_the_calls() {
    let pair = "EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Str = #(\"pair\")\n";
    loaded(&format!("{pair}LET p = (PAIR 1 WITH 2)"), |program| {
        assert_eq!(let_narrowing(program, program.shape(), "p"), "selected");
    });
    let over = format!(
        "{pair}EXPR #(USE a :(Number | Str) AND b :(Number | Str)) -> Str = #(PAIR a WITH b)"
    );
    assert_eq!(last_in(&over, "USE"), "selected");
    let unknown = format!("{pair}EXPR #(USE a :Any AND b :Any) -> Str = #(PAIR a WITH b)");
    assert_eq!(
        run(&unknown),
        "load: <test>:2:15: Any erases what it holds, so no slot is declared at it; declare a \
         `FOR ALL` name for this slot",
        "no slot is at most `Any`"
    );
}

#[test]
fn a_maybe_an_always_candidate_outranks_is_dropped() {
    let source = "EXPR #(SHOW x :(LIST OF Number)) -> Str = #(\"numbers\")\n\
                  EXPR FOR ALL #[Elt] #(SHOW x :(LIST OF Elt)) -> Str = #(\"any\")\n\
                  EXPR #(USE xs :(LIST OF Number)) -> Str = #(SHOW xs)";
    assert_eq!(last_in(source, "USE"), "selected");
    assert_eq!(run(&format!("{source}\nPRINT (USE [1])")), "numbers");
}

#[test]
fn a_use_with_no_maybe_candidate_is_ranked_at_load() {
    let show = "EXPR #(SHOW x :Number) -> Str = #(\"number\")\n\
                EXPR #(SHOW x :(Number | Str)) -> Str = #(\"any\")\n\
                LET s = (SHOW 1)";
    loaded(show, |program| {
        assert_eq!(let_narrowing(program, program.shape(), "s"), "selected");
    });
    assert_eq!(run(&format!("{show}\nPRINT s")), "number");
    let equal = "OP #(==) OVER Any -> Bool = #(false)\nLET e = (1 == 1)";
    loaded(equal, |program| {
        assert_eq!(let_narrowing(program, program.shape(), "e"), "selected");
    });
    assert_eq!(
        run(&format!("{equal}\nPRINT e")),
        "true",
        "a builtin wins a tie"
    );
}

#[test]
fn a_call_admits_only_its_maybe_candidates() {
    let pairs = "EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Str = #(\"joint\")\n\
                 EXPR FOR ALL #[First Second] #(PAIR x :First WITH y :Second) -> Str = \
                 #(\"apart\")\n";
    let used = format!(
        "{pairs}EXPR FOR ALL #[Aye Bee] #(USE a :Aye AND e :Bee) -> Str = #(PAIR a WITH e)"
    );
    // In list order: `apart`'s two variables are each alone in their class, `joint`'s second slot
    // names the variable its first solved, to `Aye`, which `Bee` lies under at some bindings.
    assert_eq!(last_in(&used, "USE"), "kept always maybe");
    assert_eq!(run(&format!("{used}\nPRINT (USE 1 AND 2)")), "joint");
    assert_eq!(run(&format!("{used}\nPRINT (USE 1 AND true)")), "apart");
    let exact = format!("{pairs}LET p = (PAIR 1 WITH 2)");
    loaded(&exact, |program| {
        assert_eq!(let_narrowing(program, program.shape(), "p"), "selected");
    });
    assert_eq!(run(&format!("{exact}\nPRINT p")), "joint");
}

#[test]
fn a_kept_list_s_points_are_types_its_records_name() {
    // `exact` keeps the list open; `apart` always admits, its `First` solved to `Number | Str`,
    // which no fact names whole but this point: a composition exports its term only if the records
    // name it.
    let source = "EXPR FOR ALL #[First Second] #(PAIR x :(LIST OF First) WITH y :Second) -> Str = \
                  #(\"apart\")\n\
                  EXPR #(PAIR x :(LIST OF Any) WITH y :Bool) -> Str = #(\"exact\")\n\
                  EXPR FOR ALL #[Elt] #(USE e :Elt) -> Str = #(PAIR [1, \"a\"] WITH e)";
    loaded(source, |program| {
        let (facts, types) = (program.facts(), program.tiers().resting());
        let body = expressed(program, program.shape(), "USE");
        let closing = crate::memory::Bump::new();
        let statics = facts.use_statics(&types, &closing, body, body.site_of_node(&body.body()[0]));
        let Narrowing::Kept(kept) = statics.narrowing else {
            panic!(
                "the use keeps its candidates, not {}",
                rendered(statics.narrowing)
            )
        };
        let points: Vec<KType> = (kept.points.iter())
            .flat_map(|points| (0..points.points.len()).filter_map(|at| points.closed(at)))
            .collect();
        let mut named = Vec::new();
        facts.each_type(&mut |typed| named.push(typed));
        let scratch = Bump::new();
        let union = types.union_of(&scratch, &[KType::NUMBER, KType::STR]);
        assert!(points.contains(&union), "{points:?}");
        for point in points {
            assert!(named.contains(&point.into()), "the records name {point:?}");
        }
    });
}

/// `Elt` may be bound below `Number`, so no literal fits it at every binding.
#[test]
fn an_overload_over_a_bounded_enclosing_name_takes_no_literal() {
    let source = "EXPR FOR ALL #{Elt: Number} #(OUTER x :Elt) -> Elt = #(\n  \
                  EXPR #(INNER y :Elt) -> Elt = #(y)\n  \
                  LET z = (INNER 1)\n  \
                  INNER x\n\
                  )";
    assert_eq!(
        run(source),
        "load: <test>:3:11: no overload of `INNER _` admits this argument:\n  Number, which may \
         not satisfy :(EXPR #(INNER _ :Elt) -> Elt)"
    );
}

#[test]
fn several_always_candidates_one_rigid_are_ranked_at_the_call() {
    let source = "EXPR #(INNER y :Number) -> Str = #(\"outer\")\n\
                  EXPR FOR ALL #{Elt: Number} #(OUTER x :Elt) -> (Elt | Str) = #(\n  \
                  EXPR #(INNER y :Elt) -> Str = #(\"inner\")\n  \
                  INNER x\n\
                  )";
    assert_eq!(last_in(source, "OUTER"), "kept always always");
    let refused = run(&format!("{source}\nPRINT (OUTER 1)"));
    assert!(
        refused.starts_with("load: <test>:4:3: ambiguous call of `INNER _`: 2 overloads admit (")
            && refused.ends_with(") and none ranks first\n  in (OUTER 1) at <test>:6:7"),
        "{refused}"
    );
}

#[test]
fn a_generic_return_is_read_through_its_group_s_intervals() {
    loaded(
        "MODULE lib = ((LET id = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))) \
         (LET n = (id {x = 1})))",
        |program| assert_eq!(binder(program, module_body(program, "lib"), "n"), "Number"),
    );
    let only = "EXPR FOR ALL #[Elt] #(ONLY x :Elt) -> Elt = #(x)\n";
    let one = format!("{only}LET o = (ONLY 1)");
    assert_eq!(top(&one, "o"), "Number");
    loaded(&one, |program| {
        assert_eq!(let_narrowing(program, program.shape(), "o"), "selected");
    });
    loaded(&format!("{only}LET t = ((ONLY 1) + 1)"), |program| {
        assert_eq!(let_narrowing(program, program.shape(), "t"), "selected");
    });
    assert_eq!(
        run(&format!("{only}PRINT ((ONLY 1) + \"a\")")),
        "load: <test>:2:7: no overload of `_ + _` admits these arguments:\n  Str, which can never \
         satisfy Number"
    );
    let handler = "EXPR FOR ALL #[Elt] #(HANDLER f :(FN :{x :Elt} -> Null)) -> \
                   :(FN :{x :Elt} -> Null) = #(f)\n\
                   LET g = (FN :{x :Number} -> Null = #(null))\n\
                   LET h = (HANDLER g)";
    assert_eq!(top(handler, "h"), ":(FN :{x :Number} -> Null)");
}

#[test]
fn an_exact_argument_over_a_lexical_variable_is_no_solve_of_the_call_s_own() {
    let source = "EXPR FOR ALL #[Elt] #(TWO f :(FN :{} -> :(LIST OF Elt)) THEN y :Number) -> Str = \
                  #(\"generic\")\n\
                  EXPR #(TWO f :(FN :{} -> :(LIST OF Never)) THEN y :Number) -> Str = #(\"any\")\n\
                  EXPR FOR ALL #{Ll: :(LIST OF Number)} #(OUTER xs :Ll AND ys :Ll) -> Str = #(\n  \
                  LET g = (FN :{} -> Ll = #(xs))\n  \
                  TWO g THEN 1\n\
                  )\n\
                  PRINT (OUTER [1] AND [2])\n\
                  PRINT (OUTER [] AND [])";
    assert_eq!(run(source), "generic\nany");
    let by_name = "MODULE lib = (\
                   (LET h = (FN FOR ALL #[Elt] :{f :(FN :{} -> :(LIST OF Elt))} -> \
                   :(FN :{x :Elt} -> Null) = #(FN :{x :Elt} -> Null = #(null)))) \
                   (EXPR FOR ALL #{Ll: :(LIST OF Number)} #(OUTER xs :Ll AND ys :Ll) -> Null = #(\n  \
                   LET g = (FN :{} -> Ll = #(xs))\n  \
                   LET k = (h {f = g})\n  \
                   (PRINT k)\n  \
                   null\n\
                   )) \
                   (OUTER [1] AND [2]) \
                   (OUTER [] AND []))";
    assert_eq!(
        run(by_name),
        ":(FN :{x :Number} -> Null)\n:(FN :{x :Never} -> Null)",
        "a call by name solves its group from the carried types"
    );
}

#[test]
fn two_arguments_at_one_parameter_bind_the_join_of_their_types() {
    let flat = "EXPR FOR ALL #[Elt] #(FLAT rows :(LIST OF (LIST OF Elt))) -> :(LIST OF Elt) = #(\n  \
                PRINT Elt\n  \
                []\n\
                )\n";
    assert_eq!(
        run(&format!("{flat}PRINT (FLAT [[\"a\"], [1]])")),
        ":(Number | Str)\n[]"
    );
    assert_eq!(
        top(&format!("{flat}LET r = (FLAT [[\"a\"], [1]])"), "r"),
        ":(LIST OF :(Number | Str))"
    );
}

#[test]
fn two_arguments_reaching_one_parameter_from_above_bind_the_meet_of_their_types() {
    let first = "EXPR FOR ALL #[Elt] #(FIRST fs :(LIST OF (FN :{x :Elt} -> Null))) -> \
                 :(FN :{x :Elt} -> Null) = #(FN :{x :Elt} -> Null = #(null))\n";
    let apart = format!(
        "{first}LET f = (FN :{{x :Number}} -> Null = #(null))\n\
         LET g = (FN :{{x :Str}} -> Null = #(null))\n"
    );
    assert_eq!(
        top(&format!("{apart}LET h = (FIRST [f, g])"), "h"),
        ":(FN :{x :Never} -> Null)"
    );
    assert_eq!(
        run(&format!("{apart}PRINT (FIRST [f, g])")),
        ":(FN :{x :Never} -> Null)"
    );
    let overlapping = format!(
        "{first}LET f = (FN :{{x :(Number | Str)}} -> Null = #(null))\n\
         LET g = (FN :{{x :(Number | Bool)}} -> Null = #(null))\n"
    );
    assert_eq!(
        top(&format!("{overlapping}LET h = (FIRST [f, g])"), "h"),
        ":(FN :{x :Number} -> Null)"
    );
    assert_eq!(
        run(&format!("{overlapping}PRINT (FIRST [f, g])")),
        ":(FN :{x :Number} -> Null)"
    );
}

/// `kaa`, over `group`, taking `u` of `slot` and returning its group's solution, called by keyword
/// and by name over `value`: both outputs, which must agree.
fn solved(group: &str, slot: &str, value: &str) -> String {
    let kaa = format!(
        "LET kaa = FN EXPR FOR ALL {group} #(KAA u :{slot}) -> :(LIST OF Type) = #([Elt, Key])\n"
    );
    let keyworded = run(&format!("{kaa}PRINT (KAA {value})"));
    let by_name = run(&format!("{kaa}PRINT (kaa {{u = {value}}})"));
    assert_eq!(
        keyworded, by_name,
        "a call is one call however it is spelled"
    );
    keyworded
}

/// Two members of one union neither of which is more specific both keep what they contribute
/// where one argument admits both, so the union declares and no answer turns on its member order.
#[test]
fn a_union_whose_members_tie_binds_every_member() {
    for slot in ["(Key | Elt)", "(Elt | Key)"] {
        assert_eq!(solved("#[Elt Key]", slot, "1"), "[Number, Number]");
    }
    for slot in ["(:{a :Elt} | :{b :Key})", "(:{b :Key} | :{a :Elt})"] {
        assert_eq!(
            solved("#[Elt Key]", slot, "{a = 1, b = \"s\"}"),
            "[Number, Str]"
        );
        // A variable nothing reaches takes its bound.
        assert_eq!(solved("#[Elt Key]", slot, "{a = 1}"), "[Number, Any]");
    }
    assert_eq!(
        run(
            "MODULE m = (LET f = (FN FOR ALL #[Elt Key] :{u :(Elt | Key)} -> :(Elt | Key) = #(u)))\n\
             PRINT \"loaded\""
        ),
        "loaded"
    );
    // The cost: an argument both members admit binds both, so a call whose other slot bound one
    // of them below the argument is refused, though binding the other alone would admit it.
    let refused = run(
        "EXPR FOR ALL #[Elt Key] #(TWO u :(Elt | Key) AND f :(FN :{x :Key} -> Null)) -> Str = #(\"ok\")\n\
         LET g = (FN :{x :Str} -> Null = #(null))\n\
         PRINT (TWO 1 AND g)",
    );
    assert!(
        refused.starts_with("load: <test>:3:7: ")
            && refused.contains("no overload of `TWO _ AND _`"),
        "{refused}"
    );
    // A variant whose payload holds a tie declares, and a construction binds both parameters.
    assert_eq!(
        run(
            "UNION (Elt Key -> Pair) = #{Either: :(Elt | Key), Nope: Null}\n\
             PRINT (Pair.Either 1)"
        ),
        ":(Either {Elt = Number, Key = Number})(1)"
    );
}

/// A carried union at a contravariant position bounds the variable by every member it lies under,
/// so the solve reads no member order, by keyword and by name alike.
#[test]
fn a_carried_union_under_a_parameter_solves_alike_in_either_order() {
    for (a, b) in [
        ("(LIST OF Apple)", "(LIST OF Pear)"),
        ("(LIST OF Number)", "(LIST OF Str)"),
        ("(LIST OF Bool)", "(LIST OF Str)"),
    ] {
        for union in [format!("({a} | {b})"), format!("({b} | {a})")] {
            let source = format!(
                "NEWTYPE (Number -> Apple)\n\
                 NEWTYPE (Number -> Pear)\n\
                 LET kaa = FN EXPR FOR ALL #[Elt] #(KAA f :(FN :{{x :(LIST OF Elt)}} -> Null)) -> Type = #(Elt)\n\
                 LET g = (FN :{{x :{union}}} -> Null = #(null))\n\
                 PRINT (KAA g)\n\
                 PRINT (kaa {{f = g}})"
            );
            assert_eq!(run(&source), "Never\nNever", "{union}");
        }
    }
}

/// A union inside a pin is solved from both sides, and every member keeps what it contributes, so
/// both variables solve to the pinned point whichever order the union is written in.
#[test]
fn a_union_inside_a_pin_solves_every_member() {
    for union in ["(Elt | Key)", "(Key | Elt)"] {
        let holder = "SIG Holder FOR ALL #[Item] = #[(VAL v :Item)]\n";
        let ff = format!(
            "{holder}EXPR FOR ALL #[Elt Key] #(FF f :(FN :{{x :(Holder WITH {{Item = {union}}})}} -> Null)) -> :(LIST OF Type) = #([Elt, Key])\n\
             LET g = (FN :{{x :(Holder WITH {{Item = Number}})}} -> Null = #(null))\n\
             PRINT (FF g)"
        );
        assert_eq!(run(&ff), "[Number, Number]", "{union}");
        let gg = format!(
            "{holder}EXPR FOR ALL #[Elt Key] #(GG h :(Holder WITH {{Item = {union}}})) -> :(LIST OF Type) = #([Elt, Key])\n\
             MODULE hm = ((LET v = 1))\n\
             PRINT (GG (hm :! (Holder WITH {{Item = Number}})))"
        );
        assert_eq!(run(&gg), "[Number, Number]", "{union}");
    }
}

/// A quantified type too wide for a stored solve refuses the load at its declaration: an expression
/// shape of 64 slots, a function type of 64 parameters, a `FOR ALL` group of 64 names. One less
/// loads.
#[test]
fn a_quantified_type_too_wide_for_a_stored_solve_refuses_its_declaration() {
    let wide = |count: usize| {
        let slots = (0..count)
            .map(|at| format!("a{at} :Elt"))
            .collect::<Vec<_>>();
        run(&format!(
            "EXPR FOR ALL #[Elt] #(WIDE {}) -> Number = #(1)
PRINT \"loaded\"",
            slots.join(" ")
        ))
    };
    let refused = wide(64);
    assert!(
        refused.starts_with("load: <test>:1:") && refused.contains("has 64 slots"),
        "{refused}"
    );
    assert_eq!(wide(63), "loaded");
    let function = |count: usize| {
        let params = (0..count)
            .map(|at| format!("a{at} :Elt"))
            .collect::<Vec<_>>();
        run(&format!(
            "MODULE m = (LET f = (FN FOR ALL #[Elt] :{{{}}} -> Number = #(1)))
PRINT \"loaded\"",
            params.join(", ")
        ))
    };
    let refused = function(64);
    assert!(refused.contains("has 64 parameters"), "{refused}");
    assert_eq!(function(63), "loaded");
    let group = |count: usize| {
        let names = (0..count).map(|at| format!("Elt{at}x")).collect::<Vec<_>>();
        run(&format!(
            "EXPR FOR ALL #[{}] #(WIDE x :Elt0x) -> Number = #(1)
PRINT \"loaded\"",
            names.join(" ")
        ))
    };
    let refused = group(64);
    assert!(refused.contains("has 64 `FOR ALL` names"), "{refused}");
    assert_eq!(group(63), "loaded");
}

#[test]
fn a_union_member_more_specific_than_another_is_tried_first() {
    assert_eq!(
        solved("#{Elt: Number, Key: Any}", "(Elt | Key)", "1"),
        "[Number, Any]",
        "the narrower bound is the more specific"
    );
    assert_eq!(
        solved("#{Key: Any, Elt: Number}", "(Elt | Key)", "1"),
        "[Number, Any]"
    );
    assert_eq!(
        solved("#[Elt Key]", "(Elt | (LIST OF Key))", "[1]"),
        "[Any, Number]",
        "a list of a variable is more specific than a bare one"
    );
}

#[test]
fn members_no_argument_admits_both_of_or_taken_whole_do_not_tie() {
    assert_eq!(
        solved("#{Elt: Number, Key: Str}", "(Elt | Key)", "\"s\""),
        "[Number, Str]"
    );
    assert_eq!(
        solved(
            "#[Elt Key]",
            "(FN :{x :(Elt | Key)} -> Null)",
            "(FN :{x :(Number | Str)} -> Null = #(null))"
        ),
        "[:(Number | Str), :(Number | Str)]",
        "a parameter's own parameter takes its union whole"
    );
}

/// Run `source`, counting the candidates its calls admitted and the solutions they read off the
/// load's points.
fn solving(source: &str) -> (String, usize, usize) {
    use crate::dispatch::select::{ADMITTED, POINTED};
    ADMITTED.with(|admitted| admitted.set(0));
    POINTED.with(|pointed| pointed.set(0));
    let printed = run(source);
    (
        printed,
        ADMITTED.with(std::cell::Cell::get),
        POINTED.with(std::cell::Cell::get),
    )
}

#[test]
fn a_call_by_name_of_a_quantified_callee_solves_its_group_once_in_its_frame() {
    // The caller solves nothing: `f`'s frame admits the record once at its entry, per call.
    use crate::program::ADMITTED_BY_NAME;
    let source = "MODULE lib = (LET f = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)))\n";
    for (calls, printed) in [(1, "1"), (2, "1\ns")] {
        let program = ["PRINT (lib.f {x = 1})\n", "PRINT (lib.f {x = \"s\"})\n"][..calls].concat();
        ADMITTED_BY_NAME.with(|admitted| admitted.set(0));
        assert_eq!(run(&format!("{source}{program}")), printed);
        assert_eq!(ADMITTED_BY_NAME.with(std::cell::Cell::get), calls);
    }
}

#[test]
fn a_selected_candidates_group_is_solved_once_at_the_load() {
    // `ONLY 1` solves `Elt` to `Number` at the load; `ONLY r.v`, whose argument the load knows
    // only as `Any`, solves it to the type the argument carries. Neither call admits.
    let only = "EXPR FOR ALL #[Elt] #(ONLY x :Elt) -> Elt = #(x)\n\
                LET r = ({v = 1} :! :{v :Any})\n";
    for call in ["ONLY 1", "ONLY r.v"] {
        let (printed, admitted, pointed) = solving(&format!("{only}PRINT ({call})"));
        assert_eq!(printed, "1", "{call}");
        assert_eq!((admitted, pointed), (0, 1), "{call}");
    }
}

#[test]
fn a_bare_slot_after_the_class_fixing_its_variable_points_nothing() {
    // Ranked `#(KAA 2 AND 1)`, `y` solves `Elt` first: `{x = "s"}` reaches it through the union's
    // `Elt`, so `x` only admits against `:{x :Str}`, a closed point, never the type its argument
    // carries.
    let kaa = "EXPR #(KAA 2 AND 1)\n\
               EXPR FOR ALL #[Elt] #(KAA x :Elt AND y :(Elt | Number)) -> Type = #(Elt)\n\
               LET g = (FN :{p :(:{x :Str, y :Number}), q :(:{x :Str})} -> Type = #(KAA p AND q))\n\
               PRINT (g {p = {x = \"t\", y = 1}, q = {x = \"s\"}})";
    assert_eq!(solving(kaa), (":{x :Str}".to_string(), 0, 1));
    // Where `{x = "s"}` lies under the union's `:{}` instead, `y` leaves `Elt` unreached, and
    // `x`'s class solves it.
    let unreached = "EXPR #(KAA 2 AND 1)\n\
                     EXPR FOR ALL #[Elt] #(KAA x :Elt AND y :(Elt | :{})) -> Type = #(Elt)\n\
                     LET g = (FN :{p :(:{}), q :(:{x :Str})} -> Type = #(KAA p AND q))\n\
                     PRINT (g {p = {}, q = {x = \"s\"}})";
    assert_eq!(solving(unreached), (":{}".to_string(), 0, 1));
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig {
        cases: crate::tests::case_share(1, 4),
        ..proptest::prelude::ProptestConfig::default()
    })]

    /// The load's points are the call's solution: wherever a call reads its group's solution off
    /// them, admitting the candidate over its arguments solves to the same, which every such call
    /// checks.
    #[test]
    fn recorded_points_solve_as_admission_does(program in super::generate::dispatched()) {
        let rendered = program.render();
        let _ = run(&rendered.source);
    }
}

#[test]
fn an_instance_type_is_read_and_never_instantiated_at_the_run() {
    // `lib.pick` is wanted at `Number` where `f` is bound, and at `Str` where it is handed to
    // `APPLY`: the load records each instance's type beside its solution, and the run reads it.
    use crate::knot::INSTANTIATED;
    let source = "MODULE lib = (LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)))\n\
                  LET f :(FN :{x :Number} -> Number) = lib.pick\n\
                  EXPR #(APPLY g :(FN :{x :Str} -> Str)) -> Str = #(g {x = \"s\"})\n\
                  PRINT (f {x = 1})\nPRINT (APPLY lib.pick)";
    INSTANTIATED.with(|count| count.set(0));
    assert_eq!(run(source), "1\ns");
    assert_eq!(INSTANTIATED.with(std::cell::Cell::get), 0);
}

/// A solve over an argument typed by a list-bounded lexical variable contributes the variable's
/// element, a solve each run reproduces: the call is exactly that element, and a use over it is
/// selected at load.
#[test]
fn a_solve_over_a_list_bounded_variable_reads_its_element() {
    let source = "EXPR #(NEED n :Number) -> Number = #(n)\n\
                  EXPR FOR ALL #[Elem] #(FIRST xs :(LIST OF Elem)) -> Elem = \
                  #(MATCH (xs 0) UNDER Result WITH #{Ok: (it), Error: (FIRST xs)})\n\
                  EXPR FOR ALL #{Ll: :(LIST OF Number)} #(HEAD xs :Ll) -> Number = #(\n  \
                  LET y = (FIRST xs)\n  LET n = (NEED (FIRST xs))\n  y\n)";
    loaded(source, |program| {
        let head = expressed(program, program.shape(), "HEAD");
        assert_eq!(binder(program, head, "y"), "(ELEMENT OF Ll)");
        assert_eq!(let_narrowing(program, head, "n"), "selected");
    });
    assert_eq!(run(&format!("{source}\nPRINT (HEAD [4])")), "4");
}
