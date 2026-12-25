//! A construction's static type: exactly what it builds — a newtype's, a family's applied at its
//! payload, a union variant's however its head is spelled.

use proptest::prelude::*;

use super::generate::{Desc, NOMINALS, value_under};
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
fn a_construction_is_exactly_what_it_builds_whatever_spells_its_head() {
    for body in [
        "LET v = (Maybe.Some 3)",
        "LET v = (:(Maybe.Some) 3)",
        "LET Alias = Maybe\nLET v = (Alias.Some 7)",
        "LET Sm = Maybe.Some\nLET v = (Sm 3)",
    ] {
        assert_eq!(constructed(&format!("{MAYBE}\n{body}")), "Some", "{body}");
    }
    assert_eq!(
        run(&format!("{MAYBE}\nLET v = (Maybe.Some \"s\")")),
        "load: <test>:2:9: Some cannot wrap Str: its representation is Number",
        "a misfit builds nothing"
    );
    assert_eq!(
        constructed("MODULE m = (UNION Mb = #{Some: Number, None: Null})\nLET v = (m.Mb.Some 3)"),
        "Some",
        "a module path"
    );
    assert_eq!(
        constructed("NEWTYPE Some = Number\nLET v = (Some 4)"),
        "Some"
    );
}

#[test]
fn a_family_construction_is_its_variant_applied_at_the_payload() {
    assert_eq!(
        constructed(&format!("{OPTION}\nLET v = (Option.Some 3)")),
        ":(Some {Elem = Number})"
    );
    assert_eq!(
        constructed(&format!("{TREE}\nLET v = (Tree.Leaf null)")),
        ":(Leaf {Elem = Never})",
        "a parameter the payload says nothing about is `Never`"
    );
}

#[test]
fn a_tag_projection_reads_through_a_variant_s_payload() {
    assert_eq!(
        constructed(&format!("{MAYBE}\n{SHAPE}\nLET v = (Shape.Sized.Some 3)")),
        "Some"
    );
    assert_eq!(
        constructed(&format!(
            "{MAYBE}\n{SHAPE}\nLET v = (Shape.Sized (Maybe.Some 3))"
        )),
        "Sized"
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

/// A `FOR ALL` name a call binds at a construction is bound to the variant built, and to a union
/// only where a declared type puts one in the argument's static type.
#[test]
fn a_generic_call_binds_its_name_to_the_variant_built() {
    let what = "EXPR FOR ALL #[Un] #(WHAT x :Un) -> Str = #(PRINT Un)";
    for (call, expected) in [
        ("WHAT (Maybe.Some 3)", "Some"),
        ("WHAT (Option.Some 3)", ":(Some {Elem = Number})"),
        ("WHAT (Tree.Leaf null)", ":(Leaf {Elem = Never})"),
        ("LET Sm = Maybe.Some\nWHAT (Sm 3)", "Some"),
        ("WHAT ((Maybe.Some 3) :! Maybe)", ":(None | Some)"),
    ] {
        assert_eq!(
            run(&format!("{MAYBE}\n{OPTION}\n{TREE}\n{what}\n{call}")),
            expected,
            "{call}"
        );
    }
}

#[test]
fn a_variant_refuses_what_it_never_fits() {
    assert_eq!(
        run(&format!(
            "{MAYBE}\nEXPR #(NONEONLY x :(Maybe.None)) -> Str = #(\"empty\")\n\
             PRINT (NONEONLY (Maybe.Some 1))"
        )),
        "load: <test>:3:7: no overload of `NONEONLY _` admits this argument:\n  Some, which can \
         never satisfy None"
    );
    assert_eq!(
        run(&format!(
            "{MAYBE}\nLET f = (FN :{{r :(Maybe.None)}} -> Str = #(\"yes\"))\n\
             PRINT (f {{r = (Maybe.Some 1)}})"
        )),
        "load: <test>:3:7: this argument is :{r :Some}, which can never satisfy the \
         parameters :{r :None} of :(FN :{r :None} -> Str)"
    );
    assert_eq!(
        run(&format!("{MAYBE}\nLET x :(Maybe.None) = (Maybe.Some 3)")),
        "load: <test>:2:1: this value is Some, which can never satisfy its annotation None"
    );
}

/// A union reaches a `FOR ALL` name through a declared type or a join, never through the path a
/// construction's head is spelled by: written in order, two variants at one name are refused, as
/// two unrelated types are.
#[test]
fn variants_at_one_name_in_written_order_need_a_declared_union() {
    let pair = "EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> :(LIST OF Elt) = #([x y])";
    let refused = run(&format!(
        "{MAYBE}\n{pair}\nPRINT (PAIR (Maybe.Some 3) WITH (Maybe.None null))"
    ));
    assert_eq!(
        refused,
        "load: <test>:3:7: no overload of `PAIR _ WITH _` admits these arguments:\n  (Some, None), \
         which can never satisfy :(EXPR FOR ALL #[Elt] #(PAIR _ :Elt WITH _ :Elt) -> :(LIST OF \
         Elt))"
    );
    assert_eq!(
        run(&format!(
            "{MAYBE}\n{pair}\nPRINT (PAIR ((Maybe.Some 3) :! Maybe) WITH (Maybe.None null))"
        )),
        "[Some(3), None(null)]"
    );
    assert_eq!(
        run(&format!(
            "{MAYBE}\nEXPR #(PAIR 1 WITH 1)\n{pair}\n\
             PRINT (PAIR (Maybe.Some 3) WITH (Maybe.None null))"
        )),
        "[Some(3), None(null)]",
        "slots ranked alike join their variants"
    );
}

/// A variant construction selects as its variant, through a generic call that hands it back too.
#[test]
fn a_variant_construction_selects_as_its_variant_through_a_generic_call() {
    let source = format!(
        "{MAYBE}\n\
         LET Sm = Maybe.Some\n\
         EXPR FOR ALL #[Elem] #(INSIDE xs :(LIST OF Elem)) -> :(LIST OF Elem) = #(xs)\n\
         EXPR #(SHOW xs :(LIST OF (Maybe.Some))) -> Str = #(\"somes\")\n\
         EXPR #(SHOW xs :(LIST OF Maybe)) -> Str = #(\"maybes\")\n\
         PRINT (SHOW [(Maybe.Some 3)])\n\
         PRINT (SHOW (INSIDE [(Maybe.Some 3)]))\n\
         PRINT (SHOW (INSIDE [(Sm 3)]))"
    );
    assert_eq!(run(&source), "somes\nsomes\nsomes");
}

#[test]
fn a_list_of_variants_is_their_join() {
    assert_eq!(
        constructed(&format!(
            "{MAYBE}\nLET v = [(Maybe.Some 3) (Maybe.None null)]"
        )),
        ":(LIST OF :(None | Some))"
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

/// The declarations [`construction`]'s heads read: the generators' nominal types, a union whose
/// variant's payload is `Maybe`, an alias of `Maybe`, one of its variant, and a union a module
/// declares.
const HEADS: &str = "UNION Shape = #{Sized: Maybe, Flat: Null}\n\
                     LET Alias = Maybe\n\
                     LET Sm = Maybe.Some\n\
                     MODULE m = (UNION Mb = #{Some: Number, None: Null})";

/// A construction, its head spelled each way a program may spell one, over a payload it admits:
/// a number, `null`, or for `Option.Some`, a value of any of several types.
fn construction() -> impl Strategy<Value = String> {
    let number = || value_under(&Desc::Number);
    let any = prop_oneof![
        value_under(&Desc::Number),
        value_under(&Desc::Str),
        value_under(&Desc::Null),
        value_under(&Desc::Boxed),
        value_under(&Desc::Maybe),
    ];
    let over = |head: &'static str, payload: BoxedStrategy<String>| {
        payload.prop_map(move |payload| format!("({head} {payload})"))
    };
    prop_oneof![
        over("Maybe.Some", number().boxed()),
        over(":(Maybe.Some)", number().boxed()),
        over("Alias.Some", number().boxed()),
        over("Sm", number().boxed()),
        over("m.Mb.Some", number().boxed()),
        over("Shape.Sized.Some", number().boxed()),
        over("Maybe.None", Just("null".to_string()).boxed()),
        over("Option.Some", any.boxed()),
        over("Option.None", Just("null".to_string()).boxed()),
        over("Boxed", number().boxed()),
    ]
}

/// `body` after the declarations the drawn constructions read.
fn declared(body: &str) -> String {
    format!("{NOMINALS}\n{HEADS}\n{body}")
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: crate::tests::case_share(1, 4),
        ..ProptestConfig::default()
    })]

    /// A construction is exactly what it builds, whatever path spells its head: its static type
    /// is one type, and the evaluator's net checks the run carries that type.
    #[test]
    fn a_construction_is_exact(built in construction()) {
        let source = declared(&format!("LET v = {built}"));
        let ends = constructed(&source);
        prop_assert!(!ends.starts_with('['), "{} is {}", built, ends);
        let output = run(&format!("{source}\nPRINT [v]"));
        prop_assert!(
            !output.starts_with("load: ") && !output.contains("error: "),
            "{}\nin\n{}",
            output,
            source
        );
    }

    /// A list of constructions is exactly the list of their join, whatever their order.
    #[test]
    fn a_list_of_constructions_is_exact_and_order_blind(
        a in construction(),
        b in construction(),
    ) {
        let forward = constructed(&declared(&format!("LET v = [{a} {b}]")));
        let backward = constructed(&declared(&format!("LET v = [{b} {a}]")));
        prop_assert!(!forward.starts_with('['), "[{} {}] is {}", a, b, forward);
        prop_assert_eq!(forward, backward);
    }
}
