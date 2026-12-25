//! A path through a field of a record or a newtype a body is handed: the part is a name of the
//! binding graph, which a call maps from its argument's content tree where the load holds it, and
//! a frame binds to what the value holds.

use super::graphs::{answered, refused};
use super::run;

/// `Counter`, two modules at it that carry different types, `Hop`, which holds one, and `PICK`,
/// one overload to each type and one to any.
const HOP: &str = "\
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
MODULE strs = (LET zero = \"s\")
NEWTYPE Hop = :{c :Counter}
EXPR #(PICK x :Number) -> Str = #(\"number\")
EXPR #(PICK x :Str) -> Str = #(\"string\")
EXPR FOR ALL #[Elem] #(PICK x :Elem) -> Str = #(\"other\")
EXPR #(GO h :Hop) -> Str = #(PICK h.c.zero)
";

/// Two overloads of `PICK` that both admit a string and neither ranks first, which refuse a
/// binding to one: replacing [`HOP`]'s overload at `Str`.
const TIED: &str = "\
EXPR #(PICK x :(Str | Bool)) -> Str = #(\"string or bool\")
EXPR #(PICK x :(Str | Null)) -> Str = #(\"string or null\")
";

/// `COUNT` down a `Chain` of modules, which reads each link's carrier.
const COUNT: &str = "\
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
NEWTYPE Chain = :{head :Counter, tail :(Chain | Null)}
EXPR #(COUNT xs :(Chain | Null)) -> Number = #(
  MATCH xs WITH #{
    Chain: (
      (LET z :(it.head.Carrier) = it.head.zero)
      (1 + (COUNT it.tail))
    ),
    Null: (0)
  }
)
";

/// Assert that `HOP`, then `source`, prints `expected`.
fn hops(source: &str, expected: &str) {
    assert_eq!(run(&format!("{HOP}{source}")), expected, "{source}");
}

#[test]
fn a_body_reads_the_carrier_of_a_module_a_newtype_holds() {
    let source = "\
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
MODULE ints = (LET zero = 0)
NEWTYPE Hop = :{c :Counter}
EXPR #(GO h :Hop) -> Str = #(
  (LET z :(h.c.Carrier) = h.c.zero)
  (\"ok\")
)
EXPR #(RELAY h :Hop) -> Str = #(GO h)
";
    for call in ["GO", "RELAY"] {
        let source = format!("{source}PRINT \"start\"\nPRINT ({call} (Hop {{c = ints}}))");
        assert_eq!(run(&source), "start\nok", "{call}");
    }
}

#[test]
fn a_recursion_down_a_chain_reads_each_link_s_carrier() {
    for links in [2, 100] {
        let chain = (0..links).fold("null".to_string(), |tail, _| {
            format!("(Chain {{head = ints, tail = {tail}}})")
        });
        let source = format!("{COUNT}PRINT (COUNT {chain})");
        assert_eq!(run(&source), links.to_string());
    }
}

#[test]
fn a_call_passes_each_part_its_callee_reads_at_the_load() {
    for (module, expected) in [("ints", "number"), ("strs", "string")] {
        let shown = answered(&format!("{HOP}PRINT (GO (Hop {{c = {module}}}))"));
        assert_eq!(shown.printed, expected);
        assert!(
            shown.selected_at_the_load("PICK h.c.zero"),
            "the load made the instance `GO` enters with {module}"
        );
    }
}

#[test]
fn a_part_a_binding_refuses_is_refused_at_the_load_s_call() {
    let tied = HOP.replace("EXPR #(PICK x :Str) -> Str = #(\"string\")\n", TIED);
    let refusal = refused(&format!("{tied}PRINT (GO (Hop {{c = strs}}))"));
    assert!(
        refusal.contains("ambiguous call of `PICK _`: 2 overloads admit (Str)"),
        "{refusal}"
    );
    assert!(refusal.contains("in (GO (Hop {c = strs}))"), "{refusal}");
    assert_eq!(
        refused(&format!("{tied}PRINT (GO (Hop {{c = ints}}))")),
        "loaded"
    );
}

#[test]
fn a_part_is_read_off_a_record_a_nested_newtype_a_capture_and_an_argument() {
    hops(
        "EXPR #(OF h :{c :Counter}) -> Str = #(PICK h.c.zero)\n\
         PRINT (OF {c = ints})\nPRINT (OF {c = strs})",
        "number\nstring",
    );
    hops(
        "NEWTYPE Wrap = :{inner :Hop}\n\
         EXPR #(IN w :Wrap) -> Str = #(PICK w.inner.c.zero)\n\
         EXPR #(VIA h :Hop) -> Str = #((LET z = (PICK h.c.zero)) (IN (Wrap {inner = h})))\n\
         PRINT (VIA (Hop {c = strs}))",
        "string",
    );
    hops(
        "EXPR #(HELD h :Hop) -> Str = \
         #((LET f = (FN :{n :Number} -> Str = #(PICK h.c.zero))) (f {n = 1}))\n\
         PRINT (HELD (Hop {c = strs}))",
        "string",
    );
    hops(
        "EXPR #(LOW m :Counter) -> Str = #(PICK m.zero)\n\
         EXPR #(ARG h :Hop) -> Str = #(LOW h.c)\n\
         PRINT (ARG (Hop {c = strs}))",
        "string",
    );
}

#[test]
fn a_recursion_rebuilding_a_record_round_its_module_loads_and_ends() {
    let spin = |parameter: &str, again: &str, read: &str, first: &str| {
        format!(
            "EXPR #(SPIN h :{parameter} n :Number) -> Str = #(\n  \
             (LET z = (PICK h.{read}.zero))\n  \
             (MATCH n WITH #{{0: (z), Number: (SPIN {again} (n - 1))}})\n)\n\
             PRINT (SPIN {first} 3)"
        )
    };
    hops(
        &spin("Hop", "(Hop {c = h.c})", "c", "(Hop {c = ints})"),
        "number",
    );
    let pair = "{a :Counter, b :Counter}";
    hops(
        &spin(pair, "{a = h.b, b = h.a}", "a", "{a = ints, b = strs}"),
        "string",
    );
}

#[test]
fn a_recursion_viewing_the_module_its_newtype_holds_ends() {
    hops(
        "EXPR FOR ALL #[Elem] #(SAME x :Elem) -> Str = #(\"same\")\n\
         EXPR #(SPIN h :Hop n :Number) -> Str = #(\n  \
         (LET z = (SAME h.c.zero))\n  \
         (MATCH n WITH #{0: (z), Number: (SPIN (Hop {c = (h.c :| Counter)}) (n - 1))})\n)\n\
         PRINT (SPIN (Hop {c = ints}) 3)",
        "same",
    );
}

#[test]
fn a_newtype_a_body_binds_from_a_call_reads_the_module_that_call_put_in_it() {
    hops(
        "EXPR #(MK n :Number) -> Hop = \
         #(MATCH n WITH #{0: (Hop {c = ints}), Number: (Hop {c = strs})})\n\
         EXPR #(MADE n :Number) -> Str = #(\n  \
         (LET h :Hop = (MK n))\n  \
         (LET z :(h.c.Carrier) = h.c.zero)\n  \
         (PICK z)\n)\n\
         PRINT (MADE 0)\nPRINT (MADE 1)",
        "number\nstring",
    );
}

#[test]
fn a_call_passes_the_parts_of_a_newtype_a_module_holds() {
    let source = format!(
        "{HOP}SIG Boxes = #[(VAL hop :Hop)]\n\
         MODULE box = (LET hop = (Hop {{c = strs}}))\n\
         EXPR #(OPEN b :Boxes) -> Str = #(GO b.hop)\n\
         PRINT (OPEN box)"
    );
    let shown = answered(&source);
    assert_eq!(shown.printed, "string");
    assert!(shown.selected_at_the_load("PICK h.c.zero"));
}
