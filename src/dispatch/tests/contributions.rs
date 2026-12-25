//! Calls solved from their arguments' static types: each argument at a slot its class solves from
//! contributes the upper end of its static type, or its erased type where that is `Any`, read
//! where the call runs through type captures where it names a lexical variable. A solve over one
//! is judged as the call's own where a run reproduces it.

use crate::scope::ShapeKind;

use super::ascription::ends;
use super::generic::{expressed, last_in};
use super::run;
use super::statics::{body, loaded};

/// `PAIR` returns the type it solved `Elt` to; `USE` calls it over two parameters declared
/// `Number | Str`.
const PAIR: &str = "EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Type = #(Elt)\n\
                    EXPR #(USE a :(Number | Str) AND b :(Number | Str)) -> Type = #(PAIR a WITH b)\n";

#[test]
fn a_declared_argument_solves_its_slot_from_its_static_type() {
    assert_eq!(
        run(&format!(
            "{PAIR}PRINT (USE 1 AND \"x\")\nPRINT (USE 1 AND 2)"
        )),
        ":(Number | Str)\n:(Number | Str)"
    );
    assert_eq!(last_in(PAIR, "USE"), "selected");
}

/// An `EVAL` declares its result at a type the load reads: `Any` erases what the code returns, so
/// no result is declared at it.
#[test]
fn an_eval_result_declared_any_refuses_the_load() {
    assert_eq!(
        run(
            "EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Type = #(Elt)\n\
             EXPR #(USE a :(Number | Str) AND q :Code) -> Type = #(\n  \
             LET e = (EVAL q -> Any)\n  \
             PAIR a WITH e\n\
             )\n\
             PRINT (USE 1 AND #(\"s\"))"
        ),
        "load: <test>:3:22: Any erases what it holds, so no `EVAL` result is declared at it; \
         declare the type the code returns"
    );
}

#[test]
fn a_static_type_that_cannot_fit_its_solving_slot_refuses_the_load() {
    let first = "EXPR FOR ALL #[Elt] #(FIRST xs :(LIST OF Elt)) -> Number = #(1)\n\
                 EXPR #(USE m :((LIST OF Number) | Null)) -> Number = #(FIRST m)";
    let refused = run(first);
    assert!(
        refused.starts_with("load:") && refused.contains("no overload of `FIRST _`"),
        "{refused}"
    );
    let only = "EXPR FOR ALL #{Elt: Number} #(ONLY x :Elt) -> Elt = #(x)\n\
                EXPR #(USE a :(Number | Str)) -> Number = #(ONLY a)";
    assert!(run(only).starts_with("load:"), "{}", run(only));
}

/// `BOTH` calls `PAIR` over its own parameters, typed by its `Outer`; `WIDE` calls `BOTH` over two
/// parameters declared `Number | Str`.
fn both(body: &str) -> String {
    format!(
        "EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Type = #(Elt)\n\
         EXPR FOR ALL #[Outer] #(BOTH a :Outer AND b :Outer) -> Type = #(\n{body}\n)\n\
         EXPR #(WIDE p :(Number | Str) AND q :(Number | Str)) -> Type = #(BOTH p AND q)\n\
         PRINT (WIDE 1 AND \"x\")"
    )
}

#[test]
fn a_contribution_over_a_lexical_variable_is_read_where_the_call_runs() {
    assert_eq!(run(&both("  PAIR a WITH b")), ":(Number | Str)");
}

#[test]
fn a_nested_callable_reads_a_contributed_variable_through_a_type_capture() {
    assert_eq!(
        run(&both(
            "  LET go = (FN :{} -> Type = #(PAIR a WITH b))\n  go {}"
        )),
        ":(Number | Str)"
    );
    assert_eq!(
        run(&both(
            "  LET go = (FN :{} -> Type = #((FN :{} -> Type = #(PAIR a WITH b)) {}))\n  go {}"
        )),
        ":(Number | Str)",
        "a callable between the call and the variable's home passes the capture on"
    );
}

#[test]
fn a_block_between_the_call_and_the_variables_home_is_a_hop() {
    let source = "EXPR FOR ALL #[Elt] #(ONLY v :Elt) -> Elt = #(v)\n\
                  EXPR FOR ALL #{Outer: Number} #(MID x :Outer) -> Bool = #(0 < (ONLY x) < 3)\n\
                  PRINT (MID 1)";
    loaded(source, |program| {
        let mid = expressed(program, program.shape(), "MID");
        assert!(
            mid.nested_shapes()
                .iter()
                .any(|(_, nested)| nested.kind() == ShapeKind::Block),
            "the run's shared operand is hoisted into a block"
        );
    });
    assert_eq!(run(source), "true");
}

#[test]
fn a_closure_captures_a_type_only_where_a_call_in_it_contributes_it() {
    let make = |inner: &str, ret: &str| {
        format!(
            "EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Type = #(Elt)\n\
             EXPR FOR ALL #{{Outer: :(Number | Str)}} \
             #(MAKE a :Outer AND b :Outer) -> :(FN :{{}} -> {ret}) = \
             #(FN :{{}} -> {ret} = #({inner}))\n\
             EXPR #(WIDE p :(Number | Str) AND q :(Number | Str)) -> Bool = \
             #((MAKE p AND q) == (MAKE 1 AND 1))\n\
             PRINT (WIDE 1 AND 1)"
        )
    };
    assert_eq!(run(&make("PAIR a WITH b", "Type")), "false");
    assert_eq!(run(&make("a", ":(Number | Str)")), "true");
}

/// A closure's layout carries every enclosing type name bound when its birth runs — `Elt` and
/// `Key`, bound at `OUTER`'s entry, though `f` reads only `x` — and not `Later`, bound after it
/// (ruling 37). Its content composes none of them: no call in it contributes one.
#[test]
fn a_closure_carries_every_enclosing_type_name_bound_at_its_birth() {
    use crate::scope::{Coordinate, Target};
    use crate::symbols::{BinderSymbol, TypeSymbol};
    let source = "EXPR FOR ALL #[Elt Key] #(OUTER x :Elt AND k :Key) -> :(FN :{} -> Elt) = #(\n  \
                  LET f = (FN :{} -> Elt = #(x))\n  \
                  NEWTYPE Later = :{v :Elt}\n  \
                  f\n)";
    loaded(source, |program| {
        let facts = program.facts();
        let (_, outer) = (program.shape().nested_shapes().iter())
            .find(|(_, nested)| nested.kind() == ShapeKind::Callable)
            .expect("`OUTER`'s body");
        let (_, f) = (outer.nested_shapes().iter())
            .find(|(_, nested)| nested.kind() == ShapeKind::Callable)
            .expect("`f`'s body");
        let local = |name: &str| {
            let name = TypeSymbol::declared(name, program.symbols()).expect("a Type token");
            let (slot, _) = (outer.slot(BinderSymbol::Type(name))).expect("a type binder");
            Coordinate::Activation {
                hops: 0,
                target: Target::Local(slot),
            }
        };
        let mut carried = facts.type_captures(f).to_vec();
        // `x` is captured as the binder whose carried type `f`'s types name.
        let x = BinderSymbol::Value(
            crate::symbols::ValueSymbol::declared("x", program.symbols()).expect("a value token"),
        );
        let (x, _) = (outer.slot(x)).expect("a value binder");
        let x = Coordinate::Activation {
            hops: 0,
            target: Target::Local(x),
        };
        let mut expected = [x, local("Elt"), local("Key")]
            .map(crate::scope::CaptureRead::At)
            .to_vec();
        carried.sort_by_key(|coordinate| format!("{coordinate:?}"));
        expected.sort_by_key(|coordinate| format!("{coordinate:?}"));
        assert_eq!(carried, expected);
        assert!(facts.contract(f).iter().all(|composes| !composes));
    });
}

/// `pair` is called by name; `USE` calls it over two parameters declared `Number | Str`.
fn by_name(ret: &str, body: &str, call: &str, result: &str) -> String {
    format!(
        "LET pair = FN EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> {ret} = #({body})\n\
         LET use = FN EXPR #(USE a :(Number | Str) AND b :(Number | Str)) -> {result} = #(\n  \
         LET called = ({call})\n  \
         called\n\
         )\n"
    )
}

#[test]
fn a_call_by_name_solves_its_group_from_its_argument_records_static_type() {
    let source = by_name("Type", "Elt", "pair {x = a, y = b}", "Type");
    assert_eq!(
        run(&format!("{source}PRINT (USE 1 AND 2)")),
        ":(Number | Str)"
    );
    let bound = by_name("Type", "Elt", "pair r", "Type")
        .replace("  LET called", "  LET r = {x = a, y = b}\n  LET called");
    assert_eq!(
        run(&format!("{bound}PRINT (USE 1 AND 2)")),
        ":(Number | Str)",
        "a record bound to a name contributes its fields as a literal does"
    );
}

#[test]
fn a_call_by_name_solved_at_load_is_exactly_its_return() {
    let source = by_name(
        ":(LIST OF Elt)",
        "[x, y]",
        "pair {x = a, y = b}",
        ":(LIST OF :(Number | Str))",
    );
    loaded(&source, |program| {
        let used = body(program, program.shape(), "use");
        let list = ":(LIST OF :(Number | Str))".to_string();
        assert_eq!(ends(program, used, "called"), (list.clone(), list));
    });
}

#[test]
fn a_call_by_name_whose_closed_solve_fails_refuses_the_load() {
    let source = "LET only = FN EXPR FOR ALL #{Elt: Number} #(ONLY x :Elt) -> Elt = #(x)\n\
                  EXPR #(USE a :(Number | Str)) -> Number = #(only {x = a})";
    let refused = run(source);
    assert!(
        refused.starts_with("load:") && refused.contains("which may not satisfy the parameters"),
        "{refused}"
    );
}

#[test]
fn a_call_by_name_reads_a_rigid_contribution_where_it_runs() {
    let source = "LET pair = FN EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Type = #(Elt)\n\
                  EXPR FOR ALL #[Outer] #(BOTH a :Outer AND b :Outer) -> Type = \
                  #(pair {x = a, y = b})\n\
                  EXPR #(WIDE p :(Number | Str) AND q :(Number | Str)) -> Type = #(BOTH p AND q)\n\
                  PRINT (WIDE 1 AND 2)";
    assert_eq!(run(source), ":(Number | Str)");
}

/// `b`'s static type is `Outer`, which the load admits at `LIST OF Elt` through its bound; the call
/// solves from what `Outer` is bound to, as a keyworded call would, not from `b`'s carried list.
#[test]
fn a_call_by_name_solves_from_a_rigid_field_the_load_admits_through_its_bound() {
    let source = "LET first = FN EXPR FOR ALL #[Elt] #(FIRST y :(LIST OF Elt)) -> Type = #(Elt)\n\
                  EXPR FOR ALL #{Outer: :((LIST OF Number) | (LIST OF Str))} \
                  #(ONE b :Outer) -> Type = #(first {y = b})\n\
                  EXPR #(WIDE q :((LIST OF Number) | (LIST OF Str))) -> Type = #(ONE q)\n\
                  PRINT (WIDE [1])";
    assert_eq!(run(source), ":(Number | Str)");
}

/// `which`'s one slot never lies above `x`'s lower end, `LIST OF Any`: called by keyword or by
/// name, no call admits.
#[test]
fn a_call_by_name_whose_argument_never_fits_below_refuses_the_load_as_its_keyword_does() {
    let which = |call: &str| {
        run(&format!(
            "LET which = FN EXPR #(WHICH x :(LIST OF Number)) -> Str = #(\"w\")\n\
             EXPR #(USE x :(LIST OF Any)) -> Str = #({call})"
        ))
    };
    let by_name = which("which {x = x}");
    assert!(
        by_name.starts_with("load:") && by_name.contains("which can never satisfy the parameters"),
        "{by_name}"
    );
    assert!(which("WHICH x").starts_with("load:"));
}

/// `f`'s parameter record is laid onto its slots end by end: `g`'s declared return makes its value
/// exactly that type, so one returned at `Any` shows no field, whatever `g` builds.
#[test]
fn a_call_by_name_reads_its_argument_at_both_ends() {
    let f = "LET f = (FN :{x :Number, y :Str} -> Str = #(y))\n";
    let returning = |ret: &str| {
        run(&format!(
            "{f}LET call = (FN :{{g :(FN :{{}} -> {ret})}} -> Str = #(f (g {{}})))\n\
             PRINT (call {{g = (FN :{{}} -> :{{x :Number, y :Str}} = #({{x = 1, y = \"s\"}}))}})"
        ))
    };
    assert_eq!(returning(":{x :Number, y :Str}"), "s");
    let erased = returning("Any");
    assert!(
        erased.starts_with("load:")
            && erased.contains("this argument is Any, which can never satisfy the parameters"),
        "{erased}"
    );
    let exact = run(&format!(
        "{f}LET call = (FN :{{g :(FN :{{}} -> :{{y :Str}})}} -> Str = #(f (g {{}})))"
    ));
    assert!(
        exact.contains("this argument is :{y :Str}, which can never satisfy"),
        "{exact}"
    );
    let refused = |source: &str| {
        let refused = run(source);
        assert!(
            refused.starts_with("load:")
                && refused.contains("which can never satisfy the parameters"),
            "{refused}"
        );
    };
    refused(
        "LET f = (FN :{x :Number} -> Number = #(x))\n\
         EXPR FOR ALL #[Elt] #(USE e :Elt) -> Number = #(f {x = 1, z = e})",
    );
    refused(&format!("{f}EXPR #(USE r :{{y :Str}}) -> Str = #(f r)"));
}

#[test]
fn a_call_by_name_one_of_whose_fields_never_arrives_never_returns() {
    let source = "EXPR #(DIE) -> Never = #(DIE)\n\
                  LET f = (FN :{x :Str} -> Str = #(x))\n\
                  LET use = FN EXPR #(USE) -> Never = #(\n  \
                  LET called = (f {x = (DIE)})\n  \
                  called\n\
                  )\n";
    loaded(source, |program| {
        let used = body(program, program.shape(), "use");
        let never = "Never".to_string();
        assert_eq!(ends(program, used, "called"), (never.clone(), never));
    });
    assert_eq!(run(&format!("{source}PRINT \"loaded\"")), "loaded");
}

#[test]
fn a_call_by_name_of_an_exact_callee_is_exactly_its_return() {
    let source = "LET f = (FN :{x :Number} -> :{r :Number} = #({r = x}))\n\
                  LET use = FN EXPR #(USE a :Number) -> :{r :Number} = #(\n  \
                  LET called = (f {x = a})\n  \
                  called\n\
                  )\n";
    loaded(source, |program| {
        let used = body(program, program.shape(), "use");
        let record = ":{r :Number}".to_string();
        assert_eq!(ends(program, used, "called"), (record.clone(), record));
    });
}

/// `WRAP`, binding `Outer` at each call, over a parameter `m` of `declared`, returning `ret` from
/// `body`; then `calls`.
fn wrap(declared: &str, ret: &str, body: &str, calls: &str) -> String {
    format!("EXPR FOR ALL #[Outer] #(WRAP m :{declared}) -> {ret} = #(\n  {body}\n)\n{calls}")
}

/// `PUT`'s one class is exact: `Elt` fails at a concrete verdict, `Number` against `Str`, which
/// every binding of `Outer` reproduces, so no call admits.
#[test]
fn a_reproducible_solve_that_fails_over_a_lexical_variable_refuses_the_load() {
    let source = format!(
        "EXPR #(PUT 1 WITH 1 AT 1)\n\
         EXPR FOR ALL #[Elt Key] \
         #(PUT x :Elt WITH f :(FN :{{v :Elt}} -> Null) AT k :(LIST OF Key)) -> Str = #(\"put\")\n\
         LET h = (FN :{{v :Str}} -> Null = #(null))\n{}",
        wrap(
            "(LIST OF Outer)",
            "Str",
            "PUT 1 WITH h AT m",
            "PRINT (WRAP [1])"
        )
    );
    assert_eq!(
        run(&source),
        "load: <test>:4:60: no overload of `PUT _ WITH _ AT _` admits these arguments:\n  \
         (Number, :(FN :{v :Str} -> Null), :(LIST OF Outer)), which can never satisfy \
         :(EXPR FOR ALL #[Elt Key] #(PUT 1 :Elt WITH 1 :(FN :{v :Elt} -> Null) AT 1 :(LIST OF Key)) \
         -> Str)"
    );
}

/// The solve over `LIST OF Outer` is reproducible, so `BOTH` admits every call and is selected.
#[test]
fn a_reproducible_solve_over_a_lexical_variable_admits_every_call() {
    let source = format!(
        "EXPR #(BOTH 1 WITH 1)\n\
         EXPR FOR ALL #[Elt] #(BOTH x :(LIST OF Elt) WITH y :(LIST OF Elt)) -> Type = #(Elt)\n{}",
        wrap(
            "(LIST OF Outer)",
            "Type",
            "BOTH m WITH m",
            "PRINT (WRAP [1])"
        )
    );
    assert_eq!(last_in(&source, "WRAP"), "selected");
    assert_eq!(run(&source), "Number");
}

/// `y` reads `Elt` at its greatest instance, `Outer`: `m` lies under it at every binding, and `"s"`
/// only where `Outer` holds `Str`, so the load refuses it, called or not.
#[test]
fn a_later_slot_reads_an_earlier_lexical_solution_at_its_ends() {
    let source = |call: &str| {
        format!(
            "EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Str = #(\"paired\")\n{}",
            wrap("Outer", "Str", call, "PRINT (WRAP \"s\")")
        )
    };
    assert_eq!(run(&source("PAIR m WITH m")), "paired");
    assert_eq!(
        run(&source("PAIR m WITH \"s\"")),
        "load: <test>:2:50: no overload of `PAIR _ WITH _` admits these arguments:\n  \
         (Outer, Str), which may not satisfy \
         :(EXPR FOR ALL #[Elt] #(PAIR _ :Elt WITH _ :Elt) -> Str)"
    );
}

#[test]
fn a_call_by_name_over_a_lexical_variable_is_judged_by_a_reproducible_solve() {
    let first = "LET first = FN EXPR FOR ALL #[Elt] #(FIRST y :(LIST OF Elt)) -> Type = #(Elt)\n";
    let refused = run(&format!(
        "{first}{}",
        wrap(
            "((LIST OF Outer) | Null)",
            "Type",
            "first {y = m}",
            "PRINT (WRAP null)"
        )
    ));
    assert_eq!(
        refused,
        "load: <test>:2:70: this argument is :{y :((LIST OF Outer) | Null)}, which may not \
         satisfy the parameters of :(FN FOR ALL #[Elt] :{y :(LIST OF Elt)} -> Type)"
    );
    let same =
        "LET same = FN EXPR FOR ALL #[Elt] #(SAME y :(LIST OF Elt)) -> :(LIST OF Elt) = #(y)\n";
    let source = format!(
        "{same}{}",
        wrap(
            "(LIST OF Outer)",
            ":(LIST OF Outer)",
            "LET called = (same {y = m})\n  called",
            "PRINT (WRAP [1])"
        )
    );
    loaded(&source, |program| {
        let wrap = expressed(program, program.shape(), "WRAP");
        let list = ":(LIST OF Outer)".to_string();
        assert_eq!(ends(program, wrap, "called"), (list.clone(), list));
    });
    assert_eq!(run(&source), "[1]");
}

#[test]
fn a_member_a_binding_closes_to_any_contributes_any() {
    // `m.held` contributes `m`'s `Elt` to `BOX`, which the load reads as a lexical variable and
    // `(ints :| (Hold WITH {Elt = Any}))` closes to `Any`: there `m.held` is opaque, held at exactly
    // `Any`, so `BOX` builds a list of `Any` and `TELL` takes its `other` overload, as a load
    // would where it read `m.held` at `Any`.
    let source = "SIG Hold FOR ALL #[Elt] = #[(VAL held :Elt)]\n\
                  MODULE ints = ((LET held = 1))\n\
                  EXPR FOR ALL #[Elt] #(BOX x :Elt) -> (LIST OF Elt) = #([x])\n\
                  EXPR #(TELL r :(LIST OF Number)) -> Str = #(\"nums\")\n\
                  EXPR #(TELL r :(LIST OF Any)) -> Str = #(\"other\")\n\
                  LET show = (FN :{m :Hold} -> Str = #(TELL (BOX m.held)))\n\
                  LET g = (FN :{n :Hold} -> Str = #(show {m = n}))\n\
                  PRINT (g {n = ints})\n\
                  PRINT (g {n = (ints :| (Hold WITH {Elt = Any}))})\n\
                  PRINT (show {m = (ints :| (Hold WITH {Elt = Any}))})\n";
    assert_eq!(run(source), "nums\nother\nother");
}

/// A `MATCH` over a parameter declared at a `FOR ALL` name takes a type a question over the
/// parameter's type decides, which a solve reads at its ends: `s0` contributes `Number | Str` to
/// `ID`, so `Tee` admits the `1` the run passes.
///
/// ```text
/// EXPR FOR ALL #[Tee] #(ID y :Tee) -> Tee = #(y)
/// EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> :(Number | Str) = #(
///   LET s0 = (MATCH x WITH #{:Number: (1), _: ("s")})
///   LET t0 = (ID s0)
///   LET n :(Number | Str) = t0
///   n
/// )
/// PRINT (SUBJECT 5)
/// ```
#[test]
fn a_match_over_a_for_all_name_contributes_every_arm() {
    let source = "EXPR FOR ALL #[Tee] #(ID y :Tee) -> Tee = #(y)\n\
                  EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> :(Number | Str) = #(\n  \
                  LET s0 = (MATCH x WITH #{:Number: (1), _: (\"s\")})\n  \
                  LET t0 = (ID s0)\n  \
                  LET n :(Number | Str) = t0\n  \
                  n\n)\n\
                  PRINT (SUBJECT 5)";
    assert_eq!(run(source), "1");
}

/// A declared union's member the load drops because the carried record, read from above, does
/// not fit it may admit at a binding of the `:Type` parameter `Outer`, so the choice is stored whole
/// for the run.
#[test]
fn a_member_dropped_over_a_lexical_variable_is_chosen_where_the_call_runs() {
    let source = r#"EXPR FOR ALL #[Elt] #(PICK x :(:{v :Elt, n :Number} | (LIST OF Elt))) -> Str = #("picked")
EXPR #(WRAP a :Outer AT Outer :Type) -> Str = #(
  PICK {v = "s", n = a}
)
PRINT (WRAP 1 AT Number)"#;
    assert_eq!(run(source), "picked");
}

/// The same choice beside a free member: each binding of `Outer` solves the stored choice again,
/// so the load's debug re-solve agrees with the run's at `Number` and at `Str`.
#[test]
fn a_member_dropped_beside_a_free_member_is_chosen_at_each_binding() {
    let source = r#"EXPR FOR ALL #{Elt: :(Number | Str), Key: Any} #(PICK x :(:{v :Elt, n :Number} | Key)) -> :(LIST OF Elt) = #([])
EXPR #(WRAP a :Outer AT Outer :Type) -> Str = #(
  LET picked = (PICK {v = "s", n = a})
  "wrapped"
)
PRINT (WRAP 1 AT Number)
PRINT (WRAP "x" AT Str)"#;
    assert_eq!(run(source), "wrapped\nwrapped");
}

/// What loading `source` poses and lays: each question a unit record poses, by kind and the types
/// it reads, and the rule of each derived name the base layer lays over one.
fn posed_and_laid(source: &str) -> (Vec<String>, Vec<String>) {
    use crate::scope::{DerivedTerm, Question};
    use crate::type_lattice::display_name;
    super::under::opened(source, |door| {
        let show = |ty: crate::type_lattice::DeclaredType<crate::type_lattice::Parametric>| {
            display_name(ty, door.types, door.symbols()).to_string()
        };
        let load = door.load();
        let posed = (load.own_units())
            .flat_map(|(_, (facts, _))| facts.posed.iter())
            .map(|posed| match posed.question {
                Question::Fits { a, b } => format!("Fits {} {}", show(a.ty), show(b)),
                Question::Defined { rule, .. } => format!("Defined {rule:?}"),
                other => format!("{:?}", other.kind()),
            })
            .collect();
        let laid = (load.base_layer().derived().names().iter())
            .map(|name| match name.term {
                DerivedTerm::Output { rule, operands, .. } => {
                    let operands: Vec<String> = operands.iter().map(|each| show(*each)).collect();
                    format!("{rule:?} {}", operands.join(" "))
                }
                _ => "decided".to_owned(),
            })
            .collect();
        (posed, laid)
    })
}

/// How many runs of a stored solve's closed rule loading and running `source` makes.
fn stored_runs(source: &str) -> usize {
    crate::scope::STORED_RUNS.with(|runs| runs.set(0));
    let _ = run(source);
    crate::scope::STORED_RUNS.with(std::cell::Cell::get)
}

/// `ONLY`'s one condition: `Elt`'s join `Outer` fits its bound `Number`. `Outer` is a `:Type`
/// parameter, so each binding of it decides the condition.
const ONLY: &str = "EXPR FOR ALL #{Elt: Number} #(ONLY x :Elt) -> Elt = #(x)
EXPR #(WRAP a :Outer AT Outer :Type) -> Outer = #(
  LET got = (ONLY a)
  got
)
";

/// `ONLY a` asks whether `Outer` fits `Number`, and on yes types `Elt`, so `got`, as `Outer`: the
/// load lays no stored solve, so a run makes none of a stored solve's rules.
#[test]
fn a_solve_resting_on_a_condition_asks_it_and_is_written_over_names() {
    let source = format!("{ONLY}PRINT (WRAP 5 AT Number)");
    assert_eq!(run(&source), "5");
    let (posed, laid) = posed_and_laid(&source);
    assert!(posed.contains(&"Fits Outer Number".to_owned()), "{posed:?}");
    assert!(
        !posed.iter().any(|posed| posed.starts_with("Defined")),
        "{posed:?}"
    );
    assert!(
        !laid.iter().any(|laid| laid.starts_with("Judged")),
        "{laid:?}"
    );
    // Where `Outer` fits `Number`, `Elt` is `Outer`; where it does not, the bound, which no call
    // reaches, since the candidate is refused there.
    loaded(&source, |program| {
        let wrap = super::under::subject(program.shape());
        let (_, upper) = ends(program, wrap, "got");
        assert!(upper.contains("(ONE OF Number, Outer)"), "{upper}");
    });
    assert_eq!(stored_runs(&source), 0);
}

/// A solve read through a bound is still stored whole: a run solves it again.
#[test]
fn a_piece_read_through_a_bound_is_solved_again_where_the_call_runs() {
    let source = r#"EXPR FOR ALL #[Elt] #(RESULT f :(FN :{x :Number} -> Elt)) -> Str = #("result")
EXPR FOR ALL #{Outer: :(FN :{x :Number} -> Number)} #(WRAP g :Outer) -> Str = #(
  RESULT g
)
LET double = (FN :{x :Number} -> Number = #(x * 2))
PRINT (WRAP double)"#;
    assert_eq!(run(source), "result");
    assert!(stored_runs(source) >= 1);
}

/// A binding where the condition fails is refused where the load sees it.
#[test]
fn a_call_where_a_condition_fails_is_refused_at_the_load() {
    assert_eq!(
        run(&format!("{ONLY}PRINT (WRAP \"s\" AT Str)")),
        "load: <test>:3:13: no overload of `ONLY _` admits this argument:\n  \
         Str, which can never satisfy :(EXPR FOR ALL #{Elt: Number} #(ONLY _ :Elt) -> Elt)\n  \
         in (WRAP \"s\" AT Str) at <test>:6:7"
    );
}

/// `BOTH` meets `Outer` with `Number` for `Elt`: a derived name over both, which each binding
/// meets.
#[test]
fn a_meet_over_a_name_is_its_derived_name() {
    let source = r#"EXPR #(BOTH 1 AND 1)
EXPR FOR ALL #[Elt] #(BOTH f :(FN :{x :Elt} -> Null) AND g :(FN :{x :Elt} -> Null)) -> Str = #(PRINT Elt)
EXPR #(WRAP h :(FN :{x :Outer} -> Null) AT Outer :Type) -> Str = #(
  LET k = (FN :{x :Number} -> Null = #(null))
  BOTH h AND k
)
LET n = (FN :{x :Number} -> Null = #(null))
LET s = (FN :{x :Str} -> Null = #(null))
LET u = (FN :{x :(Number | Str)} -> Null = #(null))
WRAP n AT Number
WRAP s AT Str
WRAP u AT :(Number | Str)"#;
    assert_eq!(run(source), "Number\nNever\nNumber");
    let (_, laid) = posed_and_laid(source);
    assert!(
        laid.iter()
            .any(|laid| laid == "Meet Outer Number" || laid == "Meet Number Outer"),
        "{laid:?}"
    );
    assert!(
        !laid.iter().any(|laid| laid.starts_with("Judged")),
        "{laid:?}"
    );
}

/// With each slot in a class of its own, `Elt` is solved from `h` alone: one contravariant
/// contribution, `Outer`, under the bound `Any`, which is `Outer` at every binding.
#[test]
fn a_meet_answered_by_an_operand_under_the_others_is_that_operand() {
    let source = r#"EXPR FOR ALL #[Elt] #(BOTH f :(FN :{x :Elt} -> Null) AND g :(FN :{x :Elt} -> Null)) -> Str = #(PRINT Elt)
EXPR FOR ALL #{Outer: Number} #(WRAP h :(FN :{x :Outer} -> Null)) -> Str = #(
  LET k = (FN :{x :Number} -> Null = #(null))
  BOTH h AND k
)
LET n = (FN :{x :Number} -> Null = #(null))
WRAP n"#;
    assert_eq!(run(source), "Number");
    let (_, laid) = posed_and_laid(source);
    assert!(
        !laid
            .iter()
            .any(|laid| laid.starts_with("Judged") || laid.starts_with("Meet")),
        "{laid:?}"
    );
}

/// `APPLY`'s one class solves `Elt` from `h` and `"s"`: `Str` must fit `Outer`, which `Number`
/// bounds, so no binding solves it and the load refuses.
#[test]
fn a_check_the_ends_refute_refuses_the_load() {
    let source = r#"EXPR #(APPLY 1 TO 1)
EXPR FOR ALL #[Elt] #(APPLY f :(FN :{x :Elt} -> Null) TO y :Elt) -> Str = #("applied")
EXPR FOR ALL #{Outer: Number} #(WRAP h :(FN :{x :Outer} -> Null)) -> Str = #(
  APPLY h TO "s"
)
PRINT "loaded""#;
    assert_eq!(
        run(source),
        "load: <test>:3:77: no overload of `APPLY _ TO _` admits these arguments:\n  \
         (:(FN :{x :Outer} -> Null), Str), which can never satisfy \
         :(EXPR FOR ALL #[Elt] #(APPLY 1 :(FN :{x :Elt} -> Null) TO 1 :Elt) -> Str)"
    );
}

/// No instance of `#{Elt: Number}` lies under `(Str | Outer)`: `Str` lies outside `Number`.
#[test]
fn an_instance_the_ends_refute_refuses_the_load() {
    let source = r#"EXPR FOR ALL #[Outer] #(WRAP a :Outer) -> Str = #(
  LET pick :(FN :{x :(Str | Outer)} -> (Str | Outer)) = (FN FOR ALL #{Elt: Number} :{x :Elt} -> Elt = #(x))
  "wrapped"
)
PRINT "loaded""#;
    assert_eq!(
        run(source),
        "load: <test>:2:3: :(FN FOR ALL #{Elt: Number} :{x :Elt} -> Elt) has no instance under \
         :(FN :{x :Str} -> Any)"
    );
}

/// `pick`'s instance rests on `Outer` fitting `Number`: the load asks that, and a binding where
/// it fails is refused.
#[test]
fn an_instance_resting_on_a_condition_asks_it() {
    let source = r#"EXPR #(WRAP a :Outer AT Outer :Type) -> Str = #(
  LET pick :(FN :{x :Outer} -> Outer) = (FN FOR ALL #{Elt: Number} :{x :Elt} -> Elt = #(x))
  "wrapped"
)
PRINT (WRAP 1 AT Number)"#;
    assert_eq!(run(source), "wrapped");
    let (posed, _) = posed_and_laid(source);
    assert!(posed.contains(&"Fits Outer Number".to_owned()), "{posed:?}");
    assert!(
        !posed.iter().any(|posed| posed.starts_with("Defined")),
        "{posed:?}"
    );
    assert_eq!(
        run(&format!("{source}\nPRINT (WRAP \"s\" AT Str)")),
        "load: <test>:2:3: :(FN FOR ALL #{Elt: Number} :{x :Elt} -> Elt) has no instance under \
         :(FN :{x :Str} -> Str)\n  in (WRAP \"s\" AT Str) at <test>:6:7"
    );
}

/// A family's construction over the `:Type` parameter `Outer` fails a fit during admission, which is
/// no condition: the construction faults where a run's payload does not fit.
#[test]
fn a_construction_failing_a_fit_over_a_name_refuses_the_call() {
    let source = r#"UNION (Elem -> Pairing) = #{Both: :{v :Elem, n :Number}, None: Null}
EXPR #(WRAP a :Outer AT Outer :Type) -> Str = #(
  LET built = (Pairing.Both {v = "s", n = a})
  "wrapped"
)
PRINT (WRAP 1 AT Number)
PRINT (WRAP "x" AT Str)"#;
    assert_eq!(
        run(source),
        "load: <test>:3:15: Both cannot be solved against :{v :Str n :Str}\n  \
         in (WRAP \"x\" AT Str) at <test>:7:7"
    );
}

/// A fit that fails during admission is stored whole and runs, and a later class checking a
/// variable an earlier class answers on a condition loads, and refuses the call whose binding
/// breaks that check. `Outer` is a `:Type` parameter, so its binding decides both.
#[test]
fn a_solve_stored_whole_keeps_its_answers() {
    let take = r#"EXPR FOR ALL #[Elt] #(TAKE r :{v :Elt, n :Number}) -> Str = #("taken")
EXPR #(WRAP a :Outer AT Outer :Type) -> Str = #(
  TAKE {v = "s", n = a}
)
PRINT (WRAP 1 AT Number)"#;
    assert_eq!(run(take), "taken");
    let applied = r#"EXPR #(APPLY 1 TO 1 THEN 2)
EXPR FOR ALL #[Elt] #(APPLY f :(FN :{x :Elt} -> Null) TO y :Elt THEN z :Elt) -> Str = #("applied")
EXPR #(WRAP h :(FN :{x :Outer} -> Null) AT Outer :Type) -> Str = #(
  APPLY h TO 1 THEN "s"
)
"#;
    assert_eq!(run(&format!("{applied}PRINT \"loaded\"")), "loaded");
    let called = run(&format!(
        "{applied}LET n = (FN :{{x :Number}} -> Null = #(null))\nWRAP n AT Number"
    ));
    assert!(
        called.starts_with("load: ") && called.contains("in (WRAP n AT Number)"),
        "{called}"
    );
}

/// `PAIR`'s first class solves `Elt` on the condition that the `:Type` parameter `Outer` fits
/// `Number`; its second solves `Key` from a slot typed at `Elt` too, so a binding solves `Key`
/// again: `Key` is downstream, judged again where the call runs, while `Elt` is written over names.
#[test]
fn a_later_class_solving_from_a_conditional_variable_is_judged_again() {
    use crate::elaborate::judge::{STORED_WHOLE, WHY};
    let source = r#"EXPR FOR ALL #{Elt: Number, Key: Any} #(PAIR x :Elt WITH p :{a :Elt, b :Key}) -> Key = #(p.b)
EXPR #(WRAP a :Outer AT Outer :Type) -> Str = #(
  PAIR a WITH {a = 1, b = "k"}
)
PRINT (WRAP 5 AT Number)"#;
    STORED_WHOLE.with(|table| table.set([[0; WHY]; 4]));
    assert_eq!(run(source), "k");
    let [call, ..] = STORED_WHOLE.with(std::cell::Cell::get);
    assert!(call[0] >= 1 && call[8] == call[0], "{call:?}");
    let (posed, laid) = posed_and_laid(source);
    assert!(posed.contains(&"Fits Outer Number".to_owned()), "{posed:?}");
    assert!(
        laid.iter().any(|laid| laid.starts_with("Judged")),
        "{laid:?}"
    );
}
