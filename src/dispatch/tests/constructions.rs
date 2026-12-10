//! A construction's static type: a newtype's, a family's, and a union variant's through the path
//! that reaches it.

use super::run;
use super::statics::{ends, interval, loaded, slot};

const MAYBE: &str = "UNION Maybe = #{Some: Number, None: Null}";
const OPTION: &str = "UNION (Elem -> Option) = #{Some: Elem, None: Null}";
const TREE: &str = "UNION (Elem -> Tree) = #{Leaf: Null, Node: :{value :Elem, left :(Elem -> Tree), right :(Elem -> Tree)}}";
const SHAPE: &str = "UNION Shape = #{Sized: Maybe, Flat: Null}";

/// The static type of the top-level binder `v` of `source`, rendered as its two ends.
fn constructed(source: &str) -> String {
    loaded(source, |program| {
        ends(program, interval(program, program.shape(), "v"))
    })
}

#[test]
fn a_construction_through_a_union_lies_between_its_variant_and_the_union() {
    for (body, expected) in [
        ("LET v = (Maybe.Some 3)", "[Some, :(None | Some)]"),
        ("LET v = (:(Maybe.Some) 3)", "[Some, :(None | Some)]"),
        (
            "LET Alias = Maybe\nLET v = (Alias.Some 7)",
            "[Some, :(None | Some)]",
        ),
        ("LET v = (Maybe.Some \"s\")", "[Never, :(None | Some)]"),
    ] {
        assert_eq!(constructed(&format!("{MAYBE}\n{body}")), expected, "{body}");
    }
    assert_eq!(
        constructed("MODULE m = (UNION Mb = #{Some: Number, None: Null})\nLET v = (m.Mb.Some 3)"),
        "[Some, :(None | Some)]",
        "a module path reaches its union"
    );
}

#[test]
fn a_construction_through_no_union_is_its_variant() {
    assert_eq!(
        constructed(&format!("{MAYBE}\nLET Sm = Maybe.Some\nLET v = (Sm 3)")),
        "Some",
        "a variant alias spells no union"
    );
    assert_eq!(
        constructed("NEWTYPE Some = Number\nLET v = (Some 4)"),
        "Some"
    );
}

#[test]
fn a_family_construction_is_at_most_its_union_applied_at_the_payload() {
    assert_eq!(
        constructed(&format!("{OPTION}\nLET v = (Option.Some 3)")),
        "[:(Some {Elem = Number}), :((None {Elem = Number}) | (Some {Elem = Number}))]"
    );
    assert_eq!(
        constructed(&format!("{TREE}\nLET v = (Tree.Leaf null)")),
        "[:(Leaf {Elem = Never}), :((Leaf {Elem = Never}) | (Node {Elem = Never}))]",
        "a parameter the payload says nothing about is `Never`"
    );
}

#[test]
fn a_tag_projection_reads_through_a_variant_s_payload() {
    assert_eq!(
        constructed(&format!("{MAYBE}\n{SHAPE}\nLET v = (Shape.Sized.Some 3)")),
        "[Some, :(None | Some)]"
    );
    assert_eq!(
        constructed(&format!(
            "{MAYBE}\n{SHAPE}\nLET v = (Shape.Sized (Maybe.Some 3))"
        )),
        "[Sized, :(Flat | Sized)]"
    );
    assert_eq!(
        run(&format!("{MAYBE}\n{SHAPE}\nPRINT (Shape.Sized.Some 3)")),
        "Some(3)",
        "it builds no `Sized`"
    );
    assert_eq!(
        run(&format!(
            "{MAYBE}\n{SHAPE}\nLET t = Shape.Sized\nPRINT (ATTR t Some)"
        )),
        "Some",
        "a run-time projection reads through the payload too"
    );
}

#[test]
fn an_annotation_at_the_union_is_settled_at_load() {
    for annotation in [":Maybe", ":(Maybe | Number)"] {
        loaded(
            &format!("{MAYBE}\nLET x {annotation} = (Maybe.Some 3)"),
            |program| {
                let shape = program.shape();
                let annotation = shape
                    .annotation(slot(program, shape, "x"))
                    .expect("`x` is annotated");
                assert!(program.facts().settled(shape, shape.site(annotation)));
            },
        );
    }
}

#[test]
fn a_generic_call_binds_its_name_to_the_union_reached() {
    let what = "EXPR FOR ALL #[Un] #(WHAT x :Un) -> Str = #(PRINT Un)";
    for (call, expected) in [
        ("WHAT (Maybe.Some 3)", ":(None | Some)"),
        (
            "WHAT (Option.Some 3)",
            ":((None {Elem = Number}) | (Some {Elem = Number}))",
        ),
        (
            "WHAT (Tree.Leaf null)",
            ":((Leaf {Elem = Never}) | (Node {Elem = Never}))",
        ),
        ("LET Sm = Maybe.Some\nWHAT (Sm 3)", "Some"),
    ] {
        assert_eq!(
            run(&format!("{MAYBE}\n{OPTION}\n{TREE}\n{what}\n{call}")),
            expected,
            "{call}"
        );
    }
}

#[test]
fn the_lower_end_still_refuses_what_the_variant_never_fits() {
    assert_eq!(
        run(&format!(
            "{MAYBE}\nEXPR #(NONEONLY x :(Maybe.None)) -> Str = #(\"empty\")\n\
             PRINT (NONEONLY (Maybe.Some 1))"
        )),
        "load: <test>:3:7: no overload of `NONEONLY _` admits this argument:\n  at least Some, which \
         can never satisfy None"
    );
    assert_eq!(
        run(&format!(
            "{MAYBE}\nLET f = (FN :{{r :(Maybe.None)}} -> Str = #(\"yes\"))\n\
             PRINT (f {{r = (Maybe.Some 1)}})"
        )),
        "load: <test>:3:7: this argument is at least :{r :Some}, which can never satisfy the \
         parameters :{r :None} of :(FN :{r :None} -> Str)"
    );
    assert_eq!(
        run(&format!("{MAYBE}\nLET x :(Maybe.None) = (Maybe.Some 3)")),
        "load: <test>:2:1: this value is at least Some, which can never satisfy its annotation None"
    );
}

/// Two tagged values compare by their payloads where one's type satisfies the other's, as two
/// containers do: a declared return stamps the union's parameters on its variant without making
/// it unequal to the same construction written bare. Two heads, two unrelated applications and a
/// sealed value against its payload stay unequal.
#[test]
fn tagged_values_at_related_applications_compare_by_payload() {
    assert_eq!(
        run(
            "LET half = (FN :{n :Number} -> :(Result {Ok = Number, Error = Str}) = #(Result.Ok (n / 2)))\n\
             PRINT ((half {n = 20}) == (Result.Ok 10))"
        ),
        "true"
    );
    let option = "UNION (Elem -> Option) = #{Some: :(LIST OF Elem), None: Null}\n\
                  LET a :(Option {Elem = Number}) = (Option.Some [])\n\
                  LET b :(Option {Elem = Str}) = (Option.Some [])\n";
    assert_eq!(
        run(&format!("{option}PRINT (a == (Option.Some []))")),
        "true"
    );
    assert_eq!(run(&format!("{option}PRINT (a == b)")), "false");
    assert_eq!(
        run("NEWTYPE (Number -> Apple)\nNEWTYPE (Number -> Pear)\nPRINT ((Apple 1) == (Pear 1))"),
        "false"
    );
    assert_eq!(run("PRINT ((Result.Ok 10) == (Result.Error 10))"), "false");
    assert_eq!(
        run("SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
             MODULE ints = ((LET zero = 0))\n\
             LET v = (ints :| Counter)\n\
             PRINT (v.zero == 0)"),
        "false"
    );
}

/// A value built through a family that applies itself is held at a wider application of it, a
/// bare one among them, and the restamp ends: it compares the two applications by their arguments.
#[test]
fn a_recursive_family_is_held_at_other_arguments() {
    let chain = "UNION (Elem -> Chain) = #{End: Null, Link: :{next :(Elem -> Chain)}}\n";
    let built = "(Chain.Link {next = (Chain.End null)})";
    for (held, printed) in [
        (
            "(Chain {Elem = Number})",
            ":(Link {Elem = Number})({next = :(End {Elem = Number})(null)})",
        ),
        ("Chain", "Link({next = :(End {Elem = Any})(null)})"),
        (
            "(Chain.Link {Elem = Number})",
            ":(Link {Elem = Number})({next = :(End {Elem = Number})(null)})",
        ),
    ] {
        assert_eq!(
            run(&format!("{chain}LET c :{held} = {built}\nPRINT c")),
            printed,
            "{held}"
        );
    }
    let tree = "(Tree.Node {value = 1, left = (Tree.Leaf null), right = (Tree.Leaf null)})";
    for (held, printed) in [
        (
            "Tree",
            "Node({left = :(Leaf {Elem = Any})(null), right = :(Leaf {Elem = Any})(null), \
             value = 1})",
        ),
        (
            "(Tree {Elem = Any})",
            ":(Node {Elem = Any})({left = :(Leaf {Elem = Any})(null), \
             right = :(Leaf {Elem = Any})(null), value = 1})",
        ),
    ] {
        assert_eq!(
            run(&format!("{TREE}\nLET t :{held} = {tree}\nPRINT t")),
            printed,
            "{held}"
        );
    }
    assert_eq!(
        run(
            "UNION (Key Val -> Chain) = #{End: Null, Link: :{next :(Chain {Key = Key, Val = Val})}}\n\
             LET c :(Chain {Key = Number, Val = Str}) = (Chain.Link {next = (Chain.End null)})\n\
             PRINT c"
        ),
        ":(Link {Key = Number, Val = Str})({next = :(End {Key = Number, Val = Str})(null)})"
    );
    assert_eq!(
        run(&format!(
            "{chain}EXPR #(TAKE c :(Number -> Chain)) -> Str = #(\"took\")\n\
             PRINT (TAKE {built})\n\
             LET xs :(LIST OF (Number -> Chain)) = [{built}]\nPRINT xs"
        )),
        "took\n[:(Link {Elem = Number})({next = :(End {Elem = Number})(null)})]"
    );
    assert_eq!(
        run(
            "UNION (Elem -> Seq) = #{End: Null, Link: :{value :Elem, next :(Elem -> Seq)}}\n\
             PRINT (Seq.Link {value = \"a\", next = (Seq.Link {value = 1, next = (Seq.End null)})})"
        ),
        ":(Link {Elem = :(Number | Str)})({next = :(Link {Elem = :(Number | Str)})\
         ({next = :(End {Elem = :(Number | Str)})(null), value = 1}), value = a})"
    );
    assert_eq!(
        run(
            "UNION (Elem -> Nest) = #{End: Null, Link: :{next :((LIST OF Elem) -> Nest)}}\n\
             LET n :(Nest {Elem = Number}) = (Nest.Link {next = (Nest.End null)})\nPRINT n"
        ),
        ":(Link {Elem = Number})({next = :(End {Elem = :(LIST OF Number)})(null)})"
    );
}
