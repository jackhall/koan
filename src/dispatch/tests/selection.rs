//! Which candidate a keyworded call runs: admission by carried type, the class-by-class order,
//! ambiguity, the no-overload miss, and how a user overload meets a builtin's.

use super::run;

#[test]
fn a_candidate_list_keys_on_the_full_bucket_key() {
    assert_eq!(
        run("EXPR #(MOVE x :Number TO y :Number) -> Str = #(\"two\")\nPRINT (MOVE 1)"),
        "load: <test>:2:7: `MOVE _` has no overload visible here"
    );
}

#[test]
fn a_typed_argument_a_candidate_does_not_admit_falls_through_to_the_next() {
    let source = "EXPR #(PICK x :Str) -> Str = #(\"str\")\n\
                  EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Str = #(\"any\")\n\
                  PRINT (PICK 1)\n\
                  PRINT (PICK \"s\")";
    assert_eq!(run(source), "any\nstr");
}

#[test]
fn the_first_class_decides_when_it_orders_the_candidates() {
    let source = "EXPR FOR ALL #[Other] #(SHOW x :Number WITH y :Other) -> Str = #(\"number first\")\n\
                  EXPR FOR ALL #[Elt] #(SHOW x :Elt WITH y :Str) -> Str = #(\"str second\")\n\
                  PRINT (SHOW 1 WITH \"s\")";
    assert_eq!(run(source), "number first");
}

#[test]
fn a_class_that_orders_neither_candidate_passes_both_to_the_next() {
    let source = "EXPR #(MOVE x :(Str | Bool) TO y :Number) -> Str = #(\"narrow\")\n\
                  EXPR FOR ALL #[Other] #(MOVE x :(Number | Str) TO y :Other) -> Str = #(\"wide\")\n\
                  PRINT (MOVE \"s\" TO 1)";
    assert_eq!(run(source), "narrow");
}

#[test]
fn a_keyworded_call_solves_a_group_class_by_class_and_a_call_by_name_jointly() {
    let pair = "EXPR FOR ALL #[Elt] #(PAIR x :(LIST OF Elt) WITH y :(LIST OF Elt)) -> Str = \
                #(\"paired\")\n";
    let mixed = "LET mixed = ({v = [1, \"x\"]} :! :{v :(:(LIST OF :(Number | Str)) | Number)})\n";
    assert_eq!(
        run(&format!("{pair}PRINT (PAIR [1, \"x\"] WITH [1])")),
        "paired"
    );
    assert_eq!(
        run(&format!("{pair}{mixed}PRINT (PAIR [1] WITH mixed.v)")),
        "load: <test>:3:7: no overload of `PAIR _ WITH _` admits these arguments:\n  \
         (:(LIST OF Number), :((LIST OF :(Number | Str)) | Number)), which may not satisfy \
         :(EXPR FOR ALL #[Elt] #(PAIR _ :(LIST OF Elt) WITH _ :(LIST OF Elt)) -> Str)",
        "the first class fixes `Elt`, and each member of the second must lie under it"
    );
    assert_eq!(
        run(&format!("{pair}PRINT (PAIR [1] WITH [1, \"x\"])")),
        "load: <test>:2:7: no overload of `PAIR _ WITH _` admits these arguments:\n  \
         (:(LIST OF Number), :(LIST OF :(Number | Str))), which can never satisfy \
         :(EXPR FOR ALL #[Elt] #(PAIR _ :(LIST OF Elt) WITH _ :(LIST OF Elt)) -> Str)",
        "an exact second argument above `Elt`'s solution refuses the load"
    );
    assert_eq!(
        run(&format!(
            "EXPR #(PAIR 1 WITH 1)\n{pair}\
             PRINT (PAIR [1, \"x\"] WITH [1])\nPRINT (PAIR [1] WITH [1, \"x\"])"
        )),
        "paired\npaired",
        "one class solves both slots jointly"
    );
    assert_eq!(
        run(&format!(
            "LET pair = FN {pair}PRINT (pair {{x = [1], y = [1, \"x\"]}})"
        )),
        "paired",
        "a call by name solves the group jointly"
    );
}

#[test]
fn one_variable_over_both_slots_ranks_before_two_independent_ones() {
    let source = "EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Str = #(\"joint\")\n\
                  EXPR FOR ALL #[First Second] #(PAIR x :First WITH y :Second) -> Str = \
                  #(\"apart\")\n\
                  PRINT (PAIR 1 WITH 2)";
    assert_eq!(run(source), "joint");
}

#[test]
fn one_variable_in_two_classes_takes_its_type_from_the_first() {
    let source = "EXPR FOR ALL #[Elt] #(PAIR x :Elt WITH y :Elt) -> Str = #(\"p\")\n\
                  PRINT (PAIR 1 WITH \"x\")";
    assert_eq!(
        run(source),
        "load: <test>:2:7: no overload of `PAIR _ WITH _` admits these arguments:\n  (Number, Str), \
         which can never satisfy :(EXPR FOR ALL #[Elt] #(PAIR _ :Elt WITH _ :Elt) -> Str)"
    );
}

#[test]
fn a_variable_a_class_did_not_admit_reads_as_its_bound_later() {
    let source = "EXPR #(TAKE x :(Str | (LIST OF Number)) WITH y :Number) -> Str = #(\"mono\")\n\
                  EXPR FOR ALL #[Elt] #(TAKE x :(Number | (LIST OF Elt)) WITH y :Elt) -> Str = \
                  #(\"poly\")\n\
                  PRINT (TAKE [1] WITH 1)";
    assert_eq!(run(source), "mono");
}

#[test]
fn two_admitting_candidates_neither_ranks_first_are_ambiguous_wherever_declared() {
    // Only the run of the composed code tells what `m.sample` is, which the two overloads at
    // `Number` then tie over; the third takes whatever it may be, so the use loads.
    let sampled = "PRINT \"loaded\"\n\
                   SIG Sampled FOR ALL #[Sample] = #[(VAL sample :Sample)]\n\
                   LET parts = [#(MODULE built = (LET sample = 1))]\n\
                   LET m = (EVAL #($..parts) -> Sampled)\n\
                   EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Str = #(\"any\")\n";
    let ambiguous = "ambiguous call of `PICK _`: 2 overloads admit (Number) and none ranks first";
    assert_eq!(
        run(&format!(
            "{sampled}EXPR #(PICK x :Number) -> Str = #(\"a\")\n\
             EXPR #(PICK x :Number) -> Str = #(\"b\")\n\
             PRINT (PICK m.sample)"
        )),
        format!("loaded\nerror: <test>:8:7: {ambiguous}"),
        "one scope"
    );
    assert_eq!(
        run(&format!(
            "{sampled}EXPR #(PICK x :Number) -> Str = #(\"outer\")\n\
             EXPR #(INNER) -> Str = #(\n  \
             EXPR #(PICK x :Number) -> Str = #(\"inner\")\n  \
             PICK m.sample\n\
             )\n\
             PRINT (INNER)"
        )),
        format!("loaded\nerror: <test>:9:3: {ambiguous}"),
        "no scope shadows another's overload"
    );
}

#[test]
fn a_certain_ambiguity_refuses_the_load() {
    assert_eq!(
        run("EXPR #(PICK x :Number) -> Str = #(\"a\")\n\
             EXPR #(PICK x :Number) -> Str = #(\"b\")\n\
             PRINT (PICK 1)"),
        "load: <test>:3:7: ambiguous call of `PICK _`: 2 overloads admit (Number) and none ranks \
         first",
        "one scope"
    );
    assert_eq!(
        run("EXPR #(PICK x :Number) -> Str = #(\"outer\")\n\
             EXPR #(INNER) -> Str = #(\n  \
             EXPR #(PICK x :Number) -> Str = #(\"inner\")\n  \
             PICK 1\n\
             )\n\
             PRINT (INNER)"),
        "load: <test>:4:3: ambiguous call of `PICK _`: 2 overloads admit (Number) and none ranks \
         first",
        "no scope shadows another's overload"
    );
}

#[test]
fn no_admitting_candidate_is_a_miss_naming_the_argument_types() {
    assert_eq!(
        run("LET r = ({v = \"a\"} :! :{v :(Number | Str)})\nPRINT (r.v + 1)"),
        "load: <test>:2:7: no overload of `_ + _` admits these arguments:\n  \
         (:(Number | Str), Number), which may not satisfy (Number, Number)",
        "a use no candidate takes the whole of refuses the load"
    );
    assert_eq!(
        run("PRINT (\"a\" + 1)"),
        "load: <test>:1:7: no overload of `_ + _` admits these arguments:\n  Str, which can never \
         satisfy Number",
        "a use no candidate can admit refuses the load"
    );
    assert_eq!(
        run("EXPR #(PICK x :Str) -> Str = #(\"a\")\nPRINT (PICK {n = 1})"),
        "load: <test>:2:7: no overload of `PICK _` admits this argument:\n  :{n :Number}, which can \
         never satisfy Str"
    );
}

#[test]
fn a_builtin_wins_a_tie_with_a_user_overload() {
    assert_eq!(
        run("OP #(==) OVER Any -> Bool = #(false)\nPRINT (1 == 1)"),
        "true"
    );
    assert_eq!(
        run("EXPR FOR ALL #[Elt] #(PRINT x :Elt) -> Str = #(\"mine\")\nPRINT 1"),
        "1"
    );
}

#[test]
fn a_user_equality_is_selected_in_the_builtin_s_place_for_its_type() {
    let source = "NEWTYPE Point = :{x :Number, y :Number}\n\
                  OP #(==) OVER Point -> Bool = #(true)\n\
                  PRINT ((Point {x = 1, y = 2}) == (Point {x = 3, y = 4}))\n\
                  PRINT (1 == 2)\n\
                  PRINT ((Point {x = 1, y = 2}) != (Point {x = 3, y = 4}))";
    assert_eq!(run(source), "true\nfalse\nfalse");
}

#[test]
fn a_user_print_is_selected_for_its_type() {
    let source = "EXPR #(PRINT x :Number) -> Str = #(\"mine\")\n\
                  PRINT 1\n\
                  PRINT \"s\"\n\
                  PRINT (PRINT 2)";
    assert_eq!(run(source), "s\nmine");
}

#[test]
fn a_user_operator_is_admitted_beside_a_builtin_it_does_not_overlap() {
    assert_eq!(
        run("OP #(+) OVER Str = #(\"joined\")\nPRINT (\"a\" + \"b\")\nPRINT (1 + 2)"),
        "joined\n3"
    );
    assert_eq!(
        run("OP #(+) OVER Number = #(0)\nPRINT (1 + 2)"),
        "load: <test>:1:1: this overload of `_ + _` takes operands the builtin \
         :(EXPR #(_ :Number + _ :Number) -> Number) already takes"
    );
    assert_eq!(
        run("EXPR #(ADD) -> Number = #(\n  OP #(+) OVER Number = #(0)\n  1 + 2\n)"),
        "load: <test>:2:3: this overload of `_ + _` takes operands the builtin \
         :(EXPR #(_ :Number + _ :Number) -> Number) already takes",
        "a body nested in the program is checked with it"
    );
}

#[test]
fn a_quantified_operator_is_checked_for_overlaps_at_its_bounds() {
    assert_eq!(
        run("EXPR FOR ALL #[Elt] #(x :Elt + y :Elt) -> Str = #(\"mine\")\nPRINT (1 + 2)"),
        "load: <test>:1:1: this overload of `_ + _` takes operands the builtin \
         :(EXPR #(_ :Number + _ :Number) -> Number) already takes",
        "`Elt` may be `Number`, where the builtin already takes the operands"
    );
    assert_eq!(
        run("EXPR FOR ALL #{Elt: Str} #(x :Elt - y :Elt) -> Str = #(\"mine\")\nPRINT (5 - 2)"),
        "3",
        "no `Elt` within `Str` meets the builtin's `Number` operands"
    );
}

#[test]
fn code_an_eval_runs_is_checked_for_overlaps_where_it_runs() {
    let source = "LET q = #((OP #(+) OVER Number = #(0)) (1 + 2))\n\
                  PRINT \"loaded\"\n\
                  EVAL q -> Number";
    assert_eq!(
        run(source),
        "loaded\nerror: <test>:1:11: this overload of `_ + _` takes operands the builtin \
         :(EXPR #(_ :Number + _ :Number) -> Number) already takes\n  in `EVAL` (EVAL q -> Number) at <test>:3:1"
    );
}

#[test]
fn an_opaque_argument_contributes_any_to_a_group_so_the_call_is_not_a_miss() {
    let source = "LET either = ({v = 1} :! :{v :Any})\n\
                  EXPR FOR ALL #[Elt] #(BOTH x :Elt AND y :Elt) -> Str = #(\"both\")\n\
                  PRINT (BOTH either.v AND \"s\")";

    assert_eq!(
        run(source),
        "both",
        "an opaque argument is `Any` to the group, which `Str` also fits"
    );
}

#[test]
fn a_piece_that_does_not_fit_falls_through_to_another_overload() {
    let source = "EXPR FOR ALL #{Elt: :{size :Any}} #(SIZE n :(Elt.size) OF x :Elt) -> Number = #(1)\n\
                  EXPR #(SIZE n :Str OF x :{size :Number}) -> Number = #(2)\n\
                  PRINT (SIZE \"s\" OF {size = 1})\n\
                  PRINT (SIZE 5 OF {size = 1})";
    assert_eq!(run(source), "2\n1");
}

#[test]
fn a_head_over_a_piece_outranks_one_over_free_variables() {
    let source = "EXPR FOR ALL #{Elt: :{size :Any}} #(SIZE n :(Elt.size) OF x :Elt) -> Number = #(1)\n\
                  EXPR FOR ALL #[Av, Bv] #(SIZE n :Av OF x :Bv) -> Number = #(2)\n\
                  PRINT (SIZE [] OF {size = [1]})\n\
                  PRINT (SIZE [1] OF {size = [1]})";
    assert_eq!(run(source), "1\n1");
}

/// `count` overloads of `PICK`, one taking anything and the others each at a nominal type of its
/// own, beside a `FOR ALL` use of `PICK` that keeps every one, called at the sixth.
pub(super) fn overloads(count: usize) -> String {
    let mut source = String::from("EXPR FOR ALL #[Elt] #(PICK x :Elt) -> Number = #(0)\n");
    for at in 1..count {
        source.push_str(&format!("NEWTYPE Ty{at} = Number\n"));
    }
    for at in 1..count {
        source.push_str(&format!("EXPR #(PICK x :Ty{at}) -> Number = #({at})\n"));
    }
    source.push_str("EXPR FOR ALL #[Elt] #(TRY x :Elt) -> Number = #(PICK x)\n");
    source.push_str("PRINT (TRY (Ty5 3))");
    source
}

#[test]
fn a_use_keeping_sixty_four_candidates_loads() {
    assert_eq!(run(&overloads(64)), "5");
}

/// A `MATCH` of 64 arms, `0:` to `62:` and `_:`, over `scrutinee`, printing the arm it takes.
fn sixty_four_arms(scrutinee: &str) -> String {
    let arms: Vec<String> = (0..63).map(|at| format!("{at}: ({at})")).collect();
    format!("MATCH {scrutinee} WITH #{{{}, _: (0)}}", arms.join(", "))
}

#[test]
fn a_match_of_sixty_four_arms_loads() {
    let quantified = format!(
        "EXPR FOR ALL #[Elt] #(TRY x :Elt) -> Number = #(\n  {}\n)\nPRINT (TRY 5)",
        sixty_four_arms("x")
    );
    assert_eq!(run(&quantified), "5");
    let closed = format!("LET x = 5\nPRINT ({})", sixty_four_arms("x"));
    assert_eq!(run(&closed), "5");
}
