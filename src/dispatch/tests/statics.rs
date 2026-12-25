//! Static types and static selection: what the load pass types each value expression and binder
//! as, how it narrows a keyworded use's candidates, and what it refuses.

use crate::memory::Bump;
use crate::parse::ExpressionPart;
use crate::program::{CellSubstrate, Program};
use crate::scope::{BodyShape, Narrowing, ShapeKind, Slot, Static, Summary};
use crate::symbols::TypeSymbol;
use crate::type_lattice::{
    DeclaredType, Interval, KType, Parametric, TypeNode, Verdict, display_name, outranks,
};

use super::{Koan, output, run};
use crate::values::BuildBudget;
use crate::values::tests::reading;

/// Load `source` under dispatch and hand `inspect` its program, or the load's refusal.
pub(in crate::dispatch) fn loaded<R>(source: &str, inspect: impl FnOnce(&Program<'_>) -> R) -> R {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .unwrap_or_else(|error| panic!("the program loads: {error}"));
    substrate.with(|running| inspect(running.program()))
}

/// The slot of the value binder `name` in `shape`.
pub(super) fn slot(program: &Program<'_>, shape: &BodyShape<'_>, name: &str) -> Slot {
    (0..shape.slots())
        .map(|index| Slot(index as u32))
        .find(|slot| {
            program
                .symbols()
                .display(shape.slot_name(*slot).symbol())
                .to_string()
                == name
        })
        .unwrap_or_else(|| panic!("`{name}` is bound here"))
}

/// The static type of the binder `name` in `shape`, rendered: its upper end, or a quantified
/// callable's scheme.
pub(super) fn binder(program: &Program<'_>, shape: &BodyShape<'_>, name: &str) -> String {
    let typed = (program.facts())
        .binder_type(
            &program.tiers().resting(),
            shape,
            slot(program, shape, name),
        )
        .expect("the load typed the shape");
    let rendered = match typed {
        crate::scope::Holding::Type(interval) => DeclaredType::Type(interval.upper),
        crate::scope::Holding::Scheme(scheme, _) => DeclaredType::Scheme(scheme),
    };
    display_name(
        rendered,
        &reading(program.tiers(), &Bump::new()),
        program.symbols(),
    )
    .to_string()
}

/// The static type of the binder `name` in `shape`, which binds no quantified callable.
pub(super) fn interval(program: &Program<'_>, shape: &BodyShape<'_>, name: &str) -> Interval {
    (program.facts())
        .binder_type(
            &program.tiers().resting(),
            shape,
            slot(program, shape, name),
        )
        .expect("the load typed the shape")
        .as_type()
        .expect("the binder binds no quantified callable")
}

/// `typed`'s ends, rendered `[lower, upper]`, or the one type where they meet.
pub(super) fn ends(program: &Program<'_>, typed: Interval) -> String {
    let bump = Bump::new();
    let types = reading(program.tiers(), &bump);
    let show = |end| display_name(end, &types, program.symbols()).to_string();
    match typed.lower == typed.upper {
        true => show(typed.upper),
        false => format!("[{}, {}]", show(typed.lower), show(typed.upper)),
    }
}

/// The static type of the top-level binder `name` of `source`, rendered.
pub(super) fn top(source: &str, name: &str) -> String {
    loaded(source, |program| binder(program, program.shape(), name))
}

/// The lexical variable at `level` named `name`, bounded by `bound`.
pub(super) fn lexical(program: &Program<'_>, level: usize, name: &str, bound: KType) -> Parametric {
    let name = TypeSymbol::declared(name, program.symbols()).expect("a Type token");
    reading(program.tiers(), &Bump::new()).lexical(level, name, bound)
}

/// The upper end of the static type of the binder `name` in `shape`.
pub(super) fn upper(program: &Program<'_>, shape: &BodyShape<'_>, name: &str) -> Parametric {
    interval(program, shape, name).upper
}

/// The body the binder `name` in `shape` births.
pub(super) fn body<'graph>(
    program: &Program<'graph>,
    shape: &'graph BodyShape<'graph>,
    name: &str,
) -> &'graph BodyShape<'graph> {
    shape
        .births(slot(program, shape, name))
        .expect("the binder births a body")
}

/// The body of the top-level `MODULE` binder `name`.
pub(super) fn module_body<'graph>(
    program: &Program<'graph>,
    name: &str,
) -> &'graph BodyShape<'graph> {
    body(program, program.shape(), name)
}

/// The narrowing of the keyworded use `LET name = <use>` in the top level of `source`.
pub(super) fn narrowing(source: &str, name: &str) -> String {
    loaded(source, |program| {
        let_narrowing(program, program.shape(), name)
    })
}

/// The narrowing of the keyworded use `LET name = <use>` in `shape`.
pub(super) fn let_narrowing(program: &Program<'_>, shape: &BodyShape<'_>, name: &str) -> String {
    let Some(ExpressionPart::Expression(node)) = shape.rhs(slot(program, shape, name)) else {
        panic!("`{name}` is bound to a node");
    };
    rendered(
        (program.facts())
            .use_statics(
                &program.tiers().resting(),
                &crate::memory::Bump::new(),
                shape,
                shape.site_of_node(node),
            )
            .narrowing,
    )
}

/// A narrowing, rendered: `full`, `selected`, or `kept` followed by each kept candidate's verdict.
pub(super) fn rendered(narrowing: Narrowing<'_>) -> String {
    match narrowing {
        Narrowing::Full => "full".to_string(),
        Narrowing::Kept(kept) => {
            kept.entries
                .iter()
                .fold("kept".to_string(), |text, (_, verdict)| {
                    text + match verdict {
                        Verdict::Always => " always",
                        Verdict::Maybe => " maybe",
                        Verdict::Never => " never",
                    }
                })
        }
        Narrowing::Selected(_) => "selected".to_string(),
    }
}

#[test]
fn a_literal_container_or_quote_has_its_own_type() {
    assert_eq!(top("LET n = 1", "n"), "Number");
    assert_eq!(top("LET s = \"a\"", "s"), "Str");
    assert_eq!(
        top("LET xs = [1, \"a\"]", "xs"),
        ":(LIST OF :(Number | Str))"
    );
    assert_eq!(top("LET e = []", "e"), ":(LIST OF Never)");
    assert_eq!(
        top("LET r = {x = 1, y = \"a\"}", "r"),
        ":{x :Number y :Str}"
    );
    assert_eq!(top("LET t = :(LIST OF Number)", "t"), "ProperType");
    assert_eq!(
        top("LET q = #(PRINT \\y)", "q"),
        ":(Expression NEEDING #[y])"
    );
}

#[test]
fn a_call_has_its_callee_s_return() {
    assert_eq!(
        top("LET f = (FN :{x :Number} -> Str = #(\"a\"))", "f"),
        ":(FN :{x :Number} -> Str)"
    );
    assert_eq!(top("LET a = (1 + 2)", "a"), "Number");
    assert_eq!(top("LET p = (PRINT \"x\")", "p"), "Str");
    assert_eq!(
        top(
            "LET f = (FN :{x :Number} -> Str = #(\"a\"))\nLET b = (f {x = 1})",
            "b"
        ),
        "Str"
    );
    assert_eq!(
        top(
            "EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])\nLET w = (WRAP 1)",
            "w"
        ),
        ":(LIST OF Number)",
        "a quantified callee's return is read through its group's intervals"
    );
}

#[test]
fn a_construction_has_the_identity_it_builds() {
    assert_eq!(
        top("NEWTYPE Meters = Number\nLET m = (Meters 3)", "m"),
        "Meters"
    );
    assert_eq!(
        top("NEWTYPE (Type -> Boxed)\nLET b = (Boxed 7)", "b"),
        ":(Boxed {Type = Number})"
    );
}

#[test]
fn a_parameter_is_read_at_its_declared_type() {
    loaded(
        "LET f = (FN :{x :Number} -> Number = #(\n  LET y = x\n  y\n))",
        |program| {
            let f = body(program, program.shape(), "f");
            assert_eq!(binder(program, f, "x"), "Number");
            assert_eq!(binder(program, f, "y"), "Number");
        },
    );
    loaded(
        "MODULE lib = (LET f = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(\n  LET y = x\n  y\n)))",
        |program| {
            let f = body(program, module_body(program, "lib"), "f");
            assert_eq!(
                upper(program, f, "y"),
                lexical(program, 0, "Elt", KType::ANY),
                "a `FOR ALL` parameter is its group's lexical variable"
            );
        },
    );
}

/// A value the run retypes by its fit at a binder — a parameter, an annotated `LET`, a `LET`
/// binding a `:!` whole — is exactly its signature pinned at the paths through that binder, so a
/// member read through it, a call solving a pin over its own variable and a path written through
/// the binder all read one path.
#[test]
fn a_value_retyped_by_its_fit_is_pinned_at_its_paths() {
    let source = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                  EXPR FOR ALL #[Cr] #(ECHO elem :(Counter WITH {Carrier = Cr})) -> Cr = \
                  #(elem.zero)\n\
                  MODULE ints = ((LET zero = 0))\n\
                  LET outer = (FN :{h :Counter, b :{g :Counter}} -> Number = #(\n  \
                  LET g = b.g\n  LET z = h.zero\n  LET k = (ECHO h)\n  \
                  LET a :Counter = g\n  LET az = a.zero\n  LET ak = (ECHO a)\n  \
                  LET m = (g :! Counter)\n  LET mz = m.zero\n  LET mk = (ECHO m)\n  \
                  LET mw :(m.Carrier) = mz\n  \
                  1\n))\n\
                  PRINT (outer {h = ints, b = {g = ints}})";
    assert_eq!(run(source), "1");
    loaded(source, |program| {
        let outer = body(program, program.shape(), "outer");
        let bump = Bump::new();
        let types = reading(program.tiers(), &bump);
        for name in ["h", "a", "m"] {
            let typed = interval(program, outer, name);
            assert_eq!(typed.lower, typed.upper, "`{name}` is exact");
            let TypeNode::SignatureApply { pins, .. } = types.node(typed.upper) else {
                panic!("`{name}` is an application");
            };
            assert!(
                (pins.iter()).all(|(_, pin)| matches!(types.node(pin), TypeNode::Path { .. })),
                "`{name}` pins its carrier to its path"
            );
        }
        // A member read at a path variable is at most it: the run's carried type decides.
        let z = interval(program, outer, "z");
        assert_ne!(z.lower, z.upper, "`h.zero` is at most its path");
        for names in [&["z", "k"][..], &["az", "ak"], &["mz", "mk", "mw"]] {
            let uppers: Vec<_> = (names.iter())
                .map(|name| upper(program, outer, name))
                .collect();
            assert!(
                uppers.iter().all(|at| *at == uppers[0]),
                "{names:?} read one path"
            );
        }
    });
}

#[test]
fn a_capture_keeps_its_type_along_the_chain() {
    loaded(
        "MODULE lib = (LET f = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(\n  \
         LET g = (FN :{} -> Elt = #(\n    LET y = x\n    y\n  ))\n  \
         MODULE inner OVER #[x, Elt] = (LET h = (FN FOR ALL #[Tee] :{t :Tee} -> Elt = #(\n    LET z = x\n    z\n  )))\n  \
         x\n)))",
        |program| {
            let f = body(program, module_body(program, "lib"), "f");
            let variable = lexical(program, 0, "Elt", KType::ANY);
            let g = body(program, f, "g");
            assert_eq!(upper(program, g, "y"), variable);
            let h = body(program, body(program, f, "inner"), "h");
            assert_eq!(upper(program, h, "z"), variable);
        },
    );
}

/// Two overloads of `AREA`, one over each shape, and a callee that returns either.
const AREAS: &str = "NEWTYPE Circle = :{r :Number}\n\
                     NEWTYPE Square = :{s :Number}\n\
                     EXPR #(AREA c :Circle) -> Number = #(1)\n\
                     EXPR #(AREA s :Square) -> Str = #(\"square\")\n\
                     EXPR #(EITHER) -> (Circle | Square) = #(Circle {r = 1})\n";

/// The static type of each value part of `shape`'s statements the load typed, in program order.
pub(super) fn typed_parts(program: &Program<'_>, shape: &BodyShape<'_>) -> Vec<Interval> {
    let mut typed = Vec::new();
    for statement in shape.body() {
        crate::scope::each_part(statement, |part| {
            typed.extend(program.facts().value_type(
                &program.tiers().resting(),
                shape,
                shape.site(part),
            ));
        });
    }
    typed
}

#[test]
fn a_cyclic_binding_and_a_quote_s_hole_are_typed() {
    loaded(
        "LET f = (FN :{} -> :(LIST OF :(FN :{} -> Any)) = #(a))\nLET a = [f]",
        |program| {
            let shape = program.shape();
            assert_eq!(
                binder(program, shape, "f"),
                ":(FN :{} -> :(LIST OF :(FN :{} -> Any)))"
            );
            assert_eq!(
                binder(program, shape, "a"),
                ":(LIST OF :(FN :{} -> :(LIST OF :(FN :{} -> Any))))"
            );
        },
    );
    loaded("LET q = #(PRINT y)", |program| {
        let (_, code) = program.shape().nested_shapes()[0];
        let parts = typed_parts(program, code);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].lower, parts[0].upper, "a hole is one name");
        let bump = Bump::new();
        let types = reading(program.tiers(), &bump);
        let TypeNode::Derived { lower, bound, .. } = types.node(parts[0].upper) else {
            panic!("a hole is a name its code's entry binds");
        };
        assert_eq!((lower, bound), (KType::NEVER, KType::ANY));
        let printed = (program.facts())
            .statement_type(&program.tiers().resting(), code, 0)
            .expect("the code's statement is typed");
        assert_eq!(
            display_name(printed.upper, &types, program.symbols()).to_string(),
            "(ONE OF Str, Never)",
            "`PRINT`'s hole holds nothing, so the builtin alone answers, where what fills it arrives"
        );
    });
}

#[test]
fn a_use_with_one_admitting_candidate_selects_it() {
    let source = format!("{AREAS}LET a = (AREA (Circle {{r = 1}}))");
    assert_eq!(narrowing(&source, "a"), "selected");
    assert_eq!(top(&source, "a"), "Number");
    assert_eq!(run(&format!("{source}\nPRINT a")), "1");
}

/// A union overload takes every shape and `Circle`'s only some, so the use loads, and which runs is
/// each binding's.
#[test]
fn a_use_several_candidates_may_admit_joins_their_returns() {
    let source = "NEWTYPE Circle = :{r :Number}\n\
                  NEWTYPE Square = :{s :Number}\n\
                  EXPR #(AREA c :Circle) -> Number = #(1)\n\
                  EXPR #(AREA s :(Circle | Square)) -> Str = #(\"shape\")\n\
                  EXPR FOR ALL #{Elt: :(Circle | Square)} #(WRAP x :Elt) -> :(Number | Str) = #(\n  \
                  LET a = (AREA x)\n  a\n)\n";
    loaded(source, |program| {
        let wrap = super::generic::expressed(program, program.shape(), "WRAP");
        // Candidates are listed last declared first.
        assert_eq!(let_narrowing(program, wrap, "a"), "kept always maybe");
        let joined = binder(program, wrap, "a");
        assert!(
            joined.contains("Number") && joined.contains("Str"),
            "{joined}"
        );
    });
    assert_eq!(
        run(&format!(
            "{source}PRINT (WRAP (Circle {{r = 1}}))\nPRINT (WRAP (Square {{s = 1}}))"
        )),
        "1\nshape"
    );
    assert_eq!(
        run(&format!("{AREAS}LET a = (AREA (EITHER))")),
        "load: <test>:6:9: no overload of `AREA _` admits this argument:\n  \
         :(Circle | Square), which may not satisfy Square\n  \
         :(Circle | Square), which may not satisfy Circle",
        "an overload at each member takes no union whole"
    );
}

/// The overload at `Bool` alone can take none of what `EITHER` returns.
#[test]
fn a_candidate_that_can_never_admit_is_dropped() {
    let source = "EXPR #(PICK x :(Number | Str)) -> Str = #(\"either\")\n\
                  EXPR #(PICK x :Bool) -> Str = #(\"bool\")\n\
                  EXPR #(EITHER) -> (Number | Str) = #(1)\n\
                  LET a = (PICK (EITHER))";
    assert_eq!(narrowing(source, "a"), "selected");
    assert_eq!(run(&format!("{source}\nPRINT a")), "either");
}

/// `GO` hands `NEEDS` what `PICK` returns at `x`: at most a list of numbers, strings or booleans,
/// at least a list of numbers, under which no list of strings lies.
const NO_BINDING_NEEDS: &str = "\
EXPR #(NEEDS xs :(LIST OF Str)) -> Str = #(\"strings\")
EXPR #(PICK n :Number) -> :(LIST OF :(Number | Str)) = #([1 \"a\"])
EXPR #(PICK s :(Number | Str)) -> :(LIST OF :(Number | Bool)) = #([1 true])
EXPR FOR ALL #{Elt: :(Number | Str)} #(GO x :Elt) -> Str = #(NEEDS (PICK x))
";

#[test]
fn a_check_no_binding_passes_refuses_at_the_definition() {
    let refused = "load: <test>:4:61: no overload of `NEEDS _` admits this argument:\n  at least \
                   :(LIST OF Number), which can never satisfy :(LIST OF Str)";
    let called = format!(
        "{NO_BINDING_NEEDS}\
         EXPR #(OUTER code :Block) -> Str = #(GO (EVAL code -> :(Number | Str)))\n\
         PRINT \"start\"\n\
         PRINT (OUTER #(1))"
    );
    assert_eq!(run(&called), refused);
    assert_eq!(
        run(&format!("{NO_BINDING_NEEDS}PRINT \"start\"")),
        refused,
        "with no call of `GO`"
    );
}

#[test]
fn a_use_no_candidate_can_admit_refuses_the_load() {
    assert_eq!(
        run("PRINT (\"a\" + 1)"),
        "load: <test>:1:7: no overload of `_ + _` admits these arguments:\n  Str, which can never \
         satisfy Number"
    );
    assert_eq!(
        run("EXPR #(NEVER CALLED) -> Str = #(\n  PRINT (\"a\" + 1)\n)"),
        "load: <test>:2:9: no overload of `_ + _` admits these arguments:\n  Str, which can never \
         satisfy Number",
        "inside a body no call reaches"
    );
    assert_eq!(
        run("EXPR FOR ALL #{Elt: Str} #(PLUS x :Elt) -> Number = #(x + 1)"),
        "load: <test>:1:54: no overload of `_ + _` admits these arguments:\n  Elt, which can never \
         satisfy Number",
        "a rigid variable is judged through its bound"
    );
    assert_eq!(
        run("EXPR FOR ALL #[Elt] #(PLUS x :Elt) -> Number = #(x + 1)\nPRINT (PLUS 1)"),
        "load: <test>:1:49: no overload of `_ + _` admits these arguments:\n  (Elt, Number), which \
         may not satisfy (Number, Number)",
        "some binding fails it"
    );
    assert_eq!(
        run("EXPR FOR ALL #{Elt: Number} #(PLUS x :Elt) -> Number = #(x + 1)\nPRINT (PLUS 1)"),
        "2"
    );
}

#[test]
fn a_refusal_in_a_quote_s_code_is_reported_by_its_eval() {
    assert_eq!(
        run("LET q = #(PRINT $(\"a\" + 1))\nPRINT \"loaded\"\nEVAL q -> Str"),
        "loaded\nerror: <test>:1:18: no overload of `_ + _` admits these arguments:\n  Str, which \
         can never satisfy Number"
    );
}

/// A callable whose body never arrives: its one call is itself.
const DIE: &str = "EXPR #(DIE) -> Never = #(DIE)\n";

#[test]
fn an_argument_that_never_arrives_narrows_nothing() {
    assert_eq!(
        run(&format!(
            "{DIE}EXPR #(USE) -> Number = #((DIE) + 1)\nPRINT \"loaded\""
        )),
        "loaded"
    );
}

#[test]
fn a_body_that_can_never_meet_its_return_refuses_the_load() {
    assert_eq!(
        run("EXPR #(BAD) -> Str = #(1)"),
        "load: <test>:1:23: this body returns Number, which can never satisfy its declared \
         return Str"
    );
    assert_eq!(run("EXPR #(OK) -> (Number | Str) = #(1)\nPRINT (OK)"), "1");
    assert_eq!(
        run(
            "LET r = ({v = 1} :! :{v :(Number | Str)})\nEXPR #(LATE) -> Str = #(r.v)\nPRINT \"loaded\""
        ),
        "load: <test>:2:24: this body returns :(Number | Str), which may not satisfy its declared \
         return Str"
    );
    assert_eq!(
        run(
            "MODULE lib = ((LET id = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))) (PRINT (id {x = 1})))"
        ),
        "1"
    );
    assert_eq!(
        run("MODULE lib = (LET no = (FN FOR ALL #{Elt: Str} :{x :Elt} -> Elt = #(1)))"),
        "load: <test>:1:68: this body returns Number, which can never satisfy its declared \
         return Elt"
    );
    assert_eq!(
        run(&format!(
            "{DIE}EXPR #(ON) -> Str = #(DIE)\nPRINT \"loaded\""
        )),
        "loaded",
        "a body that never arrives is not checked"
    );
    assert_eq!(
        run("LET r = ({v = 1} :! :{v :(Number | Str)})\nEXPR #(DIE) -> Never = #(r.v)"),
        "load: <test>:2:25: this body returns :(Number | Str), which can never satisfy its declared return \
         Never",
        "a declared `Never` is met only by a body that never arrives"
    );
    assert_eq!(
        run("LET q = #((EXPR #(BAD) -> Str = #(1)) (PRINT 2))\nPRINT \"loaded\"\nEVAL q -> Str"),
        "loaded\nerror: <test>:1:34: this body returns Number, which can never satisfy its \
         declared return Str"
    );
}

#[test]
fn an_eval_whose_code_can_never_meet_its_return_refuses_the_load() {
    assert_eq!(
        run("LET q = #(\"a\")\nEVAL q -> Number"),
        "load: <test>:2:1: this `EVAL`'s code returns Str, which can never satisfy its declared \
         return Number"
    );
    assert_eq!(
        run("EVAL #(\"a\") -> Number"),
        "load: <test>:1:1: this `EVAL`'s code returns Str, which can never satisfy its declared \
         return Number"
    );
    assert_eq!(run("LET q = #(1)\nPRINT (EVAL q -> (Number | Str))"), "1");
    assert_eq!(
        run(&format!(
            "{DIE}LET q = #($(DIE))\nEXPR #(USE) -> Str = #(EVAL q -> Str)\nPRINT \"loaded\""
        )),
        "loaded",
        "code that never arrives is not checked"
    );
}

#[test]
fn a_quantified_candidate_is_selected_when_it_always_admits() {
    let only = "EXPR FOR ALL #[Elt] #(ONLY x :Elt) -> Elt = #(x)\nLET o = (ONLY 1)";
    assert_eq!(narrowing(only, "o"), "selected");
    let source = "EXPR #(EITHER) -> :(Number | Str) = #(1)\n\
                  EXPR FOR ALL #[Elt] #(BOTH x :Elt AND y :Elt) -> Str = #(\"both\")\n\
                  LET b = (BOTH \"s\" AND (EITHER))";
    assert_eq!(
        run(source),
        "load: <test>:3:9: no overload of `BOTH _ AND _` admits these arguments:\n  \
         (Str, :(Number | Str)), which may not satisfy \
         :(EXPR FOR ALL #[Elt] #(BOTH _ :Elt AND _ :Elt) -> Str)",
        "its `y` may miss the solve"
    );
}

/// Each call of a quantified function solves its group from that call's arguments, at load.
#[test]
fn each_call_of_a_quantified_function_is_typed_by_its_arguments() {
    let pick = "(LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)))";
    let typed = |call: &str| {
        loaded(
            &format!("MODULE lib = ({pick} (LET n = {call}))"),
            |program| binder(program, module_body(program, "lib"), "n"),
        )
    };
    assert_eq!(typed("(pick {x = 1})"), "Number");
    assert_eq!(typed("(pick {x = \"s\"})"), "Str");
}

/// The block a `USING … SCOPE` in the body of `source`'s one top-level callable builds.
pub(super) fn using_block<R>(
    source: &str,
    inspect: impl FnOnce(&Program<'_>, &BodyShape<'_>) -> R,
) -> R {
    loaded(source, |program| {
        let (_, callable) = program
            .shape()
            .nested_shapes()
            .iter()
            .find(|(_, nested)| nested.kind() == ShapeKind::Callable)
            .expect("the callable is nested in the top level");
        let (_, block) = callable
            .nested_shapes()
            .iter()
            .find(|(_, nested)| nested.kind() == ShapeKind::Block)
            .expect("the callable's body holds the block");
        inspect(program, block)
    })
}

/// A closed quantified head's return is exactly its return under the call's solution: the frame
/// retypes the value to it under the selection's own solution.
#[test]
fn a_surfaced_quantified_head_returns_exactly_its_solved_return() {
    let boxes = "SIG Boxes = #[(EXPR FOR ALL #[Elt] #(BOX _ :Elt) -> :(LIST OF Elt))]\n";
    let source = format!(
        "{boxes}EXPR #(OPEN m :Boxes) -> :(LIST OF Str) = #(USING (m :! Boxes) SCOPE (\
         (LET a = (BOX 1)) (LET b = (BOX \"s\"))))"
    );
    using_block(&source, |program, block| {
        let exact = |name| {
            let typed = interval(program, block, name);
            assert_eq!(typed.lower, typed.upper, "`{name}` is exactly its return");
            display_name(
                typed.upper,
                &reading(program.tiers(), &Bump::new()),
                program.symbols(),
            )
            .to_string()
        };
        assert_eq!(exact("a"), ":(LIST OF Number)");
        assert_eq!(exact("b"), ":(LIST OF Str)");
    });
}

#[test]
fn a_surfaced_head_reads_the_ascription_s_pins() {
    let stack = "SIG Stack FOR ALL #{Elt: Any} = \
                 #[(VAL zero :Elt) (EXPR #(PUSH _ :Elt) -> :(LIST OF Elt))]\n";
    let using = |ascribed: &str, returns: &str, body: &str| {
        format!(
            "{stack}EXPR #(OPEN s :{ascribed}) -> {returns} = \
             #(USING (s :! {ascribed}) SCOPE ({body}))"
        )
    };
    // Pinned, the head is closed: every overload the header offers is retyped to it, so its
    // return is exact and a use it never admits is refused.
    let pinned = using(
        "(Stack WITH {Elt = Number})",
        ":(LIST OF Number)",
        "LET a = (PUSH 1)",
    );
    using_block(&pinned, |program, block| {
        let typed = interval(program, block, "a");
        assert_eq!(typed.lower, typed.upper, "a closed head's return is exact");
        assert_eq!(
            display_name(
                typed.upper,
                &reading(program.tiers(), &Bump::new()),
                program.symbols()
            )
            .to_string(),
            ":(LIST OF Number)"
        );
    });
    let refused = run(&using("(Stack WITH {Elt = Number})", "Null", "PUSH \"s\""));
    assert!(
        refused.contains(
            "no overload of `PUSH _` admits this argument:\n  Str, which can never satisfy Number"
        ),
        "{refused}"
    );
    let open = using("Stack", "Number", "(LET a = (PUSH zero)) (0)");
    using_block(&open, |program, block| {
        let typed = interval(program, block, "a");
        assert_eq!(
            display_name(
                typed.upper,
                &reading(program.tiers(), &Bump::new()),
                program.symbols()
            )
            .to_string(),
            "(ONE OF (ONE OF Never, :(LIST OF Elt), :(LIST OF Elt)), Never)",
            "an unpinned parameter reads as the block's own type name: at most the head's return \
             while the head is open, exactly it once a binding closes the head and retypes to it"
        );
    });
}

#[test]
fn a_surfaced_operator_head_is_typed_at_load() {
    let using = |body: &str| {
        format!(
            "SIG Mix = #[(OP #(<>) OVER Number)]\n\
             EXPR #(OPEN m :Mix) -> Number = #(USING (m :! Mix) SCOPE ({body}))"
        )
    };
    using_block(&using("LET a = (1 <> 2)"), |program, block| {
        assert_eq!(upper(program, block, "a"), KType::NUMBER.into());
    });
    let refused = run(&using("\"s\" <> 2"));
    assert!(
        refused.contains(
            "no overload of `_ <> _` admits these arguments:\n  Str, which can never satisfy Number"
        ),
        "every overload the header offers is retyped to the head: {refused}"
    );
}

#[test]
fn a_surfaced_head_s_ranking_must_agree_with_its_key_s_others() {
    let source = "SIG Moves = #[(EXPR #(MOVE 2 :Number TO 1 :Number) -> Number)]\n\
                  EXPR #(OPEN m :Moves) -> Null = #(USING (m :! Moves) SCOPE (\
                  (EXPR #(MOVE a :Str TO b :Str) -> Number = #(1))))";
    assert_eq!(
        run(source),
        "load: <test>:2:60: `MOVE _ TO _` is ranked two ways here"
    );
}

/// `SIG Crates` declares `Boxes`'s `BOX` and a `size`; `TAKE` takes a `Boxes`, and `PICK` takes
/// either.
const CRATES: &str = "SIG Boxes = #[(EXPR FOR ALL #[Elt] #(BOX _ :Elt) -> :(LIST OF Elt))]\n\
                      SIG Crates = #[\
                      (EXPR FOR ALL #[Elt] #(BOX _ :Elt) -> :(LIST OF Elt)) (VAL size :Number)]\n\
                      EXPR #(TAKE m :Boxes) -> Str = #(\"boxes\")\n\
                      EXPR #(PICK m :Boxes) -> Str = #(\"boxes\")\n\
                      EXPR #(PICK m :Crates) -> Str = #(\"crates\")\n\
                      LET use = (FN :{c :Crates} -> Str = #(\
                      (LET taken = (TAKE c)) (LET picked = (PICK c)) (picked)))\n";

#[test]
fn a_signature_with_more_members_is_always_at_one_with_fewer_and_outranks_it() {
    loaded(CRATES, |program| {
        let used = body(program, program.shape(), "use");
        assert_eq!(let_narrowing(program, used, "taken"), "selected");
        assert_eq!(let_narrowing(program, used, "picked"), "selected");
        // `PICK`'s two shapes, by whether the slot's signature declares `size`.
        let pick = |sized: bool| {
            let shape = program.shape();
            shape
                .registrations()
                .iter()
                .find_map(|registration| {
                    match program.facts().registered_type(
                        &program.tiers().resting(),
                        shape,
                        registration.slot,
                    ) {
                        Static::Closed(registered) => {
                            let rendered = display_name(
                                registered.shape,
                                &reading(program.tiers(), &Bump::new()),
                                program.symbols(),
                            )
                            .to_string();
                            (rendered.contains("PICK") && rendered.contains("size") == sized)
                                .then_some(registered.shape)
                        }
                        _ => None,
                    }
                })
                .expect("both overloads are typed at load")
        };
        let (crates, boxes) = (pick(true), pick(false));
        let scratch = Bump::new();
        let (crates, boxes) = (crates.into(), boxes.into());
        assert!(outranks(
            &reading(program.tiers(), &Bump::new()),
            &scratch,
            crates,
            boxes,
            0
        ));
    });
    let module = "MODULE crate = (\
                  (EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :(LIST OF Elt) = #([x])) (LET size = 1))\n";
    assert_eq!(
        run(&format!("{CRATES}{module}PRINT (use {{c = crate}})")),
        "crates"
    );
}

#[test]
fn a_fellow_in_a_knot_reads_its_seed_whatever_order_the_members_are_typed_in() {
    let node = "NEWTYPE Node = :{next :{next :Node, v :Str}, v :Number}\n";
    let (a, b) = (
        "LET a = (Node {next = b, v = 1})\n",
        "LET b = {next = a, v = \"s\"}\n",
    );
    for knot in [format!("{node}{a}{b}"), format!("{node}{b}{a}")] {
        assert_eq!(top(&knot, "a"), "Node", "{knot}");
        assert_eq!(top(&knot, "b"), ":{next :Node v :Str}", "{knot}");
    }
}

#[test]
fn an_annotated_fellow_is_read_at_its_annotation() {
    let knot =
        "LET a :(FN :{} -> Any) = (FN :{} -> :(LIST OF :(FN :{} -> Any)) = #(b))\nLET b = [a]";
    assert_eq!(top(knot, "b"), ":(LIST OF :(FN :{} -> Any))");
}

#[test]
fn a_fellow_s_callable_body_reads_the_fellow_s_own_type() {
    let source = "LET a = {next = b, v = 1}\nLET b = {f = (FN :{} -> :{v :Number} = #(a))}";
    loaded(source, |program| {
        let (_, f) = (program.shape().nested_shapes().iter())
            .find(|(_, nested)| nested.kind() == ShapeKind::Callable)
            .expect("the function's body is nested in the program");
        let read = (program
            .facts()
            .statement_type(&program.tiers().resting(), f, 0))
        .expect("the load typed the body");
        let rendered = display_name(
            read.upper,
            &reading(program.tiers(), &Bump::new()),
            program.symbols(),
        )
        .to_string();
        assert_eq!(rendered, ":{next :{f :(FN :{} -> :{v :Number})} v :Number}");
    });
}

/// Every fact of `program`'s top level and the bodies it births, keyed by the names binding them
/// and sorted: an independent declaration's facts are the same lines wherever it is written.
fn by_names(program: &Program<'_>) -> Vec<String> {
    let bump = Bump::new();
    let types = reading(program.tiers(), &bump);
    let (facts, symbols) = (program.facts(), program.symbols());
    let named = |typed: DeclaredType<Parametric>| display_name(typed, &types, symbols).to_string();
    let statically = |typed: crate::scope::StaticType<'_>| match typed {
        Static::Unknown => "unknown".to_string(),
        Static::Closed(closed) => format!("closed {}", named(closed.into())),
        Static::Rigid { value, .. } => format!("rigid {}", named(value.into())),
    };
    fn render(
        program: &Program<'_>,
        shape: &BodyShape<'_>,
        path: &str,
        out: &mut Vec<String>,
        line: &dyn Fn(&BodyShape<'_>, Slot) -> Option<String>,
        typed: &dyn Fn(&BodyShape<'_>, usize) -> String,
    ) {
        for at in (0..shape.slots()).map(|at| Slot(at as u32)) {
            let name = program
                .symbols()
                .display(shape.slot_name(at).symbol())
                .to_string();
            if let Some(fact) = line(shape, at) {
                out.push(format!("{path} {name} {fact}"));
            }
            if let Some(born) = shape.births(at) {
                render(program, born, &format!("{path}/{name}"), out, line, typed);
            }
        }
        if !path.is_empty() {
            for index in 0..shape.body().len() {
                out.push(format!("{path} #{index} = {}", typed(shape, index)));
            }
            if let Some((closing, _)) = program.facts().closing(shape.segment()) {
                let summary = match closing.summary {
                    Summary::Absent => "absent",
                    Summary::Recursive => "recursive",
                    Summary::Last(_) => "last",
                };
                out.push(format!("{path} summary {summary}"));
            }
        }
    }
    let line = |shape: &BodyShape<'_>, at: Slot| -> Option<String> {
        Some(match shape.slot_name(at) {
            crate::symbols::BinderSymbol::Value(_) => {
                match facts.binder_type(&program.tiers().resting(), shape, at)? {
                    crate::scope::Holding::Type(typed) => {
                        format!("= {}", named(typed.upper.into()))
                    }
                    crate::scope::Holding::Scheme(scheme, _) => {
                        format!("= {}", named(scheme.into()))
                    }
                }
            }
            crate::symbols::BinderSymbol::Type(_) => {
                format!(
                    "declares {}",
                    statically(facts.declared_type(&program.tiers().resting(), shape, at))
                )
            }
            crate::symbols::BinderSymbol::Registration(_) => {
                match facts.registered_type(&program.tiers().resting(), shape, at) {
                    Static::Unknown => "registers unknown".to_string(),
                    Static::Closed(registered) => {
                        format!("registers closed {}", named(registered.shape.into()))
                    }
                    Static::Rigid { value, .. } => {
                        format!("registers rigid {}", named(value.shape))
                    }
                }
            }
            crate::symbols::BinderSymbol::Key(_) => return None,
        })
    };
    let typed = |shape: &BodyShape<'_>, index: usize| {
        (facts.statement_type(&program.tiers().resting(), shape, index))
            .map_or("untyped".to_string(), |typed| named(typed.upper.into()))
    };
    let mut out = Vec::new();
    render(program, program.shape(), "", &mut out, &line, &typed);
    out.sort();
    out
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig {
        cases: crate::tests::case_share(1, 4),
        ..proptest::prelude::ProptestConfig::default()
    })]

    /// 10. Reordering independent declarations changes no fact: two top-level declarations whose
    /// units read nothing of each other, swapped, leave every fact each fixes as it was — a call
    /// unfolds into its callee wherever either is written.
    #[test]
    fn reordering_independent_declarations_changes_no_fact(case in super::generate::independent()) {
        let (written, swapped) = (case.render(false, false), case.render(true, false));
        let facts = |source: &str| loaded(source, by_names);
        proptest::prop_assert_eq!(facts(&written), facts(&swapped), "in\n{}\nswapped as\n{}", written, swapped);
    }

    /// 10b. Reordering independent statements of a callable's body changes no fact but where each
    /// statement sits, and no record's frontier: so a class's variable reaches a callable whatever
    /// order its paths are resolved in.
    #[test]
    fn reordering_independent_statements_of_a_body_changes_no_fact(case in super::generate::independent()) {
        let (written, swapped) = (case.render(false, true), case.render(true, true));
        let facts = |source: &str| {
            let mut facts = loaded(source, by_names);
            facts.retain(|fact| !fact.starts_with("/outer #"));
            facts
        };
        proptest::prop_assert_eq!(facts(&written), facts(&swapped), "in\n{}\nswapped as\n{}", written, swapped);
        let apart = super::order::apart(&written, &swapped);
        proptest::prop_assert!(apart.is_empty(), "{:#?} in\n{}\nswapped as\n{}", apart, written, swapped);
    }
}

/// A container's type is the union of its cells' filled types, and the load types a literal whose
/// elements are exact by exactly that type.
#[test]
fn a_container_literal_is_typed_by_its_cells_filled_types() {
    let kind = "EXPR #(KIND xs :(LIST OF :{x :Number})) -> Str = #(\"narrow\")\n\
                EXPR #(KIND xs :(LIST OF (:{x :Number, y :Number} | :{x :Number, y :Null}))) \
                -> Str = #(\"filled\")\n\
                PRINT (KIND [{x = 1, y = 2}, {x = 3}])";
    assert_eq!(run(kind), "filled");
    for (source, typed) in [
        (
            "LET l = [{x = 1, y = 2}, {x = 3}]",
            ":(LIST OF :(:{x :Number y :Null} | :{x :Number y :Number}))",
        ),
        (
            "LET l = [{p = {x = 1, y = 2}}, {p = {x = 3}}]",
            ":(LIST OF :(:{p :{x :Number y :Null}} | :{p :{x :Number y :Number}}))",
        ),
        (
            "LET l = {\"a\": {x = 1, y = 2}, \"b\": {x = 3}}",
            ":(MAP Str -> :(:{x :Number y :Null} | :{x :Number y :Number}))",
        ),
    ] {
        loaded(source, |program| {
            let typed_at = interval(program, program.shape(), "l");
            assert!(typed_at.is_exact(), "{source} is exact");
            assert_eq!(binder(program, program.shape(), "l"), typed);
        });
    }
}

/// A lexical variable bounded by `{f :Number}`: a body with `x.f` and `#[f] FROM x` over
/// `x :Elt`, each read into a binder of its own.
const FIELD_READS: &str = "EXPR FOR ALL #{Elt: :{f :Number, g :Str}} #(GET x :Elt) -> Number = #(\n  \
                           LET y = x.f\n  LET z = x.f\n  LET p = (#[f] FROM x)\n  y\n)";

/// A field of a value typed by a lexical variable whose bound guarantees it is at most the
/// variable's projection there, and two reads of one field are one type.
#[test]
fn a_field_of_a_lexical_variable_is_at_most_its_projection() {
    loaded(FIELD_READS, |program| {
        let get = super::frontiers::quantified(program);
        assert_eq!(
            ends(program, interval(program, get, "y")),
            "[(ONE OF Never, (RETYPED TO (FIELD f OF Elt))), (FIELD f OF Elt)]"
        );
        assert_eq!(upper(program, get, "y"), upper(program, get, "z"));
        // `Never` where `Elt` is, since no record holds a field at `Never`.
        assert_eq!(
            binder(program, get, "p"),
            "(ONE OF :{f :(FIELD f OF Elt)}, Never)"
        );
    });
}

/// The projection lies under its bound's field, so a return the field can never satisfy still
/// refuses the load, worded at the bound's field; and a call reads the field of what it is handed.
#[test]
fn a_field_of_a_lexical_variable_is_checked_at_its_bound_and_read_at_its_binding() {
    assert_eq!(
        run("EXPR FOR ALL #{Elt: :{f :Number}} #(GET x :Elt) -> Str = #(x.f)"),
        "load: <test>:1:59: this body returns Number, which can never satisfy its declared \
         return Str"
    );
    assert_eq!(
        run(
            "EXPR FOR ALL #{Elt: :{f :Number}} #(GET x :Elt) -> Number = #(x.f)\n\
             PRINT (GET {f = 1})"
        ),
        "1"
    );
}

#[test]
fn a_bare_family_arms_it_is_exact_only_over_an_exact_scrutinee() {
    let exact = "\
UNION (Elem -> Option) = #{Some: Elem, None: Null}
LET o = (Option.Some 2)
LET v = (MATCH o UNDER Option WITH #{
  Some: (it)
  None: (0)
})";
    let ends_of = |source: &str| {
        loaded(source, |program| {
            ends(program, interval(program, program.shape(), "v"))
        })
    };
    assert_eq!(ends_of(exact), "Number");
    let read = "\
LET xs = [1, 2]
LET v = (MATCH (xs 0) UNDER Result WITH #{
  Ok: (it)
  Error: (0)
})";
    assert_eq!(ends_of(read), "[Never, Number]");
}

/// Who gives the binder `name` of `shape` its content, as the load settled it: `text`, `through`,
/// `entry` or `statement`, `named` beside the last two where it carries a name.
fn giver(program: &Program<'_>, shape: &BodyShape<'_>, name: &str) -> &'static str {
    use crate::scope::{Address, Giver, NamedBinder};
    match program
        .facts()
        .giver(shape, Address::Slot(slot(program, shape, name)))
    {
        None => "none",
        Some(Giver::Text(_)) => "text",
        Some(Giver::Through(_)) => "through",
        Some(Giver::Entry(None)) => "entry",
        Some(Giver::Entry(Some(_))) => "entry named",
        Some(Giver::Statement(NamedBinder { carried: None, .. })) => "statement",
        Some(Giver::Statement(NamedBinder {
            carried: Some(_), ..
        })) => "statement named",
    }
}

#[test]
fn the_load_settles_who_gives_each_module_binder_its_content() {
    // A module the text builds closed.
    loaded("MODULE ints = ((LET zero = 0))", |program| {
        assert_eq!(giver(program, program.shape(), "ints"), "text");
    });
    // A `:Module` parameter carries a name its entry binds; a retype of a parameter to a
    // signature with fewer members is given by it.
    let viewed = "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
SIG Full FOR ALL #[Shape] = #[(VAL s :Shape) (VAL size :Number)]
EXPR #(GO p :Module q :Full) -> Number = #(
  LET r1 = (q :! Shaped)
  MODULE user OVER #[r1] = (
    LET b :(r1.Shape) = r1.s)
  1)
MODULE ma = ((LET s = 1) (LET size = 1))
PRINT (GO ma ma)";
    loaded(viewed, |program| {
        let go = super::generic::expressed(program, program.shape(), "GO");
        assert_eq!(giver(program, go, "p"), "entry named");
        assert_eq!(giver(program, go, "r1"), "through");
    });
    // A holder of an `EVAL`'s module is given at its statement, typed exactly.
    let built = "SIG Boxed FOR ALL #[Sample] = #[(VAL sample :Sample)]
EXPR #(REPORT code :Expression) -> Str = #(
  LET built = (EVAL code -> Boxed)
  LET kept :(built.Sample) = built.sample
  \"done\"
)
PRINT (REPORT #(MODULE made = (LET sample = \"hi\")))";
    loaded(built, |program| {
        let report = super::generic::expressed(program, program.shape(), "REPORT");
        assert_eq!(giver(program, report, "built"), "statement");
    });
    // A module whose static type is not one point carries a name beside it.
    let wide = "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)
MODULE ma = (LET s = (WIDE 1))
PRINT ma.s";
    loaded(wide, |program| {
        assert_eq!(giver(program, program.shape(), "ma"), "statement named");
    });
}
