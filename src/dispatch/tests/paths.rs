//! Paths: a type member read through a module at load, as the load resolves it off the module's
//! content tree, against what the run binds, and the law that a load verdict over drawn functor
//! programs holds at every run.

use proptest::prelude::*;

use crate::scope::{Leaf, Resolved, Tree};

use super::super::walk::unnarrowed;
use super::run;
use super::statics::{body, interval, let_narrowing, loaded, narrowing};

/// `SIG Counter`, `MODULE ints`, which fits it, and `SAME`, which solves one variable from two
/// arguments.
const COUNTER: &str = "SIG Counter FOR ALL #[Carrier] = \
                       #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]\n\
                       MODULE ints = ((LET zero = 0) \
                       (LET succ = (FN :{x :Number} -> Number = #(x + 1))))\n\
                       EXPR FOR ALL #[Elt] #(SAME a :Elt AND b :Elt) -> Elt = #(a)\n";

/// `(SAME a AND b)` bound by `LET s` in `source`'s top level, after `COUNTER`: its narrowing.
fn same(source: &str) -> String {
    narrowing(&format!("{COUNTER}{source}"), "s")
}

/// Two member reads through one path share a type at load, so a call solving one variable from
/// both is *always*: through a view the load sees all of, and through a parameter, where the path
/// is the load's own variable, which the run binds by reading the module.
#[test]
fn member_reads_through_one_path_share_a_type() {
    let view = "LET v = (ints :| Counter)\nLET s = (SAME v.zero AND (v.succ {x = v.zero}))\n";
    assert_eq!(same(view), "selected");
    assert_eq!(run(&format!("{COUNTER}{view}PRINT s")), "Carrier(0)");
    let step = "LET step = (FN :{m :Counter} -> Str = \
                #((LET s = (SAME m.zero AND (m.succ {x = m.zero}))) (PRINT s)))\n";
    loaded(&format!("{COUNTER}{step}"), |program| {
        let step = body(program, program.shape(), "step");
        assert_eq!(let_narrowing(program, step, "s"), "selected");
    });
    assert_eq!(
        run(&format!(
            "{COUNTER}{step}(step {{m = (ints :| Counter)}})\n(step {{m = ints}})"
        )),
        "Carrier(0)\n0"
    );
}

/// A path through a module parameter is the load's own variable, which no layer's table of closed
/// types closes where the run's instance selects `SAME`: the frame's binding closes it, writing in
/// the module each call passes, so the selected candidate's points close at the run.
#[test]
fn a_path_through_a_module_parameter_closes_under_the_frames_binding() {
    let step = "LET step = (FN :{m :Counter} -> Str = \
                #((LET s = (SAME m.zero AND (m.succ {x = m.zero}))) (PRINT s)))\n";
    crate::scope::REBOUND.with(|count| count.set(0));
    crate::scope::RIGID_AT_RUN.with(|count| count.set(0));
    assert_eq!(
        run(&format!(
            "{COUNTER}{step}(step {{m = (ints :| Counter)}})\n(step {{m = ints}})"
        )),
        "Carrier(0)\n0"
    );
    assert!(crate::scope::REBOUND.with(std::cell::Cell::get) > 0);
    assert_eq!(crate::scope::RIGID_AT_RUN.with(std::cell::Cell::get), 0);
}

/// A path through a member of a module parameter closes under the frame's binding: the module the
/// call passes is read through its body's laid member, which pins `ECHO`'s carrier, so no rigid
/// contribution reaches the run.
#[test]
fn a_path_through_a_parameters_member_closes_under_the_frames_binding() {
    let source = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                  EXPR FOR ALL #[Cr] #(ECHO elem :(Counter WITH {Carrier = Cr})) -> Cr = \
                  #(elem.zero)\n\
                  MODULE ints = ((LET zero = 0))\n\
                  SIG Outer = #[(VAL inner :Counter)]\n\
                  MODULE outer = ((LET inner = ints))\n\
                  EXPR #(INNER o :Outer) -> Number = #(ECHO o.inner)\n\
                  PRINT (INNER outer)";
    crate::scope::REBOUND.with(|count| count.set(0));
    crate::scope::RIGID_AT_RUN.with(|count| count.set(0));
    assert_eq!(run(source), "0");
    assert!(crate::scope::REBOUND.with(std::cell::Cell::get) > 0);
    assert_eq!(crate::scope::RIGID_AT_RUN.with(std::cell::Cell::get), 0);
}

/// The frame's binding closes every type a layer's table closes, as the table closes it: a view
/// read at the top level over a module a statement seam binds, a view over a module whose tree
/// another bound binder holds, and a view over a module capturing a parameter the frame binds
/// retyped to its declared signature.
#[test]
fn a_frames_binding_closes_what_the_layers_close() {
    let calls = "LET one = (asc :| Ordered)\nLET two = (desc :| Ordered)\n\
                 LET a = (BUILD one)\nLET b = (BUILD one)\nLET c = (BUILD two)\n\
                 PRINT (SAME a.zero AND b.zero)";
    let holders = "SIG Holder FOR ALL #[Elt] = #[(VAL held :Elt)]\n\
                   EXPR #(PAIR xs :(LIST OF Number)) -> Number = \
                   #((MODULE a OVER #[xs] = (LET held = xs)) (MODULE b OVER #[xs] = (LET held = xs)) \
                   (LET u = (a :| Holder)) (USING a SCOPE ((LET w = (b :| Holder)))) (1))\n\
                   PRINT (PAIR [1, 2])";
    let sets = "LET x :((MAKESET asc).Set) = (MAKESET asc).empty\nPRINT x";
    let printed = [
        run(&format!("{ORDERED}{calls}")),
        run(holders),
        run(&format!("{ORDERED}{sets}")),
    ];
    assert_eq!(printed, ["Carrier(1)", "1", "Set([1])"]);
}

/// The load reads two paths by their content trees: opaque views of bodies of different code are
/// *never* one type, two views of one module *always*, a member a body binds or `:!` solves is the
/// type it is, and a parameter's path against any other is *maybe*.
#[test]
fn two_paths_compare_by_their_content_trees() {
    assert_eq!(
        run(&format!(
            "{COUNTER}MODULE m2 = ((LET zero = 0) \
             (LET succ = (FN :{{x :Number}} -> Number = #(x + 2))))\n\
             LET meters = (ints :| Counter)\nLET feet = (m2 :| Counter)\n\
             PRINT (SAME meters.zero AND feet.zero)"
        )),
        "load: <test>:7:7: no overload of `SAME _ AND _` admits these arguments:\n  (Carrier, \
         Carrier), which can never satisfy :(EXPR FOR ALL #[Elt] #(SAME _ :Elt AND _ :Elt) -> Elt)"
    );
    let twice =
        "LET a = (ints :| Counter)\nLET b = (ints :| Counter)\nLET s = (SAME a.zero AND b.zero)\n";
    assert_eq!(same(twice), "selected");
    assert_eq!(run(&format!("{COUNTER}{twice}PRINT s")), "Carrier(0)");
    let never = "this value is Str, which can never satisfy its annotation Number";
    assert_eq!(
        run(&format!(
            "{COUNTER}MODULE b = ((LET Carrier = Number) (LET zero = 0))\nLET x :(b.Carrier) = \"s\""
        )),
        format!("load: <test>:5:1: {never}")
    );
    assert_eq!(
        run(&format!(
            "{COUNTER}LET x :((ints :! Counter).Carrier) = \"s\""
        )),
        format!("load: <test>:4:1: {never}")
    );
    assert_eq!(
        run(&format!(
            "{COUNTER}LET x :((ints :! Counter).Carrier) = 1\nPRINT x"
        )),
        "1"
    );
    loaded(
        &format!(
            "{COUNTER}LET v = (ints :| Counter)\n\
             LET f = (FN :{{p :Counter}} -> Number = \
             #((LET s = (SAME p.zero AND v.zero)) (0)))"
        ),
        |program| {
            let f = body(program, program.shape(), "f");
            assert_eq!(let_narrowing(program, f, "s"), "full");
        },
    );
}

/// `SIG Ordered`, two modules of different content that fit it, two signatures over a head
/// parameter, `SAME`, and functors over an `Ordered` module.
const ORDERED: &str = "SIG Ordered = #[(VAL compare :Number)]\n\
                       MODULE asc = (LET compare = 1)\n\
                       MODULE desc = (LET compare = 2)\n\
                       SIG Collection FOR ALL #[Set] = #[(VAL empty :Set)]\n\
                       SIG Zeroed FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                       EXPR FOR ALL #[Elt] #(SAME a :Elt AND b :Elt) -> Elt = #(a)\n\
                       EXPR #(MAKESET elem :Ordered) -> Collection = #(\n  \
                       (MODULE built OVER #[elem] = (LET empty = [elem.compare]))\n  \
                       (built :| Collection))\n\
                       EXPR #(CONSTANT elem :Ordered) -> Collection = #(\n  \
                       (MODULE built = (LET empty = [0]))\n  \
                       (built :| Collection))\n\
                       EXPR #(BUILD elem :Ordered) -> Zeroed = #(\n  \
                       (LET start = elem.compare)\n  \
                       (MODULE built OVER #[start] = (LET zero = start))\n  \
                       (built :| Zeroed))\n\
                       EXPR #(PICK elem :Ordered) -> Collection = #(\n  \
                       (MODULE built OVER #[elem] = (LET empty = elem))\n  \
                       (built :| Collection))\n";

/// A call unfolds: a path through it written at two sites is one type at load, the carrier the
/// run's value carries; calls over arguments of different content are *never* one type; and a
/// functor that ignores its argument gives one type over two arguments.
#[test]
fn a_path_through_a_call_is_the_carrier_the_run_computes() {
    // The run checks in debug builds that the value carries a type within its exact static type.
    assert_eq!(
        run(&format!(
            "{ORDERED}LET x :((MAKESET asc).Set) = (MAKESET asc).empty\n\
             LET y :((MAKESET asc).Set) = x\nPRINT y"
        )),
        "Set([1])"
    );
    assert_eq!(
        run(&format!(
            "{ORDERED}PRINT (SAME (MAKESET asc).empty AND (MAKESET desc).empty)"
        )),
        "load: <test>:20:7: no overload of `SAME _ AND _` admits these arguments:\n  (Set, Set), \
         which can never satisfy :(EXPR FOR ALL #[Elt] #(SAME _ :Elt AND _ :Elt) -> Elt)"
    );
    assert_eq!(
        narrowing(
            &format!("{ORDERED}LET s = (SAME (CONSTANT asc).empty AND (CONSTANT desc).empty)"),
            "s"
        ),
        "selected"
    );
}

/// A node's site is its first part's too: a functor's last statement written with no group of its
/// own, `(built :| Collection)` on the body's one line, is the view, not its operand.
#[test]
fn a_functor_body_on_one_line_unfolds_to_its_view() {
    let functor = "EXPR #(ONELINE elem :Ordered) -> Collection = \
                   #((MODULE built OVER #[elem] = (LET empty = [elem.compare])) \
                   (built :| Collection))\n";
    assert_eq!(
        run(&format!(
            "{ORDERED}{functor}LET x :((ONELINE asc).Set) = (ONELINE asc).empty\nPRINT x"
        )),
        "Set([1])"
    );
}

/// A functor's call keys its path on the call's arguments: two calls of `BUILD` over one argument
/// are one type. Over two of different content, which the load reads through each argument's
/// view, they are two views it knows, whose carriers no binding makes one: refused at load.
#[test]
fn a_leaf_a_call_binds_keys_its_path_on_the_arguments() {
    let calls = "LET one = (asc :| Ordered)\nLET two = (desc :| Ordered)\n\
                 LET a = (BUILD one)\nLET b = (BUILD one)\nLET c = (BUILD two)\n";
    let read = |pair: &str| narrowing(&format!("{ORDERED}{calls}LET s = (SAME {pair})"), "s");
    assert_eq!(read("a.zero AND b.zero"), "selected");
    let refused = run(&format!("{ORDERED}{calls}LET s = (SAME a.zero AND c.zero)"));
    assert!(
        refused.starts_with("load:") && refused.contains("(Carrier, Carrier), which can never"),
        "{refused}"
    );
    assert_eq!(
        run(&format!("{ORDERED}{calls}PRINT (SAME a.zero AND b.zero)")),
        "Carrier(1)"
    );
}

/// A view of a module capturing two closures that call each other is closed, so the load knows
/// its signature exactly, carrier and all, as the run builds it.
#[test]
fn a_view_of_closures_that_call_each_other_has_its_carrier_at_load() {
    let source = "SIG Hh FOR ALL #[Carrier] = #[(VAL h :(FN :{n :Carrier} -> Carrier))]\n\
                  EXPR #(PAIRED base :Number) -> Hh = #(\n  \
                  (LET f = (FN :{n :Number} -> Number = #(g {n = n})))\n  \
                  (LET g = (FN :{n :Number} -> Number = #(f {n = base})))\n  \
                  MODULE m OVER #[f g] = (LET h = f))\n\
                  LET p = (PAIRED 1)\nLET v = (p :| Hh)\nLET w = (p :| Hh)\n";
    loaded(source, |program| {
        assert!(interval(program, program.shape(), "v").is_exact());
    });
    assert_eq!(
        run(&format!(
            "{source}EXPR FOR ALL #[Elt] #(SAME a :Elt AND b :Elt) -> Elt = #(a)\n\
                      PRINT (SAME v.h AND w.h)"
        )),
        ":(FN :{n :Carrier} -> Carrier)"
    );
}

/// A type expression reading a path through a call written in place whose tree holds a leaf
/// refuses the load: the run builds no module there.
#[test]
fn a_type_through_an_inline_call_over_a_leaf_refuses_the_load() {
    assert_eq!(
        run(&format!(
            "{ORDERED}EXPR #(USE p :Ordered) -> Number = #(LET x :((PICK p).Set) = 1)"
        )),
        "load: <test>:20:46: this type reads a member of a module built by a call written in \
         place, and a call in a type is never made; bind the call with `LET` to name its type"
    );
}

/// An inline path the elaborator never reaches, after a meet it leaves unknown over a `FOR ALL`
/// name, refuses the load as one it reaches does.
#[test]
fn a_type_through_an_inline_call_after_an_unknown_refuses_the_load() {
    assert_eq!(
        run(&format!(
            "{ORDERED}EXPR FOR ALL #[Elt] #(USE p :Ordered AND e :Elt) -> Number = \
             #(LET t = :{{a :(Elt & Number) b :((PICK p).Set)}})"
        )),
        "load: <test>:20:96: this type reads a member of a module built by a call written in \
         place, and a call in a type is never made; bind the call with `LET` to name its type"
    );
}

/// A quote's code that leaves a path's root name open reads the path as a path, left for the code's
/// `EVAL` to read through what it is run with.
#[test]
fn a_path_through_a_name_a_quote_leaves_open_is_left_for_its_eval() {
    assert_eq!(
        run("LET q = #(LET y :(m.Carrier) = 1)\nPRINT \"loaded\""),
        "loaded"
    );
}

/// Once the load ends, each path over a tree with a leaf reads back that tree: through a parameter,
/// a leaf on it; through a call that unfolds, the view it builds over the leaf it binds.
/// `SIG Mapper`, whose `apply` is quantified over its own `Elt` and the signature's `Carrier`,
/// `MODULE nums`, which fits it at `Number`, and `PASS`, which returns its argument at `Mapper`
/// with `Carrier` pinned to `Number`, and `LOOSE`, which leaves it unpinned.
const MAPPER: &str = "SIG Mapper FOR ALL #[Carrier] = #[(VAL seed :Carrier) \
                      (VAL apply :(FN FOR ALL #[Elt] :{x :Carrier, y :Elt} -> Elt))]\n\
                      MODULE nums = ((LET seed = 1) \
                      (LET apply = (FN FOR ALL #[Elt] :{x :Number, y :Elt} -> Elt = #(y))))\n\
                      EXPR #(PASS m :Mapper) -> (Mapper WITH {Carrier = Number}) = #(m)\n\
                      EXPR #(LOOSE m :Mapper) -> Mapper = #(m)\n";

/// A quantified member read through any module-valued expression is instanced at load where the
/// load can name every head parameter it is over: through a call's result over a module it does
/// not know, by the name the call's holder gives the type the module carries, written in place
/// as through a `LET`. A call's head reads the member as it is, and the run solves the call.
#[test]
fn a_quantified_member_through_a_module_is_instanced_where_the_load_names_its_parameters() {
    let wanted = "LET go :(FN :{x :Number, y :Number} -> Number)";
    assert_eq!(
        run(&format!(
            "{MAPPER}{wanted} = (PASS nums).apply\nPRINT (go {{x = 1, y = 2}})"
        )),
        "2"
    );
    // The load computes what `nums` fits `Mapper` at, as the run does, so `LOOSE`'s header pins
    // `Carrier`; over a parameter, whose module the load does not know, it does not.
    assert_eq!(
        run(&format!(
            "{MAPPER}{wanted} = (LOOSE nums).apply\nPRINT (go {{x = 1, y = 2}})"
        )),
        "2"
    );
    // Over a parameter, `LOOSE m` is held where it is written, as a `LET` holds it.
    for held in [
        format!("{wanted} = (LOOSE m).apply"),
        format!("LET held = (LOOSE m)\n  {wanted} = held.apply"),
    ] {
        let via =
            format!("EXPR #(VIA m :Mapper) -> Number = #(\n  {held}\n  go {{x = 1, y = 2}}\n)\n");
        assert_eq!(
            run(&format!("{MAPPER}{via}PRINT (VIA nums)")),
            "2",
            "{held}"
        );
    }
    assert_eq!(
        run(&format!(
            "{MAPPER}PRINT ((PASS nums).apply {{x = 1, y = \"s\"}})\n\
             PRINT ((LOOSE nums).apply {{x = 1, y = \"t\"}})"
        )),
        "s\nt"
    );
}

/// A quantified member read through a module parameter is over the parameter's path for each
/// head parameter it names, so whether it has an instance under the type it is wanted at is a
/// question the call's module answers: `nums` takes a `Number` where `strs` cannot.
#[test]
fn a_quantified_member_over_a_parameter_s_path_is_instanced_where_the_module_binds() {
    let direct = "EXPR #(DIRECT m :Mapper) -> :(FN :{x :Number, y :Number} -> Number) = \
                  #(LET go :(FN :{x :Number, y :Number} -> Number) = m.apply)\n";
    assert_eq!(
        run(&format!("{MAPPER}{direct}PRINT (DIRECT nums)")),
        ":(FN :{x :Number y :Number} -> Number)"
    );
    let strs = "MODULE strs = ((LET seed = \"a\") \
                (LET apply = (FN FOR ALL #[Elt] :{x :Str, y :Elt} -> Elt = #(y))))\n";
    assert!(
        run(&format!("{MAPPER}{strs}{direct}PRINT (DIRECT strs)")).starts_with("load: "),
        "`strs` takes no `Number`"
    );
}

/// Under a call, the binding names the module, so a quote's code over it types as a load
/// declaring that module does: `USEIT nums` pins `Carrier` where the code reads `$m`.
#[test]
fn a_quantified_member_through_a_spliced_module_parameter_is_instanced_under_the_call() {
    let fun = ":(FN :{x :Number, y :Number} -> Number)";
    let wanted = format!("LET go {fun}");
    assert_eq!(
        run(&format!(
            "{MAPPER}EXPR #(USEIT m :Mapper) -> {fun} = \
             #(EVAL #({wanted} = $m.apply) -> {fun})\nPRINT (USEIT nums)"
        )),
        ":(FN :{x :Number y :Number} -> Number)"
    );
}

#[test]
fn each_open_path_reads_back_its_tree() {
    let source = format!(
        "{ORDERED}EXPR #(USE p :Zeroed) -> Number = #(LET x :(p.Carrier) = 1)\n\
         LET one = (asc :| Ordered)\nLET a = (BUILD one)\nLET z = a.zero"
    );
    loaded(&source, |program| {
        let (root, facts) = (program.shape(), program.facts());
        let mut names: Vec<_> = (facts.own_units())
            .flat_map(|(_, (record, _))| record.paths.iter())
            .filter(|((at, _), _)| *at == root.segment())
            .map(|((_, name), _)| *name)
            .collect();
        names.sort();
        let trees = names.into_iter().filter_map(|name| {
            let (entry, resolution) = facts.path(&program.tiers().resting(), root, name)?;
            match resolution.resolved {
                Resolved::Class(_) => Some((entry.label, resolution.tree)),
                Resolved::Closed(_) | Resolved::Over(_) => None,
            }
        });
        let label = |entry| program.symbols().display(entry).to_string();
        // `p.Carrier` is open, read as written and as `Zeroed` leaves it unpinned: each a leaf on
        // `p`.
        let (leaves, trees): (Vec<_>, Vec<_>) =
            trees.partition(|(_, tree)| matches!(tree, Tree::Leaf(_)));
        assert!(!leaves.is_empty(), "`p.Carrier` is open");
        for (carrier, tree) in leaves {
            assert_eq!(label(carrier.symbol()), "Carrier");
            let Tree::Leaf(Leaf::Bound { binder, chain, .. }) = tree else {
                panic!("a leaf on `p`: {tree:?}");
            };
            assert!(chain.is_empty());
            let declaring = program.shapes().shape_at(binder.body);
            assert_eq!(
                label(
                    declaring
                        .slot_name(binder.slot().expect("a slot binder"))
                        .symbol()
                ),
                "p"
            );
        }
        // Each functor's `:|` over a body capturing its parameter writes a view in place whose
        // head parameter is read through that site: `MAKESET`'s and `PICK`'s `Set`, and
        // `BUILD`'s own `Carrier`. `a`'s `Carrier` is closed: `BUILD` reads `one.compare`
        // through the view the load knows, so `a` is a view it knows too.
        let mut rest: Vec<_> = (trees.into_iter())
            .map(|(held, tree)| {
                // A call is retyped to the signature its function declares, over the view.
                let viewed = match tree {
                    Tree::Retyped { source, .. } => *source,
                    tree => tree,
                };
                let Tree::View { source, .. } = viewed else {
                    panic!("a view: {tree:?}");
                };
                assert!(!source.closed());
                label(held.symbol())
            })
            .collect();
        rest.sort();
        assert_eq!(rest, ["Carrier", "Set", "Set"]);
    });
}

/// `SIG Counter`, `SIG Zeroed`, `SAME`, two functors over a `Counter` — `WRAP` views a body
/// capturing its parameter, `BUILD` one capturing a local `LET` of a member read — `HOLD`, which
/// views its argument retyped at its signature-typed parameter, and `LIFT`, which views a body
/// capturing `step` retyped at its function-typed parameter.
const FUNCTORS: &str = "SIG Counter FOR ALL #[Carrier] = \
                        #[(VAL zero :Carrier) (VAL succ :(FN :{x :Carrier} -> Carrier))]\n\
                        SIG Zeroed FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                        EXPR FOR ALL #[Elt] #(SAME a :Elt AND b :Elt) -> Elt = #(a)\n\
                        EXPR #(WRAP p :Counter) -> Counter = #(\n  \
                        (MODULE built OVER #[p] = ((LET zero = p.zero) (LET succ = p.succ)))\n  \
                        (built :| Counter))\n\
                        EXPR #(BUILD p :Counter) -> Zeroed = #(\n  \
                        (LET start = p.zero)\n  \
                        (MODULE built OVER #[start] = (LET zero = start))\n  \
                        (built :| Zeroed))\n\
                        EXPR #(HOLD p :Counter) -> Counter = #(p :| Counter)\n\
                        LET step = (FN :{x :(Number | Str)} -> Number = #(7))\n\
                        EXPR #(LIFT f :(FN :{x :Number} -> Number)) -> Counter = #(\n  \
                        (MODULE built OVER #[f] = ((LET zero = 0) (LET succ = f)))\n  \
                        (built :| Counter))\n";

/// A functor's argument: a `MODULE`, or an earlier binding that is a `Counter`, each picked by
/// index modulo what there is.
#[derive(Clone, Copy, Debug)]
enum Argument {
    Module(usize),
    Earlier(usize),
}

/// A top-level binding of a drawn functor program, each `MODULE` picked by index modulo their
/// count.
#[derive(Clone, Copy, Debug)]
enum Binding {
    /// The module itself.
    Module(usize),
    /// `(m :| Counter)`.
    Opaque(usize),
    /// `(m :! Counter)`.
    Retyped(usize),
    /// `((m :! Counter) :| Counter)`: a view through a header.
    Reviewed(usize),
    /// `(HOLD <argument>)`: a `Counter` viewed through a signature-typed parameter.
    Hold(Argument),
    /// `(WRAP <argument>)`: a `Counter`.
    Wrap(Argument),
    /// `(BUILD <argument>)`: a `Zeroed`, so no functor's argument.
    Build(Argument),
    /// `(LIFT step)`: a `Counter` capturing a closure under a header.
    Lift,
}

/// A drawn functor program: `MODULE`s over drawn literals, top-level bindings over them, and the
/// two bindings whose `zero` members `SAME` compares.
#[derive(Clone, Debug)]
struct Functors {
    /// Per `MODULE`, its `zero` and its `succ`'s step: few enough that two often share content.
    modules: Vec<(u8, u8)>,
    bindings: Vec<Binding>,
    pair: (usize, usize),
}

fn functors() -> impl Strategy<Value = Functors> {
    let argument = prop_oneof![
        (0..3usize).prop_map(Argument::Module),
        (0..4usize).prop_map(Argument::Earlier),
    ];
    let binding = prop_oneof![
        (0..3usize).prop_map(Binding::Module),
        (0..3usize).prop_map(Binding::Opaque),
        (0..3usize).prop_map(Binding::Retyped),
        (0..3usize).prop_map(Binding::Reviewed),
        argument.clone().prop_map(Binding::Hold),
        argument.clone().prop_map(Binding::Wrap),
        argument.prop_map(Binding::Build),
        Just(Binding::Lift),
    ];
    (
        prop::collection::vec((0..2u8, 1..3u8), 2..=3),
        prop::collection::vec(binding, 2..=4),
        (0..4usize, 0..4usize),
    )
        .prop_map(|(modules, bindings, pair)| Functors {
            modules,
            bindings,
            pair,
        })
}

impl Functors {
    /// The program as source ending in `LET s = (SAME ...)` and `PRINT s`, beside the line of the
    /// `SAME`.
    fn render(&self) -> (String, usize) {
        let mut source = FUNCTORS.to_string();
        for (at, (zero, step)) in self.modules.iter().enumerate() {
            source.push_str(&format!(
                "MODULE m{at} = ((LET zero = {zero}) \
                 (LET succ = (FN :{{x :Number}} -> Number = #(x + {step}))))\n"
            ));
        }
        let module = |at: usize| format!("m{}", at % self.modules.len());
        for (at, binding) in self.bindings.iter().enumerate() {
            let argument = |argument: Argument| match argument {
                Argument::Module(of) => module(of),
                Argument::Earlier(of) => {
                    let counters: Vec<usize> = (0..at)
                        .filter(|earlier| !matches!(self.bindings[*earlier], Binding::Build(_)))
                        .collect();
                    match counters.len() {
                        0 => module(of),
                        count => format!("b{}", counters[of % count]),
                    }
                }
            };
            let value = match *binding {
                Binding::Module(of) => module(of),
                Binding::Opaque(of) => format!("({} :| Counter)", module(of)),
                Binding::Retyped(of) => format!("({} :! Counter)", module(of)),
                Binding::Reviewed(of) => format!("(({} :! Counter) :| Counter)", module(of)),
                Binding::Hold(of) => format!("(HOLD {})", argument(of)),
                Binding::Wrap(of) => format!("(WRAP {})", argument(of)),
                Binding::Build(of) => format!("(BUILD {})", argument(of)),
                Binding::Lift => "(LIFT step)".to_string(),
            };
            source.push_str(&format!("LET b{at} = {value}\n"));
        }
        let count = self.bindings.len();
        let (first, second) = (self.pair.0 % count, self.pair.1 % count);
        let line = source.lines().count() + 1;
        source.push_str(&format!(
            "LET s = (SAME b{first}.zero AND b{second}.zero)\nPRINT s"
        ));
        (source, line)
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: crate::tests::case_share(1, 4),
        ..ProptestConfig::default()
    })]

    /// The load's verdict on two paths through drawn modules, views and functor calls holds at
    /// every run: where it selects `SAME` over two `zero` members the run prints one, where it
    /// refuses the use the run faults there — at the load, or at the decision over a binder its
    /// paths are rooted at — and otherwise the run is the unnarrowed one.
    #[test]
    fn a_load_verdict_on_two_paths_holds_at_the_run(program in functors()) {
        let (source, line) = program.render();
        let narrowed = run(&source);
        let whole = unnarrowed(|| run(&source));
        if narrowed.starts_with("load: ") {
            prop_assert!(
                narrowed.starts_with(&format!("load: <test>:{line}:")),
                "refused away from the use: {}\nin\n{}",
                narrowed,
                source
            );
            prop_assert!(
                whole.starts_with("error: ") && !whole.contains('\n'),
                "{} unnarrowed ran {:?}\nin\n{}",
                narrowed,
                whole,
                source
            );
        } else if narrowed.starts_with(&format!("error: <test>:{line}:")) {
            // The decision at a binder the paths are rooted at refused the use: the unnarrowed
            // run faults at it too, worded as the run words it.
            prop_assert!(
                whole.starts_with("error: ") && !whole.contains('\n'),
                "{} unnarrowed ran {:?}\nin\n{}",
                narrowed,
                whole,
                source
            );
        } else {
            prop_assert_eq!(&narrowed, &whole, "in\n{}", source);
            if narrowing(&source, "s") == "selected" {
                prop_assert!(!narrowed.starts_with("error: "), "{}\nin\n{}", narrowed, source);
            }
        }
    }

    /// The door law: whatever paths and functor calls the load leaves open, no rigid fact or point
    /// reaches the run's door; each is closed in some layer first.
    #[test]
    fn the_door_never_yields_rigid_at_the_run(program in functors()) {
        crate::scope::RIGID_AT_RUN.with(|count| count.set(0));
        let (source, _) = program.render();
        let _ = run(&source);
        prop_assert_eq!(crate::scope::RIGID_AT_RUN.with(std::cell::Cell::get), 0, "in\n{}", source);
    }
}

/// A class's variable reaches a callable through any binder it captures that holds a module of
/// the class's tree, whatever the order the walk resolved the class's paths in: `inner` reads
/// `Carrier` through `w`, which it captures, whether a path through `w` is resolved before it,
/// after it or nowhere.
#[test]
fn a_class_is_reachable_through_a_captured_holder_in_any_order() {
    let program = |before: &str, after: &str| {
        format!(
            "{COUNTER}LET outer = (FN :{{m :Counter}} -> Str = #(\n  \
             (LET v = (m :| Counter))\n  (LET w = (m :| Counter))\n  \
             (LET x0 :(v.Carrier) = v.zero)\n  {before}\n  \
             (LET inner = (FN :{{k :Number}} -> (v.Carrier) = #((LET q = w) (LET z = x0) (z))))\n  \
             {after}\n  \"done\"))"
        )
    };
    let y = "(LET y :(w.Carrier) = w.zero)";
    for (before, after) in [(y, ""), ("", y), ("", "")] {
        let source = program(before, after);
        let z = loaded(&source, |program| {
            let outer = body(program, program.shape(), "outer");
            let inner = body(program, outer, "inner");
            super::statics::ends(program, interval(program, inner, "z"))
        });
        assert_eq!(
            z, "[(ONE OF (RETYPED TO Carrier), Never), (ONE OF Carrier, Never)]",
            "with `{before}` before `inner`, `{after}` after"
        );
    }
}

/// A class's variable reaches a callable through a member of a module it captures, as the
/// module's body recorded that member's content tree: `inner` reads `Carrier` through `box.v`.
#[test]
fn a_class_is_reachable_through_a_member_of_a_captured_module() {
    let source = format!(
        "{COUNTER}LET outer = (FN :{{m :Counter}} -> Str = #(\n  \
         (MODULE box OVER #[m] = (LET v = (m :| Counter)))\n  \
         (LET x0 :(box.v.Carrier) = box.v.zero)\n  \
         (LET inner = (FN :{{k :Number}} -> (box.v.Carrier) = #((LET q = box) (LET z = x0) (z))))\n  \"done\"))"
    );
    let z = loaded(&source, |program| {
        let outer = body(program, program.shape(), "outer");
        let inner = body(program, outer, "inner");
        super::statics::ends(program, interval(program, inner, "z"))
    });
    assert_eq!(
        z,
        "[(ONE OF (RETYPED TO Carrier), Never), (ONE OF Carrier, Never)]"
    );
}

/// A class's variable reaches through a member chain however deep: `inner` reads `Carrier`
/// through `outerbox.box.v`, two module bodies down.
#[test]
fn a_class_is_reachable_through_a_nested_member_chain() {
    let source = format!(
        "{COUNTER}LET outer = (FN :{{m :Counter}} -> Str = #(\n  \
         (MODULE outerbox OVER #[m] = (MODULE box OVER #[m] = (LET v = (m :| Counter))))\n  \
         (LET x0 :(outerbox.box.v.Carrier) = outerbox.box.v.zero)\n  \
         (LET inner = (FN :{{k :Number}} -> (outerbox.box.v.Carrier) = #((LET q = outerbox) (LET z = x0) (z))))\n  \
         \"done\"))"
    );
    let z = loaded(&source, |program| {
        let outer = body(program, program.shape(), "outer");
        let inner = body(program, outer, "inner");
        super::statics::ends(program, interval(program, inner, "z"))
    });
    assert_eq!(
        z,
        "[(ONE OF (RETYPED TO Carrier), Never), (ONE OF Carrier, Never)]"
    );
}

/// A quote's code that reads a type name it leaves open and a path past its chain in one type
/// leaves that type for its `EVAL`, marking nothing: the composed code decides it in its own graph.
#[test]
fn a_type_over_an_open_name_and_a_path_past_the_chain_is_left_for_its_eval() {
    assert_eq!(
        run("LET q = #(LET y :(Elem & m.Carrier) = 1)\nPRINT \"loaded\""),
        "loaded"
    );
}

/// A path spelled inside a root written in place resolves before the root is typed: through a
/// module parameter it leaves the view written in place open, which is refused as a call in a type
/// is; through a closed module it pins the view's application closed, whose view the load builds.
#[test]
fn a_path_inside_a_root_written_in_place_resolves_before_the_root() {
    let refused = |pin: &str| {
        run(&format!(
            "{COUNTER}MODULE nums = (LET Carrier = Number)\n\
             EXPR #(SUBJECT m :Module) -> Type = #(\n  \
             LET Typed = :((ints :| (Counter WITH {{Carrier = {pin}}})).Carrier)\n  Typed\n)\n\
             PRINT \"loaded\""
        ))
    };
    let over_a_parameter = refused("m.Carrier");
    assert!(
        over_a_parameter.contains("a call in a type is never made"),
        "{over_a_parameter}"
    );
    assert_eq!(refused("nums.Carrier"), "loaded");
}

/// `SIG Counter`, read through `zero` alone, and `MODULE ints`, which fits it.
const ZERO_COUNTER: &str = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
                            MODULE ints = ((LET zero = 0))\n";

/// A path through a root declared at a `FOR ALL` name is what the binding fits the name's bound
/// at: the solution where the bound leaves the label unpinned, the pin where it pins it, the
/// module's own member where it declares it manifest — in a head's body and a nested head's alike.
#[test]
fn a_path_through_a_for_all_name_reads_through_its_bound() {
    let wrap = |bound: &str, body: &str| {
        format!(
            "{ZERO_COUNTER}EXPR FOR ALL #{{Outer: {bound}}} #(WRAP m :Outer) -> Number = #(\n\
             {body}\n)\nPRINT (WRAP ints)"
        )
    };
    assert_eq!(
        run(&wrap("Counter", "  LET z :(m.Carrier) = m.zero\n  1")),
        "1"
    );
    assert_eq!(
        run(&wrap(
            "Counter",
            "  PRINT \"before\"\n  LET z :(m.Carrier) = m.zero\n  1"
        )),
        "before\n1"
    );
    assert_eq!(
        run(&wrap(
            "Counter",
            "  EXPR #(INNER elem :Outer) -> Number = #(\n    \
             LET z :(elem.Carrier) = elem.zero\n    1\n  )\n  INNER m"
        )),
        "1"
    );
    assert_eq!(
        run(&format!(
            "LET NumCounter = (Counter WITH {{Carrier = Number}})\n{}",
            wrap("NumCounter", "  LET z :(m.Carrier) = m.zero\n  z")
        )),
        "0"
    );
    assert_eq!(
        run(
            "SIG Counter = #[(LET Carrier = Number) (VAL zero :Carrier)]\n\
             MODULE ints = ((LET Carrier = Number) (LET zero = 0))\n\
             EXPR FOR ALL #{Outer: Counter} #(WRAP m :Outer) -> Number = #(\n  \
             LET z :(m.Carrier) = m.zero\n  z\n)\nPRINT (WRAP ints)"
        ),
        "0"
    );
}

/// A path through a root declared at a `FOR ALL` name whose bound declares no such member has none
/// at any binding: the load refuses it, and nothing runs.
#[test]
fn a_path_through_a_bound_without_its_label_refuses_at_load() {
    assert_eq!(
        run("MODULE ints = ((LET zero = 0))\n\
             PRINT \"ran\"\n\
             EXPR FOR ALL #{Outer: Module} #(WRAP m :Outer) -> Number = #(\n  \
             LET z :(m.Carrier) = 1\n  z\n)\nPRINT (WRAP ints)"),
        "load: <test>:4:9: Module has no member Carrier"
    );
}

/// `SIG Shaped`, `WIDE`, returning `Number | Str`, `READ`, solving `Sh` off a `Shaped` module's
/// member, and `MODULE ma`, whose member `s` is a `WIDE` call: a closed content tree whose module
/// the load does not know exactly.
const WIDENED: &str = "SIG Shaped FOR ALL #[Shape] = #[(VAL s :Shape)]\n\
                       EXPR #(WIDE x :Number) -> :(Number | Str) = #(x)\n\
                       EXPR FOR ALL #[Sh] #(READ a :(Shaped WITH {Shape = Sh})) -> Sh = #(a.s)\n\
                       MODULE ma = (LET s = (WIDE 1))\n";

/// A path off a closed tree whose module the load does not know exactly is read through its root
/// binder, which the run binds at its statement: a retype of `ma` solves `Sh` off the module it
/// carries, through `ma` itself, an alias of it, a parameter bound to it and a callable reading
/// it. A hold the solved type never satisfies faults where the run binds `ma`, ahead of the
/// statements after it.
#[test]
fn a_hold_over_a_module_no_binding_closes_reads_its_root_at_run() {
    let run_after = |source: &str| run(&format!("{WIDENED}{source}"));
    assert_eq!(run_after("PRINT (READ (ma :! Shaped))"), "1");
    assert_eq!(run_after("LET q = ma\nPRINT (READ (q :! Shaped))"), "1");
    assert_eq!(
        run_after("EXPR #(GO p :Module) -> :(Number | Str) = #(READ (p :! Shaped))\nPRINT (GO ma)"),
        "1"
    );
    assert_eq!(
        run_after(
            "EXPR #(INNER u :Number) -> :(Number | Str) = #(READ (ma :! Shaped))\n\
             PRINT (INNER 0)"
        ),
        "1"
    );
    assert_eq!(
        run_after("LET z :Number = (READ (ma :! Shaped))\nPRINT z"),
        "1"
    );
    assert_eq!(
        run_after("PRINT \"first\"\nLET z :Str = (READ (ma :! Shaped))\nPRINT z"),
        "error: <test>:6:1: this value is Number, which can never satisfy its annotation Str"
    );
}

/// A `:|` of a module's kind is held as a part, as a call is, so the view the run builds binds
/// the path through it: written in place at the top level, over a parameter, over a module
/// capturing one, and held by a `LET`.
#[test]
fn an_opaque_view_is_bound_where_it_is_held() {
    let run_after = |source: &str| run(&format!("{WIDENED}{source}"));
    assert_eq!(run_after("PRINT (READ (ma :| Shaped))"), "Shape(1)");
    assert_eq!(
        run_after(
            "EXPR #(GO p :Module) -> Null = #(\n  PRINT (READ (p :| Shaped))\n  null)\n\
             PRINT (GO ma)"
        ),
        "Shape(1)\nnull"
    );
    assert_eq!(
        run_after(
            "EXPR #(GO u :Number) -> Null = #(\n  \
             MODULE mc OVER #[u] = (LET s = (WIDE u))\n  \
             PRINT (READ (mc :| Shaped))\n  null)\n\
             PRINT (GO 1)"
        ),
        "Shape(1)\nnull"
    );
    assert_eq!(
        run_after(
            "EXPR #(GO p :Module) -> Null = #(\n  LET v = (p :| Shaped)\n  \
             PRINT (READ v)\n  null)\nPRINT (GO ma)"
        ),
        "Shape(1)\nnull"
    );
}

/// A body's type members are its text's: a path through `ma`, whose module the load does not know
/// exactly, to a type member its body never binds refuses the load, as one through a module the
/// load knows whole does.
#[test]
fn a_type_member_a_body_never_binds_refuses_the_load() {
    assert_eq!(
        run(&format!("{WIDENED}LET x :(ma.Foo) = 1\nPRINT x")),
        "load: <test>:5:7: Module has no member Foo"
    );
    assert_eq!(
        run("MODULE mx = (LET s = 1)\nLET x :(mx.Foo) = 1\nPRINT x"),
        "load: <test>:2:7: SIG (s: Number) has no member Foo"
    );
}
