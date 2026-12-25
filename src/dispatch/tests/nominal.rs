//! A module a call passes through a record value, a variant or a `MATCH` arm's `it`: the load
//! reads each as a building or an arm tree node, so it refuses the load where the text decides a
//! refusal under the caller's binding, and makes the callee's instance the run finds
//! ([the load and the run](../../../design/modules.md#the-load-and-the-run)).

use super::passes::refuses_at;
use super::run;

#[test]
fn a_module_in_a_variant_refuses_the_load_through_its_arm() {
    refuses_at(
        "UNION Link = #{More: Counter, End: Null}\n\
         SIG Node = #[(VAL next :Link)]\n\
         MODULE node = ((LET next = (Link.More strs)))\n\
         EXPR #(VIA n :Node) -> Number = #(\n  \
         MATCH n.next UNDER Link WITH #{More: (USE it), End: (0)}\n)\n\
         PRINT (VIA node)\n",
        "(USE it)",
    );
}

#[test]
fn a_module_a_type_guard_admits_refuses_the_load_through_its_arm() {
    refuses_at(
        "EXPR #(GUARD g :Module) -> Number = #(\n  \
         MATCH g WITH #{:Counter: (USE it), _: (0)}\n)\n\
         PRINT (GUARD strs)\n",
        "(USE it)",
    );
}

#[test]
fn a_module_in_a_record_field_refuses_the_load() {
    refuses_at(
        "EXPR #(VIA g :Counter) -> Number = #(\n  (LET r = {c = g})\n  (USE r.c)\n)\n\
         PRINT (VIA strs)\n",
        "(USE r.c)",
    );
}

#[test]
fn a_module_in_a_newtype_s_field_refuses_the_load() {
    refuses_at(
        "NEWTYPE Box = :{c :Counter}\n\
         EXPR #(VIA g :Counter) -> Number = #(\n  (LET b = (Box {c = g}))\n  (USE b.c)\n)\n\
         PRINT (VIA strs)\n",
        "(USE b.c)",
    );
}

#[test]
fn a_module_in_a_variant_built_in_place_refuses_the_load() {
    refuses_at(
        "UNION Held = #{It: Counter, Not: Null}\n\
         EXPR #(VIA g :Counter) -> Number = #(\n  \
         MATCH (Held.It g) UNDER Held WITH #{It: (USE it), Not: (0)}\n)\n\
         PRINT (VIA strs)\n",
        "(USE it)",
    );
}

/// A family's variant built in place is matched by the application it carries, under an applied
/// family clause and under the bare family alike, so its arm passes the module on.
#[test]
fn a_module_in_a_family_variant_built_in_place_refuses_the_load() {
    for clause in [":(Option {Elem = Counter})", "Option"] {
        refuses_at(
            &format!(
                "UNION (Elem -> Option) = #{{Some: Elem, None: Null}}\n\
                 EXPR #(VIA g :Counter) -> Number = #(\n  \
                 MATCH (Option.Some g) UNDER {clause} WITH #{{Some: (USE it), None: (0)}}\n)\n\
                 PRINT (VIA strs)\n"
            ),
            "(USE it)",
        );
    }
}

/// An arm the value misses passes nothing: the load refuses no call in an arm the run never
/// takes.
#[test]
fn an_arm_the_value_misses_passes_nothing() {
    let source = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE strs = ((LET zero = \"a\"))
MODULE plain = ((LET one = 1))
EXPR #(NEEDS n :(Str | Bool)) -> Number = #(1)
EXPR #(NEEDS n :(Str | Null)) -> Number = #(2)
EXPR FOR ALL #[Elt] #(NEEDS n :Elt) -> Number = #(0)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
UNION Link = #{More: Counter, End: Null}
SIG Node = #[(VAL next :Link)]
MODULE ender = ((LET next = (Link.End null)))

EXPR #(VIA n :Node) -> Number = #(
  MATCH n.next UNDER Link WITH #{More: (USE it), End: (0)}
)

EXPR #(GUARD g :Module) -> Number = #(
  MATCH g WITH #{:Counter: (USE it), _: (0)}
)

PRINT (VIA ender)
PRINT (GUARD plain)
";
    assert_eq!(run(source), "0\n0");
}

/// `SIG Counter` and `MODULE ints`, which fits it.
const COUNTER: &str = "SIG Counter FOR ALL #[Carrier] = \
                       #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]\n\
                       MODULE ints = ((LET zero = 0) \
                       (LET succ = (FN :{x :Number} -> Number = #(x + 1))))\n";

/// A record value or a variant a `MODULE` body builds over a module is a closed building tree
/// node, and its identity is the digest the run computes for the value, by the run's own recipe:
/// fields in symbol order, a newtype's payload at its representation, an annotation's re-stamp.
#[test]
fn a_closed_building_node_s_identity_is_the_digest_its_value_computes() {
    super::trees::closed_member_identities_are_run_digests(
        &format!(
            "{COUNTER}UNION Link = #{{More: Counter, End: Null}}\n\
             NEWTYPE Box = :{{c :Counter}}\n\
             UNION (Elem -> Option) = #{{Some: Elem, None: Null}}\n\
             MODULE held = (\n  \
             (LET r = {{z = ints, a = 1}})\n  \
             (LET l = (Link.More ints))\n  \
             (LET e = (Link.End null))\n  \
             (LET b = (Box {{c = ints}}))\n  \
             (LET q :{{c :Counter}} = {{c = ints}})\n  \
             (LET o = (Option.Some ints))\n)\n\
             LET r1 = held.r\nLET l1 = held.l\nLET e1 = held.e\nLET b1 = held.b\n\
             LET q1 = held.q\nLET o1 = held.o\n"
        ),
        &[
            ("r", "r1"),
            ("l", "l1"),
            ("e", "e1"),
            ("b", "b1"),
            ("q", "q1"),
            ("o", "o1"),
        ],
    );
}

/// A field a record value stores that the type it is held at hides is gone, at any depth: a later
/// type naming it again reads `null`, at the load as at the run, whatever the hidden cell holds.
#[test]
fn a_field_a_record_hides_digests_as_null_where_a_later_type_names_it() {
    for hidden in ["ints", "null"] {
        super::trees::closed_member_identities_are_run_digests(
            &format!(
                "{COUNTER}MODULE held = (\n  \
                 (LET r = {{a = ints, b = {hidden}, c = ints}})\n  \
                 (LET s :{{a :Counter, c :Counter}} = r)\n  \
                 (LET t :(:{{a :Counter, b :(Counter | Null)}} | \
                 :{{a :Counter, c :Counter}}) = s)\n  \
                 (LET nest = {{p = r, d = ints}})\n  \
                 (LET x :{{p :{{a :Counter}}, d :Counter}} = nest)\n  \
                 (LET y :(:{{p :{{a :Counter, b :(Counter | Null)}}}} | \
                 :{{p :{{a :Counter}}, d :Counter}}) = x)\n  \
                 (LET hides = {{part = s}})\n  \
                 (LET shows = {{part = t}})\n  \
                 (LET deep = {{part = y}})\n)\n\
                 LET hides1 = held.hides\nLET shows1 = held.shows\nLET deep1 = held.deep\n\
                 LET z1 = held.y\nPRINT z1.p\n"
            ),
            &[("hides", "hides1"), ("shows", "shows1"), ("deep", "deep1")],
        );
    }
}

/// A module whose body captures a building node through a local is closed at the call, and its
/// identity is the digest its value computes.
#[test]
fn a_module_capturing_a_building_node_is_closed_at_the_call() {
    super::trees::closed_identities_are_run_digests(
        &format!(
            "{COUNTER}EXPR #(WRAP x :Number) -> Counter = #(\n  \
             (LET r = {{c = x}})\n  \
             MODULE w OVER #[r] = ((LET zero = r.c) \
             (LET succ = (FN :{{x :Number}} -> Number = #(x + 1))))\n)\n\
             LET made = (WRAP 3)\n"
        ),
        &["made"],
    );
}
