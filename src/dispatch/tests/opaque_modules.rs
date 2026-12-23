//! A module bound over an opaque value: a member whose binder the load holds at an erased type is
//! born at that type, at the run as at the load
//! ([`born_opaque`](crate::elaborate::born_opaque)), so the module is exactly `SIG (s: Any)` and
//! every use of it agrees with the type the load gave it. Its member stays opaque.

use super::run;

/// The bindings every test here reads: `m` is bound over `box.p`, a value read at `Any`.
const HEADER: &str = "\
SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
SIG HasNumber = #[(VAL s :Number)]
SIG HasAny = #[(VAL s :Any)]
EXPR #(DOUBLE n :Number) -> Number = #(n)
EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> Elt = #(x)
LET box :{p :Any} = {p = 5}
MODULE m = (LET s = box.p)";

fn under_header(body: &str) -> String {
    run(&format!("{HEADER}\n{body}"))
}

/// The run signs `m` at the erased type the load holds `s` at, not at what `box.p` carries, so a
/// `:!` at `Shaped` pins `Shape` at `Any`.
#[test]
fn a_member_bound_to_an_opaque_value_is_born_at_its_erased_type() {
    assert_eq!(
        under_header("PRINT m\nPRINT (m :! Shaped)"),
        "SIG (s: Any)\nSIG FOR ALL #{Shape: Any} (s: Shape) WITH {Shape = Any}"
    );
}

/// The member stays opaque: reading it where a `Number` is asked for is refused at load.
#[test]
fn a_member_bound_to_an_opaque_value_stays_opaque() {
    assert_eq!(
        under_header("PRINT (DOUBLE m.s)"),
        "load: <test>:8:7: no overload of `DOUBLE _` admits this argument:\n  Any, which can \
         never satisfy Number\n  `m.s` at <test>:8:15 is read at a type that hides what it holds"
    );
}

/// Every use the run checks against the type the load gave `m` agrees with it: each holds `m` at
/// `SIG (s: Any)`, or its view.
#[test]
fn each_use_of_a_module_over_an_opaque_value_holds_it_at_its_erased_type() {
    let cases = [
        ("LET k = m\nPRINT k", "SIG (s: Any)"),
        ("PRINT [m]", "[SIG (s: Any)]"),
        ("PRINT {q = m}", "{q = SIG (s: Any)}"),
        ("PRINT (m :| Shaped)", "SIG (Shape: Shape, s: Shape)"),
        ("PRINT (m :! Module)", "SIG (s: Any)"),
        ("PRINT (KEEP m)", "SIG (s: Any)"),
        (
            "LET k :(Shaped WITH {Shape = Any}) = m\nPRINT k",
            "SIG FOR ALL #{Shape: Any} (s: Shape) WITH {Shape = Any}",
        ),
        (
            "EXPR FOR ALL #[Elt] #(SAME a :Elt b :Elt) -> Number = #(1)\n\
             MODULE k = (LET s = 1)\nPRINT (SAME (k :| HasAny) m)",
            "1",
        ),
    ];
    for (body, printed) in cases {
        assert_eq!(under_header(body), printed, "{body}");
    }
}

/// A module over an opaque parameter, passed through a `:Module` slot the load does not follow, is
/// `SIG (s: Any)` at the run, so the `:!` asking for `s` at `Number` faults.
#[test]
fn a_module_over_an_opaque_parameter_never_satisfies_a_member_at_number() {
    let source = "\
SIG HasNumber = #[(VAL s :Number)]
EXPR #(DOUBLE n :Number) -> Number = #(n)
EXPR #(OPEN n :Module) -> Number = #(DOUBLE (n :! HasNumber).s)
EXPR #(LAUNDER box :{p :Any}) -> Number = #(
  MODULE m OVER #[box] = ((LET s = box.p))
  OPEN m)
PRINT (LAUNDER {p = 1})";
    assert_eq!(
        run(source),
        "error: <test>:3:45: this value is SIG (s: Any), which can never satisfy its ascription \
         SIG (s: Number)\n  in :(FN :{n :Module} -> Number) (OPEN m) at <test>:6:3\n  in \
         :(FN :{box :{p :Any}} -> Number) (LAUNDER {p = 1}) at <test>:7:7"
    );
}

/// `(MK 5)` and `(MK box.p)` build modules of equal content, but the second states `s` at `Any`,
/// so their views at `Shaped` have two carriers and `va.Shape` does not admit `vb.s`. The load
/// does not follow the modules a generic call builds, so the run faults.
#[test]
fn views_over_equal_content_one_opaque_have_two_carriers() {
    let source = "\
SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR FOR ALL #[Elem] #(MK x :Elem) -> Shaped = #(
  MODULE made OVER #[x] = ((LET s = x)))
LET box :{p :Any} = {p = 5}
LET va = ((MK 5) :| Shaped)
LET vb = ((MK box.p) :| Shaped)
EXPR #(TAKE v :(va.Shape)) -> Str = #(\"taken\")
PRINT (TAKE va.s)
PRINT (TAKE vb.s)";
    assert_eq!(
        run(source),
        "error: <test>:9:7: no overload of `TAKE _` admits this argument:\n  Shape, which can never \
         satisfy Shape\n  these are two different carriers, both named `Shape`"
    );
}
