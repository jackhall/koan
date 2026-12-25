//! Caching bodies at run: a caching body's types live in a scratch tier, so a loop over one holds
//! the lattice flat across hops, and what leaves the body reads after its scratch resets.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::num::NonZeroUsize;

use crate::program::{CellSubstrate, Program};
use crate::scheduler::{LAID, TIERS, Tiers};
use crate::scope::{BodyShape, ShapeKind};

use super::super::Koan;
use super::classes::tutorial_snippets;
use super::statics::loaded;
use super::{WRITTEN, output, run};
use crate::values::BuildBudget;

/// `SIG Counter`, whose head parameter an opaque view hides, `MODULE ints` and `MODULE words`,
/// which fit it at different carriers, `Link`, a chain a loop walks to the `null` at its end, and
/// `MODULE empty`, which a `USING … SCOPE` enters to run a block.
pub(super) const PRELUDE: &str = "SIG Counter FOR ALL #[Carrier] = \
                       #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]\n\
                       MODULE ints = ((LET zero = 0) \
                       (LET succ = (FN :{x :Number} -> Number = #(x + 1))))\n\
                       MODULE words = ((LET zero = \"\") \
                       (LET succ = (FN :{x :Str} -> Str = #(x))))\n\
                       SIG Holder FOR ALL #[Elt] = #[(VAL held :Elt)]\n\
                       NEWTYPE Link = :{next :(Link | Null)}\n\
                       MODULE empty = (LET unused = 0)\n";

/// What one run left: the most any step left in each tier, how many nodes the run added to the
/// root, and what it printed.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Ran {
    pub(super) tiers: Tiers,
    root: usize,
    pub(super) printed: String,
}

/// [`PRELUDE`], a chain of `depth` links bound to `chain`, and `source`.
pub(super) fn program(depth: u32, source: &str) -> String {
    let mut program = format!("{PRELUDE}LET link0 = null\n");
    for at in 1..=depth {
        program.push_str(&format!(
            "LET link{at} = (Link {{next = link{}}})\n",
            at - 1
        ));
    }
    program.push_str(&format!("LET chain = link{depth}\n{source}"));
    program
}

/// Run [`program`] at `depth` over `source`.
fn ran(depth: u32, source: &str) -> Ran {
    ran_under(depth, source, BuildBudget::default())
}

/// Run [`program`] at `depth` over `source`, its unheld compositions within `budget`.
pub(super) fn ran_under(depth: u32, source: &str, budget: BuildBudget) -> Ran {
    ran_times(depth, source, budget, 1)
}

/// [`ran_under`], the program run `runs` times over one substrate, the counts and the printed
/// lines summed over every run.
pub(super) fn ran_times(depth: u32, source: &str, budget: BuildBudget, runs: usize) -> Ran {
    let program = program(depth, source);
    WRITTEN.with(|written| written.borrow_mut().clear());
    let mut substrate = CellSubstrate::load::<Koan>(&program, "<test>", 2, budget, output())
        .unwrap_or_else(|error| panic!("the program loads: {error}"));
    let before = substrate.with(|running| running.program().tiers().frozen.len());
    TIERS.with(|tiers| tiers.set(Tiers::default()));
    for _ in 0..runs {
        substrate
            .with(|running| running.ran())
            .expect("the program runs");
    }
    let after = substrate.with(|running| running.program().tiers().frozen.len());
    Ran {
        tiers: TIERS.with(Cell::get),
        root: after - before,
        printed: WRITTEN.with(|written| written.borrow().join("\n")),
    }
}

/// How many frame bodies [`PRELUDE`] and `source` write cache: what a test reads to see it runs
/// the bodies it means to.
pub(super) fn caching(source: &str) -> usize {
    fn count(program: &Program<'_>, shape: &BodyShape<'_>) -> usize {
        (shape.nested_shapes().iter())
            .map(|(_, nested)| {
                let frame = matches!(nested.kind(), ShapeKind::Callable | ShapeKind::Code);
                usize::from(frame && program.facts().caches(nested)) + count(program, nested)
            })
            .sum()
    }
    loaded(
        &format!("{PRELUDE}LET chain = (Link {{next = null}})\n{source}"),
        |program| count(program, program.shape()),
    )
}

/// The smallest depths that show a trend, evenly spaced, so the hops between the first two number
/// those between the last two.
const DEPTHS: [u32; 3] = [4, 10, 16];

/// The least and the greatest of [`DEPTHS`], for a test that compares two runs.
const ENDS: [u32; 2] = [DEPTHS[0], DEPTHS[2]];

/// `source` run at both [`ENDS`].
fn at_ends(source: &str) -> [Ran; 2] {
    ENDS.map(|depth| ran(depth, source))
}

/// `ran` with its scratch peak zeroed, to compare two runs whose warming hops peak differently.
fn warm(ran: Ran) -> Ran {
    Ran {
        tiers: Tiers {
            scratch_bytes: 0,
            ..ran.tiers
        },
        ..ran
    }
}

/// Assert that `counts`, one counter of `what` at each of [`DEPTHS`], grows no faster in depth: the
/// later hops cost no more than the earlier, whatever the operator run's fixed part.
fn assert_flat(what: &str, [few, middle, many]: [usize; 3]) {
    let grew = |from: usize, to: usize| {
        to.checked_sub(from)
            .unwrap_or_else(|| panic!("{what} fell from {from} to {to} with depth"))
    };
    let (early, late) = (grew(few, middle), grew(middle, many));
    assert!(
        late <= early,
        "{what} grew {early} over depths {} to {} and {late} over {} to {}",
        DEPTHS[0],
        DEPTHS[1],
        DEPTHS[1],
        DEPTHS[2]
    );
}

/// A `Number`-returning loop over `ints`, passed on bare: its view's site is invariant. A body that
/// hands on a `MATCH` arm's `it` does not cache, so the caching loops here hop through a callable that
/// mints nothing, `ONWARD`, which matches the rest of the chain and ends at the `null`.
const INVARIANT: &str = "EXPR #(COUNTDOWN m :Counter link :Link) -> Number = \
                         #((LET v = (m :| Counter)) (ONWARD m (ATTR link next)))\n\
                         EXPR #(ONWARD m :Counter rest :(Link | Null)) -> Number = \
                         #(MATCH rest WITH #{Link: (COUNTDOWN m it), Null: (7)})\n";

/// `PEEK`: a `Str`-returning caching helper viewing the module it is handed.
const PEEK: &str = "EXPR #(PEEK m :Holder) -> Str = #((LET v = (m :| Holder)) (\"x\"))\n";

/// `DRIVE`, a `Str`-returning loop that mints nothing itself, each hop handing [`PEEK`] a module
/// built over its link.
fn hosted_peeks() -> String {
    format!(
        "{PEEK}EXPR #(DRIVE link :Link) -> Str = \
         #((MODULE m OVER #[link] = (LET held = link)) (LET seen = (PEEK m)) \
         (ONWARD (ATTR link next)))\n\
         EXPR #(ONWARD rest :(Link | Null)) -> Str = \
         #(MATCH rest WITH #{{Link: (DRIVE it), Null: (\"done\")}})\n\
         PRINT (DRIVE chain)"
    )
}

/// `WRAP`, a loop viewing the module it passes on and handing [`PEEK`] a module built over each
/// link: sealed, since the module captures only what the loop received.
fn wrapped_peeks() -> String {
    format!(
        "{PEEK}EXPR #(WRAP m :Counter link :Link) -> Str = \
         #((LET v = (m :| Counter)) (MODULE h OVER #[link] = (LET held = link)) \
         (LET seen = (PEEK h)) \
         (ONWARD m (ATTR link next)))\n\
         EXPR #(ONWARD m :Counter rest :(Link | Null)) -> Str = \
         #(MATCH rest WITH #{{Link: (WRAP m it), Null: (\"done\")}})\n\
         PRINT (WRAP ints chain)"
    )
}

/// `source` with each call handing `ints` or `words` straight to `COUNTDOWN`, `WRAP`, `OUTER` or
/// `TOUCH` handing it the module composed and evaluated at run instead: content the run produced,
/// which the load reads as a leaf.
fn untraced(source: &str) -> String {
    let mut source = source.to_string();
    for callee in ["COUNTDOWN", "WRAP", "OUTER", "TOUCH"] {
        for module in ["ints", "words"] {
            source = source.replace(
                &format!("({callee} {module}"),
                &format!("({callee} (EVAL #(${module}) -> Counter)"),
            );
        }
    }
    source
}

/// [`INVARIANT`] over `ints`.
fn invariant_loop() -> String {
    format!("{INVARIANT}PRINT (COUNTDOWN ints chain)")
}

/// `PASS`, a `Str`-returning caching loop parking once a hop on `TOUCH`.
const PARKING_LOOP: &str = "EXPR #(TOUCH m :Counter) -> Number = #(1)\n\
                            EXPR #(PASS m :Counter link :Link) -> Str = \
                            #((LET v = (m :| Counter)) (LET t = (TOUCH m)) \
                            (ONWARD m (ATTR link next)))\n\
                            EXPR #(ONWARD m :Counter rest :(Link | Null)) -> Str = \
                            #(MATCH rest WITH #{Link: (PASS m it), Null: (\"done\")})\n\
                            PRINT (PASS ints chain)";

/// `name`, a `Number`-returning loop viewing a new module over each link, holding `held`, written
/// over `link`, and hopping through `ON_name`, so one program can hold two of them.
fn varying(name: &str, held: &str) -> String {
    format!(
        "EXPR #({name} link :Link) -> Number = \
         #((MODULE m OVER #[link] = (LET held = {held})) \
         (LET seen = (m :| Holder)) \
         (ON_{name} (ATTR link next)))\n\
         EXPR #(ON_{name} rest :(Link | Null)) -> Number = \
         #(MATCH rest WITH #{{Link: ({name} it), Null: (7)}})\n"
    )
}

/// [`varying`] over each link itself.
fn varying_loop() -> String {
    format!("{}PRINT (COUNTDOWN chain)", varying("COUNTDOWN", "link"))
}

/// A `Number`-returning loop whose hops each call `PEEK`, a `Str`-returning caching helper viewing
/// a module over the link it is handed.
const HELPER_LOOP: &str = "EXPR #(PEEK link :Link) -> Str = \
                           #((MODULE m OVER #[link] = (LET held = link)) \
                           (LET v = (m :| Holder)) (\"x\"))\n\
                           EXPR #(COUNTDOWN link :Link) -> Number = \
                           #((MODULE m OVER #[link] = (LET held = link)) \
                           (LET viewed = (m :| Holder)) (LET seen = (PEEK link)) \
                           (ONWARD (ATTR link next)))\n\
                           EXPR #(ONWARD rest :(Link | Null)) -> Number = \
                           #(MATCH rest WITH #{Link: (COUNTDOWN it), Null: (7)})\n\
                           PRINT (COUNTDOWN chain)";

/// `START`, returning `Number | Str` and entering the [`INVARIANT`] loop. A union re-stamps, so
/// `START`'s frame stays live under the loop to retype its result; the loop's own frames hop.
const START: &str = "EXPR #(START m :Counter link :Link) -> :(Number | Str) = \
                     #((LET v = (m :| Counter)) (COUNTDOWN m link))\n";

/// [`START`] over `ints`.
fn mixed_chain() -> String {
    format!("{INVARIANT}{START}PRINT (START ints chain)")
}

/// [`wrapped_peeks`] with both bodies returning `Number`, `PEEK` viewing at an invariant site.
const FRESH_WRAPPED: &str = "EXPR #(PEEK m :Holder) -> Number = #((LET v = (m :| Holder)) (1))\n\
                             EXPR #(WRAP m :Counter link :Link) -> Number = \
                             #((LET v = (m :| Counter)) (MODULE h OVER #[link] = (LET held = link)) \
                             (LET seen = (PEEK h)) \
                             (ONWARD m (ATTR link next)))\n\
                             EXPR #(ONWARD m :Counter rest :(Link | Null)) -> Number = \
                             #(MATCH rest WITH #{Link: (WRAP m it), Null: (7)})\n\
                             PRINT (WRAP ints chain)";

/// `PASS`, a loop handing `peek` a member of a record of `length` numbers it received, the member
/// reached through `GETA`.
fn member_via_call(length: usize) -> String {
    let items = vec!["1"; length].join(", ");
    format!(
        "LET peek = (FN :{{xs :(LIST OF Number)}} -> Number = #(1))\n\
         EXPR #(GETA p :{{a :(LIST OF Number)}}) -> :(LIST OF Number) = #(ATTR p a)\n\
         EXPR #(PASS m :Counter p :{{a :(LIST OF Number)}} link :Link) -> Number = \
         #((LET v = (m :| Counter)) (LET l = (GETA p)) (LET t = (peek {{xs = l}})) \
         (ONWARD m p (ATTR link next)))\n\
         EXPR #(ONWARD m :Counter p :{{a :(LIST OF Number)}} rest :(Link | Null)) -> Number = \
         #(MATCH rest WITH #{{Link: (PASS m p it), Null: (7)}})\n\
         PRINT (PASS ints {{a = [{items}]}} chain)"
    )
}

/// `WALK`, a loop handing the rest of the chain on through a call by name and a keyworded tail
/// call.
const BY_NAME_WALK: &str = "LET peek = (FN FOR ALL #[Elt] :{link :Elt} -> Number = #(1))\n\
                            EXPR #(WALK m :Counter link :Link) -> Number = \
                            #((LET v = (m :| Counter)) (LET t = (peek {link = (ATTR link next)})) \
                            (ONWARD m (ATTR link next)))\n\
                            EXPR #(ONWARD m :Counter rest :(Link | Null)) -> Number = \
                            #(MATCH rest WITH #{Link: (WALK m it), Null: (7)})\n\
                            PRINT (WALK ints chain)";

/// `PASS`, a loop passing on a list of `length` numbers it received.
fn received_list(length: usize) -> String {
    let items = vec!["1"; length].join(", ");
    format!(
        "EXPR FOR ALL #[Elt] #(PASS m :Counter xs :Elt link :Link) -> Str = \
         #((LET v = (m :| Counter)) \
         (ONWARD m xs (ATTR link next)))\n\
         EXPR FOR ALL #[Elt] #(ONWARD m :Counter xs :Elt rest :(Link | Null)) -> Str = \
         #(MATCH rest WITH #{{Link: (PASS m xs it), Null: (\"done\")}})\n\
         PRINT (PASS ints [{items}] chain)"
    )
}

/// What one run's adoptions counted: the lattice's, then the walk's.
#[derive(Clone, Copy)]
struct Adoptions {
    /// Handles the lattice was asked to make resolve.
    asked: usize,
    /// Of those, the ones that took a lookup.
    probes: usize,
    /// Lookups the chain answered at once.
    hits: usize,
    /// Lookups that missed, each laying a node.
    laid: usize,
    /// Handles the walks handed over.
    adopted: usize,
    /// Walks into a region, at an exit.
    exits: usize,
    /// Parts the walks entered.
    entered: usize,
    /// Parts the walks skipped on their bits.
    skipped: usize,
}

impl Adoptions {
    /// Zero every counter.
    fn reset() {
        use crate::type_lattice::{ADOPT_ASKED, ADOPT_HITS, ADOPT_LAID, ADOPT_PROBES};
        use crate::values::{ADOPTED, EXIT_WALKS, PARTS_ENTERED, PARTS_SKIPPED};
        let counters = [
            &ADOPT_ASKED,
            &ADOPT_PROBES,
            &ADOPT_HITS,
            &ADOPT_LAID,
            &ADOPTED,
            &EXIT_WALKS,
            &PARTS_ENTERED,
            &PARTS_SKIPPED,
        ];
        for counter in counters {
            counter.set(0);
        }
    }

    /// Every counter as it stands.
    fn read() -> Self {
        use crate::type_lattice::{ADOPT_ASKED, ADOPT_HITS, ADOPT_LAID, ADOPT_PROBES};
        use crate::values::{ADOPTED, EXIT_WALKS, PARTS_ENTERED, PARTS_SKIPPED};
        Adoptions {
            asked: ADOPT_ASKED.get(),
            probes: ADOPT_PROBES.get(),
            hits: ADOPT_HITS.get(),
            laid: ADOPT_LAID.get(),
            adopted: ADOPTED.get(),
            exits: EXIT_WALKS.get(),
            entered: PARTS_ENTERED.get(),
            skipped: PARTS_SKIPPED.get(),
        }
    }

    /// The counters in table order, each named.
    fn named(self) -> [(&'static str, usize); 8] {
        [
            ("asked", self.asked),
            ("probes", self.probes),
            ("hits", self.hits),
            ("laid", self.laid),
            ("adopted", self.adopted),
            ("exits", self.exits),
            ("entered", self.entered),
            ("skipped", self.skipped),
        ]
    }
}

/// Run [`program`] at `depth` over `source`, counting its adoptions.
fn adopting(depth: u32, source: &str) -> (Ran, Adoptions) {
    Adoptions::reset();
    let ran = ran(depth, source);
    (ran, Adoptions::read())
}

/// What one run's content digests counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Digested {
    /// Parts the digest walks hashed, memo hits excluded.
    visits: usize,
    /// Demands opened, one per memo.
    demands: usize,
}

impl Digested {
    /// Zero both counters.
    fn reset() {
        use crate::values::{DIGEST_DEMANDS, DIGEST_VISITS};
        DIGEST_VISITS.set(0);
        DIGEST_DEMANDS.set(0);
    }

    /// Both counters as they stand.
    fn read() -> Self {
        use crate::values::{DIGEST_DEMANDS, DIGEST_VISITS};
        Digested {
            visits: DIGEST_VISITS.get(),
            demands: DIGEST_DEMANDS.get(),
        }
    }
}

/// Run [`program`] at `depth` over `source`, counting its content digests.
fn digesting(depth: u32, source: &str) -> (Ran, Digested) {
    Digested::reset();
    let ran = ran(depth, source);
    (ran, Digested::read())
}

/// Across the caching suite's programs, what a loop hop's adoptions cost, printed as a table of each
/// counter per hop: flat in depth, a root handle adopted at no lookup, a constant laid per hop, and
/// every hop's walks stopping at a part on its bits.
#[test]
fn a_hops_adoptions_hold_flat_in_depth() {
    let programs = [
        ("invariant_loop", invariant_loop()),
        ("wrapped_peeks", wrapped_peeks()),
        ("FRESH_WRAPPED", FRESH_WRAPPED.to_string()),
        ("hosted_peeks", hosted_peeks()),
        ("varying_loop", varying_loop()),
        ("HELPER_LOOP", HELPER_LOOP.to_string()),
        ("PARKING_LOOP", PARKING_LOOP.to_string()),
        ("mixed_chain", mixed_chain()),
        ("member_via_call", member_via_call(8)),
        ("BY_NAME_WALK", BY_NAME_WALK.to_string()),
        ("received_list", received_list(8)),
    ];
    let hops = (ENDS[1] - ENDS[0]) as usize;
    let per_hop = |delta: usize| format!("{:.1}", delta as f64 / hops as f64);
    let header = Adoptions::read().named().map(|(name, _)| name).join(" | ");
    eprintln!("| program | {header} |");
    for (name, source) in programs {
        let runs = DEPTHS.map(|depth| adopting(depth, &source));
        let counts = runs.each_ref().map(|(_, adoptions)| adoptions.named());
        for at in 0..counts[0].len() {
            let counter = counts[0][at].0;
            assert_flat(
                &format!("{name}: {counter}"),
                counts.map(|named| named[at].1),
            );
        }
        let deltas = (counts[0].into_iter().zip(counts[2]))
            .map(|((counter, few), (_, many))| (counter, many - few))
            .collect::<BTreeMap<_, _>>();
        let row = (counts[0].iter())
            .map(|(counter, _)| per_hop(deltas[counter]))
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("| {name} | {row} |");
        assert!(
            deltas["probes"] < deltas["asked"],
            "{name}: each hop adopts root handles at no lookup, {} probes of {}",
            deltas["probes"],
            deltas["asked"]
        );
        // Every hop is a frame in a region of its own, so what an exit adopts there it adopts
        // afresh each hop: a constant per hop, which `assert_flat` holds above.
        assert!(
            deltas["laid"] <= 4 * hops,
            "{name}: a hop borrowing nothing new lays a constant: {} nodes over {hops} hops",
            deltas["laid"]
        );
        assert!(
            deltas["entered"] == 0 || deltas["skipped"] > 0,
            "{name}: each hop's walks enter nothing, or stop at a part on its bits"
        );
    }
}

/// A list of `length` numbers, as a koan literal.
fn numbers(length: usize) -> String {
    format!("[{}]", vec!["1"; length].join(", "))
}

/// `PAIR`, viewing two modules over the list it is handed, the second from inside a block, and
/// `SINGLE`, viewing one.
const PAIR: &str = "EXPR #(PAIR xs :(LIST OF Number)) -> Number = \
                    #((MODULE a OVER #[xs] = (LET held = xs)) (MODULE b OVER #[xs] = (LET held = xs)) \
                    (LET u = (a :| Holder)) (USING a SCOPE ((LET w = (b :| Holder)))) (1))\n\
                    EXPR #(SINGLE xs :(LIST OF Number)) -> Number = \
                    #((MODULE a OVER #[xs] = (LET held = xs)) (LET u = (a :| Holder)) (1))\n";

/// `RUN`, a loop viewing a module over the record it passes on bare, over a record of `length`
/// numbers. It calls itself from its own `MATCH` arm, so its tail call hands `cfg`'s memo straight
/// to the slot that keeps one, which a callable between two hops would drop.
fn record_loop(length: usize) -> String {
    format!(
        "EXPR #(RUN cfg :{{items :(LIST OF Number)}} link :(Link | Null)) -> Number = \
         #((MODULE ops OVER #[cfg] = (LET held = cfg)) (LET v = (ops :| Holder)) \
         (MATCH link WITH #{{Link: (RUN cfg (ATTR it next)), Null: (7)}}))\n\
         PRINT (RUN {{items = {}}} chain)",
        numbers(length)
    )
}

#[test]
fn two_views_over_modules_capturing_one_list_digest_it_once() {
    let visits = |call: &str, length: usize| {
        let (ran, digested) = digesting(1, &format!("{PAIR}PRINT ({call} {})", numbers(length)));
        assert_eq!(ran.printed, "1");
        digested.visits
    };
    let pair = visits("PAIR", 64) - visits("PAIR", 1);
    let single = visits("SINGLE", 64) - visits("SINGLE", 1);
    assert!(single > 0, "a view digests the list its module captures");
    assert_eq!(pair, single, "the second view reads the first's memo");
}

#[test]
fn a_loop_passing_a_record_on_bare_digests_it_once_per_loop() {
    let growth = DEPTHS.map(|depth| {
        let visits = |length| {
            let (ran, digested) = digesting(depth, &record_loop(length));
            assert_eq!(ran.printed, "7");
            digested.visits
        };
        visits(64) - visits(1)
    });
    assert!(growth[0] > 0, "the first hop's view digests the record");
    assert_eq!(
        growth, [growth[0]; 3],
        "each later hop reads the memo the tail call hands it"
    );
}

#[test]
fn only_a_use_that_may_call_a_function_hands_a_memo_on() {
    // `RUN`'s `cfg` keeps a memo; `ATTR` can select only a builtin, which runs no frame to keep it,
    // while the tail call may select `RUN`.
    let source = "EXPR #(RUN cfg :{items :(LIST OF Number)} link :(Link | Null)) -> Number = \
                  #((MODULE ops OVER #[cfg] = (LET held = cfg)) (LET v = (ops :| Holder)) \
                  (LET n = (ATTR cfg items)) \
                  (MATCH link WITH #{Link: (RUN cfg (ATTR it next)), Null: (7)}))\n";
    let handed = loaded(&format!("{PRELUDE}{source}"), handoffs);
    assert_eq!(handed, 1, "the tail call alone hands `cfg`'s memo on");
}

#[test]
fn a_call_before_its_view_hands_its_memo_on() {
    // The call to `RUN` is written before the `:|` that reads `cfg`'s memo: a hand-off is text.
    let source = "EXPR #(RUN cfg :{items :(LIST OF Number)} link :(Link | Null)) -> Number = \
                  #((LET r = (MATCH link WITH #{Link: (RUN cfg (ATTR it next)), Null: (7)})) \
                  (MODULE ops OVER #[cfg] = (LET held = cfg)) (LET v = (ops :| Holder)) (r))\n";
    let handed = loaded(&format!("{PRELUDE}{source}"), handoffs);
    assert_eq!(handed, 1, "the call hands `cfg`'s memo on");
}

/// How many statements and expressions of `program` hand a digest memo on.
fn handoffs(program: &Program<'_>) -> usize {
    let mut shapes = Vec::new();
    every_shape(program.shape(), &mut shapes);
    let mut handed = 0;
    for shape in shapes {
        for index in 0..shape.body().len() {
            handed += (shape.own_nodes(index))
                .map(|node| shape.site_of_node(node))
                .filter(|site| !program.facts().handoffs(shape, *site).is_empty())
                .count();
        }
    }
    handed
}

#[test]
fn a_memo_holds_the_digest_of_the_value_its_slot_holds() {
    use crate::knot::module::view::CHECK_SLOT_MEMOS;
    // `OUTER`'s `cfg`, a record with more fields, is handed bare to `INNER`'s `cfg`, which binds it at
    // a type of its own.
    let restamped = "EXPR #(INNER cfg :{items :(LIST OF Number)}) -> Number = \
                     #((MODULE b OVER #[cfg] = (LET held = cfg)) (LET w = (b :| Holder)) (1))\n\
                     EXPR #(OUTER cfg :{items :(LIST OF Number) extra :Number}) -> Number = \
                     #((MODULE a OVER #[cfg] = (LET held = cfg)) (LET v = (a :| Holder)) \
                     (INNER cfg))\n\
                     PRINT (OUTER {items = [1, 2], extra = 0})";
    let sources = [
        format!("{PAIR}PRINT (PAIR [1, 2])"),
        record_loop(2),
        HELPER_LOOP.to_string(),
        restamped.to_string(),
    ];
    CHECK_SLOT_MEMOS.set(true);
    let printed = sources
        .each_ref()
        .map(|source| ran(DEPTHS[0], source).printed);
    CHECK_SLOT_MEMOS.set(false);
    assert_eq!(printed, ["1", "7", "7", "1"]);
}

/// `PROBE`, viewing one module over the whole chain: one walk of it.
const PROBE: &str = "EXPR #(PROBE link :Link) -> Number = \
                     #((MODULE m OVER #[link] = (LET held = link)) (LET v = (m :| Holder)) (1))\n\
                     PRINT (PROBE chain)";

/// Across the caching suite's programs, what a loop hop's content digests cost, printed as a table
/// of each counter per hop: the demands flat in depth, and the visits flat but where a key or a
/// view reaches a new module over the rest of the chain each hop, which pays one walk of it.
#[test]
fn a_hops_digest_visits_hold_flat_or_pay_for_the_module_they_view() {
    // Each program beside how many modules over the rest of the chain a hop digests, and who.
    let programs = [
        ("invariant_loop", invariant_loop(), 0, "-"),
        ("wrapped_peeks", wrapped_peeks(), 1, "`h`, at `PEEK`'s call"),
        (
            "FRESH_WRAPPED",
            FRESH_WRAPPED.to_string(),
            1,
            "`h`, at `PEEK`'s call",
        ),
        ("hosted_peeks", hosted_peeks(), 1, "`m`, at `PEEK`'s call"),
        ("varying_loop", varying_loop(), 1, "`m`, at its `:|`"),
        (
            "HELPER_LOOP",
            HELPER_LOOP.to_string(),
            1,
            "`COUNTDOWN`'s `m`, at its `:|`",
        ),
        ("PARKING_LOOP", PARKING_LOOP.to_string(), 0, "-"),
        ("mixed_chain", mixed_chain(), 0, "-"),
        ("member_via_call", member_via_call(8), 0, "-"),
        ("BY_NAME_WALK", BY_NAME_WALK.to_string(), 0, "-"),
        ("received_list", received_list(8), 0, "-"),
    ];
    let probes = DEPTHS.map(|depth| digesting(depth, PROBE).1.visits);
    let span = (DEPTHS[1] - DEPTHS[0]) as usize;
    let per_link = (probes[1] - probes[0]) / span;
    assert_eq!(
        probes[2] - probes[1],
        per_link * span,
        "a walk is linear in the chain"
    );
    // The second difference over `DEPTHS` of `d (d + 1) / 2`: what one walk of the rest of the
    // chain per hop adds up to, in links.
    let walked = DEPTHS.map(|depth| (depth * (depth + 1) / 2) as usize);
    let quadratic = (walked[2] - walked[1]) - (walked[1] - walked[0]);
    let hops = (ENDS[1] - ENDS[0]) as usize;
    let per_hop = |delta: usize| format!("{:.1}", delta as f64 / hops as f64);
    eprintln!("| program | visits | demands | pays |");
    for (name, source, pays, payer) in programs {
        let counts = DEPTHS.map(|depth| digesting(depth, &source).1);
        let visits = counts.map(|digested| digested.visits);
        let demands = counts.map(|digested| digested.demands);
        assert_flat(&format!("{name}: demands"), demands);
        let growth = (visits[2] - visits[1]) - (visits[1] - visits[0]);
        if pays == 0 {
            assert_flat(&format!("{name}: visits"), visits);
        } else {
            assert_eq!(
                growth,
                pays * per_link * quadratic,
                "{name}: each hop walks the rest of the chain {pays} time(s), through {payer}"
            );
        }
        eprintln!(
            "| {name} | {} | {} | {payer} |",
            per_hop(visits[2] - visits[0]),
            per_hop(demands[2] - demands[0])
        );
    }
}

#[test]
fn a_module_surfaced_read_or_passed_on_digests_nothing() {
    let source = "LET pass = (FN :{m :Module} -> Number = #(1))\n\
                  EXPR #(SURFACE link :Link) -> Number = \
                  #((MODULE m OVER #[link] = (LET held = link)) (LET h = m.held) \
                  (USING m SCOPE (LET x = held)) (LET t = (pass {m = m})) \
                  (ONWARD (ATTR link next)))\n\
                  EXPR #(ONWARD rest :(Link | Null)) -> Number = \
                  #(MATCH rest WITH #{Link: (SURFACE it), Null: (7)})\n\
                  PRINT (SURFACE chain)";
    for depth in ENDS {
        let (ran, digested) = digesting(depth, source);
        assert_eq!(ran.printed, "7");
        assert_eq!(
            digested,
            Digested {
                visits: 0,
                demands: 0
            }
        );
    }
}

#[test]
fn a_call_with_new_content_each_call_holds_its_hosts_region_flat() {
    let source = hosted_peeks();
    assert_eq!(caching(&source), 1, "`PEEK` caches");
    let [few, many] = at_ends(&source);
    assert_eq!((few.printed.as_str(), few.root), ("done", 0));
    // Each hop is a frame of its own, so the host's region holds flat.
    assert_eq!(few.tiers.region, many.tiers.region);
}

#[test]
fn a_loop_handing_a_keyed_helper_a_module_over_its_link_holds_adoptions_flat() {
    let source = untraced(&wrapped_peeks());
    assert_eq!(caching(&source), 2, "`WRAP` and `PEEK` cache");
    let ran_adopting = |depth: u32| {
        crate::values::ADOPTED.with(|adopted| adopted.set(0));
        let ran = ran(depth, &source);
        (ran, crate::values::ADOPTED.with(Cell::get))
    };
    let runs = DEPTHS.map(ran_adopting);
    let [(few, few_adopted), _, (many, _)] = &runs;
    assert_eq!((few.printed.as_str(), few.root), ("done", 0));
    // The region and the agent tier hold flat.
    assert_eq!(few.tiers.region, many.tiers.region);
    assert_eq!(few.tiers.agent, many.tiers.agent);
    assert!(*few_adopted > 0, "the loop's exits adopt");
    assert_flat("adoptions", runs.each_ref().map(|(_, adopted)| *adopted));
}

#[test]
fn a_fresh_loop_handing_a_fresh_helper_a_module_over_its_link_holds_adoptions_flat() {
    // `PEEK` views the module it is handed at an invariant site; an exit's adoption stops at the link the module holds, settled by the exit that handed it on.
    let source = FRESH_WRAPPED;
    assert_eq!(caching(source), 2, "`WRAP` and `PEEK` cache");
    let ran_adopting = |depth: u32| {
        crate::values::ADOPTED.with(|adopted| adopted.set(0));
        let ran = ran(depth, source);
        (ran, crate::values::ADOPTED.with(Cell::get))
    };
    let runs = DEPTHS.map(ran_adopting);
    let (few, few_adopted) = &runs[0];
    assert_eq!(few.printed, "7");
    assert!(*few_adopted > 0, "the loop's exits adopt");
    assert_flat("adoptions", runs.each_ref().map(|(_, adopted)| *adopted));
}

#[test]
fn a_member_reached_through_a_call_is_not_entered() {
    // `GETA`'s result is a member of the record the loop received, reached by a route the load
    // records nothing for: the exit handing it to `peek` stops at it, whatever its length.
    let adopted = |length: usize| {
        let source = member_via_call(length);
        assert_eq!(caching(&source), 1);
        crate::values::ADOPTED.with(|adopted| adopted.set(0));
        assert_eq!(ran(DEPTHS[0], &source).printed, "7");
        crate::values::ADOPTED.with(Cell::get)
    };
    assert_eq!(adopted(8), adopted(64));
}

#[test]
fn a_fresh_loop_over_an_invariant_module_holds_its_agent_tier_flat() {
    let source = untraced(&invariant_loop());
    assert_eq!(caching(&source), 1);
    let [few, many] = at_ends(&source);
    assert_eq!(few.printed, "7");
    // The loop's end frame holds its tail statement to the contract in its own scratch, so where
    // it ends among the first, still warming hops — at the shallow depth — its scratch peaks
    // higher; past them every hop lays the same, so the deeper run peaks no higher.
    assert!(many.tiers.scratch_bytes <= few.tiers.scratch_bytes);
    assert_eq!(warm(few), warm(many));
}

#[test]
fn a_loop_parking_each_hop_holds_its_hosts_scratch_bytes_flat() {
    // Each hop parks once on `TOUCH`, reusing the receipt run the last released, so the scratch
    // bytes hold flat.
    let source = PARKING_LOOP;
    assert_eq!(caching(source), 1);
    let [few, many] = at_ends(source);
    assert_eq!(few.printed, "done");
    assert!(few.tiers.scratch_bytes > 0);
    assert_eq!(few, many);
}

#[test]
fn a_fresh_loop_over_varying_content_holds_the_lattice_flat() {
    let source = varying_loop();
    assert_eq!(caching(&source), 1);
    let [few, many] = at_ends(&source);
    assert_eq!((few.printed.as_str(), few.root), ("7", 0));
    assert_eq!(few, many);
}

#[test]
fn a_fresh_loop_calling_a_helper_over_its_link_holds_flat() {
    let source = HELPER_LOOP;
    assert_eq!(caching(source), 2);
    let [few, many] = at_ends(source);
    assert_eq!(few.printed, "7");
    // Among the first, still warming hops — at the shallow depth — a step's scratch peaks higher;
    // past them every hop lays the same, so the deeper run peaks no higher.
    assert!(many.tiers.scratch_bytes <= few.tiers.scratch_bytes);
    assert_eq!(warm(few), warm(many));
}

#[test]
fn a_mixed_placement_tail_chain_over_invariant_content_holds_flat() {
    let source = mixed_chain();
    assert_eq!(caching(&source), 2);
    let [few, many] = at_ends(&source);
    assert_eq!(few.printed, "7");
    // `START`'s frame stays live under the loop, so among the first, still warming hops — at the
    // shallow depth — the scratch peaks higher; past them every hop lays the same.
    assert!(many.tiers.scratch_bytes <= few.tiers.scratch_bytes);
    assert_eq!(warm(few), warm(many));
}

#[test]
fn a_loops_scratch_resets_once_its_value_is_delivered() {
    // Two `Str`-returning loops over different content, each asked for by a frame's statement:
    // the second starts on the scratch the first's delivery reset, so the two leave what one
    // leaves.
    let driving = |calls: &str| {
        format!(
            "{PEEK}EXPR #(DRIVE k :Number link :Link) -> Str = \
             #((MODULE m OVER #[link, k] = (LET held = [link, k])) (LET seen = (PEEK m)) \
             (ONWARD k (ATTR link next)))\n\
             EXPR #(ONWARD k :Number rest :(Link | Null)) -> Str = \
             #(MATCH rest WITH #{{Link: (DRIVE k it), Null: (\"done\")}})\n\
             LET twice = (FN :{{n :Number}} -> Number = #({calls} (n)))\n\
             PRINT (twice {{n = 0}})"
        )
    };
    assert_eq!(caching(&driving("(LET first = (DRIVE 1 chain))")), 1);
    let once = ran(DEPTHS[0], &driving("(LET first = (DRIVE 1 chain))"));
    let twice = ran(
        DEPTHS[0],
        &driving("(LET first = (DRIVE 1 chain)) (LET second = (DRIVE 2 chain))"),
    );
    assert_eq!(twice.printed, "0");
    assert_eq!(once.tiers.scratch, twice.tiers.scratch);
}

#[test]
fn two_loops_a_frame_asks_for_in_turn_leave_what_the_larger_leaves() {
    // A frame asks for two loops in turn, over content of different types: the second
    // starts on the scratch the first's delivery reset, so the two leave in it what the larger
    // leaves.
    let cases = [
        (
            INVARIANT.to_string(),
            "COUNTDOWN ints chain",
            "COUNTDOWN words chain",
        ),
        (
            format!(
                "{}{}",
                varying("COUNTDOWN", "link"),
                varying("RECOUNT", "[link]")
            ),
            "COUNTDOWN chain",
            "RECOUNT chain",
        ),
        (
            format!("{INVARIANT}{START}"),
            "START ints chain",
            "START words chain",
        ),
    ];
    for (loops, first, second) in &cases {
        let asked = |calls: &str| {
            format!(
                "{loops}LET twice = (FN :{{n :Number}} -> Number = #({calls} (n)))\n\
                 PRINT (twice {{n = 0}})"
            )
        };
        let alone = |call: &str| ran(DEPTHS[0], &asked(&format!("(LET first = ({call}))")));
        let (one, other) = (alone(first), alone(second));
        let both = ran(
            DEPTHS[0],
            &asked(&format!(
                "(LET first = ({first})) (LET second = ({second}))"
            )),
        );
        assert_eq!(both.printed, "0");
        assert_eq!(
            (both.tiers.agent, both.tiers.scratch),
            // Each loop's binding rests once and outlives it; the two bindings share no node.
            (
                one.tiers.agent + other.tiers.agent,
                one.tiers.scratch.max(other.tiers.scratch)
            ),
            "{first}, then {second}"
        );
    }
}

#[test]
fn a_value_retyped_in_a_caching_body_reads_after_the_reset() {
    let source = "EXPR #(MK m :Counter) -> :(Number | (LIST OF (LIST OF Number))) = \
                  #((LET v = (m :| Counter)) ([[1, 2]] :! :(Number | (LIST OF (LIST OF Number)))))\n\
                  LET twice = (FN :{n :Number} -> :(Number | (LIST OF (LIST OF Number))) = #((LET r = (MK ints)) (LET s = (MK ints)) (r)))\n\
                  PRINT (twice {n = 0})";
    assert_eq!(caching(source), 1);
    assert_eq!(ran(1, source).printed, "[[1, 2]]");
}

#[test]
fn a_closure_a_quote_and_a_member_leave_a_caching_body_and_run_after_the_reset() {
    let source = "EXPR #(MKCLOSURE m :Counter) -> :(FN :{x :Number} -> Number) = \
                  #((LET v = (m :| Counter)) (FN :{x :Number} -> Number = #((LET w = [v.zero]) (1))))\n\
                  EXPR #(MKQUOTE m :Counter) -> :Code = \
                  #((LET v = (m :| Counter)) (#((LET w = [$v.zero]) (2))))\n\
                  EXPR #(MKTIED m :Counter) -> :(FN :{x :Number} -> Number) = \
                  #((LET v = (m :| Counter)) \
                  (LET even = (FN :{x :Number} -> Number = #((LET w = [v.zero]) (odd {x = x})))) \
                  (LET odd = (FN :{x :Number} -> Number = #(3))) (even))\n\
                  LET run = (FN :{n :Number} -> :(LIST OF Number) = #(\
                  (LET f = (MKCLOSURE ints)) (LET q = (MKQUOTE ints)) (LET g = (MKTIED ints)) \
                  (LET again = (MKCLOSURE ints)) \
                  ([(f {x = 0}), (EVAL q -> Number), (g {x = 0})])))\n\
                  PRINT (run {n = 0})";
    assert_eq!(caching(source), 3);
    assert_eq!(ran(1, source).printed, "[1, 2, 3]");
}

#[test]
fn a_held_frames_tail_call_adopts_what_it_hands_on() {
    // The last statement reads `k`, built over a view of a local, inside a block. It runs on the
    // frame's own chain, so its tail call adopts only the callee, its arguments and the contract.
    let source = "EXPR FOR ALL #[Elt] #(SIZE x :Elt) -> Number = #(1)\n\
                  EXPR #(HAND m :Counter) -> Number = \
                  #((LET w = m) (LET v = (w :| Counter)) (LET k = [v.zero]) \
                  (SIZE (USING empty SCOPE ((LET z = k) (1)))))\n\
                  PRINT (HAND ints)";
    assert_eq!(caching(source), 1);
    assert_eq!(ran(1, source).printed, "1");
}

#[test]
fn a_binder_a_hop_hands_on_adopts_its_types_out_of_the_body_building_it() {
    // `held` is built in the loop's cell, where the hop reads it, over a view whose type lies in
    // the scratch of the hop building it.
    for (first, second) in [
        ("(m :| Counter)", "(MATCH n WITH #{9: ints, _: m})"),
        ("({it = m}).it", "(m :| Counter)"),
        ("(m :| Counter)", "(m :| Counter)"),
    ] {
        let source = format!(
            "EXPR #(ONE m :Module n :Number) -> Str = #(\
             (LET held = {first}) \
             (EXPR #(INONE k :Number) -> Str = #(TWO held (n - 1))) \
             (MATCH n WITH #{{0: \"done\", _: (INONE n)}}))\n\
             EXPR #(TWO m :Module n :Number) -> Str = #(\
             (LET held = {second}) \
             (EXPR #(INTWO k :Number) -> Str = #(ONE held (n - 1))) \
             (MATCH n WITH #{{0: \"done\", _: (INTWO n)}}))\n\
             PRINT (ONE ints 4)"
        );
        assert!(caching(&source) > 0, "{source}");
        assert_eq!(ran(1, &source).printed, "done", "{source}");
    }
}

#[test]
fn a_received_list_passed_on_is_not_entered() {
    let adopted = |length: usize| {
        let source = received_list(length);
        assert_eq!(caching(&source), 1);
        crate::values::ADOPTED.with(|adopted| adopted.set(0));
        assert_eq!(ran(DEPTHS[0], &source).printed, "done");
        crate::values::ADOPTED.with(Cell::get)
    };
    assert_eq!(adopted(8), adopted(64));
}

#[test]
fn a_member_of_a_received_value_passed_on_adopts_a_hop_at_a_time() {
    // Each hop passes on `(ATTR link next)`, the rest of the chain, through a keyworded tail call
    // and, in the second program, a call by name too: an exit adopting it whole would walk the
    // chain each hop, so the operator run's adoptions would grow with the square of its depth.
    for source in [invariant_loop(), BY_NAME_WALK.to_string()] {
        assert_eq!(caching(&source), 1);
        let adopted = |depth: u32| {
            crate::values::ADOPTED.with(|adopted| adopted.set(0));
            assert_eq!(ran(depth, &source).printed, "7");
            crate::values::ADOPTED.with(Cell::get)
        };
        let counts = DEPTHS.map(adopted);
        assert!(counts[0] > 0, "the loop's exits adopt");
        assert_flat("adoptions", counts);
    }
}

#[test]
fn a_barrier_called_caching_frame_keeps_its_blocks_value() {
    let source = "SIG Maker = #[(VAL mk :(FN :{m :Counter} -> :(LIST OF Number)))]\n\
                  MODULE makers = (LET mk = (FN :{m :Counter} -> :(LIST OF Number) = \
                  #((LET v = (m :| Counter)) (USING empty SCOPE ([4])))))\n\
                  LET seen = (makers :| Maker)\n\
                  LET twice = (FN :{n :Number} -> :(LIST OF Number) = \
                  #((LET r = (seen.mk {m = ints})) (LET s = (seen.mk {m = ints})) (r)))\n\
                  PRINT (twice {n = 0})";
    assert_eq!(caching(source), 1);
    assert_eq!(ran(1, source).printed, "[4]");
}

/// The nodes each caching body's steps laid through its chains over one run of `program`, by the
/// body's kind: in the scratch branch, then in the agent tier. Empty where `program` refuses at
/// load.
fn laid(program: &str) -> Vec<(&'static str, usize, usize)> {
    let Ok(mut substrate) =
        CellSubstrate::load::<Koan>(program, "<measured>", 2, BuildBudget::default(), output())
    else {
        return Vec::new();
    };
    let kinds: BTreeMap<usize, &'static str> = substrate.with(|running| {
        let (mut kinds, mut stack) = (BTreeMap::new(), vec![running.program().shape()]);
        while let Some(shape) = stack.pop() {
            let kind = match shape.kind() {
                ShapeKind::Program => "program",
                ShapeKind::Callable => "callable",
                ShapeKind::Code => "code",
                ShapeKind::Block => "block",
                ShapeKind::Module => "module",
            };
            if kinds
                .insert(std::ptr::from_ref(shape).addr(), kind)
                .is_none()
            {
                stack.extend(shape.nested_shapes().iter().map(|(_, nested)| *nested));
            }
        }
        kinds
    });
    LAID.with(|laid| laid.borrow_mut().clear());
    let _ = substrate.with(|running| running.ran());
    LAID.with(|laid| {
        (laid.borrow().iter())
            .map(|(shape, &(scratch, warm))| {
                (kinds.get(shape).copied().unwrap_or("?"), scratch, warm)
            })
            .collect()
    })
}

/// The measurement the type-tiers work reads: the nodes laid through caching chains over the
/// tutorial's runnable programs, then per caching body over the flat-loop programs at each of
/// [`DEPTHS`]. Run with `cargo test laid_through_caching_chains -- --ignored --nocapture`.
#[test]
#[ignore]
fn laid_through_caching_chains() {
    let tutorial: usize = (tutorial_snippets().iter())
        .flat_map(|(_, code)| laid(code))
        .map(|(_, scratch, warm)| scratch + warm)
        .sum();
    println!("tutorial programs: {tutorial} nodes laid through caching chains\n");
    println!("| program | body | depth | scratch nodes | warm nodes |\n|---|---|---|---|---|");
    let programs = [
        ("hosted peeks", hosted_peeks()),
        ("wrapped peeks", wrapped_peeks()),
        ("invariant loop", invariant_loop()),
        ("parking loop", PARKING_LOOP.to_string()),
        ("varying loop", varying_loop()),
        ("helper loop", HELPER_LOOP.to_string()),
        ("mixed chain", mixed_chain()),
    ];
    for (name, source) in &programs {
        for depth in DEPTHS {
            for (kind, scratch, warm) in laid(&program(depth, source)) {
                println!("| {name} | {kind} | {depth} | {scratch} | {warm} |");
            }
        }
    }
}

/// Overloads of `PICK` at `Number`, at `Str` and at any type, and `BOTH`, whose `PICK a` waits on
/// `Elt`.
const BOTH: &str = "EXPR #(PICK x :Number) -> Str = #(\"n\")\n\
                    EXPR #(PICK x :Str) -> Number = #(1)\n\
                    EXPR FOR ALL #[Item] #(PICK x :Item) -> Str = #(\"any\")\n\
                    EXPR FOR ALL #[Elt] #(BOTH a :Elt AND b :Elt) -> (Str | Number) = #((LET p = (PICK a)) (p))\n";

/// `CARRIER`, which views the module it is handed, and `one`, a module a `Holder` reads.
const CARRIER: &str = "EXPR #(CARRIER m :Counter) -> Number = #((LET v = (m :| Counter)) (7))\n\
                       MODULE one = (LET held = 1)\n";

/// Calls of `CARRIER` over views of `words` and then `ints` composed and evaluated at run.
const EVICTING: &str = "LET a = (CARRIER (EVAL #($words :| $Counter) -> Counter))\n\
                        LET b = (CARRIER (EVAL #($ints :| $Counter) -> Counter))\n";

/// `OUTER`, whose callable `g` views the module it is handed by name.
const OUTER: &str = "EXPR #(OUTER m :Counter) -> Number = #((LET w = (m :| Counter)) \
                     (LET g = (FN :{k :Holder} -> Number = #((LET v = (k :| Holder)) (7)))) \
                     (g {k = one}))\n";

/// `MAKER`, returning a callable that views the module it is handed.
const MAKER: &str = "EXPR #(MAKER m :Counter) -> :(FN :{k :Holder} -> Number) = #((LET v = (m :| Counter)) \
                     (FN :{k :Holder} -> Number = #((LET w = (k :| Holder)) (7))))\n";

/// `NEST`, returning `g`, which views the module it is handed and returns a callable of its own.
const NEST: &str = "EXPR #(NEST m :Counter) -> :(FN :{k :Holder} -> :(FN :{n :Number} -> Number)) = #((LET v = (m :| Counter)) \
                    (FN :{k :Holder} -> :(FN :{n :Number} -> Number) = #((LET w = (k :| Holder)) \
                    (FN :{n :Number} -> Number = #(n + 1)))))\n";

/// `MAKE`, which views its module and returns a lambda calling `INNER`, which `MAKE` declares
/// and which views the module it is handed.
const MAKE: &str = "EXPR #(MAKE m :Counter) -> :(FN :{} -> Number) = #((LET w = (m :| Counter)) \
                    (EXPR #(INNER k :Holder) -> Number = #((LET v = (k :| Holder)) (7))) \
                    (FN :{} -> Number = #(INNER one)))\n";

/// `PASS`, which reads nothing of `m` and hands it on to [`CARRIER`].
const PASS: &str = "EXPR #(PASS m :Counter) -> Number = #(CARRIER m)\n";

/// `MAKESET`, a functor over an `Ordered` module, and `FRESH`, which hands its own on to it, as the
/// tutorial writes them.
const FRESH: &str = "SIG Ordered = #[(VAL compare :Number)]
SIG Collection FOR ALL #[Set] = #[(VAL empty :Set)]
MODULE up = (LET compare = 1)
EXPR #(MAKESET elem :Ordered) -> Collection = #(
  (MODULE built OVER #[elem] = (LET empty = [elem.compare]))
  (built :| Collection)
)
EXPR #(FRESH elem :Ordered) -> Collection = #(
  (LET made = (MAKESET elem))
  (LET kept :(made.Set) = made.empty)
  made
)
";

/// Every program above, named, over [`CARRIER`]: what the measurement runs beside the tutorial.
pub(super) fn fixtures() -> Vec<(String, String)> {
    let sources = [
        format!("{BOTH}PRINT (BOTH 1 AND 2)"),
        "PRINT (CARRIER ints)\nPRINT (CARRIER (ints :| Counter))".to_owned(),
        "PRINT (CARRIER (ints :! Counter))".to_owned(),
        format!("{OUTER}PRINT (OUTER ints)"),
        format!("{MAKER}LET g = (MAKER ints)\nPRINT (g {{k = one}})"),
        format!(
            "{NEST}LET g = (NEST ints)\nLET h = (g {{k = one}})\n{EVICTING}PRINT (h {{n = 1}})"
        ),
        format!("{MAKE}LET l = (MAKE (EVAL #($ints) -> Counter))\n{EVICTING}PRINT (l {{}})"),
        "EXPR #(PASSER m :Counter) -> Number = #((LET w = (m :| Counter)) (CARRIER m))\n\
         PRINT (PASSER (EVAL #($ints) -> Counter))"
            .to_owned(),
        "LET peek = (FN :{k :Holder} -> Number = #((LET v = (k :| Holder)) (7)))\n\
         PRINT (peek {k = one})"
            .to_owned(),
        format!("{PASS}PRINT (PASS ints)"),
        format!("{FRESH}PRINT (FRESH up)\nLET same = (MAKESET up)\n"),
    ];
    (sources.into_iter())
        .map(|source| (source.clone(), program(0, &format!("{CARRIER}{source}"))))
        .collect()
}

/// The questions each kind records per unit record over the example programs, and how many units
/// held: what the item that states every rule's question measures before and after.
#[test]
#[ignore = "a measurement: run it with --ignored --nocapture"]
fn questions_over_the_example_programs() {
    use crate::dispatch::walk::{HELD, TALLY, Tallied, UNMARKED};
    use crate::scope::OpenKind;
    TALLY.with(|tally| tally.set([Tallied::default(); UNMARKED]));
    HELD.with(|held| held.set(0));
    let programs = (tutorial_snippets().into_iter()).chain(fixtures());
    let (mut ran, mut refused, mut derived) = (0, 0, 0);
    let mut loading = std::time::Duration::ZERO;
    for (_, code) in programs {
        let started = std::time::Instant::now();
        let loaded =
            CellSubstrate::load::<Koan>(&code, "<measured>", 2, BuildBudget::default(), output());
        loading += started.elapsed();
        let Ok(mut substrate) = loaded else {
            refused += 1;
            continue;
        };
        ran += 1;
        derived += substrate.with(|running| {
            let names = running
                .program()
                .facts()
                .base_layer()
                .derived()
                .names()
                .len();
            let _ = running.ran();
            names
        });
    }
    println!("programs run: {ran}, refused at load: {refused}");
    println!("derived names laid at load: {derived}, load time: {loading:?}");
    let rows = TALLY.with(std::cell::Cell::get);
    println!("| kind | records | marks | per record |");
    println!("|---|---|---|---|");
    for (kind, row) in OpenKind::ALL.iter().zip(rows.iter()) {
        let per = match row.records {
            0 => 0.0,
            records => row.marks as f64 / records as f64,
        };
        println!("| {kind:?} | {} | {} | {per:.2} |", row.records, row.marks);
    }
    println!("held: {}", HELD.with(std::cell::Cell::get));
}

/// The solves the load stores whole over the example programs, per consumer and by why: what the
/// item that has a solve report what it could not establish measures before and after.
#[test]
#[ignore = "a measurement: run it with --ignored --nocapture"]
fn solves_stored_whole_over_the_example_programs() {
    use crate::elaborate::judge::{STORED_WHOLE, WHY};
    STORED_WHOLE.with(|table| table.set([[0; WHY]; 4]));
    let programs = (tutorial_snippets().into_iter()).chain(fixtures());
    let (mut ran, mut refused) = (0, 0);
    for (_, code) in programs {
        let loaded =
            CellSubstrate::load::<Koan>(&code, "<measured>", 2, BuildBudget::default(), output());
        let Ok(mut substrate) = loaded else {
            refused += 1;
            continue;
        };
        ran += 1;
        substrate.with(|running| {
            let _ = running.ran();
        });
    }
    println!("programs run: {ran}, refused at load: {refused}");
    println!(
        "| consumer | total | through end | chose member | failed fit | unadmitted | unjudged \
         | conditions | meets | downstream | rebounds |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|");
    let consumers = [
        "call result",
        "instance argument",
        "instance",
        "construction",
    ];
    for (consumer, row) in consumers
        .iter()
        .zip(STORED_WHOLE.with(std::cell::Cell::get))
    {
        let cells: Vec<String> = row.iter().map(usize::to_string).collect();
        println!("| {consumer} | {} |", cells.join(" | "));
    }
}

/// Every shape under `shape`, itself included, depth first.
pub(super) fn every_shape<'graph>(
    shape: &'graph BodyShape<'graph>,
    out: &mut Vec<&'graph BodyShape<'graph>>,
) {
    out.push(shape);
    for (_, nested) in shape.nested_shapes() {
        every_shape(nested, out);
    }
}

/// Bodies viewing a parameter, a capture alone, a block's operand, and nothing.
const KEYED: &str = "EXPR #(OUTER m :Counter) -> Number = \
                     #((LET g = (FN :{x :Number} -> Number = #((LET v = (m :| Counter)) (x)))) (g {x = 1}))\n\
                     EXPR #(BLOCKED m :Counter k :Number) -> Number = \
                     #(USING empty SCOPE ((LET v = (m :| Counter)) (k)))\n\
                     LET plain = (FN :{x :Number} -> Number = #(x))\n";

#[test]
fn no_run_cell_interns_into_the_agent_tier() {
    // An invariant view, a view in a `Str`-returning helper, a mixed tail chain, a nominal over a type
    // binder and varying content: no step lays a type in the agent tier.
    let boxed = String::from(
        "EXPR #(BOXED Elt :Type) -> Number = #((NEWTYPE Box = :{v :Elt}) (1))\n\
         PRINT (BOXED Number)\nPRINT (BOXED Number)",
    );
    let sources = [
        invariant_loop(),
        format!("{STR_INVARIANT}PRINT (COUNTDOWN ints chain)\n"),
        hosted_peeks(),
        wrapped_peeks(),
        mixed_chain(),
        varying_loop(),
        boxed,
    ]
    .map(|source| untraced(&source));
    for source in &sources {
        let [(tiers, ..)] = runs(source, 1, |_| {})[..] else {
            unreachable!()
        };
        assert_eq!(
            tiers.stepped, 0,
            "a step laid a type in the agent tier in\n{source}"
        );
    }
}

#[test]
fn every_shape_of_a_load_has_its_own_segment_and_every_load_the_same() {
    let source = format!("{PRELUDE}{INVARIANT}{KEYED}LET q = #(1)\n");
    let segments = || {
        loaded(&source, |program| {
            let mut shapes = Vec::new();
            every_shape(program.shape(), &mut shapes);
            (shapes.iter())
                .map(|shape| (shape.kind(), shape.segment()))
                .collect::<Vec<_>>()
        })
    };
    let first = segments();
    let distinct: std::collections::BTreeSet<_> =
        first.iter().map(|(_, segment)| *segment).collect();
    assert_eq!(distinct.len(), first.len(), "no two shapes share a segment");
    for kind in [
        ShapeKind::Callable,
        ShapeKind::Block,
        ShapeKind::Module,
        ShapeKind::Code,
    ] {
        assert!(
            first.iter().any(|(each, _)| *each == kind),
            "the program holds a {kind:?} shape"
        );
    }
    assert_eq!(segments(), first, "a second load assigns the same segments");
}

/// What one load of `source` at depth 1 leaves after each run: the tiers and what it printed;
/// `between` runs on the loaded program between the runs.
pub(super) fn runs(
    source: &str,
    count: usize,
    between: impl Fn(&mut crate::program::Running<'_>),
) -> Vec<(Tiers, String)> {
    let program = program(1, source);
    let mut substrate =
        CellSubstrate::load::<Koan>(&program, "<test>", 2, BuildBudget::default(), output())
            .unwrap_or_else(|error| panic!("the program loads: {error}"));
    (0..count)
        .map(|_| {
            WRITTEN.with(|written| written.borrow_mut().clear());
            TIERS.with(|tiers| tiers.set(Tiers::default()));
            substrate
                .with(|running| running.ran())
                .expect("the program runs");
            substrate.with(|running| between(running));
            let printed = WRITTEN.with(|written| written.borrow().join("\n"));
            (TIERS.with(Cell::get), printed)
        })
        .collect()
}

#[test]
fn a_loop_called_twice_finds_every_warm_type_laid() {
    let once = untraced(&format!("{INVARIANT}PRINT (COUNTDOWN ints chain)\n"));
    let [(alone, ..)] = runs(&once, 1, |_| {})[..] else {
        unreachable!()
    };
    let twice = untraced(&format!("{once}PRINT (COUNTDOWN ints chain)"));
    let [(both, ref printed)] = runs(&twice, 1, |_| {})[..] else {
        unreachable!()
    };
    assert_eq!(printed, "7\n7");
    assert_eq!(
        (alone.stepped, both.stepped),
        (0, 0),
        "no step lays a type in the agent tier"
    );
    assert_eq!(
        both.agent, alone.agent,
        "the second caller finds every warm type laid"
    );
    let apart = untraced(&format!("{once}PRINT (COUNTDOWN words chain)"));
    let [(_, ref printed)] = runs(&apart, 1, |_| {})[..] else {
        unreachable!()
    };
    assert_eq!(printed, "7\n7");
}

#[test]
fn a_callable_born_in_a_viewing_frame_or_its_block_runs() {
    let inner =
        "(LET g = (FN :{x :Number} -> Number = #((LET v = (m :| Counter)) (x)))) (g {x = 1})";
    for body in [inner.to_string(), format!("(USING empty SCOPE ({inner}))")] {
        let source = untraced(&format!(
            "EXPR #(OUTER m :Counter) -> Number = #((LET w = (m :| Counter)) {body})\n\
             PRINT (OUTER ints)"
        ));
        let [(_, ref printed)] = runs(&source, 1, |_| {})[..] else {
            unreachable!()
        };
        assert_eq!(printed, "1", "{body}");
    }
}

#[test]
fn a_loop_under_the_smallest_budget_prints_as_under_the_default() {
    let source = untraced(&format!(
        "{INVARIANT}PRINT (COUNTDOWN ints chain)\nPRINT (COUNTDOWN words chain)\n\
         PRINT (COUNTDOWN ints chain)"
    ));
    let tight = ran_under(DEPTHS[0], &source, SMALLEST);
    assert_eq!(tight.printed, "7\n7\n7");
    let roomy = ran(DEPTHS[0], &source);
    assert_eq!(roomy.printed, tight.printed);
}

/// The smallest budget: every miss evicts every composition no cell holds.
pub(super) const SMALLEST: BuildBudget = BuildBudget {
    bytes: NonZeroUsize::MIN,
};

#[test]
fn a_helper_viewing_a_module_built_each_hop_holds_the_region_and_agent_tier_flat() {
    // `PEEK` views a module built over each hop's link, content the run produced; `WRAP` views
    // `ints`, load content. Under the smallest budget the region and the agent tier hold flat.
    let source = untraced(&wrapped_peeks());
    let [few, many] = ENDS.map(|depth| ran_under(depth, &source, SMALLEST));
    for ran in [&few, &many] {
        assert_eq!(ran.printed, "done");
    }
    assert_eq!(few.tiers.region, many.tiers.region);
    assert_eq!(few.tiers.agent, many.tiers.agent, "no `PEEK` binding rests");
}

#[test]
fn a_frame_viewing_a_module_built_each_hop_holds_its_region_flat() {
    let source = "EXPR #(OUTER m :Holder) -> Number = \
                  #((LET w = (m :| Holder)) \
                  (LET g = (FN :{x :Number} -> Number = #((LET v = (m :| Holder)) (x)))) \
                  (g {x = 1}))\n\
                  EXPR #(DRIVE link :Link) -> Number = \
                  #((MODULE m OVER #[link] = (LET held = link)) (LET seen = (OUTER m)) \
                  (ONWARD (ATTR link next)))\n\
                  EXPR #(ONWARD rest :(Link | Null)) -> Number = \
                  #(MATCH rest WITH #{Link: (DRIVE it), Null: (7)})\n\
                  PRINT (DRIVE chain)";
    // `OUTER` views a module built over each hop's link, content the run produced, and so does
    // the `g` each hop births: the region holds flat in depth.
    let [few, many] = ENDS.map(|depth| ran_under(depth, source, SMALLEST));
    for ran in [&few, &many] {
        assert_eq!(ran.printed, "7");
    }
    assert_eq!(few.tiers.region, many.tiers.region);
}

#[test]
fn a_callable_runs_after_the_calls_its_frame_waits_on_under_the_smallest_budget() {
    // Each hop of `SWEEP` calls `TOUCH` on `ints`, then on `words`, under the smallest budget and
    // the default one, before `g`, born in `OUTER`'s frame, runs.
    let source = "EXPR #(TOUCH m :Counter) -> Str = #((LET v = (m :| Counter)) (\"x\"))\n\
                  EXPR #(SWEEP link :(Link | Null)) -> Str = \
                  #((LET a = (TOUCH ints)) (LET b = (TOUCH words)) \
                  (MATCH link WITH #{Link: (SWEEP (ATTR it next)), Null: (\"done\")}))\n\
                  EXPR #(OUTER m :Counter) -> Number = #((LET w = (m :| Counter)) \
                  (LET g = (FN :{x :Number} -> Number = #((LET v = (m :| Counter)) (x)))) \
                  (LET swept = (SWEEP chain)) (g {x = 1}))\n\
                  PRINT (OUTER ints)";
    let source = &untraced(source);
    let tight = ran_under(2, source, SMALLEST);
    assert_eq!(tight.printed, "1");
    let roomy = ran(2, source);
    assert_eq!(roomy.printed, "1");
}

/// The allocations one run of `source` makes.
fn allocations(source: &str) -> u64 {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 2, BuildBudget::default(), output())
            .unwrap_or_else(|error| panic!("the program loads: {error}"));
    let before = crate::tests::allocation_count();
    substrate
        .with(|running| running.ran())
        .expect("the program runs");
    crate::tests::allocation_count() - before
}

#[test]
fn a_call_over_a_list_costs_below_the_lists_length() {
    // The view of the module born over the list routes cold.
    let source = |list: &str, count: usize| {
        let mut source = format!(
            "{PRELUDE}EXPR FOR ALL #[Elt] #(TAKE xs :Elt) -> Number = \
             #((MODULE h OVER #[xs] = (LET held = xs)) (LET seen = (h :| Holder)) (1))\n\
             LET l = [{list}]\n"
        );
        source.push_str(&"PRINT (TAKE l)\n".repeat(count));
        source
    };
    let per_birth = |length: usize| {
        let list = (0..length)
            .map(|at| at.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        (allocations(&source(&list, 4)) - allocations(&source(&list, 1))) / 3
    };
    let (short, long) = (per_birth(1), per_birth(64));
    assert!(
        long - short < 64,
        "a birth over a 64-element list costs {long} allocations against {short} over one"
    );
}

#[test]
fn a_callees_callable_views_the_module_its_caller_passes() {
    // `SHARE` receives `m`, which `g`'s view waits on, from `OUTER`, which views it too.
    let source = "EXPR #(SHARE m :Counter) -> Number = \
                  #((LET g = (FN :{x :Number} -> Number = #((LET v = (m :| Counter)) (x)))) \
                  (g {x = 1}))\n\
                  EXPR #(OUTER m :Counter) -> Number = #((LET w = (m :| Counter)) (SHARE m) (2))\n\
                  PRINT (OUTER ints)";
    let [(_, ref printed)] = runs(&untraced(source), 1, |_| {})[..] else {
        unreachable!()
    };
    assert_eq!(printed, "2");
}

/// [`INVARIANT`] returning `Str`: the same loop, ending in a string.
const STR_INVARIANT: &str = "EXPR #(COUNTDOWN m :Counter link :Link) -> Str = \
                                #((LET v = (m :| Counter)) \
                                (ONWARD m (ATTR link next)))\n\
                                EXPR #(ONWARD m :Counter rest :(Link | Null)) -> Str = \
                                #(MATCH rest WITH #{Link: (COUNTDOWN m it), Null: (\"seven\")})\n";

#[test]
fn a_str_loop_called_twice_finds_every_warm_type_laid() {
    let once = untraced(&format!("{STR_INVARIANT}PRINT (COUNTDOWN ints chain)\n"));
    let [(alone, ..)] = runs(&once, 1, |_| {})[..] else {
        unreachable!()
    };
    let twice = untraced(&format!("{once}PRINT (COUNTDOWN ints chain)"));
    let [(both, ref printed)] = runs(&twice, 1, |_| {})[..] else {
        unreachable!()
    };
    assert_eq!(printed, "seven\nseven");
    assert_eq!(
        (alone.stepped, both.stepped),
        (0, 0),
        "no step lays a type in the agent tier"
    );
    assert_eq!(
        both.agent, alone.agent,
        "the second park finds every warm type laid"
    );
    assert!(
        alone.agent_verdicts > 0,
        "the view's verdicts are recorded warm"
    );
    assert_eq!(
        both.agent_verdicts, alone.agent_verdicts,
        "the second park records no verdict anew"
    );
}

#[test]
fn a_callable_born_in_a_viewing_frame_runs() {
    let inner =
        "(LET g = (FN :{x :Number} -> Number = #((LET v = (m :| Counter)) (x)))) (g {x = 1})";
    for body in [inner.to_string(), format!("(USING empty SCOPE ({inner}))")] {
        let source = untraced(&format!(
            "EXPR #(OUTER m :Counter) -> Number = #((LET w = (m :| Counter)) {body})\n\
             PRINT (OUTER ints)"
        ));
        let [(_, ref printed)] = runs(&source, 1, |_| {})[..] else {
            unreachable!()
        };
        assert_eq!(printed, "1", "{body}");
    }
}

#[test]
fn a_callee_admitting_any_births_a_callable_viewing_its_module() {
    // `OUTER` views `m`; `SHARE`, whose `m :Elt` admits anything, births `g`, which views it where
    // it is a `Counter`.
    let source = "EXPR FOR ALL #[Elt] #(SHARE m :Elt) -> Number = \
                  #((LET g = (FN :{x :Number} -> Number = \
                  #(MATCH m WITH #{Counter: ((LET v = (it :| Counter)) (x)), _: (0)}))) \
                  (g {x = 1}))\n\
                  EXPR #(OUTER m :Counter) -> Number = #((LET w = (m :| Counter)) (SHARE m) (2))\n\
                  PRINT (OUTER ints)";
    let [(_, ref printed)] = runs(&untraced(source), 1, |_| {})[..] else {
        unreachable!()
    };
    assert_eq!(printed, "2");
}

#[test]
fn a_caching_call_runs_beside_a_scratch_laid_before_it() {
    // `VARY` caches, so it lays a scratch branch through the caching chain; the loop asked for at
    // the same park runs on a caching chain of its own next.
    let vary = "EXPR #(VARY link :Link) -> Str = \
                #((MODULE m OVER #[link] = (LET held = link)) \
                (LET seen = (m :| Holder)) \
                (FURTHER (ATTR link next)))\n\
                EXPR #(FURTHER rest :(Link | Null)) -> Str = \
                #(MATCH rest WITH #{Link: (VARY it), Null: (\"done\")})\n";
    let printed = |calls: &str| {
        let [(_, ref printed)] =
            runs(&format!("{STR_INVARIANT}{vary}PRINT {calls}"), 1, |_| {})[..]
        else {
            unreachable!()
        };
        printed.clone()
    };
    let both = printed("{first = (VARY chain), second = (COUNTDOWN ints chain)}");
    assert_eq!(both, "{first = done, second = seven}");
    assert_eq!(
        (printed("(VARY chain)"), printed("(COUNTDOWN ints chain)")),
        ("done".to_string(), "seven".to_string())
    );
}

/// `BOXED`, which composes a nominal over a type. `ASK` composes a record type at run and hands it
/// to `BOXED` by a child; `HOPPING` composes it and hands it by a child to `HOP`, which passes it
/// on to `BOXED` by a tail hop.
const BOXED: &str = "EXPR #(BOXED Elt :Type) -> Number = #((NEWTYPE Box = :{v :Elt}) (1))\n\
                     EXPR #(HOP Elt :Type) -> Number = #(BOXED Elt)\n\
                     EXPR #(ASK Elt :Type) -> Number = \
                     #((LET r = (BOXED :{a :Elt b :Elt})) (r))\n\
                     EXPR #(HOPPING Elt :Type) -> Number = \
                     #((LET r = (HOP :{a :Elt b :Elt})) (r))\n";

#[test]
fn a_type_composed_at_run_is_handed_on_by_a_child_or_a_hop() {
    // Each asker composes a record type from its own `Elt` and hands it to `BOXED`, by a child or
    // by a tail hop, once or twice.
    for asker in ["ASK", "HOPPING"] {
        let number = "(EVAL #(Number) -> Type)";
        let once = ran(DEPTHS[0], &format!("{BOXED}PRINT ({asker} {number})\n"));
        let twice = ran(
            DEPTHS[0],
            &format!("{BOXED}LET first = ({asker} {number})\nPRINT ({asker} {number})\n"),
        );
        assert_eq!((once.printed.as_str(), twice.printed.as_str()), ("1", "1"));
    }
}

/// A loop over a written module and over one an `EVAL` returns prints the same.
#[test]
fn a_loop_over_a_written_module_prints_as_over_an_evaluated_one() {
    let traced = ran(DEPTHS[0], &invariant_loop());
    let untraced = ran(DEPTHS[0], &untraced(&invariant_loop()));
    assert_eq!(traced.printed, untraced.printed);
}

#[test]
fn a_loop_excepting_an_entry_refusal_each_hop_holds_flat() {
    // Each hop's `EXCEPT` takes the refusal its composed code's entry makes, beside a view over a
    // module made of its link. An `EVAL` makes its frame porous, so no hop caches; each builds its
    // `Fault` in its own region, and the loop holds flat.
    let source = "EXPR #(LOOP link :Link) -> Number = \
                  #((MODULE m OVER #[link] = (LET held = link)) (LET seen = (m :| Holder)) \
                  (LET parts = [#(missing)]) \
                  (LET c = (EVAL #($..parts) -> Number EXCEPT #(0))) \
                  (ONWARD (ATTR link next)))\n\
                  EXPR #(ONWARD rest :(Link | Null)) -> Number = \
                  #(MATCH rest WITH #{Link: (LOOP it), Null: (7)})\n\
                  PRINT (LOOP chain)";
    assert_eq!(caching(source), 0);
    let [few, many] = at_ends(source);
    assert_eq!((few.printed.as_str(), few.root), ("7", 0));
    assert_eq!(few, many);
}

#[test]
fn a_shares_loop_excepting_an_entry_refusal_each_hop_holds_its_hosts_region_flat() {
    // A `Str`-returning loop's hops are co-tenants of one host, so the `Fault` each hop's
    // `EXCEPT` builds lands in the host's region.
    let source = "EXPR #(LOOP link :Link) -> Str = \
                  #((MODULE m OVER #[link] = (LET held = link)) (LET seen = (m :| Holder)) \
                  (LET parts = [#(missing)]) \
                  (LET c = (EVAL #($..parts) -> Number EXCEPT #(0))) \
                  (ONWARD (ATTR link next)))\n\
                  EXPR #(ONWARD rest :(Link | Null)) -> Str = \
                  #(MATCH rest WITH #{Link: (LOOP it), Null: (\"done\")})\n\
                  PRINT (LOOP chain)";
    let [few, many] = at_ends(source);
    assert_eq!((few.printed.as_str(), few.root), ("done", 0));
    assert_eq!(few, many);
}

#[test]
fn an_excepts_fault_outlives_its_frame() {
    // `GUARDED` views the module it is handed, but its `EVAL` makes its body porous, so it caches
    // nothing: the `Fault` its `EXCEPT` takes is built in its frame's region, and what the block
    // reads of it leaves the frame as any value does.
    let source = "EXPR #(GUARDED m :Holder) -> (LIST OF Number) = \
                  #((LET v = (m :| Holder)) (LET parts = [#(PRINT 1), #(4 + missing)]) \
                  (EVAL #($..parts) -> (LIST OF Number) EXCEPT #(it.span.path)))\n\
                  MODULE h = (LET held = 1)\n\
                  PRINT (GUARDED h)";
    assert_eq!(caching(source), 0, "`GUARDED` caches nothing");
    assert_eq!(run(&format!("{PRELUDE}{source}")), "[1]");
}

/// A callable offered to code describes what that code passes it: `LOOP`'s written tail hops pass
/// `elem` on bare, but the code `RUN` evaluates calls it with another module, so its frame
/// describes strings, not the numbers its first frame saw.
#[test]
fn a_callable_offered_to_code_describes_what_the_code_passes_it() {
    let source = "SIG Has FOR ALL #[Elt] = #[(VAL v :Elt)]\n\
                  MODULE nums = (LET v = 1)\n\
                  MODULE strs = (LET v = \"s\")\n\
                  EXPR #(DESCRIBE xs :(LIST OF Number)) -> Str = #(\"numbers\")\n\
                  EXPR #(DESCRIBE xs :(LIST OF Str)) -> Str = #(\"strings\")\n\
                  EXPR FOR ALL #[Elem] #(DESCRIBE xs :(LIST OF Elem)) -> Str = #(\"a list\")\n\
                  EXPR #(RUN code :(Expression NEEDING #[(LOOP _ AT _)])) -> Str = \
                  #(EVAL code -> Str)\n\
                  EXPR #(LOOP elem :Has AT n :Number) -> Str = #(\n  \
                  (PRINT (DESCRIBE [elem.v]))\n  \
                  (MATCH n WITH #{0: (PRINT \"done\"), 1: (LOOP elem AT 0), \
                  _: (RUN #(\\(LOOP $strs AT 1)))})\n)\n\
                  LOOP nums AT 2\n";
    assert_eq!(
        ran(DEPTHS[0], source).printed,
        "numbers\nstrings\nstrings\ndone"
    );
}
