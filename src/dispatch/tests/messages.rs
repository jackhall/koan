//! Messages that name types: what a refusal, a trace line, a caught fault's `message` and a
//! `PRINT` of a type write, over types whose parts repeat. A message writes each repeated part
//! longer than the threshold once, as a label defined in a legend after it and its trace lines; a
//! derived name, and a part no longer than the threshold, is written out; `PRINT` writes whole.

use super::dags::{Source, assert_linear};
use super::run;

/// `LET Al0 = :{p :Number}` and `levels` type aliases pairing the one before.
fn aliased(levels: usize) -> String {
    let mut lines = String::from("LET Al0 = :{p :Number}\n");
    for level in 1..=levels {
        let below = level - 1;
        lines += &format!("LET Al{level} = :{{a :Al{below}, b :Al{below}}}\n");
    }
    lines
}

/// `SIG Sg0` over one value slot and `levels` signatures whose two members each take the one
/// before.
fn signatures(levels: usize) -> String {
    let mut lines = String::from("SIG Sg0 = #[(VAL v :Number)]\n");
    for level in 1..=levels {
        let below = level - 1;
        lines += &format!(
            "SIG Sg{level} = #[(EXPR #(GO _ :Sg{below}) -> Number) \
             (EXPR #(RUN _ :Sg{below}) -> Number)]\n"
        );
    }
    lines
}

const FORK_1A: &str = "\
EXPR FOR ALL #[Elt] #(FUN x :Elt) -> Number = #(
  LET n :((Elt & Number).size) = 1
  1
)
PRINT 1";

const FORK_1B: &str = "\
EXPR FOR ALL #[Elt] #(FUN x :Elt) -> Number = #(
  NEWTYPE Boxed = :{v :Elt}
  LET Rec = :{b :Boxed, c :(LIST OF Boxed)}
  LET n :(Rec.nope) = 1
  1
)
PRINT 1";

fn fork_2(levels: usize) -> String {
    aliased(levels)
        + &format!("LET f = (FN :{{x :Al{levels}}} -> Str = #(\"done\"))\nPRINT (f {{x = 1}})")
}

fn signature_refusal(levels: usize) -> String {
    signatures(levels)
        + &format!("LET f = (FN :{{m :Sg{levels}}} -> Number = #(1))\nPRINT (f {{m = 1}})")
}

fn union_refusal(members: usize) -> String {
    let members = (0..members)
        .map(|at| format!(":{{k{at} :Number}}"))
        .collect::<Vec<_>>()
        .join(" | ");
    format!(
        "LET Un = :({members})\n\
         LET f = (FN :{{x :Un}} -> Str = #(\"done\"))\n\
         PRINT (f {{x = \"s\"}})"
    )
}

fn traced(levels: usize) -> String {
    let mut lines = aliased(levels);
    lines += "LET q = #(PRINT :(Number.z))\n";
    lines += &format!("LET g = (FN :{{x :Al{levels}}} -> Str = #(EVAL q -> Str))\n");
    lines += "LET r0 = {p = 1}\n";
    for level in 1..=levels {
        let below = level - 1;
        lines += &format!("LET r{level} = {{a = r{below}, b = r{below}}}\n");
    }
    lines + &format!("PRINT (g {{x = r{levels}}})")
}

const CAUGHT: &str = "\
LET r = #(PRINT ((FN :{x :{a :{a :{p :Number} b :{p :Number}} b :{a :{p :Number} b :{p :Number}}}} -> Str = #(\"a\")) {x = 1}))
PRINT (EVAL r -> Str EXCEPT #(it.message))";

fn printed(levels: usize) -> String {
    aliased(levels)
        + &format!(
            "NEWTYPE Box = :{{v :Number}}\n\
             PRINT Al{levels}\n\
             PRINT (FN :{{x :Al{levels}}} -> Str = #(\"a\"))\n\
             PRINT (Box {{v = 1}})"
        )
}

/// `Al{levels}`'s text written whole: `:{p :Number}` paired `levels` times.
fn whole(levels: usize) -> String {
    match levels {
        0 => String::from(":{p :Number}"),
        _ => {
            let below = whole(levels - 1);
            format!(":{{a {below} b {below}}}")
        }
    }
}

/// The legend naming `Al{levels}` as `@{first}`: each level over the one below as a label, down to
/// `Al2`, the first longer than the threshold, written whole.
fn legend(levels: usize, first: usize) -> String {
    let mut lines = String::new();
    for (at, level) in (2..=levels).rev().enumerate() {
        let number = first + at;
        let lead = if at == 0 { "\n  where" } else { "\n       " };
        let definition = match level {
            2 => whole(2),
            _ => format!(":{{a :@{next} b :@{next}}}", next = number + 1),
        };
        lines += &format!("{lead} @{number} = {definition}");
    }
    lines
}

#[test]
fn a_refusal_names_a_derived_name_by_its_term() {
    assert_eq!(
        run(FORK_1A),
        "load: <test>:2:9: (Elt & Number) has no member size: its bound Number declares none"
    );
    let record =
        ":{b :(Boxed DECLARED OVER :{v :Elt}) c :(LIST OF (Boxed DECLARED OVER :{v :Elt}))}";
    assert_eq!(
        run(FORK_1B),
        format!("load: <test>:4:9: {record} has no member nope: its bound {record} declares none")
    );
}

#[test]
fn a_refusal_names_a_record_whose_parts_repeat() {
    assert_eq!(
        run(&fork_2(6)),
        format!(
            "load: <test>:9:7: this argument is :{{x :Number}}, which can never satisfy the \
             parameters :{{x :@1}} of :(FN :{{x :@1}} -> Str){}",
            legend(6, 1)
        )
    );
}

#[test]
fn a_refusal_names_a_signature_whose_members_repeat() {
    assert_eq!(
        run(&signature_refusal(2)),
        "load: <test>:5:7: this argument is :{m :Number}, which can never satisfy the parameters \
         :{m :@1} of :(FN :{m :@1} -> Number)\n  \
         where @1 = SIG (#(GO _ :@2) -> Number, #(RUN _ :@2) -> Number)\n        \
         @2 = SIG (#(RUN _ :SIG (v: Number)) -> Number, #(GO _ :SIG (v: Number)) -> Number)"
    );
}

#[test]
fn a_refusal_names_a_union_with_its_members_sorted_by_text() {
    let mut members: Vec<String> = (0..64).map(|at| format!(":{{k{at} :Number}}")).collect();
    members.sort();
    assert_eq!(
        run(&union_refusal(64)),
        format!(
            "load: <test>:3:7: this argument is :{{x :Str}}, which can never satisfy the \
             parameters :{{x :@1}} of :(FN :{{x :@1}} -> Str)\n  where @1 = :({})",
            members.join(" | ")
        )
    );
}

#[test]
fn a_trace_line_names_its_callee_by_its_type() {
    assert_eq!(
        run(&traced(4)),
        format!(
            "error: <test>:6:17: Number has no member z\n  \
             in :(FN :{{x :{{a :@1 b :@1}}}} -> Str) (g {{x = r4}}) at <test>:13:7{}",
            legend(3, 1)
        )
    );
}

#[test]
fn a_caught_refusal_s_message_names_its_types() {
    assert_eq!(
        run(CAUGHT),
        format!(
            "this argument is :{{x :Number}}, which can never satisfy the parameters :{{x :@1}} \
             of :(FN :{{x :@1}} -> Str){}",
            legend(2, 1)
        )
    );
}

#[test]
fn a_print_writes_a_type_whole() {
    let al = whole(3);
    assert_eq!(
        run(&printed(3)),
        format!("{al}\n:(FN :{{x {al}}} -> Str)\nBox({{v = 1}})")
    );
}

/// `f` takes `Al{levels}` and is passed a record paired as deep over a leaf unlike `Al0`'s.
fn record_dags(levels: usize) -> String {
    let mut lines = aliased(levels) + "LET r0 = {q = 1}\n";
    for level in 1..=levels {
        let below = level - 1;
        lines += &format!("LET r{level} = {{a = r{below}, b = r{below}}}\n");
    }
    lines
        + &format!(
            "LET f = (FN :{{x :Al{levels}}} -> Str = #(\"done\"))\nPRINT (f {{x = r{levels}}})"
        )
}

/// A message naming a type whose parts double per level grows linearly in the levels: a
/// refusal over two record DAGs, a signature DAG's refusal, and a trace line over a record DAG.
#[test]
fn a_message_naming_a_dag_grows_linearly_in_its_levels() {
    let programs: [(&str, Source); 3] = [
        ("a refusal over two record DAGs", record_dags),
        ("a signature DAG's refusal", signature_refusal),
        ("a trace line over a record DAG", traced),
    ];
    for (what, source) in programs {
        let lengths = [4, 8, 12].map(|levels| run(&source(levels)).len());
        assert_linear(&format!("the length of {what}"), lengths);
    }
}
