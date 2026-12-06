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

/// `Counter`, two modules carrying a number and a string, and `USE`, whose body refuses a module
/// carrying anything but a number.
const REFUSING: &str = r#"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Outer = #[(VAL inner :Counter)]
MODULE ints = ((LET zero = 0))
MODULE strs = ((LET zero = "a"))
MODULE outer = ((LET inner = strs))
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(USE m :Counter) -> Any = #(NEEDS m.zero)
EXPR #(ID m :Counter) -> Counter = #(m)
EXPR #(BOX n :Number) -> Module = #(MODULE made = (LET zero = 1))
EXPR #(BOX s :Str) -> Module = #(MODULE made = (LET zero = "hi"))
EXPR #(PICK x :Any) -> Module = #(BOX x)
PRINT "start"
"#;

/// Assert that `REFUSING` with `program` after it refuses the load in `USE`'s body, naming the
/// call `call` passing the module.
fn refuses_at(program: &str, call: &str) {
    let refusal = refused(&format!("{REFUSING}{program}"));
    assert!(
        refusal.contains("no overload of `NEEDS _` admits this argument")
            && refusal.contains(&format!("in {call} at")),
        "{refusal}\nfor\n{program}"
    );
}

#[test]
fn a_module_passed_through_an_alias_refuses_the_load() {
    refuses_at(
        "EXPR #(VIA g :Counter) -> Any = #(\n  (LET h = g)\n  (USE h)\n)\nPRINT (VIA strs)\n",
        "(USE h)",
    );
    refuses_at(
        "EXPR #(VIA g :Counter) -> Any = #(\n  (LET h :Counter = g)\n  (USE h)\n)\n\
         PRINT (VIA strs)\n",
        "(USE h)",
    );
}

#[test]
fn a_module_passed_through_a_capture_refuses_the_load_whether_or_not_the_closure_is_called() {
    refuses_at(
        "EXPR #(VIA g :Counter) -> Any = #(\n  \
         (LET f = (FN :{k :Number} -> Any = #(USE g)))\n  (f {k = 1})\n)\nPRINT (VIA strs)\n",
        "(USE g)",
    );
    refuses_at(
        "EXPR #(VIA g :Counter) -> Any = #(\n  \
         (LET f = (FN :{k :Number} -> Any = #(USE g)))\n  (5)\n)\nPRINT (VIA strs)\n",
        "(USE g)",
    );
}

#[test]
fn a_module_passed_through_a_retype_refuses_the_load() {
    refuses_at(
        "EXPR #(VIA g :Counter) -> Any = #(USE (g :! Counter))\nPRINT (VIA strs)\n",
        "(USE (g :! Counter))",
    );
    refuses_at(
        "EXPR #(VIA g :Module) -> Any = #(USE g)\nPRINT (VIA strs)\n",
        "(USE g)",
    );
}

#[test]
fn a_module_passed_through_a_member_read_or_a_surfaced_name_refuses_the_load() {
    refuses_at(
        "EXPR #(VIA o :Outer) -> Any = #(USE o.inner)\nPRINT (VIA outer)\n",
        "(USE o.inner)",
    );
    refuses_at(
        "EXPR #(VIA o :Outer) -> Any = #(USING (o :! Outer) SCOPE (USE inner))\n\
         PRINT (VIA outer)\n",
        "(USE inner)",
    );
}

#[test]
fn a_module_passed_through_a_call_that_unfolds_to_its_argument_refuses_the_load() {
    refuses_at(
        "EXPR #(VIA g :Counter) -> Any = #(\n  (LET h = (ID g))\n  (USE h)\n)\n\
         PRINT (VIA strs)\n",
        "(USE h)",
    );
}

/// A module a binding gives only its carried type — a holder's, or a parameter's declared `Any` —
/// passes that type, retyped as the run retypes it.
#[test]
fn a_module_whose_binding_gives_its_carried_type_alone_refuses_the_load() {
    refuses_at(
        "EXPR #(MID z :Any) -> Any = #(\n  (LET first = (PICK z))\n  (USE first)\n)\n\
         PRINT (MID \"a\")\n",
        "(USE first)",
    );
    refuses_at(
        "EXPR #(MID z :Any) -> Any = #(USE (PICK z))\nPRINT (MID \"a\")\n",
        "(USE (PICK z))",
    );
    refuses_at(
        "EXPR #(VIA g :Any) -> Any = #(USE g)\nPRINT (VIA strs)\n",
        "(USE g)",
    );
    refuses_at(
        "EXPR #(VIA g :Any) -> Any = #(USE (g :! Counter))\nPRINT (VIA strs)\n",
        "(USE (g :! Counter))",
    );
}

/// `CHECK`, whose selection reads its parameter's content through a view, and two modules carrying
/// a number, one sealed at `Counter`: the run finds the instance of `CHECK` the load made only
/// where both of its parameter's names are the run's.
const CHECKING: &str = r#"SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Outer = #[(VAL inner :Counter)]
MODULE ints = ((LET zero = 0))
LET fixed = (ints :| Counter)
MODULE outer = ((LET inner = ints))
MODULE sealed = ((LET inner = fixed))
EXPR FOR ALL #[Elem] #(SAME a :Elem b :Elem) -> Str = #("same")
EXPR #(CHECK m :Counter) -> Any = #(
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
        "EXPR #(VIA g :Counter) -> Any = #(\n  \
         (LET f = (FN :{k :Number} -> Any = #(CHECK g)))\n  (f {k = 1})\n)\n\
         PRINT (VIA ints)\nPRINT (VIA fixed)\n",
    );
}

#[test]
fn a_parameter_passed_bare_at_another_closed_declared_type_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA g :Module) -> Any = #(CHECK g)\nPRINT (VIA ints)\nPRINT (VIA fixed)\n",
    );
}

#[test]
fn a_retype_over_a_parameter_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA g :Counter) -> Any = #(CHECK (g :! Counter))\n\
         PRINT (VIA ints)\nPRINT (VIA fixed)\n",
    );
}

#[test]
fn a_member_read_out_of_a_parameter_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA o :Outer) -> Any = #(CHECK o.inner)\nPRINT (VIA outer)\nPRINT (VIA sealed)\n",
    );
}

#[test]
fn a_name_a_using_surfaces_from_a_parameter_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA o :Outer) -> Any = #(USING (o :! Outer) SCOPE (CHECK inner))\n\
         PRINT (VIA outer)\nPRINT (VIA sealed)\n",
    );
}

#[test]
fn a_let_bound_to_a_call_that_unfolds_to_its_argument_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA g :Counter) -> Any = #(\n  (LET h = (ID g))\n  (CHECK h)\n)\n\
         PRINT (VIA ints)\nPRINT (VIA fixed)\n",
    );
}

#[test]
fn an_alias_of_a_parameter_is_instanced_at_the_load() {
    instanced_at_the_load(
        "EXPR #(VIA g :Counter) -> Any = #(\n  (LET h = g)\n  (CHECK h)\n)\n\
         PRINT (VIA ints)\nPRINT (VIA fixed)\n",
    );
}

/// A body passing a member of its parameter back to itself, over a module nested two deep through
/// an `Any` member, builds: laying the graph refuses no recursion that grows.
#[test]
fn a_recursion_passing_a_member_of_its_parameter_to_itself_builds() {
    let source = r#"SIG Nest = #[(VAL inner :Any)]
MODULE bottom = ((LET inner = 0))
MODULE mid = ((LET inner = bottom))
MODULE top = ((LET inner = mid))
EXPR #(DIVE o :Nest n :Number) -> Any = #(
  MATCH n WITH #{0: (o.inner), Number: (DIVE o.inner (n - 1))}
)
PRINT (DIVE top 2)
"#;
    assert_eq!(answered(source).printed, "0");
}

/// A member read out of a parameter declared at a signature whose member is declared at a closed
/// signature is passed by the tree of the parameter read through the member: two terms over the
/// parameter's carried and content names.
#[test]
fn a_member_read_out_of_a_parameter_is_passed_by_its_tree() {
    let source = r#"SIG Leaf = #[(VAL inner :Any)]
SIG Nest = #[(VAL inner :Leaf)]
MODULE bottom = ((LET inner = 0))
MODULE mid = ((LET inner = bottom))
EXPR #(PEEK o :Leaf) -> Any = #(o.inner)
EXPR #(DIVE o :Nest) -> Any = #(PEEK o.inner)
PRINT (DIVE mid)
"#;
    assert_eq!(answered(source).printed, "0");
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .expect("the program loads");
    let through_inner = substrate.with(|running| {
        let symbols = running.symbols();
        (running.binding_graph().facts.terms.iter()).any(|term| match term {
            GraphTerm::Tree { tree, binders, .. } => match tree.bare() {
                Tree::Leaf(Leaf::Bound { chain: [label], .. }) => {
                    symbols.display(label.symbol()).to_string() == "inner" && binders.len() == 2
                }
                _ => false,
            },
            _ => false,
        })
    });
    assert!(through_inner, "`DIVE` passes `o` read through `inner`");
}
