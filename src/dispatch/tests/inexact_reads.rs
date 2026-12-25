//! Reads through a module the load cannot sign: a `MODULE` binder whose members it cannot all
//! fix is exactly the type it carries, bound at its statement, and a path or a member read through
//! it reads what the run binds, refused at load where its body's text decides.

use super::run;
use super::statics::{loaded, slot};

/// A path through a retype read in a nested body, where an alias of the retype's class names the
/// class itself in its application: the class is read off its own recipe, never the alias, so the
/// read settles, and a value nothing says is the class's refuses the load.
#[test]
fn a_class_read_through_an_alias_of_its_application_is_read_once() {
    let source = |held: &str| {
        format!(
            "PRINT \"before\"\n\
             SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
             EXPR #(GO p :Shaped) -> Str = #(\n  \
             LET r1 = (p :! Shaped)\n  \
             MODULE user OVER #[r1] = (\n    \
             LET b :(r1.Shape) = {held})\n  \
             PRINT user.b)\n\
             MODULE ma = (LET s = 1)\n\
             PRINT (GO ma)"
        )
    };
    assert_eq!(run(&source("r1.s")), "before\n1\n1");
    assert_eq!(
        run(&source("\"s\"")),
        "load: <test>:5:28: this value is Str, which may not satisfy its annotation Shape"
    );
}

/// A `MODULE` binder whose members the load cannot all fix is exactly the type it carries, which
/// the run binds at its statement: it solves a call's variable, through a nested chain, a retype
/// read in a body, a record field's member, a nested module and a generic body's binding.
#[test]
fn an_inexact_module_binder_is_the_type_it_carries() {
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         PRINT (READ ma)"),
        "1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         MODULE mb = (LET inner = ma)\n\
         PRINT (READ (mb.inner :! Shaped))"),
        "1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         LET r1 = (ma :! Shaped)\n\
         MODULE user = (\n  \
         LET b :(r1.Shape) = r1.s)\n\
         PRINT user.b"),
        "1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         LET q :Module = ma\n\
         LET r1 = (q :! Shaped)\n\
         MODULE user = (\n  \
         LET b :(r1.Shape) = r1.s)\n\
         PRINT user.b"),
        "1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         LET r1 = (ma :! Shaped)\n\
         EXPR #(FF x :Number) -> Number = #(\n  \
         LET b :(r1.Shape) = r1.s\n  \
         x)\n\
         PRINT (FF 1)"),
        "1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         EXPR #(REC n :Number) -> :{x :(Number | Null)} = #({x = n})\n\
         MODULE mc = (LET s = (REC 1).x)\n\
         PRINT mc\n\
         PRINT (READ mc)\n\
         MODULE mb = (LET inner = mc)\n\
         PRINT (READ (mb.inner :! Shaped))"),
        "SIG (s: Number)\n\
         1\n\
         1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE outer = (\n  \
         MODULE inner = (LET s = (WIDE 1)))\n\
         PRINT (READ outer.inner)\n\
         PRINT (READ (outer.inner :! Shaped))\n\
         PRINT outer.inner.s"),
        "1\n\
         1\n\
         1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         EXPR #(PICK y :Number) -> :(Number | Str) = #(y)\n\
         EXPR FOR ALL #[Item] #(SUBJECT y :Item) -> Str = #(\n  \
         MODULE m OVER #[y] = (LET s = (MATCH y WITH #{:Number: (PICK it), _: (\"s\")}))\n  \
         PRINT (READ m))\n\
         SUBJECT 1"),
        "1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         EXPR #(PICK y :Number) -> :(Number | Str) = #(y)\n\
         EXPR FOR ALL #[Item] #(SUBJECT y :Item) -> Str = #(\n  \
         MODULE m OVER #[y] = (LET s = (MATCH y WITH #{:Number: (PICK it), _: (\"s\")}))\n  \
         MODULE mb OVER #[m] = (LET inner = m)\n  \
         PRINT (READ (mb.inner :! Shaped)))\n\
         SUBJECT 1"),
        "1"
    );
}

/// A path through a retype hiding a head parameter reads the pin its source's module shows: a
/// retype held as a member, a header over a module holding one, a parameter's retype, a module
/// held at `Module`, a call the load cannot unfold, and every module exact, which the load closes.
#[test]
fn a_class_closes_through_the_type_its_content_shows() {
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         MODULE mb = (LET inner = (ma :! Shaped))\n\
         PRINT (READ mb.inner)"),
        "1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         SIG Outer = #[(VAL inner :Shaped)]\n\
         MODULE mb = (LET inner = ma)\n\
         LET o = (mb :! Outer)\n\
         PRINT (READ o.inner)"),
        "1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         SIG Outer = #[(VAL inner :Shaped)]\n\
         MODULE mb = (\n  \
         LET inner = ma\n  \
         LET w = (WIDE 2))\n\
         LET o = (mb :! Outer)\n\
         PRINT (READ o.inner)"),
        "1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         EXPR #(GO p :Shaped) -> Str = #(\n  \
         MODULE mb OVER #[p] = (LET inner = (p :! Shaped))\n  \
         PRINT (READ mb.inner))\n\
         PRINT (GO ma)"),
        "1\n1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         LET q :Module = ma\n\
         PRINT (READ q)"),
        "1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         SIG Outer = #[(VAL inner :Shaped)]\n\
         EXPR #(MK x :(Number | Str) LEFT n :Number) -> Shaped = #(MATCH n WITH #{\n  \
         0: (MODULE m OVER #[x] = (LET s = x)), _: (MK x LEFT (n - 1))})\n\
         LET mz = (MK (WIDE 1) LEFT 1)\n\
         MODULE mb = (LET inner = mz)\n\
         LET o = (mb :! Outer)\n\
         PRINT (READ o.inner)"),
        "1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         EXPR #(GO p :Shaped) -> Str = #(PRINT (READ (p :! Shaped)))\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         PRINT (GO ma)"),
        "1\n1"
    );
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE ma = (LET s = 1)\n\
         SIG Outer = #[(VAL inner :Shaped)]\n\
         MODULE mb = (LET inner = ma)\n\
         LET o = (mb :! Outer)\n\
         PRINT (READ o.inner)\n\
         LET z :(o.inner.Shape) = 5\n\
         PRINT z"),
        "1\n\
         5"
    );
    assert_eq!(
        run("PRINT \"before\"\n\
         SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE ma = (LET s = 1)\n\
         SIG Outer = #[(VAL inner :Shaped)]\n\
         MODULE mb = (LET inner = ma)\n\
         LET o = (mb :! Outer)\n\
         LET z :(o.inner.Shape) = \"s\"\n\
         PRINT z"),
        "load: <test>:8:1: this value is Str, which can never satisfy its annotation Number"
    );
}

/// A `MODULE` body's value members are its text's: a read of one it never binds refuses the load
/// whatever its members carry, at any depth of a chain, as a type member's read does.
#[test]
fn a_value_member_a_body_never_binds_refuses_the_load() {
    assert_eq!(
        run("PRINT \"before\"\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         PRINT \"mid\"\n\
         PRINT ma.t"),
        "load: <test>:5:7: Module has no member t"
    );
    assert_eq!(
        run("PRINT \"before\"\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         MODULE inner = (LET zero = 0)\n\
         MODULE outer = (\n  \
         LET held = inner\n  \
         LET s = (WIDE 1))\n\
         PRINT outer.held.t"),
        "load: <test>:7:7: SIG (zero: Number) has no member t"
    );
    assert_eq!(
        run("PRINT \"before\"\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         MODULE inner = (LET Zero = Number)\n\
         MODULE outer = (\n  \
         LET held = inner\n  \
         LET s = (WIDE 1))\n\
         PRINT \"mid\"\n\
         LET z :(outer.held.Zero) = \"s\"\n\
         PRINT z"),
        "load: <test>:8:1: this value is Str, which can never satisfy its annotation Number"
    );
    assert_eq!(
        run("PRINT \"before\"\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         MODULE inner = (LET Zero = Number)\n\
         MODULE outer = (\n  \
         LET held = inner\n  \
         LET s = (WIDE 1))\n\
         LET z :(outer.held.Foo) = 1\n\
         PRINT z"),
        "load: <test>:7:7: Module has no member Foo"
    );
    assert_eq!(
        run("PRINT \"before\"\n\
         EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Number = #(\n  \
         MODULE inner = (LET Zero = Number)\n  \
         MODULE made OVER #[x inner] = (\n    \
         LET first = x\n    \
         LET held = inner)\n  \
         LET z :(made.held.Zero) = \"s\"\n  \
         1)\n\
         PRINT \"mid\"\n\
         PRINT (SUBJECT 1)"),
        "load: <test>:7:3: this value is Str, which can never satisfy its annotation Number"
    );
    assert_eq!(
        run("PRINT \"before\"\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         MODULE outer = (\n  \
         MODULE inner = (LET Zero = Number)\n  \
         LET s = (WIDE 1))\n\
         PRINT \"mid\"\n\
         LET z :(outer.inner.Zero) = \"s\"\n\
         PRINT z"),
        "load: <test>:7:1: this value is Str, which can never satisfy its annotation Number"
    );
}

/// A type member a `:Module` parameter's module lacks, where the run makes the call's instance,
/// faults at the call, worded under its binding.
#[test]
fn a_type_member_a_run_bound_module_lacks_faults_at_the_call() {
    assert_eq!(
        run("SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
         EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
         EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
         MODULE ma = (LET s = (WIDE 1))\n\
         PRINT \"before\"\n\
         EXPR #(MISSING m :Module) -> Number = #(\n  \
         LET Ks = :(m.Missing)\n  \
         1)\n\
         PRINT (MISSING ma)"),
        "before\n\
         error: <test>:7:12: SIG (s: Number) has no member Missing\n  \
         in :(FN :{m :Module} -> Number) (MISSING ma) at <test>:9:7"
    );
}

/// An `EVAL` whose code ends in a module the code binds checks its result through the module's
/// bound: no question outside the code reads a name the code binds.
#[test]
fn an_eval_s_code_ending_in_a_module_reads_it_through_its_bound() {
    assert_eq!(
        run("LET bad = #(MODULE built = (LET sample = missing))\n\
         LET v = (EVAL bad -> Number)\n\
         PRINT \"x\""),
        "load: <test>:2:9: this `EVAL`'s code returns Module, which can never satisfy its declared return Number"
    );
}

/// A tail call to a member read off a module the load cannot see is refused: nothing says what the
/// member takes. A signature declaring the member quantified loads, and the call decides its route.
#[test]
fn a_call_to_a_member_of_a_module_is_licensed_by_its_signature() {
    let source = |declared: &str| {
        format!(
            "SIG Keeps = #[(VAL inner :(FN FOR ALL #[Tee] :{{y :Tee}} -> Tee))]\n\
             EXPR FOR ALL #[Elt] #(USE x :Elt WITH p :{declared}) -> Elt = #(\n  \
             p.inner {{y = x}}\n\
             )\n\
             MODULE holder = (LET inner = (FN FOR ALL #[Tee] :{{y :Tee}} -> Tee = #(y)))\n\
             PRINT (USE 5 WITH holder)"
        )
    };
    let unseen = run(&source("Module"));
    assert!(
        unseen.starts_with("load: ") && unseen.contains("may not be read by :{y :Elt}"),
        "{unseen}"
    );
    assert_eq!(run(&source("Keeps")), "5");
}

/// A member read off an inexact module contributes what the module carries: `SHOW` selects its
/// `LIST OF Number` overload.
#[test]
fn a_member_of_an_inexact_module_contributes_what_it_carries() {
    assert_eq!(
        run("EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
             MODULE ma = (LET s = (WIDE 1))\n\
             EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :(LIST OF Elt) = #([x])\n\
             EXPR #(SHOW xs :(LIST OF Number)) -> Str = #(\"numbers\")\n\
             EXPR #(SHOW xs :(LIST OF (Number | Str))) -> Str = #(\"mixed\")\n\
             PRINT (SHOW (BOX ma.s))"),
        "numbers"
    );
}

/// Two spellings of one inexact module are one path class: an annotation at a path through one,
/// over a member read through the other, is settled at load.
#[test]
fn an_alias_of_an_inexact_module_settles_an_annotation_at_load() {
    let source = "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
                  EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
                  MODULE ma = (LET s = (WIDE 1))\n\
                  LET q = ma\n\
                  LET r1 = (ma :! Shaped)\n\
                  LET r2 = (q :! Shaped)\n\
                  LET x :(r1.Shape) = r2.s\n";
    loaded(source, |program| {
        let shape = program.shape();
        let annotation = shape
            .annotation(slot(program, shape, "x"))
            .expect("`x` is annotated");
        assert!(program.facts().settled(shape, shape.site(annotation)));
    });
    assert_eq!(run(&format!("{source}PRINT x")), "1");
}
