//! Activations bound to content the run produced: what a frame's instances answer at its entry and
//! at each statement seam a fact waits on, read through the outputs and faults a run gives.

use crate::parse::ExpressionPart;
use crate::program::Program;
use crate::scope::{BodyShape, Narrowing, Segment, ShapeKind, Site};

use super::caching::{Ran, ran_under};
use super::statics::{loaded, slot};
use crate::values::BuildBudget;

/// Two overloads of `PICK`, one at any type and one at `Str`: the load names no record type.
const PICK: &str = "EXPR FOR ALL #[Other] #(PICK x :Other) -> Str = #(\"n\")\n\
                    EXPR #(PICK x :Str) -> Number = #(1)\n";

/// `WRAP`, whose `PICK x` waits on `Elt`, and `PAIR`, which hands it a record it builds from its
/// own argument: a type the run composes.
const WRAP: &str = "EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> (Str | Number) = #((LET p = (PICK x)) (p))\n\
                    EXPR FOR ALL #[Item] #(PAIR y :Item) -> (Str | Number) = #(WRAP {a = y, b = y})\n";

/// `VIA`, handing its argument on to `callee` and returning `returned`, which reads `Elem`: a call
/// whose solution the load cannot fix, so its callee composes what it builds at run.
fn via(callee: &str, returned: &str) -> String {
    format!("EXPR FOR ALL #[Elem] #(VIA y :Elem) -> {returned} = #({callee} y)\n")
}

/// Run `source`.
fn ran(source: &str) -> Ran {
    ran_under(0, source, BuildBudget::default())
}

/// The callable of `program` whose slots bind `names`, in slot order.
fn callable<'graph>(program: &Program<'graph>, names: &[&str]) -> &'graph BodyShape<'graph> {
    nested(program, ShapeKind::Callable, names)
}

/// The body of `kind` in `program` whose slots bind `names`, in slot order.
fn nested<'graph>(
    program: &Program<'graph>,
    kind: ShapeKind,
    names: &[&str],
) -> &'graph BodyShape<'graph> {
    let named = |shape: &BodyShape<'_>| {
        (0..shape.slots())
            .map(|index| {
                let symbol = shape.slot_name(crate::scope::Slot(index as u32)).symbol();
                program.symbols().display(symbol).to_string()
            })
            .collect::<Vec<_>>()
    };
    (program.shapes().bodies().iter())
        .find(|nested| nested.kind() == kind && named(nested) == names)
        .unwrap_or_else(|| {
            let all: Vec<_> = (program.shapes().bodies().iter())
                .map(|nested| named(nested))
                .collect();
            panic!("a {kind:?} body binds {names:?}: {all:?}")
        })
}

/// The site of `WRAP`'s `PICK x`, and whether the load selected it.
fn wraps_pick(source: &str) -> (Segment, Site, bool) {
    loaded(&super::caching::program(0, source), |program| {
        let wrap = callable(program, &["p", "x", "Elt"]);
        let Some(ExpressionPart::Expression(node)) = wrap.rhs(slot(program, wrap, "p")) else {
            panic!("`p` is bound to a call");
        };
        let site = wrap.site_of_node(node);
        let closing = crate::memory::Bump::new();
        let narrowing = program
            .facts()
            .use_statics(&program.tiers().resting(), &closing, wrap, site)
            .narrowing;
        (
            wrap.segment(),
            site,
            matches!(narrowing, Narrowing::Selected(_)),
        )
    })
}

thread_local! {
    /// Each use a frame found selected in its facts, by its body's segment and its site.
    static CHOSEN: std::cell::RefCell<Vec<(Segment, Site)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Note a use a frame found selected.
fn chose(segment: Segment, site: Site, _: crate::source::SourceRef, selected: bool) {
    if selected {
        CHOSEN.with(|chosen| chosen.borrow_mut().push((segment, site)));
    }
}

#[test]
fn a_frame_bound_to_run_content_finds_its_dependent_use_selected() {
    // `PAIR`'s record is a type the run composed; `WRAP`'s entry binds `Elt`, under which
    // `PICK x` is selected.
    let source = format!(
        "{PICK}{WRAP}{}PRINT (VIA 1)\n",
        via("PAIR", "(Str | Number)")
    );
    let (segment, site, selected) = wraps_pick(&source);
    assert!(!selected, "the load selects nothing at `PICK x`");
    CHOSEN.with(|chosen| chosen.borrow_mut().clear());
    crate::dispatch::evaluate::CHOSE.with(|hook| hook.set(Some(chose)));
    let ran = ran(&source);
    crate::dispatch::evaluate::CHOSE.with(|hook| hook.set(None));
    assert_eq!(ran.printed, "n");
    let chosen = CHOSEN.with(|chosen| chosen.take());
    assert!(chosen.contains(&(segment, site)), "{chosen:?}");
}

/// `KEEP`, whose annotation names `Elt`, and `BOX`, which hands it a record it builds: a type the
/// run composes, which `KEEP`'s entry binds.
const KEEP: &str = "EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> :(LIST OF Elt) = #((LET p :(LIST OF Elt) = [x]) (p))\n\
                    EXPR FOR ALL #[Item] #(BOX y :Item) -> :(LIST OF :{a :Item}) = #(KEEP {a = y})\n";

#[test]
fn a_type_expression_is_never_elaborated_at_the_run() {
    crate::elaborate::ELABORATED.with(|counts| counts.set((0, 0)));
    let ran = ran(&format!(
        "{KEEP}{}PRINT (VIA 1)\nPRINT (VIA \"s\")\n",
        via("BOX", ":(LIST OF :{a :Elem})")
    ));
    assert_eq!(ran.printed, "[{a = 1}]\n[{a = s}]");
    let (walked, run) = crate::elaborate::ELABORATED.with(std::cell::Cell::get);
    assert!(walked > 0);
    assert_eq!(run, 0, "the run elaborated a type expression");
}

/// `WALK`, a `Fresh` loop over the chain whose every hop calls `WRAP` on load content: a number.
const WALK: &str = "EXPR #(WALK link :Link) -> Number = \
                    #((LET seen = (WRAP 1)) (WALK (ATTR link next)))\n\
                    EXPR #(WALK end :Null) -> Number = #(7)\n";

#[test]
fn a_loop_calling_a_quantified_callee_on_load_content_prints_at_every_depth() {
    // `WRAP 1` binds `Elt := Number`, load content.
    for depth in [1, 4, 16] {
        let ran = ran_under(
            depth,
            &format!("{PICK}{WRAP}{WALK}PRINT (WALK chain)\n"),
            BuildBudget::default(),
        );
        assert_eq!(ran.printed, "7");
    }
}

/// `MAKE`, a recursive functor the load never unfolds, and `USE`, which binds what it returns at
/// a statement: a module the facts hold only as a leaf, whose `zero` `PICK` reads.
const MAKE: &str = "EXPR #(MAKE m :Counter link :Link) -> Counter = #(MAKE m (ATTR link next))\n\
                    EXPR #(MAKE m :Counter end :Null) -> Counter = #(m)\n\
                    EXPR #(PICK x :Number) -> Str = #(\"n\")\n\
                    EXPR #(PICK x :Str) -> Number = #(1)\n\
                    EXPR #(USE n :Number) -> (Str | Number) = \
                    #((LET r = (MAKE ints chain)) (LET p = (PICK r.zero)) (p))\n";

#[test]
fn a_statement_seam_decides_the_questions_left_open_over_it_in_the_activation() {
    // The load leaves `PICK r.zero` open; once `r` is bound, `USE`'s activation decides it.
    let source = format!("{MAKE}PRINT (USE 1)\n");
    let (segment, site, selected) = loaded(&super::caching::program(2, &source), |program| {
        let use_ = callable(program, &["r", "p", "n"]);
        let Some(ExpressionPart::Expression(node)) = use_.rhs(slot(program, use_, "p")) else {
            panic!("`p` is bound to a call");
        };
        let site = use_.site_of_node(node);
        let closing = crate::memory::Bump::new();
        let narrowing = program
            .facts()
            .use_statics(&program.tiers().resting(), &closing, use_, site)
            .narrowing;
        (
            use_.segment(),
            site,
            matches!(narrowing, Narrowing::Selected(_)),
        )
    });
    assert!(!selected, "the load selects nothing at `PICK r.zero`");
    CHOSEN.with(|chosen| chosen.borrow_mut().clear());
    crate::dispatch::evaluate::CHOSE.with(|hook| hook.set(Some(chose)));
    let ran = ran_under(2, &source, BuildBudget::default());
    crate::dispatch::evaluate::CHOSE.with(|hook| hook.set(None));
    assert_eq!(ran.printed, "n");
    let chosen = CHOSEN.with(|chosen| chosen.take());
    assert!(chosen.contains(&(segment, site)), "{chosen:?}");
}

/// A message, its location dropped.
fn unlocated(message: &str) -> &str {
    message.split_once(": ").map_or(message, |(_, rest)| rest)
}

#[test]
fn a_statement_binding_that_cannot_type_faults_where_the_load_would() {
    // `r` is `words` at run, so `PICK r.zero` reads a string, which no overload admits: the
    // activation refuses at `r`'s statement, worded as the load words the use with `r` declared.
    let picks = "EXPR #(PICK x :Number) -> Str = #(\"n\")\n\
                 EXPR #(PICK x :Bool) -> Number = #(1)\n";
    let make = MAKE.lines().take(2).collect::<Vec<_>>().join("\n");
    let run = format!(
        "{make}\n{picks}EXPR #(USE n :Number) -> (Str | Number) = \
         #((LET r = (MAKE words chain)) (LET p = (PICK r.zero)) (p))\nPRINT (USE 1)\n"
    );
    let declared = format!(
        "{make}\n{picks}EXPR #(USE n :Number) -> (Str | Number) = #((LET p = (PICK words.zero)) (p))\n\
         PRINT (USE 1)\n"
    );
    let ran = ran_under(2, &run, BuildBudget::default());
    let (fault, trace) = (ran.printed.strip_prefix("error: "))
        .and_then(|printed| printed.split_once("\n  in "))
        .expect("the run faults in `USE`'s frame");
    assert!(
        trace.starts_with(":(FN :{n :Number} -> :(Number | Str)) (USE 1) at "),
        "{trace}"
    );
    let refused = super::run(&super::caching::program(2, &declared));
    let refused = refused
        .strip_prefix("load: ")
        .expect("the declared program refuses");
    for message in [fault, refused] {
        assert!(
            unlocated(message).starts_with("no overload of `PICK _` admits"),
            "{message}"
        );
    }
}

#[test]
fn a_module_body_reads_its_frames_entry_decisions() {
    // `INNER`'s `m` is bound to what `MAKE` returned, so its entry decides `h`'s `PICK m.zero`,
    // which the module body, running inline in `INNER`'s frame, reads.
    let inner = "EXPR #(INNER m :Counter) -> (Str | Number) = \
                 #((MODULE h OVER #[m] = (LET p = (PICK m.zero))) (h.p))\n\
                 EXPR #(OUTER n :Number) -> (Str | Number) = #((LET r = (MAKE ints chain)) (INNER r))\n";
    let make = MAKE.lines().take(4).collect::<Vec<_>>().join("\n");
    let source = format!("{make}\n{inner}PRINT (OUTER 1)\n");
    let (segment, site, selected) = loaded(&super::caching::program(2, &source), |program| {
        let body = nested(program, ShapeKind::Module, &["p"]);
        let Some(ExpressionPart::Expression(node)) = body.rhs(slot(program, body, "p")) else {
            panic!("`p` is bound to a call");
        };
        let site = body.site_of_node(node);
        let closing = crate::memory::Bump::new();
        let narrowing = program
            .facts()
            .use_statics(&program.tiers().resting(), &closing, body, site)
            .narrowing;
        (
            body.segment(),
            site,
            matches!(narrowing, Narrowing::Selected(_)),
        )
    });
    assert!(!selected, "the load selects nothing at `PICK m.zero`");
    CHOSEN.with(|chosen| chosen.borrow_mut().clear());
    crate::dispatch::evaluate::CHOSE.with(|hook| hook.set(Some(chose)));
    let ran = ran_under(2, &source, BuildBudget::default());
    crate::dispatch::evaluate::CHOSE.with(|hook| hook.set(None));
    assert_eq!(ran.printed, "n");
    let chosen = CHOSEN.with(|chosen| chosen.take());
    assert!(chosen.contains(&(segment, site)), "{chosen:?}");
}

/// The body of `kind` in `program` binding a slot named `name`.
fn holding<'graph>(
    program: &Program<'graph>,
    kind: ShapeKind,
    name: &str,
) -> &'graph BodyShape<'graph> {
    let binds = |shape: &BodyShape<'_>| {
        (0..shape.slots()).any(|index| {
            let symbol = shape.slot_name(crate::scope::Slot(index as u32)).symbol();
            program.symbols().display(symbol).to_string() == name
        })
    };
    (program.shapes().bodies().iter())
        .find(|shape| shape.kind() == kind && binds(shape))
        .unwrap_or_else(|| panic!("a {kind:?} body binds `{name}`"))
}

/// The segment and site of the call `p` is bound to in the block binding it, and whether the load
/// selected it.
fn blocks_pick(source: &str) -> (Segment, Site, bool) {
    loaded(&super::caching::program(2, source), |program| {
        let block = holding(program, ShapeKind::Block, "p");
        let Some(ExpressionPart::Expression(node)) = block.rhs(slot(program, block, "p")) else {
            panic!("`p` is bound to a call");
        };
        let site = block.site_of_node(node);
        let closing = crate::memory::Bump::new();
        let narrowing = program
            .facts()
            .use_statics(&program.tiers().resting(), &closing, block, site)
            .narrowing;
        (
            block.segment(),
            site,
            matches!(narrowing, Narrowing::Selected(_)),
        )
    })
}

/// Run `source` over the caching prelude and a chain of two links, noting each use a frame found
/// selected.
fn ran_choosing(source: &str) -> (Ran, Vec<(Segment, Site)>) {
    CHOSEN.with(|chosen| chosen.borrow_mut().clear());
    crate::dispatch::evaluate::CHOSE.with(|hook| hook.set(Some(chose)));
    let ran = ran_under(2, source, BuildBudget::default());
    crate::dispatch::evaluate::CHOSE.with(|hook| hook.set(None));
    (ran, CHOSEN.with(|chosen| chosen.take()))
}

#[test]
fn a_blocks_statement_seam_decides_in_the_block() {
    // `r` is bound at a statement of the block `USING empty` runs: the block's own cell decides
    // `PICK r.zero` there.
    let make = MAKE.lines().take(4).collect::<Vec<_>>().join("\n");
    let source = format!(
        "{make}\nEXPR #(USE n :Number) -> (Str | Number) = #(USING empty SCOPE (\n  \
         LET r = (MAKE ints chain)\n  LET p = (PICK r.zero)\n  p\n))\nPRINT (USE 1)\n"
    );
    let (segment, site, selected) = blocks_pick(&source);
    assert!(!selected, "the load selects nothing at `PICK r.zero`");
    let (ran, chosen) = ran_choosing(&source);
    assert_eq!(ran.printed, "n");
    assert!(chosen.contains(&(segment, site)), "{chosen:?}");
}

#[test]
fn a_using_body_over_run_content_decides_where_its_operand_binds() {
    // The block surfaces `Carrier` from what `MAKE` returned, opaque. `p` reads `zero`'s seed
    // alone, which reads `r`'s content: so `USE`'s statement binding `r` decides `PICK zero`, and
    // the block's entry, binding nothing `p` waits on, decides nothing.
    let make = MAKE.lines().take(2).collect::<Vec<_>>().join("\n");
    let source = format!(
        "{make}\n{PICK}EXPR #(USE n :Number) -> (Str | Number) = #(\n  LET r = (MAKE ints chain)\n  \
         USING (r :! Counter) SCOPE (\n    LET p = (PICK zero)\n    p\n  )\n)\n\
         PRINT (USE 1)\n"
    );
    let (segment, site, selected) = blocks_pick(&source);
    assert!(!selected, "the load selects nothing at `PICK zero`");
    let (ran, chosen) = ran_choosing(&source);
    assert_eq!(ran.printed, "n");
    assert!(chosen.contains(&(segment, site)), "{chosen:?}");
}

#[test]
fn an_eval_frame_decides_at_its_entry_over_its_dollar_names() {
    // `$r` is a capture of the quote's code, bound to what `MAKE` returned as the `EVAL` runs it:
    // `USE`'s statement binding `r` decides, then the code's frame at its entry. A quote reading
    // no run content decides nothing at its `EVAL`.
    let make = MAKE.lines().take(2).collect::<Vec<_>>().join("\n");
    let run = |code: &str| {
        let source = format!(
            "{make}\nEXPR #(USE n :Number) -> Number = \
             #((LET r = (MAKE ints chain)) (EVAL #({code}) -> Number))\nPRINT (USE 1)\n"
        );
        ran_choosing(&source).0.printed
    };
    assert_eq!(run("$r.zero + 1"), "1");
    assert_eq!(run("1 + 1"), "2");
}

#[test]
fn a_quote_s_code_refusing_under_a_binding_refuses_only_where_an_eval_runs_it() {
    // Under `Elt := Bool` no `OP` admits `$x`, but the arm holding the `EVAL` never runs: the
    // program prints what a fresh load with `Elt` declared prints. Under `Number` the `EVAL` runs.
    let subject = |head: &str| {
        format!(
            "EXPR #(OP x :Number) -> Str = #(\"n\")\nEXPR #(OP x :Str) -> Number = #(1)\n\
             {head}#(SUBJECT x :Elt) -> (Str | Number) = #(\n  \
             MATCH x WITH #{{:Number: (EVAL #($(OP $x)) -> (Str | Number)), _: (1)}}\n)\n"
        )
    };
    let quantified = subject("EXPR FOR ALL #[Elt] ");
    assert_eq!(
        super::run(&format!("{quantified}PRINT (SUBJECT true)")),
        "1"
    );
    assert_eq!(
        super::run(&format!(
            "{}PRINT (SUBJECT true)",
            subject("LET Elt = :Bool\nEXPR ")
        )),
        "1"
    );
    assert_eq!(super::run(&format!("{quantified}PRINT (SUBJECT 2)")), "n");
}

#[test]
fn an_eval_whose_registrations_wait_on_a_dollar_name_checks_their_overlap_in_its_activation() {
    // The load reads `$Elt` through its bounds, so the registration overlaps nothing there; the
    // `EVAL` binds it to `Number`, where it overlaps the builtin `+`, and the frame refuses.
    let source = "EXPR FOR ALL #[Elt] #(RUN x :Elt) -> Number = \
                  #(EVAL #((OP #(+) OVER $Elt = #(0)) (1 + 2)) -> Number)\n\
                  PRINT \"loaded\"\nPRINT (RUN 1)\n";
    let refused = ran(source);
    let fault = (refused.printed.strip_prefix("loaded\nerror: "))
        .unwrap_or_else(|| panic!("the `EVAL` faults: {}", refused.printed));
    assert!(
        unlocated(fault).starts_with("this overload of `_ + _` takes operands the builtin"),
        "{fault}"
    );
    // Bound to `Str`, the registration overlaps no builtin `+`, and the code runs.
    let source = (source.replace("#(0)", "#(\"\")")).replace("(RUN 1)", "(RUN \"one\")");
    assert_eq!(ran(&source).printed, "loaded\n3");
}

#[test]
fn a_type_member_of_a_body_s_module_is_checked_at_run_as_a_fresh_load_checks_it() {
    // `t`'s annotation is `inner.Tag`, the carrier `c` binds: the load leaves it over the path,
    // and the frame reads it off `inner`'s value, so `WRAP held 5` refuses `"s"` at `Number`,
    // as a fresh load with `c` declared refuses it at the load.
    // `Counter` and `ints` are the prelude's.
    let counter = "LET held :Counter = ints\n";
    let body = "#(\n  MODULE inner OVER #[c extra] = \
                ((LET Tag = c.Carrier) (LET base = c.zero) (LET more = extra))\n  \
                LET t :(inner.Tag) = \"s\"\n  t\n)\n";
    let bound = format!(
        "{counter}EXPR FOR ALL #[Elt] #(WRAP c :Counter extra :Elt) -> Number = {body}\
         PRINT \"loaded\"\nPRINT (WRAP held 5)\n"
    );
    let refused = ran(&bound);
    let fault = (refused.printed.strip_prefix("loaded\nerror: "))
        .unwrap_or_else(|| panic!("the frame refuses `t`: {}", refused.printed));
    assert!(
        fault.starts_with("Str does not satisfy its annotation Number"),
        "{fault}"
    );
    let declared = format!(
        "{counter}LET c = held\nEXPR FOR ALL #[Elt] #(WRAP extra :Elt) -> Number = {}\
         PRINT (WRAP 5)\n",
        body.replace("#[c extra]", "#[extra]")
    );
    let refused = super::run(&super::caching::program(0, &declared));
    let refused = refused
        .strip_prefix("load: ")
        .expect("the declared program refuses");
    assert!(
        unlocated(refused)
            .starts_with("this value is Str, which can never satisfy its annotation Number"),
        "{refused}"
    );
}

/// The segment and site of the `PICK r.zero` the callable `g` is, and whether the load selected it.
fn gs_pick(source: &str) -> (Segment, Site, bool) {
    loaded(&super::caching::program(2, source), |program| {
        let g = callable(program, &["u"]);
        let statement = &g.body()[0];
        let site = g.site_of_node(statement);
        let closing = crate::memory::Bump::new();
        let narrowing = program
            .facts()
            .use_statics(&program.tiers().resting(), &closing, g, site)
            .narrowing;
        (
            g.segment(),
            site,
            matches!(narrowing, Narrowing::Selected(_)),
        )
    })
}

#[test]
fn a_callable_reads_its_enclosers_statement_decisions() {
    // `USE`'s statement binding `r` decides `g`'s `PICK r.zero`, since its walk descends into the
    // callables born under it; a call of `g` reads that decision through its closure.
    let make = MAKE.lines().take(4).collect::<Vec<_>>().join("\n");
    let source = format!(
        "{make}\nEXPR #(USE n :Number) -> (Str | Number) = #(\n  LET r = (MAKE ints chain)\n  \
         LET g = (FN :{{u :Number}} -> (Str | Number) = #(PICK r.zero))\n  (g {{u = 1}})\n)\n\
         PRINT (USE 1)\n"
    );
    let (segment, site, selected) = gs_pick(&source);
    assert!(!selected, "the load selects nothing at `PICK r.zero`");
    let (ran, chosen) = ran_choosing(&source);
    assert_eq!(ran.printed, "n");
    assert!(chosen.contains(&(segment, site)), "{chosen:?}");
}

#[test]
fn an_escaping_callable_keeps_its_enclosers_decisions() {
    // `g` leaves `MAKE_G`'s frame as its result, its closure copied out with what `r`'s statement
    // decided: a call of it after that frame ends reads the copy.
    let make = MAKE.lines().take(4).collect::<Vec<_>>().join("\n");
    let source = format!(
        "{make}\nEXPR #(MAKE_G n :Number) -> :(FN :{{u :Number}} -> (Str | Number)) = #(\n  LET r = (MAKE ints chain)\n  \
         (FN :{{u :Number}} -> (Str | Number) = #(PICK r.zero))\n)\n\
         LET g = (MAKE_G 1)\nPRINT (g {{u = 1}})\n"
    );
    let (segment, site, selected) = gs_pick(&source);
    assert!(!selected, "the load selects nothing at `PICK r.zero`");
    let (ran, chosen) = ran_choosing(&source);
    assert_eq!(ran.printed, "n");
    assert!(chosen.contains(&(segment, site)), "{chosen:?}");
}

/// `BOTH`, whose overloads tell a pair of numbers from a pair holding a string.
const BOTH: &str = "EXPR #(BOTH x :Number AND y :Number) -> Str = #(\"nn\")\n\
                    EXPR FOR ALL #[Other] #(BOTH x :Other AND y :Str) -> Number = #(1)\n";

/// The segment and site of `g`'s last statement, a call, and whether the load selected it.
fn gs_last(source: &str, names: &[&str]) -> (Segment, Site, bool) {
    loaded(&super::caching::program(2, source), |program| {
        let g = callable(program, names);
        let statement = g.body().last().expect("`g` has a statement");
        let site = g.site_of_node(statement);
        let closing = crate::memory::Bump::new();
        let narrowing = program
            .facts()
            .use_statics(&program.tiers().resting(), &closing, g, site)
            .narrowing;
        (
            g.segment(),
            site,
            matches!(narrowing, Narrowing::Selected(_)),
        )
    })
}

#[test]
fn a_callable_bound_to_run_content_decides_over_its_enclosers_decisions() {
    // `g`'s `p` is bound to `h`, a module built over `n` at run, and its call reads `r` too: its
    // entry decides over what `r`'s statement decided, standing `USE`'s units without waking one.
    let make = MAKE.lines().take(2).collect::<Vec<_>>().join("\n");
    let source = format!(
        "{make}\n{BOTH}EXPR #(USE n :Number) -> (Str | Number) = #(\n  LET r = (MAKE ints chain)\n  \
         MODULE h OVER #[n] = ((LET zero = n) \
         (LET succ = (FN :{{x :Number}} -> Number = #(x))))\n  \
         LET g = (FN :{{p :Counter}} -> (Str | Number) = #(BOTH r.zero AND p.zero))\n  (g {{p = h}})\n)\n\
         PRINT (USE 1)\n"
    );
    let (segment, site, selected) = gs_last(&source, &["p"]);
    assert!(
        !selected,
        "the load selects nothing at `BOTH r.zero AND p.zero`"
    );
    let (ran, chosen) = ran_choosing(&source);
    assert_eq!(ran.printed, "nn");
    assert!(chosen.contains(&(segment, site)), "{chosen:?}");
}

#[test]
fn a_module_bound_under_its_parameter_s_header_is_viewed_over_its_bare_member() {
    // `x` holds `made`, built at run, under the header its parameter retypes it to: a view over
    // it digests its bare member, as the run's view does, its parameter pinned in full or in part.
    let full = "(Inner WITH {Elem = Number, Extra = Str})";
    let part = "(Inner WITH {Elem = Number})";
    for (declared, viewed, printed) in [
        (full, full, "1"),
        (part, full, "1"),
        (full, "Inner", "Elem(1)"),
    ] {
        let source = format!(
            "SIG Inner FOR ALL #[Elem Extra] = #[(VAL one :Elem) (VAL two :Extra)]\n\
             SIG Made = #[(VAL one :Number) (VAL two :Str)]\n\
             LET mk = (FN :{{s :Str}} -> Made = \
             #(MODULE made OVER #[s] = ((LET one = 1) (LET two = s))))\n\
             LET f = (FN :{{x :{declared}}} -> Str = #(PRINT ((x :| {viewed}).one)))\n\
             f {{x = (mk {{s = \"a\"}})}}\n"
        );
        let ran = ran(&source);
        assert_eq!(ran.printed, printed, "{source}");
    }
}

/// `Inner`, `First` hiding `Inner`'s `Elem`, and a module fitting both, which `x` binds.
const BOUND_VIEWS: &str = "SIG Inner FOR ALL #[Elem Extra] = #[(VAL one :Elem) (VAL two :Extra)]\n\
                           SIG First FOR ALL #[Elem] = #[(VAL one :Elem) (VAL two :Str)]\n\
                           MODULE arg = ((LET one = 1) (LET two = \"a\"))\n";

#[test]
fn a_module_bound_in_an_activation_is_bound_as_a_view_a_view_over_it_reads() {
    // `x` holds `arg` once and `(arg :| First)` once: the view inside `f` reads `one` over each
    // binding.
    let source = format!(
        "{BOUND_VIEWS}LET f = (FN :{{x :(Inner WITH {{Elem = Any, Extra = Str}})}} -> Str = \
         #(PRINT ((x :| First).one)))\n\
         f {{x = arg}}\nf {{x = (arg :| First)}}\n"
    );
    let ran = ran(&source);
    assert_eq!(ran.printed, "Elem(1)\nElem(1)", "{source}");
}

#[test]
fn a_view_over_a_module_bound_in_an_activation_is_refused_where_it_shows_what_the_module_hides() {
    // The view inside `f` shows `one` at `Any`, which `(arg :| First)` hides: the call of `f`
    // over that binding faults in `f`'s frame.
    let source = format!(
        "{BOUND_VIEWS}LET f = (FN :{{x :(Inner WITH {{Elem = Any, Extra = Str}})}} -> Str = \
         #((x :| (Inner WITH {{Elem = Any, Extra = Str}})).two))\n"
    );
    assert_eq!(super::run(&format!("{source}PRINT (f {{x = arg}})\n")), "a");
    let refused = super::run(&format!("{source}PRINT (f {{x = (arg :| First)}})\n"));
    assert!(
        (refused.starts_with("error: "))
            && refused.contains("this view shows `one` where its source hides it")
            && refused.contains("(f {x = (arg :| First)}) at <test>:5:7"),
        "{refused}"
    );
}

#[test]
fn a_view_a_binder_holds_over_a_module_bound_in_an_activation_is_refused_where_it_shows_what_the_module_hides()
 {
    // As above, the view bound by a `LET`: the call of `f` over `(arg :| First)` faults in `f`'s
    // frame.
    let source = format!(
        "{BOUND_VIEWS}LET f = (FN :{{x :(Inner WITH {{Elem = Any, Extra = Str}})}} -> Str = \
         #((LET w = (x :| (Inner WITH {{Elem = Any, Extra = Str}}))) w.two))\n"
    );
    assert_eq!(super::run(&format!("{source}PRINT (f {{x = arg}})\n")), "a");
    let refused = super::run(&format!("{source}PRINT (f {{x = (arg :| First)}})\n"));
    assert!(
        (refused.starts_with("error: "))
            && refused.contains("this view shows `one` where its source hides it")
            && refused.contains("(f {x = (arg :| First)}) at <test>:5:7"),
        "{refused}"
    );
}

#[test]
fn a_refusal_at_each_of_two_sites_a_binding_refuses_names_its_own_site() {
    // `TELL` takes a number or a string. `g` hands `show` the modules its `Hold` parameters hold,
    // so each binding decides `TELL m.held` and `TELL k.held`: one holding a list refuses its
    // site's selection, and the load's refusal names that site.
    let source = "SIG Hold FOR ALL #[Elt] = #[(VAL held :Elt)]\n\
                  MODULE ints = ((LET held = 1))\n\
                  MODULE lists = ((LET held = [1]))\n\
                  EXPR #(TELL x :Number) -> Str = #(\"num\")\n\
                  EXPR #(TELL x :Str) -> Str = #(\"str\")\n\
                  LET id = (FN :{x :Hold} -> Hold = #(x))\n\
                  LET show = (FN :{m :Hold, n :Hold} -> Str = #(\n\
                  \x20 PRINT (TELL m.held)\n\
                  \x20 LET k = (id {x = n})\n\
                  \x20 TELL k.held\n\
                  ))\n\
                  LET g = (FN :{a :Hold, b :Hold} -> Str = #(show {m = a, n = b}))\n";
    let ran = |call: &str| super::run(&format!("{source}PRINT ({call})\n"));
    assert_eq!(ran("g {a = ints, b = ints}"), "num\nnum");
    let first = ran("g {a = lists, b = ints}");
    assert!(
        first.starts_with("load: <test>:8:9: no overload of `TELL _` admits"),
        "{first}"
    );
    let second = ran("g {a = ints, b = lists}");
    assert!(
        second.starts_with("load: <test>:10:3: no overload of `TELL _` admits"),
        "{second}"
    );
}

#[test]
fn a_closure_over_a_statement_bound_name_decides_its_call_where_both_names_bind() {
    // `g` reads `k`, its own parameter, beside `r`, which `USE`'s statement binds: the load
    // selects nothing at `BOTH r.zero AND k.zero`, and `g`'s frame decides it once both bind.
    let make = MAKE.lines().take(2).collect::<Vec<_>>().join("\n");
    let source = format!(
        "{make}\n{BOTH}EXPR #(USE n :Number) -> (Str | Number) = #(\n  LET r = (MAKE ints chain)\n  \
         LET g = (FN :{{k :Counter}} -> (Str | Number) = #(BOTH r.zero AND k.zero))\n  (g {{k = ints}})\n)\n\
         PRINT (USE 1)\n"
    );
    let (segment, site, selected) = gs_last(&source, &["k"]);
    assert!(
        !selected,
        "the load selects nothing at `BOTH r.zero AND k.zero`"
    );
    let (ran, chosen) = ran_choosing(&source);
    assert_eq!(ran.printed, "nn");
    assert!(chosen.contains(&(segment, site)), "{chosen:?}");
}

#[test]
fn a_frame_binds_at_its_statements_what_the_load_names() {
    // The frame law's debug assertions are the oracle: each frame binds a slot at its statement
    // exactly where its giver is its statement, a path through an open tree roots at it, or it
    // is a type name the load left open. `r` is bound by rooting through `r.zero`; `built`, a
    // module its holder's names give, is no seam.
    for (source, printed) in [
        (
            "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(GO p :Module) -> Number = #(
  LET r1 = (p :! Shaped)
  MODULE user OVER #[r1] = (
    LET b :(r1.Shape) = 1)
  user.b)
MODULE ma = (LET s = 1)
PRINT (GO ma)",
            "1",
        ),
        (
            "SIG Boxed FOR ALL #[Sample] = #[(VAL sample :Sample)]
EXPR #(REPORT code :Expression) -> Str = #(
  LET built = (EVAL code -> Boxed)
  LET kept :(built.Sample) = built.sample
  \"done\"
)
PRINT (REPORT #(MODULE made = (LET sample = \"hi\")))",
            "done",
        ),
        (
            "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)
MODULE ma = (LET s = (WIDE 1))
PRINT ma.s",
            "1",
        ),
        (
            "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR #(GIVE m :Counter x :Number) -> Counter = #(m)
EXPR #(GIVE m :Counter x :Str) -> Counter = #(m)
EXPR #(USE n :(Number | Str)) -> Number = #(
  LET r = (GIVE ints n)
  r.zero
)
PRINT (USE 1)",
            "0",
        ),
        (
            "SIG Holds FOR ALL #[Zero] = #[(VAL zero :Zero)]
EXPR FOR ALL #[Elt] #(MK x :Elt) -> (Holds WITH {Zero = Elt}) = #(
  MODULE built OVER #[x] = (LET zero = x)
  built
)
EXPR FOR ALL #[Elt] #(USE x :Elt) -> Elt = #(
  LET h = (MK x)
  h.zero
)
PRINT (USE 1)",
            "1",
        ),
    ] {
        assert_eq!(super::run(source), printed, "{source}");
    }
}

#[test]
fn a_captured_module_is_bound_where_the_load_names_it() {
    // `r` is given by `p`, so the code's capture of it carries a name its entry binds: the `EVAL`
    // refuses at its entry, before anything prints, where a gate reading `r`'s giver would print
    // `inside` and fail at the run.
    let refused = super::run(
        "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(USE p :Module) -> Number = #(
  LET r = (p :! Shaped)
  EVAL #(
    (PRINT \"inside\")
    ($r.s + 1)
  ) -> Number
)
MODULE mb = (LET s = \"one\")
PRINT (USE mb)",
    );
    assert!(
        refused.starts_with(
            "error: <test>:6:5: no overload of `_ + _` admits these arguments:\n  Str, which can never satisfy Number"
        ),
        "{refused}"
    );
    // A closed module a callable captures still runs.
    assert_eq!(
        super::run(
            "MODULE ints = (LET zero = 0)
EXPR #(SHOW x :Number) -> Number = #(ints.zero + x)
PRINT (SHOW 1)"
        ),
        "1"
    );
}
