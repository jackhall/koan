//! Walks over shared nodes. Types are hash-consed, so `{a :x, b :x}` doubled `k` times has `k + 1`
//! distinct nodes and `2^k` paths to `x`. The laws say that a walk which keeps what it met, or
//! skips what a node's flags rule out, answers as one that walks every path; the guards count the
//! nodes each walk enters, so a walk that goes back to following paths fails an assertion at 12
//! levels rather than exhausting memory.

use std::cell::Cell;
use std::thread::LocalKey;

use proptest::prelude::*;

use super::generators::{World, arb_any, arb_concrete};
use super::raw::RawRegistry;
use super::raw::lattice::meet_through_variables;
use super::raw::substitute::{read_through, substitute_parameters, substitute_quantified};
use crate::symbols::{BinderSymbol, SymbolInterner, TypeSymbol, ValueSymbol};
use crate::types::chain::TypeChain;
use crate::types::handle::{Handle, KType, Parametric, TypeHandle, wrap};
use crate::types::node::TypeNode;
use crate::types::render::display_handle;
use crate::types::schema::{Members, SchemaDraft, SigOrigin};
use crate::types::stored::Linked;
use crate::types::substitute::{Side, erase_rigid};
use crate::types::tiers::Habitat;
use crate::types::unify::Interval;
use crate::types::walk::Variance;
use crate::types::walk::unary::{REBUILT, VISITED, rebuild, rebuild_unkept};
use crate::types::{MET, RENDERED, SEED};
use bumpstorage::Bump;

use super::RawSchemes;

thread_local! {
    static WORLD: World = World::new();
}

fn world() -> World {
    WORLD.with(|world| world.clone())
}

fn config() -> ProptestConfig {
    ProptestConfig {
        cases: crate::tests::case_share(1, 4),
        ..ProptestConfig::default()
    }
}

/// `{a :x, b :x}`, nested `levels` deep: a type whose paths double per level.
fn doubled<'t>(
    types: &TypeChain<'t, impl Habitat<'t>>,
    symbols: &SymbolInterner,
    x: Handle,
    levels: usize,
) -> Handle {
    let field = |text| BinderSymbol::declared(text, symbols).expect("a bindable token");
    let (a, b) = (field("a"), field("b"));
    (0..levels).fold(x, |x, _| types.record(&Bump::new(), &[(a, x), (b, x)]))
}

proptest! {
    #![proptest_config(config())]

    /// A rebuild that keeps what it rebuilt each node to, under each context, rebuilds as one that
    /// keeps nothing: the rule reads the variance and the binder depth, so a key missing either
    /// would answer a shared node met under another context wrongly.
    #[test]
    fn a_kept_rebuild_rebuilds_as_one_that_keeps_nothing(
        t in arb_any(world(), 3),
        levels in 0..7usize,
        to in arb_concrete(world(), 2),
    ) {
        let world = world();
        let (types, bump) = (&world.types, Bump::new());
        let dag = types.enter(doubled(types, &world.symbols, t.raw(), levels));
        let to = types.enter(to.raw());
        let rule = |_, node: &TypeNode<'_, _>, context: &crate::types::walk::unary::Context| {
            match *node {
                TypeNode::Quantified { .. } if context.binder_depth() == 0 => Some(to),
                TypeNode::Lexical { .. } | TypeNode::Path { .. } => {
                    Some(match context.variance() {
                        Variance::Co => to,
                        Variance::Contra => types.enter(KType::NUMBER.raw()),
                    })
                }
                _ => None,
            }
        };
        let kept = rebuild(types.as_ref(), &bump, dag, &mut { rule });
        let unkept = rebuild_unkept(types.as_ref(), &bump, dag, &mut { rule });
        prop_assert_eq!(kept.handle(), unkept.handle());
    }

    /// A walk that skips a node whose flags rule out what it replaces answers as one that walks
    /// every node, for each walk that skips so.
    #[test]
    fn a_walk_skipping_what_flags_rule_out_rebuilds_as_one_that_walks_all(
        t in arb_any(world(), 3),
        levels in 0..7usize,
        to in arb_concrete(world(), 2),
    ) {
        let world = world();
        let (types, bump) = (&world.types, Bump::new());
        let dag = doubled(types, &world.symbols, t.raw(), levels);
        let entered = types.enter(dag);
        let to = to.raw();
        let walked = |rule: &mut dyn FnMut(&TypeNode<'static, Linked<'static>>, usize) -> Option<Handle>| {
            rebuild_unkept(types.as_ref(), &bump, entered, &mut |_, node, context| {
                rule(node, context.binder_depth()).map(|kt| types.enter(kt))
            })
            .handle()
        };
        prop_assert_eq!(
            substitute_quantified(types.as_ref(), &bump, dag, &[to, to, to]),
            walked(&mut |node, depth| match *node {
                TypeNode::Quantified { .. } if depth == 0 => Some(to),
                _ => None,
            }),
        );
        prop_assert_eq!(
            erase_rigid(types.as_ref(), &bump, entered).handle(),
            walked(&mut |node, _| node.rigid_bound().map(|bound| bound.handle())),
        );
        let name = world.type_names[0];
        let bindings = Members::from_pairs(&bump, [(name, to)]);
        prop_assert_eq!(
            substitute_parameters(types.as_ref(), &bump, dag, bindings),
            walked(&mut |node, _| match *node {
                TypeNode::Parameter { name: found, .. } if found == name => Some(to),
                _ => None,
            }),
        );
    }

    /// The meet of two doubled types is the doubled meet: records meet field by field, so a meet
    /// that keeps each pair it met answers the shared pair as the walk down every path would.
    #[test]
    fn the_meet_of_two_doubled_types_is_the_doubled_meet(
        x in arb_concrete(world(), 2),
        y in arb_concrete(world(), 2),
        levels in 0..7usize,
    ) {
        let world = world();
        let (types, bump) = (&world.types, Bump::new());
        let twice = |kt: Handle| doubled(types, &world.symbols, kt, levels);
        let met = meet_through_variables(types.as_ref(), &bump, x.raw(), y.raw());
        prop_assert_eq!(
            meet_through_variables(types.as_ref(), &bump, twice(x.raw()), twice(y.raw())),
            twice(met),
        );
    }
}

/// A chain over a fresh region, an interner, and the lexical variable `Elt` under `Any`.
struct Fixture<'r> {
    region: &'r Bump,
    types: TypeChain<'r, crate::types::tiers::BumpHalf<'r>>,
    symbols: SymbolInterner,
}

impl<'r> Fixture<'r> {
    fn new(region: &'r Bump) -> Self {
        Fixture {
            region,
            types: TypeChain::new(
                &SEED,
                crate::types::tiers::Agent::in_region(region),
                crate::types::tiers::BumpHalf::new(region),
            ),
            symbols: SymbolInterner::new(),
        }
    }

    fn name(&self, text: &str) -> TypeSymbol {
        TypeSymbol::declared(text, &self.symbols).expect("a Type token")
    }

    fn field(&self, text: &str) -> BinderSymbol {
        BinderSymbol::declared(text, &self.symbols).expect("a bindable token")
    }

    fn lexical(&self) -> Handle {
        self.types.lexical(0, self.name("Elt"), KType::ANY).raw()
    }

    fn doubled(&self, x: Handle, levels: usize) -> Handle {
        doubled(&self.types, &self.symbols, x, levels)
    }

    /// `kt` read from above with `Elt` at `Number`.
    fn read(&self, kt: Handle) -> Handle {
        read_through(&self.types, self.region, kt, Side::Above, &mut |_, node| {
            matches!(node, TypeNode::Lexical { .. }).then(|| Interval::point(KType::NUMBER.raw()))
        })
    }
}

/// What `count` grew by while `run` ran at each of 4, 8 and 12 levels.
fn counted(count: &'static LocalKey<Cell<usize>>, run: impl Fn(usize)) -> [usize; 3] {
    [4, 8, 12].map(|levels| {
        let before = count.with(Cell::get);
        run(levels);
        count.with(Cell::get) - before
    })
}

fn assert_flat(what: &str, [at4, at8, at12]: [usize; 3]) {
    assert!(
        at4 == at8 && at8 == at12,
        "{what} grow with the levels: {at4} at 4, {at8} at 8, {at12} at 12"
    );
}

fn assert_linear(what: &str, [at4, at8, at12]: [usize; 3]) {
    let (first, second) = (at8 - at4, at12 - at8);
    assert!(
        second <= first + first / 8,
        "{what} grow faster than linearly: {at4} at 4, {at8} at 8, {at12} at 12"
    );
}

#[test]
fn a_read_through_beside_a_closed_dag_skips_it() {
    let region = Bump::new();
    let fixture = Fixture::new(&region);
    let beside = |levels| {
        let big = fixture.doubled(KType::NUMBER.raw(), levels);
        let fields = [
            (fixture.field("big"), big),
            (fixture.field("c"), fixture.lexical()),
        ];
        fixture.types.record(fixture.region, &fields)
    };
    assert_flat(
        "nodes read through",
        counted(&REBUILT, |levels| {
            fixture.read(beside(levels));
        }),
    );
    assert_flat(
        "nodes erased",
        counted(&REBUILT, |levels| {
            erase_rigid(
                &fixture.types,
                fixture.region,
                fixture.types.enter(beside(levels)),
            );
        }),
    );
}

#[test]
fn a_rebuild_over_a_dag_holding_a_variable_rebuilds_each_node_once() {
    let region = Bump::new();
    let fixture = Fixture::new(&region);
    assert_linear(
        "nodes read through",
        counted(&REBUILT, |levels| {
            fixture.read(fixture.doubled(fixture.lexical(), levels));
        }),
    );
}

/// Interning a scheme numbers its group over its positions, and a closed slot holds nothing to
/// number.
#[test]
fn a_scheme_beside_a_closed_dag_numbers_without_entering_it() {
    let region = Bump::new();
    let fixture = Fixture::new(&region);
    let scheme = |levels| {
        let tee = fixture.types.quantified(0, KType::ANY).raw();
        let big = fixture.doubled(KType::NUMBER.raw(), levels);
        let params = [(fixture.field("x"), tee), (fixture.field("y"), big)];
        fixture.types.function_scheme_raw(
            fixture.region,
            &[fixture.name("Tee")],
            &[KType::ANY],
            &params,
            tee,
        );
    };
    assert_flat("nodes visited", counted(&VISITED, scheme));
    assert_flat("nodes rebuilt", counted(&REBUILT, scheme));
}

/// `SIG FOR ALL #[Elem] = #[(VAL zero :Elem)] WITH {Elem = …}`, nested: each pin is read from both
/// sides, once per call, not once per path down the pins above it.
#[test]
fn a_read_through_nested_applications_reads_each_pin_once_per_side() {
    let region = Bump::new();
    let fixture = Fixture::new(&region);
    let (types, elem) = (&fixture.types, fixture.name("Elem"));
    let mut draft = SchemaDraft::new(fixture.region);
    draft.origin = SigOrigin::Declared;
    let parameter = types.head_parameter(elem, KType::ANY);
    draft.insert_parameter(elem, parameter);
    let zero = ValueSymbol::declared("zero", &fixture.symbols).expect("a value token");
    draft.insert_value_slot(zero, parameter);
    let holder = types.signature(fixture.region, draft);
    let nested = |levels| {
        (0..levels).fold(fixture.lexical(), |pin, _| {
            types.signature_apply(fixture.region, holder, &[(BinderSymbol::Type(elem), pin)])
        })
    };
    assert_linear(
        "nodes read through",
        counted(&REBUILT, |levels| {
            fixture.read(nested(levels));
        }),
    );
}

#[test]
fn a_meet_of_two_dags_meets_each_pair_once() {
    let region = Bump::new();
    let fixture = Fixture::new(&region);
    let one = |field| {
        let fields = [(fixture.field(field), KType::NUMBER.raw())];
        fixture.types.record(fixture.region, &fields)
    };
    let (p, q) = (one("p"), one("q"));
    assert_linear(
        "pairs met",
        counted(&MET, |levels| {
            meet_through_variables(
                &fixture.types,
                fixture.region,
                fixture.doubled(p, levels),
                fixture.doubled(q, levels),
            );
        }),
    );
}

/// A probe with no flag to stop on enters each shared node once.
#[test]
fn an_unpinned_signature_probe_enters_each_shared_node_once() {
    let region = Bump::new();
    let fixture = Fixture::new(&region);
    assert_linear(
        "nodes visited",
        counted(&VISITED, |levels| {
            let dag = fixture.doubled(KType::NUMBER.raw(), levels);
            let declared = fixture.types.declared(dag);
            fixture
                .types
                .yields_unpinned_signature(fixture.region, declared);
        }),
    );
}

/// A message writes each part a type repeats once: over a record, a signature and a union whose
/// parts double per level, the nodes the labelling writer enters and the bytes it writes grow
/// linearly in the levels.
#[test]
fn a_labelled_rendering_of_a_dag_writes_each_part_once() {
    let region = Bump::new();
    let fixture = Fixture::new(&region);
    let types = &fixture.types;
    let record = |levels| fixture.doubled(KType::NUMBER.raw(), levels);
    let signature = |levels| {
        (0..levels).fold(KType::NUMBER.raw(), |inner, _| {
            let mut draft = SchemaDraft::new(fixture.region);
            draft.origin = SigOrigin::Declared;
            for name in ["go", "run"] {
                let name = ValueSymbol::declared(name, &fixture.symbols).expect("a value token");
                draft.insert_value_slot(name, wrap::<Parametric>(inner));
            }
            types.signature(fixture.region, draft).raw()
        })
    };
    let union = |levels| {
        (0..levels).fold(KType::NUMBER.raw(), |inner, _| {
            let a = types.record(fixture.region, &[(fixture.field("a"), inner)]);
            let fields = [
                (fixture.field("b"), inner),
                (fixture.field("c"), KType::NUMBER.raw()),
            ];
            let b = types.record(fixture.region, &fields);
            types.union_of(fixture.region, &[a, b])
        })
    };
    let dags: [(&str, &dyn Fn(usize) -> Handle); 3] = [
        ("record", &record),
        ("signature", &signature),
        ("union", &union),
    ];
    for (what, dag) in dags {
        let rendered = |levels| display_handle(dag(levels), types, &fixture.symbols).to_string();
        assert_linear(
            &format!("bytes a {what} DAG's rendering writes"),
            [4, 8, 12].map(|levels| rendered(levels).len()),
        );
        assert_linear(
            &format!("nodes a {what} DAG's rendering enters"),
            counted(&RENDERED, |levels| {
                rendered(levels);
            }),
        );
    }
}
