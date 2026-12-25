//! **Reordering independent statements changes no frontier**: a record waits on what its own text
//! reads ([frontiers](../../build/README.md#frontiers-and-seams)), so a body whose statements are
//! written in another valid order lays each the frontier it had, names and marks.
//!
//! Two orders number their slots and units apart, so a record is named by the names it binds and an
//! unknown by its own.
//!
//! What such a body prints is the same in both orders too: the run reads a path class off whichever
//! binder of its tree the binding binds, never the one whose path was resolved first.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;

use super::super::Koan;
use super::{output, run};
use crate::program::{CellSubstrate, Program};
use crate::scope::{Address, BodyShape, Frontier, Mark, Slot, UnitId, UnitIndex, Unknown};
use crate::values::BuildBudget;

/// A statement of a body: the name it binds, the names of the body it reads, and its text.
type Statement = (String, Vec<String>, String);

/// The frontier of each record by what it is a record of, or the load's refusal.
type ByName = Result<BTreeMap<String, BTreeSet<String>>, String>;

/// `shape` by its kind and the names it binds, in no order.
fn named(program: &Program<'_>, shape: &BodyShape<'_>) -> String {
    let mut names: Vec<String> = (0..shape.slots())
        .map(|at| spelled_slot(program, shape, Slot(at as u32)))
        .collect();
    names.sort();
    format!("{:?} {names:?}", shape.kind())
}

fn spelled_slot(program: &Program<'_>, shape: &BodyShape<'_>, slot: Slot) -> String {
    (program.symbols().display(shape.slot_name(slot).symbol())).to_string()
}

/// `unknown` by its own name, and the body's where it has none.
fn spelled(program: &Program<'_>, unknown: Unknown) -> String {
    let shape = program.shapes().shape_at(unknown.segment);
    match unknown.at {
        Address::Slot(slot) => spelled_slot(program, shape, slot),
        Address::Capture(at) => format!("capture {} of {}", at.0, named(program, shape)),
        Address::Held(_) => format!("held in {}", named(program, shape)),
        Address::Part(_) => format!("part in {}", named(program, shape)),
    }
}

/// The frontier of each record a load of `source` writes, by name.
pub(super) fn frontiers(source: &str) -> ByName {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .map_err(|error| error.to_string())?;
    Ok(substrate.with(|running| {
        let program = running.program();
        let marks = |frontier: Frontier<'_>| -> BTreeSet<String> {
            (frontier.marks().iter())
                .map(|noted| {
                    let name = spelled(program, noted.unknown);
                    match noted.mark {
                        Mark::Named => name,
                        Mark::Open(open) => format!("{name} open {:?}", open.kind),
                    }
                })
                .collect()
        };
        let mut held = BTreeMap::<String, BTreeSet<String>>::new();
        for shape in program.shapes().bodies() {
            let segment = shape.segment();
            let body = named(program, shape);
            let units = std::iter::once(UnitIndex::ENTRY)
                .chain((0..shape.units().len()).map(UnitIndex::of_run));
            for unit in units {
                let mut bound: Vec<String> = (0..shape.slots())
                    .map(|at| Slot(at as u32))
                    .filter(|slot| shape.unit_of_slot(*slot) == unit)
                    .map(|slot| spelled_slot(program, shape, slot))
                    .collect();
                bound.sort();
                if let Some((_, frontier)) = program.facts().unit(UnitId { segment, unit }) {
                    held.entry(format!("{body}: {bound:?}"))
                        .or_default()
                        .extend(marks(frontier));
                }
            }
            if let Some((_, frontier)) = program.facts().closing(segment) {
                held.entry(format!("{body}: closing"))
                    .or_default()
                    .extend(marks(frontier));
            }
        }
        held
    }))
}

/// How the frontiers of `one` and `two`, a program in two orders, tell apart. Empty where they are
/// alike.
pub(super) fn apart(one: &str, two: &str) -> Vec<String> {
    let (one, two) = match (frontiers(one), frontiers(two)) {
        (Ok(one), Ok(two)) => (one, two),
        (Err(_), Err(_)) => return Vec::new(),
        (one, two) => return vec![format!("refused {:?}, and {:?}", one.err(), two.err())],
    };
    let records: BTreeSet<_> = one.keys().chain(two.keys()).collect();
    (records.into_iter())
        .filter(|record| one.get(*record) != two.get(*record))
        .map(|record| format!("{record}: {:?}, and {:?}", one.get(record), two.get(record)))
        .collect()
}

fn statement(name: &str, reads: &[&str], text: impl Into<String>) -> Statement {
    let reads = reads.iter().map(|read| read.to_string()).collect();
    (name.to_string(), reads, text.into())
}

/// Every order of `statements` that writes each after those it reads.
fn orders(statements: &[Statement]) -> Vec<Vec<&Statement>> {
    fn extend<'held>(
        statements: &'held [Statement],
        placed: &mut Vec<&'held Statement>,
        out: &mut Vec<Vec<&'held Statement>>,
    ) {
        if placed.len() == statements.len() {
            return out.push(placed.clone());
        }
        for next in statements {
            let has = |name: &String| placed.iter().any(|(placed, ..)| placed == name);
            if !has(&next.0) && next.1.iter().all(has) {
                placed.push(next);
                extend(statements, placed, out);
                placed.pop();
            }
        }
    }
    let mut out = Vec::new();
    extend(statements, &mut Vec::new(), &mut out);
    out
}

/// `head`, a declaration up to its body, over `statements` as written.
fn program<'held>(
    (prelude, head, close): (&str, &str, &str),
    statements: impl IntoIterator<Item = &'held Statement>,
) -> String {
    let body: String = (statements.into_iter())
        .map(|(_, _, text)| format!("  {text}\n"))
        .collect();
    format!("{prelude}{head} = #(\n{body}  \"done\"\n){close}\n")
}

/// Every valid order of `statements` in the body `around` opens loads, and lays the frontiers the
/// first does.
fn alike_in_every_order(around: (&str, &str, &str), statements: &[Statement]) {
    let orders = orders(statements);
    assert!(orders.len() > 1, "one order tells nothing apart");
    let first = program(around, orders[0].iter().copied());
    assert!(
        frontiers(&first).is_ok(),
        "{:?} in\n{first}",
        frontiers(&first)
    );
    for order in &orders[1..] {
        let other = program(around, order.iter().copied());
        let apart = apart(&first, &other);
        assert!(apart.is_empty(), "{apart:#?} in\n{first}and\n{other}");
    }
}

const COUNTER: &str = "SIG Counter FOR ALL #[Carrier] = #[\n  \
    (VAL zero :Carrier)\n  (VAL succ :(FN :{x :Carrier} -> Carrier))\n]\n\
    EXPR FOR ALL #[Elt Other] #(FIRST a :Elt AND b :Other) -> Elt = #(a)\n\
    EXPR FOR ALL #[Elt] #(SAME a :Elt AND b :Elt) -> Elt = #(a)\n\
    EXPR FOR ALL #[Elt Other] #(SAME a :Elt AND b :Other) -> Elt = #(a)\n";

/// A callable over a parameter returning a record of one module, and a module beside it.
const STEP: &str = "LET step = (FN :{mk :(FN :{} -> :{a :Counter}), k :Counter} -> Str";

/// A callable over two modules.
const TWO: &str = "LET step = (FN :{m :Counter, k :Counter} -> Str";

/// Two calls of one overload the load cannot choose hold one tree: each reader names the binder its
/// own path reads.
#[test]
fn two_holders_of_one_call_name_each_its_own() {
    let prelude = "SIG Zeroed FOR ALL #[Zero] = #[(VAL zero :Zero)]\n\
        EXPR #(MKU x :Number) -> (Zeroed WITH {Zero = Number}) = \
        #((MODULE made = (LET zero = 0)) (made))\n\
        EXPR #(MKU x :Str) -> (Zeroed WITH {Zero = Str}) = \
        #((MODULE made = (LET zero = \"s\")) (made))\n\
        EXPR FOR ALL #[Else] #(MKU x :Else) -> (Zeroed WITH {Zero = Else}) = \
        #((MODULE made OVER #[x] = (LET zero = x)) (made))\n";
    let around = (prelude, "EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Str", "");
    for (p, q) in [
        ("LET p :(a.Zero) = a.zero", "LET q :(b.Zero) = b.zero"),
        ("LET p = a.zero", "LET q = b.zero"),
    ] {
        let statements = [
            statement("a", &[], "LET a = (MKU x)"),
            statement("b", &[], "LET b = (MKU x)"),
            statement("p", &["a"], p),
            statement("q", &["b"], q),
        ];
        alike_in_every_order(around, &statements);
    }
}

/// A record and its alias hold one module: a reader through either names that one.
#[test]
fn a_record_and_its_alias_name_each_its_own() {
    let statements = [
        statement("r", &[], "LET r = (mk {})"),
        statement("s", &["r"], "LET s = r"),
        statement("x", &["r"], "LET x = (FIRST r.a.zero AND k.zero)"),
        statement("y", &["s"], "LET y = (FIRST s.a.zero AND 1)"),
    ];
    alike_in_every_order((COUNTER, STEP, ")"), &statements);
}

/// A later reader of a path waits on the path, not on what else the statement that read it first
/// waited on.
#[test]
fn a_second_reader_of_a_path_waits_on_the_path_alone() {
    let statements = [
        statement("r", &[], "LET r = (mk {})"),
        statement("x", &["r"], "LET x = (FIRST r.a.zero AND k.zero)"),
        statement("y", &["r"], "LET y = (FIRST r.a.zero AND 1)"),
    ];
    alike_in_every_order((COUNTER, STEP, ")"), &statements);
    let source = program((COUNTER, STEP, ")"), &statements);
    let held = frontiers(&source).expect("the program loads");
    let waits = |name: &str| {
        let record = (held.iter()).find(|(record, _)| record.ends_with(&format!(": [{name:?}]")));
        record.expect("the statement has a record").1
    };
    let names = |name: &str, on: &str| waits(name).iter().any(|mark| mark.starts_with(on));
    assert!(names("x", "k") && names("y", "r"), "{held:#?}");
    assert!(!names("y", "k"), "{held:#?}");
}

/// A reader of a class names no other holder of its tree.
#[test]
fn two_views_of_one_module_name_each_its_own() {
    for (x, y) in [
        (
            "LET x :(v.Carrier) = (FIRST v.zero AND k.zero)",
            "LET y :(w.Carrier) = (FIRST w.zero AND 1)",
        ),
        (
            "LET x = (SAME v.zero AND m.zero)",
            "LET y = (SAME w.zero AND w.zero)",
        ),
    ] {
        let statements = [
            statement("v", &[], "LET v = (m :| Counter)"),
            statement("w", &[], "LET w = (m :| Counter)"),
            statement("x", &["v"], x),
            statement("y", &["w"], y),
        ];
        alike_in_every_order((COUNTER, TWO, ")"), &statements);
    }
}

/// The declarations a [`Drawn`] body stands under.
const POOL: &str = "EXPR #(MKU x :Number) -> (Counter WITH {Carrier = Number}) = #(\n  \
    (MODULE made = (\n    (LET zero = 0)\n    \
    (LET succ = (FN :{x :Number} -> Number = #(x + 1)))\n  ))\n  (made)\n)\n\
    EXPR #(MKU x :Str) -> (Counter WITH {Carrier = Str}) = #(\n  \
    (MODULE made = (\n    (LET zero = \"s\")\n    \
    (LET succ = (FN :{x :Str} -> Str = #(x)))\n  ))\n  (made)\n)\n\
    EXPR FOR ALL #[Else] #(MKU x :Else) -> (Counter WITH {Carrier = Else}) = #(\n  \
    (MODULE made OVER #[x Else] = (\n    (LET zero = x)\n    \
    (LET succ = (FN :{x :Else} -> Else = #(x)))\n  ))\n  (made)\n)\n\
    EXPR #(WRAP p :Counter) -> Counter = #(\n  \
    (MODULE built OVER #[p] = (\n    (LET zero = p.zero)\n    (LET succ = p.succ)\n  ))\n  \
    (built :| Counter)\n)\n";

/// A [`Drawn`] body called over two modules, at two types of its variable.
const CALLS: &str = "MODULE base = (\n  (LET zero = 41)\n  \
    (LET succ = (FN :{x :Number} -> Number = #(x + 1)))\n)\n\
    MODULE other = (\n  (LET zero = \"o\")\n  (LET succ = (FN :{x :Str} -> Str = #(x)))\n)\n\
    LET given = (FN :{} -> :{a :Counter} = #({a = other}))\n\
    (SUBJECT 1 WITH base AND other BY given)\n\
    (SUBJECT \"t\" WITH other AND base BY given)\n";

/// Where a drawn statement reads a module: two holders of one call, two of one record's field, two
/// views and two calls of one module, an alias, the parameters, and a member of each of two modules
/// holding one call.
const ROOTS: [&str; 13] = [
    "a", "b", "r.a", "s.a", "v", "w", "m", "k", "c", "d", "e", "g.inner", "h.inner",
];

/// A body's statements, and two orders to write them in, each a key per statement.
#[derive(Clone, Debug)]
struct Drawn {
    statements: Vec<Statement>,
    keys: [Vec<u16>; 2],
}

impl Drawn {
    /// The body in the order its keys at `which` draw, each statement after those it reads.
    fn render(&self, which: usize) -> String {
        self.showing(which, &[])
    }

    /// [`render`](Self::render), with the statements `shown` after the body's own.
    fn showing(&self, which: usize, shown: &[Statement]) -> String {
        let mut placed: Vec<&Statement> = Vec::new();
        while placed.len() < self.statements.len() {
            let has = |name: &String| placed.iter().any(|(placed, ..)| placed == name);
            let (_, next) = (self.statements.iter().enumerate())
                .filter(|(_, (name, reads, _))| !has(name) && reads.iter().all(has))
                .min_by_key(|(at, _)| self.keys[which][*at])
                .expect("a body's reads are in no cycle");
            placed.push(next);
        }
        let head = "EXPR FOR ALL #[Elt] #(SUBJECT x :Elt WITH m :Counter AND k :Counter \
                    BY mk :(FN :{} -> :{a :Counter})) -> Str";
        program(
            (&format!("{COUNTER}{POOL}"), head, ""),
            placed.into_iter().chain(shown),
        )
    }

    /// The program calling the body at two types of `Elt`, with what each drawn statement binds
    /// printed, in the order its keys at `which` draw.
    fn called(&self, which: usize) -> String {
        let shown: Vec<Statement> = (self.statements.iter())
            .filter_map(|(name, _, text)| {
                let printed = match text {
                    _ if !name.starts_with(['n', 'p', 'q']) => return None,
                    text if text.contains("{f =") => format!("{name}.f"),
                    text if text.contains("= (FN :{n :Number}") => format!("({name} {{n = 1}})"),
                    text if text.starts_with("MODULE") || text.contains(":!") => {
                        format!("{name}.zero")
                    }
                    text if text.contains("SAME")
                        || text.contains("FIRST")
                        || text.contains("MATCH")
                        || text.ends_with(".zero") =>
                    {
                        name.clone()
                    }
                    _ => return None,
                };
                Some(statement("", &[], format!("(PRINT {printed})")))
            })
            .collect();
        self.showing(which, &shown) + CALLS
    }
}

/// The drawn statement `name`, the `kind`th of one or two modules.
fn reading(name: &str, kind: u8, one: &str, two: &str) -> Statement {
    let text = match kind % 14 {
        0 => format!("LET {name} :({one}.Carrier) = {one}.zero"),
        1 => format!("LET {name} = (FIRST {one}.zero AND {two}.zero)"),
        2 => format!("LET {name} = {one}.zero"),
        3 => format!("LET {name} = (FN :{{n :Number}} -> ({one}.Carrier) = #({one}.zero))"),
        4 => format!(
            "LET {name} = (FN :{{n :Number}} -> ({one}.Carrier) = #(\n    \
             (LET y = {two}.zero)\n    (LET z = {one}.zero)\n    (LET i = {two})\n    (z)\n  ))"
        ),
        5 => {
            let head = one.split('.').next().expect("a root has a head");
            format!("MODULE {name} OVER #[{head}] = (LET zero = {one}.zero)")
        }
        6 => format!("LET {name} = (SAME {one}.zero AND {two}.zero)"),
        7 => format!("LET {name} = {one}"),
        8 => format!("LET {name} = [({one}.succ {{x = {one}.zero}})]"),
        9 => format!("LET {name} = [(((mk {{}}).a :| Counter).zero)]"),
        10 => format!("LET {name} = ({one} :! Counter)"),
        11 => format!(
            "LET {name} = (MATCH 1 WITH #{{\n    \
             Number: ((LET i = ({one} :| Counter)) (i.zero)),\n    Str: (0)\n  }})"
        ),
        12 => format!(
            "LET {name} = (MATCH 1 WITH #{{\n    \
             Number: ((LET i = (WRAP {one})) (i.zero)),\n    Str: (0)\n  }})"
        ),
        _ => format!("LET {name} = {{f = {one}.zero, g = {two}}}"),
    };
    let mut reads: Vec<&str> = match kind % 14 {
        9 => Vec::new(),
        1 | 4 | 6 | 13 => vec![one, two],
        _ => vec![one],
    };
    reads
        .iter_mut()
        .for_each(|read| *read = read.split('.').next().unwrap_or(read));
    reads.retain(|read| !["m", "k"].contains(read));
    statement(name, &reads, text)
}

/// A body holding every root, a reader of each of the two paths of one class, and up to three
/// statements drawn over the roots, beside two orders of it.
fn drawn() -> impl Strategy<Value = Drawn> {
    let picks = prop::collection::vec(any::<(u8, u8, u8)>(), 1..4);
    let keys = || prop::collection::vec(any::<u16>(), 16);
    (picks, keys(), keys()).prop_map(|(picks, one, two)| {
        let mut statements = vec![
            statement("a", &[], "LET a = (MKU x)"),
            statement("b", &[], "LET b = (MKU x)"),
            statement("r", &[], "LET r = (mk {})"),
            statement("s", &["r"], "LET s = r"),
            statement("v", &[], "LET v = (m :| Counter)"),
            statement("w", &[], "LET w = (m :| Counter)"),
            statement("c", &[], "LET c = (WRAP m)"),
            statement("d", &[], "LET d = (WRAP m)"),
            statement("e", &["v"], "LET e = v"),
            statement("g", &[], "MODULE g OVER #[m] = (LET inner = (WRAP m))"),
            statement("h", &[], "MODULE h OVER #[m] = (LET inner = (WRAP m))"),
            statement("p", &["a"], "LET p :(a.Carrier) = a.zero"),
            statement("q", &["b"], "LET q :(b.Carrier) = b.zero"),
        ];
        let root = |pick: u8| ROOTS[pick as usize % ROOTS.len()];
        for (at, (kind, one, two)) in picks.into_iter().enumerate() {
            statements.push(reading(&format!("n{at}"), kind, root(one), root(two)));
        }
        Drawn {
            statements,
            keys: [one, two],
        }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(crate::tests::case_share(1, 1)))]

    /// Two valid orders of one body lay one frontier per statement, names and marks, whatever its
    /// statements read of the two paths of a class.
    #[test]
    fn two_orders_of_a_body_lay_the_same_frontiers(case in drawn()) {
        let (one, two) = (case.render(0), case.render(1));
        let apart = apart(&one, &two);
        prop_assert!(apart.is_empty(), "{:#?} in\n{}\nand\n{}", apart, one, two);
    }

    /// Two valid orders of one body print alike, at each type it is called at: where one is
    /// refused the other is, and two refused at run are refused past the same output. Which of a
    /// body's statements refuses first, and whether at load or at run, is its order's.
    #[test]
    fn two_orders_of_a_body_print_alike(case in drawn()) {
        let (one, two) = (case.called(0), case.called(1));
        let (ran, swapped) = (run(&one), run(&two));
        let at_load = |ran: &str| ran.starts_with("load:");
        let printed = |ran: &str| ran.split_once("error: ").map(|(printed, _)| printed.to_string());
        let alike = match (printed(&ran), printed(&swapped)) {
            _ if at_load(&ran) => at_load(&swapped) || printed(&swapped).is_some(),
            _ if at_load(&swapped) => printed(&ran).is_some(),
            (None, None) => ran == swapped,
            (one, two) => one == two,
        };
        prop_assert!(alike, "{}\nand\n{}\nin\n{}\nand\n{}", ran, swapped, one, two);
    }
}

/// The declarations of [`a_class_is_read_off_whichever_holder_the_binding_binds`]: a call returning
/// a view of a module built from its parameter.
const WRAPPED: &str = "SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]\n\
    EXPR #(WRAP p :Counter) -> Counter = #(\n  \
    MODULE built OVER #[p] = (LET zero = p.zero)\n  (built :| Counter)\n)\n";

/// Two binders of one call's tree hold one class: a function capturing one alone reads the class off
/// that one, whichever is written first and whichever the other is.
#[test]
fn a_class_is_read_off_whichever_holder_the_binding_binds() {
    let around = (WRAPPED, "EXPR #(SUBJECT m :Counter) -> Str", "");
    for read in ["c", "d"] {
        let statements = [
            statement("d", &[], "LET d = (WRAP m)"),
            statement("c", &[], "LET c = (WRAP m)"),
            statement(
                "f",
                &[read],
                format!("LET f = (FN :{{n :Number}} -> ({read}.Carrier) = #({read}.zero))"),
            ),
            statement("shown", &["f", "c", "d"], "(PRINT (f {n = 1}))"),
        ];
        for order in orders(&statements) {
            let source = program(around, order) + "MODULE base = (LET zero = 41)\n(SUBJECT base)\n";
            assert_eq!(run(&source), "Carrier(41)", "in\n{source}");
        }
    }
}
