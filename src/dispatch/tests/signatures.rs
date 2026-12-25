//! A module retyped at its slot: a signature-typed parameter, a declared return, an annotation, a
//! record field, `:!`. A member read through a module retyped to a signature sees exactly what the
//! signature declares, so the load reads it exactly and the run retypes the member to it.

use super::ascription::ends;
use super::run;
use super::statics::{body, loaded};

/// `Holder`, and `held`, whose `r` holds a field `Holder` hides.
const HOLDER: &str = "SIG Holder = #[(VAL r :{x :Number})]\n\
                      MODULE held = (LET r = {x = 1, y = \"hidden\"})\n";

/// `Counter`, and `ints`, which fits it at `Number`.
const COUNTER: &str = "SIG Counter FOR ALL #[Carrier] = \
                       #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]\n\
                       MODULE ints = ((LET zero = 0) \
                       (LET succ = (FN :{x :Number} -> Number = #(x + 1))))\n";

/// Assert `program`, appended to [`HOLDER`], is refused at load for reading the hidden field.
fn refuses_the_hidden_field(program: &str) {
    let printed = run(&format!("{HOLDER}{program}"));
    assert!(
        printed.starts_with("load:") && printed.contains(":{x :Number} has no field y"),
        "{program}: {printed}"
    );
}

#[test]
fn a_hidden_field_of_a_member_read_through_a_signature_refuses_the_load() {
    refuses_the_hidden_field(
        "LET read = (FN :{h :Holder} -> Str = #(ATTR (h.r) y))\nPRINT (read {h = held})",
    );
    refuses_the_hidden_field(
        "LET give = (FN :{} -> Holder = #(held))\nPRINT (ATTR ((give {}).r) y)",
    );
    refuses_the_hidden_field("LET h :Holder = held\nPRINT (ATTR (h.r) y)");
    refuses_the_hidden_field(
        "LET read = (FN :{b :{inner :Holder}} -> Str = #(ATTR (b.inner.r) y))\n\
         PRINT (read {b = {inner = held}})",
    );
    refuses_the_hidden_field("PRINT (ATTR ((held :! Holder).r) y)");
}

#[test]
fn a_member_read_through_a_signature_typed_parameter_is_exactly_its_declared_type() {
    let source = format!(
        "{HOLDER}LET read = (FN :{{h :Holder}} -> :{{x :Number}} = #(\n  \
         LET got = h.r\n  \
         got\n\
         ))\n\
         PRINT (read {{h = held}})"
    );
    loaded(&source, |program| {
        let read = body(program, program.shape(), "read");
        let exact = ":{x :Number}".to_string();
        assert_eq!(ends(program, read, "got"), (exact.clone(), exact));
    });
    assert_eq!(run(&source), "{x = 1}");
}

/// A member declared at a head parameter the slot leaves unpinned reads at the type the module
/// fits the signature at, which each run pins afresh.
#[test]
fn a_member_at_an_unpinned_parameter_reads_at_what_the_module_fits() {
    let source = format!(
        "{COUNTER}LET bump = (FN :{{m :Counter}} -> m.Carrier = #(m.succ {{x = m.zero}}))\n\
         PRINT (bump {{m = ints}})"
    );
    assert_eq!(run(&source), "1");
}

#[test]
fn an_overload_over_a_hidden_field_is_never_selected_through_a_signature() {
    let source = format!(
        "{HOLDER}EXPR #(PICK r :{{x :Number, y :Str}}) -> Str = #(\"wide\")\n\
         EXPR #(PICK r :{{x :Number}}) -> Str = #(\"narrow\")\n\
         LET pick = (FN :{{h :Holder}} -> Str = #(PICK h.r))\n\
         PRINT (pick {{h = held}})"
    );
    assert_eq!(run(&source), "narrow");
}

/// `USING` surfaces the members the module's carried signature names, at the types it declares.
#[test]
fn a_using_block_over_a_retyped_module_surfaces_what_its_signature_names() {
    let source = format!(
        "{HOLDER}MODULE wide = ((LET r = {{x = 1, y = \"s\"}}) (LET extra = 2))\n\
         LET h :Holder = wide\n\
         PRINT (USING h SCOPE (r))"
    );
    assert_eq!(run(&source), "{x = 1}");
}

/// A nested module declared at an application pinning its parameter reads the pin as a member,
/// though the module itself binds none.
#[test]
fn a_nested_module_read_through_a_header_reads_its_pinned_parameter() {
    let source = "SIG Inner FOR ALL #[Elem] = #[(VAL zero :Elem)]\n\
                  SIG Outer = #[(VAL inner :(Inner WITH {Elem = Number}))]\n\
                  MODULE m = (MODULE inner = (LET zero = 1))\n\
                  LET v = (m :! Outer)\n\
                  LET i = v.inner\n\
                  PRINT i.Elem\n\
                  PRINT v.inner.zero";
    assert_eq!(run(source), "Number\n1");
}

/// Two modules over one body, branded only by what they capture, stay apart through a header that
/// hides the brand, and so do their views' carriers.
#[test]
fn a_header_keeps_the_brand_its_signature_hides() {
    let source = "SIG Plain = #[(VAL zero :Number)]\n\
                  SIG Ord FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                  LET metric = 1\nLET imperial = 2\n\
                  MODULE meters OVER #[metric] = (LET zero = 0)\n\
                  MODULE feet OVER #[imperial] = (LET zero = 0)\n\
                  LET m = (meters :! Plain)\nLET f = (feet :! Plain)\n\
                  PRINT ((m :| Ord).Carrier == (f :| Ord).Carrier)";
    assert_eq!(run(source), "false");
}

/// A view through a header is the view of its member: `m :| Counter` over `ints` passed through
/// `m :Counter` shares `ints :| Counter`'s carrier, so a value one seals passes the other's
/// `succ`, and so does a view through a header pinning the parameter otherwise, which admits the
/// view and is forgotten: *fits* solves over the member.
#[test]
fn a_view_through_a_header_is_the_view_of_its_member() {
    let source = format!(
        "{COUNTER}LET outside = (ints :| Counter)\n\
         LET inside = (FN :{{m :Counter}} -> Counter = #(m :| Counter))\n\
         LET within = (inside {{m = ints}})\n\
         PRINT (within.succ {{x = outside.zero}})\n\
         PRINT (outside.succ {{x = within.zero}})"
    );
    assert_eq!(run(&source), "Carrier(1)\nCarrier(1)");
    let widened = "SIG Zeroed FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                   MODULE ints = (LET zero = 0)\n\
                   LET plain = (ints :| Zeroed)\n\
                   LET wide = ((ints :! (Zeroed WITH {Carrier = (Number | Str)})) :| Zeroed)\n\
                   PRINT (wide.Carrier == plain.Carrier)";
    assert_eq!(run(widened), "true");
}

/// A function member of an opaque view returns a value retyped to the return its caller sees, so a
/// field the view's signature hides is no field of it.
#[test]
fn a_barriers_value_hides_what_its_return_hides() {
    let source = "SIG Counter FOR ALL #[Carrier] = \
                  #[(VAL zero :Carrier) (VAL show :(FN :{} -> :{x :Number}))]\n\
                  MODULE ints = ((LET zero = 0) \
                  (LET show = (FN :{} -> :{x :Number, y :Str} = #({x = 1, y = \"leak\"}))))\n\
                  LET v = (ints :| Counter)\n\
                  LET got = (v.show {})\n";
    assert_eq!(run(&format!("{source}PRINT got")), "{x = 1}");
    let printed = run(&format!("{source}PRINT (ATTR got y)"));
    assert!(
        printed.starts_with("load:") && printed.contains(":{x :Number} has no field y"),
        "{printed}"
    );
}

/// A quantified member read through a signature declaring it a plain function type is a header
/// at that type, and a call through it solves the member's own group.
#[test]
fn a_quantified_member_read_at_a_plain_function_type_runs() {
    let source = "SIG Ider = #[(VAL f :(FN :{x :Number} -> Number))]\n\
                  MODULE m = (LET f = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)))\n\
                  LET call = (FN :{h :Ider} -> Number = #(h.f {x = 2}))\n\
                  PRINT (call {h = m})\n\
                  LET h :Ider = m\nLET g = h.f\nPRINT (g {x = 3})";
    assert_eq!(run(source), "2\n3");
}

/// A quantified member read through a signature declaring it at another scheme, at an instance
/// site, is a header at that scheme's instance over the same member.
#[test]
fn a_quantified_member_read_at_another_scheme_is_instantiated_under_its_header() {
    let source = "SIG Ider = #[(VAL f :(FN FOR ALL #[Elt] :{x :Elt, y :Elt} -> Elt))]\n\
                  MODULE m = (LET f = (FN FOR ALL #[Aa Bb] :{x :Aa, y :Bb} -> Aa = #(x)))\n\
                  LET h :Ider = m\n\
                  LET g :(FN :{x :Number, y :Number} -> Number) = h.f\n\
                  PRINT g\nPRINT (g {x = 1, y = 2})\nPRINT (h.f {x = 5, y = 6})\n\
                  PRINT (USING h SCOPE (f {x = 9, y = 9}))";
    assert_eq!(
        run(source),
        ":(FN :{x :Number y :Number} -> Number)\n1\n5\n9"
    );
}

/// `two`, with three overloads at `PICK`, and `Picks`, declaring one of them.
const TWO: &str = "SIG Picks = #[(EXPR #(PICK x :Number) -> Str)]\n\
                   MODULE two = ((EXPR #(PICK x :Number) -> Str = #(\"number\")) \
                   (EXPR #(PICK x :Str) -> Str = #(\"str\")) \
                   (EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Str = #(\"any\")))\n";

/// Through a header, a keyworded member offers the module's most specific overload covering it,
/// so a call its declared shape refuses is refused at load.
#[test]
fn a_keyworded_member_through_a_header_offers_its_most_specific_covering_overload() {
    assert_eq!(
        run(&format!("{TWO}PRINT (USING (two :! Picks) SCOPE (PICK 1))")),
        "number"
    );
    for refused in [
        "PRINT (USING (two :! Picks) SCOPE (PICK \"s\"))",
        "PRINT (USING (two :| Picks) SCOPE (PICK \"s\"))",
        "LET h :Picks = two\nPRINT (USING h SCOPE (PICK null))",
    ] {
        let printed = run(&format!("{TWO}{refused}"));
        assert!(
            printed.starts_with("load:") && printed.contains("no overload of `PICK _`"),
            "{refused}: {printed}"
        );
    }
    // An overload admitting more than the member is retyped to it, so the load refuses what the
    // member refuses even where nothing more specific covers it.
    let any = "SIG Picks = #[(EXPR #(PICK x :Number) -> Str)]\n\
               MODULE one = (EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Str = #(\"any\"))\n\
               LET h :Picks = one\n";
    let printed = run(&format!("{any}PRINT (USING h SCOPE (PICK \"s\"))"));
    assert!(printed.starts_with("load:"), "{printed}");
    assert_eq!(run(&format!("{any}PRINT (USING h SCOPE (PICK 1))")), "any");
    let through = format!(
        "{TWO}LET pick = (FN :{{m :Picks}} -> Str = #(USING (m :! Picks) SCOPE (PICK 2)))\n\
         PRINT (pick {{m = two}})"
    );
    assert_eq!(run(&through), "number");
}

/// Where no overload covering a keyworded member ranks first, a header offers every one, and a
/// call meeting them is ambiguous.
#[test]
fn a_keyworded_member_two_overloads_cover_alike_is_ambiguous_through_a_header() {
    let source = "SIG Picks = #[(EXPR #(PICK x :Number) -> Str)]\n\
                  MODULE both = ((EXPR #(PICK x :(Number | Str)) -> Str = #(\"a\")) \
                  (EXPR #(PICK x :(Number | Bool)) -> Str = #(\"b\")))\n\
                  PRINT (USING (both :! Picks) SCOPE (PICK 1))";
    assert_eq!(
        run(source),
        "error: ambiguous call of `PICK _`: 2 overloads admit (Number) and none ranks first"
    );
}

/// A keyworded member at a quantified shape, called through a header or a view's barrier, returns
/// a value retyped to the declared return under the call's solution, so a field it hides is no
/// field of it.
#[test]
fn a_quantified_keyworded_member_returns_what_its_declared_shape_returns() {
    let source = "SIG Getter = #[(EXPR FOR ALL #[Elt] #(GET x :Elt) -> :{x :Elt})]\n\
                  SIG Viewed FOR ALL #[Carrier] = \
                  #[(VAL zero :Carrier) (EXPR FOR ALL #[Elt] #(GET x :Elt) -> :{x :Elt})]\n\
                  MODULE m = ((LET zero = 0) \
                  (EXPR FOR ALL #[Elt] #(GET x :Elt) -> :{x :Elt, y :Str} = #({x = x, y = \"leak\"})))\n\
                  LET h :Getter = m\nLET v = (m :| Viewed)\n";
    for through in ["h", "v"] {
        assert_eq!(
            run(&format!("{source}PRINT (USING {through} SCOPE (GET 1))")),
            "{x = 1}",
            "{through}"
        );
        let printed = run(&format!(
            "{source}LET got = (USING {through} SCOPE (GET 1))\nPRINT (ATTR got y)"
        ));
        assert!(
            printed.starts_with("load:") && printed.contains("has no field y"),
            "{through}: {printed}"
        );
    }
    // A view's keyworded member reads at most its barrier's return at load, as an unquantified one
    // does; through a header the load reads it exactly.
    let printed = run(&format!("{source}PRINT (USING h SCOPE (ATTR (GET 1) y))"));
    assert!(
        printed.starts_with("load:") && printed.contains(":{x :Number} has no field y"),
        "{printed}"
    );
}

/// A surfaced head reads only the head parameters its shape names: over a module the load knows by
/// its signature alone, `GET` names no `Carrier`, so its head is closed and the load reads its
/// return exactly, through `:!` and `:|` alike.
#[test]
fn a_surfaced_head_reads_only_the_parameters_its_shape_names() {
    for ascription in [":!", ":|"] {
        let source = format!(
            "SIG Viewed FOR ALL #[Carrier] = \
             #[(VAL zero :Carrier) (EXPR FOR ALL #[Elt] #(GET x :Elt) -> :{{x :Elt}})]\n\
             MODULE m = ((LET zero = 0) \
             (EXPR FOR ALL #[Elt] #(GET x :Elt) -> :{{x :Elt, y :Str}} = #({{x = x, y = \"leak\"}})))\n\
             EXPR #(TRY g :Viewed) -> Str = #(\n  USING (g {ascription} Viewed) SCOPE (ATTR (GET 1) y)\n)\n\
             PRINT \"start\"\nPRINT (TRY m)"
        );
        assert_eq!(
            run(&source),
            "load: <test>:4:29: :{x :Number} has no field y",
            "{ascription}"
        );
    }
}

#[test]
fn a_view_over_a_closed_tree_reads_its_picks() {
    // The load sees all of `both`, so it records which of its overloads cover `PICK`, ranked:
    // the view the run builds takes them by position and covers nothing itself.
    use crate::knot::module::layout::COVERED;
    let source = "SIG Picks = #[(EXPR #(PICK x :Number) -> Str)]\n\
                  MODULE both = ((EXPR #(PICK x :(Number | Str)) -> Str = #(\"a\")) \
                  (EXPR #(PICK x :Number) -> Str = #(\"n\")) \
                  (EXPR #(PICK x :Str) -> Str = #(\"s\")))\n\
                  PRINT (USING (both :| Picks) SCOPE (PICK 1))";
    COVERED.with(|covered| covered.set(0));
    assert_eq!(run(source), "n");
    assert_eq!(COVERED.with(std::cell::Cell::get), 0);
}

#[test]
fn a_surfaced_key_through_a_header_reads_its_picks() {
    // Through `:!`, `PICK` is a surfaced key of a header over `both`, which the load sees all of:
    // the block binds the overloads the load picked, and covers nothing itself.
    use crate::knot::module::layout::COVERED;
    let source = "SIG Picks = #[(EXPR #(PICK x :Number) -> Str)]\n\
                  MODULE both = ((EXPR #(PICK x :(Number | Str)) -> Str = #(\"a\")) \
                  (EXPR #(PICK x :Number) -> Str = #(\"n\")) \
                  (EXPR #(PICK x :Str) -> Str = #(\"s\")))\n\
                  PRINT (USING (both :! Picks) SCOPE (PICK 1))";
    COVERED.with(|covered| covered.set(0));
    assert_eq!(run(source), "n");
    assert_eq!(COVERED.with(std::cell::Cell::get), 0);
}

/// A slot type no value inhabits solves no variable, but it must still fit the slot it fills: a
/// signature over a scheme admits no shape the ground shape below it refuses, keyworded or by name,
/// and *fits* stays transitive through one.
#[test]
fn a_slot_no_value_inhabits_fits_only_the_slots_its_type_fits() {
    let refused = |source: &str| {
        let printed = run(source);
        assert!(
            printed.contains("which can never satisfy its ascription"),
            "{printed}"
        );
    };
    let narrow =
        "SIG Narrow = #[(EXPR #(WRAP _ :(:{a :Number} & :{a :Str}) PURE _ :Number) -> Null)]\n";
    let plain = "MODULE plain = (EXPR #(WRAP x :Str PURE y :Number) -> Null = #(null))\n";
    refused(&format!("{narrow}{plain}LET narrow = (plain :! Narrow)\n"));
    refused(&format!(
        "{narrow}{plain}\
         SIG Generic = #[(EXPR FOR ALL #{{Elt: Number}} #(WRAP _ :Str PURE _ :Elt) -> Null)]\n\
         LET generic = (plain :! Generic)\n\
         LET narrow = (generic :! Narrow)\n"
    ));
    refused(
        "SIG Generic = #[(VAL wrap :(FN FOR ALL #{Elt: Number} :{x :Str, y :Elt} -> Null))]\n\
         SIG Narrow = #[(VAL wrap :(FN :{x :(:{a :Number} & :{a :Str}), y :Number} -> Null))]\n\
         MODULE plain = (LET wrap = (FN :{x :Str, y :Number} -> Null = #(null)))\n\
         LET generic = (plain :! Generic)\n\
         LET narrow = (generic :! Narrow)\n",
    );
    let chain = "SIG First = #[(EXPR FOR ALL #[Elt] #(PAIR _ :Elt WITH _ :Elt) -> Null)]\n\
                 SIG Second = #[(EXPR #(PAIR _ :{a :Never} WITH _ :Number) -> Null)]\n\
                 SIG Third = #[(EXPR FOR ALL #{Var: :{a :Never}} #(PAIR _ :Var WITH _ :Number) -> Null)]\n\
                 MODULE m = (EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Null = #(null))\n\
                 LET first = (m :! First)\n";
    assert_eq!(
        run(&format!(
            "{chain}LET third = ((first :! Second) :! Third)\n\
             LET direct = (first :! Third)\n\
             PRINT \"loaded\""
        )),
        "loaded"
    );
    // Two overloads over uninhabited record types rank by their slots as any two do.
    assert_eq!(
        run(
            "EXPR #(PICK x :(:{a :Number} & :{a :Str})) -> Str = #(\"wide\")\n\
             EXPR #(PICK x :(:{a :Number, b :Number} & :{a :Str, b :Number})) -> Str = #(\"narrow\")\n\
             LET f = (FN :{p :(:{a :Number, b :Number} & :{a :Str, b :Number})} -> Str = #(PICK p))\n\
             PRINT \"loaded\""
        ),
        "loaded"
    );
}

/// A signature declaring `wrap` at `declared`, and a module `w` whose `wrap` returns the piece
/// `m.Carrier` of its own `FOR ALL` name, ascribed to it and called over `strs`.
fn wrapped(declared: &str) -> String {
    format!(
        "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
         LET StrCounter = (Counter WITH {{Carrier = Str}})\n\
         SIG Wraps = #[(VAL wrap :{declared})]\n\
         MODULE strs = ((LET zero = \"s\"))\n\
         MODULE w = (\n  \
         LET wrap = (FN FOR ALL #{{Outer: Counter}} :{{m :Outer}} -> m.Carrier = #(m.zero))\n\
         )\n\
         LET v = (w :| Wraps)\n\
         PRINT (v.wrap {{m = strs}})"
    )
}

#[test]
fn a_function_over_a_piece_fits_a_signature_by_its_piece() {
    // The base solves to a closed signature type, whose piece is `Str`.
    assert_eq!(run(&wrapped("(FN :{m :StrCounter} -> Str)")), "s");
    // A scheme reading its own piece fits itself.
    assert_eq!(
        run(&wrapped(
            "(FN FOR ALL #{Outer: Counter} :{m :Outer} -> m.Carrier)"
        )),
        "s"
    );
    // Against a closed base whose piece is `Str`, a `Number` return never holds.
    let closed = run(&wrapped("(FN :{m :StrCounter} -> Number)"));
    assert!(
        closed.contains("can never satisfy its ascription"),
        "{closed}"
    );
    // A base solved to the signature's rigid `Outer` has no piece the return names.
    let rigid = run(&wrapped(
        "(FN FOR ALL #{Outer: Counter} :{m :Outer} -> Number)",
    ));
    assert!(
        rigid.contains("can never satisfy its ascription"),
        "{rigid}"
    );
}

/// A type name a `USING … SCOPE` surfaces, which its signature leaves abstract, leaves its block
/// read through its bound: a callable's return check outside the block reads no name only the
/// block binds, whether the operand is held in place or bound by a `LET`. The parameter's pin is
/// what the return needs of the name.
#[test]
fn a_surfaced_type_name_leaves_its_block_read_through_its_bound() {
    let shaped = "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
                  MODULE m = (LET s = 5)\n";
    for (operand, bound) in [("(n :! Shaped)", ""), ("k", "  LET k = (n :! Shaped)\n")] {
        let source = format!(
            "{shaped}EXPR #(OPEN n :(Shaped WITH {{Shape = Number}})) -> Number = #(\n\
             {bound}  USING {operand} SCOPE (\n\
             \x20   LET x :Shape = s\n\
             \x20   x))\n\
             PRINT (OPEN m)"
        );
        assert_eq!(run(&source), "5", "{source}");
    }
}
