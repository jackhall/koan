//! Values and types that share their parts: `{a = r, b = r}` over `{a = q, b = q}` has one part per
//! level and twice the paths. Each walk here answers what a walk down every path does, takes steps
//! by the parts and not the paths, and lays a copy that shares as its source does.

use proptest::prelude::*;

use crate::memory::Writer;
use crate::symbols::BinderSymbol;
use crate::type_lattice::{KType, TypeNode};
use crate::values::fill::hides_more;
use crate::values::hiding::{narrowed, unhidden};
use crate::values::surface::taken_at;
use crate::values::{Chain, Circular, Key, WALK_STEPS, may_hold_record};

use super::{
    Dict, Fixture, Holding, Link, List, Node, Record, Tagged, Value, pin, tie, with_fixture,
};

/// One drawn step: its kind, and the two steps before it that it is built over, each read modulo
/// how many there are, so a later step shares what an earlier one holds.
type Step = (u8, usize, usize);

fn steps(kinds: u8) -> impl Strategy<Value = Vec<Step>> {
    prop::collection::vec((0..kinds, any::<usize>(), any::<usize>()), 1..8)
}

/// How many steps `walk` takes.
fn walked(walk: impl FnOnce()) -> usize {
    WALK_STEPS.with(|steps| steps.set(0));
    walk();
    WALK_STEPS.with(std::cell::Cell::get)
}

/// `counts`, at 4, 8 and 12 levels, grow linearly.
fn assert_linear(what: &str, [at4, at8, at12]: [usize; 3]) {
    let (first, second) = (at8.saturating_sub(at4), at12.saturating_sub(at8));
    assert!(
        second <= first + first / 8,
        "{what} grow faster than linearly: {at4} at 4, {at8} at 8, {at12} at 12"
    );
}

/// The field names, and the fixture's load chain, a drawn type or value is built by.
struct Names {
    x: BinderSymbol,
    y: BinderSymbol,
}

impl Names {
    fn of(fixture: &Fixture<'_, '_>) -> Names {
        let name = |text| BinderSymbol::declared(text, fixture.symbols).unwrap();
        Names {
            x: name("x"),
            y: name("y"),
        }
    }
}

/// The types `steps` builds, after `Number`, `Str` and `Null`.
fn types_of(fixture: &Fixture<'_, '_>, steps: &[Step]) -> Vec<KType> {
    let (types, scratch) = (fixture.types, fixture.scratch());
    let Names { x, y } = Names::of(fixture);
    let mut built = vec![KType::NUMBER, KType::STR, KType::NULL];
    for (kind, left, right) in steps {
        let (left, right) = (built[left % built.len()], built[right % built.len()]);
        built.push(match kind {
            0 | 1 => types.record(scratch, &[(x, left), (y, right)]),
            2 => types.record(scratch, &[(x, left)]),
            3 => types.list(left),
            4 => types.dict(KType::STR, left),
            _ => types.union_of(scratch, &[left, right]),
        });
    }
    built
}

/// `ktype`'s members, or itself where it is no union.
fn members(types: &Chain<'_, '_, '_, '_>, ktype: KType) -> Vec<KType> {
    match types.node(ktype) {
        TypeNode::Union { members } => members.iter().collect(),
        _ => vec![ktype],
    }
}

/// [`may_hold_record`] down every path.
fn holds_record(types: &Chain<'_, '_, '_, '_>, ktype: KType) -> bool {
    match types.node(ktype) {
        TypeNode::Record { .. } => true,
        TypeNode::List { element } => holds_record(types, element),
        TypeNode::Dict { value, .. } => holds_record(types, value),
        TypeNode::Union { members } => members.iter().any(|member| holds_record(types, member)),
        _ => false,
    }
}

/// [`hides_more`] down every path.
fn hides(types: &Chain<'_, '_, '_, '_>, from: KType, to: KType) -> bool {
    if from == to {
        return false;
    }
    let held = members(types, to);
    match types.node(from) {
        TypeNode::Union { members } => members.iter().any(|member| hides(types, member, to)),
        TypeNode::Record { fields } => held.iter().any(|member| {
            let TypeNode::Record { fields: held } = types.node(*member) else {
                return false;
            };
            fields
                .iter()
                .filter(|(_, own)| *own != KType::NULL)
                .any(|(name, own)| match held.get(name.symbol()) {
                    Some(held) if held != KType::NULL => hides(types, own, held),
                    _ => true,
                })
        }),
        TypeNode::List { element } => held.iter().any(|member| match types.node(*member) {
            TypeNode::List { element: held } => hides(types, element, held),
            _ => false,
        }),
        TypeNode::Dict { value, .. } => held.iter().any(|member| match types.node(*member) {
            TypeNode::Dict { value: held, .. } => hides(types, value, held),
            _ => false,
        }),
        _ => false,
    }
}

/// [`narrowed`] down every path.
fn narrows(fixture: &Fixture<'_, '_>, own: KType, view: KType) -> KType {
    let (types, scratch) = (fixture.types, fixture.scratch());
    if !hides(types, own, view) {
        return own;
    }
    match (types.node(own), types.node(view)) {
        (TypeNode::Union { members }, _) => {
            let each: Vec<KType> = (members.iter())
                .map(|member| narrows(fixture, member, taken_at(types, scratch, member, view)))
                .collect();
            types.union_of(scratch, &each)
        }
        (_, TypeNode::Union { .. }) => {
            let taken = taken_at(types, scratch, own, view);
            match types.node(taken) {
                TypeNode::Union { .. } => own,
                _ => narrows(fixture, own, taken),
            }
        }
        (TypeNode::Record { fields }, TypeNode::Record { fields: held }) => {
            let kept: Vec<_> = (fields.iter())
                .filter_map(|(name, own)| match held.get(name.symbol()) {
                    _ if own == KType::NULL => Some((name, own)),
                    None => None,
                    Some(held) if held == KType::NULL => None,
                    Some(held) => Some((name, narrows(fixture, own, held))),
                })
                .collect();
            types.record(scratch, &kept)
        }
        (TypeNode::List { element }, TypeNode::List { element: held }) => {
            types.list(narrows(fixture, element, held))
        }
        (TypeNode::Dict { key, value }, TypeNode::Dict { value: held, .. }) => {
            types.dict(key, narrows(fixture, value, held))
        }
        _ => own,
    }
}

/// `ktype` with fields of its records left out, as each record's two bits of `cuts` say, so a type
/// at two positions is cut two ways.
fn cut(
    fixture: &Fixture<'_, '_>,
    types: &Chain<'_, '_, '_, '_>,
    ktype: KType,
    cuts: &mut usize,
) -> KType {
    let scratch = fixture.scratch();
    let y = Names::of(fixture).y.symbol();
    match types.node(ktype) {
        TypeNode::Record { fields } => {
            let drawn = *cuts % 4;
            *cuts = cuts.rotate_right(2);
            let mut kept = Vec::new();
            for (name, field) in fields.iter() {
                // One drawing in four keeps both fields, one drops `x`, and two drop `y`.
                let dropped = match name.symbol() == y {
                    true => drawn >= 2,
                    false => drawn == 1,
                };
                if !dropped {
                    kept.push((name, cut(fixture, types, field, cuts)));
                }
            }
            types.record(scratch, &kept)
        }
        TypeNode::List { element } => types.list(cut(fixture, types, element, cuts)),
        TypeNode::Dict { key, value } => types.dict(key, cut(fixture, types, value, cuts)),
        TypeNode::Union { members } => {
            let members: Vec<_> = (members.iter())
                .map(|member| cut(fixture, types, member, cuts))
                .collect();
            types.union_of(scratch, &members)
        }
        _ => ktype,
    }
}

/// What step `at` of `steps` builds over what `part` hands it for each step before it.
fn value_of<'cell>(
    fixture: &Fixture<'_, '_>,
    writer: Writer<'cell, '_>,
    types: &Chain<'_, 'cell, '_, '_>,
    steps: &[Step],
    at: usize,
    part: &mut dyn FnMut(usize) -> Value<'cell>,
) -> Value<'cell> {
    let scratch = fixture.scratch();
    let Names { x, y } = Names::of(fixture);
    let Some(at) = at.checked_sub(3) else {
        return [Value::Number(1.0), Value::Number(2.0), Value::Null][at];
    };
    let (kind, left, right) = steps[at];
    let mut cuts = right;
    let [left, right] = [left, right].map(|of| part(of % (at + 3)));
    let record = |fields: &[_]| Value::Record(Record::new(writer, fields, types, scratch));
    match kind {
        0 | 1 => record(&[(x, left), (y, right)]),
        2 => record(&[(x, left)]),
        // Two elements read at one type: a hidden field beside an element naming it is copied away.
        3 => Value::List(List::new(
            writer,
            [left, right, left].into_iter(),
            types,
            scratch,
        )),
        4 => {
            let entries = [(Key::str("j"), left), (Key::str("k"), right)];
            Value::Dict(Dict::new(writer, &entries, types, scratch))
        }
        5 => Value::Tagged(Tagged::hold(writer, left, KType::STR, types)),
        _ if matches!(left, Value::Record(_) | Value::List(_) | Value::Dict(_)) => {
            let shown = cut(fixture, types, left.concrete_ktype(), &mut cuts);
            left.retyped(writer, shown, types, scratch)
        }
        _ => left,
    }
}

/// Each list, dict, record and tagged value `value` is made of, once.
fn parts(value: Value<'_>) -> usize {
    let (mut stack, mut met) = (vec![value], Vec::new());
    while let Some(part) = stack.pop() {
        let Some(laid) = part.laid() else { continue };
        if met.contains(&laid) {
            continue;
        }
        met.push(laid);
        match part {
            Value::List(list) => stack.extend(list.elements()),
            Value::Dict(dict) => stack.extend(dict.cells()),
            Value::Record(record) => stack.extend(record.cells()),
            Value::Tagged(tagged) => stack.push(*tagged.payload()),
            _ => unreachable!("only a container or a tagged value is laid"),
        }
    }
    met.len()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// Each walk over types that share their parts answers what one down every path does.
    #[test]
    fn a_walk_over_shared_types_answers_what_every_path_holds(
        (steps, cuts) in (steps(7), any::<usize>())
    ) {
        with_fixture(|fixture| {
            let (types, scratch) = (fixture.types, fixture.scratch());
            let built = types_of(fixture, &steps);
            for own in built.iter().copied() {
                assert_eq!(may_hold_record(types, scratch, own.into()), holds_record(types, own));
                let shown = cut(fixture, types, own, &mut { cuts });
                for view in built.iter().copied().chain([shown]) {
                    assert_eq!(hides_more(types, own, view), hides(types, own, view));
                    assert_eq!(narrowed(types, scratch, own, view), narrows(fixture, own, view));
                }
            }
        });
    }

    /// A value sharing its parts reads, and compares with every other, as one holding a part of its
    /// own at each path does, whatever its copies dropped.
    #[test]
    fn a_value_sharing_its_parts_reads_as_one_sharing_none(steps in steps(8)) {
        with_fixture(|fixture| {
            fixture.in_cell(pin, |context| {
                let types = &fixture.tiers.of(context);
                let (writer, scratch) = (context.writer(), fixture.scratch());
                let mut shared: Vec<Value<'_>> = Vec::new();
                for at in 0..steps.len() + 3 {
                    let value = value_of(fixture, writer, types, &steps, at, &mut |of| shared[of]);
                    shared.push(value);
                }
                fn apart<'cell>(
                    fixture: &Fixture<'_, '_>,
                    writer: Writer<'cell, '_>,
                    types: &Chain<'_, 'cell, '_, '_>,
                    steps: &[Step],
                    at: usize,
                ) -> Value<'cell> {
                    value_of(fixture, writer, types, steps, at, &mut |of| {
                        apart(fixture, writer, types, steps, of)
                    })
                }
                let apart: Vec<_> = (0..shared.len())
                    .map(|at| apart(fixture, writer, types, &steps, at))
                    .collect();
                for (one, alone) in shared.iter().zip(&apart) {
                    assert_eq!(one.ktype(), alone.ktype());
                    assert_eq!(one.weight().hides(), alone.weight().hides());
                    assert_eq!(one.digest(types, scratch), alone.digest(types, scratch));
                    assert!(parts(*one) <= parts(*alone));
                    for (other, beside) in shared.iter().zip(&apart) {
                        let answer = alone.equals(beside, types, scratch);
                        assert_eq!(one.equals(other, types, scratch), answer);
                        assert_eq!(one.equals(beside, types, scratch), answer);
                    }
                }
            })
        });
    }
}

/// One part held twice in one value is copied, and its type narrowed, as each position's views
/// say: at two old views, at two new ones, and at two narrower types.
#[test]
fn a_part_at_two_views_is_answered_at_each() {
    with_fixture(|fixture| {
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let (writer, scratch) = (context.writer(), fixture.scratch());
            let Names { x, y } = Names::of(fixture);
            let typed = |fields: &[_]| types.record(scratch, fields);
            let (just_x, just_y) = (typed(&[(x, KType::NUMBER)]), typed(&[(y, KType::NUMBER)]));
            let perhaps = types.union_of(scratch, &[KType::NUMBER, KType::NULL]);
            let wide = typed(&[(x, perhaps), (y, perhaps)]);
            let each = [(x, Value::Number(1.0)), (y, Value::Number(2.0))];
            let part = Value::Record(Record::new(writer, &each, types, scratch));
            let both = Value::Record(Record::new(writer, &[(x, part), (y, part)], types, scratch));

            let apart = typed(&[(x, just_x), (y, just_y)]);
            assert_eq!(
                narrowed(types, scratch, both.concrete_ktype(), apart),
                apart
            );

            // The fields each of `both`'s two parts stores, held at `old` and then at `new`.
            let stored = |old: KType, new: KType| {
                let held = both.retyped(writer, old, types, scratch);
                let Value::Record(shown) = unhidden(writer, types, scratch, held, new) else {
                    panic!("a record")
                };
                [x, y].map(|name| {
                    let at = shown.names().iter().position(|held| *held == name.symbol());
                    match shown.cells()[at.expect("the field is stored")] {
                        Value::Record(part) => part.names().to_vec(),
                        _ => panic!("a record"),
                    }
                })
            };
            let (only_x, only_y) = (vec![x.symbol()], vec![y.symbol()]);
            assert_eq!(
                stored(apart, typed(&[(x, wide), (y, wide)])),
                [only_x.clone(), only_y],
                "each position drops what its own old view hid"
            );
            let [first, second] = stored(
                typed(&[(x, just_x), (y, just_x)]),
                typed(&[(x, wide), (y, just_x)]),
            );
            assert_eq!(first, only_x, "`y` is shown here, so dropped");
            assert_eq!(second.len(), 2, "`y` stays hidden here, so stored");
        })
    });
}

const SIZES: [usize; 3] = [4, 8, 12];

/// `levels` lists, each of the last one twice, over a number.
fn lists<'cell>(
    fixture: &Fixture<'_, '_>,
    writer: Writer<'cell, '_>,
    types: &Chain<'_, 'cell, '_, '_>,
    levels: usize,
) -> Holding<'cell> {
    (0..levels).fold(Holding::Number(1.0), |below, _| {
        let twice = [below, below].into_iter();
        Holding::List(crate::values::List::new(
            writer,
            twice,
            types,
            fixture.scratch(),
        ))
    })
}

/// A comparison takes a step per pair of parts, whether each side is plain or a knot's data node.
#[test]
fn a_comparison_compares_a_shared_pair_once() {
    let counts = SIZES.map(|levels| {
        with_fixture(|fixture| {
            fixture.in_cell(pin, |context| {
                let types = &fixture.tiers.of(context);
                let (writer, scratch) = (context.writer(), fixture.scratch());
                let plain = || lists(fixture, writer, types, levels);
                let mut typed = vec![KType::NUMBER];
                for _ in 0..levels {
                    typed.push(types.list(typed[typed.len() - 1]));
                }
                let knot = || -> Holding<'_> {
                    let nodes: Vec<Node<'_>> = tie(writer, levels as u32, |index, edges| {
                        let index = index as usize;
                        let below = match edges.get(index + 1) {
                            Some(edge) => Link::Edge(*edge),
                            None => Link::Value(Holding::Number(1.0)),
                        };
                        let typed = typed[levels - index];
                        Circular::List(crate::values::List::linked(writer, &[below, below], typed))
                    });
                    Holding::Knotted(nodes[0])
                };
                let sides = [
                    [plain(), plain()],
                    [knot(), plain()],
                    [plain(), knot()],
                    [knot(), knot()],
                ];
                sides.map(|[left, right]| {
                    walked(|| assert_eq!(left.equals(&right, types, scratch), Ok(true)))
                })
            })
        })
    });
    for (at, sides) in ["plain, plain", "knot, plain", "plain, knot", "knot, knot"]
        .iter()
        .enumerate()
    {
        assert_linear(&format!("pairs of {sides}"), counts.map(|count| count[at]));
    }
}

/// Dropping a hidden field from under records that share it takes steps by the parts, and the copy
/// holds as many as its source, though two elements hold it.
#[test]
fn a_copy_shares_what_its_source_shared() {
    let counts = SIZES.map(|levels| {
        with_fixture(|fixture| {
            fixture.in_cell(pin, |context| {
                let types = &fixture.tiers.of(context);
                let (writer, scratch) = (context.writer(), fixture.scratch());
                let Names { x, y } = Names::of(fixture);
                let over = |fields: &[_]| {
                    let bottom = Value::Record(Record::new(writer, fields, types, scratch));
                    (0..levels).fold(bottom, |below, _| {
                        let fields = [(x, below), (Names::of(fixture).y, below)];
                        Value::Record(Record::new(writer, &fields, types, scratch))
                    })
                };
                let stored = over(&[(x, Value::Number(1.0)), (y, Value::Number(2.0))]);
                // Held where `y` is hidden at the bottom alone, then beside a value naming it.
                let bare = over(&[(x, Value::Number(1.0))]).concrete_ktype();
                let hidden = stored.retyped(writer, bare, types, scratch);
                let null = over(&[(x, Value::Number(1.0)), (y, Value::Null)]);
                let mut copies = None;
                let taken = walked(|| {
                    let each = [hidden, hidden, null].into_iter();
                    copies = Some(List::new(writer, each, types, scratch));
                });
                let copied: Vec<_> = copies.expect("built").elements().collect();
                assert_ne!(copied[0].laid(), hidden.laid(), "the field is dropped");
                assert_eq!(copied[0].laid(), copied[1].laid(), "one copy, held twice");
                assert_eq!(parts(copied[0]), parts(stored));
                taken
            })
        })
    });
    let [at4, at8, at12] = counts;
    assert!(
        at12 - at8 <= 2 * (at8 - at4),
        "a copy takes more than quadratic steps: {counts:?}"
    );
}

/// A type whose parts share theirs is read once a part, asked whether it holds a record, whether
/// another hides a field of it, or narrowed by that one.
#[test]
fn a_walk_over_a_shared_type_reads_each_part_once() {
    let counts = SIZES.map(|levels| {
        with_fixture(|fixture| {
            let (types, scratch) = (fixture.types, fixture.scratch());
            let Names { x, y } = Names::of(fixture);
            let over = |bottom: KType| {
                (0..levels).fold(bottom, |below, _| {
                    types.record(scratch, &[(x, below), (y, types.list(below))])
                })
            };
            // A union of two containers of one part at each level, and no record.
            let plain = (0..levels).fold(KType::NUMBER, |below, _| {
                types.union_of(scratch, &[types.list(below), types.dict(KType::STR, below)])
            });
            let wide = over(types.record(scratch, &[(x, KType::NUMBER), (y, KType::STR)]));
            let other = over(types.record(scratch, &[(x, KType::NUMBER), (y, KType::ANY)]));
            let bare = over(types.record(scratch, &[(x, KType::NUMBER)]));
            [
                walked(|| assert!(!may_hold_record(types, scratch, plain.into()))),
                walked(|| assert!(!hides_more(types, wide, other))),
                walked(|| assert_eq!(narrowed(types, scratch, wide, bare), bare)),
            ]
        })
    });
    assert_linear("types read for a record", counts.map(|count| count[0]));
    assert_linear("pairs of types compared", counts.map(|count| count[1]));
    let [at4, at8, at12] = counts.map(|count| count[2]);
    assert!(
        at12 - at8 <= 2 * (at8 - at4),
        "a narrowing takes more than quadratic steps: {at4} at 4, {at8} at 8, {at12} at 12"
    );
}
