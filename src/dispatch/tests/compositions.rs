//! Code composed at run time, a splice of written quotes: an `EVAL` of it runs under its
//! composition, found by its syntax digest or built, which rests nothing in the agent tier and
//! reports what its code refuses as the load words it.

use std::cell::Cell;

use crate::program::CellSubstrate;
use crate::scheduler::{TIERS, Tiers};
use crate::type_lattice::ADOPT_LAID;
use crate::values::BuildBudget;

use super::super::Koan;
use super::caching::{PRELUDE, SMALLEST, program};
use super::{WRITTEN, assert_code_walked_once, output, run};

/// Run the program of `substrate` to its end, each quote's code walked once.
fn completes(substrate: &mut CellSubstrate) {
    substrate.with(|running| {
        running.ran().expect("the program runs");
        assert_code_walked_once(running.program().shapes());
    });
}

/// What one run of `source` left: what it printed, the drain's tallies, and how many compositions
/// were live at its end.
pub(super) fn composed(source: &str) -> (String, Tiers, usize) {
    WRITTEN.with(|written| written.borrow_mut().clear());
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 4, BuildBudget::default(), output())
            .unwrap_or_else(|error| panic!("the program loads: {error}"));
    TIERS.with(|tiers| tiers.set(Tiers::default()));
    completes(&mut substrate);
    let live = substrate.with(|running| running.scheduler().graph().live_compositions());
    let printed = WRITTEN.with(|written| written.borrow().join("\n"));
    (printed, TIERS.with(Cell::get), live)
}

#[test]
fn an_eval_of_composed_code_runs_as_its_written_quote_does() {
    let (printed, tiers, live) = composed(
        "LET x = 1
LET q = #((LET y = 2) (PRINT (y + $x)))\nLET qs = [q]
EVAL q -> Str
EVAL #($..qs) -> Str",
    );
    assert_eq!(printed, "3\n3");
    assert_eq!((tiers.composed, live), (1, 1));
}

#[test]
fn a_second_eval_of_equal_composed_code_hits_its_composition() {
    let (printed, tiers, live) = composed(
        "LET x = 1
LET q = #(PRINT (2 + $x))\nLET qs = [q]
LET p = #(PRINT (2 + $x))\nLET ps = [p]
EVAL #($..qs) -> Str
EVAL #($..qs) -> Str
EVAL #($..ps) -> Str",
    );
    assert_eq!(printed, "3\n3\n3");
    // Two quotes written apart are one syntax, so one composition.
    assert_eq!((tiers.composed, live), (1, 1));
}

/// What one run of a loop composing code each hop left, under `budget`.
#[derive(Debug, PartialEq, Eq)]
struct Looped {
    printed: String,
    /// The most any step left in its region and its scratch.
    region: usize,
    scratch: usize,
    /// How many compositions the run built and evicted.
    composed: usize,
    evicted: usize,
    /// The unheld bytes of the depot at the run's end.
    unheld: usize,
    /// The nodes adoption laid and the bytes program storage grew by, over the run.
    laid: usize,
    storage: usize,
}

/// Run `source` under `budget`, metered as [`Looped`] says.
fn looped(source: &str, budget: BuildBudget) -> Looped {
    WRITTEN.with(|written| written.borrow_mut().clear());
    let mut substrate = CellSubstrate::load::<Koan>(source, "<test>", 4, budget, output())
        .unwrap_or_else(|error| panic!("the program loads: {error}"));
    TIERS.with(|tiers| tiers.set(Tiers::default()));
    let (laid, storage) = (ADOPT_LAID.with(Cell::get), substrate.storage_bytes());
    completes(&mut substrate);
    let tiers = TIERS.with(Cell::get);
    Looped {
        printed: WRITTEN.with(|written| written.borrow().join("\n")),
        region: tiers.region,
        scratch: tiers.scratch,
        composed: tiers.composed,
        evicted: tiers.evicted,
        unheld: substrate.with(|running| running.scheduler().graph().unheld_bytes()),
        laid: ADOPT_LAID.with(Cell::get) - laid,
        storage: substrate.storage_bytes() - storage,
    }
}

#[test]
fn a_loop_composing_code_each_hop_holds_o1_compositions() {
    // Three quotes composed each hop, under a budget of one and a half compositions: every `EVAL`
    // misses, evicting the least recently used.
    let quotes = "LET q = #(1 + 1)\nLET qs = [q]\nLET r = #(2 + 2)\nLET rs = [r]\nLET s = #(3 + 3)\nLET ss = [s]\n";
    let one = looped(
        &format!("{quotes}EVAL #($..qs) -> Number"),
        BuildBudget::default(),
    );
    let budget = BuildBudget {
        bytes: std::num::NonZeroUsize::new(3 * one.unheld / 2).expect("a composition weighs"),
    };
    let looping = |depth| {
        looped(
            &program(
                depth,
                &format!(
                    "{quotes}EXPR #(LOOP link :(Link | Null)) -> Number = #((MATCH link WITH \
                     #{{Link: ((EVAL #($..qs) -> Number) (EVAL #($..rs) -> Number) \
                     (EVAL #($..ss) -> Number) (LOOP (ATTR it next))), Null: (7)}}))
PRINT (LOOP chain)"
                ),
            ),
            budget,
        )
    };
    let (few, many) = (looping(4), looping(16));
    for run in [&few, &many] {
        assert_eq!(run.printed, "7");
        // Eviction runs at a miss, while the new composition is held: once the run ends, that one
        // lies unheld beside what the budget kept.
        assert!(run.unheld <= budget.bytes.get() + one.unheld, "{run:?}");
        assert_eq!(
            run.storage, 0,
            "a composition lays nothing in program storage"
        );
    }
    // Every hop composes afresh: three misses a hop, each evicting.
    assert_eq!((few.composed, many.composed), (12, 48));
    assert!(many.evicted >= 45, "{many:?}");
    // Region and scratch stay flat with depth. A hop lays one node by adoption, in its own region:
    // the name its three codes read the type their `EVAL` declares through, for their return checks.
    assert_eq!((few.region, few.scratch), (many.region, many.scratch));
    assert_eq!(many.laid - few.laid, 12);
}

#[test]
fn composed_code_that_does_not_type_refuses_at_its_eval_worded_as_the_load() {
    for code in [
        "#((LET x = 1) (LET x = 2))",
        "#((LET y = \"a\") (PRINT (y + 1)))",
        "#(PRINT \\w)",
    ] {
        let written = run(&format!("LET q = {code}\nEVAL q -> Str"));
        let composed = run(&format!(
            "LET q = {code}\nLET qs = [q]\nEVAL #($..qs) -> Str"
        ));
        assert!(written.starts_with("error: "), "`{code}`: {written}");
        // Each fault's trace names its own `EVAL`.
        let message = |printed: &str| printed.split("\n  in `EVAL` ").next().map(str::to_string);
        assert_eq!(message(&composed), message(&written), "`{code}`");
    }
}

#[test]
fn a_composition_rests_nothing_in_the_agent_tier() {
    let (printed, tiers, _) = composed(
        "LET x = 1
LET Alias = Number
LET q = #((LET r = {a = $x}) (NEWTYPE Boxed = :(LIST OF $Alias)) \
         (LET f = (FN :{n :($Alias)} -> Number = #(n + 1))) (PRINT [r (Boxed [1]) (f {n = 2})]))\nLET qs = [q]
EVAL #($..qs) -> Str",
    );
    assert_eq!(printed, "[{a = 1}, Boxed([1]), 3]");
    assert_eq!(tiers.agent, 0);
}

#[test]
fn a_composed_invariant_site_rests_nothing_in_the_agent_tier() {
    let (printed, tiers, _) = composed(
        "LET q = #((SIG Hold FOR ALL #[Elt] = #[(VAL held :Elt)]) (MODULE m = ((LET held = 1))) \
         (LET peek = (FN :{m :Hold} -> Str = #((LET v = (m :| Hold)) (\"x\")))) \
         (PRINT (peek {m = m})) (PRINT (peek {m = m})))\nLET qs = [q]
EVAL #($..qs) -> Str",
    );
    assert_eq!(printed, "x\nx");
    assert_eq!(tiers.agent, 0);
}

/// `OUTER`, a written operator keyed on a module, whose invariant site reads it as a `Holder`.
const OUTER: &str = "EXPR #(OUTER m :Holder) -> Number = #((LET w = (m :| Holder)) (7))\n";

#[test]
fn a_composed_asker_calling_a_written_keyed_operator_settles_it() {
    let (printed, _, _) = composed(&format!(
        "{PRELUDE}{OUTER}LET q = #((MODULE m = ((LET held = 1))) (PRINT $(OUTER m)))\nLET qs = [q]
EVAL #($..qs) -> Str"
    ));
    assert_eq!(printed, "7");
}

#[test]
fn a_written_callee_under_the_root_bound_to_a_composed_module_lays_nothing_in_the_agent_tier() {
    let (printed, tiers, _) = composed(&format!(
        "{PRELUDE}{OUTER}LET f = (FN :{{n :Number}} -> Number = #(n))
LET x = (f {{n = 1}})
LET q = #((MODULE m = ((LET held = $x))) (PRINT $(OUTER m)))\nLET qs = [q]
EVAL #($..qs) -> Str"
    ));
    assert_eq!(printed, "7");
    assert_eq!(tiers.agent, 0);
}

#[test]
fn a_derived_type_under_a_composition_is_minted_once_per_binding_event() {
    let minted = |evals: usize| {
        let source = format!(
            "LET x = 1\nLET q = #((LET r = {{a = $x}}) (PRINT r))\nLET qs = [q]\n{}",
            "EVAL #($..qs) -> Str\n".repeat(evals)
        );
        let laid = ADOPT_LAID.with(Cell::get);
        let (_, tiers, _) = composed(&source);
        assert_eq!(tiers.composed, 1);
        ADOPT_LAID.with(Cell::get) - laid
    };
    let (once, twice) = (minted(1), minted(2));
    assert!(once > 0, "the record over `$x` is a term the frame mints");
    // Each `EVAL` is its own binding event, whose activation walk mints the composition's terms once.
    assert_eq!(twice, 2 * once);
}

/// What the calls of `f`, a function composed code returns beside `unused` more functions whose
/// types are over the `$` name it splices too, left once `calls` of them ran: the types their
/// frames found their chains lacking, and the nodes the run laid.
fn lazily(unused: usize, calls: usize) -> (usize, usize) {
    let mut code = String::from("#(");
    for at in 0..unused {
        code.push_str(&format!(
            "(LET u{at} = (FN :{{s :Str}} -> :{{a{at} :($Alias)}} = #((LET r :{{a{at} :($Alias)}} = {{a{at} = 1}}) (r)))) "
        ));
    }
    code.push_str("(FN :{n :Number} -> :{b :($Alias)} = #((LET r :{b :($Alias)} = {b = n}) (r))))");
    let source = format!(
        "LET Alias = Number\nLET q = {code}\nLET qs = [q]\nLET f = (EVAL #($..qs) -> :(FN :{{n :Number}} -> :{{b :Number}}))\n{}",
        "PRINT (f {n = 1})\n".repeat(calls)
    );
    crate::scope::TERM_PROBES.with(|probes| probes.set(0));
    let laid = ADOPT_LAID.with(Cell::get);
    let (printed, tiers, _) = composed(&source);
    assert_eq!(printed, vec!["{b = 1}"; calls].join("\n"));
    assert_eq!(tiers.composed, 1);
    (
        crate::scope::TERM_PROBES.with(Cell::get),
        ADOPT_LAID.with(Cell::get) - laid,
    )
}

/// A frame of composed code closes a path read off a view of a module the code builds: the types
/// of the module's record, which the composition's own walk interned, are minted as it reads them.
#[test]
fn a_frame_under_a_composition_reads_a_path_off_a_view_it_builds() {
    let body = |built: &str| {
        format!(
            "LET ones = [#(1)]\nLET q = #(\n  \
             SIG Collection FOR ALL #[Set] = #[(VAL empty :Set)]\n  \
             {built}\n  \
             EXPR #(FRESH elem :Number) -> Str = #(\n    \
             (LET made = (MAKE elem))\n    \
             (LET kept :(made.Set) = made.empty)\n    \
             (PRINT kept))\n  \
             FRESH 7\n  $..ones\n)\nPRINT (EVAL (BUILD q) -> Number)"
        )
    };
    let make = |result: &str| {
        format!(
            "EXPR #(MAKE elem :Number) -> Collection = #(\n    \
             (MODULE built OVER #[elem] = (LET empty = elem))\n    ({result}))"
        )
    };
    for (result, printed) in [("built :| Collection", "Set(7)\n1"), ("built", "7\n1")] {
        let (output, tiers, _) = composed(&body(&make(result)));
        assert_eq!(output, printed, "{result}");
        assert_eq!(tiers.composed, 1);
    }
}

/// What `statements`, the lines of a quote a `$..` splice makes code composed at run time, print
/// under an `EVAL`, or the refusal they stop with, its trace left out.
fn spliced(statements: &[&str]) -> String {
    let (output, ..) = composed(&format!(
        "LET ones = [#(1)]\nLET q = #(\n  {}\n  $..ones\n)\nEVAL (BUILD q) -> Number",
        statements.join("\n  ")
    ));
    output
}

/// A quote composed code writes is refused at its own `EVAL`, as one the program writes is: its
/// refusal is the code shape's, not the composition's.
#[test]
fn a_quote_composed_code_writes_is_refused_at_its_eval() {
    let code = "LET code = #((PRINT \"inside\") (LET x :Number = \"s\"))";
    let refused = spliced(&[code, "PRINT \"before\"", "EVAL code -> Str"]);
    assert!(refused.starts_with("before\n"), "{refused}");
    assert!(
        refused.contains("this value is Str, which can never satisfy its annotation Number"),
        "{refused}"
    );
    assert_eq!(
        spliced(&[code, "PRINT (EVAL code -> Str EXCEPT #(it.kind))"]),
        "Shape"
    );
}

/// A quote composed code writes carries its code's type into each frame that reads it: one open at
/// a `\` name, which no type expression of the code spells, is minted where the quote is born.
#[test]
fn a_quote_composed_code_writes_is_passed_at_its_own_type() {
    let refused = spliced(&[
        "LET y = 10",
        "EXPR #(RUN code :Code) -> Number = #(EVAL code -> Number)",
        "PRINT (RUN #(1 + \\y))",
    ]);
    assert!(refused.contains("unbound name 'y'"), "{refused}");
}

/// A name of the type a module binder carries has ends of its own, which a binding is written into:
/// composed code passing a module's member to an `EVAL` mints them with the name.
#[test]
fn a_carried_names_ends_resolve_under_a_composition() {
    assert_eq!(
        spliced(&[
            "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]",
            "MODULE ints = (LET zero = 7)",
            "EXPR #(READ m :Counter) -> Number = #(EVAL #(LET go :Number = $m.zero) -> Number)",
            "PRINT (READ ints)",
        ]),
        "7"
    );
}

#[test]
fn a_frame_under_a_composition_probes_no_term_it_does_not_read() {
    // A call's frame mints what its reads name and nothing else, so a composition naming eight
    // more types costs each call nothing more.
    let per_call = |unused: usize| {
        let (once, twice) = (lazily(unused, 1), lazily(unused, 2));
        (twice.0 - once.0, twice.1 - once.1)
    };
    assert_eq!(per_call(8), per_call(0));
}

/// What one run of `source` under the smallest budget printed, with how many compositions it built.
pub(super) fn smallest(source: &str) -> (String, Tiers) {
    WRITTEN.with(|written| written.borrow_mut().clear());
    let mut substrate = CellSubstrate::load::<Koan>(source, "<test>", 4, SMALLEST, output())
        .unwrap_or_else(|error| panic!("the program loads: {error}"));
    TIERS.with(|tiers| tiers.set(Tiers::default()));
    completes(&mut substrate);
    let printed = WRITTEN.with(|written| written.borrow().join("\n"));
    (printed, TIERS.with(Cell::get))
}

#[test]
fn a_composition_evicted_and_rebuilt_gives_its_functions_the_same_identity() {
    let (printed, tiers) = smallest(
        "LET q = #(FN :{n :Number} -> Number = #(n + 1))\nLET qs = [q]
LET p = #(PRINT 0)\nLET ps = [p]
LET f = (EVAL #($..qs) -> :(FN :{n :Number} -> Number))
EVAL #($..ps) -> Str
LET g = (EVAL #($..qs) -> :(FN :{n :Number} -> Number))
PRINT (f == g)
EVAL #($..ps) -> Str
PRINT (f {n = 1})",
    );
    // `p`'s miss evicts `q`'s composition, which `g`'s rebuilds; then `p`'s evicts it again, and
    // the call of `f` rebuilds it from the root `f` keeps. Each miss bounces once with its syntax.
    assert_eq!(printed, "0\ntrue\n0\n2");
    assert_eq!((tiers.composed, tiers.bounced), (5, 5));
}

#[test]
fn build_after_an_eviction_rebuilds_the_composition() {
    let (printed, tiers) = smallest(
        "LET a = [#(PRINT 1)]
LET b = [#(PRINT 0)]
LET built = (BUILD #($..a))
EVAL #($..b) -> Str
LET again = (BUILD #($..a))
PRINT (built == again)
EVAL again -> Str",
    );
    // `b`'s miss evicts the composition `a`'s first `BUILD` built, which the second rebuilds and
    // the `EVAL` finds.
    assert_eq!(printed, "0\ntrue\n1");
    assert_eq!(tiers.composed, 3);
}

#[test]
fn a_quote_born_of_composed_code_runs_under_its_composition() {
    let (printed, tiers) = smallest(
        "LET q = #((LET inner = #(PRINT 5)) (EVAL inner -> Str) (inner))\nLET qs = [q]
LET p = #(PRINT 0)\nLET ps = [p]
LET i = (EVAL #($..qs) -> Expression)
EVAL #($..ps) -> Str
EVAL i -> Str
PRINT i",
    );
    // The quote keeps its syntax inside its root's, so it outlives its composition.
    assert_eq!(printed, "5\n0\n5\nPRINT 5");
    assert_eq!(tiers.composed, 3);
}

#[test]
fn a_using_over_a_quote_born_of_composed_code_fills_its_holes() {
    let source = |eval: &str| {
        format!(
            "LET q = #((LET inner = #(PRINT (x + 1))) (inner))\nLET qs = [q]
LET p = #(PRINT 0)\nLET ps = [p]
LET i = ({eval} -> Expression)
EVAL #($..ps) -> Str
LET j = (i USING {{x = 4}})
EVAL j -> Str"
        )
    };
    let (printed, tiers) = smallest(&source("EVAL #($..qs)"));
    // `p`'s miss evicts `q`'s composition between the birth of `i` and the `USING`, which
    // rebuilds it to fill the hole there; `j`'s syntax holds the filled mark, so its `EVAL` builds
    // a composition of its own.
    assert_eq!(printed, "0\n5");
    assert_eq!(printed, smallest(&source("EVAL q")).0);
    assert_eq!((tiers.composed, tiers.bounced), (4, 4));
}

#[test]
fn a_module_born_of_composed_code_reads_as_one_written() {
    let source = |eval: &str| {
        format!(
            "SIG Holds = #[(VAL y :Number)]\nLET q = #((MODULE m = ((LET x = 1) (LET y = 2))) (m))\nLET qs = [q]\nLET m = ({eval} -> Holds)\nPRINT m.y"
        )
    };
    assert_eq!(run(&source("EVAL q")), "2");
    assert_eq!(run(&source("EVAL #($..qs)")), "2");
}

#[test]
fn a_call_of_a_function_born_of_composed_code_reads_its_compositions_types() {
    let (printed, tiers, _) = composed(
        "LET Alias = Number
LET q = #((LET g = (FN :{n :($Alias)} -> Number = #(n + 1))) (g))\nLET qs = [q]
LET f = (EVAL #($..qs) -> :(FN :{n :Number} -> Number))
PRINT (f {n = 1})
PRINT (f {n = 2})",
    );
    assert_eq!(printed, "2\n3");
    assert_eq!(tiers.agent, 0);
}

/// A nominal declared over a `$` type the composition cannot see is declared by the frame at its
/// declaring statement, as the written quote's is, and rests nothing in the agent tier.
#[test]
fn a_composed_declared_nominal_is_minted_at_its_declaring_statement() {
    let source = |eval: &str| {
        format!(
            "LET Alias = Number\nLET q = #((NEWTYPE Boxed = :(LIST OF $Alias)) (PRINT (Boxed [1, 2])))\nLET qs = [q]\n{eval} -> Str"
        )
    };
    let (composed, tiers, _) = composed(&source("EVAL #($..qs)"));
    assert_eq!(composed, run(&source("EVAL q")));
    assert_eq!(composed, "Boxed([1, 2])");
    assert_eq!(tiers.agent, 0);
}

/// What one run of `source` left under `budget`: what it printed, and the drain's tallies.
fn ran_budget(source: &str, budget: BuildBudget) -> (String, Tiers) {
    WRITTEN.with(|written| written.borrow_mut().clear());
    let mut substrate = CellSubstrate::load::<Koan>(source, "<test>", 4, budget, output())
        .unwrap_or_else(|error| panic!("the program loads: {error}"));
    TIERS.with(|tiers| tiers.set(Tiers::default()));
    completes(&mut substrate);
    let printed = WRITTEN.with(|written| written.borrow().join("\n"));
    (printed, TIERS.with(Cell::get))
}

/// `PEEK`'s code: a `SIG` and a function viewing a module as one.
const PEEK: &str = "(SIG Hold FOR ALL #[Elt] = #[(VAL held :Elt)]) \
                    (LET peek = (FN :{m :Module} -> :{h :Any} = #((LET v = (m :| Hold)) ({h = v.held}))))";

/// A signature over what a module holds, which [`FRESH`] views its module as.
const HOLDER: &str = "SIG Holder FOR ALL #[Elt] = #[(VAL held :Elt)]\n";

/// A module whose `MODULE` is composed where it is born, its body spliced in: no shape the load
/// builds holds it, so only its composition computes its tree. It needs [`HOLDER`] before it.
const FRESH: &str = "LET body = [#(((LET held = 1)))]\n\
                     LET m = (EVAL #((MODULE m = $..body) (m)) -> (Holder WITH {Elt = Number}))\n";

#[test]
fn a_callable_born_in_composed_code_runs_under_its_composition() {
    let (printed, _) = ran_budget(
        &format!(
            "LET q = #({PEEK} (MODULE m = ((LET held = 1))) (PRINT (peek {{m = m}})) \
             (PRINT (peek {{m = m}})))\nLET qs = [q]\nEVAL #($..qs) -> Str"
        ),
        BuildBudget::default(),
    );
    assert_eq!(printed, "{h = Elt(1)}\n{h = Elt(1)}");
}

#[test]
fn a_call_under_a_composition_rests_nothing_in_the_agent_tier() {
    let source = |eval: &str| {
        format!(
            "LET q = #({PEEK} (MODULE m = ((LET held = 1))) (PRINT (peek {{m = m}})))\nLET qs = [q]\n\
             {eval} -> Str"
        )
    };
    let (printed, tiers) = ran_budget(&source("EVAL #($..qs)"), BuildBudget::default());
    assert_eq!(printed, run(&source("EVAL q")));
    assert_eq!(tiers.agent, 0);
}

#[test]
fn a_call_binding_a_module_another_composition_computed_runs_under_its_own() {
    let (printed, tiers) = ran_budget(
        &format!(
            "{HOLDER}{FRESH}LET q = #({PEEK} (peek))\nLET qs = [q]\nLET peek = (EVAL #($..qs) -> :(FN :{{m :Module}} -> :{{h :Any}}))\n\
             PRINT (peek {{m = m}})\nPRINT (peek {{m = m}})"
        ),
        BuildBudget::default(),
    );
    assert_eq!(printed, "{h = Elt(1)}\n{h = Elt(1)}");
    assert_eq!(tiers.agent, 0);
}

#[test]
fn compositions_evicted_under_the_smallest_budget_are_rebuilt_from_a_bounce() {
    let (printed, tiers) = ran_budget(
        &format!(
            "{HOLDER}{FRESH}LET q = #({PEEK} (peek))\nLET qs = [q]\nLET peek = (EVAL #($..qs) -> :(FN :{{m :Module}} -> :{{h :Any}}))\n\
             PRINT (peek {{m = m}})\nPRINT (peek {{m = m}})\nLET p = #(PRINT 0)\nLET ps = [p]\n\
             EVAL #($..ps) -> Str"
        ),
        SMALLEST,
    );
    assert_eq!(printed, "{h = Elt(1)}\n{h = Elt(1)}\n0");
    // Each composition is built over the syntax a bounce copied.
    assert_eq!(tiers.composed, tiers.bounced);
}

#[test]
fn a_written_callee_bound_to_a_composed_module_lays_nothing_in_the_agent_tier() {
    let (printed, tiers) = ran_budget(
        &format!("{PRELUDE}{OUTER}{FRESH}PRINT (OUTER m)"),
        BuildBudget::default(),
    );
    assert_eq!(printed, "7");
    assert_eq!(tiers.agent, 0);
}

#[test]
fn composed_code_gets_a_binding_graph_of_its_own_and_refused_code_none() {
    let (_, tiers, _) = composed(
        "LET x = 1
LET q = #((LET y = 2) (PRINT (y + $x)))\nLET qs = [q]
EVAL #($..qs) -> Str",
    );
    assert_eq!((tiers.composed, tiers.graphs), (1, 1));
    let (printed, tiers, _) =
        composed("LET q = #((LET x = 1) (LET x = 2))\nLET qs = [q]\nEVAL #($..qs) -> Str");
    assert!(printed.starts_with("error: "), "{printed}");
    assert_eq!((tiers.composed, tiers.graphs), (1, 0));
}

/// A quote's callable whose recursion builds a type over itself refuses the load, though no `EVAL`
/// runs the quote as written: its self-call selects from its own key alone, as the same text
/// outside a quote does.
#[test]
fn a_recursion_in_a_quote_building_a_type_over_itself_refuses_the_load() {
    for running in [
        "",
        "\nEVAL q -> Number",
        "\nLET qs = [q]\nEVAL #($..qs) -> Number",
    ] {
        let printed = super::run(&format!(
            "\
LET q = #(
  EXPR FOR ALL #[Item] #(DEEPEN y :Item) -> Number = #(DEEPEN [y])
  1
)
PRINT \"loaded\"{running}"
        ));
        assert_eq!(
            printed,
            "load: <test>:2:55: each turn of the recursion through (DEEPEN [y]) builds the type of \
             `Item` over itself: declare `Item` at a recursive type"
        );
    }
}

/// What one run of `source` printed, with how many times the answer function ran for an instance
/// of a live composition's graph.
fn composed_runs(source: &str) -> (String, u64) {
    WRITTEN.with(|written| written.borrow_mut().clear());
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 4, BuildBudget::default(), output())
            .unwrap_or_else(|error| panic!("the program loads: {error}"));
    completes(&mut substrate);
    let runs = substrate.with(|running| running.scheduler().graph().composed_runs());
    (WRITTEN.with(|written| written.borrow().join("\n")), runs)
}

#[test]
fn a_loop_in_composed_code_finds_its_instance_after_the_first_hop() {
    // Each hop of `WALK` binds `m` to `ints`, whose `held` selects `TELL`'s candidate: the first
    // hop's entry makes the instance of the composition's graph there, and every later hop finds
    // it filed, so the answer functions run as often over four hops as over sixteen.
    let source = |depth: u32| {
        let mut chain = String::from("null");
        for _ in 0..depth {
            chain = format!("(Chain {{next = {chain}}})");
        }
        format!(
            "LET q = #(\n  (NEWTYPE Chain = :{{next :(Chain | Null)}})\n  \
             (SIG Hold FOR ALL #[Elt] = #[(VAL held :Elt)])\n  \
             (MODULE ints = ((LET held = 1)))\n  \
             (EXPR #(TELL x :Number) -> Str = #(\"num\"))\n  \
             (EXPR #(TELL x :Str) -> Str = #(\"str\"))\n  \
             (EXPR FOR ALL #[Kind] #(TELL x :Kind) -> Str = #(\"other\"))\n  \
             (EXPR #(WALK m :Hold link :(Chain | Null)) -> Number = #((MATCH link WITH \
             #{{Chain: ((PRINT (TELL m.held)) (WALK m (ATTR it next))), Null: (7)}})))\n  \
             (WALK ints {chain}))\nLET qs = [q]\nEVAL #($..qs) -> Number"
        )
    };
    let [(few, few_runs), (many, many_runs)] = [4, 16].map(|depth| composed_runs(&source(depth)));
    assert_eq!(few, ["num"; 4].join("\n"));
    assert_eq!(many, ["num"; 16].join("\n"));
    assert!(few_runs > 0, "the first hop makes the instance");
    assert_eq!(few_runs, many_runs, "every later hop finds it filed");
}
