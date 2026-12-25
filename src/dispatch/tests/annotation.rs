//! `LET <name> <type> = <value>`: a value binder held to the type it states, as `:!` holds its
//! operand — refused at load where the two can never meet, settled where the value always
//! satisfies it, and refused where it may not.

use crate::type_lattice::display_name;

use super::run;
use super::statics::{interval, loaded, slot, top, using_block};
use crate::memory::Bump;
use crate::values::tests::reading;

#[test]
fn an_annotated_binder_holds_its_value_at_its_type() {
    assert_eq!(run("LET n :Number = 1\nPRINT n"), "1");
    let which = "EXPR #(WHICH x :(LIST OF Number)) -> Str = #(\"numbers\")\n\
                 EXPR FOR ALL #[Elt] #(WHICH x :Elt) -> Str = #(\"any\")\n\
                 LET xs :(LIST OF Any) = [1]\n";
    assert_eq!(top(which, "xs"), ":(LIST OF Any)");
    assert_eq!(
        run(&format!("{which}PRINT (WHICH xs)")),
        "any",
        "the value is retyped to its annotation"
    );
}

#[test]
fn an_annotation_its_value_can_never_satisfy_refuses_the_load() {
    assert_eq!(
        run("LET s :Number = \"a\""),
        "load: <test>:1:1: this value is Str, which can never satisfy its annotation Number"
    );
}

#[test]
fn an_annotation_the_load_settles_is_not_checked_at_run() {
    loaded("LET n :Number = 1", |program| {
        let shape = program.shape();
        let annotation = shape
            .annotation(slot(program, shape, "n"))
            .expect("`n` is annotated");
        assert!(program.facts().settled(shape, shape.site(annotation)));
    });
}

#[test]
fn an_annotation_the_value_s_lower_end_lies_outside_refuses_the_load() {
    assert_eq!(
        run("LET r = ({v = 1} :! :{v :Any})\nLET n :{v :Number} = r"),
        "load: <test>:2:1: this value is at least :{v :Null}, which can never satisfy its \
         annotation :{v :Number}"
    );
}

#[test]
fn an_annotation_the_value_may_miss_refuses_the_load() {
    assert_eq!(
        run(
            "LET r = ({v = {v = \"s\"}} :! :{v :(:{v :Number} | :{v :Str})})\n\
             LET n :{v :Number} = r.v\nPRINT \"bound\""
        ),
        "load: <test>:2:1: this value is :(:{v :Number} | :{v :Str}), which may not satisfy its \
         annotation :{v :Number}"
    );
}

#[test]
fn an_annotated_function_recurses_through_its_own_name() {
    let source = "NEWTYPE Link = :{next :(Link | Null)}\n\
                  EXPR #(NEXT l :(Link | Null) WITH f :(FN :{l :(Link | Null)} -> Str)) -> Str = \
                  #(MATCH l WITH #{Link: (f {l = it.next}), null: (\"done\")})\n\
                  LET walk :(FN :{l :(Link | Null)} -> Str) = \
                  (FN :{l :(Link | Null)} -> Str = #(NEXT l WITH walk))\n\
                  PRINT (walk {l = (Link {next = (Link {next = null})})})";
    assert_eq!(run(source), "done");
    assert_eq!(top(source, "walk"), ":(FN :{l :(Link | Null)} -> Str)");
}

#[test]
fn a_using_over_an_annotated_binder_surfaces_its_annotation_s_names() {
    let source = "SIG Boxes = #[(EXPR FOR ALL #[Elt] #(BOX _ :Elt) -> :(LIST OF Elt))]\n\
                  SIG Counted = #[(EXPR FOR ALL #[Elt] #(BOX _ :Elt) -> :(LIST OF Elt)) \
                  (VAL count :Number)]\n\
                  EXPR #(OPEN m :Counted) -> :(LIST OF Number) = #(\n  \
                  LET held :Boxes = m\n  \
                  USING held SCOPE (LET a = (BOX 1))\n\
                  )";
    using_block(source, |program, block| {
        let typed = interval(program, block, "a");
        let bump = Bump::new();
        let types = reading(program.tiers(), &bump);
        let rendered = display_name(typed.upper, &types, program.symbols());
        assert_eq!(rendered.to_string(), ":(LIST OF Number)");
    });
}

/// An annotated member of a cyclic component is born at its annotation, so a fellow's mention
/// through a knot edge sees what the member's slot holds, as the load types it.
#[test]
fn an_annotated_data_member_of_a_cycle_is_born_at_its_annotation() {
    let cycle = |body: &str| {
        format!(
            "LET r :{{x :Number}} = {{x = 1, f = g}}\n\
             LET g = (FN :{{}} -> :{{x :Number}} = #({body}))\n\
             LET out = (g {{}})\n\
             PRINT out"
        )
    };
    assert_eq!(run(&cycle("r")), "{x = 1}");
    assert_eq!(
        run(&cycle("ATTR r f")),
        "load: <test>:2:36: :{x :Number} has no field f",
        "a hidden field refuses the load inside a cycle as at the top level"
    );
}

/// A member whose value may miss its annotation is refused at its slot, as at the top level, rather
/// than by the tie.
#[test]
fn an_annotated_data_member_of_a_cycle_that_may_miss_refuses_the_load() {
    let source = "LET z = ({v = 1} :! :{v :(Number | Str)})\n\
                  LET r :{x :Str} = {x = z.v, f = g}\n\
                  LET g = (FN :{} -> :{x :Str} = #(r))\n\
                  PRINT \"tied\"";
    assert_eq!(
        run(source),
        "load: <test>:2:1: this value is :{x :(Number | Str) f :(FN :{} -> :{x :Str})}, which may \
         not satisfy its annotation :{x :Str}"
    );
}
