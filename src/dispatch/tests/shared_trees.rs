//! Content trees that share their parts: `r{level}` pairs two `r{level - 1}`, or a function, a
//! module or a view is built over the last one or two, so a tree has one node per level and twice
//! the paths. The load's walks over trees enter each part once and its rebuilds lay each part once.
//! These count, at 4, 8 and 12 levels, the trees the widest walk reaches, the trees every walk of a
//! load reaches, and the trees a load lays, so work that goes back to following paths fails an
//! assertion rather than exhausting memory.

use std::cell::Cell;

use super::bound_modules::framed;
use super::dags::{COUNTER, Source, assert_linear, counted_at, paired};
use super::run;
use super::statics::{loaded, slot};
use super::trees::closed_member_identities_are_run_digests;
use super::under::{self, opened, subject};
use crate::dispatch::walk::counted;
use crate::scope::{Called, Identity, LAID, Leaf, REACHED, ShapeKind, Summary, Tree, WIDEST_REACH};

const SIZES: [usize; 3] = [4, 8, 12];

/// `KEEP`, which hands its argument back, and `CHOOSE`, whose overload only a binding selects.
const SHAPES: &str = "EXPR FOR ALL #[Elt] #(KEEP x :Elt) -> Elt = #(x)\n\
                      EXPR FOR ALL #[Tee] #(CHOOSE y :Tee GIVING k :Counter) -> Counter = #(k)\n\
                      EXPR #(CHOOSE y :Number GIVING k :Counter) -> Counter = #(k :| Counter)\n";

/// `f` over a module parameter `m`, whose body is `body`, called.
fn over_m(body: &str) -> String {
    format!(
        "{COUNTER}{SHAPES}LET f = (FN :{{m :Counter}} -> Str = #(\n{body}  \"done\"))\n\
         PRINT (f {{m = ints}})"
    )
}

/// `count` lines of a body, `line` writing each from its number.
fn lines(count: usize, line: impl Fn(usize) -> String) -> String {
    (1..=count).map(|at| format!("  {}\n", line(at))).collect()
}

/// `levels` reads down the first field, from what is named before it.
fn down(levels: usize) -> String {
    ".a".repeat(levels)
}

/// `Ar{levels}`, the type of `r{levels}` over a record holding a module at `m`.
fn record_types(levels: usize) -> String {
    let pair = |at: usize| {
        let below = at - 1;
        format!("LET Ar{at} = :{{a :Ar{below}, b :Ar{below}}}\n")
    };
    format!(
        "LET Ar0 = :{{m :Counter}}\n{}",
        (1..=levels).map(pair).collect::<String>()
    )
}

/// `h` returning records paired over `base`, called by `g`, which reads a member through them.
fn summed(base: &str, levels: usize) -> String {
    format!(
        "{COUNTER}{SHAPES}{}LET h = (FN :{{m :Counter}} -> Ar{levels} = #(\n{}  (r{levels})))\n\
         LET g = (FN :{{k :Counter}} -> Str = #(\n  (LET r = (h {{m = k}}))\n  \
         (LET x = r{}.m)\n  \"done\"))\nPRINT (g {{k = ints}})",
        record_types(levels),
        paired(base, levels),
        down(levels)
    )
}

/// Records of closed parts annotated at a type that hides a field of each, then read by `read`.
fn narrower(levels: usize, read: &str) -> String {
    let pair = |at: usize| {
        let below = at - 1;
        format!("LET r{at} = {{a = r{below}, b = r{below}}}\n")
    };
    format!(
        "{COUNTER}{}LET r0 = {{m = ints, n = 1}}\n{}LET s :Ar{levels} = r{levels}\n{read}",
        record_types(levels),
        (1..=levels).map(pair).collect::<String>()
    )
}

const PROGRAMS: [(&str, Source); 19] = [
    ("a function returning views of views", |levels| {
        format!(
            "{COUNTER}LET f = (FN :{{m :Counter}} -> Counter = #(\n  (LET v0 = (m :| Counter))\n{}  \
             (v{levels})))\nLET g = (FN :{{k :Counter}} -> Str = #(\n  (LET r = (f {{m = k}}))\n  \
             (LET x = r.zero)\n  \"done\"))\nPRINT (g {{k = ints}})",
            lines(levels, |at| format!(
                "(LET v{at} = (v{} :| Counter))",
                at - 1
            ))
        )
    }),
    ("views of views in one body", |levels| {
        over_m(&format!(
            "  (LET v0 = (m :| Counter))\n{}  (LET x :(v{levels}.Carrier) = v{levels}.zero)\n",
            lines(levels, |at| format!(
                "(LET v{at} = (v{} :| Counter))",
                at - 1
            ))
        ))
    }),
    ("records over a call an answer selects, passed", |levels| {
        over_m(&format!(
            "{}  (LET k = (KEEP r{levels}))\n  (LET x = k{}.m.zero)\n",
            paired("{m = (CHOOSE m.zero GIVING m)}", levels),
            down(levels)
        ))
    }),
    ("records passed", |levels| {
        over_m(&format!(
            "{}  (LET k = (KEEP r{levels}))\n  (LET x = k{}.m.zero)\n",
            paired("{m = m}", levels),
            down(levels)
        ))
    }),
    ("records read by an annotated path", |levels| {
        over_m(&format!(
            "{}  (LET x :(r{levels}{deep}.m.Carrier) = r{levels}{deep}.m.zero)\n",
            paired("{m = m}", levels),
            deep = down(levels)
        ))
    }),
    ("records of a view read by an annotated path", |levels| {
        over_m(&format!(
            "  (LET v0 = (m :| Counter))\n{}  \
             (LET x :(r{levels}{deep}.m.Carrier) = r{levels}{deep}.m.zero)\n",
            paired("{m = v0}", levels),
            deep = down(levels)
        ))
    }),
    ("records built by a generic shape", |levels| {
        format!(
            "{COUNTER}EXPR FOR ALL #[Elt] #(TWICE a :Elt) -> :{{l :Elt, r :Elt}} = \
             #({{l = a, r = a}})\nLET f = (FN :{{m :Counter}} -> Str = #(\n  \
             (LET x0 = m.zero)\n{}  \"done\"))\nPRINT (f {{m = ints}})",
            lines(levels, |at| format!("(LET x{at} = (TWICE x{}))", at - 1))
        )
    }),
    ("records returned", |levels| summed("{m = m}", levels)),
    (
        "records over a call an answer selects, returned",
        |levels| summed("{m = (CHOOSE m.zero GIVING m)}", levels),
    ),
    ("records over an unnamed leaf, returned", |levels| {
        summed("{n = (1 + 1), m = m}", levels)
    }),
    ("a module over records", |levels| {
        over_m(&format!(
            "{}  (MODULE b OVER #[r{levels}] = (LET x = r{levels}))\n  \
             (LET y = b.x{}.m.zero)\n",
            paired("{n = (1 + 1), m = m}", levels),
            down(levels)
        ))
    }),
    ("functions each calling the last twice", |levels| {
        let twice = |at: usize| {
            let call = format!("(h{} {{m = m}})", at - 1);
            format!("LET h{at} = (FN :{{m :Counter}} -> Ar{at} = #({{a = {call}, b = {call}}}))\n")
        };
        format!(
            "{COUNTER}{}LET h0 = (FN :{{m :Counter}} -> Ar0 = #({{n = (1 + 1), m = m}}))\n{}\
             PRINT \"done\"",
            record_types(levels),
            (1..=levels).map(twice).collect::<String>()
        )
    }),
    ("functions each over the last two", |levels| {
        over_m(&format!(
            "  (LET r0 = {{n = (1 + 1), m = m}})\n  \
             (LET f0 = (FN :{{k :Number}} -> Number = #(r0.n)))\n  \
             (LET g0 = (FN :{{k :Number}} -> Number = #(r0.n)))\n{}  \
             (MODULE b OVER #[f{levels}] = (LET v = f{levels}))\n  (LET y = b.v)\n",
            lines(2 * levels, |at| {
                let (name, at) = (["f", "g"][(at - 1) % 2], (at - 1) / 2 + 1);
                let below = at - 1;
                format!(
                    "(LET {name}{at} = (FN :{{k :Number}} -> Number = \
                     #((f{below} {{k = k}}) + (g{below} {{k = k}}))))"
                )
            })
        ))
    }),
    ("modules each over the last two", |levels| {
        over_m(&format!(
            "  (LET r0 = {{n = (1 + 1), m = m}})\n  (MODULE b0 OVER #[r0] = (LET v = r0))\n  \
             (MODULE c0 OVER #[r0] = (LET v = r0))\n{}  (LET x = b{levels}{}.v.m.zero)\n",
            lines(2 * levels, |at| {
                let (name, at) = (["b", "c"][(at - 1) % 2], (at - 1) / 2 + 1);
                let below = at - 1;
                format!(
                    "(MODULE {name}{at} OVER #[b{below} c{below}] = \
                     ((LET a = b{below}) (LET c = c{below})))"
                )
            }),
            down(levels)
        ))
    }),
    ("recursive modules each over the last two", |levels| {
        format!(
            "LET f = (FN :{{k :Number}} -> Number = #(\n  \
             (MODULE b0 OVER #[f] = (LET v = f))\n  (MODULE c0 OVER #[f] = (LET v = f))\n{}  \
             (LET z = b{levels})\n  (k + 1)))\nPRINT (f {{k = 1}})",
            lines(2 * levels, |at| {
                let (name, at) = (["b", "c"][(at - 1) % 2], (at - 1) / 2 + 1);
                let below = at - 1;
                format!(
                    "(MODULE {name}{at} OVER #[b{below} c{below}] = \
                     ((LET a = b{below}) (LET c = c{below})))"
                )
            })
        )
    }),
    (
        "closed records narrowed, read by an annotated path",
        |levels| {
            narrower(
                levels,
                &format!(
                    "LET x :(s{deep}.m.Carrier) = s{deep}.m.zero\nPRINT x",
                    deep = down(levels)
                ),
            )
        },
    ),
    ("closed records narrowed, held by a module", |levels| {
        narrower(
            levels,
            &format!("MODULE b = (LET v = s)\nPRINT b.v{}.m.zero", down(levels)),
        )
    }),
    ("a module returned over records", |levels| {
        format!(
            "{COUNTER}SIG Plain = #[(VAL v :Number)]\nLET f = (FN :{{m :Counter}} -> Plain = #(\n\
             {}  (MODULE b OVER #[r{levels}] = (LET v = 1))\n  (b)))\nPRINT (f {{m = ints}}).v",
            paired("{m = m}", levels)
        )
    }),
    ("calls an answer selects, each over the last", |levels| {
        over_m(&format!(
            "  (LET r0 = (CHOOSE m.zero GIVING m))\n{}  \
             (LET x :(r{levels}.Carrier) = r{levels}.zero)\n",
            lines(levels, |at| {
                let below = at - 1;
                format!("(LET r{at} = (CHOOSE r{below}.zero GIVING r{below}))")
            })
        ))
    }),
];

/// No walk over a tree reaches a part twice, however many paths lead to it; and since a load walks
/// a tree or two per statement, all its walks together reach at most a few parts per level squared.
#[test]
fn a_walk_over_a_tree_that_shares_its_parts_reaches_each_once() {
    for (what, source) in PROGRAMS {
        let widest = SIZES.map(|levels| {
            WIDEST_REACH.with(|widest| widest.set(0));
            loaded(&source(levels), |_| ());
            WIDEST_REACH.with(Cell::get)
        });
        assert_linear(&format!("trees one walk reaches over {what}"), widest);
        assert_quadratic(
            &format!("trees all walks reach over {what}"),
            counted_at(SIZES, &REACHED, source),
        );
    }
}

/// Substituting into a tree, unfolding a call and re-stamping a record each lay a shared part once,
/// and hand on what shared it: no rebuild gives each path a copy of its own, which the walks after
/// it would each follow.
#[test]
fn a_rebuilt_tree_shares_what_its_source_shared() {
    for (what, source) in PROGRAMS {
        assert_quadratic(
            &format!("trees laid over {what}"),
            counted_at(SIZES, &LAID, source),
        );
    }
}

/// `counts`, at 4, 8 and 12 levels, grow at most quadratically: their second step is at most twice
/// their first, where a quadratic's is near five thirds, a cubic's over five halves, and work down
/// every path of a pairing some sixteen times.
fn assert_quadratic(what: &str, [at4, at8, at12]: [usize; 3]) {
    assert!(
        at12.saturating_sub(at8) <= 2 * at8.saturating_sub(at4),
        "{what} grow faster than quadratically: {at4} at 4, {at8} at 8, {at12} at 12"
    );
}

/// Each program runs as its few-levelled twin does: sharing is never what a program means.
#[test]
fn a_program_over_shared_parts_runs() {
    for (what, source) in PROGRAMS {
        let [few, more] = [2, 12].map(|levels| run(&source(levels)));
        assert_eq!(few, more, "{what}");
        assert!(!few.contains("error"), "{what}: {few}");
    }
}

/// What each view binds is worked out once however long the chain of views over a parameter, where
/// the load walks it and where a frame binds the parameter.
#[test]
fn a_chain_of_views_is_fitted_once_per_view() {
    let (_, source) = PROGRAMS[1];
    let counts = SIZES.map(|levels| counted(|| run(&source(levels))).1);
    assert_quadratic("fits", counts.map(|counts| counts.fits));
    assert_quadratic("view reads", counts.map(|counts| counts.view_reads));
}

/// One record sharing its parts, annotated at two types that hide a field of different parts, each
/// annotated again at a type naming the field, so it reads `null` only where it is hidden.
fn hidden(m: &str) -> String {
    let field = "(Number | Null)";
    let pair = |a: &str, b: &str| format!(":{{a :{a}, b :{b}}}");
    let (hides, keeps) = ("{m :Counter}", "{m :Counter, h :Number}");
    let shown = format!("{{m :Counter, h :{field}}}");
    let widened = |from: &str| format!("(:{{a :{shown}, b :{shown}}} | {from})");
    let (one, two) = (pair(hides, hides), pair(hides, keeps));
    format!(
        "  (LET na = {{m = {m}, h = 1}})\n  (LET nb = {{a = na, b = na}})\n  \
         (LET n1 {one} = nb)\n  (LET n2 {two} = nb)\n  \
         (LET w1 :{} = n1)\n  (LET w2 :{} = n2)\n  \
         (LET one = {{part = w1, also = n1}})\n  (LET two = {{part = w2, also = n2}})\n  \
         (LET all = {{l = one, r = two, n = nb}})\n",
        widened(&one),
        widened(&two),
    )
}

/// A closed record re-stamped at two types is two records, each the run's digest, though one
/// identity stands for what either hides.
#[test]
fn a_shared_record_narrowed_two_ways_is_each_way_s_run_digest() {
    closed_member_identities_are_run_digests(
        &format!(
            "{COUNTER}MODULE held = (\n{})\n\
             LET one1 = held.one\nLET two1 = held.two\nLET all1 = held.all\n",
            hidden("ints")
        ),
        &[("one", "one1"), ("two", "two1"), ("all", "all1")],
    );
}

/// The same records over a module parameter: under a binding of it, each tree is the one a fresh
/// load reads with the module written in its place.
#[test]
fn a_shared_record_narrowed_two_ways_is_under_a_binding_what_a_fresh_load_reads() {
    const NAMES: [&str; 7] = ["nb", "n1", "n2", "w1", "w2", "one", "all"];
    // A `MODULE` over each is what the load keeps its tree for.
    let held: String = (NAMES.iter())
        .map(|name| format!("  (MODULE held{name} OVER #[{name}] = (LET v = {name}))\n"))
        .collect();
    let source = |declared: &str, m: &str| {
        format!(
            "{COUNTER}LET stamped :Counter = ints\nEXPR #(SUBJECT {declared}) -> Str = #(\n{}{held}  \
             \"done\")\n",
            hidden(m)
        )
    };
    let bound = opened(&source("m :Counter", "m"), |door| {
        let f = subject(door.root());
        let staged = [(
            under::unknown(door.symbols(), f, "m"),
            framed(door, "stamped", "ints"),
        )];
        (door.under(f, &staged)).expect("the binding refuses nothing");
        NAMES.map(|name| {
            let at = under::slot(door.symbols(), f, &format!("held{name}"));
            (door.content_under(f, at, &staged)).map(|tree| tree.identity())
        })
    });
    let fresh = opened(&source("x :Number", "stamped"), |door| {
        let f = subject(door.root());
        NAMES.map(|name| {
            let at = under::slot(door.symbols(), f, &format!("held{name}"));
            door.load().content(f, at).map(|tree| tree.identity())
        })
    });
    assert!(
        (fresh.iter()).all(|tree| matches!(tree, Some(Identity::Closed(_)))),
        "{fresh:?}"
    );
    assert_eq!(bound, fresh);
}

/// Two calls written alike at one site of two functions, over different members, are two trees
/// whatever their result is built over: one's digest, which keys what a walk works out of it, is
/// never the other's. So are two bodies of one text.
#[test]
fn two_calls_written_alike_have_two_digests() {
    let callee = |name: &str, chosen: &str| {
        format!(
            "LET {name} = (FN :{{m :Counter, k :Counter}} -> Counter = #(\n  \
             (CHOOSE ({chosen}.succ {{x = {chosen}.zero}}) GIVING m OR k)))\n"
        )
    };
    let source = format!(
        "{COUNTER}EXPR FOR ALL #[Tee] #(CHOOSE y :Tee GIVING k :Counter OR j :Counter) -> \
         Counter = #(k)\n\
         EXPR #(CHOOSE y :Number GIVING k :Counter OR j :Counter) -> Counter = #(j)\n{}{}\
         PRINT \"done\"",
        callee("p", "m"),
        callee("q", "k")
    );
    loaded(&source, |program| {
        let [p, q] = ["p", "q"].map(|name| {
            let shape = program.shape();
            let body = (shape.births(slot(program, shape, name))).expect("a function's body");
            assert_eq!(body.kind(), ShapeKind::Callable);
            let closing = program.facts().closing(body.segment());
            let Some(Summary::Last(tree)) = closing.map(|(closing, _)| closing.summary) else {
                panic!("`{name}` has a summary");
            };
            tree
        });
        assert!(
            matches!(
                (p.identity(), q.identity()),
                (Identity::Unnamed(_), Identity::Unnamed(_))
            ),
            "no binder names what each call chooses by: {p:?} and {q:?}"
        );
        assert_ne!(p.identity(), q.identity());

        let (call, holder, chain) = chosen(&p);
        let same = |call: Called<'_>, holder| Tree::called(&call, holder, chain).identity();
        let base = same(*call, holder);
        assert_eq!(base, same(*call, holder), "one call is one digest");
        let (other, _, _) = chosen(&q);
        let held = crate::scope::Binder::at_slot(call.at, crate::scope::Slot(0));
        for (field, changed) in [
            (
                "where it is written",
                same(
                    Called {
                        at: other.at,
                        ..*call
                    },
                    holder,
                ),
            ),
            (
                "what its selection asks",
                same(
                    Called {
                        selection: other.selection,
                        ..*call
                    },
                    holder,
                ),
            ),
            (
                "its candidates",
                same(
                    Called {
                        callees: &[],
                        ..*call
                    },
                    holder,
                ),
            ),
            ("its holder", same(*call, Some(held))),
        ] {
            assert_ne!(base, changed, "a call's digest reads {field}");
        }
    });
}

/// The call a tree is the result of, beside its holder and its chain, through any retype of it.
fn chosen<'graph>(
    tree: &Tree<'graph>,
) -> (
    &'graph Called<'graph>,
    Option<crate::scope::Binder>,
    &'graph [crate::symbols::ValueSymbol],
) {
    match tree.bare() {
        Tree::Leaf(Leaf::Call {
            call,
            holder,
            chain,
            ..
        }) => (call, holder, chain),
        other => panic!("a call no answer selects yet: {other:?}"),
    }
}
