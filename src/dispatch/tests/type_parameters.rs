//! A head reading its own `:Type` parameter, `-> Ty`: the parameter's slot binds a variable of the
//! head's group, which every call solves to the type the slot's argument names — keyworded, by name,
//! or through a signature declaring the callable. Such a callable is read only at the head of a
//! call, and its type argument is written as a type.

use super::run;
use super::statics::{loaded, slot, top};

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
        output
            .starts_with("start\nerror: `EVAL`'s code returned Number, which does not satisfy Str"),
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
