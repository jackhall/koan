//! A module a call passes on through a `LET` alias, a capture, a retype, a member read or a name a
//! `USING … SCOPE` surfaces: the load reads each as the content tree its callee's parameter binds,
//! so it refuses the load where the text decides a refusal under the caller's binding, and makes
//! the callee's instance the run finds ([the binding graph's text](../../build/README.md#the-binding-graphs-text)).

use crate::build::lay::GraphTerm;
use crate::program::CellSubstrate;
use crate::scope::{Leaf, Tree};
use crate::values::BuildBudget;

use super::graphs::{answered, refused};
use super::{Koan, output};

/// `Counter`, two modules carrying a number and a string, and `USE`, whose body loads and refuses
/// a binding to a module carrying a string: two overloads of `NEEDS` admit a string and neither
/// ranks first, a tie no bound rules out.
pub(super) const REFUSING: &str = r#"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Outer = #[(VAL inner :Counter)]
MODULE ints = ((LET zero = 0))
MODULE strs = ((LET zero = "a"))
MODULE outer = ((LET inner = strs))
EXPR #(NEEDS n :(Str | Bool)) -> Number = #(1)
EXPR #(NEEDS n :(Str | Null)) -> Number = #(2)
EXPR FOR ALL #[Elt] #(NEEDS n :Elt) -> Number = #(0)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
EXPR #(ID m :Counter) -> Counter = #(m)
SIG Boxed FOR ALL #[Sample] = #[(VAL zero :Sample)]
EXPR #(BOX n :Number) -> (Boxed WITH {Sample = Number}) = #(MODULE made = (LET zero = 1))
EXPR #(BOX s :Str) -> (Boxed WITH {Sample = Str}) = #(MODULE made = (LET zero = "hi"))
EXPR #(PICK x :Str) -> (Boxed WITH {Sample = Str}) = #(BOX x)
PRINT "start"
"#;

/// Assert that `REFUSING` with `program` after it refuses the load in `USE`'s body, naming the
/// call `call` passing the module.
pub(super) fn refuses_at(program: &str, call: &str) {
    let refusal = refused(&format!("{REFUSING}{program}"));
    assert!(
        refusal.contains("ambiguous call of `NEEDS _`: 2 overloads admit (Str)")
            && refusal.contains(&format!("in {call} at")),
        "{refusal}\nfor\n{program}"
    );
}

#[test]
fn a_module_passed_through_an_alias_refuses_the_load() {
    refuses_at(
        "EXPR #(VIA g :Counter) -> Number = #(\n  (LET h = g)\n  (USE h)\n)\nPRINT (VIA strs)\n",
        "(USE h)",
    );
    refuses_at(
        "EXPR #(VIA g :Counter) -> Number = #(\n  (LET h :Counter = g)\n  (USE h)\n)\n\
         PRINT (VIA strs)\n",
        "(USE h)",
    );
}

#[test]
fn a_module_passed_through_a_capture_refuses_the_load_whether_or_not_the_closure_is_called() {
    refuses_at(
        "EXPR #(VIA g :Counter) -> Number = #(\n  \
         (LET f = (FN :{k :Number} -> Number = #(USE g)))\n  (f {k = 1})\n)\nPRINT (VIA strs)\n",
        "(USE g)",
    );
    refuses_at(
        "EXPR #(VIA g :Counter) -> Number = #(\n  \
         (LET f = (FN :{k :Number} -> Number = #(USE g)))\n  (5)\n)\nPRINT (VIA strs)\n",
        "(USE g)",
    );
}

#[test]
fn a_module_passed_through_a_retype_refuses_the_load() {
    refuses_at(
        "EXPR #(VIA g :Counter) -> Number = #(USE (g :! Counter))\nPRINT (VIA strs)\n",
        "(USE (g :! Counter))",
    );
    refuses_at(
        "EXPR #(VIA g :Module) -> Number = #(MATCH g WITH #{Counter: (USE it), _: (0)})\n\
         PRINT (VIA strs)\n",
        "(USE it)",
    );
}

#[test]
fn a_module_passed_through_a_member_read_or_a_surfaced_name_refuses_the_load() {
    refuses_at(
        "EXPR #(VIA o :Outer) -> Number = #(USE o.inner)\nPRINT (VIA outer)\n",
        "(USE o.inner)",
    );
    refuses_at(
        "EXPR #(VIA o :Outer) -> Number = #(USING (o :! Outer) SCOPE (USE inner))\n\
         PRINT (VIA outer)\n",
        "(USE inner)",
    );
}

#[test]
fn a_module_passed_through_a_call_that_unfolds_to_its_argument_refuses_the_load() {
    refuses_at(
        "EXPR #(VIA g :Counter) -> Number = #(\n  (LET h = (ID g))\n  (USE h)\n)\n\
         PRINT (VIA strs)\n",
        "(USE h)",
    );
}

/// A module a binding gives only its carried type — a holder's, or a call's declared return —
/// passes that type, retyped as the run retypes it.
#[test]
fn a_module_whose_binding_gives_its_carried_type_alone_refuses_the_load() {
    refuses_at(
        "EXPR #(MID z :Str) -> Number = #(\n  (LET first = (PICK z))\n  (USE first)\n)\n\
         PRINT (MID \"a\")\n",
        "(USE first)",
    );
    refuses_at(
        "EXPR #(MID z :Str) -> Number = #(USE (PICK z))\nPRINT (MID \"a\")\n",
        "(USE (PICK z))",
    );
}

/// A module passed through a slot typed at a `FOR ALL` name is traced as one passed through a
/// signature slot is: a module the call passes there, read whole or held to a signature, a module
/// parameter passed on into such a slot or out of one, through any number of such slots in turn,
/// to itself, and by name, each refuses the load.
#[test]
fn a_module_passed_through_a_for_all_name_refuses_the_load() {
    refuses_at(
        "EXPR FOR ALL #{Elt: Counter} #(VIA g :Elt) -> Number = #(USE g)\nPRINT (VIA strs)\n",
        "(USE g)",
    );
    refuses_at(
        "EXPR FOR ALL #{Elt: Counter} #(VIA g :Elt) -> Number = #(USE (g :! Counter))\n\
         PRINT (VIA strs)\n",
        "(USE (g :! Counter))",
    );
    refuses_at(
        "EXPR FOR ALL #{Elt: Counter} #(VIA g :Elt) -> Number = #(USE g)\n\
         EXPR #(GO c :Counter) -> Number = #(VIA c)\nPRINT (GO strs)\n",
        "(USE g)",
    );
    refuses_at(
        "EXPR FOR ALL #{Other: Counter} #(MID p :Other) -> Number = #(USE p)\n\
         EXPR #(VIA g :Counter) -> Number = #(MID g)\nPRINT (VIA strs)\n",
        "(USE p)",
    );
    let two = "EXPR FOR ALL #{Other: Counter} #(MID p :Other) -> Number = #(USE p)\n\
               EXPR FOR ALL #{Elt: Counter} #(VIA g :Elt) -> Number = #(MID g)\n";
    refuses_at(&format!("{two}PRINT (VIA strs)\n"), "(USE p)");
    refuses_at(
        &format!(
            "{two}EXPR FOR ALL #{{Third: Counter}} #(FAR q :Third) -> Number = #(VIA q)\n\
             PRINT (FAR strs)\n"
        ),
        "(USE p)",
    );
    refuses_at(
        &format!("{two}EXPR #(GO c :Counter) -> Number = #(VIA c)\nPRINT (GO strs)\n"),
        "(USE p)",
    );
    refuses_at(
        "EXPR FOR ALL #{Other: Counter} #(MID p :Other n :Number) -> Number = #(\n  \
         MATCH n WITH #{0: (USE p), Number: (MID p (n - 1))}\n)\nPRINT (MID strs 2)\n",
        "(USE p)",
    );
    refuses_at(
        "LET via = (FN FOR ALL #{Elt: Counter} :{o :Elt} -> Number = #(USE o))\n\
         PRINT (via {o = strs})\n",
        "(USE o)",
    );
}

/// A value of any other type through slots typed at `FOR ALL` names in turn binds no module names
/// there, so the use it reaches is still selected at the load.
#[test]
fn a_value_through_for_all_names_in_turn_is_selected_at_the_load() {
    let ran = answered(&format!(
        "{REFUSING}EXPR FOR ALL #[Kind] #(USE n :Kind) -> Number = #(5)\n\
         EXPR FOR ALL #[Other] #(MID p :Other) -> Number = #(USE p)\n\
         EXPR FOR ALL #[Elt] #(VIA o :Elt) -> Number = #(MID o)\nPRINT (VIA 5)\n"
    ));
    assert_eq!(ran.printed, "start\n5");
    assert!(
        ran.selected_at_the_load("USE p"),
        "the load makes `MID`'s instance"
    );
}

/// A value of any other type passes nothing through a slot typed at a `FOR ALL` name, and a
/// module passed through one runs where its callee admits it, read whole or returned.
#[test]
fn a_value_or_an_admitted_module_through_a_for_all_name_runs() {
    assert_eq!(
        super::run(
            "MODULE strs = ((LET zero = \"a\"))\n\
             EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> Elt = #(x)\n\
             PRINT (KEEP 5)\nLET kept = (KEEP strs)\nPRINT (kept.zero)\n"
        ),
        "5\na"
    );
    assert_eq!(
        super::run(&format!(
            "{REFUSING}EXPR FOR ALL #{{Elt: Counter}} #(VIA g :Elt) -> Number = #(USE g)\n\
             PRINT (VIA ints)\n"
        )),
        "start\n0"
    );
}

/// `CHECK`, whose selection reads its parameter's content through a view: one overload of `SAME`
/// takes two values of one carrier, the other any two. Of two modules carrying a number, one is
/// sealed at `Counter`: the run finds the instance of `CHECK` the load made only where both of its
/// parameter's names are the run's.
const CHECKING: &str = r#"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Outer = #[(VAL inner :Counter)]
MODULE ints = ((LET zero = 0))
LET fixed = (ints :| Counter)
MODULE outer = ((LET inner = ints))
MODULE sealed = ((LET inner = fixed))
EXPR FOR ALL #[Elem] #(SAME a :Elem b :Elem) -> Str = #("same")
EXPR FOR ALL #[Left Right] #(SAME a :Left b :Right) -> Str = #("apart")
EXPR #(CHECK m :Counter) -> Str = #(
  (LET v = (m :| Counter))
  (SAME (v.zero) (fixed.zero))
)
EXPR #(ID m :Counter) -> Counter = #(m)
"#;

/// Assert that `CHECKING` with `program` after it prints `same` twice, and that the run found
/// `CHECK`'s selection the load made.
fn instanced_at_the_load(program: &str) {
    let ran = answered(&format!("{CHECKING}{program}"));
    assert_eq!(ran.printed, "same\nsame", "{program}");
    assert!(
        ran.selected_at_the_load("SAME (v.zero) (fixed.zero)"),
        "the load makes `CHECK`'s instance:\n{program}"
    );
}

#[test]
fn a_nested_body_passing_its_encloser_s_module_parameter_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA g :Counter) -> Str = #(\n  \
         (LET f = (FN :{k :Number} -> Str = #(CHECK g)))\n  (f {k = 1})\n)\n\
         PRINT (VIA ints)\nPRINT (VIA fixed)\n",
    );
}

#[test]
fn a_parameter_passed_bare_at_another_closed_declared_type_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA g :Module) -> Str = #(MATCH g WITH #{Counter: (CHECK it), _: (\"none\")})\n\
         PRINT (VIA ints)\nPRINT (VIA fixed)\n",
    );
}

#[test]
fn a_parameter_passed_through_for_all_names_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR FOR ALL #{Elt: Counter} #(VIA g :Elt) -> Str = #(CHECK g)\n\
         PRINT (VIA ints)\nPRINT (VIA fixed)\n",
    );
    instanced_at_the_load(
        "EXPR FOR ALL #{Other: Counter} #(MID p :Other) -> Str = #(CHECK p)\n\
         EXPR FOR ALL #{Elt: Counter} #(VIA g :Elt) -> Str = #(MID g)\n\
         PRINT (VIA ints)\nPRINT (VIA fixed)\n",
    );
}

#[test]
fn a_retype_over_a_parameter_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA g :Counter) -> Str = #(CHECK (g :! Counter))\n\
         PRINT (VIA ints)\nPRINT (VIA fixed)\n",
    );
}

#[test]
fn a_member_read_out_of_a_parameter_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA o :Outer) -> Str = #(CHECK o.inner)\nPRINT (VIA outer)\nPRINT (VIA sealed)\n",
    );
}

#[test]
fn a_name_a_using_surfaces_from_a_parameter_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA o :Outer) -> Str = #(USING (o :! Outer) SCOPE (CHECK inner))\n\
         PRINT (VIA outer)\nPRINT (VIA sealed)\n",
    );
}

#[test]
fn a_let_bound_to_a_call_that_unfolds_to_its_argument_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA g :Counter) -> Str = #(\n  (LET h = (ID g))\n  (CHECK h)\n)\n\
         PRINT (VIA ints)\nPRINT (VIA fixed)\n",
    );
}

#[test]
fn an_alias_of_a_parameter_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA g :Counter) -> Str = #(\n  (LET h = g)\n  (CHECK h)\n)\n\
         PRINT (VIA ints)\nPRINT (VIA fixed)\n",
    );
}

/// A body passing a member of its parameter back to itself, over a module nested two deep through
/// an `Any` member, builds: laying the graph refuses no recursion that grows.
#[test]
fn a_recursion_passing_a_member_of_its_parameter_to_itself_builds() {
    let source = r#"SIG Nest = #[(VAL inner :(Module | Number))]
MODULE bottom = ((LET inner = 0))
MODULE mid = ((LET inner = bottom))
MODULE top = ((LET inner = mid))
EXPR #(DIVE o :Nest) -> Number = #(
  MATCH o.inner WITH #{Nest: (1 + (DIVE it)), Number: (it), _: (100)}
)
PRINT (DIVE top)
"#;
    assert_eq!(answered(source).printed, "2");
}

/// A member read out of a parameter declared at a signature whose member is declared at a closed
/// signature is passed by the tree of the parameter read through the member: two terms over the
/// parameter's carried and content names.
#[test]
fn a_member_read_out_of_a_parameter_is_passed_by_its_tree() {
    let source = r#"SIG Leaf = #[(VAL inner :(Module | Number))]
SIG Nest = #[(VAL inner :Leaf)]
MODULE bottom = ((LET inner = 0))
MODULE mid = ((LET inner = bottom))
EXPR #(PEEK o :Leaf) -> Number = #(MATCH o.inner WITH #{Number: (it), _: (1)})
EXPR #(DIVE o :Nest) -> Number = #(PEEK o.inner)
PRINT (DIVE mid)
"#;
    assert_eq!(answered(source).printed, "0");
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    let through_inner = substrate.with(|running| {
        let symbols = running.symbols();
        (running.binding_graph().facts.terms.iter()).any(|term| match term {
            GraphTerm::Tree { tree, mentions, .. } => match tree.bare() {
                Tree::Leaf(Leaf::Bound { chain: [label], .. }) => {
                    symbols.display(label.symbol()).to_string() == "inner" && mentions.len() == 2
                }
                _ => false,
            },
            _ => false,
        })
    });
    assert!(through_inner, "`DIVE` passes `o` read through `inner`");
}

/// `Counter`, two modules at it, `LOW`, whose use its module decides, and `GO`, which hands `LOW`
/// what `passed` writes over its own module.
fn viewing(passed: &str) -> String {
    format!(
        "\
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Tagged FOR ALL #[Carrier Tag] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
MODULE strs = (LET zero = \"s\")
EXPR FOR ALL #[Elem] #(SAME x :Elem y :Elem) -> Str = #(\"same\")
EXPR #(LOW m :Counter) -> Str = #(SAME m.zero m.zero)
EXPR FOR ALL #[Mark] #(TAG m :Tagged x :Mark) -> Str = #(SAME m.zero m.zero)
{passed}
PRINT (GO ints)
PRINT (GO strs)"
    )
}

#[test]
fn a_view_a_call_passes_is_the_view_the_run_builds() {
    for passed in [
        "EXPR #(GO g :Counter) -> Str = #(LOW (g :| Counter))",
        "EXPR #(GO g :Counter) -> Str = #((LET v = (g :| Counter)) (LOW v))",
        "EXPR #(GO g :Counter) -> Str = #(LOW ((g :| Counter) :| Counter))",
        "EXPR FOR ALL #[Mark] #(VIA g :Counter x :Mark) -> Str = \
         #(TAG (g :| (Tagged WITH {Tag = Mark})) x)\n\
         EXPR #(GO g :Counter) -> Str = #(VIA g 1)",
    ] {
        let shown = answered(&viewing(passed));
        assert_eq!(shown.printed, "same\nsame", "{passed}");
        assert!(
            shown.selected_at_the_load("SAME m.zero m.zero"),
            "the run finds the instance the load made: {passed}"
        );
    }
}

/// `SPIN` views its module at each turn and hands the view on.
fn spin(view: &str) -> String {
    format!(
        "\
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Tagged FOR ALL #[Carrier Tag] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
EXPR FOR ALL #[Mark] #(SPIN g :Tagged x :Mark n :Number) -> Number = #(
  MATCH n WITH #{{
    0: (0),
    Number: (SPIN (g :| {view}) x (n - 1))
  }}
)
PRINT (SPIN ints \"x\" 3)"
    )
}

/// Whether `source`'s graph maps a callee's name by a view a call passes.
fn passes_a_view(source: &str) -> bool {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    substrate.with(|running| {
        (running.binding_graph().facts.terms.iter()).any(|term| {
            matches!(term, GraphTerm::Tree { tree, .. } if matches!(tree.bare(), Tree::View { .. }))
        })
    })
}

#[test]
fn a_recursion_viewing_its_module_ends_and_passes_no_view_pinned_to_its_path() {
    let over_its_path = spin("(Tagged WITH {Tag = g.Carrier})");
    assert_eq!(answered(&over_its_path).printed, "0");
    assert!(!passes_a_view(&over_its_path));
    for view in ["Tagged", "(Tagged WITH {Tag = Mark})"] {
        let source = spin(view);
        assert_eq!(answered(&source).printed, "0", "{view}");
        assert!(passes_a_view(&source), "{view}");
    }
}
