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

/// An overload of `SAME` over any two arguments, beside [`COUNTER`]'s over two of one type.
const ANY_TWO: &str =
    "EXPR FOR ALL #[Left Right] #(SAME a :Left AND b :Right) -> Str = #(\"apart\")\n";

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
                  EXPR #(INNER o :Outer) -> Str = #(PRINT (ECHO o.inner))\n\
                  (INNER outer)";
    crate::scope::REBOUND.with(|count| count.set(0));
    crate::scope::RIGID_AT_RUN.with(|count| count.set(0));
    assert_eq!(run(source), "0");
    assert!(crate::scope::REBOUND.with(std::cell::Cell::get) > 0);
    assert_eq!(crate::scope::RIGID_AT_RUN.with(std::cell::Cell::get), 0);
}

/// `MODULE strs`, which fits `Counter` at `Str`, and `SUBJECT m WITH k`, whose body reads `k`'s
/// member beside a member of a holder `holder` binds over `m`, in `read`.
fn beside_a_holder(holder: &str, read: &str) -> String {
    format!(
        "{COUNTER}MODULE strs = ((LET zero = \"o\") (LET succ = (FN :{{x :Str}} -> Str = #(x))))\n\
         EXPR FOR ALL #[Elt Other] #(FIRST a :Elt AND b :Other) -> Elt = #(a)\n\
         EXPR #(WRAP p :Counter) -> Counter = \
         #((MODULE built OVER #[p] = ((LET zero = p.zero) (LET succ = p.succ))) (built :| Counter))\n\
         EXPR #(SUBJECT m :Counter WITH k :Counter) -> Str = #(\n  \
         LET c = {holder}\n  LET x = {read}\n  PRINT x\n)\n\
         (SUBJECT ints WITH strs)"
    )
}

/// A unit reading a module parameter beside a holder bound later seams at the holder, and the
/// frame binds the parameter at its entry all the same: its path closes under the frame's binding,
/// so no rigid contribution reaches the run. The two members are of two types, so a use wanting one
/// type for both is refused where the body is written.
#[test]
fn a_parameter_read_beside_a_later_holder_closes_under_the_frames_binding() {
    crate::scope::RIGID_AT_RUN.with(|count| count.set(0));
    for holder in ["(m :| Counter)", "(WRAP m)"] {
        let held = beside_a_holder(holder, "(FIRST k.zero AND c.zero)");
        assert_eq!(run(&held), "o", "{holder}");
        assert_eq!(crate::scope::RIGID_AT_RUN.with(std::cell::Cell::get), 0);
        let refused = run(&beside_a_holder(holder, "(SAME k.zero AND c.zero)"));
        assert!(
            refused.starts_with("load: <test>:9:11: no overload of `SAME _ AND _` admits")
                && refused.contains("(Carrier, Carrier), which may not satisfy"),
            "{refused}"
        );
    }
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
/// type it is, and a parameter's path against any other is *maybe*, so a use wanting them one type
/// is refused unless another overload takes any two.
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
    let against = "LET v = (ints :| Counter)\n\
                   LET f = (FN :{p :Counter} -> Number = \
                   #((LET s = (SAME p.zero AND v.zero)) (0)))";
    let refused = run(&format!("{COUNTER}{against}"));
    assert!(
        refused.starts_with("load: <test>:5:")
            && refused.contains("(Carrier, Carrier), which may not satisfy"),
        "{refused}"
    );
    loaded(&format!("{COUNTER}{ANY_TWO}{against}"), |program| {
        let f = body(program, program.shape(), "f");
        assert_eq!(let_narrowing(program, f, "s"), "kept always maybe");
    });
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
/// `MODULE nums`, which fits it at `Number`, and `PASS`, which takes and returns a `Mapper` with
/// `Carrier` pinned to `Number`, and `LOOSE`, which leaves it unpinned.
const MAPPER: &str = "SIG Mapper FOR ALL #[Carrier] = #[(VAL seed :Carrier) \
                      (VAL apply :(FN FOR ALL #[Elt] :{x :Carrier, y :Elt} -> Elt))]\n\
                      MODULE nums = ((LET seed = 1) \
                      (LET apply = (FN FOR ALL #[Elt] :{x :Number, y :Elt} -> Elt = #(y))))\n\
                      EXPR #(PASS m :(Mapper WITH {Carrier = Number})) -> \
                      (Mapper WITH {Carrier = Number}) = #(m)\n\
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
    // Over a parameter, `HAND m` is held where it is written, as a `LET` holds it: `apply` returns
    // its `Carrier`, which the wanted type takes whatever it is.
    let tagger = "SIG Tagger FOR ALL #[Carrier] = \
                  #[(VAL apply :(FN FOR ALL #[Elt] :{y :Elt} -> :{seed :Carrier, out :Elt}))]\n\
                  MODULE tags = (LET apply = (FN FOR ALL #[Elt] :{y :Elt} -> \
                  :{seed :Number, out :Elt} = #({seed = 1, out = y})))\n\
                  EXPR #(HAND m :Tagger) -> Tagger = #(m)\n";
    let tagged = "LET go :(FN :{y :Number} -> :{seed :Any, out :Number})";
    for held in [
        format!("{tagged} = (HAND m).apply"),
        format!("LET held = (HAND m)\n  {tagged} = held.apply"),
    ] {
        let via =
            format!("EXPR #(VIA m :Tagger) -> Number = #(\n  {held}\n  (go {{y = 2}}).out\n)\n");
        assert_eq!(
            run(&format!("{tagger}{via}PRINT (VIA tags)")),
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
/// head parameter it names, so it is instanced where it is wanted at that path, whatever module
/// the call passes, and wanted at `Number`, which the path need not be, it is refused uncalled.
#[test]
fn a_quantified_member_over_a_parameter_s_path_is_instanced_where_the_module_binds() {
    let direct = |wanted: &str| {
        format!(
            "EXPR #(DIRECT m :Mapper) -> Number = #(\n  \
             LET go :(FN :{{x :{wanted}, y :Number}} -> Number) = m.apply\n  \
             go {{x = m.seed, y = 2}}\n)\n"
        )
    };
    let strs = "MODULE strs = ((LET seed = \"a\") \
                (LET apply = (FN FOR ALL #[Elt] :{x :Str, y :Elt} -> Elt = #(y))))\n";
    let over_its_path = direct("(m.Carrier)");
    assert_eq!(
        run(&format!(
            "{MAPPER}{strs}{over_its_path}PRINT (DIRECT nums)\nPRINT (DIRECT strs)"
        )),
        "2\n2"
    );
    let refused = run(&format!("{MAPPER}{}", direct("Number")));
    assert!(
        refused.starts_with("load: <test>:6:52: ")
            && refused.ends_with("has no instance under :(FN :{x :Number y :Number} -> Number)"),
        "{refused}"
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
        "{ORDERED}EXPR #(USE p :Zeroed) -> Number = #((LET x :(p.Carrier) = p.zero) (1))\n\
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
    /// every run: where it selects `SAME` over two `zero` members the run prints one; where it says
    /// the use can never be satisfied the run faults there — at the load, or at the decision over a
    /// binder its paths are rooted at; where it says the use may not be, the unnarrowed run faults
    /// or returns a value; and otherwise the run is the unnarrowed one.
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
            let faults = whole.starts_with("error: ") && !whole.contains('\n');
            prop_assert!(
                faults || !whole.starts_with("load: ") && narrowed.contains("may not satisfy"),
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

/// A member read through module bodies built over a parameter follows each derived name and path
/// class its types read once, in the walk and in the lay: their terms share the names they read,
/// so following each every time it is met grows the load's scratch exponentially in the chain.
#[test]
fn a_member_read_through_bodies_over_a_parameter_follows_each_name_once() {
    let source = format!(
        "{COUNTER}LET outer = (FN :{{m :Counter}} -> Str = #(\n  \
         (MODULE outerbox OVER #[m] = (LET v = (m :| Counter)))\n  \
         (LET x0 :(outerbox.v.Carrier) = outerbox.v.zero)\n  \
         \"done\"))"
    );
    let before = crate::tests::allocated_bytes();
    loaded(&source, |_| ());
    let bytes = crate::tests::allocated_bytes() - before;
    // About 2.6 MB; following each name every time it is met, either recursion asks for over 15.
    assert!(bytes < 8 << 20, "the load asked the heap for {bytes} bytes");
}

/// `outer`, which builds `depth` module bodies over its parameter, each inside the last, reads a
/// member through them all, and is called, so the load closes its body under the call's binding.
fn called_through_bodies(depth: usize) -> String {
    let mut nested = "(LET v = (m :| Counter))".to_string();
    for level in (0..depth).rev() {
        nested = format!("(MODULE b{level} OVER #[m] = {nested})");
    }
    let path: String = (0..depth).map(|level| format!("b{level}.")).collect();
    format!(
        "{COUNTER}LET outer = (FN :{{m :Counter}} -> Str = #(\n  {nested}\n  \
         (LET x0 = {path}v.zero)\n  \"done\"))\nPRINT (outer {{m = ints}})"
    )
}

/// How many path classes the load of `source` resolved afresh under some binding.
fn classes_fresh(source: &str) -> usize {
    use crate::dispatch::graph::CLASSES_FRESH;
    CLASSES_FRESH.with(|count| count.set(0));
    loaded(source, |_| ());
    CLASSES_FRESH.with(std::cell::Cell::get)
}

/// A call into bodies built over a parameter works out each path class and each derived name once
/// per closing under the call's binding: the closing re-enters itself through every class a tree
/// application reads and every name a term reads, so working each out every time it is met grows
/// the load exponentially in the bodies' depth.
#[test]
fn a_call_site_through_bodies_over_a_parameter_resolves_each_class_once() {
    super::assert_linear("classes resolved afresh", |n| {
        classes_fresh(&called_through_bodies(n / 8))
    });
    let before = crate::tests::allocated_bytes();
    loaded(&called_through_bodies(2), |_| ());
    let bytes = crate::tests::allocated_bytes() - before;
    // About 1.5 MB at two bodies deep; working each derived name out every time it is met asks for
    // over 60.
    assert!(
        bytes < 16 << 20,
        "the load asked the heap for {bytes} bytes"
    );
}

/// A call over values whose types share a subtree reads the path class at its leaves once,
/// however many times the shared type holds it: `r{level}` pairs two `r{level - 1}`.
#[test]
fn a_call_over_values_sharing_a_subtree_resolves_their_class_once() {
    let shared = |levels: usize| {
        let mut lines = String::from("  (LET r0 = m.zero)\n");
        for level in 1..=levels {
            let below = level - 1;
            lines += &format!("  (LET r{level} = {{a = r{below}, b = r{below}}})\n");
        }
        format!(
            "{COUNTER}LET f = (FN :{{m :Counter}} -> Str = #(\n{lines}  \"done\"))\n\
             PRINT (f {{m = ints}})"
        )
    };
    let two = classes_fresh(&shared(2));
    assert_eq!(two, 1, "the call's closing resolves `m`'s class");
    assert_eq!(classes_fresh(&shared(6)), two);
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

/// A path through a record's field, rooted at no module binder, is the module's type wherever it is
/// written, and a use solving over it selects and runs as it does through a module's own path.
#[test]
fn a_path_through_a_records_field_types_a_use() {
    let through = |statements: &[&str]| {
        let statements = statements.join("\n  ");
        run(&format!(
            "{COUNTER}EXPR FOR ALL #[Elt] #(NAMED y :Elt) -> Str = #(\"other\")\n\
             EXPR #(NAMED y :Number) -> Str = #(\"number\")\n\
             EXPR FOR ALL #[Elt] #(LAST xs :(LIST OF Elt) AND y :Elt) -> Elt = #(y)\n\
             LET h = (FN :{{m :Counter}} -> :{{a :Counter}} = #({{a = m}}))\n\
             LET g = (FN :{{m :Counter}} -> Str = #(\n  \
             (LET r = (h {{m = m}}))\n  {statements}))\n\
             PRINT (g {{m = ints}})"
        ))
    };
    let x = "(LET x :(r.a.Carrier) = r.a.zero)";
    for statements in [
        &[x, "(NAMED x)"][..],
        &[x, "(NAMED (SAME x AND x))"],
        &[x, "(NAMED (LAST [x x] AND x))"],
        &[
            "(LET Car = r.a.Carrier)",
            "(LET y :Car = r.a.zero)",
            "(NAMED y)",
        ],
        &[
            "(LET xs :(LIST OF (r.a.Carrier)) = [r.a.zero])",
            "(NAMED (LAST xs AND r.a.zero))",
        ],
        &[
            "(LET n :(Counter WITH {Carrier = (r.a.Carrier)}) = r.a)",
            "(NAMED n.zero)",
        ],
        &["(NAMED (r.a.zero :! (r.a.Carrier)))"],
        &["(NAMED (MATCH r.a.zero WITH #{:(r.a.Carrier): it, _: (r.a.zero)}))"],
        &[
            "(LET f = (FN :{x :(r.a.Carrier)} -> (r.a.Carrier) = #(x)))",
            "(NAMED (f {x = r.a.zero}))",
        ],
        &[
            "(LET f = (FN :{} -> Str = #(\n    (LET x :(r.a.Carrier) = r.a.zero)\n    (NAMED x))))",
            "(f {})",
        ],
    ] {
        assert_eq!(through(statements), "number", "{statements:?}");
    }
}

/// A path through a record whose tree the load cannot reduce reads the module's type off the field
/// of the type the record carries.
#[test]
fn a_path_steps_through_the_field_of_a_record_the_run_binds() {
    assert_eq!(
        run(&format!(
            "{COUNTER}EXPR FOR ALL #[Elt] #(NAMED y :Elt) -> Str = #(\"other\")\n\
             EXPR #(NAMED y :Number) -> Str = #(\"number\")\n\
             LET g = (FN :{{m :Counter}} -> Str = #(\n  \
             (LET r = (MATCH m.zero WITH #{{:Number: {{a = m}}, _: {{a = m}}}}))\n  \
             (LET held = r.a)\n  \
             (LET x :(held.Carrier) = held.zero)\n  \
             (NAMED x)))\n\
             PRINT (g {{m = ints}})"
        )),
        "number"
    );
}

/// A frame binds the record a path is rooted at where a statement makes it, as it binds a module.
#[test]
fn a_record_a_path_is_rooted_at_is_bound_at_its_statement() {
    assert_eq!(
        run(&format!(
            "{COUNTER}LET Leaf = :{{m :Counter}}\n\
             LET Pair = :{{a :Leaf, b :Leaf}}\n\
             LET Pairs = :{{a :Pair, b :Pair}}\n\
             LET h = (FN :{{m :Counter}} -> Pairs = #(\n  \
             (LET r0 = {{n = (1 + 1), m = m}})\n  \
             (LET r1 = {{a = r0, b = r0}})\n  \
             (LET r2 = {{a = r1, b = r1}})\n  \
             (r2)))\n\
             LET g = (FN :{{k :Counter}} -> Str = #(\n  \
             (LET r = (h {{m = k}}))\n  \
             (LET x = r.a.a.m.zero)\n  \
             \"done\"))\n\
             PRINT (g {{k = ints}})"
        )),
        "done"
    );
}

/// `SUBJECT`, whose body is `statements`, run over `base`, a module of a `Number`, beside `other`,
/// one of a `Str`, and `WRAP`, which returns a view of its parameter.
fn subject(head: &str, statements: &[&str], call: &str) -> String {
    let statements = statements.join("\n  ");
    run(&format!(
        "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
         EXPR FOR ALL #[Elt] #(SAME a :Elt AND b :Elt) -> Elt = #(a)\n\
         EXPR #(WRAP p :Counter) -> Counter = #(\n  \
         (MODULE built OVER #[p] = (LET zero = p.zero))\n  \
         (built :| Counter)\n)\n\
         MODULE base = (LET zero = 41)\n\
         MODULE other = (LET zero = \"o\")\n\
         EXPR #({head}) -> Str = #(\n  {statements}\n  \"done\"\n)\n\
         {call}"
    ))
}

/// A frame binds a record at what each module it holds pins, however the record reaches it and
/// whatever its field is declared: its type says `Counter` alone.
#[test]
fn a_record_is_bound_at_what_the_modules_it_holds_pin() {
    let parameter = "SUBJECT r :{a :Counter}";
    let nested = "SUBJECT r :{b :{a :Counter}}";
    let made = "SUBJECT mk :(FN :{} -> :{a :Counter})";
    let given = "(SUBJECT (FN :{} -> :{a :Counter} = #({a = other})))";
    for (head, statements, call) in [
        (
            parameter,
            &["LET n :(r.a.Carrier) = r.a.zero", "(PRINT n)"][..],
            "(SUBJECT {a = other})",
        ),
        (
            nested,
            &["LET n :(r.b.a.Carrier) = r.b.a.zero", "(PRINT n)"],
            "(SUBJECT {b = {a = other}})",
        ),
        (
            made,
            &[
                "LET r = (mk {})",
                "LET n :(r.a.Carrier) = r.a.zero",
                "(PRINT n)",
            ],
            given,
        ),
        (
            made,
            &["LET r = (mk {})", "(PRINT (SAME r.a.zero AND r.a.zero))"],
            given,
        ),
        // The function captures the record, which holds no module itself.
        (
            made,
            &[
                "LET r = (mk {})",
                "LET f = (FN :{n :Number} -> (r.a.Carrier) = #(r.a.zero))",
                "(PRINT (f {n = 1}))",
            ],
            given,
        ),
    ] {
        assert_eq!(subject(head, statements, call), "o", "{statements:?}");
    }
    let mixed = subject(
        "SUBJECT r :{a :Counter, b :Counter}",
        &["(PRINT (SAME r.a.zero AND r.b.zero))"],
        "(SUBJECT {a = other, b = base})",
    );
    assert!(
        mixed.contains("no overload of `SAME _ AND _` admits"),
        "{mixed}"
    );
}

/// A path through a member of a module, where no name outside the module's body shows what the
/// member is, is read through the module, which the frame binds at its statement.
#[test]
fn a_path_through_a_modules_member_is_read_through_the_module() {
    let called = |statements: &[&str]| subject("SUBJECT m :Counter", statements, "(SUBJECT base)");
    let same = "(PRINT (SAME box.inner.zero AND box.inner.zero))";
    let over = "MODULE box OVER #[m] = (LET inner = (WRAP m))";
    for statements in [
        &["MODULE box = (LET inner = (WRAP base))", same][..],
        &[over, same],
        &[
            over,
            "LET i = box.inner",
            "(PRINT (SAME i.zero AND i.zero))",
        ],
        &[
            over,
            "LET z :(box.inner.Carrier) = box.inner.zero",
            "(PRINT z)",
        ],
        &[
            over,
            "LET f = (FN :{n :Number} -> (box.inner.Carrier) = #(box.inner.zero))",
            "(PRINT (f {n = 1}))",
        ],
        &[
            "MODULE outer OVER #[m] = (MODULE box OVER #[m] = (LET inner = (WRAP m)))",
            "(PRINT (SAME outer.box.inner.zero AND outer.box.inner.zero))",
        ],
    ] {
        assert_eq!(called(statements), "Carrier(41)", "{statements:?}");
    }
    let mixed = called(&[
        over,
        "MODULE mixed = (LET inner = (WRAP other))",
        "(PRINT (SAME box.inner.zero AND mixed.inner.zero))",
    ]);
    // The frame refuses where it binds the second module, before the selection runs.
    assert!(
        mixed.contains(
            "no overload of `SAME _ AND _` admits these arguments:\n  (Carrier, Carrier)"
        ),
        "{mixed}"
    );
}

/// A path through a view a functor's body makes reads no name a binding writes, so it is read
/// through the binder holding the view: a quantified member wanted at it is refused.
#[test]
fn a_path_through_a_functors_view_is_read_through_its_binder() {
    for statements in [
        &["LET w = (WRAP base)", "LET g :(w.Carrier) = picks.pick"][..],
        &["(PRINT (SAME (WRAP base).zero AND picks.pick))"],
    ] {
        let picks = "MODULE picks = (LET pick = (FN FOR ALL #[Elt] :{x :Elt} -> Elt = #(x)))";
        let statements: Vec<_> = std::iter::once(picks)
            .chain(statements.iter().copied())
            .collect();
        let ran = subject("SUBJECT n :Number", &statements, "(SUBJECT 1)");
        assert!(
            ran.contains("has no instance under"),
            "{statements:?}: {ran}"
        );
    }
}

/// A call whose unfold leaves a call chosen over the callee's own locals is read through its
/// binder: no binding of the caller's names chooses it.
#[test]
fn a_call_chosen_inside_a_callee_is_read_through_its_holder() {
    let f = "LET f = (FN :{n :Number} -> Counter = #(\n    \
             (MODULE box OVER #[f m] = ((LET g = f) (LET zero = m.zero)))\n    \
             (WRAP box)\n  ))";
    let make = "EXPR #(MAKE n :Number) -> Counter = #(\n    \
                (MODULE box OVER #[f m] = ((LET g = f) (LET zero = m.zero)))\n    \
                (WRAP box)\n  )";
    for held in [
        "LET a = (f {n = 1})",
        "LET a = (WRAP (f {n = 1}))",
        "LET a = (MAKE 1)",
    ] {
        let statements = [f, make, held, "LET p :(a.Carrier) = a.zero", "(PRINT p)"];
        assert_eq!(
            subject("SUBJECT m :Counter", &statements, "(SUBJECT base)"),
            "Carrier(41)",
            "{held}"
        );
    }
}

/// Two mutually recursive functions bind at one statement, which gives each what it holds.
#[test]
fn mutually_recursive_functions_over_a_module_bind_at_one_statement() {
    let function = |name: &str, other: &str| {
        format!(
            "LET {name} = (FN :{{n :Number}} -> Str = #(\n    \
             (MODULE box OVER #[{other} m] = ((LET k = {other}) (LET zero = m.zero)))\n    \
             (LET v = (box :| Counter))\n    \
             (LET x :(v.Carrier) = v.zero)\n    \
             (PRINT x)\n    \"{name}\"\n  ))"
        )
    };
    let (f, g) = (function("f", "g"), function("g", "f"));
    let statements = [&f, &g, "(PRINT (f {n = 1}))", "(PRINT (g {n = 1}))"];
    assert_eq!(
        subject("SUBJECT m :Counter", &statements, "(SUBJECT base)"),
        "Carrier(41)\nf\nCarrier(41)\ng"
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

/// A path through a `FOR ALL` name bounded by a record steps through the bound's fields as through
/// a module's members, so each binding closes it to what the module its record holds pins; one
/// naming a label the field's signature lacks has none at any binding, and the load refuses it.
#[test]
fn a_path_through_a_for_all_name_steps_through_its_bounds_fields() {
    let go = |bound: &str, body: &str, calls: &str| {
        run(&format!(
            "{ZERO_COUNTER}MODULE strs = ((LET zero = \"a\"))\n\
             SIG Box = #[(VAL rec :{{a :Counter}})]\n\
             MODULE box = ((LET rec = {{a = ints}}))\n\
             PRINT \"ran\"\n\
             EXPR FOR ALL #{{Elt: {bound}}} #(GO r :Elt) -> Str = #(\n  {body}\n  \"done\"\n)\n\
             {calls}"
        ))
    };
    let record = ":{a :Counter}";
    let read = "LET n :(r.a.Carrier) = r.a.zero\n  (PRINT n)";
    assert_eq!(
        go(record, read, "(GO {a = ints})\n(GO {a = strs})"),
        "ran\n0\na"
    );
    // The function captures the record, and its return is the path.
    let returned = "LET f = (FN :{n :Number} -> (r.a.Carrier) = #(r.a.zero))\n  \
                    (PRINT (f {n = 1}))";
    assert_eq!(go(record, returned, "(GO {a = strs})"), "ran\na");
    assert_eq!(
        go(
            ":{b :{a :Counter}}",
            "LET n :(r.b.a.Carrier) = r.b.a.zero\n  (PRINT n)",
            "(GO {b = {a = strs}})"
        ),
        "ran\na"
    );
    assert_eq!(
        go(
            "Box",
            "LET n :(r.rec.a.Carrier) = r.rec.a.zero\n  (PRINT n)",
            "(GO box)"
        ),
        "ran\n0"
    );
    let lacking = go(record, "LET n :(r.a.Nope) = r.a.zero", "(GO {a = ints})");
    assert!(
        lacking.starts_with("load: ") && lacking.ends_with("has no member Nope"),
        "{lacking}"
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
/// it. A hold at a type that does not take every value `s` may hold is refused at load.
#[test]
fn a_hold_over_a_module_no_binding_closes_reads_its_root_at_run() {
    let run_after = |source: &str| run(&format!("{WIDENED}{source}"));
    assert_eq!(run_after("PRINT (READ (ma :! Shaped))"), "1");
    assert_eq!(run_after("LET q = ma\nPRINT (READ (q :! Shaped))"), "1");
    assert_eq!(
        run_after(
            "EXPR #(GO p :Module) -> Str = #(\n  \
             MATCH p WITH #{Shaped: (PRINT (READ (it :! Shaped))), _: (\"none\")}\n)\n\
             (GO ma)"
        ),
        "1"
    );
    // What the retyped module's `Shape` is, only the binder says: a return names it by that path.
    let unnamed = run_after("EXPR #(INNER u :Number) -> :(Number | Str) = #(READ (ma :! Shaped))");
    assert!(
        unnamed
            .ends_with("returns Shape, which may not satisfy its declared return :(Number | Str)"),
        "{unnamed}"
    );
    assert_eq!(
        run_after(
            "LET held = (ma :! Shaped)\n\
             EXPR #(INNER u :Number) -> (held.Shape) = #(READ held)\nPRINT (INNER 0)"
        ),
        "1"
    );
    for narrow in ["Number", "Str"] {
        let refused = run_after(&format!(
            "PRINT \"first\"\nLET z :{narrow} = (READ (ma :! Shaped))\nPRINT z"
        ));
        assert!(
            refused.starts_with("load: <test>:6:1: ")
                && refused.ends_with(&format!("which may not satisfy its annotation {narrow}")),
            "{refused}"
        );
    }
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

/// `outer` builds `depth` module bodies over each of its two parameters and reads a member through
/// each chain, then pairs the two members in either order: its questions read `m`'s names, `k`'s,
/// or both, first one and then the other.
fn called_through_two_chains(depth: usize) -> String {
    let chain = |over: &str, prefix: &str, leaf: &str| {
        let mut nested = format!("(LET {leaf} = ({over} :| Counter))");
        for level in (0..depth).rev() {
            nested = format!("(MODULE {prefix}{level} OVER #[{over}] = {nested})");
        }
        let path: String = (0..depth)
            .map(|level| format!("{prefix}{level}."))
            .collect();
        (nested, path)
    };
    let ((over_m, through_m), (over_k, through_k)) = (chain("m", "b", "v"), chain("k", "c", "w"));
    format!(
        "{COUNTER}{ANY_TWO}LET outer = (FN :{{m :Counter, k :Counter}} -> Str = #(\n  {over_m}\n  {over_k}\n  \
         (LET x0 = {through_m}v.zero)\n  (LET y0 = {through_k}w.zero)\n  \
         (LET z0 = (SAME x0 AND y0))\n  (LET z1 = (SAME y0 AND x0))\n  \"done\"))\n\
         PRINT (outer {{m = ints, k = ints}})"
    )
}

/// How many times the load of `source` reduced a derived name's rule under some binding.
fn derived_fresh(source: &str) -> usize {
    use crate::dispatch::graph::DERIVED_FRESH;
    DERIVED_FRESH.with(|count| count.set(0));
    loaded(source, |_| ());
    DERIVED_FRESH.with(std::cell::Cell::get)
}

/// Every question a call into bodies built over a parameter asks is asked under the call's binding
/// of `m`, and an outer body's types hold every inner body's derived names, so working them out
/// once per question grows the load quadratically in the bodies' depth: the questions share them.
#[test]
fn a_call_site_through_bodies_over_a_parameter_works_out_each_derived_name_once() {
    super::assert_linear("derived names worked out afresh", |n| {
        derived_fresh(&called_through_bodies(n / 8))
    });
    let [at12, at24, at48] = [12, 24, 48].map(|depth| {
        let source = called_through_bodies(depth);
        let before = crate::tests::allocated_bytes();
        loaded(&source, |_| ());
        crate::tests::allocated_bytes() - before
    });
    // The scratch grows by chunks that double, so the bytes are read at doubling depths: a linear
    // load's second doubling adds about twice its first (6 MB, then 11, 22 at 12, 24, 48 deep), a
    // quadratic one's four times.
    assert!(
        at48 - at24 <= 3 * (at24 - at12),
        "the load's bytes grow faster than linearly: {at12} at 12, {at24} at 24, {at48} at 48"
    );
}

/// Questions over two parameters read `m`'s names, `k`'s, or both in either order: each reads a
/// derived name as the graph's one answer for it, so the reductions grow with the text.
#[test]
fn a_call_site_through_bodies_over_two_parameters_reduces_each_derived_name_once() {
    super::assert_linear("derived names worked out afresh", |n| {
        derived_fresh(&called_through_two_chains(n / 8))
    });
}

/// A name is answered once however many sites read it: `m.Carrier` and what `[m.zero]` is typed at
/// are each reduced as often for eight reads as for sixty-four.
#[test]
fn a_name_read_from_many_sites_is_answered_once() {
    let source = |sites: usize| {
        let reads: String = (0..sites)
            .map(|at| format!("  (LET x{at} :(m.Carrier) = m.zero)\n  (LET l{at} = [m.zero])\n"))
            .collect();
        format!("{COUNTER}EXPR #(GO m :Counter) -> Str = #(\n{reads}  \"done\")\nPRINT (GO ints)")
    };
    let counts = |sites: usize| (classes_fresh(&source(sites)), derived_fresh(&source(sites)));
    let (classes, derived) = counts(8);
    assert!(
        classes > 0 && derived > 0,
        "{classes} classes, {derived} derived names"
    );
    assert_eq!(counts(64), (classes, derived));
}
