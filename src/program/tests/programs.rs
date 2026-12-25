//! Whole programs under the drain: unit order, where a value is built, the slab holding the root
//! alone, calls and recursion, components, eager parts, module bodies, lambdas — born where they
//! are written, returned from a frame, and held in a knot — quotes run by `EVAL`, faults,
//! the contract a frame ends under, and the tail a frame hands its last statement to.

use crate::program::body::SUPPLIED_TIES;
use crate::program::{CellSubstrate, Ran};
use crate::type_lattice::KType;

use super::evaluator::{Mini, contribute, recorded, reset};
use super::{compare_back, loaded, output, read_back, run_and_read, type_back, written};
use crate::values::BuildBudget;

/// The depth a recursion runs to: past the slab cap, and small under Miri.
const DEPTH: u32 = if cfg!(miri) { 2 } else { 300 };

/// How many top-level statements the slab-cap test writes.
const STATEMENTS: usize = if cfg!(miri) { 8 } else { 200 };

/// The load's refusal of `source`, rendered.
fn refused(source: &str) -> String {
    match CellSubstrate::load::<Mini>(source, "<test>", 2, BuildBudget::default(), output()) {
        Err(error) => error.to_string(),
        Ok(_) => panic!("`{source}` is refused"),
    }
}

/// The address a described list sits at.
fn address(described: &str) -> &str {
    described
        .rsplit('@')
        .next()
        .expect("a list is described with its address")
}

#[test]
fn independent_statements_run_in_source_order_without_interleaving() {
    let mut substrate = loaded("LET a = 1\n(5 MINUS 4)\nLET b = 3\n(9)", 2);
    reset();
    substrate.with(|running| running.ran().expect("the program runs"));
    assert_eq!(
        recorded(),
        [
            "literal 1",
            "literal 5",
            "literal 4",
            "literal 3",
            "literal 9"
        ]
    );
}

#[test]
fn a_forward_capture_runs_its_binder_first() {
    let mut substrate = loaded(
        "LET f = (FN :{x :Number} -> Number = #(g))\nLET g = 5\nLET r = (f {x = 0})",
        2,
    );
    assert_eq!(run_and_read(&mut substrate, &["r", "g"]), ["5", "5"]);
}

#[test]
fn more_statements_than_the_slab_cap_run_to_completion() {
    let source: Vec<String> = (0..STATEMENTS)
        .map(|at| format!("LET v{at} = {at}"))
        .collect();
    // Two cells: the run root and one more fill the slab.
    let mut substrate = loaded(&source.join("\n"), 2);
    let name = format!("v{}", STATEMENTS - 1);
    assert_eq!(
        run_and_read(&mut substrate, &[&name]),
        [format!("{}", STATEMENTS - 1)]
    );
}

#[test]
fn a_top_level_binding_is_built_in_the_root_from_the_start() {
    // A fresh list is built in the evaluation's home, which is the root; so is a call's value,
    // through a frame whose last statement forwards it there.
    // The call's list is long, so the verdict pins it rather than copying it out of the frame.
    let mut substrate = loaded(
        "LET xs = [1 2 3]\nLET f = (FN :{n :Number} -> :(LIST OF Number) = #([4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35]))\nLET ys = (f {n = 0})",
        2,
    );
    reset();
    substrate.with(|running| running.ran().expect("the program runs"));
    let built: Vec<String> = recorded()
        .into_iter()
        .filter_map(|seen| seen.strip_prefix("built ").map(str::to_string))
        .collect();
    let read = read_back(&mut substrate, &["xs", "ys"]);
    assert_eq!(address(&read[0]), built[0], "`xs` is where it was built");
    assert_eq!(
        address(&read[1]),
        built[1],
        "`ys` is where the frame built it"
    );
}

#[test]
fn a_result_built_in_its_own_region_crosses_into_the_root_at_the_verdicts_price() {
    // Each frame's value is its last binding, built in the frame's region beside the other one:
    // a short list beside a long one copies into the root, and the frame's region is reclaimed; a
    // long one pins, and the region splices into the root.
    let long = vec!["n"; 256].join(" ");
    let source = format!(
        "LET f = (FN :{{n :Number}} -> :(LIST OF Number) = #((LET big = [{long}]) (LET small = [n n])))\n\
         LET g = (FN :{{n :Number}} -> :(LIST OF Number) = #((LET small = [n n]) (LET big = [{long}])))\n\
         LET copied = (f {{n = 1}})\nLET pinned = (g {{n = 1}})"
    );
    let mut substrate = loaded(&source, 2);
    reset();
    substrate.with(|running| running.ran().expect("the program runs"));
    let built: Vec<String> = recorded()
        .into_iter()
        .filter_map(|seen| seen.strip_prefix("built ").map(str::to_string))
        .collect();
    assert_eq!(built.len(), 4, "{built:?}");
    let read = read_back(&mut substrate, &["copied", "pinned"]);
    assert_ne!(
        address(&read[0]),
        built[1],
        "the short list copies into the root"
    );
    assert_eq!(
        address(&read[1]),
        built[3],
        "the long list pins where it was built"
    );
}

#[test]
fn a_called_bodys_evaluations_run_in_the_frames_own_step() {
    // In a frame, `xs` is built in the frame's own step, at its own brand, and the read after it
    // finds it where it lies.
    let mut substrate = loaded(
        "LET f = (FN :{n :Number} -> :(LIST OF Number) = #((LET xs = [n n]) (xs)))\nLET r = (f {n = 7})",
        2,
    );
    reset();
    substrate.with(|running| running.ran().expect("the program runs"));
    let seen = recorded();
    let built = seen
        .iter()
        .find_map(|seen| seen.strip_prefix("built "))
        .expect("the frame built `xs`");
    let read = seen
        .iter()
        .find_map(|seen| seen.strip_prefix("read "))
        .expect("the frame read `xs`");
    assert_eq!(built, read, "the value never travels to its reader");
}

#[test]
fn a_component_is_one_unit_bound_from_one_knot() {
    let mut substrate = loaded(
        "LET even = (FN :{n :Number} -> :(FN :{n :Number} -> Any) = #(odd))\n\
         LET odd = (FN :{n :Number} -> :(FN :{n :Number} -> Any) = #(even))",
        2,
    );
    let read = run_and_read(&mut substrate, &["even", "odd"]);
    assert!(read[0].starts_with("fn in "));
    assert_eq!(read[0], read[1], "both members sit in one knot");
}

#[test]
fn an_eager_part_is_supplied_by_site_in_one_wake() {
    let mut substrate = loaded(
        "LET g = (FN :{x :Number} -> Number = #(x))\n\
         LET a = [(g {x = 1}) f (g {x = 2})]\n\
         LET f = (FN :{x :Number} -> :(LIST OF :((FN :{x :Number} -> Any) | Number)) = #(a))",
        2,
    );
    SUPPLIED_TIES.with(|ties| ties.set(0));
    let read = run_and_read(&mut substrate, &["a"]);
    assert_eq!(SUPPLIED_TIES.with(|ties| ties.get()), 1);
    assert!(
        read[0].starts_with("node in "),
        "`a` is a data node: {read:?}"
    );
}

#[test]
fn an_eager_part_in_a_frame_is_supplied_by_site_in_one_retry() {
    let mut substrate = loaded(
        "LET g = (FN :{x :Number} -> Number = #(x))\n\
         LET h = (FN :{n :Number} -> :(LIST OF :((FN :{x :Number} -> Any) | Number)) = #(\
         (LET a = [(g {x = 1}) f (g {x = n})]) (LET f = (FN :{x :Number} -> :(LIST OF :((FN :{x :Number} -> Any) | Number)) = #(a))) (a)))\n\
         LET r = (h {n = 2})",
        2,
    );
    SUPPLIED_TIES.with(|ties| ties.set(0));
    let read = run_and_read(&mut substrate, &["r"]);
    assert_eq!(SUPPLIED_TIES.with(|ties| ties.get()), 1);
    assert!(
        read[0].starts_with("node in "),
        "`r` is a data node: {read:?}"
    );
}

#[test]
fn a_recursion_deeper_than_the_slab_cap_runs_on_tree_cells() {
    let source = format!(
        "LET count = (FN :{{n :Number}} -> Number = #(WHEN n THEN (count {{n = (n MINUS 1)}}) ELSE 0))\n\
         LET r = (count {{n = {DEPTH}}})"
    );
    let mut substrate = loaded(&source, 2);
    assert_eq!(run_and_read(&mut substrate, &["r"]), ["0"]);
}

#[test]
fn a_module_binder_runs_its_body_inline_then_ties() {
    let mut substrate = loaded("MODULE m = ((LET a = 1) (LET b = [a a]))\nLET c = 2", 2);
    let read = run_and_read(&mut substrate, &["m", "c"]);
    // A module's members are its body's slots in layout order.
    let members = read[0]
        .strip_prefix("module(")
        .and_then(|members| members.strip_suffix(')'))
        .expect("`m` is a module");
    let mut members: Vec<&str> = members.split(", ").collect();
    members.sort_unstable();
    assert_eq!(members.len(), 2, "{read:?}");
    assert_eq!(members[0], "1");
    assert!(members[1].starts_with("[1 1]@"), "{read:?}");
    assert_eq!(read[1], "2");
}

#[test]
fn a_whole_program() {
    let source = format!(
        "LET count = (FN :{{n :Number}} -> Number = #(WHEN n THEN (count {{n = (n MINUS 1)}}) ELSE n))\n\
         LET g = (FN :{{x :Number}} -> Number = #(x))\n\
         LET a = [(g {{x = 1}}) f (g {{x = 2}})]\n\
         LET f = (FN :{{x :Number}} -> :(LIST OF :((FN :{{x :Number}} -> Any) | Number)) = #(a))\n\
         MODULE m = ((LET inner = (g {{x = 3}})))\n\
         LET deep = (count {{n = {DEPTH}}})\n\
         LET last = (f {{x = 0}})"
    );
    let mut substrate = loaded(&source, 2);
    let read = run_and_read(&mut substrate, &["deep", "m"]);
    assert_eq!(read[0], "0");
    assert_eq!(read[1], "module(3)");
    assert_eq!(
        compare_back(&mut substrate, "last", "a"),
        "Ok(true)",
        "`f` returns `a`, the data node it closes over"
    );
}

#[test]
fn a_quantified_definition_is_called_by_name() {
    let mut substrate = loaded(
        "LET id = FN EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)\nLET r = (id {x = 7})",
        2,
    );
    let read = run_and_read(&mut substrate, &["r"]);
    assert_eq!(read[0], "7");
}

/// Run `substrate`'s program to completion and hand back every type value its bodies read.
fn read_types(substrate: &mut CellSubstrate) -> Vec<String> {
    reset();
    assert_eq!(substrate.with(|running| running.ran()), Ok(Ran::Completed));
    recorded()
        .into_iter()
        .filter(|seen| seen.starts_with("read ") && !seen.contains("0x"))
        .collect()
}

#[test]
fn a_call_binds_each_type_parameter_to_its_solution() {
    // The frame solves the callee's group against the arguments' carried types and binds `Elt` to
    // what it solved, so the body reads the argument's own type.
    let mut substrate = loaded(
        "LET which = FN EXPR FOR ALL #[Elt] #(WHICH x :Elt) -> Elt = #((Elt) (x))\n\
         LET n = (which {x = 7})\nLET s = (which {x = \"a\"})",
        2,
    );
    assert_eq!(read_types(&mut substrate), ["read Number", "read Str"]);
}

/// The frame lays the load's contributions over its own callee's parameters by symbol order, so a
/// list of another length is no call the load admitted: misnamed, before any entry is read.
#[test]
fn contributions_for_other_parameters_misname_the_call() {
    let mut substrate = loaded(
        "LET which = FN EXPR FOR ALL #[Elt] #(WHICH x :Elt) -> Elt = #(x)\nLET r = (which {x = 7})",
        2,
    );
    reset();
    contribute(vec![None, Some(KType::NUMBER)]);
    let outcome = substrate.with(|running| running.ran());
    reset();
    assert_eq!(outcome, Ok(Ran::Uncaught));
    let [error] = &written()[..] else {
        panic!("one error written");
    };
    assert!(
        error.starts_with("error: arguments :{x :Number} do not name the parameters"),
        "{error}"
    );
}

/// A quantified return is no scalar, so a call through one shares its frame rather than placing
/// its result fresh — which is what [`a_quantified_return_shares_its_frame`] observes end to end.
#[test]
fn each_type_parameter_is_bound_by_name_not_by_slot_order() {
    // A callee's type-parameter slots reach its frame **symbol-sorted**, which is BLAKE3 order and
    // so unrelated to what was written. These two callees are the same type — each group puts the
    // unused name last — and differ only in the order their groups were written, so a frame that
    // read the map positionally would hand one of them the other's answer. No argument reaches
    // `Unused`, so both must read it as its bound `Any` whichever way the two symbols sort.
    let mut substrate = loaded(
        "LET ab = FN EXPR FOR ALL #[Held Unused] #(AB x :(LIST OF Held)) -> Type = #(Unused)\n\
         LET ba = FN EXPR FOR ALL #[Unused Held] #(BA x :(LIST OF Held)) -> Type = #(Unused)\n\
         LET one = (ab {x = [1 2]})\nLET two = (ba {x = [1 2]})",
        2,
    );
    let read = run_and_read(&mut substrate, &["one", "two"]);
    assert_eq!(read[0], "Any", "`Unused` binds its bound");
    assert_eq!(
        read[1], read[0],
        "the written order does not change the answer"
    );
}

#[test]
fn a_generic_function_carries_types_and_code() {
    // A `FOR ALL` parameter's default bound is `Any`, so it stands for a type or a quote too.
    let mut substrate = loaded(
        "LET id = FN EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)\n\
         LET t = (id {x = Number})\nLET q = (id {x = #(1)})",
        2,
    );
    let read = run_and_read(&mut substrate, &["t", "q"]);
    assert_eq!(read[0], "Number");
    assert!(
        read[1].starts_with("#(") && read[1].contains('1'),
        "{read:?}"
    );
}

#[test]
fn a_capitalized_name_holds_only_a_type() {
    // Whether the refusal comes at load or at run is not this test's business.
    let refuses = |source: &str| match CellSubstrate::load::<Mini>(
        source,
        "<test>",
        2,
        BuildBudget::default(),
        output(),
    ) {
        Err(_) => true,
        Ok(mut substrate) => substrate.with(|running| running.ran()) != Ok(Ran::Completed),
    };
    assert!(!refuses("LET Foo = Number"), "a type under a type name");
    assert!(refuses("LET Foo = 1"), "a number under a type name");
    assert!(
        refuses("LET t = Number\nLET Foo = t"),
        "a type read from a value name under a type name"
    );
}

#[test]
fn a_call_whose_argument_does_not_fit_its_parameter_is_refused() {
    // `Held` is reached only under a list, so a bare number admits nowhere and the walk refuses
    // the call where it is written.
    assert_eq!(
        refused(
            "LET first = FN EXPR FOR ALL #[Held] #(HEAD x :(LIST OF Held)) -> :(LIST OF Held) = #(x)\n\
             LET r = (first {x = 7})"
        ),
        "<test>:2:9: this argument is :{x :Number}, which can never satisfy the parameters of \
         :(FN FOR ALL #[Held] :{x :(LIST OF Held)} -> :(LIST OF Held))"
    );
}

#[test]
fn a_call_returning_its_argument_hands_back_its_storage() {
    // The frame keeps the argument at the home it was handed from, so its value is handed back
    // from there rather than copied: `r` reads back at the very address `xs` was built at, though
    // the list is long enough that copying it would never cost less than pinning.
    let elements = (1..=256)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    let mut substrate = loaded(
        &format!(
            "LET id = FN EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)\nLET xs = [{elements}]\nLET r = (id {{x = xs}})"
        ),
        2,
    );
    let read = run_and_read(&mut substrate, &["xs", "r"]);
    assert_eq!(address(&read[0]), address(&read[1]), "{read:?}");
}

#[test]
fn a_bounded_type_parameter_refuses_an_argument_outside_its_bound() {
    let mut substrate = loaded(
        "LET num = FN EXPR FOR ALL #{Elt: Number} #(NUM x :Elt) -> Elt = #(x)\nLET r = (num {x = 7})",
        2,
    );
    assert_eq!(run_and_read(&mut substrate, &["r"]), ["7"]);
    for (source, refusal) in [
        (
            "LET num = FN EXPR FOR ALL #{Elt: Number} #(NUM x :Elt) -> Elt = #(x)\nLET r = (num {x = \"a\"})",
            "<test>:2:9: this argument is :{x :Str}, which can never satisfy the parameters of \
             :(FN FOR ALL #{Elt: Number} :{x :Elt} -> Elt)",
        ),
        // A quote is code, not a value.
        (
            "LET v = FN EXPR FOR ALL #{Elt: Value} #(VALUED x :Elt) -> Elt = #(x)\nLET q = (v {x = #(1)})",
            "<test>:2:9: this argument is :{x :Literal}, which can never satisfy the parameters of \
             :(FN FOR ALL #{Elt: Value} :{x :Elt} -> Elt)",
        ),
    ] {
        assert_eq!(refused(source), refusal, "`{source}`");
    }
}

#[test]
fn a_type_parameter_no_argument_reaches_binds_its_bound() {
    let mut substrate = loaded(
        "LET which = FN EXPR FOR ALL #{Unused: Value, Held: Any} #(WHICH x :(LIST OF Held)) -> Type = #(Unused)\n\
         LET t = (which {x = [1 2]})",
        2,
    );
    assert_eq!(run_and_read(&mut substrate, &["t"]), ["Value"]);
}

#[test]
fn a_lambda_reads_a_later_binding_when_it_is_born() {
    let mut substrate = loaded("(FN :{y :Number} -> Number = #(later))\nLET later = 5", 2);
    reset();
    substrate.with(|running| running.ran().expect("the program runs"));
    let seen = recorded();
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert_eq!(seen[0], "literal 5", "the unit binding `later` runs first");
    assert!(
        seen[1].starts_with("born fn in ") && seen[1].ends_with(" capturing 5"),
        "{seen:?}"
    );
}

#[test]
fn a_lambda_returned_from_a_frame_keeps_its_captures() {
    // Each lambda is born as its frame's last statement, in the region of the evaluation the frame
    // hands it to, and crosses into the root when that evaluation finishes. `constantly`'s frame
    // and evaluation hold only what its lambda reaches, the frame's own work and the types the
    // call builds, so the lambda pins and both regions splice in; `wasteful`'s frame also holds a
    // long list the lambda never reaches, so the lambda's knot copies, its capture deep-copied,
    // and the regions are reclaimed. Each is called after, reading its capture where it now lies.
    // `constantly`'s capture is long enough that copying it costs more than pinning those
    // regions, and the unreached list far longer than `wasteful`'s.
    let capture = |from: usize, count: usize| {
        (from..from + count)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let (first, second) = (capture(1, 128), capture(1000, 8));
    let long = vec!["x"; 512].join(" ");
    let source = format!(
        "LET constantly = (FN :{{x :(LIST OF Number)}} -> :(FN :{{y :Number}} -> :(LIST OF Number)) = \
         #(FN :{{y :Number}} -> :(LIST OF Number) = #(x)))\n\
         LET wasteful = (FN :{{x :(LIST OF Number)}} -> :(FN :{{y :Number}} -> :(LIST OF Number)) = \
         #((LET big = [{long}]) (FN :{{y :Number}} -> :(LIST OF Number) = #(x))))\n\
         LET pinned = (constantly {{x = [{first}]}})\nLET copied = (wasteful {{x = [{second}]}})\n\
         LET r = (pinned {{y = 0}})\nLET s = (copied {{y = 0}})"
    );
    let mut substrate = loaded(&source, 2);
    reset();
    substrate.with(|running| running.ran().expect("the program runs"));
    let seen = recorded();
    // Each birth's knot and captured list, in birth order: `pinned`'s, then `copied`'s.
    let born: Vec<(String, String)> = seen
        .iter()
        .filter_map(|seen| {
            let (knot, capture) = seen
                .strip_prefix("born fn in ")?
                .split_once(" capturing ")?;
            Some((knot.to_string(), address(capture).to_string()))
        })
        .collect();
    assert_eq!(born.len(), 2, "{seen:?}");
    // Where each call's body found the list it reads: `r`'s call, then `s`'s.
    let reads: Vec<&str> = seen
        .iter()
        .filter_map(|seen| seen.strip_prefix("read "))
        .collect();
    assert_eq!(reads.len(), 2, "{seen:?}");
    assert_eq!(
        reads[0], born[0].1,
        "the pinned lambda reads its capture in place"
    );
    assert_ne!(
        reads[1], born[1].1,
        "the copied lambda reads its capture's copy"
    );

    let read = read_back(&mut substrate, &["pinned", "copied", "r", "s"]);
    let knot = |described: &str| {
        described
            .strip_prefix("fn in ")
            .expect("a lambda reads back as a function")
            .to_string()
    };
    assert_eq!(
        knot(&read[0]),
        born[0].0,
        "the pinned lambda's region splices into the root"
    );
    assert_ne!(
        knot(&read[1]),
        born[1].0,
        "the copied lambda's knot is re-tied in the root"
    );
    assert!(read[2].starts_with(&format!("[{first}]@")), "{read:?}");
    assert!(read[3].starts_with(&format!("[{second}]@")), "{read:?}");
}

#[test]
fn a_lambda_in_a_knot_reads_its_fellow_through_an_edge() {
    // `a` is long, so the verdict pins the call's value rather than copying it out of the frame.
    let mut substrate = loaded(
        "LET a = [(FN :{y :Number} -> :(LIST OF :((FN :{y :Number} -> Any) | Number)) = #(a)) 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35]\nLET g = (FIRST a)\nLET r = (g {y = 0})",
        2,
    );
    reset();
    substrate.with(|running| running.ran().expect("the program runs"));
    assert!(
        !recorded().iter().any(|seen| seen.starts_with("born ")),
        "the tie never asks for the `FN`"
    );
    let read = read_back(&mut substrate, &["a", "g", "r"]);
    let knot = read[0]
        .strip_prefix("node in ")
        .expect("`a` is a data node");
    assert_eq!(read[1], format!("fn in {knot}"), "`g` sits in `a`'s knot");
    assert_eq!(
        read[2], read[0],
        "the call reads `a` through its capture's edge"
    );
}

#[test]
fn a_lambda_part_is_supplied_to_a_tie() {
    let mut substrate = loaded(
        "LET k = 7\nLET a = [(FN :{} -> Number = #(k)) f]\nLET f = (FN :{} -> :(LIST OF :(FN :{} -> Any)) = #(a))",
        2,
    );
    SUPPLIED_TIES.with(|ties| ties.set(0));
    reset();
    substrate.with(|running| running.ran().expect("the program runs"));
    assert_eq!(SUPPLIED_TIES.with(|ties| ties.get()), 1);
    let born: Vec<String> = recorded()
        .into_iter()
        .filter(|seen| seen.starts_with("born "))
        .collect();
    assert_eq!(born.len(), 1, "{born:?}");
    assert!(born[0].ends_with(" capturing 7"), "{born:?}");
    let read = read_back(&mut substrate, &["a", "f"]);
    assert!(read[0].starts_with("node in "), "{read:?}");
    assert!(read[1].starts_with("fn in "), "{read:?}");
}

const TWICE: &str =
    "LET x = 7\nLET twice = (FN :{body :Expression} -> Number = #(EVAL body -> Number))";

#[test]
fn eval_runs_code_whose_dollar_name_binds_where_it_is_written() {
    let mut substrate = loaded(
        &format!("{TWICE}\nLET r = (twice {{body = #($x MINUS 1)}})"),
        4,
    );
    assert_eq!(run_and_read(&mut substrate, &["r"]), ["6"]);
}

#[test]
fn a_hole_is_unbound_when_eval_runs_whatever_the_callee_declares() {
    for twice in [
        TWICE.to_string(),
        TWICE.replace(
            "#(EVAL body -> Number)",
            "#((LET x = 3) (EVAL body -> Number))",
        ),
    ] {
        let mut substrate = loaded(
            &format!("{twice}\nLET r = (twice {{body = #(x MINUS 1)}})"),
            4,
        );
        reset();
        let outcome = substrate.with(|running| running.ran());
        assert_eq!(outcome, Ok(Ran::Uncaught), "{twice}");
        // The `EVAL` is the frame's last statement, which owes the frame's line.
        assert_eq!(
            written(),
            [
                "error: unbound name 'x'\n  in :(FN :{body :Expression} -> Number) \
                 (twice {body = #(x MINUS 1)}) at <test>:3:9"
            ],
            "the refusal is a fault the top level reports"
        );
    }
}

/// A keyworded hole a use of the code selects from alone refuses the `EVAL` while unfilled; one
/// beside a builtin overload holds no function, so `x MINUS 1` above runs.
#[test]
fn a_required_keyworded_hole_is_unbound_when_eval_runs() {
    let mut substrate = loaded(&format!("{TWICE}\nLET r = (twice {{body = #(NOPE 1)}})"), 4);
    assert_eq!(substrate.with(|running| running.ran()), Ok(Ran::Uncaught));
    assert_eq!(
        written(),
        [
            "error: unbound key (NOPE _)\n  in :(FN :{body :Expression} -> Number) (twice {body = #(NOPE 1)}) \
             at <test>:3:9"
        ]
    );
}

#[test]
fn a_parameter_needing_a_name_is_offered_it_where_eval_is_written() {
    let mut substrate = loaded(
        "LET twice = (FN :{body :(Expression NEEDING #[it])} -> Number = \
         #((LET it = 5) (EVAL body -> Number)))\n\
         LET r = (twice {body = #(\\it MINUS 1)})",
        4,
    );
    assert_eq!(run_and_read(&mut substrate, &["r"]), ["4"]);
}

#[test]
fn a_function_built_from_code_carries_its_bindings_as_captures() {
    let mut substrate = loaded(
        "LET make = (FN :{v :Number} -> :(FN :{} -> Number) = #(EVAL #(FN :{} -> Number = #($v)) -> :(FN :{} -> Number)))\n\
         LET a = (make {v = 1})\nLET b = (make {v = 1})\nLET c = (make {v = 2})",
        4,
    );
    substrate.with(|running| running.ran().expect("the program runs"));
    assert_eq!(compare_back(&mut substrate, "a", "b"), "Ok(true)");
    assert_eq!(compare_back(&mut substrate, "a", "c"), "Ok(false)");
}

#[test]
fn a_quote_reading_its_own_binder_is_a_one_node_knot() {
    let mut substrate = loaded("LET echo = #(PRINT $echo)", 2);
    assert_eq!(
        run_and_read(&mut substrate, &["echo"]),
        ["#(PRINT $echo) in 1 binding [echo=self]"]
    );
    assert_eq!(compare_back(&mut substrate, "echo", "echo"), "Ok(true)");
}

#[test]
fn a_binder_capturing_an_eval_statement_declared_after_it_runs_after_it() {
    // `f` is born once `y` is bound, and `EVAL` waits on no binder declared before it.
    let mut substrate = loaded(
        "LET f = (FN :{n :Number} -> Number = #(y))\n\
         LET y = (EVAL #(7 MINUS 2) -> Number)\n\
         LET r = (f {n = 0})",
        4,
    );
    assert_eq!(run_and_read(&mut substrate, &["r", "y"]), ["5", "5"]);
}

#[test]
fn a_malformed_quote_loads_and_its_error_is_reported_when_eval_runs_it() {
    let mut substrate = loaded(
        "LET r = (EVAL #((LET x = 1) (LET x = 2) (PRINT x)) -> Str)",
        4,
    );
    assert_eq!(substrate.with(|running| running.ran()), Ok(Ran::Uncaught));
    let [error] = &written()[..] else {
        panic!("one error written");
    };
    assert!(error.contains("is bound twice"), "{error}");
}

#[test]
fn a_marked_type_name_in_a_signature_the_code_writes_binds_where_the_quote_is_written() {
    let mut substrate = loaded(
        "LET Alias = Number\n\
         LET g = (EVAL #(FN :{v :($Alias)} -> Number = #(v)) -> :(FN :{v :Number} -> Number))\n\
         LET r = (g {v = 4})",
        4,
    );
    assert_eq!(run_and_read(&mut substrate, &["r"]), ["4"]);
}

#[test]
fn a_refused_tie_faults_and_ends_the_program_uncaught() {
    assert_eq!(
        refused("LET before = 1\nLET a = [b]\nLET b = [a]\nLET after = 2"),
        "<test>:3:9: `b` holds itself with no newtype between, so its value has no finite type"
    );
    // The load leaves the code an `EVAL` runs to the run, which refuses the same tie there.
    let mut substrate = loaded(
        "LET before = 1\n\
         LET r = (EVAL #((LET a = [b]) (LET b = [a]) (a)) -> :(LIST OF Any))\n\
         LET after = 2",
        4,
    );
    assert_eq!(substrate.with(|running| running.ran()), Ok(Ran::Uncaught));
    let [error] = &written()[..] else {
        panic!("one error written");
    };
    assert!(
        error.contains("`b` holds itself with no newtype between"),
        "{error}"
    );
    assert_eq!(
        read_back(&mut substrate, &["before"]),
        ["1"],
        "what the top level bound before the error stays readable"
    );
}

#[test]
fn a_frame_s_value_is_retyped_to_its_declared_return() {
    // The first body's last statement binds nothing, so the frame tails into its evaluation, which
    // owes the contract; the second's is a `LET`, which the frame holds to it as it ends.
    for body in ["#([1 2])", "#((LET xs = [1 2]))"] {
        let mut substrate = loaded(
            &format!(
                "LET f = (FN :{{n :Number}} -> (LIST OF Any) = {body})\nLET r = (f {{n = 0}})"
            ),
            2,
        );
        run_and_read(&mut substrate, &[]);
        assert_eq!(type_back(&mut substrate, "r"), ":(LIST OF Any)", "{body}");
    }
}

#[test]
fn a_frame_retypes_each_argument_to_its_declared_type() {
    // A parameter declared `LIST OF Any` retypes the argument to it, so what `r` carries is that.
    let mut substrate = loaded(
        "LET f = (FN :{xs :(LIST OF Any)} -> :(LIST OF Any) = #(xs))\nLET r = (f {xs = [1 2]})",
        2,
    );
    run_and_read(&mut substrate, &[]);
    assert_eq!(type_back(&mut substrate, "r"), ":(LIST OF Any)");
}

#[test]
fn a_call_in_tail_position_is_retyped_to_its_callees_return_then_its_frames() {
    // `outer`'s last statement calls `inner`, whose return lies within `outer`'s but re-stamps
    // differently, so `outer`'s frame does not tail: `inner`'s value is retyped to its own return,
    // then to `outer`'s.
    let mut substrate = loaded(
        "LET inner = (FN :{n :Number} -> (LIST OF Number) = #([1 2]))\n\
         LET outer = (FN :{n :Number} -> (LIST OF Any) = #(inner {n = n}))\n\
         LET r = (outer {n = 0})",
        3,
    );
    run_and_read(&mut substrate, &[]);
    assert_eq!(type_back(&mut substrate, "r"), ":(LIST OF Any)");
}

#[test]
fn a_return_that_misses_its_declared_type_is_refused() {
    // A body holding a `Number | Str` may return either, so the load refuses it, called or not.
    for body in ["#(n)", "#((LET m = n))"] {
        assert_eq!(
            refused(&format!(
                "LET f = (FN :{{n :(Number | Str)}} -> Str = {body})"
            )),
            "<test>:1:44: this body returns :(Number | Str), which may not satisfy its declared \
             return Str",
            "{body}"
        );
    }
}

/// The most cells live at once while `(count depth)` runs, where `count`'s last statement is a
/// `WHEN` whose branch calls `count` again.
fn peak_counting_down(depth: u32) -> usize {
    let mut substrate = loaded(
        &format!(
            "LET count = (FN :{{n :Number}} -> Number = #(WHEN n THEN (count {{n = (n MINUS 1)}}) ELSE n))\n\
             LET r = (count {{n = {depth}}})"
        ),
        2,
    );
    substrate.with(|running| {
        let work = crate::scheduler::Work {
            step: crate::program::run,
            state: crate::program::KBirth::Program {
                program: running.program(),
            },
        };
        let root = running.root();
        let mut scheduler = running.scheduler();
        scheduler
            .run(work, root, crate::scheduler::Placement::Shares)
            .expect("the program runs");
        scheduler.peak_live_cells()
    })
}

#[test]
fn a_self_call_in_tail_position_holds_its_cells_constant_however_deep() {
    // The frame tails its `WHEN` into the evaluator under its contract, the `WHEN` tails its branch,
    // and the call — whose callee returns `Number`, which the contract asks — tails into the next
    // frame, so no frame waits on the one after it.
    // Under Miri one hop past the shallow count is enough to exercise the hop's crossing.
    let (deep, shallow) = if cfg!(miri) { (3, 2) } else { (10_000, 4) };
    assert_eq!(peak_counting_down(deep), peak_counting_down(shallow));
}
