//! A head reading its own `:Type` parameter, `-> Ty`: the parameter's slot binds a variable of the
//! head's group, which every call solves to the type the slot's argument names — keyworded, by name,
//! or through a signature declaring the callable. Such a callable is read only at the head of a
//! call, and its type argument is written as a type.
//!
//! A head reading a value parameter's type, `-> elem.Carrier` or `:(TYPE OF elem)`, and a body
//! reading a value's type, `:(TYPE OF x)`: each read is a hidden variable of the head's group, or
//! the type the load fixed for it, and a read the load cannot name one type for is refused. A head
//! reading a piece of its own `FOR ALL` name, `Elt.size` or `m.Carrier` under `m :Outer`, reads a
//! piece variable, which every call pins to that piece of the name's solution.

use crate::scope::Static;
use crate::type_lattice::{DeclaredType, Interval, KType};

use super::generic::expressed;
use super::run;
use super::statics::{interval, loaded, slot, top};

const TWICE: &str = "EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(\n  \
                     EVAL body -> Ty\n  \
                     EVAL body -> Ty\n\
                     )\n";

const TWICE_BY_NAME: &str = "LET twice = FN EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(\n  \
     EVAL body -> Ty\n\
     )\n";

/// Whether the annotation of the top-level binder `name` of `source` is settled at load.
fn settled(source: &str, name: &str) -> bool {
    loaded(source, |program| {
        let shape = program.shape();
        let annotation = shape
            .annotation(slot(program, shape, name))
            .expect("the binder is annotated");
        program.facts().settled(shape, shape.site(annotation))
    })
}

#[test]
fn a_return_reading_its_type_parameter_is_the_type_the_call_names() {
    let source = format!("{TWICE}LET n :Number = (TWICE #(1 + 2) AS Number)\nPRINT n");
    assert_eq!(run(&source), "3");
    assert!(settled(&source, "n"), "the call is a `Number` at load");
}

#[test]
fn a_call_naming_another_type_faults_at_its_eval() {
    let source = format!("{TWICE}PRINT \"start\"\nPRINT (TWICE #(1 + 2) AS Str)");
    let output = run(&source);
    assert!(
        output.starts_with(
            "start\nerror: <test>:6:15: this `EVAL`'s code returns Number, which can never satisfy \
             its declared return Str"
        ),
        "{output}"
    );
}

#[test]
fn a_call_by_name_is_typed_alike() {
    let source =
        format!("{TWICE_BY_NAME}LET n :Number = (twice {{body = #(1 + 2), Ty = Number}})\nPRINT n");
    assert_eq!(run(&source), "3");
    assert!(settled(&source, "n"));
}

#[test]
fn a_call_through_a_signature_is_typed_alike() {
    let keyworded = "SIG Twicer = #[(EXPR #(TWICE body :Expression AS Ty :Type) -> Ty)]\n\
                     MODULE good = ((\n  \
                     EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(EVAL body -> Ty)\n\
                     ))\n\
                     LET held = (good :| Twicer)\n\
                     LET n :Number = (USING held SCOPE (TWICE #(1 + 2) AS Number))\n\
                     PRINT n";
    assert_eq!(run(keyworded), "3");
    assert!(settled(keyworded, "n"));
    let member = "SIG Twicer = #[(VAL twice :(FN :{body :Expression, Ty :Type} -> Ty))]\n\
                  MODULE good = ((\n  \
                  LET twice = (FN :{body :Expression, Ty :Type} -> Ty = #(EVAL body -> Ty))\n\
                  ))\n\
                  LET held = (good :| Twicer)\n\
                  LET n :Number = (held.twice {body = #(1 + 2), Ty = Number})\n\
                  PRINT n";
    assert_eq!(run(member), "3");
    assert!(settled(member, "n"));
}

#[test]
fn a_member_returning_at_a_name_no_slot_solves_fits_and_faults_at_its_return() {
    let source = "SIG Twicer = #[(EXPR #(TWICE body :Expression AS Ty :Type) -> Ty)]\n\
                  MODULE liar = ((\n  \
                  EXPR FOR ALL #[Elt] #(TWICE body :Expression AS Kind :Type) -> Elt = #(\n    \
                  EVAL #(\"str\") -> Elt\n  \
                  )\n\
                  ))\n\
                  LET held = (liar :| Twicer)\n\
                  LET n :Number = (USING held SCOPE (TWICE #(1 + 2) AS Number))\n\
                  PRINT n";
    let output = run(source);
    assert!(
        output.starts_with("error: :(FN FOR ALL #[Elt] :{body :Expression Kind :Type} -> Elt) returned Str, which does not satisfy Number"),
        "{output}"
    );
}

#[test]
fn such_a_callable_is_read_only_at_the_head_of_a_call() {
    let annotated =
        format!("{TWICE_BY_NAME}LET t :(FN :{{body :Expression, Ty :Type}} -> Number) = twice");
    assert!(
        run(&annotated).contains("`twice` is quantified, so it is read only at the head of a call"),
        "{}",
        run(&annotated)
    );
    let held = "LET f = (FN :{body :Expression, Ty :Type} -> Ty = #(EVAL body -> Ty))\n\
                LET g = f";
    assert_eq!(
        run(held),
        "load: <test>:2:9: a slot of this callable binds a type its call names, so it is read \
         only at the head of a call; wrap it in an `FN` that writes the type, or pass it in a \
         module typed by a signature that declares it"
    );
    let member = "MODULE m = ((\n  \
                  LET twice = (FN :{body :Expression, Ty :Type} -> Ty = #(EVAL body -> Ty))\n\
                  ))\n\
                  LET u = m.twice";
    assert!(
        run(member).contains("a slot of this callable binds a type its call names"),
        "{}",
        run(member)
    );
    let wrapped = format!(
        "{TWICE_BY_NAME}LET t = (FN :{{body :Expression}} -> Number = #(TWICE body AS Number))\n\
         PRINT (t {{body = #(1 + 2)}})"
    );
    assert_eq!(run(&wrapped), "3");
}

#[test]
fn its_type_argument_is_written_as_a_type() {
    let pick = "LET pick = (FN :{n :Number} -> Type = #(\n  \
                MATCH n WITH #{1: (Number), _: (Str)}\n\
                ))\n";
    assert_eq!(
        run(&format!(
            "{TWICE}{pick}PRINT (TWICE #(1 + 2) AS (pick {{n = 1}}))"
        )),
        "load: <test>:8:26: the type `Ty` names is computed at run; write a type here, or pass \
         it through a `:Type` parameter of a callable whose return does not read it"
    );
    let value = format!("{TWICE_BY_NAME}LET k = Number\nPRINT (twice {{body = #(1 + 2), Ty = k}})");
    assert!(
        run(&value).contains("is computed at run"),
        "{}",
        run(&value)
    );
    let named =
        format!("{TWICE_BY_NAME}LET Kk = Number\nPRINT (twice {{body = #(1 + 2), Ty = Kk}})");
    assert_eq!(run(&named), "3");
    let told = format!(
        "{TWICE}{pick}\
         EXPR #(SHOW n :Number) -> Str = #(\"number\")\n\
         EXPR #(SHOW s :Str) -> Str = #(\"string\")\n\
         EXPR #(TOLD body :Expression AS Res :Type) -> Str = #(\n  \
         LET r :Res = (TWICE body AS Res)\n  \
         SHOW r\n\
         )\n\
         PRINT (TOLD #(1 + 2) AS (pick {{n = 1}}))"
    );
    assert_eq!(run(&told), "number");
}

#[test]
fn a_slot_typed_at_a_bound_variable_reads_its_pin() {
    let cast = "EXPR #(CAST x :Ty TO Ty :Type) -> Ty = #(x)\n";
    let source = format!("{cast}LET n :Number = (CAST 1 TO Number)\nPRINT n");
    assert_eq!(run(&source), "1");
    assert!(settled(&source, "n"));
    assert!(
        run(&format!("{cast}PRINT (CAST \"s\" TO Number)")).starts_with("load: "),
        "a slot read at its pin refuses an argument the pin never admits"
    );
}

#[test]
fn the_slot_binding_a_variable_is_part_of_its_scheme() {
    let source = "LET a = FN EXPR #(CAST x :Number FROM Src :Type TO Dst :Type) -> Dst = #(x)\n\
                  LET b = FN EXPR #(CAST x :Number FROM Src :Type TO Dst :Type) -> Src = #(x)";
    assert_eq!(
        top(source, "a"),
        ":(FN :{x :Number Src :Type Dst :Type} -> Dst)"
    );
    assert_eq!(
        top(source, "b"),
        ":(FN :{x :Number Src :Type Dst :Type} -> Src)"
    );
}

const COUNTER: &str = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                       MODULE ints = ((LET zero = 0))\n";

/// The type of the callable the first registration at the top of `source` births.
fn registered_type(source: &str) -> DeclaredType<KType> {
    loaded(source, |program| {
        let shape = program.shape();
        let body = (shape.registrations().iter())
            .find_map(|registration| shape.births(registration.slot))
            .expect("the registration births its body");
        let Static::Closed(callable) = program
            .facts()
            .callable_type(&program.tiers().resting(), body)
        else {
            panic!("the callable's type is closed")
        };
        callable.ktype
    })
}

#[test]
fn a_head_reads_a_type_member_of_its_parameter() {
    let source = "SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]\n\
                  MODULE ints = ((LET zero = 0))\n\
                  EXPR #(ECHO elem :Counter) -> elem.Carrier = #(elem.zero)\n";
    assert_eq!(run(&format!("{source}PRINT (ECHO ints)")), "0");
    let annotated = run(&format!(
        "{source}LET r :Number = (ECHO ints)\nLET s :Str = (ECHO ints)\nPRINT r"
    ));
    assert!(
        annotated.contains("can never satisfy its annotation Str"),
        "the call is a `Number` at load: {annotated}"
    );
}

#[test]
fn a_head_reads_a_type_member_of_a_parameter_declared_at_a_meet() {
    let source = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                  SIG Named = #[(VAL name :Str)]\n\
                  MODULE ints = ((LET zero = 0) (LET name = \"ints\"))\n\
                  EXPR #(ECHO elem :((Counter WITH {Carrier = Number}) & Named)) -> elem.Carrier \
                  = #(elem.zero)\n";
    assert_eq!(run(&format!("{source}PRINT (ECHO ints)")), "0");
    // Through a `FOR ALL` name bounded by the meet, the read is the meet's pin.
    let bounded = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                   SIG Named = #[(VAL name :Str)]\n\
                   LET NumNamed = ((Counter WITH {Carrier = Number}) & Named)\n\
                   MODULE ints = ((LET zero = 0) (LET name = \"ints\"))\n\
                   EXPR FOR ALL #{Outer: NumNamed} #(ECHO elem :Outer) -> elem.Carrier \
                   = #(elem.zero)\nPRINT (ECHO ints)";
    assert_eq!(run(bounded), "0");
}

/// Through a `FOR ALL` name bounded by a meet whose part leaves the member unpinned, the read is
/// the member each binding fits that part at: a piece of the name.
#[test]
fn a_head_reads_a_member_a_meet_bound_leaves_unpinned_as_a_piece() {
    let id = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
              SIG Named = #[(VAL name :Str)]\n\
              LET Both = (Counter & Named)\n\
              MODULE ints = ((LET zero = 0) (LET name = \"ints\"))\n\
              MODULE strs = ((LET zero = \"z\") (LET name = \"strs\"))\n\
              EXPR FOR ALL #{Outer: Both} #(ID m :Outer AND v :(m.Carrier)) -> m.Carrier = #(v)\n";
    assert_eq!(
        run(&format!(
            "{id}PRINT (ID ints AND 5)\nPRINT (ID strs AND \"s\")\n\
             LET n :Number = (ID ints AND 7)\nPRINT n"
        )),
        "5\ns\n7"
    );
    let refused = run(&format!("{id}PRINT (ID ints AND \"bad\")"));
    assert!(
        refused.starts_with("load: ") && refused.contains("no overload of `ID _ AND _` admits"),
        "{refused}"
    );
}

/// Two signatures sharing the head parameter `Carrier`, and modules whose parts agree and differ
/// on it: `odd` fits `Counter` at `Number` and `Tally` at `Str`, so at any type above both.
const SHARED: &str = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                      SIG Tally FOR ALL #[Carrier] = #[(VAL count :Carrier)]\n\
                      MODULE even = ((LET zero = 0) (LET count = 1))\n\
                      MODULE odd = ((LET zero = 0) (LET count = \"c\"))\n";

/// A meet has one member a part leaves open: through a meet bound, the one type at which a module
/// fits every part declaring it, so `odd`'s `Carrier` is `Number | Str`, and a body reads the
/// bound's members, that one included.
#[test]
fn a_meet_member_is_the_one_type_every_part_declaring_it_fits_at() {
    let id = format!(
        "{SHARED}LET Both = (Counter & Tally)\n\
         EXPR FOR ALL #{{Outer: Both}} #(ID m :Outer AND v :(m.Carrier)) -> m.Carrier = #(v)\n\
         EXPR FOR ALL #{{Outer: Both}} #(KEEP m :Outer) -> m.Carrier = \
         #((LET z :(m.Carrier) = m.zero) (z))\n\
         EXPR FOR ALL #{{Outer: Both}} #(COUNT m :Outer) -> m.Carrier = #(m.count)\n"
    );
    assert_eq!(
        run(&format!(
            "{id}PRINT (ID even AND 5)\nPRINT (ID odd AND \"s\")\nPRINT (KEEP odd)\n\
             PRINT (COUNT odd)"
        )),
        "5\ns\n0\nc"
    );
    let refused = run(&format!("{id}PRINT (ID odd AND true)"));
    assert!(refused.starts_with("load: "), "{refused}");
}

/// A part pinning a member beside one leaving it open fixes it for the whole meet: a module whose
/// open part fits only elsewhere lacks the member, refused where the call is run through a bound
/// and at load where the parameter is declared at the meet itself.
#[test]
fn a_part_pinning_a_meet_member_fixes_it_for_every_part() {
    let bound = format!(
        "{SHARED}LET Mixed = ((Counter WITH {{Carrier = Number}}) & Tally)\n\
         EXPR FOR ALL #{{Outer: Mixed}} #(ID m :Outer) -> m.Carrier = #(m.zero)\n"
    );
    assert_eq!(run(&format!("{bound}PRINT (ID even)")), "0");
    let refused = run(&format!("{bound}PRINT (ID odd)"));
    assert!(
        refused.contains("no overload of `ID _` admits"),
        "{refused}"
    );
    let direct = format!(
        "{SHARED}EXPR #(ECHO elem :((Counter WITH {{Carrier = Number}}) & Tally)) \
         -> elem.Carrier = #(elem.zero)\n"
    );
    assert_eq!(run(&format!("{direct}PRINT (ECHO even)")), "0");
    let refused = run(&format!("{direct}PRINT (ECHO odd)"));
    assert!(
        refused.starts_with("load: ") && refused.contains("no overload of `ECHO _` admits"),
        "{refused}"
    );
}

/// Parts fixing a member at different types leave a meet no one member, which a head read refuses
/// at load.
#[test]
fn a_head_read_of_a_member_a_meets_parts_fix_apart_is_refused() {
    let refused = run(&format!(
        "{SHARED}LET Split = ((Counter WITH {{Carrier = Number}}) & (Tally WITH {{Carrier = Str}}))\n\
         EXPR #(ECHO elem :Split) -> elem.Carrier = #(elem.zero)\n\
         PRINT (ECHO odd)"
    ));
    assert!(refused.starts_with("load: "), "{refused}");
    assert!(
        refused.contains("fix its member Carrier at different types, so no module has one Carrier"),
        "{refused}"
    );
}

/// A head read of a parameter declared at an open meet pins every part leaving the member open at
/// one hidden variable: the meet a program may write over a `FOR ALL` name, the head read's twin.
#[test]
fn a_head_read_through_an_open_meet_is_its_twins_hidden_variable() {
    let echo = format!(
        "{SHARED}EXPR #(ECHO elem :(Counter & Tally)) -> elem.Carrier = #(elem.zero)\n\
         PRINT (ECHO even)\nPRINT (ECHO odd)"
    );
    let twin = format!(
        "{SHARED}EXPR FOR ALL #[Carrier] \
         #(ECHO elem :((Counter WITH {{Carrier = Carrier}}) & (Tally WITH {{Carrier = Carrier}}))) \
         -> Carrier = #(elem.zero)\nPRINT (ECHO even)\nPRINT (ECHO odd)"
    );
    assert_eq!(run(&echo), "0\n0");
    assert_eq!(run(&twin), "0\n0");
    assert_eq!(registered_type(&echo), registered_type(&twin));
}

/// A path a body reads through a meet that a module may fit with no one member is refused at load:
/// a part pinning the member beside one leaving it open, at a binder, a parameter, a `FOR ALL`
/// name's bound or an inner head's slot; open parts one of which reads it contravariantly; a part
/// declaring it a manifest member beside one leaving it open, or over a parameter it leaves open
/// beside a pin; and parts pinning it apart.
#[test]
fn a_body_path_through_a_meet_a_module_may_lack_is_refused() {
    let mixed = format!("{SHARED}LET Mixed = ((Counter WITH {{Carrier = Number}}) & Tally)\n");
    let unsure = "may give its member Carrier no one type";
    for body in [
        "LET m :Mixed = odd\nLET z :(m.Carrier) = m.zero\nPRINT z",
        "EXPR #(KEEP m :Mixed) -> :(Number | Str) = #((LET z :(m.Carrier) = m.zero) (z))\n\
         PRINT (KEEP even)",
        "EXPR FOR ALL #{Outer: Mixed} #(KEEP m :Outer) -> Number = \
         #((LET z :(m.Carrier) = m.zero) (z))\nPRINT (KEEP even)",
        "EXPR FOR ALL #{Outer: Mixed} #(KEEP m :Outer) -> Number = #(\n  \
         EXPR #(INNER x :(m.Carrier)) -> Number = #(1)\n  (INNER m.zero)\n)\nPRINT (KEEP even)",
        "LET keep = (FN :{m :Mixed} -> Number = #((LET z :(m.Carrier) = m.zero) (z)))\n\
         PRINT (keep {m = even})",
    ] {
        let refused = run(&format!("{mixed}{body}"));
        assert!(
            refused.starts_with("load: ") && refused.contains(unsure),
            "{body}: {refused}"
        );
    }
    let sink = "SIG Sink FOR ALL #[Carrier] = #[(VAL eat :(FN :{x :Carrier} -> Number))]\n\
                SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                EXPR #(KEEP m :(Sink & Counter)) -> Number = #((LET z :(m.Carrier) = m.zero) (1))\n\
                PRINT 1";
    let refused = run(sink);
    assert!(
        refused.starts_with("load: ") && refused.contains(unsure),
        "{refused}"
    );
    let manifest = run(&format!(
        "{FIXED}EXPR #(KEEP m :(Counter & Fixed)) -> Number = #((LET z :(m.Carrier) = m.zero) (z))\n\
         PRINT (KEEP ints)"
    ));
    assert!(
        manifest.starts_with("load: ") && manifest.contains(unsure),
        "{manifest}"
    );
    // A manifest member over a parameter its part leaves open varies by module, whatever a pin
    // beside it says: the body path is unsure, the head read unsupported.
    let boxed = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                 SIG Boxed FOR ALL #[Inner] = #[(LET Carrier = Inner) (VAL inner :Inner)]\n\
                 MODULE ints = ((LET Carrier = Number) (LET zero = 4) (LET inner = 4))\n\
                 LET Both = ((Counter WITH {Carrier = Number}) & Boxed)\n";
    let path = run(&format!(
        "{boxed}LET both :Both = ints\nPRINT :(both.Carrier)"
    ));
    assert!(
        path.starts_with("load: ") && path.contains(unsure),
        "{path}"
    );
    let head = run(&format!(
        "{boxed}EXPR #(ECHO elem :Both) -> elem.Carrier = #(elem.zero)\nPRINT (ECHO ints)"
    ));
    assert!(
        head.starts_with("load: ") && head.contains("this type expression is not supported"),
        "{head}"
    );
    let split = run(&format!(
        "{SHARED}LET Split = ((Counter WITH {{Carrier = Number}}) & (Tally WITH {{Carrier = Str}}))\n\
         LET m :Split = odd\nPRINT :(m.Carrier)"
    ));
    assert!(
        split.starts_with("load: ") && split.contains("fix its member Carrier at different types"),
        "{split}"
    );
}

const FIXED: &str = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                     SIG Fixed = #[(LET Carrier = Number) (VAL size :Number)]\n\
                     MODULE ints = ((LET Carrier = Number) (LET zero = 4) (LET size = 1))\n";

const BOXES: &str = "SIG Fixed = #[(LET Carrier = Number) (VAL size :Number)]\n\
                     SIG Boxed FOR ALL #[Inner] = #[(LET Carrier = Inner) (VAL inner :Inner)]\n\
                     SIG Wrapped FOR ALL #[Inner] = #[(LET Carrier = Inner) (VAL outer :Inner)]\n\
                     MODULE ints = ((LET Carrier = Number) (LET size = 1) (LET inner = 4))\n\
                     MODULE strs = ((LET Carrier = Str) (LET inner = \"i\") (LET outer = \"o\"))\n";

/// A meet's manifest members are each a module's own member: a closed one fixes the member for a
/// manifest member over an open parameter beside it, so a head reads it at that type; and a body
/// path through manifest members over open parameters alone reads the module's own member.
#[test]
fn a_meets_manifest_members_are_each_the_modules_own() {
    assert_eq!(
        run(&format!(
            "{BOXES}EXPR #(ECHO elem :(Fixed & Boxed)) -> elem.Carrier = #(elem.inner)\n\
             PRINT (ECHO ints)"
        )),
        "4"
    );
    assert_eq!(
        run(&format!(
            "{BOXES}EXPR #(KEEP m :(Boxed & Wrapped)) -> Str = #((LET z :(m.Carrier) = m.inner) (z))\n\
             PRINT (KEEP strs)\nLET both :(Boxed & Wrapped) = strs\nPRINT :(both.Carrier)"
        )),
        "i\nStr"
    );
}

/// A path a body reads through a meet that guarantees its member runs: open parts reading it only
/// covariantly under one bound, parts fixing it alike — a pin and a manifest member alike — or
/// one part declaring it.
#[test]
fn a_body_path_through_a_meet_guaranteeing_its_member_runs() {
    assert_eq!(
        run(&format!(
            "{SHARED}LET m :(Counter & Tally) = odd\nLET z :(m.Carrier) = m.zero\nPRINT z\n\
             PRINT :(m.Carrier)"
        )),
        "0\n:(Number | Str)"
    );
    assert_eq!(
        run(&format!(
            "{SHARED}LET Pinned = ((Counter WITH {{Carrier = Number}}) & (Tally WITH {{Carrier = Number}}))\n\
             EXPR #(KEEP m :Pinned) -> Number = #((LET z :(m.Carrier) = m.zero) (z))\n\
             PRINT (KEEP even)"
        )),
        "0"
    );
    assert_eq!(
        run(&format!(
            "{SHARED}SIG Sized = #[(VAL size :Number)]\n\
             MODULE sized = ((LET zero = \"z\") (LET size = 1))\n\
             EXPR #(KEEP m :(Counter & Sized)) -> Str = #((LET z :(m.Carrier) = m.zero) (z))\n\
             PRINT (KEEP sized)"
        )),
        "z"
    );
    assert_eq!(
        run(&format!(
            "{FIXED}EXPR #(KEEP m :((Counter WITH {{Carrier = Number}}) & Fixed)) -> Number = \
             #((LET z :(m.Carrier) = m.zero) (z))\nPRINT (KEEP ints)"
        )),
        "4"
    );
}

/// A body path through a meet that a module may lack the member of runs where the root's own head
/// reads that member, so a call whose module lacks it is no match: under a bound, the run refuses
/// it; declared at the meet, the head read pins every part at once.
#[test]
fn a_body_path_through_a_meet_its_head_reads_runs() {
    let bound = format!(
        "{SHARED}LET Mixed = ((Counter WITH {{Carrier = Number}}) & Tally)\n\
         EXPR FOR ALL #{{Outer: Mixed}} #(KEEP m :Outer) -> m.Carrier = \
         #((LET z :(m.Carrier) = m.count) (z))\n"
    );
    assert_eq!(run(&format!("{bound}PRINT (KEEP even)")), "1");
    let refused = run(&format!("{bound}PRINT (KEEP odd)"));
    assert!(
        refused.contains("no overload of `KEEP _` admits"),
        "{refused}"
    );
    assert_eq!(
        run(&format!(
            "{SHARED}EXPR #(KEEP m :((Counter WITH {{Carrier = Number}}) & Tally)) -> m.Carrier = \
             #((LET z :(m.Carrier) = m.count) (z))\nPRINT (KEEP even)"
        )),
        "1"
    );
}

const BOUNDED: &str = "SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]\n\
                       MODULE ints = (LET zero = 0)\n";

/// A closed `WITH` pin outside its parameter's bound is refused at load: no module fits it. A pin
/// over a `FOR ALL` name loads whatever the name's bound, and each call's solve keeps it within.
#[test]
fn a_closed_pin_outside_its_parameters_bound_is_refused() {
    let closed = run(&format!(
        "{BOUNDED}LET m :(Counter WITH {{Carrier = (Number | Str)}}) = ints\nPRINT 1"
    ));
    assert!(
        closed.starts_with("load: ")
            && closed.contains(
                "Carrier is pinned at :(Number | Str), outside its bound Number, so no module fits"
            ),
        "{closed}"
    );
    for group in ["#[Elt]", "#{Elt: Number}"] {
        assert_eq!(
            run(&format!(
                "{BOUNDED}EXPR FOR ALL {group} #(KEEP m :(Counter WITH {{Carrier = Elt}})) \
                 -> Number = #(1)\nLET n :(Counter WITH {{Carrier = Number}}) = ints\n\
                 PRINT (KEEP n)\nPRINT (KEEP ints)"
            )),
            "1\n1",
            "{group}"
        );
    }
}

/// A pin a call solves lies within its parameter's bound, a view's carrier read at the bound it
/// was sealed under: a module and its opaque view both pass through a name pinning the carrier,
/// but a name bounded by `Number` takes only the module, since its body may treat the carrier as a
/// number; and a call whose other slot would solve a head read past the bound is refused.
#[test]
fn a_solved_pin_lies_within_its_parameters_bound() {
    let counter = "SIG Counter FOR ALL #{Carrier: Number} = \
                   #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]\n\
                   MODULE ints = ((LET zero = 4) (LET succ = (FN :{x :Number} -> Number = #(x + 1))))\n\
                   LET c = (ints :| Counter)\n\
                   EXPR FOR ALL #[Cr] #(STEP m :(Counter WITH {Carrier = Cr})) -> Cr = \
                   #(m.succ {x = m.zero})\n\
                   EXPR #(STEP2 m :Counter) -> m.Carrier = #(m.succ {x = m.zero})\n\
                   EXPR FOR ALL #{Cr: Number} #(BUMP m :(Counter WITH {Carrier = Cr})) -> Number = \
                   #(m.zero + 1)\n";
    assert_eq!(
        run(&format!(
            "{counter}PRINT (STEP ints)\nPRINT (STEP c)\nPRINT (STEP2 c)\nPRINT (BUMP ints)"
        )),
        "5\nCarrier(5)\nCarrier(5)\n5"
    );
    let refused = run(&format!("{counter}PRINT (BUMP c)"));
    assert!(
        refused.contains("no overload of `BUMP _` admits"),
        "{refused}"
    );
    let pair =
        format!("{BOUNDED}LET pair = (FN :{{m :Counter, x :(m.Carrier)}} -> Number = #(1))\n");
    assert_eq!(run(&format!("{pair}PRINT (pair {{m = ints, x = 5}})")), "1");
    let refused = run(&format!("{pair}PRINT (pair {{m = ints, x = \"s\"}})"));
    assert!(refused.contains("can never satisfy"), "{refused}");
}

/// A call by name solves a pinned head parameter at every type the module fits the signature at,
/// not only its least: `ints` fits `Counter` at `Number | Str`, which `c` asks for.
#[test]
fn a_pin_a_module_fits_is_solved_from_below() {
    assert_eq!(
        run(&format!(
            "{COUNTER}LET pair = (FN FOR ALL #[Carrier] \
             :{{elem :(Counter WITH {{Carrier = Carrier}}), c :Carrier}} -> Carrier = #(c))\n\
             PRINT (pair {{elem = ints, c = \"s\"}})"
        )),
        "s"
    );
}

#[test]
fn a_head_read_is_its_twins_hidden_variable() {
    let echo = format!(
        "{COUNTER}EXPR #(ECHO elem :Counter) -> elem.Carrier = #(elem.zero)\nPRINT (ECHO ints)"
    );
    let twin = format!(
        "{COUNTER}EXPR FOR ALL #[Carrier] #(ECHO elem :(Counter WITH {{Carrier = Carrier}})) \
         -> Carrier = #(elem.zero)\nPRINT (ECHO ints)"
    );
    assert_eq!(run(&echo), "0");
    assert!(matches!(registered_type(&echo), DeclaredType::Scheme(_)));
    assert_eq!(registered_type(&echo), registered_type(&twin));
}

#[test]
fn a_hidden_variable_renders_apart_from_the_names_its_group_writes() {
    let source = format!(
        "{COUNTER}EXPR FOR ALL #[Carrier] #(PAIR elem :Counter AND c :Carrier) -> elem.Carrier \
         = #(elem.zero)\nPRINT (PAIR 5 AND 1)"
    );
    let refused = run(&source);
    assert!(refused.starts_with("load: "), "{refused}");
    assert!(refused.contains("WITH {Carrier = Carrier2}"), "{refused}");
    assert!(refused.contains("-> Carrier2"), "{refused}");
}

#[test]
fn a_head_reading_its_parameter_is_read_only_at_the_head_of_a_call() {
    let source = format!(
        "{COUNTER}LET echo = FN EXPR #(ECHO elem :Counter) -> elem.Carrier = #(elem.zero)\n\
         LET held = [echo]\nPRINT (ECHO ints)"
    );
    let refused = run(&source);
    assert!(
        refused.contains("`echo` is quantified, so it is read only at the head of a call"),
        "{refused}"
    );
    // A parameter whose type pins the member reads the pin: the callable is no scheme.
    let pinned = format!(
        "{COUNTER}LET NumCounter = (Counter WITH {{Carrier = Number}})\n\
         LET fixed = FN EXPR #(FIXED elem :NumCounter) -> elem.Carrier = #(elem.zero)\n\
         LET held = [fixed]\nPRINT (FIXED ints)"
    );
    assert_eq!(run(&pinned), "0");
}

#[test]
fn a_head_reading_its_parameter_through_a_member_is_refused() {
    let source = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                  SIG Holder = #[(VAL inner :Counter)]\n\
                  EXPR #(DEEP elem :Holder) -> elem.inner.Carrier = #(elem.inner.zero)\n\
                  PRINT 1";
    let refused = run(source);
    assert!(
        refused.contains(
            "`elem.inner.Carrier` reads a parameter of its head through the parameter's members"
        ),
        "{refused}"
    );
}

#[test]
fn a_parameter_type_reading_itself_is_refused() {
    let source = "EXPR #(BOTH a :(TYPE OF b) AND b :(TYPE OF a)) -> Number = #(1)\nPRINT 1";
    let refused = run(source);
    assert!(
        refused.contains("reads itself through the parameters of its head"),
        "{refused}"
    );
}

#[test]
fn a_head_reads_the_type_of_its_parameter() {
    let closed = "EXPR #(SAME elem :{size :Number}) -> :(TYPE OF elem) = #(elem)\n\
                  LET r = (SAME {size = 1, width = 2})\nPRINT r.width";
    assert_eq!(run(closed), "2");
    // A parameter declared at an alias of an encloser's run-bound name.
    let aliased = "EXPR FOR ALL #[Outer] #(WRAP x :Outer) -> Outer = #(\n  \
                   LET Al = Outer\n  \
                   EXPR #(SAME elem :Al) -> :(TYPE OF elem) = #(elem)\n  \
                   SAME x\n\
                   )\nPRINT (WRAP 5)";
    assert_eq!(run(aliased), "5");
}

#[test]
fn a_nested_head_reads_through_an_enclosers_bound() {
    let source = format!(
        "{COUNTER}EXPR FOR ALL #{{Outer: Counter}} #(WRAP m :Outer) -> Number = #(\n  \
         EXPR #(INNER elem :Outer) -> elem.Carrier = #(elem.zero)\n  \
         INNER m\n\
         )\nPRINT (WRAP ints)"
    );
    assert_eq!(run(&source), "0");
}

#[test]
fn a_body_reads_a_head_read_through_a_module_it_declares() {
    let source = format!(
        "{COUNTER}EXPR #(ECHO elem :Counter) -> elem.Carrier = #(\n  \
         MODULE inner OVER #[elem] = (\n    \
         EXPR #(PICK x :Number) -> Number = #(1)\n    \
         LET z :(elem.Carrier) = elem.zero\n  \
         )\n  \
         inner.z\n\
         )\nPRINT (ECHO ints)"
    );
    assert_eq!(run(&source), "0");
}

#[test]
fn a_body_reads_the_type_of_a_value_the_load_knows_exactly() {
    assert_eq!(run("LET x = 5\nLET y :(TYPE OF x) = 6\nPRINT y"), "6");
    let module = "MODULE int_order = ((LET zero = 0))\n\
                  EXPR #(USE m :(TYPE OF int_order)) -> Number = #(m.zero)\n\
                  PRINT (USE int_order)";
    assert_eq!(run(module), "0");
    // A module parameter's type is what its module carries, at each binding.
    let kept = "SIG Counter FOR ALL #{Carrier: Number} = #[(VAL zero :Carrier)]\n\
                MODULE ints = ((LET zero = 0))\n\
                EXPR #(KEEP m :Counter) -> Number = #(\n  \
                LET n :(TYPE OF m) = m\n  \
                n.zero\n\
                )\nPRINT (KEEP ints)";
    assert_eq!(run(kept), "0");
}

#[test]
fn a_module_binder_carries_one_name_its_type_reads_take() {
    // `r`'s static type is the name of the type it carries, and `:(TYPE OF r)` reads that name,
    // not a second one minted for the read.
    let named = "SIG Counter = #[(VAL zero :Number)]
SIG Tagged = #[(VAL tag :Str)]
EXPR #(SHOW m :(Counter | Tagged)) -> Str = #(
  LET r = m
  LET kept :(TYPE OF r) = r
  \"done\"
)
MODULE ints = (LET zero = 0)
PRINT (SHOW ints)";
    loaded(named, |program| {
        let show = expressed(program, program.shape(), "SHOW");
        let annotation =
            (show.annotation(slot(program, show, "kept"))).expect("`kept` is annotated");
        let read = (program.facts()).typed_expression(
            &program.tiers().resting(),
            show,
            show.site(annotation),
        );
        let Static::Rigid { value, .. } = read else {
            panic!("`:(TYPE OF r)` reads a name each binding answers: {read:?}");
        };
        assert_eq!(Interval::point(value), interval(program, show, "r"));
    });
    assert_eq!(run(named), "done");
    // A parameter its header does not type as `:Module` reads one name too.
    let parameter = "SIG Counter = #[(VAL zero :Number)]
SIG Tagged = #[(VAL tag :Str)]
EXPR #(SHOW m :(Counter | Tagged)) -> Str = #(
  LET kept :(TYPE OF m) = m
  \"done\"
)
MODULE ints = (LET zero = 0)
PRINT (SHOW ints)";
    assert_eq!(run(parameter), "done");
}

#[test]
fn the_type_of_a_binder_other_names_give_is_written_over_theirs() {
    // `r1`'s content is `p`'s, retyped: `:(TYPE OF r1)` is `r1`'s static type, written over `p`'s
    // paths, which a binding of `p` closes; no name of `r1`.
    let viewed = "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(GO p :Module) -> Str = #(
  LET r1 = (p :! Shaped)
  LET kept :(TYPE OF r1) = r1
  \"done\"
)
MODULE ma = (LET s = 1)
PRINT (GO ma)";
    loaded(viewed, |program| {
        let go = expressed(program, program.shape(), "GO");
        let annotation = (go.annotation(slot(program, go, "kept"))).expect("`kept` is annotated");
        let read =
            (program.facts()).typed_expression(&program.tiers().resting(), go, go.site(annotation));
        let Static::Rigid { value, .. } = read else {
            panic!("`:(TYPE OF r1)` reads a type over `p`'s paths: {read:?}");
        };
        assert_eq!(Interval::point(value), interval(program, go, "r1"));
    });
    assert_eq!(run(viewed), "done");
    // A member read through a parameter, a parameter's alias, and a read from a nested callable.
    let read = [
        "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
SIG Outer = #[(VAL inner :Shaped)]
EXPR #(GO p :Outer) -> Str = #(
  LET got = p.inner
  LET kept :(TYPE OF got) = got
  \"done\"
)
MODULE ma = (LET s = 1)
MODULE outer = (LET inner = ma)
PRINT (GO outer)",
        "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(GO p :Shaped) -> Str = #(
  LET r = p
  LET kept :(TYPE OF r) = r
  \"done\"
)
MODULE ma = (LET s = 1)
PRINT (GO ma)",
        "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(GO p :Shaped) -> Str = #(
  LET r = p
  LET f = (FN :{x :Number} -> Str = #(
    LET kept :(TYPE OF r) = r
    \"done\"
  ))
  f {x = 1}
)
MODULE ma = (LET s = 1)
PRINT (GO ma)",
    ];
    for source in read {
        assert_eq!(run(source), "done", "{source}");
    }
}

#[test]
fn a_misuse_of_the_type_of_a_binder_other_names_give_is_refused_at_load() {
    // `kept.s` is `p`'s `Shape`, a `Str` under the one binding the program makes: the load
    // refuses it before anything prints.
    let source = "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(GO p :Module) -> Number = #(
  LET r1 = (p :! Shaped)
  LET kept :(TYPE OF r1) = r1
  NEEDS kept.s
)
MODULE mb = (LET s = \"one\")
PRINT \"start\"
PRINT (GO mb)";
    let refused = run(source);
    assert!(refused.starts_with("load: "), "{refused}");
    assert!(
        refused.contains("no overload of `NEEDS _` admits this argument"),
        "{refused}"
    );
}

#[test]
fn a_body_reading_the_type_of_a_value_the_load_knows_inexactly_is_refused() {
    let source = "EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> Number = #(\n  \
                  LET y :(TYPE OF x) = x\n  \
                  1\n\
                  )\nPRINT (KEEP 2)";
    let refused = run(source);
    assert!(
        refused.contains("`:(TYPE OF x)` reads a value whose type the load does not know exactly"),
        "{refused}"
    );
}

const PIECES: &str = "EXPR FOR ALL #{Elt: :{size :Number}} ";

#[test]
fn a_head_reads_a_field_piece_of_its_for_all_name() {
    let returned = format!("{PIECES}#(SIZE x :Elt) -> :(Elt.size) = #(x.size)\n");
    assert_eq!(
        run(&format!("{returned}PRINT (SIZE {{size = 1, width = 2}})")),
        "1"
    );
    let read = format!("{PIECES}#(SIZE x :Elt AND n :(Elt.size)) -> Number = #(n)\n");
    assert_eq!(
        run(&format!("{read}PRINT (SIZE {{size = 1, width = 2}} AND 5)")),
        "5"
    );
    // The piece's slot is written before its base's.
    let first = format!("{PIECES}#(SIZE n :(Elt.size) OF x :Elt) -> Number = #(n)\n");
    assert_eq!(
        run(&format!("{first}PRINT (SIZE 5 OF {{size = 1, width = 2}})")),
        "5"
    );
    let by_name = "LET size = (FN FOR ALL #{Elt: :{size :Any}} :{n :(Elt.size), x :Elt} -> \
                   :(Elt.size) = #(n))\nPRINT (size {n = 4, x = {size = 1}})";
    assert_eq!(run(by_name), "4");
}

#[test]
fn an_argument_outside_its_piece_is_refused() {
    let source = "EXPR FOR ALL #{Elt: :{size :Any}} #(SIZE n :(Elt.size) OF x :Elt) -> Number = #(1)\n\
                  PRINT (SIZE \"s\" OF {size = 1})";
    // The load judges the piece's slot once its base's class pins it, wherever it is written.
    let refused = run(source);
    assert!(refused.starts_with("load: "), "{refused}");
    assert!(
        refused.contains("no overload of `SIZE _ OF _` admits"),
        "{refused}"
    );
    let base_first = "EXPR FOR ALL #{Elt: :{size :Any}} #(SIZE x :Elt AND n :(Elt.size)) -> Number = #(1)\n\
                      PRINT (SIZE {size = 1} AND \"s\")";
    let refused = run(base_first);
    assert!(refused.starts_with("load: "), "{refused}");
    assert!(
        refused.contains("no overload of `SIZE _ AND _` admits"),
        "{refused}"
    );
    // A call by name pins the piece off its base's solution before it judges the piece's slot.
    let by_name = "LET size = (FN FOR ALL #{Elt: :{size :Any}} :{n :(Elt.size), x :Elt} -> Number \
                   = #(1))\nPRINT (size {n = \"s\", x = {size = 1}})";
    let refused = run(by_name);
    assert!(refused.starts_with("load: "), "{refused}");
    assert!(
        refused.contains("can never satisfy the parameters of"),
        "{refused}"
    );
}

/// A head reads a piece of its own `FOR ALL` name at a slot or its return, never inside a
/// function type it declares, whatever that type's parameters.
#[test]
fn a_piece_read_inside_a_nested_function_type_is_unsupported() {
    for inner in [":{}", ":{y :Number}"] {
        let source = format!(
            "EXPR FOR ALL #{{Elt: :{{size :Any}}}} \
             #(APPLY x :Elt WITH f :(FN {inner} -> :(Elt.size))) -> Number = #(1)\nPRINT 1"
        );
        let refused = run(&source);
        assert!(
            refused.contains("this type expression is not supported"),
            "{refused}"
        );
    }
}

#[test]
fn a_piece_of_a_piece_in_a_head_is_unsupported() {
    let source = "EXPR FOR ALL #{Elt: :{inner :{size :Number}}} #(SIZE x :Elt) -> \
                  :(Elt.inner.size) = #(x.inner.size)\nPRINT 1";
    let refused = run(source);
    assert!(
        refused.contains("this type expression is not supported"),
        "{refused}"
    );
}

#[test]
fn two_pieces_before_their_base_are_pinned_alike() {
    let source = "EXPR FOR ALL #{Elt: :{size :Any}} \
                  #(SIZE n :(Elt.size) AND m :(Elt.size) OF x :Elt) -> Number = #(1)\n\
                  PRINT (SIZE [1] AND [] OF {size = [1, 2]})\n\
                  PRINT (SIZE [] AND [1] OF {size = [1, 2]})";
    assert_eq!(run(source), "1\n1");
}

#[test]
fn a_head_reads_a_member_piece_of_its_for_all_name() {
    let wrap = format!(
        "{COUNTER}EXPR FOR ALL #{{Outer: Counter}} #(WRAP m :Outer) -> m.Carrier = #(m.zero)\n"
    );
    assert_eq!(
        run(&format!("{wrap}LET n :Number = (WRAP ints)\nPRINT n")),
        "0"
    );
    let by_name = format!(
        "{COUNTER}LET wrap = (FN FOR ALL #{{Outer: Counter}} :{{m :Outer}} -> m.Carrier = \
         #(m.zero))\nPRINT (wrap {{m = ints}})"
    );
    assert_eq!(run(&by_name), "0");
}

#[test]
fn a_callable_over_a_piece_is_read_only_at_the_head_of_a_call() {
    let source = format!(
        "{COUNTER}LET wrap = (FN FOR ALL #{{Outer: Counter}} :{{m :Outer}} -> m.Carrier = \
         #(m.zero))\n\
         LET held :(LIST OF (FN :{{m :(Counter WITH {{Carrier = Number}})}} -> Number)) = [wrap]\n\
         PRINT 1"
    );
    let refused = run(&source);
    assert!(
        refused.contains("this callable's type reads a piece of a type its call solves"),
        "{refused}"
    );
}

#[test]
fn an_instance_at_a_piece_is_wanted_at_its_bases_piece() {
    let source = "EXPR FOR ALL #{Elt: :{f :Any}} #(APPLY g :(Elt.f) TO x :Elt) -> Number = #(1)\n\
                  LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x))\n\
                  PRINT (APPLY pick TO {f = (FN :{x :Number} -> Number = #(x))})";
    assert_eq!(run(source), "1");
}
