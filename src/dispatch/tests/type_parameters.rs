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

/// The modules and signatures the tests of a path off a module held at a meet read.
const HELD_AT_A_MEET: &str = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
     SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
     SIG Eater FOR ALL #[Carrier] = #[(VAL zero :Carrier) (EXPR #(EAT _ :Carrier) -> Str)]\n\
     MODULE ints = (LET zero = 0)\n\
     MODULE unis = (LET zero :(Number | Str) = \"s\")\n\
     MODULE narrow = ((LET zero = 0) (LET more = 1))\n\
     MODULE mixed = ((LET zero = 0) (LET more = \"s\"))\n\
     MODULE eats = ((LET zero = 0) (LET more = \"s\") \
     (EXPR #(EAT x :(Number | Str)) -> Str = #(\"ate\")))\n\
     EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)\n\
     EXPR #(KIND x :(LIST OF Number)) -> Str = #(\"numbers\")\n\
     EXPR #(KIND x :(LIST OF (Number | Str))) -> Str = #(\"either\")\n\
     EXPR FOR ALL #[Elt] #(KIND x :(LIST OF Elt)) -> Str = #(\"list\")\n";

/// A path off a module held at a meet whose parts it fits at different least pins is the one type
/// it fits every part at, whichever name holds the module: `mixed` fits `Stack` at `Number | Str`
/// alone. Beside a part pinned at another module's member an open part may need a wider type than
/// the pin, as `mixed` does where `g` carries `Number`: the load refuses the path, or it is the
/// type the module fits every part at, and never the pin alone.
#[test]
fn a_path_off_a_module_held_at_a_meet_is_the_type_it_fits_every_part_at() {
    let pinned = "(Counter WITH {Carrier = g.Carrier})";
    let meets = [
        (format!("({pinned} & Stack)"), true),
        (format!("(Stack & {pinned})"), true),
        ("(Counter & Stack)".to_string(), false),
    ];
    for (meet, pinned) in &meets {
        for (parameter, name) in [
            ("k", format!("(LET h :{meet} = k)")),
            ("k", "(LET h = k)".to_string()),
            ("k", "(LET h = (ID k))".to_string()),
            ("k", "(LET r = {it = k})\n  (LET h = r.it)".to_string()),
            ("k", "(LET h = (MATCH 1 WITH #{0: k, _: k}))".to_string()),
            ("r", "(LET h = r.it)".to_string()),
            ("r", format!("(LET h :{meet} = r.it)")),
        ] {
            for (g, k, kind) in [
                ("ints", "narrow", "numbers"),
                ("unis", "narrow", "numbers"),
                ("ints", "mixed", "either"),
            ] {
                let (slot, argument) = match parameter {
                    "r" => (format!("r :{{it :{meet}}}"), format!("{{it = {k}}}")),
                    _ => (format!("k :{meet}"), k.to_string()),
                };
                let printed = run(&format!(
                    "{HELD_AT_A_MEET}EXPR #(GO g :Counter {slot}) -> Str = #(\n  {name}\n  \
                     (LET t :(LIST OF h.Carrier) = [h.zero])\n  \
                     (MODULE w OVER #[h] = (LET u :(h.Carrier) = h.zero))\n  \
                     (PRINT [w])\n  (KIND t)\n)\nPRINT \"start\"\nPRINT (GO {g} {argument})"
                ));
                let right = match kind {
                    _ if *pinned
                        && printed.starts_with("load: ")
                        && (printed.contains("which may not satisfy its annotation")
                            || printed.contains("may give its member Carrier no one type")) =>
                    {
                        true
                    }
                    // Pinned at a union, a module of numbers carries the union there.
                    "numbers" if *pinned && g == "unis" => {
                        printed.contains("u: :(Number | Str))") && printed.ends_with("either")
                    }
                    "numbers" => printed.contains("u: Number)") && printed.ends_with("numbers"),
                    _ => printed.contains("u: :(Number | Str))") && printed.ends_with(kind),
                };
                assert!(right, "{meet} {name} {g} {k}: {printed}");
            }
        }
    }
}

/// A callable in another's body whose parameter is pinned over the outer one's module, beside a
/// part left open, is refused at load where it reads the path, as one pinned in its own head is: a
/// module may fit the open part at no type the pin allows.
#[test]
fn a_path_off_a_parameter_pinned_over_an_enclosing_module_is_that_pin_or_refused() {
    let two = "SIG Two FOR ALL #[Carrier Other] = \
               #[(VAL zero :Carrier) (VAL more :Carrier) (VAL last :Other)]\n";
    let read = "(LET h = k)\n    (LET t :(LIST OF h.Carrier) = [h.zero])\n    (KIND t)";
    for part in ["Stack", "Two", "(Two WITH {Other = Number})"] {
        let meet = format!("((Counter WITH {{Carrier = g.Carrier}}) & {part})");
        let nested = format!(
            "EXPR #(GO g :Counter o :{meet}) -> Str = #(\n  \
             (EXPR #(IN k :{meet}) -> Str = #(\n    {read}\n  ))\n  (IN o)\n)\n"
        );
        let flat = format!("EXPR #(GO g :Counter k :{meet}) -> Str = #(\n    {read}\n)\n");
        for go in [nested, flat] {
            let printed = run(&format!("{HELD_AT_A_MEET}{two}{go}PRINT \"start\""));
            assert!(
                printed.starts_with("load: ")
                    && (printed.contains("may give its member Carrier no one type")
                        || printed
                            .contains("which may not satisfy its annotation :(LIST OF Carrier)")),
                "{go}: {printed}"
            );
        }
    }
}

/// A part declaring its member a manifest type beside a part pinned there or elsewhere: the path is
/// that type where the pin is, and a hold at a pin that may close to another is refused at load.
#[test]
fn a_path_off_a_meet_with_a_manifest_member_is_that_member_or_refused() {
    let wide = run("SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
         SIG Wide = #[(LET Carrier = :(Number | Str)) (VAL zero :Number)]\n\
         MODULE wide = ((LET Carrier = :(Number | Str)) (LET zero = 0))\n\
         EXPR #(GO k :(Wide & (Counter WITH {Carrier = (Number | Str)}))) -> Str = #(\n  \
         (LET h = k)\n  \
         (LET t :(h.Carrier) = h.zero)\n  (PRINT :(h.Carrier))\n  (\"ok\")\n)\n\
         PRINT (GO wide)");
    assert_eq!(wide, ":(Number | Str)\nok");
    let apart = run("SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
         SIG Fixed = #[(LET Carrier = Number) (VAL zero :Number)]\n\
         MODULE unis = (LET zero :(Number | Str) = \"s\")\n\
         MODULE both = ((LET Carrier = Number) (LET zero = 0))\n\
         EXPR #(GO g :Counter k :Fixed) -> Str = #(\n  \
         (LET h :(Fixed & (Counter WITH {Carrier = g.Carrier})) = k)\n  \
         (LET t :(h.Carrier) = h.zero)\n  (\"ok\")\n)\nPRINT \"start\"\nPRINT (GO unis both)");
    assert!(
        apart.starts_with("load: ") && apart.contains("which may not satisfy its annotation"),
        "{apart}"
    );
}

/// A module read out of a record, guarded by a signature with a parameter its slot's says nothing
/// of, loads, and takes the arm the type it is held at fits, whatever else it declares.
#[test]
fn a_module_read_out_of_a_record_is_guarded_by_a_signature_with_another_parameter() {
    for module in ["lasts", "both"] {
        let printed = run(&format!(
            "SIG Third FOR ALL #[Carrier] = #[(VAL last :Carrier)]\n\
             SIG Pair FOR ALL #[Carrier Other] = #[(VAL zero :Carrier) (VAL last :Other)]\n\
             MODULE lasts = (LET last = \"z\")\n\
             MODULE both = ((LET zero = 0) (LET last = \"z\"))\n\
             EXPR #(GO q :{{it :Third}}) -> Str = #(\n  (LET k = q.it)\n  (MATCH k WITH #{{\n    \
             Pair: ((LET pair :Pair = it) (LET third :Third = pair) (\"pair\")),\n    \
             _: \"third\"\n  }})\n)\nPRINT (GO {{it = {module}}})"
        ));
        assert_eq!(printed, "third");
    }
}

/// Holding a module at a meet pins each part at the least type the module fits that part at, so a
/// call wanting one part at that type admits it.
#[test]
fn a_module_held_at_a_meet_is_admitted_at_each_parts_least_pin() {
    for meet in ["(Counter & Stack)", "(Stack & Counter)"] {
        let printed = run(&format!(
            "{HELD_AT_A_MEET}\
             EXPR #(NUM c :(Counter WITH {{Carrier = Number}})) -> Str = #(\"number\")\n\
             EXPR #(NUM c :(Counter WITH {{Carrier = (Number | Str)}})) -> Str = #(\"either\")\n\
             EXPR FOR ALL #[Elt] #(NUM c :Elt) -> Str = #(\"any\")\n\
             EXPR #(GO k :{meet}) -> Str = #(NUM k)\nPRINT (GO mixed)"
        ));
        assert_eq!(printed, "number");
    }
}

/// A path off a module held at a meet that may give it no one type is refused by the load, whether
/// or not the branch reading it runs, and so is a member no part declares.
#[test]
fn a_path_no_module_at_a_meet_has_is_refused() {
    let go = |body: &str| {
        run(&format!(
            "{HELD_AT_A_MEET}EXPR #(GO k :(Eater & Stack) n :Number) -> Str = #(\n  \
             (LET h = k)\n  (MATCH n WITH #{{\n    0: (\"zero\"),\n    _: ({body})\n  }})\n)\n\
             PRINT (GO eats 0)\nPRINT (GO eats 1)"
        ))
    };
    let apart = go("(LET t :(h.Carrier) = h.zero) (\"read\")");
    assert!(
        apart.starts_with("load: ") && apart.contains("may give its member Carrier no one type"),
        "{apart}"
    );
    let absent = go("(LET t :(k.Other) = k.zero) (\"read\")");
    assert!(
        absent.starts_with("load: ") && absent.contains("has no member Other"),
        "{absent}"
    );
}

/// A pin written on one part of a meet is one the member must be, wherever the text writes it: on
/// an annotation over one already held at a meet, in a record's, a newtype's or a signature's field,
/// or on a parameter. A module held with no such pin may not be one, so the load refuses to hold it
/// there; one pinned nowhere is read at the type it fits every part at.
#[test]
fn a_pin_written_wherever_a_module_is_held_is_one_its_member_must_be() {
    let shapes = [
        ("", "(LET j :(Counter & Stack) = k)\n  (LET h :$ = j)"),
        (
            "",
            "(LET j :{it :(Counter & Stack)} = {it = k})\n  (LET h :$ = j.it)",
        ),
        ("", "(LET r :{it :$} = {it = k})\n  (LET h = r.it)"),
        (
            "",
            "(LET r :{box :{it :$}} = {box = {it = k}})\n  (LET h = r.box.it)",
        ),
        (
            "",
            "(SIG Holds = #[(VAL it :$)])\n  (MODULE m OVER #[k] = (LET it = k))\n  \
             (LET r :Holds = m)\n  (LET h = r.it)",
        ),
    ];
    let closed = [
        (
            "NEWTYPE Box = :{it :$}\n",
            "(LET r = (Box {it = k}))\n  (LET h = r.it)",
        ),
        (
            "NEWTYPE Box = :{it :$}\nEXPR #(OPEN r :Box) -> Str = #(\n  (LET h = r.it)\n  \
             (LET t :(h.Carrier) = h.zero)\n  (PRINT :(h.Carrier))\n  (\"ok\")\n)\n",
            "(LET h = k)\n  (OPEN (Box {it = k}))",
        ),
    ];
    let go = |(before, body): (&str, &str), pinned: &str, module: &str| {
        let read = match before.contains("OPEN") {
            true => "",
            false => "(LET t :(h.Carrier) = h.zero)\n  (PRINT :(h.Carrier))\n  ",
        };
        run(&format!(
            "{HELD_AT_A_MEET}{}EXPR #(GO g :Counter k :(Counter & Stack)) -> Str = #(\n  \
             {}\n  {read}(\"ok\")\n)\nPRINT \"start\"\nPRINT (GO ints {module})",
            before.replace('$', pinned),
            body.replace('$', pinned)
        ))
    };
    let over = "((Counter WITH {Carrier = g.Carrier}) & Stack)";
    let number = "((Counter WITH {Carrier = Number}) & Stack)";
    for (shape, pin) in (shapes.iter().map(|shape| (*shape, over)))
        .chain(closed.iter().map(|shape| (*shape, number)))
    {
        let apart = go(shape, pin, "narrow");
        assert!(
            apart.starts_with("load: ")
                && (apart.contains("which may not satisfy its annotation")
                    || apart.contains("Box cannot wrap")
                    || apart.contains("may give its member Carrier no one type")),
            "{shape:?}: {apart}"
        );
        let unpinned = go(shape, "(Counter & Stack)", "mixed");
        // A `VAL` member a signature leaves unpinned is read at its bound.
        if !shape.1.contains("SIG") {
            assert_eq!(unpinned, "start\n:(Number | Str)\nok", "{shape:?}");
        }
    }
}

/// A `MATCH`'s value handed on from an arm's `it` leaves the arm at a type naming nothing the arm
/// binds, so a path off it is read under any call.
#[test]
fn a_path_off_a_module_an_arm_hands_on_is_read_outside_it() {
    for arms in [
        "MATCH x WITH #{Stack: it, _: x}",
        "MATCH x WITH #{Stack: (ID it), _: x}",
        "MATCH x WITH #{_: it}",
    ] {
        for read in ["(ID y.zero)", "(ID y).zero", "(ID (ID y.more))"] {
            let printed = run(&format!(
                "{HELD_AT_A_MEET}EXPR #(GO x :Stack) -> Str = #(\n  (LET y = ({arms}))\n  \
                 (PRINT [{read}])\n  (\"ok\")\n)\nPRINT (GO narrow)"
            ));
            let expected = match read.contains("more") {
                true => "[1]\nok",
                false => "[0]\nok",
            };
            assert_eq!(printed, expected, "{arms} {read}");
        }
    }
}

/// A type name bound to a parameter's member, where another parameter is pinned at it, builds
/// types over it.
#[test]
fn a_type_name_for_a_member_another_parameter_is_pinned_at_builds_types() {
    let go = |module: &str| {
        run(&format!(
            "{HELD_AT_A_MEET}EXPR #(GO g :Counter k :(Stack WITH {{Carrier = g.Carrier}})) -> Str \
             = #(\n  (LET Ty = :(g.Carrier))\n  (LET h :(Counter WITH {{Carrier = Ty}}) = k)\n  \
             (LET xs :(LIST OF Ty) = [h.zero k.more])\n  (PRINT :(LIST OF Ty))\n  (PRINT xs)\n  \
             (\"ok\")\n)\nPRINT (GO {module} narrow)"
        ))
    };
    assert_eq!(go("ints"), ":(LIST OF Number)\n[0, 1]\nok");
}

/// Two heads that pin a signature at a variable an earlier slot solves, one to a list of the
/// other's: the narrower runs, and ranking them ends.
#[test]
fn a_pin_at_a_list_ranks_above_a_pin_at_its_variable() {
    let narrow = "EXPR FOR ALL #[Elt] #(PAIR x :(LIST OF Elt) WITH y :(Counter WITH {Carrier = (LIST OF Elt)})) -> Str = #(\"narrow\")\n";
    let wide = "EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :(Counter WITH {Carrier = Elt})) -> Str = #(\"wide\")\n";
    for (first, second) in [(narrow, wide), (wide, narrow)] {
        let printed = run(&format!(
            "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
             MODULE lists = (LET zero = [1])\n{first}{second}PRINT (PAIR [1] WITH lists)"
        ));
        assert_eq!(printed, "narrow");
    }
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
/// manifest member over an open parameter beside it, so a head reads it at that type; a body path
/// through one over an open parameter is that parameter's, and through several alone reads the
/// module's own member.
#[test]
fn a_meets_manifest_members_are_each_the_modules_own() {
    assert_eq!(
        run(&format!(
            "{BOXES}EXPR #(ECHO elem :(Fixed & Boxed)) -> elem.Carrier = #(elem.size)\n\
             PRINT (ECHO ints)"
        )),
        "1"
    );
    assert_eq!(
        run(&format!(
            "{BOXES}EXPR #(KEEP m :Boxed) -> Str = #((LET z :(m.Carrier) = m.inner) (PRINT [z]) (\"ok\"))\n\
             PRINT (KEEP strs)\nLET both :(Boxed & Wrapped) = strs\nPRINT :(both.Carrier)"
        )),
        "[i]\nok\nStr"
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
             EXPR #(KEEP m :(Counter & Sized)) -> Str = #((LET z :(m.Carrier) = m.zero) (PRINT z))\n\
             KEEP sized"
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
    assert!(
        refused.contains("may not satisfy the parameters"),
        "{refused}"
    );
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
        "{COUNTER}EXPR FOR ALL #{{Outer: Counter}} #(WRAP m :Outer) -> m.Carrier = #(\n  \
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
EXPR #(GO p :Shaped) -> Str = #(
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
    // `kept.s` is `p`'s `Shape`, which may be any type: the load refuses it before anything
    // prints.
    let source = "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(GO p :Shaped) -> Number = #(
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

/// A module held inside a type a name is bounded by, at any depth or as a union's member, or handed
/// back by a generic call through a name bounded by a meet, is one the frame binds: every read of it
/// picks the overload its own type does.
#[test]
fn a_module_inside_a_names_bound_is_one_the_frame_binds() {
    let shared = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
         SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
         MODULE ints = ((LET zero = 0) (LET more = 1))\n\
         EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)\n\
         EXPR FOR ALL #[Elt] #(BOX x :Elt) -> :{it :Elt} = #({it = x})\n\
         EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #(\"list\")\n\
         EXPR #(SHOW xs :(LIST OF Number)) -> Str = #(\"nums\")\n";
    for (held, field) in [
        ("Counter", ":Counter"),
        (":(Counter & Stack)", ":(Counter & Stack)"),
    ] {
        for (bound, passed, module) in [
            (held.to_string(), "ints", "x"),
            (format!(":{{it {field}}}"), "{it = ints}", "x.it"),
            (
                format!(":{{a :{{it {field}}}}}"),
                "{a = {it = ints}}",
                "x.a.it",
            ),
        ] {
            for (uses, printed) in [
                ("(PRINT (SHOW [x]))", "list"),
                ("(LET y = (ID x))\n  (PRINT (SHOW [y]))", "list"),
                ("(LET y = (BOX x).it)\n  (PRINT (SHOW [y]))", "list"),
                ("(LET y = (ID @))\n  (PRINT (SHOW [y.zero]))", "nums"),
                (
                    "(LET y :Counter = (BOX @).it)\n  (PRINT (SHOW [y.zero]))",
                    "nums",
                ),
            ] {
                let program = format!(
                    "{shared}EXPR FOR ALL #{{Elt: {bound}}} #(GO x :Elt) -> Str = #(\n  {}\n  \
                     (\"ok\")\n)\nPRINT (GO {passed})",
                    uses.replace('@', module)
                );
                assert_eq!(super::run(&program), format!("{printed}\nok"), "{program}");
            }
        }
        let program = format!(
            "{shared}EXPR FOR ALL #{{Elt: :(Number | :{{it {field}}})}} #(GO x :Elt) -> Str = #(\n  \
             (LET y = (ID x))\n  (SHOW [y])\n)\nPRINT (GO {{it = ints}})"
        );
        assert_eq!(super::run(&program), "list", "{program}");
    }
}

/// A value member read off a module at a meet pinned over a name picks the overload its type does,
/// whichever parts are pinned: one a pinned part declares is at most the pin, and one only an
/// unpinned part declares is at most that part's path through the module.
#[test]
fn a_member_off_a_meet_pinned_in_part_is_at_most_the_pin() {
    let pinned = "WITH {Carrier = x.Carrier}";
    for head in [
        "EXPR #(GO x :Stack)",
        "EXPR #(GO x :(Counter & Stack))",
        "EXPR FOR ALL #{Wide: :(Counter & Stack)} #(GO x :Wide)",
    ] {
        for declared in [
            format!("((Counter {pinned}) & Stack)"),
            format!("(Counter & (Stack {pinned}))"),
            format!("((Counter {pinned}) & (Stack {pinned}))"),
        ] {
            for (read, over_number, over_union) in [
                ("[y.zero]", "nums", "mixed"),
                ("(WRAP y.zero)", "nums", "mixed"),
                ("(ID [y.zero])", "nums", "mixed"),
                ("[(ID y.zero)]", "nums", "mixed"),
                ("[(ID y.more)]", "nums", "mixed"),
                ("(WRAP y.more)", "nums", "mixed"),
                ("(WRAP (ID y.more))", "nums", "mixed"),
            ] {
                for (module, printed) in [("ints", over_number), ("unis", over_union)] {
                    let program = format!(
                        "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                         SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
                         MODULE ints = ((LET zero = 0) (LET more = 1))\n\
                         MODULE unis = ((LET zero :(Number | Str) = 0) (LET more :(Number | Str) = 1))\n\
                         EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)\n\
                         EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])\n\
                         EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #(\"list\")\n\
                         EXPR #(SHOW xs :(LIST OF (Number | Str))) -> Str = #(\"mixed\")\n\
                         EXPR #(SHOW xs :(LIST OF Number)) -> Str = #(\"nums\")\n\
                         {head} -> Str = #(\n  (LET y :{declared} = x)\n  (SHOW {read})\n)\n\
                         PRINT (GO {module})"
                    );
                    let ran = super::run(&program);
                    // A name may bind a module fitting its bound at one type and the pin at none.
                    let refused = head.contains("FOR ALL")
                        && ran.starts_with("load: ")
                        && ran.contains("Wide, which may not satisfy its annotation");
                    assert!(refused || ran == printed, "{ran}\n{program}");
                }
            }
        }
    }
}

/// A value member a body reads off a module it captures, held at a meet pinned over a name, picks
/// the overload it does where the module is held.
#[test]
fn a_member_a_nested_body_reads_off_a_meet_pinned_in_part_is_read_as_beside_it() {
    let pinned = "WITH {Carrier = x.Carrier}";
    for declared in [
        "(Counter & Stack)".to_string(),
        format!("((Counter {pinned}) & Stack)"),
        format!("(Counter & (Stack {pinned}))"),
    ] {
        for read in ["(WRAP y.zero)", "(WRAP y.more)"] {
            for body in [
                format!("(LET ff = (FN :{{n :Number}} -> Str = #(SHOW {read})))\n  (ff {{n = 1}})"),
                format!("(MODULE built OVER #[y] = (LET out = (SHOW {read})))\n  (built.out)"),
            ] {
                for (module, printed) in [("ints", "nums"), ("unis", "list")] {
                    let program = format!(
                        "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                         SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
                         MODULE ints = ((LET zero = 0) (LET more = 1))\n\
                         MODULE unis = ((LET zero :(Number | Str) = 0) (LET more :(Number | Str) = 1))\n\
                         EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])\n\
                         EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #(\"list\")\n\
                         EXPR #(SHOW xs :(LIST OF Number)) -> Str = #(\"nums\")\n\
                         EXPR #(GO x :Stack) -> Str = #(\n  (LET y :{declared} = x)\n  {body}\n)\n\
                         PRINT (GO {module})"
                    );
                    assert_eq!(super::run(&program), printed, "{program}");
                }
            }
        }
    }
}

/// A member one part of a meet declares at a union, and another at its own open parameter, is read
/// at what both hold it to.
#[test]
fn a_member_off_a_meet_is_read_at_every_part_declaring_it() {
    let printed = super::run(
        "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
         SIG Loose FOR ALL #[Carrier] = #[(VAL zero :(Number | Str)) (VAL more :Carrier)]\n\
         MODULE ints = ((LET zero = 0) (LET more = 1))\n\
         EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])\n\
         EXPR #(ONLY xs :(LIST OF Number)) -> Str = #(\"nums\")\n\
         EXPR FOR ALL #[Elt] #(ONLY xs :(LIST OF Elt)) -> Str = #(\"list\")\n\
         EXPR #(GO y :(Loose & (Counter WITH {Carrier = Number}))) -> Str = #(\n  \
         (ONLY (WRAP y.zero))\n)\n\
         PRINT (GO ints)",
    );
    assert_eq!(printed, "nums");
}

/// A member of a module nested in one a `FOR ALL` name types is read at its own type, though the
/// name's bound pins the inner signature at its own open parameter.
#[test]
fn a_member_of_a_module_nested_under_a_bounded_name_is_read_at_its_type() {
    for body in [
        "(SHOW (WRAP x.inner.zero))",
        "(LET y = x.inner)\n  (SHOW (WRAP y.zero))",
        "(LET ff = (FN :{n :Number} -> Str = #(SHOW (WRAP x.inner.zero))))\n  (ff {n = 1})",
    ] {
        let program = format!(
            "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
             SIG Holder FOR ALL #[Carrier] = #[(VAL inner :(Counter WITH {{Carrier = Carrier}}))]\n\
             MODULE ints = (LET zero = 0)\n\
             MODULE held = (LET inner = ints)\n\
             EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])\n\
             EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #(\"list\")\n\
             EXPR #(SHOW xs :(LIST OF Number)) -> Str = #(\"nums\")\n\
             EXPR FOR ALL #{{Wide: Holder}} #(GO x :Wide) -> Str = #(\n  {body}\n)\n\
             PRINT (GO held)"
        );
        assert_eq!(super::run(&program), "nums", "{program}");
    }
}

/// A call's result keeps the pin its return writes on a module it holds in a record, a list or a
/// meet, whatever types the argument the pin is read off: one the load knows only as a `FOR ALL`
/// name, or as a `:Module` a guard narrows, included.
#[test]
fn a_call_s_result_keeps_the_pin_on_a_module_it_holds() {
    let pinned = "(Counter WITH {Carrier = x.Carrier})";
    let results = [
        (pinned.to_string(), "(x)", "(WRAP (KEEP x).zero)"),
        (
            format!("{{it :{pinned}}}"),
            "({it = x})",
            "(WRAP (KEEP x).it.zero)",
        ),
        (format!("({pinned} & Stack)"), "(x)", "(WRAP (KEEP x).zero)"),
        (format!("(LIST OF :{pinned})"), "([x])", "(KEEP x)"),
    ];
    for head in [
        "FOR ALL #{Wide: Stack} #(GO x :Wide)",
        "FOR ALL #[Elt] #(GO x :(Stack WITH {Carrier = Elt}))",
        "#(GO x :Stack)",
        "#(GO x :Module)",
    ] {
        for (returned, body, read) in &results {
            for show in [
                format!("(SHOW {read})"),
                format!(
                    "(LET y = (KEEP x))\n  (SHOW {})",
                    read.replace("(KEEP x)", "y")
                ),
            ] {
                // A `:Module` is a `Stack` under a guard alone.
                let show = match head {
                    "#(GO x :Module)" => format!(
                        "(MATCH x WITH #{{Stack: ({}), _: (\"none\")}})",
                        show.replace("KEEP x", "KEEP it")
                    ),
                    _ => show,
                };
                let program = format!(
                    "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                     SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
                     MODULE ints = ((LET zero = 0) (LET more = 1))\n\
                     EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])\n\
                     EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #(\"list\")\n\
                     EXPR #(SHOW xs :(LIST OF Number)) -> Str = #(\"nums\")\n\
                     EXPR #(SHOW xs :(LIST OF :(Counter WITH {{Carrier = Number}}))) -> Str = #(\"nums\")\n\
                     EXPR #(KEEP x :Stack) -> :{returned} = #{body}\n\
                     EXPR {head} -> Str = #(\n  {show}\n)\n\
                     PRINT (GO ints)"
                );
                assert_eq!(super::run(&program), "nums", "{program}");
            }
        }
    }
}

/// A member read off a module a generic call returns unpinned in a record solves a call by the type
/// it carries: the type above every module's member there never stands for it.
#[test]
fn a_member_a_generic_call_leaves_open_solves_a_call_by_what_it_carries() {
    for head in [
        "FOR ALL #{Wide: Stack} #(GO x :Wide)",
        "FOR ALL #[Elt] #(GO x :(Stack WITH {Carrier = Elt}))",
        "#(GO x :Stack)",
    ] {
        for show in [
            "(SHOW (WRAP (KEEP x).it.zero))",
            "(LET zero = (KEEP x).it.zero)\n  (SHOW (WRAP zero))",
            "(LET y = (KEEP x).it)\n  (SHOW (WRAP y.zero))",
            "(LET mk = (FN FOR ALL #[Elt] :{x :Elt} -> :(LIST OF Elt) = #([x])))\n  \
             (SHOW (mk {x = (KEEP x).it.zero}))",
        ] {
            let program = format!(
                "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                 SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
                 MODULE ints = ((LET zero = 0) (LET more = 1))\n\
                 EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])\n\
                 EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #(\"list\")\n\
                 EXPR #(SHOW xs :(LIST OF Number)) -> Str = #(\"nums\")\n\
                 EXPR FOR ALL #[Elt] #(KEEP x :(Counter WITH {{Carrier = Elt}})) \
                 -> :{{it :Counter}} = #({{it = x}})\n\
                 EXPR {head} -> Str = #(\n  {show}\n)\n\
                 PRINT (GO ints)"
            );
            assert_eq!(super::run(&program), "nums", "{program}");
        }
    }
}

/// A module a generic call builds from a member keeps its members and the type they share, wherever
/// that member is read from: a type the load knows only as a name, or one no binding shows. A call
/// written twice may give two modules, so a use wanting one type of both may be refused.
#[test]
fn a_module_built_from_a_member_is_read_at_the_type_that_built_it() {
    for head in [
        "FOR ALL #{Wide: Counter} #(GO x :Wide)",
        "FOR ALL #[Elt] #(GO x :(Counter WITH {Carrier = Elt}))",
        "#(GO x :Counter)",
    ] {
        for value in ["x.zero", "(ID x.zero)", "(LOSE x).zero", "(HOLD x).it.zero"] {
            for made in ["(MAKE @)", "(ID (MAKE @))"] {
                for read in [
                    "(BOTH made made.zero)",
                    "(BOTH made @)",
                    "(SHOW (WRAP made.zero))",
                    "(SHOW (SAME made.zero @))",
                ] {
                    let program = format!(
                        "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                         MODULE ints = (LET zero = 0)\n\
                         EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)\n\
                         EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])\n\
                         EXPR FOR ALL #[Elt] #(SAME x :Elt y :Elt) -> :(LIST OF Elt) = #([x y])\n\
                         EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #(\"list\")\n\
                         EXPR #(SHOW xs :(LIST OF Number)) -> Str = #(\"good\")\n\
                         EXPR FOR ALL #[Elt] #(BOTH x :(Counter WITH {{Carrier = Elt}}) v :Elt) \
                         -> Str = #(\"good\")\n\
                         EXPR FOR ALL #[Elt] #(LOSE x :(Counter WITH {{Carrier = Elt}})) \
                         -> :Counter = #(x)\n\
                         EXPR FOR ALL #[Elt] #(HOLD x :(Counter WITH {{Carrier = Elt}})) \
                         -> :{{it :Counter}} = #({{it = x}})\n\
                         EXPR FOR ALL #[Elt] #(MAKE x :Elt) -> (Counter WITH {{Carrier = Elt}}) \
                         = #(MODULE built OVER #[x] = (LET zero = x))\n\
                         EXPR {head} -> Str = #(\n  (LET made = {made})\n  {read}\n)\n\
                         PRINT (GO ints)",
                        made = made.replace('@', value),
                        read = read.replace('@', value),
                    );
                    let ran = super::run(&program);
                    let twice = read.contains('@') && value.contains(").");
                    let refused = twice && ran.contains("admits these arguments");
                    assert!(refused || ran == "good", "{ran}\n{program}");
                }
            }
        }
    }
}

/// A module a generic call builds at a signature is refused at load under an annotation wanting a
/// member it lacks, the member it is built from read off a type the load knows only as a name.
#[test]
fn a_module_built_from_a_member_is_refused_at_load_under_a_wider_annotation() {
    let program = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                   SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
                   MODULE ints = (LET zero = 0)\n\
                   EXPR FOR ALL #[Elt] #(MAKE x :Elt) -> (Counter WITH {Carrier = Elt}) \
                   = #(MODULE built OVER #[x] = (LET zero = x))\n\
                   EXPR FOR ALL #{Wide: Counter} #(GO x :Wide) -> Str = #(\n  \
                   (LET made :Stack = (MAKE x.zero))\n  (\"done\")\n)\n\
                   PRINT (GO ints)";
    let printed = super::run(program);
    assert!(
        printed.starts_with("load: ") && printed.contains("which may not satisfy its annotation"),
        "{printed}"
    );
}

/// A function a generic call returns takes what the call solved, never `Any`, where the load knows
/// the argument only by the type above every binding's: each overload, annotation and `MATCH` arm
/// is judged at what the function carries.
#[test]
fn a_function_a_generic_call_returns_takes_only_what_the_call_solved() {
    let run = |uses: &str, body: &str| {
        super::run(&format!(
            "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
             MODULE ints = (LET zero = 0)\n\
             EXPR FOR ALL #[Elt] #(LOSE x :(Counter WITH {{Carrier = Elt}})) \
             -> :{{it :Counter}} = #({{it = x}})\n\
             EXPR FOR ALL #[Elt] #(EATER x :Elt) -> :(FN :{{v :Elt}} -> Str) \
             = #(FN :{{v :Elt}} -> Str = #(\"eaten\"))\n\
             EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])\n\
             EXPR FOR ALL #[Elt] #(MAYBE x :Elt) -> :(Elt | Null) = #(x)\n\
             {uses}\
             EXPR FOR ALL #{{Wide: Counter}} #(GO x :Wide) -> Str = #(\n  {body}\n)\n\
             PRINT (GO ints)"
        ))
    };
    let strs = "EXPR #(USE f :(FN :{v :Str} -> Str)) -> Str = #(\"strs\")\n";
    let nums = "EXPR #(USE f :(FN :{v :Number} -> Str)) -> Str = #(\"nums\")\n";
    let any = "EXPR FOR ALL #[Elt] #(USE f :(FN :{v :Elt} -> Str)) -> Str = #(\"any\")\n";
    let used = "(USE (EATER (LOSE x).it.zero))";
    assert_eq!(run(&format!("{strs}{nums}{any}"), used), "nums");
    assert_eq!(run(&format!("{strs}{any}"), used), "any");
    let annotated = "(LET f :(FN :{v :Str} -> Str) = (EATER (LOSE x).it.zero))\n  (f {v = \"a\"})";
    let refused = run("", annotated);
    assert!(
        refused.starts_with("load: ") && refused.contains("which may not satisfy its annotation"),
        "{refused}"
    );
    let show = "EXPR #(SHOW xs :(LIST OF Number)) -> Str = #(\"nums\")\n\
                EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #(\"list\")\n";
    let matched = "(MATCH (MAYBE (LOSE x).it.zero) WITH #{Null: \"null\", _: (SHOW (WRAP it))})";
    // `it` under `_` keeps the scrutinee's static type, `Null` among its members.
    assert_eq!(run(show, matched), "list");
}

/// A recursion that builds its next module from a member of this one loads, its type the same at
/// each turn.
#[test]
fn a_recursion_building_a_module_from_a_member_loads() {
    let program = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                   MODULE strs = (LET zero = \"a\")\n\
                   EXPR FOR ALL #[Elt] #(ZERO m :(Counter WITH {Carrier = Elt})) -> Elt = #(m.zero)\n\
                   EXPR FOR ALL #[Elt] #(MAKE x :Elt) -> (Counter WITH {Carrier = Elt}) \
                   = #(MODULE built OVER #[x] = (LET zero = x))\n\
                   EXPR FOR ALL #[Elt] #(TURN x :(Counter WITH {Carrier = Elt}) v :Elt n :Number) \
                   -> Str = #(\n  \
                   (LET made = (MAKE (ZERO x)))\n  \
                   (MATCH n WITH #{0: \"done\", _: (TURN made v (n - 1))})\n)\n\
                   PRINT (TURN strs strs.zero 2)";
    assert_eq!(super::run(program), "done");
}

/// A member read off a `:Module` where a function is wanted is instanced only where the module
/// declares it a quantified function: one it declares at a type is read as it is. A use that wants
/// the member reads it under a guard, since the module may declare none.
#[test]
fn a_plain_member_of_an_unseen_module_is_read_where_its_slot_is_open() {
    for (call, printed) in [
        (
            "(MATCH x WITH #{Steps: (PAIR it.step it.step), _: \"none\"})",
            "pair",
        ),
        ("(MATCH x WITH #{Steps: (CALL it.step it.zero), _: 1})", "0"),
        (
            "(MATCH x WITH #{Steps: (CALL it.step (ID it.zero)), _: 1})",
            "0",
        ),
    ] {
        let program = format!(
            "SIG Steps = #[(VAL zero :Number) (VAL step :(FN :{{x :Number}} -> Number))]\n\
             MODULE plain = ((LET zero = 0) (LET step = (FN :{{x :Number}} -> Number = #(x))))\n\
             EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)\n\
             EXPR FOR ALL #[Elt] #(PAIR x :Elt y :Elt) -> Str = #(\"pair\")\n\
             EXPR FOR ALL #[Elt] #(CALL f :(FN :{{x :Elt}} -> Elt) y :Elt) -> Elt = #(f {{x = y}})\n\
             EXPR #(GO x :Module) -> {result} = #(\n  {call}\n)\n\
             PRINT (GO plain)",
            result = if printed == "pair" { "Str" } else { "Number" },
        );
        assert_eq!(super::run(&program), printed, "{program}");
    }
}

/// A value member read off a module at a meet one part of which is pinned at a closed type picks
/// the overload the pin does.
#[test]
fn a_member_off_a_meet_pinned_in_part_at_a_closed_type_is_at_most_it() {
    for head in [
        "EXPR #(GO x :(Stack WITH {Carrier = Number}))",
        "EXPR #(GO x :@)",
        "EXPR FOR ALL #{Wide: :@} #(GO x :Wide)",
    ] {
        for declared in [
            "((Counter WITH {Carrier = Number}) & Stack)",
            "(Counter & (Stack WITH {Carrier = Number}))",
        ] {
            for read in ["[y.zero]", "(WRAP y.zero)", "[(ID y.zero)]"] {
                let program = format!(
                    "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                     SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
                     MODULE ints = ((LET zero = 0) (LET more = 1))\n\
                     EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)\n\
                     EXPR FOR ALL #[Elt] #(WRAP x :Elt) -> :(LIST OF Elt) = #([x])\n\
                     EXPR FOR ALL #[Elt] #(SHOW xs :(LIST OF Elt)) -> Str = #(\"list\")\n\
                     EXPR #(SHOW xs :(LIST OF Number)) -> Str = #(\"nums\")\n\
                     {} -> Str = #(\n  (LET y :{declared} = x)\n  (SHOW {read})\n)\n\
                     PRINT (GO ints)",
                    head.replace('@', declared)
                );
                assert_eq!(super::run(&program), "nums", "{program}");
            }
        }
    }
}

/// A member read off a meet nested one signature at a time reads each part once, however deep.
#[test]
fn a_member_off_a_deeply_nested_meet_reads_each_part_once() {
    let names = "abcdefghijklmnop".chars();
    let (mut signatures, mut members, mut meet) = (String::new(), String::new(), "Sga".to_string());
    for name in names {
        signatures += &format!(
            "SIG Sg{name} FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL v{name} :Carrier)]\n"
        );
        members += &format!(" (LET v{name} = 0)");
        meet = format!("({meet} & Sg{name})");
    }
    let program = format!(
        "{signatures}MODULE ints = ((LET zero = 0){members})\n\
         EXPR FOR ALL #{{Wide: :{meet}}} #(GO x :Wide) -> Str = #(\n  \
         (LET y :{meet} = x)\n  (PRINT [y.zero])\n  (\"ok\")\n)\nPRINT (GO ints)"
    );
    assert_eq!(super::run(&program), "[0]\nok");
}

/// A `MATCH` whose arms give back a module held at a name bounded by a signature loads under an
/// annotation: naming what a mark over the arms falls on marks nothing itself. The arms give one
/// module at the name, which may not be `x`, so an annotation pinned at `x`'s member refuses it.
#[test]
fn a_module_at_a_name_handed_back_by_every_arm_loads_under_an_annotation() {
    for bound in ["Counter", ":(Counter & Stack)"] {
        for given in [
            "(MATCH n WITH #{0: x, _: x})",
            "(MATCH n WITH #{0: (ID x), _: x})",
            "(MATCH n WITH #{0: x, _: (MATCH n WITH #{1: x, _: x})})",
        ] {
            for declared in ["Counter", "(Counter WITH {Carrier = x.Carrier})", "Wide"] {
                let program = format!(
                    "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                     SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
                     MODULE ints = ((LET zero = 0) (LET more = 1))\n\
                     EXPR FOR ALL #[Elt] #(ID x :Elt) -> Elt = #(x)\n\
                     EXPR FOR ALL #{{Wide: {bound}}} #(GO x :Wide n :Number) -> Str = #(\n  \
                     (LET y :{declared} = {given})\n  (PRINT [y.zero])\n  (\"ok\")\n)\n\
                     PRINT (GO ints 0)"
                );
                let ran = super::run(&program);
                match declared.contains("x.Carrier") {
                    true => assert!(ran.contains("may not satisfy its annotation"), "{ran}"),
                    false => assert_eq!(ran, "[0]\nok", "{program}"),
                }
            }
        }
    }
}

/// A module a `MATCH` arm's generic call builds loads whatever its binder is annotated at, and a
/// path through the binder is the type the call built it at. Beside a part pinned there, an open
/// part may need a wider type, so the load refuses the member at the path.
#[test]
fn a_module_an_arms_generic_call_builds_loads_at_any_annotation() {
    for declared in [
        "",
        " :Stack",
        " :(Stack WITH {Carrier = Elt})",
        " :(Stack & Counter)",
        " :((Stack WITH {Carrier = Elt}) & Counter)",
    ] {
        for given in [
            "(MATCH 1 WITH #{_: (MKS x)})",
            "(MATCH 1 WITH #{0: (MKS x), _: (MKS x)})",
        ] {
            for (returned, body, printed) in [
                ("Elt", "(x)", "a"),
                ("Str", "(LET t :(m.Carrier) = m.zero)\n  (\"ok\")", "ok"),
            ] {
                let program = format!(
                    "SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
                     SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                     EXPR FOR ALL #[El] #(MKS x :El) -> (Stack WITH {{Carrier = El}}) = #(\n  \
                     MODULE m OVER #[x] = ((LET zero = x) (LET more = x))\n  m\n)\n\
                     EXPR FOR ALL #[Elt] #(GO x :Elt) -> {returned} = #(\n  \
                     (LET m{declared} = {given})\n  {body}\n)\n\
                     PRINT (GO \"a\")"
                );
                let ran = super::run(&program);
                match declared.contains("Elt}) &") && returned == "Str" {
                    true => assert!(ran.contains("may not satisfy its annotation"), "{ran}"),
                    false => assert_eq!(ran, printed, "{program}"),
                }
            }
        }
    }
}
