//! Bodies of many statements: what the load and the run look up over one, which grows linearly in
//! its statements, since each lookup reads the facts of one statement, one unit or one key.

use crate::scope::LOOKED_UP;

use super::{assert_linear, run};

/// `SIG Counter`, and `MODULE ints`, which fits it.
const COUNTER: &str = "SIG Counter FOR ALL #[Carrier] = \
                       #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]\n\
                       MODULE ints = ((LET zero = 0) \
                       (LET succ = (FN :{x :Number} -> Number = #(x + 1))))\n";

/// `count` of each kind of statement a lookup over a body serves, each reading the module `over`:
/// a view bound whole, a view held in place, a module, a keyworded function and a bucket
/// declaration.
fn statements(count: usize, over: &str) -> Vec<String> {
    (0..count)
        .flat_map(|at| {
            [
                format!("(LET view{at} = ({over} :| Counter))"),
                format!("(LET zero{at} = (({over} :| Counter).zero))"),
                format!("(MODULE made{at} OVER #[{over}] = (LET v = {over}.zero))"),
                format!("(EXPR #(RANK{at} 2 BY 1))"),
                format!("(EXPR #(RANK{at} x :Number BY y :Number) -> Number = #(x + y))"),
            ]
        })
        .collect()
}

/// Assert that the lookups over a body the load and the run of `source` make grow linearly.
fn assert_looked_up_linearly(what: &str, source: impl Fn(usize) -> String) {
    assert_linear(what, |n| {
        LOOKED_UP.with(|count| count.set(0));
        assert_eq!(run(&source(n)), "done");
        LOOKED_UP.with(std::cell::Cell::get)
    });
}

#[test]
fn a_wide_program_looks_up_each_statement_s_facts_alone() {
    assert_looked_up_linearly("a program's lookups", |n| {
        let statements = statements(n, "ints").join("\n");
        format!("{COUNTER}{statements}\nPRINT \"done\"")
    });
}

#[test]
fn a_wide_function_looks_up_each_statement_s_facts_alone() {
    assert_looked_up_linearly("a function's lookups", |n| {
        let statements = statements(n, "m").join("\n  ");
        format!(
            "{COUNTER}LET f = (FN :{{m :Counter}} -> Str = #(\n  {statements}\n  (\"done\")\n))\n\
             PRINT (f {{m = ints}})"
        )
    });
}

/// One unit binds every member of a component.
#[test]
fn mutually_recursive_functions_look_up_each_one_s_facts_alone() {
    assert_looked_up_linearly("a component's lookups", |n| {
        let functions: String = (0..n)
            .map(|at| {
                let next = (at + 1) % n;
                format!(
                    "LET f{at} = (FN :{{x :Number}} -> Number = #(f{next} {{x = x}}))\n\
                     EXPR #(KEY{at} x :Number) -> Number = #(f{at} {{x = x}})\n"
                )
            })
            .collect();
        format!("{functions}PRINT \"done\"")
    });
}
