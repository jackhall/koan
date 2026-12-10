//! A construction through a family inside a knot: a nested one built through the checked door, a
//! tagged node whose memo is derived from its payload, the cycle such nodes alone make, the
//! refusals the construction rule gives, and the `hides` bit of a restamp across applications.

use crate::type_lattice::{KType, TypeNode};
use crate::values::{Chain, Circular, ConstructionRefused, Knotted as _, Link, Tagged, Value};

use super::birth::tie_of;
use super::{Fixture, bound, callable, circular, declared, pin, with_fixture};
use crate::scope::Untieable;

/// `family` applied at `Type = argument`.
fn boxed_at(
    fixture: &Fixture<'_, '_>,
    types: &Chain<'_, '_, '_, '_>,
    family: KType,
    argument: KType,
) -> KType {
    types.constructor_apply(
        fixture.scratch(),
        family,
        &[(fixture.name("Type"), argument)],
    )
}

#[test]
fn a_nested_family_construction_takes_its_solved_application() {
    with_fixture(|fixture| {
        let lines = fixture.parse(
            "NEWTYPE (Type -> Boxed)\nLET a = [(Boxed 7) f]\nLET f = (FN :{} -> :(LIST OF :((Boxed {Type = Number}) | (FN :{} -> Any))) = #(a))",
        );
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &[]);
            let boxed = declared(fixture, activation, "Boxed");
            let (_, Circular::List(list)) = circular(bound(fixture, activation, "a")) else {
                panic!("`a` is a list node");
            };
            let Link::Value(Value::Tagged(tagged)) = list.link(0) else {
                panic!("the construction is an ordinary tagged value");
            };
            assert_eq!(
                tagged.ktype(),
                boxed_at(fixture, types, boxed, KType::NUMBER)
            );
        });
    });
}

#[test]
fn a_family_node_derives_its_type_from_its_payload() {
    with_fixture(|fixture| {
        let lines = fixture
            .parse("NEWTYPE (Type -> Boxed)\nLET a = (Boxed [f])\nLET f = (FN :{} -> :(Boxed {Type = :(LIST OF :(FN :{} -> Any))}) = #(a))");
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &[]);
            let boxed = declared(fixture, activation, "Boxed");
            let f = callable(fixture, activation, "f");
            let (_, Circular::Tagged(tagged)) = circular(bound(fixture, activation, "a")) else {
                panic!("`a` is a tagged node");
            };
            let listed = types.list(f.ktype().as_type().expect("`f` is unquantified"));
            assert_eq!(tagged.ktype(), boxed_at(fixture, types, boxed, listed));
        });
    });
}

#[test]
fn a_cycle_through_a_family_construction_alone_refuses() {
    with_fixture(|fixture| {
        let lines = fixture.parse("NEWTYPE (Type -> Boxed)\nLET a = (Boxed [a])");
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let writer = context.writer();
            let activation = fixture.run(writer, types, &lines, &["a"]);
            let Err(Untieable::TypeCycle { names }) =
                tie_of(fixture, writer, types, activation, "a")
            else {
                panic!("a family node holding itself has no finite type");
            };
            assert_eq!(names, [fixture.name("a")]);
        });
    });
}

#[test]
fn a_family_construction_the_rule_refuses_refuses_the_tie() {
    with_fixture(|fixture| {
        let lines = fixture.parse(
            "UNION (Elem -> Opt) = #{Some: :{value :Elem}, None: Null}\nLET SomeOf = :(Opt.Some)\n\
             LET a = (SomeOf {other = f})\nLET f = (FN :{} -> SomeOf = #(a))\n\
             NEWTYPE (Key Val -> Pair)\nLET c = (Pair [g])\nLET g = (FN :{} -> Pair = #(c))",
        );
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let writer = context.writer();
            let activation = fixture.run(writer, types, &lines, &["a", "f", "c", "g"]);
            let some = declared(fixture, activation, "SomeOf");
            assert!(matches!(
                tie_of(fixture, writer, types, activation, "a"),
                Err(Untieable::Construction {
                    refused: ConstructionRefused::Unsolved { family, .. },
                    ..
                }) if family == some
            ));
            let pair = declared(fixture, activation, "Pair");
            assert!(matches!(
                tie_of(fixture, writer, types, activation, "c"),
                Err(Untieable::Construction {
                    refused: ConstructionRefused::NotConstructible(head),
                    ..
                }) if head == pair
            ));
        });
    });
}

/// A restamp across applications of one family compares their arguments and never unfolds them,
/// so it ends over a family that applies itself, as the argument grows or not: the `hides` bit
/// stays clear, at a bare family too, and is set by a new argument exactly `Null` where a field
/// reads the parameter. Types alone decide the bit, so each value is held over `null`.
#[test]
fn a_restamp_across_applications_of_one_family_compares_their_arguments() {
    let lines = "\
UNION (Elem -> Chain) = #{End: Null, Link: :{next :(Elem -> Chain)}}
UNION (Elem -> Nest) = #{End: Null, Link: :{next :((LIST OF Elem) -> Nest)}}
UNION (Key Val -> Pair) = #{End: Null, Link: :{next :(Pair {Key = Key, Val = Val})}}
UNION (Elem -> Cell) = #{Full: :{value :Elem}, Empty: Null}
LET LinkNumber = :(Chain.Link {Elem = Number})
LET EndNumber = :(Chain.End {Elem = Number})
LET ChainNumber = :(Chain {Elem = Number})
LET NestLink = :(Nest.Link {Elem = Number})
LET NestNumber = :(Nest {Elem = Number})
LET PairLink = :(Pair.Link {Key = Number, Val = Str})
LET PairWide = :(Pair {Key = Number, Val = Str})
LET FullNumber = :(Cell.Full {Elem = Number})
LET CellNull = :(Cell {Elem = Null})";
    with_fixture(|fixture| {
        let lines = fixture.parse(lines);
        let scratch = fixture.scratch();
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let writer = context.writer();
            let activation = fixture.run(writer, types, &lines, &[]);
            let named = |name| declared(fixture, activation, name);
            // The variant application `name` reads, at `Never` throughout: what a construction
            // whose payload says nothing of a parameter carries.
            let never = |name| {
                let TypeNode::ConstructorApply {
                    constructor,
                    arguments,
                } = types.node(named(name))
                else {
                    panic!("`{name}` is a variant application");
                };
                let at: Vec<_> = (arguments.iter())
                    .map(|(name, _)| (name, KType::NEVER))
                    .collect();
                types.constructor_apply(scratch, constructor, &at)
            };
            let hides = |from, to| {
                let held =
                    Tagged::<crate::knot::Knotted<'_, '_>>::hold(writer, Value::Null, from, types);
                held.with_type(writer, to, types).weight().hides()
            };
            for (from, to, what) in [
                (
                    never("LinkNumber"),
                    named("ChainNumber"),
                    "a self-applying family",
                ),
                (never("LinkNumber"), named("LinkNumber"), "its own variant"),
                (
                    never("EndNumber"),
                    named("ChainNumber"),
                    "a variant naming no field",
                ),
                (never("NestLink"), named("NestNumber"), "a growing argument"),
                (never("PairLink"), named("PairWide"), "two parameters"),
                (named("LinkNumber"), named("Chain"), "the bare family"),
                (never("LinkNumber"), never("EndNumber"), "another head"),
            ] {
                assert!(!hides(from, to), "{what}");
            }
            assert!(
                hides(named("FullNumber"), named("CellNull")),
                "a parameter a field reads, newly `Null`"
            );
        })
    });
}
