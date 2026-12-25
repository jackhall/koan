//! The binding graph each load lays: its bind sites and what each owns, the instances the load
//! makes from the root, and the recursions it refuses for growing a name over itself.

use bindgraph::{
    Answers, Binding, Bound, Doors, Facts as _, Graph, NameId, QuestionId, Resting, Site,
};

use crate::build::lay::{
    GraphAnswers, GraphFacts, GraphKept, GraphQuestion, GraphTerm, NameKind, folded,
};
use crate::memory::{Bump, BumpVec};
use crate::program::{CellSubstrate, LoadError};
use crate::scope::{
    Address, Bare, DerivedName, NameAddress, SiteAnswer, SiteRule, Spellings, Tree, Unknown,
};
use crate::symbols::{BinderSymbol, ValueSymbol};
use crate::type_lattice::KType;
use crate::values::tests::reading;
use crate::values::{BuildBudget, Chain};

use super::super::graph::{Content, Decisions, GraphDomain, Minted, Naming, Open};
use super::{Koan, output};

/// Each `BindingNode` of `source`'s graph, by its site, beside the stored rules it owns.
fn nodes(source: &str) -> Vec<String> {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    substrate.with(|running| {
        let bump = Bump::new();
        let types = reading(running.program().tiers(), &bump);
        let facts = running.program().facts();
        let laid = Bump::new();
        let folded = folded(facts, &types, &bump, &laid);
        let (graph_bump, working) = (Bump::new(), Bump::new());
        let graph: Graph<'_, GraphKept> =
            (folded.text.finish(&folded.facts, &graph_bump, &working)).expect("the text lays");
        (graph.nodes().iter())
            .map(|node| {
                let site = match node.site() {
                    Site::Entry(body) => format!("entry {}", body.index()),
                    Site::Statement(body, at) => format!("statement {} {at}", body.index()),
                };
                let owns: Vec<String> = (node.owns().iter())
                    .filter_map(|question| folded.facts.question(*question).stored())
                    .map(|stored| format!("{:?}", stored.rule()))
                    .collect();
                format!("{site}: {}", owns.join(" "))
            })
            .collect()
    })
}

#[test]
fn report_has_a_node_at_its_entry_and_at_the_module_it_builds_and_none_at_its_first_let() {
    let source = "\
SIG Holds FOR ALL #[Sample] = #[(VAL sample :Sample)]
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #(\"other\")
EXPR FOR ALL #{Elem: Any, Src: Expression} #(REPORT x :Elem code :Src) -> Str = #(
  LET first = (SHOW x)
  LET built = (EVAL code -> Holds)
  SHOW (built.sample)
)
PRINT (REPORT 5 #(MODULE made = (LET sample = \"hi\")))";
    // The bodies in order: the root, the quote's code, `REPORT`, the three `SHOW`s. `REPORT`'s
    // entry binds `x`'s type and the name of the type `code` carries: `SHOW x`'s selection, and
    // whether `code` is code for `EVAL`.
    // The code's entry binds the type its `EVAL` declares, which its return check reads.
    let expected = [
        "entry 0: ",
        "entry 1: ReturnCheck",
        "entry 2: Selection Contribution Eval",
        "entry 3: ",
        "entry 4: ",
        "entry 5: ",
        // `LET built`: `SHOW (built.sample)`, the member read's selection and retype, and the
        // return check over its value.
        "statement 2 1: Selection Selection MemberRetype ReturnCheck",
    ];
    assert_eq!(nodes(source), expected);
}

/// Each question of `source`'s graph reading `rule`: the names its asks read, each by its binder's
/// spelling and which of its names it is, one a term gives by the names that term reads.
fn questions_reading(source: &str, rule: &str) -> Vec<Vec<String>> {
    questions_over(source, rule, false)
}

/// [`questions_reading`], where `through` gives a name a question decides by the names that
/// question reads, else as `answered`.
fn questions_over(source: &str, rule: &str, through: bool) -> Vec<Vec<String>> {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    substrate.with(|running| {
        let laid = running.binding_graph();
        let facts = laid.facts;
        assert_eq!(facts.left, 0, "the fold leaves no question out");
        let shapes = running.program().facts().shapes();
        let symbols = running.symbols();
        let spelled = |name: NameId| {
            let held = facts.name(name);
            let NameAddress::Site(unknown) = held.address else {
                return "answered".to_string();
            };
            let Address::Slot(slot) = unknown.at else {
                return format!("capture {:?}", held.kind);
            };
            let binder = shapes.shape_at(unknown.segment).slot_name(slot);
            format!("{} {:?}", symbols.display(binder.symbol()), held.kind)
        };
        let given = |name: NameId| {
            let edge = (laid.graph.answers_edges().iter()).find(|edge| edge.name() == name)?;
            match *edge.source() {
                bindgraph::Source::Site { content, .. } => {
                    let mut read = Vec::new();
                    facts.mentions(content, &mut |name, _| read.push(name));
                    Some(read)
                }
                bindgraph::Source::Arm { question, .. } if through => {
                    Some(laid.graph.question(question).reads().to_vec())
                }
                bindgraph::Source::Arm { .. } | bindgraph::Source::Call { .. } => None,
            }
        };
        (facts.questions.iter())
            .filter_map(|question| match *question {
                GraphQuestion::Site { question, asks } => Some((question, asks)),
                GraphQuestion::Decides { .. } => None,
            })
            .filter(|(question, _)| format!("{:?}", question.rule()) == rule)
            .map(|(_, asks)| {
                let mut waiting: Vec<NameId> = (asks.iter().flatten())
                    .flat_map(|ask| facts.ask(*ask).names.iter().copied())
                    .collect();
                let mut names = Vec::new();
                while let Some(name) = waiting.pop() {
                    match given(name) {
                        Some(read) => waiting.extend(read),
                        None => names.push(spelled(name)),
                    }
                }
                names.sort();
                names.dedup();
                names
            })
            .collect()
    })
}

#[test]
fn a_selection_over_a_path_off_a_module_parameter_reads_the_type_it_carries_alone() {
    // `SHOW`'s overloads are told apart by `c.Carrier`, read off `c` itself: what `c` carries
    // decides it, so two modules of one carried type answer alike.
    let source = "\
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #(\"other\")
EXPR #(TELL c :Counter) -> Str = #(
  LET t :(c.Carrier) = c.zero
  SHOW t
)
PRINT (TELL ints)";
    assert_eq!(
        questions_reading(source, "Selection"),
        [vec!["c Carried".to_string()]]
    );
}

/// Each answer of the questions reading `rule` that the node binding `name`'s carried name owns,
/// in an instance made under `name`'s names bound to what the program's `MODULE` binder `module`
/// holds — the type it carries and its content — and in one with nothing bound.
fn answers_under_the_module(
    source: &str,
    name: &str,
    module: &str,
    rule: &str,
) -> [Vec<SiteAnswer>; 2] {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    substrate.with(|running| {
        let laid = running.binding_graph();
        let (graph, facts) = (&laid.graph, laid.facts);
        let load = running.program().facts();
        let (shapes, symbols) = (load.shapes(), running.symbols());
        let spelled = |unknown: Unknown| match unknown.at {
            Address::Slot(slot) => {
                let binder = shapes.shape_at(unknown.segment).slot_name(slot);
                symbols.display(binder.symbol()).to_string()
            }
            Address::Capture(_) | Address::Held(_) | Address::Part(_) => String::new(),
        };
        let of_binder = |held: NameId, kind: NameKind| {
            let named = facts.name(held);
            matches!(named.address, NameAddress::Site(unknown) if spelled(unknown) == name)
                && named.kind == kind
        };
        let (node, carried) = (graph.nodes().iter())
            .find_map(|node| {
                let carried = (node.names().iter().copied())
                    .find(|held| of_binder(*held, NameKind::Carried))?;
                Some((graph.node_at(node.site()).expect("a node"), carried))
            })
            .expect("a node binds the binder's carried name");
        let content = (graph.node(node).names().iter().copied())
            .find(|held| of_binder(*held, NameKind::Content));
        let bump = Bump::new();
        let types = reading(running.program().tiers(), &bump);
        // What `module` holds: its content tree as the load laid it, the digest a frame binds, and
        // the signature its `MODULE` body ties.
        let root = shapes.root();
        let (slot, _) = (root.slot(BinderSymbol::Value(
            ValueSymbol::declared(module, symbols).expect("a value token"),
        )))
        .expect("the program binds the module");
        let unit = (load.own_units())
            .find_map(|(unit, (unit_facts, _))| {
                let (_, typed) = unit_facts.typed.get(root.segment())?;
                let (_, giver) = typed.givers.get(crate::scope::Address::Slot(slot))?;
                giver.tree().map(|tree| (unit, tree))
            })
            .map(|(_, tree)| tree)
            .expect("the module's content is laid");
        let Tree::Body { body, .. } = unit else {
            panic!("a `MODULE` binder holds its body");
        };
        let digest = unit.digest().expect("the module's content is closed");
        let birth = shapes.birth_unit(body).expect("a module is born");
        let (birth_facts, _) = load.unit(birth).expect("the module's unit is typed");
        let (_, typed) = birth_facts
            .typed
            .get(body)
            .expect("the module's body is typed");
        let signature = (typed.signature)
            .and_then(|signature| signature.closed())
            .expect("the module's signature is closed");
        let bare = Bare {
            signature: Some(signature),
            sealing: None,
        };
        let minted = Minted::new(&bump);
        let names = |id| load.derived_name(id).or_else(|| minted.get(id));
        let keep = |name: DerivedName<'_>| minted.keep(name);
        let domain = GraphDomain {
            facts,
            load,
            types: &types,
            scratch: &bump,
            naming: Naming {
                names: &names,
                spellings: Spellings::new(symbols),
                laid: &keep,
            },
            noted: None,
            open: Open::Unknown,
            decisions: &Decisions::new(&bump),
        };
        let owned: Vec<QuestionId> = (graph.node(node).owns().iter())
            .copied()
            .filter(|question| {
                (facts.question(*question).stored())
                    .is_some_and(|stored| format!("{:?}", stored.rule()) == rule)
            })
            .collect();
        assert!(!owned.is_empty(), "the node owns a question reading {rule}");
        [true, false].map(|bound| {
            let lend = Bump::new();
            let resting = Resting::new(&lend, None);
            let mut instances = Bound::new(graph, facts, laid.frozen, &lend, None);
            let mut binding = Binding::new();
            if bound {
                binding.bind(carried, Content::Carried(signature));
                if let Some(content) = content {
                    binding.bind(content, Content::Module { digest, bare });
                }
            }
            let mut answers = GraphAnswers { facts };
            let mut words = vec![0u64; graph.node(node).handle_width()];
            let handle =
                instances.instance(resting, node, &binding, &domain, &mut answers, &mut words);
            // What a program's module holds gives each name a content.
            (owned.iter())
                .map(|question| instances.answer(resting, handle, *question, &mut answers))
                .map(|answer| answer.expect("each question answered"))
                .collect()
        })
    })
}

#[test]
fn a_binding_of_a_module_parameter_answers_a_selection_over_a_path_read_off_it() {
    // `c` bound to what `ints` carries makes `c.Carrier` `Number`, so `SHOW t` selects the
    // `Number` overload; bound to a module whose `zero` is a string, the other. With nothing bound
    // it is left to the run, as at the load.
    let source = |zero: &str| {
        format!(
            "\
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = {zero})
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #(\"other\")
EXPR #(TELL c :Counter) -> Str = #(
  LET t :(c.Carrier) = c.zero
  SHOW t
)
PRINT (TELL ints)"
        )
    };
    let [numbers, open] = answers_under_the_module(&source("0"), "c", "ints", "Selection");
    let [strings, _] = answers_under_the_module(&source("\"zero\""), "c", "ints", "Selection");
    let arm = |answers: &[SiteAnswer]| match answers {
        [SiteAnswer::Arm(arm)] => *arm,
        _ => panic!("one selection, answered: {answers:?}"),
    };
    assert_ne!(arm(&numbers), arm(&strings));
    assert!(
        open.iter()
            .all(|answer| !matches!(answer, SiteAnswer::Arm(_))),
        "{open:?}"
    );
}

#[test]
fn two_modules_of_one_carried_type_hide_their_carriers_apart_under_a_binding() {
    // A view keys the carriers it hides on its module's content: `m` bound to `ints`, the module
    // `fixed` views, makes `v.zero` and `fixed.zero` one carrier, so `SAME` selects its overload
    // at one name; bound to `other`, of the same carried type, they are two, which only the
    // overload at two names admits.
    let source = |module: &str| {
        format!(
            "\
SIG Ord FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
MODULE other = (LET zero = 1)
LET fixed = (ints :| Ord)
EXPR FOR ALL #[Elem] #(SAME a :Elem b :Elem) -> Str = #(\"same\")
EXPR FOR ALL #[Elem Other] #(SAME a :Elem b :Other) -> Str = #(\"apart\")
EXPR #(CHECK m :Ord) -> Str = #(
  LET v = (m :| Ord)
  SAME (v.zero) (fixed.zero)
)
PRINT (CHECK {module})"
        )
    };
    let [ints, open] = answers_under_the_module(&source("ints"), "m", "ints", "Selection");
    let [other, _] = answers_under_the_module(&source("ints"), "m", "other", "Selection");
    // `SAME`'s selection, the one the load leaves to the run.
    let at = (open.iter())
        .position(|answer| matches!(answer, SiteAnswer::Kept { .. }))
        .expect("the load leaves `SAME (v.zero) (fixed.zero)` to the run");
    let (SiteAnswer::Arm(one), SiteAnswer::Arm(two)) = (ints[at], other[at]) else {
        panic!("a binding selects: {ints:?} {other:?}");
    };
    assert_ne!(one, two);
}

#[test]
fn a_selection_over_a_view_s_carrier_reads_the_viewed_module_s_content() {
    // `v`'s carrier is keyed on `m`'s content, so each selection over `SAME`'s arguments reads both
    // of `m`'s names.
    let source = "\
SIG Ord FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
MODULE other = (LET zero = 1)
LET fixed = (ints :| Ord)
EXPR FOR ALL #[Elem] #(SAME a :Elem b :Elem) -> Str = #(\"same\")
EXPR FOR ALL #[Elem Other] #(SAME a :Elem b :Other) -> Str = #(\"apart\")
EXPR #(CHECK m :Ord) -> Str = #(
  LET v = (m :| Ord)
  SAME (v.zero) (fixed.zero)
)
PRINT (CHECK ints)";
    let selections = questions_over(source, "Selection", true);
    assert!(!selections.is_empty());
    for names in selections {
        assert_eq!(names, ["m Carried", "m Content"]);
    }
}

/// What `source`'s load refuses with, rendered; `loaded` where it loads.
pub(super) fn refused(source: &str) -> String {
    match CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output()) {
        Ok(_) => "loaded".to_string(),
        Err(LoadError::Shape { rendered }) => rendered,
        Err(error) => format!("{error:?}"),
    }
}

/// The answer function, counting the questions it answers.
struct Counting<'f, 'g> {
    answers: GraphAnswers<'f, 'g>,
    runs: usize,
}

impl<'g> Answers<GraphFacts<'g>> for Counting<'_, 'g> {
    fn answer(
        &mut self,
        question: QuestionId,
        doors: &mut Doors<'_, GraphFacts<'g>>,
    ) -> SiteAnswer {
        self.runs += 1;
        self.answers.answer(question, doors)
    }
}

/// How many questions an instance made after `source`'s load answers: of the entry binding the
/// type name `name`, under `name` bound to `content`. None where the instance is one the load made,
/// found filed.
fn answered_after_the_load(
    source: &str,
    name: &str,
    content: impl Fn(&Chain<'_, '_, '_, '_>) -> KType,
) -> usize {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    substrate.with(|running| {
        let laid = running.binding_graph();
        let (graph, facts) = (&laid.graph, laid.facts);
        let load = running.program().facts();
        let (shapes, symbols) = (load.shapes(), running.symbols());
        let spelled = |address: NameAddress| match address {
            NameAddress::Site(unknown) => match unknown.at {
                Address::Slot(slot) => {
                    let binder = shapes.shape_at(unknown.segment).slot_name(slot);
                    symbols.display(binder.symbol()).to_string()
                }
                Address::Capture(_) | Address::Held(_) | Address::Part(_) => String::new(),
            },
            _ => String::new(),
        };
        let (node, bound) = (graph.nodes().iter().enumerate())
            .find_map(|(at, node)| {
                let named = node
                    .names()
                    .iter()
                    .find(|held| spelled(facts.name(**held).address) == name);
                named.map(|named| (at, *named))
            })
            .expect("a node binds the name");
        let node = graph.nodes()[node].site();
        let node = graph.node_at(node).expect("the name's site is a node");
        let bump = Bump::new();
        let types = reading(running.program().tiers(), &bump);
        let minted = Minted::new(&bump);
        let names = |id| load.derived_name(id).or_else(|| minted.get(id));
        let keep = |name: DerivedName<'_>| minted.keep(name);
        let domain = GraphDomain {
            facts,
            load,
            types: &types,
            scratch: &bump,
            naming: Naming {
                names: &names,
                spellings: Spellings::new(symbols),
                laid: &keep,
            },
            noted: None,
            open: Open::Unknown,
            decisions: &Decisions::new(&bump),
        };
        let lend = Bump::new();
        let resting = Resting::new(&lend, None);
        let mut instances = Bound::new(graph, facts, laid.frozen, &lend, None);
        let mut binding = Binding::new();
        binding.bind(bound, Content::Type(content(&types).into()));
        let mut answers = Counting {
            answers: GraphAnswers { facts },
            runs: 0,
        };
        let mut words = BumpVec::new_in(&bump);
        words.extend((0..graph.node(node).handle_width()).map(|_| 0u64));
        instances.instance(resting, node, &binding, &domain, &mut answers, &mut words);
        answers.runs
    })
}

#[test]
fn the_load_makes_keep_s_instance_at_the_list_its_call_passes() {
    // `WRAP 5` binds `Item` to `Number`, and `KEEP [y]` passes `Elem` the list of it: the load makes
    // `KEEP`'s instance there, so an instance made after it at `LIST OF Number` answers nothing,
    // while one at `Str`, which no call passes, answers its questions.
    let source = "\
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW l :(LIST OF Any)) -> Str = #(\"list\")
EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #(\"other\")
EXPR FOR ALL #[Elem] #(KEEP x :Elem) -> Elem = #((PRINT (SHOW x)) (x))
EXPR FOR ALL #[Item] #(WRAP y :Item) -> :(LIST OF Item) = #(KEEP [y])
PRINT (WRAP 5)";
    let list = |types: &Chain<'_, '_, '_, '_>| types.list(KType::NUMBER);
    assert_eq!(answered_after_the_load(source, "Elem", list), 0);
    assert!(answered_after_the_load(source, "Elem", |_| KType::STR) > 0);
}

#[test]
fn a_recursion_building_its_for_all_name_over_itself_is_refused() {
    let source = "EXPR FOR ALL #[Item] #(DEEPEN y :Item) -> Str = #(DEEPEN [y])\nPRINT 1";
    assert_eq!(
        refused(source),
        "<test>:1:50: each turn of the recursion through (DEEPEN [y]) builds the type of `Item` \
         over itself: declare `Item` at a recursive type"
    );
    // A parameter declared `Any` erases what it holds, so no slot is declared at it.
    let source = "EXPR #(DEEPEN y :Any) -> Any = #(DEEPEN [y])\nPRINT 1";
    assert_eq!(
        refused(source),
        "<test>:1:18: Any erases what it holds, so no slot is declared at it; declare a `FOR ALL` \
         name for this slot"
    );
}

#[test]
fn a_recursion_whose_calls_each_repeat_alone_but_grow_composed_is_refused() {
    // `MIX b a` swaps the names and `MIX a [a]` builds `Right` over `Left`: each call alone repeats,
    // and the walk through both builds `Right` over itself.
    let source = "\
EXPR FOR ALL #[Left Right] #(MIX a :Left b :Right) -> Left = #(
  LET swapped = (MIX b a)
  MIX a [a]
)
PRINT 1";
    let refusal = refused(source);
    assert!(
        refusal.contains("builds the type of `Right` over itself"),
        "{refusal}"
    );
}

#[test]
fn a_recursion_passing_names_on_renamed_or_fixed_or_through_a_declared_type_builds() {
    // `WRAP` builds a list over `Item` for `KEEP`, which leads back to no `WRAP`.
    let wrap = "\
EXPR FOR ALL #[Elem] #(KEEP x :Elem) -> Elem = #(x)
EXPR FOR ALL #[Item] #(WRAP y :Item) -> :(LIST OF Item) = #(KEEP [y])
PRINT (WRAP 5)";
    assert_eq!(refused(wrap), "loaded");
    // Each turn passes `Nest`, which the text declares, so the recursion repeats.
    let nest = "\
NEWTYPE Nest = :{inner :Any}
EXPR FOR ALL #[Item] #(DEEPEN y :Item n :Number) -> Str = #(
  MATCH n WITH #{0: (\"done\"), Number: (DEEPEN (Nest {inner = y}) (n - 1))}
)
PRINT (DEEPEN 1 2)";
    assert_eq!(refused(nest), "loaded");
    // A `FOR ALL` name passed on as itself.
    let itself = "EXPR FOR ALL #[Item] #(DEEPEN y :Item) -> Item = #(DEEPEN y)\nPRINT 1";
    assert_eq!(refused(itself), "loaded");
    // A cycle an `EVAL` closes is one the text cannot follow.
    let eval = "\
EXPR FOR ALL #[Item] #(DEEPEN y :Item n :Number) -> Str = #(
  MATCH n WITH #{0: (\"done\"), Number: (EVAL #($(DEEPEN [$y] ($n - 1))) -> Str)}
)
PRINT (DEEPEN 1 2)";
    assert_eq!(refused(eval), "loaded");
}

/// A recursion handing on a module that a `MATCH` picks builds, whatever the arms pick and wherever
/// the recursion is written: each call hands on one of the modules it was given or names.
#[test]
fn a_recursion_passing_on_a_module_a_match_picks_builds() {
    let modules = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                   MODULE on = (LET zero = 1)\nMODULE off = (LET zero = 0)\n";
    let step = |name: &str, called: &str, next: &str| {
        format!(
            "EXPR #({name} state :Counter n :Number) -> Str = #(\n  (LET next = {next})\n  \
             (PRINT next.zero)\n  \
             (MATCH n WITH #{{0: \"done\", _: ({called} next (n - 1))}})\n)\n"
        )
    };
    let picked = "(MATCH n WITH #{2: off, _: state})";
    let under = "(MATCH ([state] 0) UNDER Result WITH #{Ok: it, _: state})";
    let built = "(MATCH n WITH #{2: (MODULE made = (LET zero = 7)), _: state})";
    let within = format!(
        "EXPR #(OUT first :Counter) -> Str = #(\n  {}\n  (STEP first 2)\n)\n",
        step("STEP", "STEP", picked)
            .replace('\n', "\n  ")
            .trim_end()
    );
    let mutual = step("STEP", "BACK", picked) + &step("BACK", "STEP", "state");
    let bounded = step("STEP", "STEP", picked).replace(
        "EXPR #(STEP state :Counter",
        "EXPR FOR ALL #{Held: Counter} #(STEP state :Held",
    );
    for (program, call, expected) in [
        (step("STEP", "STEP", picked), "STEP on 2", "0\n0\n0\ndone"),
        (step("STEP", "STEP", under), "STEP on 2", "1\n1\n1\ndone"),
        (step("STEP", "STEP", built), "STEP on 2", "7\n7\n7\ndone"),
        (within, "OUT on", "0\n0\n0\ndone"),
        (mutual, "STEP on 2", "0\n0\n0\ndone"),
        (bounded, "STEP on 2", "0\n0\n0\ndone"),
    ] {
        let printed = super::run(&format!("{modules}{program}PRINT ({call})"));
        assert_eq!(printed, expected, "{program}");
    }
}

/// A recursion at a `FOR ALL` name bounded by a meet whose body holds its module on at an
/// annotation, a view or a retype, a name and a pin at its own member among them, builds, alone, in
/// a function it holds and between two functions.
#[test]
fn a_recursion_at_a_for_all_name_bounded_by_a_meet_builds() {
    let shared = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
         SIG Third FOR ALL #[Carrier] = #[(VAL last :Carrier)]\n\
         SIG Pair FOR ALL #[Carrier Other] = #[(VAL zero :Carrier) (VAL last :Other)]\n\
         MODULE both = ((LET zero = 0) (LET last = \"s\"))\n\
         LET Bound = :(Counter & Third)\n";
    let head = "EXPR FOR ALL #{Wide: Bound} #(GO k :Wide n :Number) -> Str =";
    for held in [
        "k",
        "(k :| Pair)",
        "(k :! Pair)",
        "(MATCH n WITH #{1: k, _: k})",
    ]
    .map(|value| format!("(LET h = {value})"))
    .into_iter()
    .chain(
        ["Bound", "(Third & Counter)", "Counter"]
            .map(|declared| format!("(LET h :{declared} = k)")),
    ) {
        // `Counter` alone is no `Bound`, so its recursion is at `Counter`.
        let head = match held.contains(":Counter") {
            true => head.replace("Bound", "Counter"),
            false => head.to_owned(),
        };
        let zero = match held.contains(":|") {
            true => "Carrier(0)",
            false => "0",
        };
        let alone = "(MATCH n WITH #{0: \"done\", _: (GO h (n - 1))})";
        let within = "(EXPR #(INNER m :Number) -> Str = #(GO h (m - 1)))\n  \
                      (MATCH n WITH #{0: \"done\", _: (INNER n)})";
        for turn in [alone, within] {
            let printed = super::run(&format!(
                "{shared}{head} #(\n  {held}\n  (PRINT h.zero)\n  {turn}\n)\nPRINT (GO both 2)"
            ));
            assert_eq!(
                printed,
                format!("{zero}\n{zero}\n{zero}\ndone"),
                "{held} {turn}"
            );
        }
        let between = "(MATCH n WITH #{0: \"done\", _: (BACK h (n - 1))})";
        let back = format!(
            "{} #((LET j = k) (MATCH n WITH #{{0: \"done\", _: (GO j (n - 1))}}))",
            head.replace("GO", "BACK")
        );
        let printed = super::run(&format!(
            "{shared}{head} #(\n  {held}\n  (PRINT h.zero)\n  {between}\n)\n{back}\n\
             PRINT (GO both 2)"
        ));
        assert_eq!(
            printed,
            format!("{zero}\n{zero}\ndone"),
            "{held} between two"
        );
    }
}

/// A recursion that hands a module on beside a value of its own, or as two arguments, builds: each
/// call passes the module the frame binds, whatever name its callee declares it at.
#[test]
fn a_recursion_handing_a_module_on_beside_another_argument_builds() {
    let shared = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
         SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
         LET Bound = :(Counter & Stack)\n\
         MODULE ints = ((LET zero = 0) (LET more = 1))\n\
         EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :{it :Elt} = #({it = x})\n";
    for (program, printed) in [
        (
            "EXPR FOR ALL #{Wide: Bound} #(AA x :Wide n :Number) -> Str = #(\n  \
             MATCH n WITH #{0: \"ok\", _: (BB x x.zero (n - 1))}\n)\n\
             EXPR FOR ALL #[Elt] #(BB x :(Counter & Stack) v :Elt n :Number) -> Str = #(\n  \
             MATCH n WITH #{0: \"ok\", _: (AA x (n - 1))}\n)\n\
             PRINT (AA ints 3)",
            "ok",
        ),
        (
            "EXPR #(AA x :Module v :Counter n :Number) -> Str = #(\n  \
             MATCH n WITH #{0: \"ok\", _: \
             (MATCH x WITH #{Bound: (BB it it (n - 1)), _: \"none\"})}\n)\n\
             EXPR FOR ALL #{Wide: Bound} #(BB x :Wide v :Wide n :Number) -> Str = #(\n  \
             MATCH n WITH #{0: \"ok\", _: (AA v v (n - 1))}\n)\n\
             PRINT (AA ints ints 3)",
            "ok",
        ),
        (
            "EXPR FOR ALL #{Wide: Bound} #(AA x :Wide v :Counter n :Number) -> Str = #(\n  \
             (LET q = (BOX x))\n  (LET y :(Counter & Stack) = q.it)\n  (PRINT [x.zero])\n  \
             (MATCH n WITH #{0: \"ok\", _: (AA y y (n - 1))})\n)\n\
             PRINT (AA ints ints 2)",
            "[0]\n[0]\n[0]\nok",
        ),
    ] {
        assert_eq!(
            super::run(&format!("{shared}{program}")),
            printed,
            "{program}"
        );
    }
}

/// A recursion through two functions, one building its module over the one it was given, runs: a
/// call's content may read the very names its callee's term does.
#[test]
fn a_recursion_building_over_a_module_pinned_at_its_own_path_runs() {
    let shared = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
         SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
         MODULE ints = ((LET zero = 0) (LET more = 1))\n\
         EXPR FOR ALL #[Elt] #(LIFT m :(Counter WITH {Carrier = Elt})) -> \
         :(Stack WITH {Carrier = :(LIST OF Elt)}) = #(\n  \
         MODULE up OVER #[m] = ((LET zero = [m.zero]) (LET more = [m.zero m.zero]))\n)\n\
         EXPR FOR ALL #[Elt] #(AA x :(Stack WITH {Carrier = Elt}) v :Elt n :Number) -> Str = #(\n  \
         (LET w :(Counter WITH {Carrier = x.Carrier}) = x)\n  (LET y :Stack = (LIFT w))\n  \
         (PRINT [y.zero])\n  \
         (MATCH n WITH #{0: \"ok\", _: (BB y y.zero (n - 1))})\n)\n\
         EXPR FOR ALL #[Elt] #(BB x :(Stack WITH {Carrier = Elt}) v :Elt n :Number) -> Str = #(\n  \
         (PRINT [v])\n  (MATCH n WITH #{0: \"ok\", _: (AA x v (n - 1))})\n)\n";
    for (turns, printed) in [
        (0, "[[0]]\nok"),
        (1, "[[0]]\n[[0]]\nok"),
        (2, "[[0]]\n[[0]]\n[[[0]]]\nok"),
    ] {
        let program = format!("{shared}PRINT (AA ints 0 {turns})");
        assert_eq!(super::run(&program), printed, "{program}");
    }
}

/// A program whose `GO` hands its module through `links` generic calls and reads it in a callable
/// inside another, beside `overloads` more of `SHOW` than its two.
fn handed_through(links: &[&str], overloads: usize) -> String {
    let element = [
        "Str",
        "Bool",
        ":(LIST OF Str)",
        ":(LIST OF Bool)",
        ":(LIST OF Number)",
        ":(Number | Str)",
        ":(Number | Bool)",
        ":(Str | Bool)",
    ];
    let shows: String = (element[..overloads].iter())
        .map(|element| format!("EXPR #(SHOW xs :(LIST OF {element})) -> Str = #(\"other\")\n"))
        .collect();
    let (mut chain, mut held) = (String::new(), "x".to_string());
    for link in links {
        chain += &format!(
            "  (LET q{link} = ((FN FOR ALL #[Ot{link}] :{{a :Ot{link}}} -> :{{it :Ot{link}}} = \
             #({{it = a}})) {{a = {held}}}))\n  (LET y{link} :Stack = q{link}.it)\n"
        );
        held = format!("y{link}");
    }
    format!(
        "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
         SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
         MODULE ints = ((LET zero = 0) (LET more = 1))\n\
         EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #(\"list\")\n\
         EXPR #(SHOW xs :(LIST OF Number)) -> Str = #(\"nums\")\n{shows}\
         EXPR FOR ALL #{{Wide: Stack}} #(GO x :Wide) -> Str = #(\n{chain}  \
         (LET outer = (FN :{{m :Number}} -> Str = #(\n    \
         (LET inner = (FN FOR ALL #{{Inner: Counter}} :{{p :Inner}} -> Str = \
         #(SHOW [{held}.zero])))\n    (inner {{p = {held}}})\n  )))\n  \
         (outer {{m = 1}})\n)\nPRINT (GO ints)"
    )
}

/// What a frame works out of a module it is handed grows with the program: a frame asks for each
/// name once, and a body's names are derived under one view, however many a type or a use reads.
#[test]
fn what_a_frame_reads_of_a_module_grows_with_the_program() {
    use crate::dispatch::graph::DERIVED_FRESH;
    let worked = |links: &[&str], overloads| {
        DERIVED_FRESH.with(|count| count.set(0));
        assert_eq!(super::run(&handed_through(links, overloads)), "nums");
        DERIVED_FRESH.with(std::cell::Cell::get)
    };
    let links = ["a", "b", "c", "d", "e", "f", "g", "h"];
    let by_overloads = [2, 4, 8].map(|count| worked(&links[..1], count));
    let by_links = [2, 4, 8].map(|count| worked(&links[..count], 1));
    // A linear cost's second doubling adds twice its first, a quadratic one's four times.
    for [at2, at4, at8] in [by_overloads, by_links] {
        assert!(
            at8 - at4 <= 3 * (at4 - at2),
            "a frame's work grows too fast: {at2} at 2, {at4} at 4, {at8} at 8"
        );
    }
}

/// A refused recursion is worded over a call on it, though a function it never calls declares a
/// name the type built over itself is spelled as.
#[test]
fn a_recursion_that_grows_is_refused_at_a_call_on_it() {
    let source = "\
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)
EXPR FOR ALL #[Elt] #(LIFT m :(Counter WITH {Carrier = Elt})) -> :(Counter WITH {Carrier = :(LIST OF Elt)}) = #(
  MODULE up OVER #[m] = (LET zero = [m.zero])
)
EXPR FOR ALL #[Elt] #(AA x :(Counter WITH {Carrier = Elt}) v :(LIST OF Elt) n :Number) -> Str = #(
  (LET y = (LIFT x))
  (MATCH n WITH #{0: \"ok\", _: (AA y [y.zero] (n - 1))})
)
PRINT 1";
    assert_eq!(
        refused(source),
        "<test>:8:31: each turn of the recursion through (AA y [y.zero] (n - 1)) builds the type \
         of `Elt` over itself: declare `Elt` at a recursive type"
    );
}

/// What a recursive call hands back is typed at the module it was given, not at the caller's own,
/// where each turn builds its module one level deeper.
#[test]
fn a_recursions_result_is_typed_at_the_module_it_was_given() {
    let printed = super::run(
        "SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
         MODULE ints = ((LET zero = 0) (LET more = 1))\n\
         EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #(\"list\")\n\
         EXPR #(SHOW xs :(LIST OF Number)) -> Str = #(\"nums\")\n\
         EXPR #(SHOW xs :(LIST OF :(LIST OF Number))) -> Str = #(\"numss\")\n\
         EXPR FOR ALL #{Wide: Stack} #(GO x :Wide n :Number) -> Wide = #(\n  \
         (MODULE y OVER #[x] = ((LET zero = [x.zero]) (LET more = [x.more])))\n  \
         (MATCH n WITH #{0: x, _: ((LET r = (GO y (n - 1))) (PRINT (SHOW [r.zero])) (x))})\n)\n\
         PRINT (SHOW [(GO ints 2).zero])",
    );
    assert_eq!(printed, "list\nnumss\nnums");
}

/// A recursion each turn of which builds a module at a deeper type runs, where its calls pass on a
/// module held at the declared bound.
#[test]
fn a_recursion_deepening_the_module_it_holds_at_its_bound_builds() {
    for (bound, declared) in [
        ("FOR ALL #{Wide: Bound} ", "Wide"),
        ("", "(Counter & Third)"),
    ] {
        let printed = super::run(&format!(
            "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
             SIG Third FOR ALL #[Carrier] = #[(VAL last :Carrier)]\n\
             MODULE both = ((LET zero = 0) (LET last = \"s\"))\n\
             LET Bound = :(Counter & Third)\n\
             EXPR {bound}#(GO k :{declared} n :Number) -> Str = #(\n  \
             (MODULE next OVER #[k] = ((LET zero = [k.zero]) (LET last = k.last)))\n  \
             (LET h :(Counter & Third) = next)\n  (PRINT [h.zero])\n  \
             (MATCH n WITH #{{0: \"done\", _: (GO h (n - 1))}})\n)\nPRINT (GO both 2)"
        ));
        assert_eq!(printed, "[[0]]\n[[[0]]]\n[[[[0]]]]\ndone", "{declared}");
    }
}

#[test]
fn a_selection_over_a_decided_name_reads_its_answered_name_which_a_binding_decides() {
    // `c.zero`'s type is decided by whether the type `c` carries holds `zero` at all, so `SHOW`'s
    // selection reads the answered names those questions decide, beside the type `c` carries,
    // which instances `zero` where it is quantified. Bound to what `ints` carries, the answered
    // names take their arms, and the selection the load keeps open picks the overload `zero`'s
    // type admits.
    let source = |zero: &str| {
        format!(
            "\
MODULE ints = (LET zero = {zero})
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #(\"other\")
EXPR #(TELL c :Module) -> Str = #(SHOW (c.zero))
PRINT (TELL ints)"
        )
    };
    let reads = questions_reading(&source("0"), "Selection");
    assert!(
        (reads.iter()).any(|names| names.iter().any(|name| name == "answered")),
        "{reads:?}"
    );
    let [numbers, open] = answers_under_the_module(&source("0"), "c", "ints", "Selection");
    let [strings, _] = answers_under_the_module(&source("\"zero\""), "c", "ints", "Selection");
    let at = (open.iter())
        .position(|answer| matches!(answer, SiteAnswer::Kept { .. }))
        .expect("the load leaves `SHOW (c.zero)` to the run");
    let (SiteAnswer::Arm(number), SiteAnswer::Arm(string)) = (numbers[at], strings[at]) else {
        panic!("a binding selects: {numbers:?} {strings:?}");
    };
    assert_ne!(number, string);
}

thread_local! {
    /// Each instance a bind site held while a test ran: its node and its handle's words.
    static HELD: std::cell::RefCell<Vec<(bindgraph::NodeId, Vec<u64>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// Each keyworded call a frame dispatched while a test ran: its source text, and whether the
    /// frame found its selection in its facts.
    static DISPATCHED: std::cell::RefCell<Vec<(String, bool)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// What running a program showed: what it printed, each instance a bind site held as it ran, in
/// order, how many times the run's instances ran the answer function, and each keyworded call a
/// frame dispatched, by its source, with whether it found its selection in its facts.
pub(super) struct Answered {
    pub(super) printed: String,
    held: Vec<(bindgraph::NodeId, Vec<u64>)>,
    runs: u64,
    dispatched: Vec<(String, bool)>,
}

impl Answered {
    /// Whether every call written `call`, outer parentheses aside, was found selected, at least one ran, and the run's
    /// instances ran no answer: so the load answered its selection.
    pub(super) fn selected_at_the_load(&self, call: &str) -> bool {
        // A body of one statement reports its statement within the body's parentheses.
        let unwrapped = |text: &str| {
            let inner = text
                .strip_prefix('(')
                .and_then(|text| text.strip_suffix(')'));
            inner.unwrap_or(text).trim().to_string()
        };
        let mut calls = (self.dispatched.iter()).filter(|(text, _)| unwrapped(text) == call);
        let found = calls.clone().count() > 0 && calls.all(|(_, selected)| *selected);
        found && self.runs == 0
    }

    /// Whether the run's instances ran no answer: the load made every instance the run reached.
    pub(super) fn answered_nothing(&self) -> bool {
        self.runs == 0
    }
}

/// Load and run `source`, as [`Answered`] shows it.
pub(super) fn answered(source: &str) -> Answered {
    use crate::program::INSTANCED;
    super::WRITTEN.with(|written| written.borrow_mut().clear());
    HELD.with(|held| held.borrow_mut().clear());
    DISPATCHED.with(|dispatched| dispatched.borrow_mut().clear());
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    INSTANCED.with(|hook| {
        hook.set(Some(|node, words, _| {
            HELD.with(|held| held.borrow_mut().push((node, words.to_vec())))
        }))
    });
    crate::dispatch::evaluate::CHOSE.with(|hook| {
        hook.set(Some(|_, _, source, selected| {
            DISPATCHED.with(|dispatched| dispatched.borrow_mut().push((source.text(), selected)))
        }))
    });
    let runs = substrate.with(|running| {
        running.ran().expect("the program runs");
        crate::build::lay::BaseInstances::runs(running.instances())
    });
    INSTANCED.with(|hook| hook.set(None));
    crate::dispatch::evaluate::CHOSE.with(|hook| hook.set(None));
    let written = super::WRITTEN.with(|written| std::mem::take(&mut *written.borrow_mut()));
    Answered {
        printed: written.join("\n"),
        held: HELD.with(|held| std::mem::take(&mut *held.borrow_mut())),
        runs,
        dispatched: DISPATCHED.with(|dispatched| std::mem::take(&mut *dispatched.borrow_mut())),
    }
}

/// What `source` prints, beside each instance a bind site held as it ran, in order, and how many
/// times the run's instances ran the answer function.
fn instanced(source: &str) -> (String, Vec<(bindgraph::NodeId, Vec<u64>)>, u64) {
    let Answered {
        printed,
        held,
        runs,
        ..
    } = answered(source);
    (printed, held, runs)
}

/// The handles the bind sites at `node`'s site of `source`'s graph held, in order.
fn held_at(held: &[(bindgraph::NodeId, Vec<u64>)], node: bindgraph::NodeId) -> Vec<Vec<u64>> {
    (held.iter())
        .filter(|(at, _)| *at == node)
        .map(|(_, words)| words.clone())
        .collect()
}

/// The node of `source`'s graph at a statement that owns a question of `rule`.
fn statement_owning(source: &str, rule: SiteRule) -> bindgraph::NodeId {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    substrate.with(|running| {
        let laid = running.binding_graph();
        (laid.graph.nodes().iter())
            .filter(|node| matches!(node.site(), Site::Statement(..)))
            .find(|node| {
                (node.owns().iter())
                    .filter_map(|question| laid.facts.question(*question).stored())
                    .any(|stored| stored.rule() == rule)
            })
            .and_then(|node| laid.graph.node_at(node.site()))
            .expect("a statement owns the rule")
    })
}

const REPORT: &str = "\
SIG Holds FOR ALL #[Sample] = #[(VAL sample :Sample)]
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #(\"other\")
EXPR FOR ALL #{Elem: Any, Src: Expression} #(REPORT x :Elem code :Src) -> Str = #(
  LET first = (SHOW x)
  LET built = (EVAL code -> Holds)
  SHOW (built.sample)
)
";

#[test]
fn two_modules_whose_sample_is_one_type_hold_one_handle_where_report_builds_them() {
    let source = format!(
        "{REPORT}\
PRINT (REPORT 5 #(MODULE made = (LET sample = \"hi\")))
PRINT (REPORT 5 #(MODULE other = (LET sample = \"yo\")))"
    );
    let built = statement_owning(&source, SiteRule::MemberRetype);
    let (printed, held, _) = instanced(&source);
    assert_eq!(printed, "string\nstring");
    let at = held_at(&held, built);
    assert_eq!(at.len(), 2, "each call reaches `LET built`");
    assert_eq!(at[0], at[1], "one admission: both modules carry one type");
}

#[test]
fn the_walk_types_each_unit_once_at_the_load_and_none_across_a_run() {
    // The program's units are typed by its load alone, each once; the last `EVAL` runs code the
    // run composes, which the composition's own load types.
    let source = format!(
        "{REPORT}\
PRINT (REPORT 5 #(MODULE made = (LET sample = \"hi\")))
PRINT (REPORT 5 #(MODULE other = (LET sample = \"yo\")))
LET q = #(PRINT \"composed\")
LET qs = [q]
EVAL #($..qs) -> Str"
    );
    let mut substrate =
        CellSubstrate::load::<Koan>(&source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    let typed = |substrate: &mut CellSubstrate| {
        substrate.with(|running| crate::build::typed_over(running.program().shapes()))
    };
    let loaded = typed(&mut substrate);
    let units = substrate.with(|running| running.program().facts().own_units().count());
    assert_eq!(loaded, units as u64, "each unit the load reached, once");
    let before = crate::build::typed_in_all();
    substrate.with(|running| running.ran().expect("the program runs"));
    assert_eq!(typed(&mut substrate), loaded, "none across the run");
    // The count runs across the run: the composition's load types its code's units.
    assert!(
        crate::build::typed_in_all() > before,
        "the compositions' loads are counted"
    );
}

#[test]
fn a_second_module_of_one_carried_type_runs_only_its_own_code_s_return_check() {
    let once = format!(
        "{REPORT}\
PRINT (REPORT 5 #(MODULE made = (LET sample = \"hi\")))"
    );
    let twice = format!(
        "{once}
PRINT (REPORT 5 #(MODULE other = (LET sample = \"yo\")))"
    );
    let (_, _, runs_once) = instanced(&once);
    let (_, _, runs_twice) = instanced(&twice);
    assert!(
        runs_once > 0,
        "the first module's bind site makes its instance"
    );
    assert_eq!(
        runs_twice,
        runs_once + 1,
        "the second finds the first's filed, past the check of its own code's result"
    );
}

#[test]
fn check_refuses_at_the_load_a_second_module_of_one_carried_type_hiding_another_carrier() {
    // Alone, `SAME` at one name is refused where `CHECK` writes it, since `m` may be `other`. Beside
    // an overload at two names, the load selects by the module each call passes.
    let same_only = "\
SIG Ord FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
MODULE other = (LET zero = 1)
LET fixed = (ints :| Ord)
EXPR FOR ALL #[Elem] #(SAME a :Elem b :Elem) -> Str = #(\"same\")
EXPR #(CHECK m :Ord) -> Str = #(
  LET v = (m :| Ord)
  SAME (v.zero) (fixed.zero)
)
PRINT (CHECK ints)";
    let refusal = refused(same_only);
    assert!(
        refusal.contains("no overload of `SAME _ _`") && refusal.contains("may not satisfy"),
        "{refusal}"
    );
    let apart = "EXPR FOR ALL #[Elem Other] #(SAME a :Elem b :Other) -> Str = #(\"apart\")\n";
    let check = &same_only.replace("EXPR #(CHECK", &format!("{apart}EXPR #(CHECK"));
    let same = "SAME (v.zero) (fixed.zero)";
    let ints = answered(check);
    assert_eq!(ints.printed, "same");
    assert!(
        ints.selected_at_the_load(same),
        "the load made the instance `CHECK ints` enters: {:?}",
        ints.dispatched
    );
    let fixed = answered(&check.replace("(CHECK ints)", "(CHECK fixed)"));
    assert_eq!(fixed.printed, "same");
    assert!(fixed.selected_at_the_load(same), "a sealed argument");
    let other = answered(&check.replace("(CHECK ints)", "(CHECK other)"));
    assert_eq!(other.printed, "apart");
    assert!(other.selected_at_the_load(same), "{:?}", other.dispatched);
}

#[test]
fn a_match_over_a_for_all_name_runs_the_arm_its_call_s_instance_chooses() {
    let source = "\
EXPR FOR ALL #[Elem] #(PICK x :Elem) -> Str = #(
  MATCH x WITH #{:Number: (\"n\"), _: (\"s\")}
)
PRINT (PICK 5)
PRINT (PICK \"a\")";
    let (printed, held, _) = instanced(source);
    assert_eq!(printed, "n\ns");
    assert!(!held.is_empty(), "each call's entry holds its instance");
}

#[test]
fn a_use_over_a_for_all_name_selects_the_candidate_its_call_s_instance_chooses() {
    let source = "\
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #(\"other\")
EXPR FOR ALL #[Elem] #(SHOWN x :Elem) -> Str = #(SHOW x)
PRINT (SHOWN 5)
PRINT (SHOWN \"a\")";
    let shown = answered(source);
    let (printed, held) = (shown.printed, shown.held);
    assert_eq!(printed, "number\nstring");
    let entries: Vec<_> = (held.iter())
        .map(|(node, _)| *node)
        .filter(|node| held.iter().filter(|(each, _)| each == node).count() == 2)
        .collect();
    let handles = held_at(&held, entries[0]);
    assert_ne!(
        handles[0], handles[1],
        "each call's entry holds its own instance"
    );
    let shows =
        (shown.dispatched.iter()).filter(|(call, selected)| call == "(SHOW x)" && *selected);
    assert_eq!(
        shows.count(),
        2,
        "each call selects `SHOW x`: {:?}",
        shown.dispatched
    );
}

/// A type a frame's binding closes is closed once per binding and kept: a loop whose every frame
/// binds `Elem` to `Number` closes as many types afresh over fifty hops as over two.
#[test]
fn a_type_a_binding_closes_is_closed_once_and_kept() {
    let source = |hops: usize| {
        format!(
            "EXPR FOR ALL #[Elem] #(KEEP x :Elem) -> Elem = #(x)\n\
             EXPR FOR ALL #[Elem] #(SPIN x :Elem n :Number) -> Elem = #(\n  \
             MATCH n WITH #{{0: (x), Number: (SPIN (KEEP x) (n - 1))}}\n)\n\
             PRINT (SPIN 5 {hops})"
        )
    };
    let fresh = |hops| {
        crate::dispatch::graph::CLOSED_FRESH.with(|count| count.set(0));
        let (printed, _, _) = instanced(&source(hops));
        assert_eq!(printed, "5");
        crate::dispatch::graph::CLOSED_FRESH.with(std::cell::Cell::get)
    };
    let two = fresh(2);
    assert!(
        two > 0,
        "the frames close the result of `KEEP x` under their binding"
    );
    assert_eq!(fresh(50), two);
}

#[test]
fn a_read_through_a_call_whose_candidates_unfold_waits_on_its_selection_not_its_holder() {
    // Each `BUILD` the selection may run has a summary, so `a.Zero` is read off the one `Elt`
    // selects: `a`'s question is `SUBJECT`'s entry's, over `Elt` and the argument `x`.
    let source = "\
SIG Zeroed FOR ALL #[Kind] = #[(LET Zero = Kind)]
EXPR #(SUBJECT x :Elt AT Elt :Type) -> Str = #(
  EXPR #(BUILD e :Number) -> (Zeroed WITH {Kind = Number}) = #(
    (MODULE built OVER #[e] = (LET Zero = Number))
    built
  )
  EXPR #(BUILD e :Str) -> (Zeroed WITH {Kind = Str}) = #(
    (MODULE built OVER #[e] = (LET Zero = Str))
    built
  )
  LET a = (BUILD x)
  LET z :(a.Zero) = \"no\"
  z
)
PRINT 1";
    assert_eq!(
        nodes(source),
        [
            "entry 0: ",
            "entry 1: Selection Hold HoldRetype ReturnCheck",
            "entry 2: ",
            "entry 3: ",
            // `a.Zero` as a frame holding `a` reads it, which no question does.
            "statement 1 2: "
        ]
    );
    let read = ["Elt Type", "x Carried", "x Content"].map(String::from);
    assert_eq!(questions_reading(source, "Hold"), [read]);
}

#[test]
fn a_read_through_a_call_whose_candidate_recurses_waits_on_its_holder_alone() {
    // `MAKE ints chain` unfolds once, to `MAKE`'s own call over `link.next`, which only an answer
    // selects: `r` holds that call's result whole, so `r.zero`'s questions are `r`'s statement's,
    // over `r` alone, which the run binds there.
    let source = super::caching::program(
        2,
        "EXPR #(MAKE m :Counter link :Link) -> Counter = #(
  MATCH (ATTR link next) WITH #{:Link: (MAKE m it), null: (m)}
)
EXPR #(PICK x :Number) -> Str = #(\"n\")
EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Str = #(\"other\")
EXPR #(USE n :Number) -> Str = #(
  (LET r = (MAKE ints chain))
  (LET p = (PICK r.zero))
  p
)
PRINT (USE 1)
",
    );
    let owners: Vec<_> = (nodes(&source).into_iter())
        .filter(|node| !node.ends_with(": "))
        .collect();
    assert_eq!(
        owners,
        ["statement 1 0: Selection Contribution MemberRetype ReturnCheck"]
    );
    let read = |names: &[&str]| {
        names
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        questions_reading(&source, "Selection"),
        [read(&["r Carried"])]
    );
}

/// A callable whose own bound names the encloser's `Elt` is typed by its scheme beside that bound,
/// so each use of it is a question over `Elt`: `INNER 5`'s selection, and a call by name of an
/// `inner` value, held by a plain `LET` or not, are answered where `Elt` is bound.
#[test]
fn a_use_of_a_callable_bounded_over_an_encloser_name_reads_that_name() {
    let keyworded = "EXPR FOR ALL #[Other] #(INNER y :Other) -> Str = #(\"outer\")\n\
                     EXPR FOR ALL #[Elt] #(OUTER x :Elt) -> Str = #(\n  \
                     EXPR FOR ALL #{Tee: Elt} #(INNER y :Tee) -> Str = #(\"inner\")\n  \
                     INNER 5\n)\n\
                     PRINT (OUTER 1)\nPRINT (OUTER \"a\")";
    assert_eq!(super::run(keyworded), "inner\nouter");
    assert_eq!(questions_reading(keyworded, "Selection"), [["Elt Type"]]);
    let by_name = "EXPR FOR ALL #[Elt] #(OUTER x :Elt) -> Elt = #(\n  \
                   LET inner = (FN FOR ALL #{Tee: Elt} :{y :Tee} -> Tee = #(y))\n  \
                   LET held = inner\n  \
                   PRINT (inner {y = x})\n  \
                   held {y = x}\n)\n\
                   PRINT (OUTER 5)";
    assert_eq!(super::run(by_name), "5\n5");
    let reads = questions_reading(by_name, "ByName");
    assert!(
        !reads.is_empty()
            && reads
                .iter()
                .all(|names| names.contains(&"Elt Type".to_string())),
        "{reads:?}"
    );
    // A module member typed so is no lattice node, so the module's signature leaves it unknown and
    // no use of it loads.
    let member = "EXPR FOR ALL #[Elt] #(OUTER x :Elt) -> Elt = #(\n  \
                  MODULE holder OVER #[Elt] = \
                  (LET inner = (FN FOR ALL #{Tee: Elt} :{y :Tee} -> Tee = #(y)))\n  \
                  holder.inner {y = x}\n)\n\
                  PRINT (OUTER 5)";
    let refused = super::run(member);
    assert!(
        refused.starts_with("load: <test>:3:3: ") && refused.contains("may not be read by"),
        "{refused}"
    );
}

/// An instance of a callable whose own bound names the encloser's `Elt`, wanted where a binding
/// of `Elt` admits none, is refused where `Elt` is bound, as a load declaring it refuses.
#[test]
fn an_instance_a_binding_of_a_bound_over_names_admits_none_is_refused() {
    let source = "EXPR #(OUTER Elt :Type) -> Number = #(\n  \
                  LET inner :(FN :{y :Number} -> Number) = \
                  (FN FOR ALL #{Tee: Elt} :{y :Tee} -> Tee = #(y))\n  \
                  inner {y = 3}\n)\n";
    assert_eq!(super::run(&format!("{source}PRINT (OUTER :Number)")), "3");
    assert!(super::run(&format!("{source}PRINT (OUTER :Str)")).contains("has no instance under"),);
}

/// A `FOR ALL` name bounded by an encloser's is declared in the graph under a bound that names it:
/// `Tee`'s upper bound is a term over `Elt`'s name, which a binding of `Elt` to `Str` closes to
/// `Str`, so no `Number` lies within it; with `Elt` open, `Tee` reads to `Elt`'s own ends.
#[test]
fn a_for_all_name_bounded_by_an_encloser_s_is_declared_under_a_bound_naming_it() {
    let source = "EXPR #(DESCRIBE n :Number) -> Str = #(\"number\")\n\
                  EXPR #(DESCRIBE s :Str) -> Str = #(\"string\")\n\
                  EXPR FOR ALL #[Other] #(DESCRIBE v :Other) -> Str = #(\"other\")\n\
                  EXPR FOR ALL #[Elt] #(OUTER x :Elt) -> Str = #(\n  \
                  EXPR FOR ALL #{Tee: Elt} #(INNER y :Tee) -> Str = #(DESCRIBE y)\n  \
                  INNER x\n)\n\
                  PRINT (OUTER 1)";
    assert_eq!(super::run(source), "number");
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    substrate.with(|running| {
        let laid = running.binding_graph();
        let (graph, facts) = (&laid.graph, laid.facts);
        let load = running.program().facts();
        let (shapes, symbols) = (load.shapes(), running.symbols());
        let type_name = |spelled: &str| {
            (graph.nodes().iter())
                .flat_map(|node| node.names().iter().copied())
                .find(|name| {
                    let held = facts.name(*name);
                    matches!(held.address, NameAddress::Site(Unknown { segment, at: Address::Slot(slot) })
                        if held.kind == NameKind::Type
                            && symbols.display(shapes.shape_at(segment).slot_name(slot).symbol())
                                .to_string() == spelled)
                })
                .unwrap_or_else(|| panic!("the graph declares `{spelled}`"))
        };
        let (tee, elt) = (type_name("Tee"), type_name("Elt"));
        let upper = graph.declared(tee).upper;
        let GraphTerm::Type { mentions, .. } = *facts.term(upper) else {
            panic!("`Tee`'s upper bound is a type written over names");
        };
        assert_eq!(mentions.iter().map(|(name, _)| *name).collect::<Vec<_>>(), [elt]);
        let bump = Bump::new();
        let types = reading(running.program().tiers(), &bump);
        let minted = Minted::new(&bump);
        let names = |id| load.derived_name(id).or_else(|| minted.get(id));
        let keep = |name: DerivedName<'_>| minted.keep(name);
        let domain = GraphDomain {
            facts,
            load,
            types: &types,
            scratch: &bump,
            naming: Naming {
                names: &names,
                spellings: Spellings::new(symbols),
                laid: &keep,
            },
            noted: None,
            open: Open::Unknown,
            decisions: &Decisions::new(&bump),
        };
        let mut binding = Binding::new();
        binding.bind(elt, Content::Type(KType::STR.into()));
        let closed = bindgraph::Domain::apply(&domain, upper, &binding).expect("the bound applies");
        assert_eq!(closed.upper.digest(), Content::Type(KType::STR.into()).digest());
        let number = Content::Type(KType::NUMBER.into());
        assert!(!bindgraph::Domain::under(&domain, number, closed.upper));
    })
}

/// A member read off a module the load cannot see, called, is typed by the member read whole off
/// the type the module carries, a scheme included: `SHOW`'s selection over the call's result is a
/// question over `built`'s carried name, answered where `built` is bound, with the member held by
/// a plain `LET` first or not.
#[test]
fn a_call_of_a_quantified_member_of_an_unseen_module_is_refused_where_it_is_written() {
    let program = |call: &str| {
        format!(
            "EXPR #(SHOW n :Number) -> Str = #(\"number\")\n\
             EXPR #(SHOW s :Str) -> Str = #(\"string\")\n\
             EXPR #(USE built :Module) -> Str = #(\n  \
             {call}\n)\n\
             MODULE made = (LET identity = (FN FOR ALL #[Item] :{{x :Item}} -> Item = #(x)))\n\
             PRINT (USE made)"
        )
    };
    for call in [
        "SHOW ((built.identity) {x = 5})",
        "LET f = built.identity\n  SHOW (f {x = 5})",
    ] {
        let refused = super::run(&program(call));
        assert!(
            refused.starts_with("load: <test>:")
                && refused.ends_with("Any may not be read by :{x :Number}"),
            "{call}: {refused}"
        );
    }
}

/// What `source` prints, its locations, trace frames and when it refuses aside: a module a
/// `:Module` slot holds is bound at the run, which refuses under its binding where a fresh load
/// refuses at the load, in the same words.
pub(super) fn printed_unlocated(source: &str) -> String {
    let unlocated = |line: &str| match line.split_once("<test>:") {
        Some((before, after)) => {
            let rest = after.splitn(3, ':').nth(2).unwrap_or(after);
            format!("{before}{}", rest.trim_start())
        }
        None => line.to_string(),
    };
    // A call beneath an instance's refusal, and the read a load names beneath an opaque value's,
    // are where the refusal is found, which differs between the two loads.
    (super::run(source).lines())
        .filter(|line| !line.starts_with("  in "))
        .filter(|line| !line.ends_with("is read at a type that hides what it holds"))
        .map(|line| line.strip_prefix("load: ").unwrap_or(line))
        .map(|line| line.strip_prefix("error: ").unwrap_or(line))
        .map(unlocated)
        .collect::<Vec<_>>()
        .join("\n")
}

/// A value member of a module the load cannot see, held by a name, an element or an argument, is an
/// instance site of its scheme, which the module's binding gives: each program answers as a fresh
/// load with the module declared does. A check that must hold of every module, an annotation's or a
/// call's of the member, is refused where it is written.
#[test]
fn an_unseen_member_at_an_instance_site_answers_as_a_fresh_load() {
    let prelude = "EXPR #(APPLY f :(FN :{x :Number} -> Number)) -> Number = #(f {x = 4})\n\
                   EXPR #(APPLY f :(FN :{x :Str} -> Str)) -> Str = #(f {x = \"s\"})\n\
                   EXPR FOR ALL #[Other] #(APPLY o :Other) -> Str = #(\"other\")\n";
    let generic = "MODULE made = (LET identity = (FN FOR ALL #[Item] :{x :Item} -> Item = #(x)))";
    let plain = "MODULE made = (LET identity = (FN :{x :Number} -> Number = #(x)))";
    let programs = |module: &str, body: &str| {
        let fresh = format!("{prelude}{module}\nEXPR #(USE) -> Str = #(\n  {body}\n)\nPRINT (USE)");
        let unseen = body.replace("made.", "built.");
        let instance = format!(
            "{prelude}EXPR #(USE built :Module) -> Str = #(\n  {unseen}\n)\n{module}\nPRINT (USE made)"
        );
        (instance, fresh)
    };
    let cases = [
        (generic, "(PRINT [made.identity])"),
        (generic, "(LET f = made.identity)\n  (PRINT [f])"),
        (plain, "(PRINT (APPLY made.identity))"),
        (plain, "(LET f = made.identity)\n  (PRINT (APPLY f))"),
    ];
    for (module, body) in cases {
        let (instance, fresh) = programs(module, body);
        assert_eq!(
            printed_unlocated(&instance),
            printed_unlocated(&fresh),
            "{instance}\nas\n{fresh}"
        );
    }
    let annotated = "may not satisfy its annotation :(FN";
    let applied = "may not be read by :{x :Number}";
    for (body, refusal) in [
        (
            "(LET go :(FN :{x :Number} -> Number) = made.identity)\n  (PRINT (go {x = 3}))",
            annotated,
        ),
        (
            "(LET f = made.identity)\n  (LET go :(FN :{x :Number} -> Any) = f)\n  (PRINT [go])",
            annotated,
        ),
        (
            "(LET go :(FN :{x :Str} -> Number) = made.identity)\n  (PRINT 1)",
            annotated,
        ),
        (
            "(LET f = made.identity)\n  (PRINT (f {x = 3}))\n  (PRINT (f {x = \"s\"}))",
            applied,
        ),
    ] {
        let (instance, _) = programs(generic, body);
        let said = refused(&instance);
        assert!(said.contains(refusal), "{instance}: {said}");
    }
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(crate::tests::case_share(1, 1)))]

    /// A value member of a module the load cannot see answers where the module's binder binds as
    /// a fresh load with the module declared does, at every site that reads it: instanced at the
    /// type it is wanted at, read as it is, or refused in that load's words, under the binding as
    /// the run reaches it.
    #[test]
    fn an_unseen_member_answers_as_a_fresh_load_at_every_read(case in super::generate::unseen_member()) {
        let (rendered, restarted) = (case.render(), case.restart());
        proptest::prop_assert_eq!(
            printed_unlocated(&rendered),
            printed_unlocated(&restarted),
            "{}\nas\n{}",
            rendered,
            restarted
        );
    }
}

/// A member of a module the load cannot see, passed where the overloads the load keeps want it
/// at different types, takes the instance the overload its binding selects wants: as a fresh
/// load, which drops an overload the member can never be passed to, ranks those left, and
/// refuses a call whose overloads left by the text still disagree.
#[test]
fn an_unseen_member_argument_takes_the_instance_its_selection_runs() {
    let prelude = "EXPR #(APPLY f :(FN :{x :Number} -> Number)) -> Number = #(f {x = 4})\n\
                   EXPR #(APPLY n :Number) -> Number = #(n)\n\
                   EXPR FOR ALL #[Other] #(APPLY o :Other) -> Str = #(\"other\")\n\
                   EXPR #(PAIR k :Number f :(FN :{x :Number} -> Number)) -> Number = #(f {x = k})\n\
                   EXPR #(PAIR k :Str f :(FN :{x :Str} -> Str)) -> Str = #(f {x = k})\n\
                   EXPR FOR ALL #[Left Right] #(PAIR k :Left f :Right) -> Str = #(\"other\")\n\
                   EXPR #(RANK f :(FN :{x :Number} -> Number)) -> Number = #(f {x = 4})\n\
                   EXPR #(RANK f :(FN :{x :Number} -> Any)) -> Number = #(5)\n\
                   EXPR FOR ALL #[Other] #(RANK f :Other) -> Str = #(\"other\")\n";
    let generic = "MODULE made = (LET identity = (FN FOR ALL #[Item] :{x :Item} -> Item = #(x)))";
    let plain = "MODULE made = (LET identity = (FN :{x :Number} -> Number = #(x)))";
    let bodies = [
        "(PRINT (APPLY made.identity))",
        "(LET f = made.identity)\n  (PRINT (APPLY f))",
        "(PRINT (PAIR 7 made.identity))",
        "(PRINT (APPLY (APPLY made.identity)))",
        "(PRINT (RANK made.identity))",
        "(LET v = 3)\n  (PRINT (PAIR v made.identity))",
    ];
    for module in [generic, plain] {
        for body in bodies {
            let fresh =
                format!("{prelude}{module}\nEXPR #(USE) -> Str = #(\n  {body}\n)\nPRINT (USE)");
            let unseen = body.replace("made.", "built.");
            let instance = format!(
                "{prelude}EXPR #(USE built :Module) -> Str = #(\n  {unseen}\n)\n{module}\nPRINT (USE made)"
            );
            assert_eq!(
                printed_unlocated(&instance),
                printed_unlocated(&fresh),
                "{instance}\nas\n{fresh}"
            );
        }
    }
}

/// A refusal of a held callable bounded over an encloser's name, under the encloser's binding,
/// names the callable's scheme with that bound closed, as a fresh load with the name declared
/// does: a call by name it can never admit, and an annotation it has no instance under.
#[test]
fn a_refusal_under_a_binding_names_the_bound_it_closes() {
    let inner = "LET inner = (FN FOR ALL #{Tee: :(LIST OF Elt)} :{y :Tee} -> Tee = #(y))";
    for read in [
        "inner {y = [\"s\"]}",
        "LET g :(FN :{y :(LIST OF Str)} -> Any) = inner",
    ] {
        let body = format!("-> Str = #(\n  {inner}\n  {read}\n  \"ok\"\n)");
        let instance = format!("EXPR #(OUTER Elt :Type) {body}\nPRINT (OUTER :Number)");
        let fresh = format!("LET Elt = Number\nEXPR #(OUTER) {body}\nPRINT (OUTER)");
        assert_eq!(
            printed_unlocated(&instance),
            printed_unlocated(&fresh),
            "{instance}\nas\n{fresh}"
        );
        assert!(
            printed_unlocated(&fresh).contains("LIST OF Number"),
            "{fresh}"
        );
    }
}

/// A read of a member a module the load cannot see does not declare is refused where the module
/// binds, worded as a fresh load with the module declared words it: the module has no such member.
#[test]
fn a_member_an_unseen_module_lacks_is_refused_as_a_fresh_load() {
    let module = "MODULE made = (LET identity = (FN FOR ALL #[Item] :{x :Item} -> Item = #(x)))";
    for body in [
        "(LET f = made.missing)\n  (PRINT \"after\")",
        "(PRINT made.missing)",
    ] {
        let fresh = format!("{module}\nEXPR #(USE) -> Str = #(\n  {body}\n)\nPRINT (USE)");
        let unseen = body.replace("made.", "built.");
        let instance = format!(
            "EXPR #(USE built :Module) -> Str = #(\n  {unseen}\n)\n{module}\nPRINT (USE made)"
        );
        assert_eq!(
            printed_unlocated(&instance),
            printed_unlocated(&fresh),
            "{instance}\nas\n{fresh}"
        );
        assert!(
            printed_unlocated(&fresh).contains("has no member missing"),
            "{fresh}"
        );
    }
}

/// Where one instance answers two refusing questions, it refuses with the one a fresh load with
/// its binding declared meets first, walking what lies inside an expression before it: an
/// earlier statement before a nested body's, an argument before its call's selection, a `LET`'s
/// value before its annotation, at the load and where a module binds at the run. Of two
/// instances that refuse, the load reports the one a walk of the calls meets first: a caller
/// before its callee, and an earlier call's callee before a later one's.
#[test]
fn an_instance_refuses_with_the_refusal_a_fresh_load_meets_first() {
    let defs = "EXPR #(NEEDS n :Number) -> Number = #(n)\n\
                EXPR #(WANTS s :Str) -> Str = #(s)\n\
                EXPR FOR ALL #[Other] #(PAIR a :Number b :Other) -> Number = #(a)\n\
                EXPR FOR ALL #[Left Right] #(LISTS v :Left w :Right) -> Str = #(\"any\")\n\
                EXPR FOR ALL #[Other] #(LISTS v :(LIST OF :(Number | Str)) w :Other) -> Str = \
                #(\"strings\")\n\
                EXPR FOR ALL #[Other] #(LISTS v :(LIST OF :(Number | Bool)) w :Other) -> Str = \
                #(\"bools\")\n";
    let mapper = "SIG Mapper FOR ALL #[Carrier] = #[(VAL seed :Carrier) \
                  (VAL apply :(FN FOR ALL #[Elt] :{x :Carrier, y :Elt} -> Elt))]\n\
                  MODULE strs = ((LET seed = \"a\") \
                  (LET apply = (FN FOR ALL #[Elt] :{x :Str, y :Elt} -> Elt = #(y))))\n";
    let made = "MODULE made = ((LET ident = (FN FOR ALL #[Item] :{x :Item} -> Item = #(x))) \
                (LET few = [1]))";
    let unseen = |body: &str, ret: &str| {
        format!(
            "{defs}EXPR #(USE built :Module) -> {ret} = #(\n  {}\n)\n{made}\nPRINT (USE made)",
            body.replace("made.", "built.")
        )
    };
    let declared = |body: &str| format!("{defs}{made}\n{body}");
    // `Elt` is a type each call passes, so a check on `x` is left to the call.
    let typed = |body: &str| {
        format!(
            "{defs}EXPR #(OUTER code :Code AS Elt :Type) -> Elt = #(\n  (LET x = (EVAL code -> Elt))\n  \
             {body}\n)\nPRINT (OUTER #(true) AS Bool)"
        )
    };
    let bool_outer = |body: &str| {
        format!(
            "{defs}LET Elt = Bool\nEXPR #(OUTER code :Code) -> Elt = #(\n  \
             (LET x = (EVAL code -> Elt))\n  {body}\n)\nPRINT (OUTER #(true))"
        )
    };
    let nested = "(WANTS x)\n  (LET f = (FN :{y :Number} -> Number = #(NEEDS x)))\n  (x)";
    let run_nested =
        "(PRINT made.missing)\n  (LET f = (FN :{y :Number} -> Str = #(PRINT made.lacking)))";
    // The selection and the return check share a span; the selection is asked first.
    let tied = "(PAIR x 1)";
    let pairs = [
        (typed(nested), bool_outer(nested)),
        (
            unseen(run_nested, ":(FN :{y :Number} -> Str)"),
            declared(
                "PRINT made.missing\nLET f = (FN :{y :Number} -> Str = #(PRINT made.lacking))",
            ),
        ),
        (
            unseen("(PRINT (LISTS made.few made.missing))", "Str"),
            declared("PRINT (LISTS made.few made.missing)"),
        ),
        (
            unseen("(PRINT (LISTS made.few 1))", "Str"),
            declared("PRINT (LISTS made.few 1)"),
        ),
        (typed(tied), bool_outer(tied)),
        (
            format!(
                "{mapper}EXPR #(DIRECT code :Code AS Item :Type) -> \
                 :(FN :{{x :Number, y :Number}} -> Number) = #(\n  \
                 (LET m = (EVAL code -> (Mapper WITH {{Carrier = Item}})))\n  \
                 (LET go :(FN :{{x :Number, y :Number}} -> Number) = m.apply)\n)\n\
                 PRINT (DIRECT #($strs) AS Str)"
            ),
            format!("{mapper}LET go :(FN :{{x :Number, y :Number}} -> Number) = strs.apply"),
        ),
    ];
    let siblings = |slot: &str, [a, b]: [&str; 2], [one, two]: [&str; 2]| {
        format!(
            "{defs}EXPR #(GENA code :Code{slot}) -> Number = #(NEEDS (EVAL code -> {a}))\n\
             EXPR #(GENB code :Code{slot}) -> Str = #(WANTS (EVAL code -> {b}))\n\
             PRINT (GENA #(\"s\"){one})\nPRINT (GENB #(5){two})"
        )
    };
    let caller = |slot: &str, outer: &str, passed: &str| {
        format!(
            "{defs}EXPR #(GENA code :Code AS Elt :Type) -> Number = #(NEEDS (EVAL code -> Elt))\n\
             EXPR #(OUTER code :Code{slot}) -> Str = #(\n  (LET a = (GENA code AS {outer}))\n  \
             (WANTS (EVAL code -> {outer}))\n)\nPRINT (OUTER #(true){passed})"
        )
    };
    let pairs = pairs.into_iter().chain([
        (
            siblings(" AS Elt :Type", ["Elt", "Elt"], [" AS Str", " AS Number"]),
            siblings("", ["Str", "Number"], ["", ""]),
        ),
        (
            caller(" AS Elt :Type", "Elt", " AS Bool"),
            caller("", "Bool", ""),
        ),
    ]);
    for (instance, fresh) in pairs {
        assert_eq!(
            printed_unlocated(&instance),
            printed_unlocated(&fresh),
            "{instance}\nas\n{fresh}"
        );
    }
}

/// How many distinct instances the bind sites at each node held, by node, beside how many times a
/// bind site there was reached.
fn distinct(held: &[(bindgraph::NodeId, Vec<u64>)]) -> Vec<(usize, usize)> {
    let mut nodes: Vec<bindgraph::NodeId> = held.iter().map(|(node, _)| *node).collect();
    nodes.sort_by_key(|node| node.index());
    nodes.dedup();
    (nodes.into_iter())
        .map(|node| {
            let mut at = held_at(held, node);
            let reached = at.len();
            at.sort();
            at.dedup();
            (at.len(), reached)
        })
        .collect()
}

/// Each spelling of a read of `call`'s result's `sample` through `SHOW`: held at a `LET`, and
/// written inline.
fn held_and_inline(call: &str) -> [String; 2] {
    [
        format!("EXPR #(USE) -> Str = #(\n  LET result = ({call})\n  SHOW (result.sample)\n)\n"),
        format!("EXPR #(USE) -> Str = #(\n  SHOW (({call}).sample)\n)\n"),
    ]
}

/// `SHOW`'s two overloads, `Boxed`, a signature of one `sample`, and `BOX`, a functor whose
/// overloads build a module whose `sample` is a number or a string.
pub(super) const SHOW_BOX: &str = "\
SIG Boxed FOR ALL #[Sample] = #[(VAL sample :Sample)]
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
EXPR #(BOX n :Number) -> (Boxed WITH {Sample = Number}) = #(MODULE made = (LET sample = 1))
EXPR #(BOX s :Str) -> (Boxed WITH {Sample = Str}) = #(MODULE made = (LET sample = \"hi\"))
";

/// The overloads of `SHOW`, `BOX` and `BOTH` taking what no other does, which a use over a
/// `FOR ALL` name needs to hold at every binding.
const SHOW_ANY: &str = "EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #(\"other\")\n";
const BOX_ANY: &str = "\
EXPR FOR ALL #[Other] #(BOX v :Other) -> (Boxed WITH {Sample = Other}) = #(
  MODULE made OVER #[v] = (LET sample = v)
)
";
const BOTH_ANY: &str =
    "EXPR FOR ALL #[Left Right] #(BOTH a :Left b :Right) -> Str = #(\"two others\")\n";

#[test]
fn a_holder_the_text_types_is_answered_at_the_load_and_one_the_run_types_is_shared() {
    // `FIXED`'s call passes `PICK` a number: the answer through the call types the holder, and the
    // load makes its instance. `USE`'s passes an `EVAL`'s result, typed by the `Ty` its call
    // passes: two modules of one carried type share its instance. A `LET` holds `PICK`'s value,
    // or the call is written in place.
    let pick = format!(
        "{SHOW_BOX}{SHOW_ANY}{BOX_ANY}EXPR FOR ALL #[Elem] #(PICK x :Elem) -> Boxed = #(\n  \
         BOX x\n)\n"
    );
    let shows: [(Spelling, Spelling); 2] = [
        (held_read, |_| "SHOW (result.sample)".to_string()),
        (inline_read, |call| format!("SHOW (({call}).sample)")),
    ];
    for (call, show) in shows {
        let fixed = format!(
            "EXPR #(FIXED) -> Str = #(\n{}\n)\nPRINT (FIXED)",
            call("PICK 5")
        );
        let run = answered(&format!("{pick}{fixed}"));
        assert_eq!(run.printed, "number");
        assert!(
            run.selected_at_the_load(&show("PICK 5")),
            "{fixed}: {:?}",
            run.dispatched
        );
        let user = format!(
            "EXPR #(USE code :Code AS Ty :Type) -> Str = #(\n{}\n)\n",
            call("PICK (EVAL code -> Ty)")
        );
        let (once, twice) = (
            answered(&format!("{pick}{user}PRINT (USE #(5) AS Number)")),
            answered(&format!(
                "{pick}{user}PRINT (USE #(5) AS Number)\nPRINT (USE #(6) AS Number)"
            )),
        );
        assert_eq!(twice.printed, "number\nnumber");
        assert_eq!(
            twice.runs,
            once.runs + 1,
            "the second module finds the first's instance, past its own code's return check"
        );
        // Each call holds one handle at each of its bind sites, the holder's among them.
        assert_eq!(twice.held.len(), 2 * once.held.len());
        // The two codes' own entries are the sites one call alone reaches.
        let mut alone = 0;
        for (node, _) in &twice.held {
            match &held_at(&twice.held, *node)[..] {
                [_] => alone += 1,
                [one, two] => assert_eq!(one, two, "{user}: {:?}", twice.held),
                _ => panic!("{user}: {:?}", twice.held),
            }
        }
        assert_eq!(alone, 2, "{user}: {:?}", twice.held);
    }
}

/// A spelling of a read of a call's result, by the call.
type Spelling = fn(&str) -> String;

/// `PICK`'s call `call` held at a `LET`, beside `SHOW`'s read of its `sample`.
fn held_read(call: &str) -> String {
    format!("  LET result = ({call})\n  SHOW (result.sample)")
}

/// `SHOW`'s read of `call`'s `sample`, the call written in place.
fn inline_read(call: &str) -> String {
    format!("  SHOW (({call}).sample)")
}

#[test]
fn a_refusal_in_a_holder_the_text_types_refuses_the_build_and_one_the_run_types_faults() {
    // `PICK`'s number module holds a list, which no `SHOW` admits. `FIXED`'s holder is typed by
    // its call's number, and `USE`'s by the `Ty` its call passes to an `EVAL`: the load refuses
    // both, and the two spellings refuse alike.
    let pick = format!(
        "{SHOW_BOX}EXPR #(PICK x :Number) -> (Boxed WITH {{Sample = :(LIST OF Number)}}) = \
         #(MODULE made = (LET sample = [1]))\n"
    );
    let mut said = Vec::new();
    for call in [held_read, inline_read] {
        let fixed = format!(
            "EXPR #(FIXED) -> Str = #(\n  PRINT \"start\"\n{}\n)\nPRINT (FIXED)",
            call("PICK 5")
        );
        let refused = super::run(&format!("{pick}{fixed}"));
        assert!(refused.starts_with("load: "), "{refused}");
        assert!(refused.contains("no overload of `SHOW _`"), "{refused}");
        let user = format!(
            "EXPR #(USE code :Code AS Ty :Type) -> Str = #(\n  PRINT \"start\"\n{}\n)\n\
             PRINT (USE #(5) AS Number)",
            call("PICK (EVAL code -> Ty)")
        );
        let refused_user = super::run(&format!("{pick}{user}"));
        assert!(refused_user.starts_with("load: "), "{refused_user}");
        assert!(
            refused_user.contains("no overload of `SHOW _`"),
            "{refused_user}"
        );
        said.push((unplaced(&refused), unplaced(&refused_user)));
    }
    assert_eq!(said[0], said[1]);
}

/// That `SHOW`'s read of `call`'s result's `sample`, held at a `LET` or written `inline`, prints
/// `printed` and is answered at the load, after `prelude`.
fn read_at_the_load(prelude: &str, cases: &[(&str, &str)], inline: bool) {
    for (call, printed) in cases {
        let spelling = &held_and_inline(call)[usize::from(inline)];
        let run = answered(&format!(
            "{SHOW_BOX}{SHOW_ANY}{HANDED}{prelude}{spelling}PRINT (USE)"
        ));
        assert_eq!(run.printed, *printed, "{spelling}");
        let show = match inline {
            false => "SHOW (result.sample)".to_string(),
            true => format!("SHOW (({call}).sample)"),
        };
        assert!(
            run.selected_at_the_load(&show),
            "{spelling}: {:?}",
            run.dispatched
        );
    }
}

/// Two modules, and `HAND`, which returns the module it is given: what a functor returns at the
/// type of its own argument, whatever its `FOR ALL` name is bound to.
const HANDED: &str = "\
MODULE ints = (LET sample = 1)
MODULE strs = (LET sample = \"hi\")
EXPR FOR ALL #[Elem] #(HAND x :Elem AS m :(Boxed WITH {Sample = Elem})) -> (Boxed WITH {Sample = Elem}) = #(m)
";

/// `PICK`, whose last statement selects between `HAND`'s result and its own argument by `Elem`,
/// and the calls a text fixes `Elem` at, beside what each prints.
const PICK: &str = "\
EXPR FOR ALL #[Elem] #(PICK x :Elem AS m :(Boxed WITH {Sample = Elem})) -> (Boxed WITH {Sample = Elem}) = #(
  MATCH x WITH #{Number: (HAND x AS m), _: (m)}
)
";
const PICKED: [(&str, &str); 2] = [
    ("PICK 5 AS ints", "number"),
    ("PICK \"a\" AS strs", "string"),
];

/// `SPIN`, whose result is `HAND x`'s at the end of the recursion, typed by `Elem`, and the calls
/// a text fixes `Elem` at, beside what each prints.
const SPIN: &str = "\
EXPR FOR ALL #[Elem] #(SPIN x :Elem AS m :(Boxed WITH {Sample = Elem}) FOR n :Number) -> (Boxed WITH {Sample = Elem}) = #(
  MATCH n WITH #{0: (HAND x AS m), Number: (SPIN x AS m FOR (n - 1))}
)
";
const SPUN: [(&str, &str); 2] = [
    ("SPIN 5 AS ints FOR 3", "number"),
    ("SPIN \"a\" AS strs FOR 3", "string"),
];

#[test]
fn a_member_of_a_functor_selected_by_a_for_all_name_is_answered_at_the_load() {
    read_at_the_load(PICK, &PICKED, false);
}

#[test]
fn a_result_reaches_a_holder_through_a_chain_of_calls_and_under_the_caller_s_own_name() {
    // `MID` returns `PICK`'s result; `PASS`'s `LET` holds `PICK`'s result under its own `Item`.
    let chained = "\
EXPR FOR ALL #[Mid] #(MID z :Mid AS m :(Boxed WITH {Sample = Mid})) -> (Boxed WITH {Sample = Mid}) = #(
  PICK z AS m
)
";
    read_at_the_load(
        &format!("{PICK}{chained}"),
        &[("MID 5 AS ints", "number")],
        false,
    );
    let passing = format!(
        "{SHOW_BOX}{SHOW_ANY}{HANDED}{PICK}EXPR FOR ALL #[Item] \
         #(PASS y :Item AS m :(Boxed WITH {{Sample = Item}})) -> Str = #(\n  \
         LET result = (PICK y AS m)\n  SHOW (result.sample)\n)\n"
    );
    let run = answered(&format!(
        "{passing}PRINT (PASS 5 AS ints)\nPRINT (PASS \"a\" AS strs)"
    ));
    assert_eq!(run.printed, "number\nstring");
    assert!(
        run.selected_at_the_load("SHOW (result.sample)"),
        "{:?}",
        run.dispatched
    );
}

#[test]
fn a_member_of_a_functor_selected_by_a_for_all_name_written_inline_is_answered_at_the_load() {
    read_at_the_load(PICK, &PICKED, true);
}

#[test]
fn a_recursion_whose_result_waits_on_itself_is_answered_at_the_load_within_its_bound() {
    read_at_the_load(SPIN, &SPUN, false);
}

#[test]
fn a_result_bound_at_a_callee_s_holder_is_answered_at_the_load() {
    // `MID`'s result is selected over `first`, a holder of its own: the load reaches `LET first`'s
    // instance from `MID`'s entry, and takes `MID`'s result there.
    let mid = "\
EXPR FOR ALL #[Mid] #(MID z :Mid AS m :(Boxed WITH {Sample = Mid})) -> (Boxed WITH {Sample = Mid}) = #(
  LET first = (HAND z AS m)
  HAND (first.sample) AS first
)
";
    read_at_the_load(
        mid,
        &[("MID 5 AS ints", "number"), ("MID \"a\" AS strs", "string")],
        false,
    );
}

#[test]
fn a_recursion_whose_result_waits_on_itself_written_inline_is_answered_at_the_load() {
    read_at_the_load(SPIN, &SPUN, true);
}

#[test]
fn a_refusal_at_each_bind_site_names_its_own_site() {
    // `x` is a list of numbers the load knows, which two overloads of `SHOW` take and neither
    // ranks first, so `REPORT`'s entry refuses `SHOW x` at the load; `built`'s module holds a list
    // where `Holds` declares a string, so `EVAL` refuses it as the run binds it.
    let report = "\
SIG Holds = #[(VAL sample :Str)]
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #(\"other\")
EXPR #(SHOW l :(LIST OF :(Number | Str))) -> Str = #(\"strings\")
EXPR #(SHOW l :(LIST OF :(Number | Bool))) -> Str = #(\"bools\")
EXPR FOR ALL #[Elem] #(REPORT x :Elem code :Code) -> Str = #(
  LET first = (SHOW x)
  LET built = (EVAL code -> Holds)
  SHOW (built.sample)
)
PRINT (REPORT 5 #(MODULE made = (LET sample = \"hi\")))
";
    let at_entry = super::run(&format!(
        "{report}PRINT (REPORT (EVAL #([1]) -> :(LIST OF Number)) #(MODULE made = (LET sample = \"hi\")))"
    ));
    assert!(
        at_entry.starts_with("load: <test>:8:15: ambiguous call of `SHOW _`"),
        "{at_entry}"
    );
    let at_built = super::run(&format!(
        "{report}PRINT (REPORT 5 #(MODULE made = (LET sample = [1])))"
    ));
    assert!(
        at_built.starts_with("string\nerror: <test>:13:18: this `EVAL`'s code returns SIG"),
        "{at_built}"
    );
}

#[test]
fn a_loop_alternating_its_module_binder_holds_one_instance_per_carrier() {
    // Each hop of `WALK` swaps its two modules, and `TELL m.held` reads only the type `m` carries:
    // two modules of one carried type share one instance at `WALK`'s entry, and of two carried
    // types hold two, however long the loop runs.
    let walk = |second: &str, depth: u32| {
        let mut source = String::from(
            "\
SIG Hold FOR ALL #[Elt] = #[(VAL held :Elt)]
MODULE ints = (LET held = 1)
MODULE more = (LET held = 2)
MODULE strs = (LET held = \"a\")
NEWTYPE Chain = :{next :(Chain | Null)}
EXPR #(TELL x :Number) -> Str = #(\"num\")
EXPR #(TELL x :Str) -> Str = #(\"str\")
EXPR FOR ALL #[Other] #(TELL x :Other) -> Str = #(\"other\")
EXPR #(WALK m :Hold other :Hold link :Chain) -> Number = #(
  LET told = (TELL m.held)
  MATCH link.next WITH #{Chain: (WALK other m it), Null: (WALK other m it)}
)
EXPR #(WALK m :Hold other :Hold end :Null) -> Number = #(7)
LET c0 = null
",
        );
        for at in 1..=depth {
            source.push_str(&format!("LET c{at} = (Chain {{next = c{}}})\n", at - 1));
        }
        source.push_str(&format!("PRINT (WALK ints {second} c{depth})"));
        source
    };
    for (second, instances) in [("more", 1), ("strs", 2)] {
        let runs = [4, 8].map(|depth| {
            let (printed, held, runs) = instanced(&walk(second, depth));
            assert_eq!(printed, "7");
            assert_eq!(distinct(&held), [(instances, depth as usize)], "{second}");
            runs
        });
        assert_eq!(
            runs[0], runs[1],
            "{second}: later hops find their instances filed"
        );
    }
}

#[test]
fn a_recursion_over_a_declared_recursive_type_holds_one_instance_at_every_depth() {
    // Each call binds `Item` to `Chain`, which the text declares over itself: the end the first
    // call takes and each link built over it are one type, so one instance serves every depth.
    let deepen = |depth: u32| {
        format!(
            "\
UNION Chain = #{{Link: :{{next :Chain}}, End: Null}}
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW c :Chain) -> Str = #(\"chain\")
EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #(\"other\")
EXPR FOR ALL #[Item] #(DEEPEN y :Item n :Number) -> Str = #(
  LET shown = (SHOW y)
  MATCH n WITH #{{
    0: (shown),
    Number: (MATCH y WITH #{{Chain: (DEEPEN (Chain.Link {{next = it}}) (n - 1)), _: (\"none\")}})
  }}
)
PRINT (DEEPEN (Chain.End null) {depth})"
        )
    };
    for depth in [4, 8] {
        let (printed, held, _) = instanced(&deepen(depth));
        assert_eq!(printed, "chain");
        assert_eq!(distinct(&held), [(1, depth as usize + 1)], "{depth}");
    }
}

/// `printed` with every position the text writes at taken out: two spellings of one program
/// write their refusals at different lines.
fn unplaced(printed: &str) -> String {
    let mut out = String::new();
    let mut rest = printed;
    while let Some(at) = rest.find("<test>:") {
        out.push_str(&rest[..at + "<test>".len()]);
        rest = &rest[at + "<test>:".len()..];
        rest = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == ':');
    }
    out.push_str(rest);
    out
}

/// The load's refusal of `source`, its positions taken out ([`unplaced`]), where it refuses it.
pub(super) fn load_refusal(source: &str) -> Option<String> {
    CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
        .err()
        .map(|refused| unplaced(&format!("{refused:?}")))
}

/// `held`, a program whose holders are `LET` binders, and `inline`, the same program with each
/// written in place: they print alike, refuse alike but for where each is written, leave as many
/// calls to the run, and make as many instances through as many answer runs. A `LET` in a `MODULE`
/// body makes its holder a member, which the body's answers read, so there the answer runs may
/// differ. Both load.
pub(super) fn spelled_alike(held: &str, inline: &str) {
    let (held_run, inline_run) = printed_alike(held, inline);
    if !held.contains("MODULE pair OVER") {
        assert_eq!(inline_run.runs, held_run.runs, "{inline}");
    }
}

/// [`spelled_alike`] but for how many answer runs each makes: a holder binding a module that a
/// call built over another holder's member may answer again what its spelling in place shares.
pub(super) fn printed_alike(held: &str, inline: &str) -> (Answered, Answered) {
    for source in [held, inline] {
        assert_eq!(load_refusal(source), None, "{source}");
    }
    let (held_run, inline_run) = (answered(held), answered(inline));
    assert_eq!(
        unplaced(&inline_run.printed),
        unplaced(&held_run.printed),
        "{inline}"
    );
    let unselected = |run: &Answered| {
        (run.dispatched.iter())
            .filter(|(_, selected)| !selected)
            .count()
    };
    assert_eq!(
        unselected(&inline_run),
        unselected(&held_run),
        "{inline}: {:?}\n{held}: {:?}",
        inline_run.dispatched,
        held_run.dispatched
    );
    assert_eq!(inline_run.held.len(), held_run.held.len(), "{inline}");
    (held_run, inline_run)
}

/// The load refuses `held` and `inline`, its spelling in place, in the same words.
pub(super) fn refused_alike(held: &str, inline: &str) {
    let refused = load_refusal(held);
    assert!(refused.is_some(), "{held}");
    assert_eq!(load_refusal(inline), refused, "{inline}");
}

/// That `inline`, a program writing parts in place, lays the binding graph its `LET` spelling
/// `held` lays, up to where each is written: as many names of each kind, questions of each rule
/// reading as many names, edges mapping as many names, and nodes. Both load.
pub(super) fn laid_alike(held: &str, inline: &str) {
    assert_eq!(laid_shape(inline), laid_shape(held), "{inline}");
}

/// The binding graph `source` lays, its addresses aside: each name's kind, each question's rule
/// beside how many names it reads, each edge's mapping width, each sorted, and its node count.
#[allow(clippy::type_complexity)]
fn laid_shape(source: &str) -> (Vec<String>, Vec<(String, usize)>, Vec<usize>, usize) {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    substrate.with(|running| {
        let laid = running.binding_graph();
        let (graph, facts) = (&laid.graph, laid.facts);
        let mut names: Vec<_> = (facts.names.iter())
            .map(|name| format!("{:?}", name.kind))
            .collect();
        let mut questions: Vec<_> = (graph.questions().iter().enumerate())
            .map(|(at, question)| {
                let rule = match facts.questions[at] {
                    GraphQuestion::Site { question, .. } => format!("{:?}", question.rule()),
                    GraphQuestion::Decides { .. } => "Decides".to_string(),
                };
                (rule, question.reads().len())
            })
            .collect();
        let mut edges: Vec<_> = (graph.edges().iter())
            .map(|edge| edge.mapping().len())
            .collect();
        names.sort();
        questions.sort();
        edges.sort();
        (names, questions, edges, graph.nodes().len())
    })
}

/// Three overloads of `BOTH` over a `Number` and a `Str`, and the generic `TRIM`, which prints.
pub(super) const BOTHS: &str = "\
EXPR #(BOTH a :Number b :Number) -> Str = #(\"two numbers\")
EXPR #(BOTH a :Number b :Str) -> Str = #(\"number, string\")
EXPR #(BOTH a :Str b :Number) -> Str = #(\"string, number\")
EXPR FOR ALL #[Elem] #(TRIM x :Elem) -> Elem = #(
  PRINT \"trimming\"
  x
)
";

/// `PING` and `PONG`, each a module-valued recursion through the other ending at `BOX`.
const PING_PONG: &str = "\
EXPR FOR ALL #[Elem] #(PING x :Elem n :Number) -> Boxed = #(
  MATCH n WITH #{0: (BOX x), Number: (PONG x (n - 1))}
)
EXPR FOR ALL #[Elem] #(PONG x :Elem n :Number) -> Boxed = #(
  MATCH n WITH #{0: (BOX x), Number: (PING x (n - 1))}
)
";

#[test]
fn two_holders_of_one_unit_read_by_one_question_refuse_at_the_load_alike_spelled_held_or_inline() {
    // `BOTH`'s question reads both holders, each an `EVAL` typed at a string: the load refuses it
    // at `BOTH`, whether the holders are held by `LET` or written in place.
    let call =
        "PRINT (USE #(MODULE made = (LET sample = \"yo\")) #(MODULE made = (LET sample = \"hi\")))";
    let held = format!(
        "{SHOW_BOX}{BOTHS}EXPR #(USE left :Code right :Code) -> Str = #(
  PRINT \"start\"
  LET first = (EVAL left -> (Boxed WITH {{Sample = Str}}))
  LET second = (EVAL right -> (Boxed WITH {{Sample = Str}}))
  BOTH (first.sample) (TRIM (second.sample))
)
{call}"
    );
    let inline = format!(
        "{SHOW_BOX}{BOTHS}EXPR #(USE left :Code right :Code) -> Str = #(
  PRINT \"start\"
  BOTH ((EVAL left -> (Boxed WITH {{Sample = Str}})).sample) \
(TRIM ((EVAL right -> (Boxed WITH {{Sample = Str}})).sample))
)
{call}"
    );
    let (held_refused, inline_refused) = (refused(&held), refused(&inline));
    assert!(
        inline_refused.contains("no overload of `BOTH _ _` admits"),
        "{inline_refused}"
    );
    assert_eq!(unplaced(&inline_refused), unplaced(&held_refused));
}

#[test]
fn a_holder_at_a_union_of_module_types_answers_as_its_let_spelling() {
    // A holder whose static type is a union of signature applications, then of names each
    // bounded by a signature: each is a module type, so the holder is laid as its spelling in
    // place is.
    let applications = "SIG Holds FOR ALL #[Zero] = #[(VAL zero :Zero)]
EXPR #(MK x :Number) -> (Holds WITH {Zero = Number}) = #(
  MODULE b OVER #[x] = (LET zero = x)
  b
)
EXPR #(MK x :Str) -> (Holds WITH {Zero = Str}) = #(
  MODULE b OVER #[x] = (LET zero = x)
  b
)
EXPR FOR ALL #[Other] #(MK x :Other) -> (Holds WITH {Zero = Other}) = #(
  MODULE b OVER #[x] = (LET zero = x)
  b
)
";
    let inline = format!(
        "{applications}EXPR FOR ALL #[Elt] #(USE x :Elt) -> Str = #(
  PRINT (MK x).zero
)
PRINT (USE 1)"
    );
    assert!(
        !answered(&inline).held.is_empty(),
        "the call is held in place"
    );
    spelled_alike(
        &format!(
            "{applications}EXPR FOR ALL #[Elt] #(USE x :Elt) -> Str = #(
  LET h = (MK x)
  PRINT h.zero
)
PRINT (USE 1)"
        ),
        &inline,
    );
    let bounded = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
NEWTYPE Link = :{next :(Link | Null)}
LET chain = (Link {next = null})
EXPR #(MAKE m :Counter link :Link) -> Counter = #(
  MATCH link.next WITH #{Link: (MAKE m it), Null: (MAKE m it)}
)
EXPR #(MAKE m :Counter end :Null) -> Counter = #(m)
";
    let inline = format!(
        "{bounded}EXPR #(USE n :Number) -> Str = #(
  PRINT (MAKE ints chain).zero
)
PRINT (USE 1)"
    );
    assert!(
        !answered(&inline).held.is_empty(),
        "the call is held in place"
    );
    spelled_alike(
        &format!(
            "{bounded}EXPR #(USE n :Number) -> Str = #(
  LET r = (MAKE ints chain)
  PRINT r.zero
)
PRINT (USE 1)"
        ),
        &inline,
    );
}

#[test]
fn holders_written_in_place_answer_as_their_let_spellings_do() {
    let numbers =
        "PRINT (USE #(MODULE made = (LET sample = 1)) #(MODULE made = (LET sample = \"hi\")))
PRINT (USE #(MODULE made = (LET sample = 2)) #(MODULE made = (LET sample = \"yo\")))";
    let pick = format!(
        "{SHOW_BOX}{SHOW_ANY}EXPR FOR ALL #[Elem] #(PICK x :Elem) -> \
         (Boxed WITH {{Sample = Elem}}) = #(\n  \
         MODULE made OVER #[x] = (LET sample = x)\n)\n{BOTHS}"
    );
    let wrap = "EXPR FOR ALL #[Elem] #(WRAP m :(Boxed WITH {Sample = Elem})) -> \
(Boxed WITH {Sample = Elem}) = #(
  MODULE outer OVER #[m] = (LET sample = (m.sample))
)
";
    let pairs = [
        // Two holders of one unit, each read by one question both read.
        (
            format!(
                "{SHOW_BOX}{BOTHS}EXPR #(USE left :Code right :Code) -> Str = #(
  PRINT \"start\"
  LET first = (EVAL left -> (Boxed WITH {{Sample = Number}}))
  LET second = (EVAL right -> (Boxed WITH {{Sample = Str}}))
  BOTH (first.sample) (second.sample)
)
{numbers}"
            ),
            format!(
                "{SHOW_BOX}{BOTHS}EXPR #(USE left :Code right :Code) -> Str = #(
  PRINT \"start\"
  BOTH ((EVAL left -> (Boxed WITH {{Sample = Number}})).sample) \
((EVAL right -> (Boxed WITH {{Sample = Str}})).sample)
)
{numbers}"
            ),
        ),
        // A holder inside another's call.
        (
            format!(
                "{pick}EXPR #(USE) -> Str = #(
  LET inner = (PICK 5)
  LET outer = (PICK (SHOW (inner.sample)))
  SHOW (outer.sample)
)
PRINT (USE)"
            ),
            format!(
                "{pick}EXPR #(USE) -> Str = #(
  SHOW ((PICK (SHOW ((PICK 5).sample))).sample)
)
PRINT (USE)"
            ),
        ),
        // A unit's value written over a holder, the text typing it and the run.
        (
            format!(
                "{pick}EXPR #(USE code :Code AS Ty :Type) -> Str = #(
  LET built = (PICK (EVAL code -> Ty))
  LET shown = (TRIM (built.sample))
  SHOW shown
)
PRINT (USE #(5) AS Number)"
            ),
            format!(
                "{pick}EXPR #(USE code :Code AS Ty :Type) -> Str = #(
  LET shown = (TRIM ((PICK (EVAL code -> Ty)).sample))
  SHOW shown
)
PRINT (USE #(5) AS Number)"
            ),
        ),
        // A functor applied to a functor's result.
        (
            format!(
                "{pick}{wrap}EXPR #(USE code :Code AS Ty :Type) -> Str = #(
  LET built = (PICK (EVAL code -> Ty))
  LET wrapped = (WRAP built)
  SHOW (wrapped.sample)
)
PRINT (USE #(5) AS Number)
PRINT (USE #(\"a\") AS Str)"
            ),
            format!(
                "{pick}{wrap}EXPR #(USE code :Code AS Ty :Type) -> Str = #(
  SHOW ((WRAP (PICK (EVAL code -> Ty))).sample)
)
PRINT (USE #(5) AS Number)
PRINT (USE #(\"a\") AS Str)"
            ),
        ),
        // Two results of a mutual recursion, the text typing them and the run.
        (
            format!(
                "{SHOW_BOX}{BOX_ANY}{BOTHS}{BOTH_ANY}{PING_PONG}EXPR #(USE) -> Str = #(
  LET first = (PING 5 3)
  LET second = (PONG \"a\" 2)
  BOTH (first.sample) (second.sample)
)
PRINT (USE)"
            ),
            format!(
                "{SHOW_BOX}{BOX_ANY}{BOTHS}{BOTH_ANY}{PING_PONG}EXPR #(USE) -> Str = #(
  BOTH ((PING 5 3).sample) ((PONG \"a\" 2).sample)
)
PRINT (USE)"
            ),
        ),
        (
            format!(
                "{SHOW_BOX}{BOX_ANY}{BOTHS}{BOTH_ANY}{PING_PONG}EXPR #(USE left :Code AS Lt :Type right :Code AS Rt :Type) -> Str = #(
  LET first = (PING (EVAL left -> Lt) 3)
  LET second = (PONG (EVAL right -> Rt) 2)
  BOTH (first.sample) (second.sample)
)
PRINT (USE #(5) AS Number #(\"a\") AS Str)"
            ),
            format!(
                "{SHOW_BOX}{BOX_ANY}{BOTHS}{BOTH_ANY}{PING_PONG}EXPR #(USE left :Code AS Lt :Type right :Code AS Rt :Type) -> Str = #(
  BOTH ((PING (EVAL left -> Lt) 3).sample) ((PONG (EVAL right -> Rt) 2).sample)
)
PRINT (USE #(5) AS Number #(\"a\") AS Str)"
            ),
        ),
        // A holder passed on as an argument, and at the top level.
        (
            format!(
                "{pick}EXPR #(TELL m :Module) -> Str = #(\n  SHOW (m.sample)\n)
EXPR #(USE) -> Str = #(\n  LET built = (PICK 5)\n  TELL built\n)\nPRINT (USE)"
            ),
            format!(
                "{pick}EXPR #(TELL m :Module) -> Str = #(\n  SHOW (m.sample)\n)
EXPR #(USE) -> Str = #(\n  TELL (PICK 5)\n)\nPRINT (USE)"
            ),
        ),
        (
            format!("{pick}LET built = (PICK 5)\nPRINT (SHOW (built.sample))"),
            format!("{pick}PRINT (SHOW ((PICK 5).sample))"),
        ),
    ];
    let arm = format!(
        "{pick}EXPR #(USE n :Number) -> Str = #(
  MATCH n WITH #{{0: (SHOW ((PICK 5).sample)), Number: (\"other\")}}
)
PRINT (USE 0)"
    );
    for (held, inline) in &pairs {
        spelled_alike(held, inline);
    }
    // A holder in an arm, which no `LET` spells, binds in the unit of its encloser running it.
    for inline in (pairs.iter().map(|(_, inline)| inline)).chain([&arm]) {
        let run = answered(inline);
        assert!(
            (run.dispatched.iter()).all(|(_, selected)| *selected),
            "{inline}: {:?}",
            run.dispatched
        );
    }
    assert_eq!(answered(&arm).printed, "number");
}

/// `KEEP box.p` binds `KEEP`'s `Elt` to `Any` whatever `box.p` carries, so a `Number` and a `Str`
/// make one instance.
#[test]
fn an_opaque_argument_over_any_carried_type_makes_one_instance() {
    let source = "\
EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> Elt = #(x)
EXPR #(RELAY box :{p :Any}) -> Str = #(
  PRINT (KEEP box.p)
)
PRINT (RELAY {p = 1})
PRINT (RELAY {p = \"s\"})";
    let (printed, held, _) = instanced(source);
    assert_eq!(printed, "1\n1\ns\ns");
    assert_eq!(
        distinct(&held),
        [(1, 2)],
        "one instance, reached by both calls"
    );
}

/// Each name a question of `source`'s binding graph asks over, of every rule.
fn names_asked(source: &str) -> Vec<String> {
    (SiteRule::ALL.iter())
        .flat_map(|rule| questions_reading(source, &format!("{rule:?}")))
        .flatten()
        .collect()
}

/// The binding graph lays no question over the type an opaque value carries: the load holds it at
/// `Any`, so no question reads a name for what `box.p` carries, through `KEEP` or `TELL`. What
/// `TELL`'s own `x` carries is a name its question reads.
#[test]
fn no_question_reads_the_type_an_opaque_value_carries() {
    let keep = "\
EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> Elt = #(x)
EXPR #(RELAY box :{p :Any}) -> Str = #(
  PRINT (KEEP box.p)
)
PRINT (RELAY {p = 1})";
    let show = "\
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #(\"any\")
EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Str = #(SHOW x)
EXPR #(RELAY box :{p :Any}) -> Str = #(TELL box.p)
PRINT (RELAY {p = 1})";
    for source in [keep, show] {
        let carried: Vec<String> = (names_asked(source).into_iter())
            .filter(|name| name.ends_with("Carried") && name != "x Carried")
            .collect();
        assert_eq!(carried, Vec::<String>::new(), "in\n{source}");
    }
}

/// The program's graph owns nothing: laid in the bump beside the load's instances, it is released
/// whole with them, and dropping it runs nothing.
#[test]
fn the_program_graph_carries_no_drop_glue() {
    assert!(!std::mem::needs_drop::<Graph<'static, GraphKept>>());
}

/// Two parameters at one `FOR ALL` name carry two names, each a name the use reads beside `Elt`,
/// and a binding of `Elt` to `Number` makes both `Number`.
#[test]
fn two_parameters_at_one_name_carry_two_names() {
    let source = "EXPR #(TAKE a :Number AND b :Number) -> Str = #(\"numbers\")\n\
                  EXPR #(TAKE a :Str AND b :Str) -> Str = #(\"strings\")\n\
                  EXPR FOR ALL #[Tee] #(TAKE a :Tee AND b :Tee) -> Str = #(\"others\")\n\
                  EXPR FOR ALL #[Elt] #(SAME x :Elt AS y :Elt) -> Str = #(TAKE x AND y)\n\
                  PRINT (SAME 1 AS 2)\nPRINT (SAME \"a\" AS \"b\")";
    assert_eq!(super::run(source), "numbers\nstrings");
    let read = ["Elt Type", "x Carried", "y Carried"].map(String::from);
    assert_eq!(questions_reading(source, "Selection"), [read]);
}

/// A union parameter is read at its declared union in every call, though a `FOR ALL` name in the
/// same use leaves the use to a binding: the overload taking the whole union runs whichever member
/// a call passes, whether the load knows the member or only the run does.
///
/// ```koan
/// EXPR #(TAKE a :Number AND b :Number) -> Str = #("numbers")
/// EXPR FOR ALL #[Oth] #(TAKE a :(Number | Str) AND b :Oth) -> Str = #("either")
/// EXPR FOR ALL #[Elt] #(SHOW x :(Number | Str) AND y :Elt WHEN n :Number) -> Str = #(
///   MATCH n WITH #{0: ("skipped"), Number: (TAKE x AND y)}
/// )
/// PRINT (SHOW 1 AND 2 WHEN 1)
/// PRINT (SHOW "a" AND 2 WHEN 0)
/// ```
#[test]
fn a_union_parameter_is_read_at_its_declared_union_in_every_call() {
    let show = "EXPR #(TAKE a :Number AND b :Number) -> Str = #(\"numbers\")\n\
                EXPR FOR ALL #[Oth] #(TAKE a :(Number | Str) AND b :Oth) -> Str = #(\"either\")\n\
                EXPR FOR ALL #[Elt] #(SHOW x :(Number | Str) AND y :Elt WHEN n :Number) -> Str = #(\n  \
                MATCH n WITH #{0: (\"skipped\"), Number: (TAKE x AND y)}\n)\n";
    let known = format!("{show}PRINT (SHOW 1 AND 2 WHEN 1)\nPRINT (SHOW \"a\" AND 2 WHEN 0)");
    assert_eq!(super::run(&known), "either\nskipped");
    let read = ["Elt Type", "x Carried", "y Carried"].map(String::from);
    assert_eq!(questions_reading(&known, "Selection"), [read]);
    let element = format!(
        "{show}LET xs :(LIST OF :(Number | Str)) = [1 \"a\"]\n\
         PRINT (MATCH (xs 1) UNDER Result WITH #{{Ok: (SHOW it AND 2 WHEN 0), _: (\"none\")}})"
    );
    assert_eq!(super::run(&element), "skipped");
    // Nor does a member a call passes settle a use no one overload takes the whole union at.
    let instance = "EXPR #(APPLY f :(FN :{n :Number} -> Number) TO x :Number AND z :Number) -> Str = #(\"number\")\n\
                    EXPR #(APPLY f :(FN :{n :Str} -> Str) TO x :Str AND z :Number) -> Str = #(\"string\")\n\
                    LET pick = (FN FOR ALL #[Que] :{n :Que} -> Que = #(n))\n\
                    EXPR FOR ALL #[Elt] #(BOTH a :(Number | Str) AND e :Elt) -> Str = #(APPLY pick TO a AND e)\n\
                    PRINT (BOTH 1 AND 2)";
    let refused = super::run(instance);
    assert!(
        refused.starts_with("load: ")
            && refused.contains("no overload of `APPLY _ TO _ AND _` admits these arguments"),
        "{refused}"
    );
}
