//! A keyworded self-call in tail position hops to the callee's frame: however deep the recursion,
//! the cells live at once stay constant, through `MATCH` arms in tail position too. A call by name,
//! in tail position or not, binds each parameter to the field of its argument record the parameter
//! names. A frame parks only on the frames it spawns: every other part runs in its own step.

use std::cell::Cell;

use crate::program::{CellSubstrate, KBirth, KBundle, KState, run as body};
use crate::scheduler::{Action, BORN, FRAMES, PARKS, Placement, Step, StepError, Work};

use super::super::Koan;
use super::{output, run};
use crate::values::BuildBudget;

/// A program whose `WALK` follows a chain of `depth` links, each a newtype over a record naming the
/// next, to the `null` at its end — matching the link by its type, and calling itself by keyword as
/// its `Link` arm's last statement.
fn chain(depth: u32) -> String {
    let mut source = String::from(
        "NEWTYPE Link = :{next :(Link | Null)}\n\
         EXPR #(WALK link :(Link | Null)) -> Str = \
         #(MATCH link WITH #{Link: (WALK (ATTR it next)), Null: (\"done\")})\n\
         LET link0 = null\n",
    );
    for at in 1..=depth {
        source.push_str(&format!(
            "LET link{at} = (Link {{next = link{}}})\n",
            at - 1
        ));
    }
    source.push_str(&format!("PRINT (WALK link{depth})"));
    source
}

/// The most cells live at once while the walk of a `depth`-link chain runs.
fn peak_walking(depth: u32) -> usize {
    peak_of(&chain(depth))
}

/// The most cells live at once while `source` runs.
pub(super) fn peak_of(source: &str) -> usize {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 2, BuildBudget::default(), output())
            .unwrap_or_else(|error| panic!("the program loads: {error}"));
    substrate.with(|running| {
        let work = Work {
            step: body,
            state: KBirth::Program {
                program: running.program(),
            },
        };
        let root = running.root();
        let mut scheduler = running.scheduler();
        scheduler
            .run(work, root, Placement::Shares)
            .expect("the program runs");
        scheduler.peak_live_cells()
    })
}

#[test]
fn a_keyworded_self_call_in_tail_position_holds_its_cells_constant_however_deep() {
    // The frame runs its `MATCH` in tail position under its contract, and the `Link` arm its call;
    // the evaluator selects `WALK` again, whose declared `Str` the contract asks, and hops to its
    // frame.
    // Under Miri one hop past the shallow walk is enough to exercise the hop's crossing.
    let (deep, shallow) = if cfg!(miri) { (3, 2) } else { (10_000, 4) };
    assert_eq!(peak_walking(deep), peak_walking(shallow));
}

/// What each frame of a [`countdown`] runs before its `MATCH`: a module over the link it is handed,
/// viewed opaquely, so each hop holds different content and mints its view's carrier.
const VIEW: &str = "(MODULE m OVER #[link] = (LET held = link)) (LET seen = (m :| Holder))";

/// [`VIEW`]'s module, viewed at a signature with no head parameter: the same work, its content's
/// digest included, less the minting.
const PLAIN: &str = "(MODULE m OVER #[link] = (LET held = link)) (LET seen = (m :| Plain))";

/// A program whose `COUNTDOWN` follows a chain of `depth` links as `WALK` does, running `body`
/// in each frame, the one at the `null` included. `call` false leaves the chain unwalked, so the
/// difference prices the walk.
fn countdown(depth: u32, body: &str, call: bool) -> String {
    let mut source = format!(
        "SIG Holder FOR ALL #[Elt] = #[(VAL held :Elt)]\n\
         SIG Plain = #[(VAL held :Any)]\n\
         NEWTYPE Link = :{{next :(Link | Null)}}\n\
         EXPR #(COUNTDOWN link :(Link | Null)) -> Str = \
         #({body} (MATCH link WITH #{{Link: (COUNTDOWN (ATTR it next)), Null: (\"done\")}}))\n\
         LET link0 = null\n"
    );
    for at in 1..=depth {
        source.push_str(&format!(
            "LET link{at} = (Link {{next = link{}}})\n",
            at - 1
        ));
    }
    if call {
        source.push_str(&format!("PRINT (COUNTDOWN link{depth})"));
    }
    source
}

thread_local! {
    /// What [`branch_length`] read.
    static BRANCH: Cell<usize> = const { Cell::new(0) };
}

/// A root work over the top level's resting view: it records the root cell's branch length.
fn branch_length<'graph>(
    step: Step<'_, 'graph, '_, '_, '_, '_, KBundle>,
) -> Action<'graph, KBundle> {
    let (step, state) = step.state();
    let KState::Born(birth @ KBirth::Inspect { .. }) = state else {
        return step.failed(StepError::Refused);
    };
    BRANCH.with(|branch| {
        branch.set(
            step.header()
                .get()
                .and_then(|header| header.branch())
                .map_or(0, |branch| branch.len()),
        )
    });
    step.leave(birth)
}

/// What one walk of a countdown leaves: the most cells live at once, the heap allocations the
/// walk made, the root's length before and after it, and the root cell's branch length after.
struct Walk {
    peak: usize,
    allocations: u64,
    root: [usize; 2],
    branch: usize,
}

/// The heap allocations `running.ran()` makes over `source`.
fn run_allocations(source: &str) -> u64 {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 2, BuildBudget::default(), output())
            .unwrap_or_else(|error| panic!("the countdown loads: {error}"));
    let before = crate::tests::allocation_count();
    substrate
        .with(|running| running.ran())
        .expect("the countdown runs");
    crate::tests::allocation_count() - before
}

/// One walk of a `depth`-link countdown running `body`, its allocations net of the same program
/// run without the walk.
fn walking(depth: u32, body: &str) -> Walk {
    let source = countdown(depth, body, true);
    let peak = peak_of(&source);
    let mut substrate =
        CellSubstrate::load::<Koan>(&source, "<test>", 2, BuildBudget::default(), output())
            .unwrap_or_else(|error| panic!("the countdown loads: {error}"));
    let before = substrate.with(|running| running.program().tiers().frozen.len());
    substrate
        .with(|running| running.ran())
        .expect("the countdown runs");
    let after = substrate.with(|running| running.program().tiers().frozen.len());
    substrate
        .with(|running| running.inspect(branch_length))
        .expect("the inspection runs");
    let allocations = run_allocations(&source) - run_allocations(&countdown(depth, body, false));
    Walk {
        peak,
        allocations,
        root: [before, after],
        branch: BRANCH.with(Cell::get),
    }
}

#[test]
fn a_fresh_loop_viewing_a_new_module_each_hop_holds_its_types_flat() {
    // Each hop's frame is a cell of its own, so the carrier it mints lives in that frame's branch
    // and dies with it. A koan hop costs the heap a few allocations whatever it does, and a view's
    // digest of the module more as the chain it captures deepens, so the minting is priced as the
    // view's cost over a view minting nothing: the same per hop at both depths.
    let (few, many) = if cfg!(miri) { (2, 4) } else { (64, 512) };
    let [viewed_few, viewed_many] = [few, many].map(|depth| walking(depth, VIEW));
    let [plain_few, plain_many] = [few, many].map(|depth| walking(depth, PLAIN));
    assert_eq!(
        viewed_many.peak, viewed_few.peak,
        "a hop releases its predecessor"
    );
    assert_eq!(
        viewed_few.root[0], viewed_few.root[1],
        "the run writes no root"
    );
    assert_eq!(
        viewed_many.root, viewed_few.root,
        "the load's types are the depth's"
    );
    assert_eq!(
        [viewed_few.branch, viewed_many.branch],
        [0, 0],
        "no carrier reaches the root cell's branch"
    );
    let minting = |viewed: &Walk, plain: &Walk| viewed.allocations - plain.allocations;
    let (per_few, per_many) = (
        minting(&viewed_few, &plain_few),
        minting(&viewed_many, &plain_many),
    );
    // A bump claims chunks as its bytes double, so the two depths may differ by a handful of
    // allocations that grow with the log of the depth, never with it.
    let slack = u64::from(many.ilog2()) * u64::from(few);
    assert!(
        per_many * u64::from(few) <= per_few * u64::from(many) + slack,
        "minting costs {per_many} over {many} hops against {per_few} over {few}"
    );
}

/// `PICK` at `Number`, at `Str` and at anything: which one runs for a value typed by a carrier is
/// its binding's, and the widest takes whatever the carrier is.
const PICK: &str = "EXPR #(PICK x :Number) -> Str = #(\"n\")\n\
                    EXPR #(PICK x :Str) -> Number = #(1)\n\
                    EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Str = #(\"any\")\n";

/// `RUNS`, keyed on `k` — its [`PICK`] reads `k`'s carrier — which hops into itself down the chain,
/// and `GO`, which tails into `RUNS` by name.
const RUNS: &str = "EXPR #(RUNS k :Counter link :Link) -> Number = \
                    #((PRINT (PICK k.zero)) (MATCH (ATTR link next) WITH \
                    #{Link: (RUNS k it), Null: (7)}))\n\
                    LET go = (FN :{k :Counter} -> Number = #(RUNS k chain))\n";

/// Run `source` over a chain of `depth` links: what it printed, and how many tail calls decided at
/// the call whether they keep their frame's contract.
fn routed(depth: u32, source: &str) -> (String, usize) {
    use crate::dispatch::evaluate::DERIVED;
    DERIVED.with(|derived| derived.set(0));
    let ran = super::caching::ran_under(depth, source, BuildBudget::default());
    (ran.printed, DERIVED.with(Cell::get))
}

#[test]
fn a_tail_call_reads_its_route_and_derives_none() {
    // `GO`'s call by name and each `RUNS` hop read whether they keep the contract off their route.
    let (printed, derived) = routed(4, &format!("{PICK}{RUNS}PRINT (go {{k = ints}})\n"));
    assert_eq!(printed, format!("{}7", "n\n".repeat(4)));
    assert_eq!(derived, 0);
    // A parameter declared at a function type is the name of what its value carries: the frame's
    // binding decides the call.
    let named =
        "EXPR #(VIA f :(FN :{k :Counter} -> Number)) -> Number = #(f {k = ints})\nPRINT (VIA go)\n";
    let (printed, derived) = routed(4, &format!("{PICK}{RUNS}{named}"));
    assert_eq!(printed, format!("{}7", "n\n".repeat(4)));
    assert_eq!(derived, 0);
    // A call of a function no name stands for, a field typed at a union of two function types that
    // each take `ints`, decides at the call.
    let unknown = "SIG Zeroed = #[(VAL zero :Number)]\n\
                   EXPR #(VIA r :{f :((FN :{k :Counter} -> Number) | (FN :{k :Zeroed} -> Number))}) \
                   -> Number = #(r.f {k = ints})\nPRINT (VIA {f = go})\n";
    let (printed, derived) = routed(4, &format!("{PICK}{RUNS}{unknown}"));
    assert_eq!(printed, format!("{}7", "n\n".repeat(4)));
    assert_eq!(derived, 1);
}

#[test]
fn a_call_by_name_binds_each_parameter_to_the_field_it_names_past_a_hidden_one() {
    // Each argument record stores a field its type hides, sorting before a field it names.
    let source = "LET f = (FN :{x :Number} -> Number = #(x))\n\
                  PRINT (f ({x = 1, y = 3} :! :{x :Number}))\n\
                  PRINT (f ({a = 5, x = 7} :! :{x :Number}))\n\
                  LET g = (FN :{y :Number} -> Number = #(y))\n\
                  PRINT (g ({x = 5, y = 7} :! :{y :Number}))\n";
    assert_eq!(super::run(source), "1\n7\n7");
    // In tail position the call hops, and its successor binds by name too.
    let tail = "LET h = (FN :{x :Number, z :Number} -> Number = #(z))\n\
                LET k = (FN :{r :{x :Number, z :Number}} -> Number = #(h r))\n\
                PRINT (k {r = ({a = 5, x = 7, y = 1, z = 9} :! :{x :Number, z :Number})})\n\
                LET f = (FN :{x :Number} -> Number = #(x))\n\
                LET g = (FN :{r :{x :Number}} -> Number = #(f r))\n\
                PRINT (g {r = ({a = 5, x = 7} :! :{x :Number})})\n";
    assert_eq!(super::run(tail), "9\n7");
}

/// A program whose `DOWN` counts down a `Nat` chain of `depth` links through `body`'s `MATCH` arms.
fn nat_chain(depth: u32, body: &str) -> String {
    let mut source = format!(
        "UNION Nat = #{{Zero: Null, Succ: Nat}}\n\
         EXPR #(DOWN n :Nat) -> Str = #({body})\n\
         LET n0 = (Nat.Zero null)\n"
    );
    for at in 1..=depth {
        source.push_str(&format!("LET n{at} = (Nat.Succ n{})\n", at - 1));
    }
    source.push_str(&format!("PRINT (DOWN n{depth})"));
    source
}

#[test]
fn a_recursion_through_tail_arms_holds_its_cells_constant_however_deep() {
    // The frame runs its `MATCH` in tail position under its contract, the `MATCH` its arm, and
    // the arm its call, which hops to `DOWN`'s next frame.
    let (deep, shallow) = if cfg!(miri) { (3, 2) } else { (256, 8) };
    for body in [
        "MATCH n UNDER Nat WITH #{Zero: (\"done\"), Succ: (DOWN it)}",
        "MATCH n UNDER Nat WITH #{Zero: (\"done\"), \
         Succ: (MATCH it UNDER Nat WITH #{Zero: (\"one\"), Succ: (DOWN it)})}",
    ] {
        assert_eq!(
            peak_of(&nat_chain(deep, body)),
            peak_of(&nat_chain(shallow, body)),
            "{body}"
        );
    }
    // An arm whose last statement binds waits on its call, so each round holds a frame.
    let bound = "MATCH n UNDER Nat WITH #{Zero: (\"done\"), Succ: ((LET r = (DOWN it)) (r))}";
    assert!(peak_of(&nat_chain(deep, bound)) > peak_of(&nat_chain(shallow, bound)));
}

#[test]
fn an_arm_owes_its_frames_contract_whether_or_not_it_tails() {
    // An arm whose last statement binds runs as a child, and the `MATCH` holds its value to the
    // contract; a tail arm owes the contract itself. The load reads nothing of the code `PIN` is
    // handed, so the run checks the value `pin` returns.
    for arms in [
        "#{Number: (LET r = it), _: (LET r = \"s\")}",
        "#{Number: (it), _: (\"s\")}",
    ] {
        let f = format!(
            "EXPR #(PIN code :Code) -> :(FN :{{x :(Number | Str)}} -> Number) = \
             #(FN :{{x :(Number | Str)}} -> Number = code)\n\
             LET pin = (PIN #(MATCH x WITH {arms}))\n"
        );
        assert_eq!(super::run(&format!("{f}PRINT (pin {{x = 1}})")), "1");
        assert_eq!(
            super::run(&format!("{f}PRINT (pin {{x = \"t\"}})")),
            "error: :(FN :{x :(Number | Str)} -> Number) returned Str, which does not satisfy Number\n  in :(FN :{x :(Number | Str)} -> Number) (pin {x = \"t\"}) at <test>:3:7"
        );
    }
}

#[test]
fn a_tail_arms_call_reads_its_route_and_derives_none() {
    // Each hop of `RUNS` into itself is a tail arm's call, which reads its route.
    let runs = "EXPR #(RUNS k :Counter link :(Link | Null)) -> Number = #(MATCH link WITH \
                #{Link: ((PRINT (PICK k.zero)) (RUNS k (ATTR it next))), Null: (7)})\n\
                LET go = (FN :{k :Counter} -> Number = #(RUNS k chain))\n";
    let (printed, derived) = routed(4, &format!("{PICK}{runs}PRINT (go {{k = ints}})\n"));
    assert_eq!(printed, format!("{}7", "n\n".repeat(4)));
    assert_eq!(derived, 0);
}

#[test]
fn a_match_in_a_frame_called_through_a_barrier_runs_its_arm_as_a_child() {
    // The frame does not tail, so its value crosses the barrier, which hides `y`.
    let source = "SIG Shower = #[(VAL show :(FN :{} -> :{x :Number}))]\n\
                  MODULE m = (LET show = (FN :{} -> :{x :Number, y :Str} = \
                  #(MATCH 1 WITH #{Number: ({x = 1, y = \"leak\"})})))\n\
                  LET v = (m :| Shower)\nPRINT (v.show {})";
    assert_eq!(super::run(source), "{x = 1}");
}

/// The cells born, the frames among them and the parks handled while `defs` and `main` run, past
/// what `defs` counts printing `0`; `main` must print `printed`.
fn counted_past_baseline(defs: &str, main: &str, printed: &str) -> [usize; 3] {
    let counted = |main: &str, expected: &str| {
        BORN.with(|born| born.set(0));
        FRAMES.with(|frames| frames.set(0));
        PARKS.with(|parks| parks.set(0));
        assert_eq!(run(&format!("{defs}{main}")), expected);
        [
            BORN.with(Cell::get),
            FRAMES.with(Cell::get),
            PARKS.with(Cell::get),
        ]
    };
    let (ran, baseline) = (counted(main, printed), counted("PRINT 0\n", "0"));
    [0, 1, 2].map(|at| ran[at] - baseline[at])
}

#[test]
fn a_frame_parks_only_on_the_frames_it_spawns() {
    // `BODY` spawns four frames — `ID` in the hoisted block, `ID` in `e`, and `ID` twice in the
    // tie — and tails into a fifth from its tail arm. Every other part runs in its own step.
    let defs = "MODULE lib = (LET h = 1)\n\
                EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)\n\
                EXPR #(BODY n :Number) -> Number = #(\
                (LET a = [[n (n + 1)] {k = [n]}]) \
                (LET b = (1 < (ID 2) < 3)) \
                (LET c = (MATCH n WITH #{Number: [it it]})) \
                (LET e = (ID 5)) \
                (LET g = (USING lib SCOPE (h))) \
                (LET p = [(ID 3) q (ID 4)]) (LET q = (FN :{} -> :(LIST OF Any) = #(p))) \
                (MODULE inner OVER #[n] = (LET z = [n])) \
                (MATCH n WITH #{Number: (ID n)}))\n";
    let [cells, frames, parks] = counted_past_baseline(defs, "PRINT (BODY 1)\n", "1");
    assert_eq!(cells, frames, "no cell is born but a frame");
    // `BODY`, its four spawns and its tail; the statement parks on `BODY`, `BODY` on its spawns.
    assert_eq!(frames, 6);
    assert_eq!(parks, 1 + 4);
}

/// Each frame owes its own contract, so a call in tail position yields what the same call bound
/// to a name and returned yields: a hop drops no retype. A call through a function value seen at a
/// wider type yields the value its own declared return gives, and so does a frame called so whose
/// body tail-calls a callee of its own return. Run under a debug build, the load's route and the
/// call's verdict are compared at every tail call.
#[test]
fn a_call_in_tail_position_yields_what_it_yields_bound_first() {
    let inner = "EXPR #(INNER) -> :{x :Number} = #({x = 1, y = 2})\n";
    let cases = [
        format!(
            "{inner}EXPR #(OUTER AS Ty :Type) -> Ty = #(INNER)\n\
             EXPR #(KEEPS AS Ty :Type) -> Ty = #(\n  LET v = (INNER)\n  v\n)\n\
             PRINT (OUTER AS Any)\n\
             PRINT (KEEPS AS Any)"
        ),
        "EXPR #(APPLY f :(FN :{} -> Any)) -> Str = #(PRINT (f {}))\n\
         LET g = (FN :{} -> :{x :Number} = #({x = 1, y = 2}))\n\
         APPLY g\n\
         PRINT (g {})"
            .to_string(),
        format!(
            "{inner}LET tails = (FN :{{}} -> :{{x :Number}} = #(INNER))\n\
             LET ft :(FN :{{}} -> Any) = tails\n\
             PRINT (ft {{}})"
        ),
        "LET deep = (FN :{} -> :{x :Number, y :Number} = #({x = 1, y = 2, z = 3}))\n\
         LET shown :(FN :{} -> :{x :Number}) = deep\n\
         LET mid = (FN :{} -> :{x :Number} = #(shown {}))\n\
         LET top :(FN :{} -> Any) = mid\n\
         PRINT (top {})"
            .to_string(),
        "EXPR #(DEEP) -> :{x :Number, y :Number} = #({x = 1, y = 2, z = 3})\n\
         EXPR #(MIDDLE) -> :{x :Number} = #(DEEP)\n\
         EXPR #(OUTER AS Ty :Type) -> Ty = #(MIDDLE)\n\
         PRINT (OUTER AS Any)"
            .to_string(),
    ];
    let printed = [
        "{x = 1}\n{x = 1}",
        "{x = 1}\n{x = 1}",
        "{x = 1}",
        "{x = 1}",
        "{x = 1}",
    ];
    for (source, printed) in cases.iter().zip(printed) {
        assert_eq!(run(source), printed, "in\n{source}");
    }
    assert_eq!(
        run(
            "EXPR #(INNER) -> :(LIST OF :{x :Number}) = #([{x = 1, y = 2}])\n\
             EXPR #(OUTER) -> :(LIST OF Any) = #(INNER)\n\
             PRINT (OUTER)"
        ),
        "[{x = 1}]"
    );
}

/// A recursion entered through a function value seen at a wider type spends one cell for the
/// entry frame, which never tails since it owes the wider return's retype, and then holds its cells
/// constant: the recursion's own returns are one type.
#[test]
fn a_recursion_entered_through_a_wider_type_holds_its_cells_constant_however_deep() {
    let entered = |depth: u32| {
        let walk = chain(depth);
        let (defs, _) = walk
            .rsplit_once("PRINT")
            .expect("the chain prints its walk");
        format!(
            "{defs}LET walk = (FN :{{link :Link}} -> Str = #(WALK link))\n\
             LET loop :(FN :{{link :Link}} -> Any) = walk\n\
             PRINT (loop {{link = link{depth}}})"
        )
    };
    let (deep, shallow) = if cfg!(miri) { (3, 2) } else { (10_000, 4) };
    assert_eq!(peak_of(&entered(deep)), peak_of(&entered(shallow)));
    assert_eq!(peak_of(&entered(shallow)), peak_walking(shallow) + 1);
}
