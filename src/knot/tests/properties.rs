//! The law, over `scope`'s generated shape plans: a component of value binders that is cyclic or
//! births only callables ties exactly when the reads between its data members are acyclic, to one
//! knot whose closures follow its members' capture layouts and whose data nodes hold one link per
//! planned read — an edge for a fellow member, the enclosing word otherwise, an edge to a function
//! node past the members for a lambda capturing a fellow member, an edge to a code node past the
//! members, binding as its code captures, for a quote whose `$` name names a fellow member, and
//! `null` for any other part the caller evaluates — and is refused otherwise, by its load or by a
//! tie naming data members; an annotated data member is born at its annotation; a copy of every
//! knot is the same knot rebuilt.
//!
//! The plans render a data binder of a cyclic component as a lone quote, a code member binding as
//! its code captures, or as a list literal: its deferred reads as name tokens, a quote as a quote
//! item, and a lambda or a call over its eager reads as parenthesized items. The law reads the planned reads back from that rendering through the
//! shape's mentions. The plans write registrations, each its own component, and quote values, whose
//! code runs only under an `EVAL` the law does not reach.

use std::ptr;

use proptest::prelude::*;

use crate::memory::{CellGraph, Edge, ReleaseAbsorption, Writer, resident};
use crate::parse::ExpressionPart;
use crate::scope::{
    BodyShape, CaptureSlot, CaptureSource, CodeSyntax, Component, Coordinate, ShapeKind, Slot,
    Target,
};
use crate::symbols::BinderSymbol;
use crate::type_lattice::KType;
use crate::values::{Chain, Circular, Knotted as _, Link, TypeValue, Value};

use super::super::{KActivation, KValue, KValueFamily, Knotted, Supplied, tie};
use super::{Fixture, Parsed, TestGraph, copy, with_fixture};
use crate::scope::Untieable;
use crate::scope::tests::plan;

/// Whether two words are the same binding: bit-identical scalars, one type, one knot node.
fn same<'graph>(left: KValue<'graph, '_>, right: KValue<'graph, '_>) -> bool {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => left.to_bits() == right.to_bits(),
        (Value::Null, Value::Null) => true,
        (Value::Type(left), Value::Type(right)) => left.handle() == right.handle(),
        (Value::Knotted(left), Value::Knotted(right)) => ptr::eq(left.node(), right.node()),
        (left, right) => {
            panic!(
                "a planned binding is a number, null, a type or a knot member: {left:?}, {right:?}"
            )
        }
    }
}

/// Whether `copied` is `original` rebuilt: the same scalars and types, and a knot member that is
/// the same node of a knot of the same size — a function of the same body, code of the same
/// written syntax.
fn rebuilt<'graph>(original: KValue<'graph, '_>, copied: KValue<'graph, '_>) -> bool {
    match (original, copied) {
        (Value::Knotted(original), Value::Knotted(copied)) => {
            let bodies = match (original.function(), copied.function()) {
                (Some(original), Some(copied)) => ptr::eq(original.body(), copied.body()),
                (None, None) => true,
                _ => false,
            };
            let syntax = match (original.code(), copied.code()) {
                (Some(original), Some(copied)) => original
                    .body()
                    .zip(copied.body())
                    .is_some_and(|(original, copied)| ptr::eq(original, copied)),
                (None, None) => true,
                _ => false,
            };
            bodies
                && syntax
                && original.member().index() == copied.member().index()
                && original.member().knot().len() == copied.member().knot().len()
        }
        (original, copied) => same(original, copied),
    }
}

/// The value a runner binds a slot the tie does not: a fresh number, a type for a type name, or
/// `null` for a registration.
fn synthetic<'graph, 'cell>(
    writer: Writer<'cell, '_>,
    types: &Chain<'cell, 'cell, '_, '_>,
    name: BinderSymbol,
    next: &mut f64,
) -> KValue<'graph, 'cell> {
    match name {
        BinderSymbol::Type(_) => Value::Type(TypeValue::new(writer, KType::ANY, types)),
        BinderSymbol::Value(_) => {
            *next += 1.0;
            Value::Number(*next)
        }
        // No planned read reaches a registration outside a quote's code.
        BinderSymbol::Registration(_) => Value::Null,
        BinderSymbol::Key(_) => unreachable!("no binder declares a key"),
    }
}

/// The code shape of the quote that is `slot`'s whole right-hand side, if it is one.
fn code_member<'graph>(shape: &BodyShape<'graph>, slot: Slot) -> Option<&'graph BodyShape<'graph>> {
    let part = shape.rhs(slot)?;
    let ExpressionPart::QuotedExpression(_) = part else {
        return None;
    };
    shape.nested(shape.site(part))
}

/// One planned item of a data member's list literal.
enum Item<'graph> {
    /// A read of fellow member `index`: an edge to it.
    Fellow(u32),
    /// Any other read: the enclosing word.
    Read(Coordinate),
    /// A lambda capturing a fellow member: an edge to a function node running `body`.
    Function(&'graph BodyShape<'graph>),
    /// A quote whose `$` name names a fellow member: an edge to a code node over `code`.
    Code(&'graph BodyShape<'graph>),
    /// Any other parenthesized item: what the caller evaluates, `null` here.
    Evaluated,
}

/// The planned items of the data member at `slot`, one per item of its list literal.
fn planned_items<'graph>(
    shape: &BodyShape<'graph>,
    component: &Component<'_>,
    slot: Slot,
) -> Vec<Item<'graph>> {
    let Some(ExpressionPart::ListLiteral(items)) = shape.rhs(slot) else {
        panic!("a data binder of a tied component renders as a list literal");
    };
    let fellow = |body: &BodyShape<'_>| {
        (body.captures().iter())
            .any(|capture| matches!(capture.source, CaptureSource::Member { .. }))
    };
    items
        .iter()
        .map(|item| item.part())
        .map(|item| match item {
            ExpressionPart::Identifier(_) | ExpressionPart::Type(_) => {
                let mention = shape
                    .mention(shape.site(item))
                    .expect("a name item is a read");
                match mention.coordinate {
                    Coordinate::Activation {
                        hops: 0,
                        target: Target::Local(bound),
                    } if component.members.contains(&bound) => {
                        Item::Fellow(component.members.binary_search(&bound).unwrap() as u32)
                    }
                    coordinate => Item::Read(coordinate),
                }
            }
            ExpressionPart::Expression(node) => (shape.site_of_body(node))
                .and_then(|site| shape.nested(site))
                .filter(|body| body.kind() == ShapeKind::Callable && fellow(body))
                .map_or(Item::Evaluated, Item::Function),
            ExpressionPart::QuotedExpression(_) => (shape.nested(shape.site(item)))
                .filter(|code| code.kind() == ShapeKind::Code && fellow(code))
                .map_or(Item::Evaluated, Item::Code),
            other => {
                panic!("a planned list item is a name, a quote or a parenthesized node: {other:?}")
            }
        })
        .collect()
}

/// Whether `function`'s closure follows `body`'s capture layout: an edge for each fellow member,
/// the word `activation` reads for any other builder capture, then the load's type captures.
fn follows_layout<'graph, 'cell>(
    fixture: &Fixture<'_, 'graph>,
    function: &crate::knot::Function<'graph, 'cell, Knotted<'graph, 'cell>>,
    body: &BodyShape<'graph>,
    activation: &KActivation<'graph, 'cell>,
) {
    assert_eq!(function.body().segment, body.segment());
    assert_eq!(
        function.closure().len(),
        fixture.facts().capture_count(body)
    );
    for (at, spec) in body.captures().iter().enumerate() {
        match (spec.source, function.closure().get(CaptureSlot(at as u32))) {
            (CaptureSource::Member { index, .. }, Link::Edge(edge)) => {
                assert_eq!(edge.index(), index)
            }
            (CaptureSource::Read(coordinate), Link::Value(value)) => {
                let enclosing = activation.read(coordinate);
                assert!(same(value, enclosing), "a capture is the enclosing word");
            }
            (source, _) => {
                panic!("a closure binding does not follow its source {source:?}")
            }
        }
    }
}

/// Whether `code`'s bindings follow `body`'s captures, sorted by scope, then name: an edge for each
/// fellow member, and the word `activation` reads for any other `$` name or `$(…)` registration.
fn binds_as_captured<'graph, 'cell>(
    code: &crate::knot::Code<'graph, 'cell>,
    body: &BodyShape<'graph>,
    activation: &KActivation<'graph, 'cell>,
) {
    let Some(CodeSyntax::Written { segment, .. }) = code.flat() else {
        panic!("a tied quote's code is written syntax");
    };
    assert_eq!(segment, body.segment());
    let mut captures: Vec<_> = (body.captures().iter())
        .filter(|capture| {
            matches!(
                capture.source,
                CaptureSource::Member { .. } | CaptureSource::Read(_)
            )
        })
        .collect();
    captures.sort_by_key(|capture| (capture.scope(), capture.name));
    assert_eq!(code.bound().len(), captures.len());
    for (binding, capture) in code.bound().iter().zip(captures) {
        assert_eq!(binding.key(), (capture.scope(), capture.name));
        match (capture.source, binding.link) {
            (CaptureSource::Member { index, .. }, Link::Edge(edge)) => {
                assert_eq!(edge.index(), index)
            }
            (CaptureSource::Read(coordinate), Link::Value(value)) => {
                let enclosing = activation.read(coordinate);
                assert!(
                    same(value, enclosing),
                    "a `$` binding is the enclosing word"
                );
            }
            (source, _) => panic!("a code binding does not follow its source {source:?}"),
        }
    }
}

/// Every link `member` holds: a function's closure bindings, a code node's bindings, or a planned
/// data node's cells.
fn links<'graph, 'cell>(
    member: Knotted<'graph, 'cell>,
) -> Vec<Link<'cell, Knotted<'graph, 'cell>>> {
    if let Some(code) = member.code() {
        return code.bound().iter().map(|binding| binding.link).collect();
    }
    match member.function() {
        Some(function) => (0..function.closure().len())
            .map(|at| function.closure().get(CaptureSlot(at as u32)))
            .collect(),
        None => match Value::Knotted(member).as_circular() {
            Some((_, Circular::List(list))) => list.links().collect(),
            _ => panic!("a planned data node is a list"),
        },
    }
}

/// Whether the reads among `data` members, `reads[i]` the members member `i` reads, hold a cycle.
fn cyclic(data: &[usize], reads: &[Vec<usize>]) -> bool {
    let mut left: Vec<usize> = data.to_vec();
    loop {
        let before = left.len();
        let remaining = left.clone();
        left.retain(|member| reads[*member].iter().any(|read| remaining.contains(read)));
        if left.is_empty() {
            return false;
        }
        if left.len() == before {
            return true;
        }
    }
}

/// Bring every binding of `activation` into being, component by component, checking each tie
/// against its members' capture layouts and planned reads; then activate every nested shape a call
/// or an arm would, and do the same there. Every tied member is pushed onto `tied`.
fn run<'graph, 'cell>(
    fixture: &Fixture<'_, 'graph>,
    writer: Writer<'cell, '_>,
    types: &Chain<'cell, 'cell, '_, '_>,
    activation: &'cell KActivation<'graph, 'cell>,
    next: &mut f64,
    tied: &mut Vec<Knotted<'graph, 'cell>>,
) {
    let shape = fixture.shape_of(activation);
    let mut born: Vec<(Slot, Knotted<'graph, 'cell>)> = Vec::new();
    // The nodes past a knot's members: lambdas and quotes a data member holds.
    let mut anonymous_born: Vec<Knotted<'graph, 'cell>> = Vec::new();
    for component in super::in_unit_order(shape) {
        let values = component
            .members
            .iter()
            .all(|slot| matches!(shape.slot_name(*slot), BinderSymbol::Value(_)));
        let births = component
            .members
            .iter()
            .filter(|slot| shape.births(**slot).is_some())
            .count();
        let synthesize = |next: &mut f64| {
            for slot in component.members {
                let value = synthetic(writer, types, shape.slot_name(*slot), next);
                activation.bind(*slot, value).expect("a fresh slot binds");
            }
        };
        if !values || !(component.cyclic || births == component.members.len()) {
            synthesize(next);
            continue;
        }
        let outcome = tie(
            writer,
            &fixture.reading_of(activation),
            fixture.written(),
            component,
            crate::values::DepotRef::ROOT,
            types,
            fixture.scratch(),
            &mut |_, _| Some(Supplied::Value(Value::Null)),
        );
        // A code member, as a function member, is typed by its own syntax and reads no fellow's type.
        let data: Vec<usize> = (0..component.members.len())
            .filter(|index| {
                let slot = component.members[*index];
                shape.births(slot).is_none() && code_member(shape, slot).is_none()
            })
            .collect();
        let reads: Vec<Vec<usize>> = component
            .members
            .iter()
            .map(|slot| {
                match shape.births(*slot).is_some() || code_member(shape, *slot).is_some() {
                    true => Vec::new(),
                    false => planned_items(shape, component, *slot)
                        .into_iter()
                        .filter_map(|item| match item {
                            Item::Fellow(index) => Some(index as usize),
                            _ => None,
                        })
                        .collect(),
                }
            })
            .collect();
        if cyclic(&data, &reads) {
            let Err(Untieable::TypeCycle { names }) = outcome else {
                panic!(
                    "a cycle of data members refuses the tie, got {:?}",
                    outcome.map(|_| ())
                );
            };
            assert!(!names.is_empty());
            for name in names {
                assert!(
                    data.iter()
                        .any(|index| shape.slot_name(component.members[*index]) == *name),
                    "a type cycle names data members"
                );
            }
            synthesize(next);
            continue;
        }
        let knot = (outcome.expect("a component whose data members read acyclically ties")).knot;
        let anonymous = data
            .iter()
            .flat_map(|index| planned_items(shape, component, component.members[*index]))
            .filter(|item| matches!(item, Item::Function(_) | Item::Code(_)))
            .count();
        assert_eq!(knot.len() as usize, component.members.len() + anonymous);
        // Each lambda or quote item's node, in the walk's order: member order, then item order.
        let mut next_anonymous = component.members.len();
        for index in component.members.len()..knot.len() as usize {
            anonymous_born.push(Knotted::of(knot, index));
        }
        for (index, slot) in component.members.iter().enumerate() {
            let member = Knotted::of(knot, index);
            born.push((*slot, member));
            tied.push(member);
            if let Some(code) = code_member(shape, *slot) {
                let bound = member
                    .code()
                    .expect("a lone quote reading a fellow is a code member");
                binds_as_captured(bound, code, activation);
                continue;
            }
            let Some(body) = shape.births(*slot) else {
                if shape.annotation(*slot).is_some() {
                    assert_eq!(
                        member.ktype(),
                        types.list(KType::ANY).into(),
                        "an annotated data member is born at its annotation"
                    );
                }
                let (_, Circular::List(list)) = Value::Knotted(member)
                    .as_circular()
                    .expect("a data member is a data node")
                else {
                    panic!("a planned data member is a list node");
                };
                let items = planned_items(shape, component, *slot);
                assert_eq!(list.len(), items.len());
                for (cell, item) in list.links().zip(items) {
                    match (item, cell) {
                        (Item::Fellow(index), Link::Edge(edge)) => assert_eq!(edge.index(), index),
                        (Item::Read(coordinate), Link::Value(value)) => {
                            let enclosing = activation.read(coordinate);
                            assert!(same(value, enclosing), "a read cell is the enclosing word");
                        }
                        (Item::Function(body), Link::Edge(edge)) => {
                            assert_eq!(edge.index() as usize, next_anonymous);
                            next_anonymous += 1;
                            let node = member.sibling(edge);
                            let function =
                                node.function().expect("a lambda item is a function node");
                            follows_layout(fixture, function, body, activation);
                        }
                        (Item::Code(code), Link::Edge(edge)) => {
                            assert_eq!(edge.index() as usize, next_anonymous);
                            next_anonymous += 1;
                            let node = member.sibling(edge);
                            let bound = node.code().expect("a quote item is a code node");
                            binds_as_captured(bound, code, activation);
                        }
                        (Item::Evaluated, Link::Value(Value::Null)) => {}
                        (_, _) => panic!("a data cell does not follow its planned item"),
                    }
                }
                continue;
            };
            let function = member.function().expect("a birth is a function node");
            follows_layout(fixture, function, body, activation);
        }
        for (slot, member) in &born[born.len() - component.members.len()..] {
            activation
                .bind(*slot, Value::Knotted(*member))
                .expect("a fresh slot binds");
        }
    }

    for (_, nested) in shape.nested_shapes() {
        let nested_activation = match nested.kind() {
            ShapeKind::Block => KActivation::of_block(writer, nested, &fixture.facts(), activation),
            ShapeKind::Callable => {
                let Some(callable) = born
                    .iter()
                    .map(|(_, member)| member)
                    .chain(&anonymous_born)
                    .find(|member| {
                        member
                            .function()
                            .is_some_and(|function| function.body().segment == nested.segment())
                    })
                else {
                    // A function value no tie births: the door's.
                    continue;
                };
                let function = callable.function().expect("a function");
                KActivation::of_callable(
                    writer,
                    nested,
                    &fixture.facts(),
                    *callable,
                    function.closure(),
                    activation.builtins(),
                )
            }
            // A quote's code runs only under an `EVAL`.
            ShapeKind::Code => continue,
            ShapeKind::Program | ShapeKind::Module => panic!("a plan nests no such shape"),
        };
        run(
            fixture,
            writer,
            types,
            resident(writer, nested_activation),
            next,
            tied,
        );
    }
}

/// `source` with every other data binder of a list literal annotated `:(LIST OF Any)`, so a
/// tied component holds annotated data members beside bare ones.
fn annotated(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    let mut annotate = false;
    while let Some(at) = rest.find("LET ") {
        let (before, after) = rest.split_at(at + "LET ".len());
        out.push_str(before);
        let name_end = after
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .unwrap_or(after.len());
        let (name, tail) = after.split_at(name_end);
        out.push_str(name);
        if tail.starts_with(" = [") {
            if annotate {
                out.push_str(" :(LIST OF Any)");
            }
            annotate = !annotate;
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// Run `lines`, the program `source` shaped, checking every tie ([`run`]), then cross every knot it
/// tied under a copy and check each is the same knot rebuilt.
fn ties_and_copies<'graph>(fixture: &Fixture<'_, 'graph>, lines: &Parsed<'graph>, source: &str) {
    let mut graph: TestGraph<'_> = CellGraph::new(2, copy);
    let home = graph.create(None).unwrap();
    let dest = graph.create(None).unwrap();
    graph
        .enter(home, |context| {
            let types = &fixture.tiers.of(context);
            let writer = context.writer();
            let activation = resident(
                writer,
                KActivation::of_program(writer, lines.shape, &fixture.facts(), fixture.builtins()),
            );
            let mut tied = Vec::new();
            run(fixture, writer, types, activation, &mut 0.0, &mut tied);

            for original in tied {
                let carrier = context.lift::<KValueFamily>(Value::Knotted(original));
                let crossed = fixture.tiers.cross(context, dest, &carrier).unwrap();
                let Value::Knotted(copied) = context.read(&crossed).value() else {
                    panic!("a knot member crosses as a knot member");
                };
                assert!(!ptr::eq(copied.node(), original.node()), "`{source}`");
                assert!(rebuilt(Value::Knotted(original), Value::Knotted(copied)));
                assert_eq!(copied.weight(), original.weight());
                for node in 0..original.member().knot().len() {
                    let edge = |callable: Knotted<'_, '_>| {
                        callable
                            .member()
                            .knot()
                            .members()
                            .nth(node as usize)
                            .unwrap()
                            .index()
                    };
                    let (before, after): (Edge, Edge) = (edge(original), edge(copied));
                    let (before, after) = (original.sibling(before), copied.sibling(after));
                    assert_eq!(before.ktype(), after.ktype());
                    let (before, after) = (links(before), links(after));
                    assert_eq!(before.len(), after.len());
                    for (before, after) in before.into_iter().zip(after) {
                        match (before, after) {
                            (Link::Edge(before), Link::Edge(after)) => assert_eq!(before, after),
                            (Link::Value(before), Link::Value(after)) => {
                                assert!(rebuilt(before, after), "`{source}`")
                            }
                            _ => panic!("a copy keeps each link's kind"),
                        }
                    }
                }
            }
        })
        .unwrap();
    graph.release(dest, ReleaseAbsorption::IntoHolder).unwrap();
    graph.release(home, ReleaseAbsorption::IntoHolder).unwrap();
}

proptest! {
    #![proptest_config(ProptestConfig { cases: crate::tests::case_share(1, 1), ..ProptestConfig::default() })]

    /// Every component of a planned program — and of every body and arm inside it — that is cyclic
    /// or births only callables ties when its data members read one another acyclically, each
    /// closure following its body's capture layout, each code node's bindings its code's captures
    /// and each data node its planned reads; every tied knot crosses under a copy as the same knot
    /// rebuilt, each edge verbatim and each held value the original's.
    ///
    /// A plan whose data members read in a cycle is refused by its load, or where the load leaves
    /// it by the tie, with a type cycle of data members. The same plan holds the law with those
    /// reads made through lambdas, which leave each component whole.
    #[test]
    fn a_planned_component_ties_to_its_capture_layout_and_copies_whole(choices in plan::choices()) {
        let planned = annotated(&plan::program_source(&choices));
        let finite = annotated(&plan::finite_source(&choices));
        with_fixture(|fixture| {
            let lines = fixture.parse(&finite);
            ties_and_copies(fixture, &lines, &finite);
        });
        if planned != finite {
            with_fixture(|fixture| match fixture.parsed(&planned) {
                Ok(lines) => ties_and_copies(fixture, &lines, &planned),
                Err(refused) => assert!(
                    refused.ends_with(
                        "holds itself with no newtype between, so its value has no finite type"
                    ),
                    "`{planned}`: {refused}"
                ),
            });
        }
    }
}
