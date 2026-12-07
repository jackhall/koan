//! A module member born through the tie: what its node holds, in what order, and what refuses it.

use std::ptr;

use crate::scope::{ShapeKind, Slot};
use crate::symbols::BinderSymbol;
use crate::type_lattice::{KType, TypeNode};
use crate::values::{Incomparable, Knotted as _, Resolved, Value};

use crate::knot::module::layout;
use crate::knot::tests::{Fixture, bound, callable, declared, pin, with_fixture};
use crate::knot::{KActivation, Knotted, tie};
use crate::scope::Untieable;

/// The module bound under `name`, and its node.
fn module<'graph, 'cell>(
    fixture: &Fixture<'_, 'graph>,
    activation: &KActivation<'graph, 'cell>,
    name: &str,
) -> Knotted<'graph, 'cell> {
    bound(fixture, activation, name)
        .as_module()
        .unwrap_or_else(|| panic!("`{name}` is bound to a module"))
}

#[test]
fn a_module_node_holds_its_signature_and_its_members_in_layout_order() {
    let source = "\
MODULE m = ((LET zero = 0) (LET name = \"m\") (NEWTYPE Dist = Number))
LET outside = 1";
    with_fixture(|fixture| {
        let lines = fixture.parse(source);
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &[]);
            let m = module(fixture, activation, "m");
            assert!(matches!(m.resolve(), Resolved::Module));
            assert_eq!(
                Value::Knotted(m).as_callable(),
                None,
                "a module is not callable"
            );
            assert_eq!(
                m.member().knot().len(),
                1,
                "every module is a one-node knot"
            );

            // The members are the body's slots in slot order: value names first, then type names,
            // each channel sorted by name.
            let node = m.module().expect("a module node");
            let body = fixture
                .shape_of(activation)
                .births(
                    fixture
                        .shape_of(activation)
                        .slot(fixture.name("m"))
                        .unwrap()
                        .0,
                )
                .expect("a module binder births its body");
            assert_eq!(body.kind(), ShapeKind::Module);
            assert_eq!(node.members().len(), body.slots());
            let names: Vec<BinderSymbol> = (0..body.slots())
                .map(|slot| body.slot_name(Slot(slot as u32)))
                .collect();
            let values: Vec<_> = names
                .iter()
                .filter_map(|name| match name {
                    BinderSymbol::Value(name) => Some(*name),
                    _ => None,
                })
                .collect();
            assert_eq!(values.len(), 2, "the two value names take the first slots");
            assert!(values.is_sorted(), "the value channel is sorted by name");
            assert!(
                matches!(names[2], BinderSymbol::Type(_)),
                "the type names take the slots after",
            );
            let member = |name: &str| {
                let (slot, _) = body.slot(fixture.name(name)).expect("a declared member");
                node.members()[slot.index()]
            };
            assert!(matches!(member("zero"), Value::Number(n) if n == 0.0));
            assert_eq!(member("name").as_str(), Some("m"));
            let Value::Type(dist) = member("Dist") else {
                panic!("a type member is a type value");
            };

            // The signature is the memo, and reports each member at the type its value carries.
            let TypeNode::Signature { schema, .. } =
                types.node(m.ktype().as_type().expect("a module's type is concrete"))
            else {
                panic!("a module's type is a Signature node");
            };
            assert!(schema.parameters.is_empty());
            assert_eq!(schema.value_slots.len(), 2);
            assert_eq!(schema.manifest_members.len(), 1);
            assert_eq!(schema.manifest_members[0].1, dist.handle().into());
            assert_eq!(
                crate::type_lattice::member(
                    schema.value_slots,
                    match fixture.name("zero") {
                        BinderSymbol::Value(name) => name,
                        _ => unreachable!("`zero` is a value name"),
                    }
                ),
                Some(KType::NUMBER.into()),
            );
        })
    });
}

#[test]
fn a_module_captures_an_outer_value_and_holds_a_module_of_its_own() {
    let source = "\
LET greeting = \"hi\"
MODULE outer = ((MODULE inner = (LET n = 1)) (LET f = (FN :{} -> Str = #(greeting))))";
    with_fixture(|fixture| {
        let lines = fixture.parse(source);
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &[]);
            let outer = module(fixture, activation, "outer");
            let node = outer.module().expect("a module node");
            let body = fixture
                .shape_of(activation)
                .births(
                    fixture
                        .shape_of(activation)
                        .slot(fixture.name("outer"))
                        .unwrap()
                        .0,
                )
                .expect("a module binder births its body");
            assert_eq!(
                body.captures().len(),
                1,
                "the body's function reads an outer name through the module",
            );
            let member = |name: &str| {
                let (slot, _) = body.slot(fixture.name(name)).expect("a declared member");
                node.members()[slot.index()]
            };
            assert!(member("f").as_callable().is_some());

            // A module bound in another module's body is a value slot at a Signature handle.
            let inner = member("inner").as_module().expect("a nested module");
            assert!(matches!(
                types.node(
                    inner
                        .ktype()
                        .as_type()
                        .expect("a module's type is concrete")
                ),
                TypeNode::Signature { .. }
            ));
            let TypeNode::Signature { schema, .. } = types.node(
                outer
                    .ktype()
                    .as_type()
                    .expect("a module's type is concrete"),
            ) else {
                panic!("a module's type is a Signature node");
            };
            assert_eq!(
                crate::type_lattice::member(
                    schema.value_slots,
                    match fixture.name("inner") {
                        BinderSymbol::Value(name) => name,
                        _ => unreachable!("`inner` is a value name"),
                    }
                ),
                Some(inner.ktype().into()),
            );
        })
    });
}

#[test]
fn a_group_binder_births_a_module_the_same_way() {
    let source = "GROUP g FOLD LEFT = ((LET step = 1) (OP #(@) OVER Number = #(left)))";
    with_fixture(|fixture| {
        let lines = fixture.parse(source);
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &[]);
            let g = module(fixture, activation, "g");
            // `step`, and the `OP`'s registration: a bare definition is a member too.
            assert_eq!(g.module().expect("a module node").members().len(), 2);
        })
    });
}

#[test]
fn a_module_whose_body_ties_a_knot_holds_each_member_callable() {
    let source = "\
MODULE m = ((LET f = (FN :{} -> :(FN :{} -> Any) = #(g))) (LET g = (FN :{} -> :(FN :{} -> Any) = #(f))))";
    with_fixture(|fixture| {
        let lines = fixture.parse(source);
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &[]);
            let m = module(fixture, activation, "m");
            let node = m.module().expect("a module node");
            assert_eq!(node.members().len(), 2);
            let members: Vec<Knotted<'_, '_>> = node
                .members()
                .iter()
                .map(|value| value.as_callable().expect("a callable member"))
                .collect();
            assert_eq!(
                members[0].member().knot().len(),
                2,
                "the body's two functions are one knot the module does not own",
            );
            assert!(!ptr::eq(members[0].node(), members[1].node()));
        })
    });
}

#[test]
fn two_modules_are_incomparable_and_render_as_their_signature() {
    let source = "MODULE m = (LET x = 1)\nMODULE n = (LET x = 1)";
    with_fixture(|fixture| {
        let lines = fixture.parse(source);
        let scratch = fixture.scratch();
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &[]);
            let (m, n) = (
                Value::Knotted(module(fixture, activation, "m")),
                Value::Knotted(module(fixture, activation, "n")),
            );
            assert_eq!(m.equals(&n, types, scratch), Err(Incomparable));
            assert_eq!(m.equals(&m, types, scratch), Err(Incomparable));
            let mut rendered = String::new();
            m.render(&mut rendered, types, fixture.symbols, scratch)
                .unwrap();
            assert_eq!(
                rendered,
                crate::type_lattice::display_name(m.ktype(), types, fixture.symbols).to_string(),
            );
        })
    });
}

#[test]
fn a_module_member_with_no_body_supplied_is_eager_at_its_bodys_site() {
    let source = "MODULE m = (LET x = 1)";
    with_fixture(|fixture| {
        let lines = fixture.parse(source);
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &["m"]);
            let shape = fixture.shape_of(activation);
            let (slot, _) = shape.slot(fixture.name("m")).unwrap();
            let refused = tie(
                context.writer(),
                &fixture.reading_of(activation),
                fixture.written(),
                shape.component_of(slot),
                crate::values::DepotRef::ROOT,
                types,
                fixture.scratch(),
                &mut |_, _| None,
            )
            .map(|_| ())
            .expect_err("no body was supplied");
            assert_eq!(
                refused,
                Untieable::Eager {
                    name: fixture.name("m"),
                    site: shape.birth_site(slot).expect("the body sits at a site"),
                },
            );
        })
    });
}

#[test]
fn a_type_member_is_read_back_through_the_declaration_door() {
    let source = "MODULE m = (NEWTYPE Dist = Number)\nNEWTYPE Outer = Str";
    with_fixture(|fixture| {
        let lines = fixture.parse(source);
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &[]);
            assert_eq!(declared(fixture, activation, "Outer"), {
                let TypeNode::SetMember { .. } = types.node(declared(fixture, activation, "Outer"))
                else {
                    panic!("a newtype is a set member");
                };
                declared(fixture, activation, "Outer")
            });
            let m = module(fixture, activation, "m");
            let Value::Type(dist) = m.module().expect("a module node").members()[0] else {
                panic!("a type member is a type value");
            };
            assert_ne!(
                dist.handle(),
                KType::NUMBER,
                "a newtype is its own identity"
            );
            let _ = callable;
        })
    });
}

#[test]
fn a_bare_definition_is_the_run_tail_and_a_keyworded_member_of_the_signature() {
    let source = "MODULE m = ((LET zero = 0) (EXPR #(TWICE x :Number) -> Number = #(x)))";
    with_fixture(|fixture| {
        let lines = fixture.parse(source);
        let scratch = fixture.scratch();
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &[]);
            let m = module(fixture, activation, "m");
            assert_eq!(m.module().expect("a module node").members().len(), 2);
            let [twice] = layout::registrations(Value::Knotted(m), types, scratch) else {
                panic!("one registration past the named members");
            };
            let shape = twice
                .as_callable()
                .and_then(Knotted::function)
                .and_then(|function| function.registered_shape())
                .expect("the function born for the registration");
            let TypeNode::Signature { schema, .. } =
                types.node(m.ktype().as_type().expect("a module's type is concrete"))
            else {
                panic!("a module's type is its self-signature");
            };
            assert_eq!(
                schema.keyworded,
                [shape.into()],
                "its keyworded channel holds the shape"
            );
            assert_eq!(
                schema.value_slots.len(),
                1,
                "a registration names no value slot"
            );
        })
    });
}
