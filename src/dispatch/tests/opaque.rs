//! Opaque values: a value whose static type is exactly an erasing type — `Any`, `Value`,
//! `Value | Type`, `Value | Code` — is held, never read. Each hold loads and prints what the value
//! carries; each read is refused at load, naming the read that made the value opaque, or, in an
//! instance whose `FOR ALL` name the call binds to an erasing type, in the callee's body with the
//! call beneath. The rule is the walk's ([`held_opaque`](crate::values::held_opaque)); the
//! instance's refusals are its stored questions', decided in `scope/site.rs`.

use super::run;

/// A field read off a value read at `Any` is refused at load, naming the read.
#[test]
fn a_field_read_off_an_opaque_value_is_refused_naming_the_read() {
    let source = "\
EXPR #(GRAB box :{p :Any}) -> Number = #(box.p.z)
PRINT (GRAB {p = {x = 1}})";
    assert_eq!(
        run(source),
        "load: <test>:1:41: no overload of `ATTR _ _` admits these arguments:\n  Any, which can never satisfy Module\n  (Any, Identifier), which can never satisfy (Any, Name)\n  Any, which can never satisfy Type\n  `box.p` at <test>:1:42 is read at a type that hides what it holds"
    );
}

/// A name bound to an opaque value is opaque: a field read off it names the read it was bound to.
#[test]
fn a_field_read_through_a_name_bound_to_an_opaque_value_names_the_read() {
    let source = "\
EXPR #(GRAB box :{p :Any}) -> Number = #(
  LET y = box.p
  y.z
)
PRINT (GRAB {p = {x = 1}})";
    assert_eq!(
        run(source),
        "load: <test>:3:3: no overload of `ATTR _ _` admits these arguments:\n  Any, which can never satisfy Module\n  (Any, Identifier), which can never satisfy (Any, Name)\n  Any, which can never satisfy Type\n  `box.p` at <test>:2:11 is read at a type that hides what it holds"
    );
}

/// `Nest`'s `inner` is read at `Any`, so `(USE o.inner)` is refused at load and nothing prints.
#[test]
fn a_member_read_at_any_passed_on_is_refused_and_prints_nothing() {
    let source = "\
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Nest = #[(VAL inner :Any)]
MODULE strs = ((LET zero = \"a\"))
MODULE outer = ((LET inner = strs))
EXPR FOR ALL #[Elt] #(NEEDS n :Elt) -> Number = #(1)
EXPR #(USE m :Counter) -> Number = #(NEEDS m.zero)
EXPR #(VIA o :Nest) -> Number = #(USE o.inner)
PRINT \"start\"
PRINT (VIA outer)";
    assert_eq!(
        run(source),
        "load: <test>:7:34: no overload of `USE _` admits this argument:\n  Any, which can never satisfy SIG FOR ALL #{Carrier: Any} (zero: Carrier)\n  `o.inner` at <test>:7:39 is read at a type that hides what it holds"
    );
}

/// Applying an opaque value is refused at load.
#[test]
fn an_opaque_value_is_never_applied() {
    let source = "\
EXPR #(CALL box :{p :Any}) -> Number = #(box.p {x = 1})
PRINT \"start\"
PRINT (CALL {p = (FN :{x :Number} -> Number = #(x))})";
    assert_eq!(
        run(source),
        "load: <test>:1:41: an opaque value can't be applied\n  `box.p` at <test>:1:42 is read at a type that hides what it holds"
    );
}

/// Comparing an opaque value is refused at load: `==` needs operands a type admits.
#[test]
fn an_opaque_value_is_never_compared() {
    let source = "\
EXPR #(SAME box :{p :Any}) -> Bool = #(box.p == 1)
PRINT \"start\"
PRINT (SAME {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:1:39: no overload of `_ == _` admits these arguments:\n  (Any, Number), which can never satisfy (Any, Any)\n  `box.p` at <test>:1:40 is read at a type that hides what it holds"
    );
}

/// A `MATCH … WITH` over an opaque value is refused at load: narrowing one is refused.
#[test]
fn an_opaque_value_is_never_matched_against_guards() {
    let source = "\
EXPR #(WHICH box :{p :Any}) -> Str = #(MATCH box.p WITH #{1: (\"one\"), _: (\"other\")})
PRINT \"start\"
PRINT (WHICH {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:1:39: an opaque value can't be matched against guards\n  `box.p` at <test>:1:46 is read at a type that hides what it holds"
    );
}

/// A `:!` over a value a binding makes opaque is refused in the words a fresh load refuses it in:
/// whether it is opaque is asked before whether it can satisfy the type.
#[test]
fn a_value_a_binding_makes_opaque_is_never_retyped() {
    let source = "\
EXPR FOR ALL #[Elt] #(FORCE x :Elt) -> Str = #(
  LET y = (x :! Elt)
  \"x\"
)
EXPR #(RELAY box :{p :Any}) -> Str = #(FORCE box.p)
PRINT (RELAY {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:2:11: an opaque value can't be retyped with `:!`\n  `x` at <test>:2:12 is read at a type that hides what it holds\n  in (FORCE box.p) at <test>:5:39"
    );
}

/// A field declared at a `FOR ALL` name a binding makes `Any` is read opaque, as a fresh load reads
/// it with the field declared at `Any`: a `:!`, a comparison and a `MATCH … WITH` each refuse in the
/// fresh load's words, the call beneath. An annotated `LET`, a return, an application and a use each
/// need more than the unbounded name says, so they are refused at the name, whatever a call binds.
#[test]
fn a_field_a_binding_makes_opaque_is_refused_as_a_fresh_load_refuses_it() {
    let program = |head: &str, returns: &str, body: &str| {
        format!(
            "\
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
EXPR {head} -> {returns} = #(
  {body}
)
EXPR #(RELAY box :{{p :Any}}) -> {returns} = #(TELL {{f = box.p}})
PRINT \"start\"
PRINT (RELAY {{p = 1}})"
        )
    };
    let (bound, fresh) = ("FOR ALL #[Elt] #(TELL r :{f :Elt})", "#(TELL r :{f :Any})");
    let hides = "is read at a type that hides what it holds";
    let retyped = "an opaque value can't be retyped with `:!`";
    let beneath = "in (TELL {f = box.p}) at <test>";
    let asked = "FOR ALL #{Elt: Number}";
    assert_eq!(
        run(&program(bound, "Str", "LET y = (r.f :! Elt)\n  \"x\"")),
        format!("load: <test>:4:11: {retyped}\n  `r.f` at <test>:4:12 {hides}\n  {beneath}:7:39")
    );
    assert_eq!(
        run(&program(fresh, "Str", "LET y = (r.f :! Any)\n  \"x\"")),
        format!("load: <test>:4:11: {retyped}\n  `r.f` at <test>:4:12 {hides}")
    );
    let compared = "no overload of `_ == _` admits these arguments:\n  (Any, Number), which can never satisfy (Any, Any)";
    let equal = "LET y = (r.f == 1)\n  \"x\"";
    assert_eq!(
        run(&program(bound, "Str", equal)),
        format!("load: <test>:4:11: {compared}\n  `r.f` at <test>:4:12 {hides}\n  {beneath}:7:39")
    );
    assert_eq!(
        run(&program(fresh, "Str", equal)),
        format!("load: <test>:4:11: {compared}\n  `r.f` at <test>:4:12 {hides}")
    );
    let matched = "an opaque value can't be matched against guards";
    let guarded = "MATCH r.f WITH #{Number: (\"n\"), _: (\"x\")}";
    assert_eq!(
        run(&program(bound, "Str", guarded)),
        format!("load: <test>:3:51: {matched}\n  `r.f` at <test>:4:9 {hides}\n  {beneath}:6:39")
    );
    assert_eq!(
        run(&program(fresh, "Str", guarded)),
        format!("load: <test>:3:36: {matched}\n  `r.f` at <test>:4:9 {hides}")
    );
    assert_eq!(
        run(&program(fresh, "Number", "r.f :! Number")),
        format!("load: <test>:3:39: {retyped}\n  `r.f` at <test>:4:3 {hides}")
    );
    let annotated = "this value is Any, which can never satisfy its annotation Number";
    assert_eq!(
        run(&program(bound, "Number", "LET n :Number = r.f\n  n")),
        format!(
            "load: <test>:4:3: this value is Elt, which may not satisfy its annotation Number\n  \
             `Elt`\u{27}s bound does not say so; `{asked}` would"
        )
    );
    assert_eq!(
        run(&program(fresh, "Number", "LET n :Number = r.f\n  n")),
        format!("load: <test>:4:3: {annotated}\n  `r.f` at <test>:4:19 {hides}")
    );
    let returned = "this body returns Any, which can never satisfy its declared return Number";
    assert_eq!(
        run(&program(bound, "Number", "r.f")),
        format!(
            "load: <test>:3:54: this body returns Elt, which may not satisfy its declared return \
             Number\n  `Elt`\u{27}s bound does not say so; `{asked}` would"
        )
    );
    assert_eq!(
        run(&program(fresh, "Number", "r.f")),
        format!("load: <test>:3:39: {returned}\n  ` r.f ` at <test>:3:39 {hides}")
    );
    let applied = "an opaque value can't be applied";
    assert_eq!(
        run(&program(bound, "Number", "LET g = r.f\n  (g 1)")),
        "load: <test>:5:3: Elt may not be read by Number"
    );
    assert_eq!(
        run(&program(fresh, "Number", "LET g = r.f\n  (g 1)")),
        format!("load: <test>:5:3: {applied}\n  `r.f` at <test>:4:11 {hides}")
    );
    let none = "no overload of `SHOW _` admits this argument:\n  Any, which can never satisfy Str\n  Any, which can never satisfy Number";
    assert_eq!(
        run(&program(bound, "Str", "SHOW r.f")),
        "load: <test>:3:51: no overload of `SHOW _` admits this argument:\n  \
         Elt, which may not satisfy Str\n  Elt, which may not satisfy Number"
    );
    assert_eq!(
        run(&program(fresh, "Str", "SHOW r.f")),
        format!("load: <test>:3:36: {none}\n  `r.f` at <test>:4:8 {hides}")
    );
}

/// A value a binding could make opaque is annotated and returned only at what its name's bound
/// says, so each is refused at the declaration, naming the bound it needs and no call.
#[test]
fn a_value_a_binding_could_make_opaque_is_refused_where_it_is_annotated_or_returned() {
    let source = "\
EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Number = #(
  LET n :Number = x
  n
)
EXPR #(RELAY box :{p :Any}) -> Number = #(TELL box.p)
PRINT \"start\"
PRINT (RELAY {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:2:3: this value is Elt, which may not satisfy its annotation Number\n  `Elt`\u{27}s bound does not say so; `FOR ALL #{Elt: Number}` would"
    );
    let source = "\
EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Number = #(x)
EXPR #(RELAY box :{p :Any}) -> Number = #(TELL box.p)
PRINT \"start\"
PRINT (RELAY {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:1:49: this body returns Elt, which may not satisfy its declared return Number\n  `Elt`\u{27}s bound does not say so; `FOR ALL #{Elt: Number}` would"
    );
}

/// A `:!` over an opaque value is refused at load, `:! Any` among the targets.
#[test]
fn an_opaque_value_is_never_retyped_whatever_the_target() {
    let source = "\
EXPR #(FORCE box :{p :Any}) -> Number = #(box.p :! Number)
PRINT \"start\"
PRINT (FORCE {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:1:42: an opaque value can't be retyped with `:!`\n  `box.p` at <test>:1:43 is read at a type that hides what it holds"
    );
    let source = "\
EXPR #(FORCE box :{p :Any}) -> Str = #(
  LET y = (box.p :! Any)
  \"x\"
)
PRINT (FORCE {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:2:11: an opaque value can't be retyped with `:!`\n  `box.p` at <test>:2:12 is read at a type that hides what it holds"
    );
}

/// Passing an opaque value to a slot of any type but an erasing one is refused at load.
#[test]
fn an_opaque_value_is_never_passed_at_a_type_it_must_satisfy() {
    let source = "\
EXPR #(NEEDS n :Number) -> Number = #(n)
EXPR #(HAND box :{p :Any}) -> Number = #(NEEDS box.p)
PRINT (HAND {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:2:41: no overload of `NEEDS _` admits this argument:\n  Any, which can never satisfy Number\n  `box.p` at <test>:2:48 is read at a type that hides what it holds"
    );
}

/// Annotating an opaque value is refused at load.
#[test]
fn an_opaque_value_is_never_annotated() {
    let source = "\
EXPR #(NOTE box :{p :Any}) -> Number = #(
  LET n :Number = box.p
  n
)
PRINT \"start\"
PRINT (NOTE {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:2:3: this value is Any, which can never satisfy its annotation Number\n  `box.p` at <test>:2:19 is read at a type that hides what it holds"
    );
}

/// Returning an opaque value at a declared type is refused at load.
#[test]
fn an_opaque_value_is_never_returned_at_a_declared_type() {
    let source = "\
EXPR #(GIVE box :{p :Any}) -> Number = #(box.p)
PRINT (GIVE {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:1:41: this body returns Any, which can never satisfy its declared return Number\n  `box.p` at <test>:1:41 is read at a type that hides what it holds"
    );
}

/// Holding an opaque value — a `LET`, a list, a record value, a `FOR ALL` slot, a template, a `JOIN`, a `PRINT` — loads and prints what it carries.
#[test]
fn an_opaque_value_is_held_and_prints_what_it_carries() {
    let source = "\
EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> Elt = #(x)
EXPR #(HOLD box :{p :Any}) -> Str = #(
  LET y = box.p
  PRINT [y, 2]
  PRINT {q = y}
  PRINT (KEEP y)
  PRINT %\"got {y}\"
  PRINT (JOIN [\"got \" y])
  PRINT y
)
PRINT (HOLD {p = {x = 1}})";
    assert_eq!(
        run(source),
        "[{x = 1}, 2]\n{q = {x = 1}}\n{x = 1}\ngot {x = 1}\ngot {x = 1}\n{x = 1}\n{x = 1}"
    );
}

/// A list built over an opaque value is a list of `Any`, which no `(LIST OF Number)` admits.
#[test]
fn a_list_built_over_an_opaque_value_is_a_list_of_any() {
    let source = "\
EXPR #(DOUBLE xs :(LIST OF Number)) -> :(LIST OF Number) = #(xs)
EXPR #(LAUNDER box :{p :Any}) -> :(LIST OF Number) = #(DOUBLE [box.p])
PRINT (LAUNDER {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:2:55: no overload of `DOUBLE _` admits this argument:\n  :(LIST OF Any), which can never satisfy :(LIST OF Number)"
    );
}

/// An opaque argument may bind `Elt` to `Any`, which no `SHOW` takes, so `TELL` is refused where it
/// is declared, naming no call.
#[test]
fn a_use_a_binding_could_make_opaque_is_refused_at_its_declaration() {
    let source = "\
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Str = #(SHOW x)
EXPR #(RELAY box :{p :Any}) -> Str = #(TELL box.p)
PRINT (RELAY {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:3:46: no overload of `SHOW _` admits this argument:\n  Elt, which may not satisfy Str\n  Elt, which may not satisfy Number"
    );
}

/// With a generic `SHOW` beside the two specific ones, an opaque argument selects it, through `TELL` or written in place.
#[test]
fn a_generic_candidate_takes_an_opaque_argument() {
    let source = "\
EXPR #(SHOW n :Number) -> Str = #(\"number\")
EXPR #(SHOW s :Str) -> Str = #(\"string\")
EXPR FOR ALL #[Other] #(SHOW v :Other) -> Str = #(\"any\")
EXPR FOR ALL #[Elt] #(TELL x :Elt) -> Str = #(SHOW x)
EXPR #(RELAY box :{p :Any}) -> Str = #(TELL box.p)
EXPR #(DIRECT box :{p :Any}) -> Str = #(SHOW box.p)
PRINT (RELAY {p = 1})
PRINT (DIRECT {p = 1})";
    assert_eq!(run(source), "any\nany");
}

/// A refusal reaches a list built over an argument a binding could make opaque, a slot an earlier
/// slot solved, and a return of an opaque value at a name.
#[test]
fn a_refusal_reaches_values_built_over_an_opaque_argument() {
    let source = "\
EXPR #(SUM xs :(LIST OF Number)) -> Number = #(0)
EXPR FOR ALL #[Elt] #(TOTAL x :Elt) -> Number = #(SUM [x])
EXPR #(RELAY box :{p :Any}) -> Number = #(TOTAL box.p)
PRINT (RELAY {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:2:50: no overload of `SUM _` admits this argument:\n  :(LIST OF Elt), which may not satisfy :(LIST OF Number)"
    );
    let source = "\
EXPR FOR ALL #[Elt] #(INTO xs :(LIST OF Elt) PUT x :Elt) -> :(LIST OF Elt) = #(xs)
EXPR #(RELAY box :{p :Any}) -> :(LIST OF Number) = #(INTO [1, 2] PUT box.p)
PRINT (RELAY {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:2:53: no overload of `INTO _ PUT _` admits these arguments:\n  (:(LIST OF Number), Any), which can never satisfy :(EXPR FOR ALL #[Elt] #(INTO _ :(LIST OF Elt) PUT _ :Elt) -> :(LIST OF Elt))\n  `box.p` at <test>:2:70 is read at a type that hides what it holds"
    );
    let source = "\
EXPR FOR ALL #[Elt] #(STASH box :{p :Any} BESIDE x :Elt) -> Elt = #(box.p)
PRINT (STASH {p = 1} BESIDE 2)";
    assert_eq!(
        run(source),
        "load: <test>:1:68: this body returns Any, which may not satisfy its declared return Elt\n  `box.p` at <test>:1:68 is read at a type that hides what it holds"
    );
}

/// Each use an opaque value is refused, made in an instance whose `FOR ALL` name the call binds to
/// `Any`, is refused there, the call beneath. An application needs a bound that says what the name
/// takes, so it is refused at its declaration.
#[test]
fn each_instance_refuses_an_opaque_use_with_the_call_beneath() {
    let source = "\
EXPR FOR ALL #[Elt] #(CALL f :Elt) -> Number = #(
  LET r = (f {x = 1})
  0
)
EXPR #(RELAY box :{p :Any}) -> Number = #(CALL box.p)
PRINT \"start\"
PRINT (RELAY {p = (FN :{x :Number} -> Number = #(x))})";
    assert_eq!(
        run(source),
        "load: <test>:2:11: Elt may not be read by :{x :Number}"
    );
    let source = "\
EXPR FOR ALL #[Elt] #(SAME x :Elt) -> Bool = #(x == 1)
EXPR #(RELAY box :{p :Any}) -> Bool = #(SAME box.p)
PRINT \"start\"
PRINT (SAME 1)
PRINT (RELAY {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:1:47: no overload of `_ == _` admits these arguments:\n  (Any, Number), which can never satisfy (Any, Any)\n  `x` at <test>:1:48 is read at a type that hides what it holds\n  in (SAME box.p) at <test>:2:40"
    );
    let source = "\
EXPR FOR ALL #[Elt] #(WHICH x :Elt) -> Str = #(MATCH x WITH #{1: (\"one\"), _: (\"other\")})
EXPR #(RELAY box :{p :Any}) -> Str = #(WHICH box.p)
PRINT \"start\"
PRINT (WHICH 1)
PRINT (RELAY {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:1:47: an opaque value can't be matched against guards\n  `x` at <test>:1:54 is read at a type that hides what it holds\n  in (WHICH box.p) at <test>:2:39"
    );
    let source = "\
EXPR FOR ALL #[Elt] #(FORCE x :Elt) -> Str = #(
  LET y = (x :! Any)
  \"x\"
)
EXPR #(RELAY box :{p :Any}) -> Str = #(FORCE box.p)
PRINT (FORCE 1)
PRINT (RELAY {p = 1})";
    assert_eq!(
        run(source),
        "load: <test>:2:11: an opaque value can't be retyped with `:!`\n  `x` at <test>:2:12 is read at a type that hides what it holds\n  in (FORCE box.p) at <test>:5:39"
    );
}

/// `TWICE … AS Any` is a call at exactly `Any`: it prints, and a field read off it is refused, naming the call.
#[test]
fn a_call_whose_type_parameter_is_given_any_is_opaque() {
    let source = "\
EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(
  EVAL body -> Ty
  EVAL body -> Ty
)
LET r = (TWICE #({z = 3}) AS Any)
PRINT r";
    assert_eq!(run(source), "{z = 3}");
    let source = "\
EXPR #(TWICE body :Expression AS Ty :Type) -> Ty = #(
  EVAL body -> Ty
  EVAL body -> Ty
)
LET r = (TWICE #({z = 3}) AS Any)
PRINT r
PRINT r.z";
    assert_eq!(
        run(source),
        "load: <test>:7:7: no overload of `ATTR _ _` admits these arguments:\n  Any, which can never satisfy Module\n  (Any, Identifier), which can never satisfy (Any, Name)\n  Any, which can never satisfy Type\n  `TWICE #({z = 3}) AS Any` at <test>:5:9 is read at a type that hides what it holds"
    );
}

/// `Value`, `Value | Type` and `Value | Code` read as `Any` is: a field read off one is refused, and holding one prints it.
#[test]
fn every_erasing_type_is_opaque_inside_a_type() {
    let source = "\
EXPR #(GRAB box :{p :Value}) -> Number = #(box.p.z)
PRINT (GRAB {p = {x = 1}})";
    assert_eq!(
        run(source),
        "load: <test>:1:43: no overload of `ATTR _ _` admits these arguments:\n  Value, which can never satisfy Module\n  (Value, Identifier), which can never satisfy (Any, Name)\n  Value, which can never satisfy Type\n  `box.p` at <test>:1:44 is read at a type that hides what it holds"
    );
    let source = "\
EXPR #(GRAB box :{p :(Value | Type)}) -> Number = #(box.p.z)
PRINT (GRAB {p = {x = 1}})";
    assert_eq!(
        run(source),
        "load: <test>:1:52: no overload of `ATTR _ _` admits these arguments:\n  :(Type | Value), which can never satisfy Module\n  (:(Type | Value), Identifier), which can never satisfy (Any, Name)\n  :(Type | Value), which can never satisfy Type\n  `box.p` at <test>:1:53 is read at a type that hides what it holds"
    );
    let source = "\
EXPR #(GRAB box :{p :(Value | Code)}) -> Number = #(box.p.z)
PRINT (GRAB {p = {x = 1}})";
    assert_eq!(
        run(source),
        "load: <test>:1:52: no overload of `ATTR _ _` admits these arguments:\n  :(Code | Value), which can never satisfy Module\n  (:(Code | Value), Identifier), which can never satisfy (Any, Name)\n  :(Code | Value), which can never satisfy Type\n  `box.p` at <test>:1:53 is read at a type that hides what it holds"
    );
    let source = "\
EXPR #(SHOWN box :{p :(Value | Type)}) -> Str = #(
  LET held = box.p
  LET xs = [held, box.p]
  LET r = {q = box.p}
  PRINT box.p
  PRINT xs
  PRINT r
  JOIN [\"got \" box.p]
)
PRINT (SHOWN {p = {x = 1}})";
    assert_eq!(
        run(source),
        "{x = 1}\n[{x = 1}, {x = 1}]\n{q = {x = 1}}\ngot {x = 1}"
    );
}

/// `Value` and its unions are refused as a slot's type and as a return, as `Any` is.
#[test]
fn every_erasing_type_is_refused_on_a_binder() {
    let source = "\
EXPR #(TAKE x :Value) -> Number = #(1)";
    assert_eq!(
        run(source),
        "load: <test>:1:16: Value erases what it holds, so no slot is declared at it; declare a `FOR ALL` name for this slot"
    );
    let source = "\
EXPR #(TAKE x :(Value | Code)) -> Number = #(1)";
    assert_eq!(
        run(source),
        "load: <test>:1:15: :(Code | Value) erases what it holds, so no slot is declared at it; declare a `FOR ALL` name for this slot"
    );
    let source = "\
EXPR #(GIVE x :Number) -> (Value | Type) = #(x)";
    assert_eq!(
        run(source),
        "load: <test>:1:27: :(Type | Value) erases what it holds, so no return is declared at it; declare the type the body returns, `-> Number`"
    );
}

/// `TELL`'s `PAIR either WITH x` selects the one `PAIR`, whatever `x` holds: no use is left to the
/// call for `RELAY`'s binding, which makes `x` opaque, to refuse, and none over `box.p`, opaque
/// where it is written.
///
/// ```text
/// EXPR FOR ALL #[Ty] #(SEL n :(Number | Str) WITH x :Ty) -> Ty = #(x)
/// EXPR FOR ALL #[First, Second] #(PAIR a :First WITH b :Second) -> Str = #("pair")
/// EXPR FOR ALL #[Elt] #(TELL x :Elt IN box :{p :Any} ON a :(Number | Str)) -> Str = #(
///   LET either = (SEL a WITH box.p)
///   PAIR either WITH x
/// )
/// EXPR #(RELAY box :{p :Any}) -> Str = #(TELL box.p IN box ON 1)
/// PRINT (RELAY {p = 1})
/// ```
#[test]
fn a_binding_making_an_argument_opaque_leaves_a_selected_use_selected() {
    let program = |second: &str| {
        format!(
            "\
EXPR FOR ALL #[Ty] #(SEL n :(Number | Str) WITH x :Ty) -> Ty = #(x)
EXPR FOR ALL #[First, Second] #(PAIR a :First WITH b :Second) -> Str = #(\"pair\")
EXPR FOR ALL #[Elt] #(TELL x :Elt IN box :{{p :Any}} ON a :(Number | Str)) -> Str = #(
  LET either = (SEL a WITH box.p)
  PAIR either WITH {second}
)
EXPR #(RELAY box :{{p :Any}}) -> Str = #(TELL box.p IN box ON 1)
PRINT (RELAY {{p = 1}})"
        )
    };
    for second in ["x", "box.p"] {
        assert_eq!(run(&program(second)), "pair", "{second}");
    }
}

/// A use whose overload the load leaves to the call — a key a `USING` fills — refuses an opaque
/// argument, which the run would judge by what it carries: at the `EVAL`'s entry, where an
/// `EXCEPT` takes it.
#[test]
fn a_use_left_to_the_call_refuses_an_opaque_argument() {
    let source = "\
MODULE m = (EXPR #(FROB x :Number) -> Str = #(\"n\"))
LET c = #(FROB (1 :! Any))
PRINT (EVAL (c USING m) -> Str EXCEPT #(it.message))
EVAL (c USING m) -> Str";
    let refusal = "an opaque value can't be passed to a call whose overload the load can't select";
    let read = "`1 :! Any` at <test>:2:16 is read at a type that hides what it holds";
    assert_eq!(
        run(source),
        format!(
            "{refusal}\n  {read}\nerror: <test>:2:10: {refusal}\n  {read}\n  \
             in `EVAL` (EVAL (c USING m) -> Str) at <test>:4:1"
        )
    );
}
