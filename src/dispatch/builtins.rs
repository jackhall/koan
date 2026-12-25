//! The builtin table dispatch loads a program over, and the natives its overloads run.
//!
//! The table binds no value name. Its type names are the lattice's builtin types, `Error` and
//! `Result`. Its
//! overloads are function values: each a [`builtin`] node over the expression shape it is
//! registered at, whose `id` is its [`Native`], held at its bucket key in the table's overload
//! run, where every keyworded use at the key lists it first among its candidates.
//!
//! The library is `PRINT`; `+ - * /` over `Number`; `< <= > >=` over `Number`, returning `Bool`;
//! `AND` and `NOT` over `Bool`; `==` over `Any`; `LENGTH` over a list, a dict, a string or code,
//! counting its elements, entries, code points or root parts; `BUILD` over code, typing unbuilt
//! code exactly under its composition, as the evaluator runs it; `JOIN` over a list, and `JOIN … BY`
//! with a `Str` separator, splicing its elements as `PRINT` renders them; `|` and `&` over types, as the infix pair and the
//! unary list form an operator run of them is rewritten to; and each overload of the builtin
//! expression shapes whose slots dispatch evaluates — `ATTR`, `FROM` and `USING` — typed
//! as their [`BUILTIN_SHAPES`] entry types it. Every overload ranks its slots in written order.
//!
//! A native runs over operands its overload's shape admitted, so it reads each one as the type its
//! slot declares. What it refuses of a value it admitted is a fault. It reads a container or
//! tagged value through [the door](crate::values::Surface), so what it returns already carries the
//! type its [type rule](super::rules) gives: `ATTR` restamps the field at the type its record's type
//! names, through each tagged layer at its representation, and `FROM` restamps the record at the
//! fields it names. `ATTR` over a module reads the member at its layout index, a quantified one
//! made into the instance the load solved at the read.

use crate::builtin_image;
use crate::elaborate::{declared_field, declared_variant};
use crate::knot::KFault;
use crate::knot::module::layout;
use crate::knot::{KBuiltins, KValue, barrier_instance, builtin, header_instance, instance, using};
use crate::memory::{Bump, BumpAllocator, BumpVec, Writer};
use crate::parse::{BUILTIN_SHAPES, BuiltinShapeId, KExpression, ShapeElement};
use crate::scheduler::Held;
use crate::scope::{Builtins, Fault, InstanceRead};
use crate::symbols::{BinderSymbol, KeywordSymbol, Symbol, SymbolInterner, TypeSymbol};
#[cfg(test)]
use crate::type_lattice::DispatchTokenElement;
use crate::type_lattice::{KType, TypeNode, builtin_types, meet};
use crate::values::{Chain, Concatenation, TypeValue, Value, record_type};

use super::rules;
use super::{Evaluation, Operand};

/// What one builtin overload runs. Its discriminant is the overload's `id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Native {
    Print,
    Add,
    Subtract,
    Multiply,
    Divide,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Not,
    Equal,
    /// `A | B`.
    Union,
    /// `| [A, B, …]`, the unary form a run of `|` is rewritten to.
    UnionOf,
    Meet,
    MeetOf,
    /// `ATTR` over a module.
    ModuleMember,
    /// `ATTR` over a record, or a tagged value over one.
    Field,
    /// `ATTR` over a type, labelled by a type name: a union's variant.
    Variant,
    /// `FROM`.
    Project,
    Using,
    /// `LENGTH` over a list, a dict, a string or code.
    Length,
    /// `BUILD` over code: unbuilt code carried at the exact type its shape gives it.
    Build,
    /// `JOIN` over a list, each element rendered as `PRINT` renders it.
    Join,
    /// `JOIN … BY`: `JOIN` with a separator between the elements.
    JoinBy,
}

impl Native {
    /// Every native, at its discriminant.
    const ALL: &[Native] = &[
        Native::Print,
        Native::Add,
        Native::Subtract,
        Native::Multiply,
        Native::Divide,
        Native::Less,
        Native::LessEqual,
        Native::Greater,
        Native::GreaterEqual,
        Native::And,
        Native::Not,
        Native::Equal,
        Native::Union,
        Native::UnionOf,
        Native::Meet,
        Native::MeetOf,
        Native::ModuleMember,
        Native::Field,
        Native::Variant,
        Native::Project,
        Native::Using,
        Native::Length,
        Native::Build,
        Native::Join,
        Native::JoinBy,
    ];

    /// The native a builtin node's `id` names.
    pub(super) fn of(id: u32) -> Native {
        Native::ALL[id as usize]
    }
}

// Each native sits in `ALL` at its own discriminant, so `of` reads back the native an overload's
// `id` was minted from.
const _: () = {
    let mut index = 0;
    while index < Native::ALL.len() {
        assert!(Native::ALL[index] as usize == index);
        index += 1;
    }
};

/// What a slot of an operator overload takes.
#[derive(Clone, Copy)]
enum Takes {
    Is(
        #[cfg_attr(
            not(test),
            expect(dead_code, reason = "read by the builtin image's recipe alone")
        )]
        KType,
    ),
    ListOf(
        #[cfg_attr(
            not(test),
            expect(dead_code, reason = "read by the builtin image's recipe alone")
        )]
        KType,
    ),
}

/// One element of an operator overload's shape.
#[derive(Clone, Copy)]
enum Element {
    Keyword(&'static str),
    Slot(
        #[cfg_attr(
            not(test),
            expect(dead_code, reason = "read by the builtin image's recipe alone")
        )]
        Takes,
    ),
}

/// An operator overload: its shape's elements, its return, and what it runs. The load reads its
/// shape type from the builtin image, and its keywords for its key.
struct Overload {
    elements: &'static [Element],
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by the builtin image's recipe alone")
    )]
    returns: KType,
    native: Native,
}

const NUMBER: Element = Element::Slot(Takes::Is(KType::NUMBER));
const BOOL: Element = Element::Slot(Takes::Is(KType::BOOL));
const ANY: Element = Element::Slot(Takes::Is(KType::ANY));
const TYPE: Element = Element::Slot(Takes::Is(KType::ANY_TYPE));
const TYPES: Element = Element::Slot(Takes::ListOf(KType::ANY_TYPE));
const STR: Element = Element::Slot(Takes::Is(KType::STR));
const VALUES: Element = Element::Slot(Takes::Is(KType::LIST_OF_ANY));

/// An infix overload whose two operands take one type.
macro_rules! binary {
    ($operand:expr, $symbol:literal, $returns:expr, $native:expr) => {
        Overload {
            elements: &[$operand, Element::Keyword($symbol), $operand],
            returns: $returns,
            native: $native,
        }
    };
}

/// The overloads written here, rather than read off a builtin expression shape's entry.
static OVERLOADS: &[Overload] = &[
    Overload {
        elements: &[Element::Keyword("PRINT"), ANY],
        returns: KType::STR,
        native: Native::Print,
    },
    binary!(NUMBER, "+", KType::NUMBER, Native::Add),
    binary!(NUMBER, "-", KType::NUMBER, Native::Subtract),
    binary!(NUMBER, "*", KType::NUMBER, Native::Multiply),
    binary!(NUMBER, "/", KType::NUMBER, Native::Divide),
    binary!(NUMBER, "<", KType::BOOL, Native::Less),
    binary!(NUMBER, "<=", KType::BOOL, Native::LessEqual),
    binary!(NUMBER, ">", KType::BOOL, Native::Greater),
    binary!(NUMBER, ">=", KType::BOOL, Native::GreaterEqual),
    binary!(BOOL, "AND", KType::BOOL, Native::And),
    Overload {
        elements: &[Element::Keyword("NOT"), BOOL],
        returns: KType::BOOL,
        native: Native::Not,
    },
    binary!(ANY, "==", KType::BOOL, Native::Equal),
    binary!(TYPE, "|", KType::ANY_TYPE, Native::Union),
    Overload {
        elements: &[Element::Keyword("|"), TYPES],
        returns: KType::ANY_TYPE,
        native: Native::UnionOf,
    },
    binary!(TYPE, "&", KType::ANY_TYPE, Native::Meet),
    Overload {
        elements: &[Element::Keyword("&"), TYPES],
        returns: KType::ANY_TYPE,
        native: Native::MeetOf,
    },
    Overload {
        elements: &[
            Element::Keyword("LENGTH"),
            Element::Slot(Takes::Is(KType::LIST_OF_ANY)),
        ],
        returns: KType::NUMBER,
        native: Native::Length,
    },
    Overload {
        elements: &[
            Element::Keyword("LENGTH"),
            Element::Slot(Takes::Is(KType::DICT_ANY_ANY)),
        ],
        returns: KType::NUMBER,
        native: Native::Length,
    },
    Overload {
        elements: &[
            Element::Keyword("LENGTH"),
            Element::Slot(Takes::Is(KType::STR)),
        ],
        returns: KType::NUMBER,
        native: Native::Length,
    },
    Overload {
        elements: &[
            Element::Keyword("LENGTH"),
            Element::Slot(Takes::Is(KType::ANY_CODE)),
        ],
        returns: KType::NUMBER,
        native: Native::Length,
    },
    Overload {
        elements: &[
            Element::Keyword("BUILD"),
            Element::Slot(Takes::Is(KType::ANY_CODE)),
        ],
        returns: KType::ANY_CODE,
        native: Native::Build,
    },
    Overload {
        elements: &[Element::Keyword("JOIN"), VALUES],
        returns: KType::STR,
        native: Native::Join,
    },
    Overload {
        elements: &[
            Element::Keyword("JOIN"),
            VALUES,
            Element::Keyword("BY"),
            STR,
        ],
        returns: KType::STR,
        native: Native::JoinBy,
    },
];

/// The natives of a builtin expression shape's overloads, in overload order; empty for a shape
/// dispatch runs no overload of.
const fn natives_of(id: BuiltinShapeId) -> &'static [Native] {
    match id {
        BuiltinShapeId::Attribute => &[Native::ModuleMember, Native::Field, Native::Variant],
        BuiltinShapeId::Projection => &[Native::Project],
        BuiltinShapeId::UsingCode => &[Native::Using, Native::Using],
        _ => &[],
    }
}

// Each builtin expression shape dispatch runs names one native per overload, so `table`'s zip
// drops none, and every other shape names none. No reserved shape is one dispatch runs.
const _: () = {
    let mut index = 0;
    while index < BUILTIN_SHAPES.len() {
        let shape = &BUILTIN_SHAPES[index];
        let natives = natives_of(shape.id).len();
        assert!(
            natives
                == if shape.dispatched() {
                    shape.overloads()
                } else {
                    0
                }
        );
        assert!(natives == 0 || !shape.reserved);
        // The builtin image holds a shape type per overload, so `table`'s zip drops none.
        #[cfg(not(feature = "bootstrap-image"))]
        assert!(builtin_image::SHAPE_TYPES[index].len() == natives);
        index += 1;
    }
};

// The builtin image holds a shape type per native overload, in `OVERLOADS` order.
#[cfg(not(feature = "bootstrap-image"))]
const _: () = assert!(builtin_image::OVERLOAD_TYPES.len() == OVERLOADS.len());

/// The builtin `Result` the table binds: what every read answers.
pub(super) fn result_type(builtins: &KBuiltins<'_, '_>) -> KType {
    builtin_type(builtins, "Result")
}

/// The builtin `Fault` the table binds: what an `EVAL … EXCEPT`'s block takes.
pub(super) fn fault_type(builtins: &KBuiltins<'_, '_>) -> KType {
    builtin_type(builtins, "Fault")
}

/// The type the builtin table binds `name` to.
fn builtin_type(builtins: &KBuiltins<'_, '_>, name: &str) -> KType {
    let name = TypeSymbol::classify(name).expect("a Type token");
    let index = (builtins.lookup(BinderSymbol::Type(name))).expect("the builtin table binds it");
    builtins
        .get(index)
        .as_type()
        .expect("the binding names a type")
        .handle()
}

/// Lay the builtin table down in program storage, through `writer`.
pub(super) fn table<'graph>(
    writer: Writer<'graph, '_>,
    symbols: &'graph SymbolInterner,
    types: &Chain<'graph, 'graph, 'graph, '_>,
    scratch: BumpAllocator<'_>,
) -> &'graph KBuiltins<'graph, 'graph> {
    let type_value = |handle| Value::Type(TypeValue::new(writer, handle, types));
    let mut names = BumpVec::new_in(scratch);
    for (name, handle) in builtin_types() {
        names.push((symbols.record(name), type_value(handle)));
    }
    names.push((
        TypeSymbol::declared("Fault", symbols).expect("a Type token"),
        type_value(builtin_image::FAULT),
    ));
    names.push((
        TypeSymbol::declared("Result", symbols).expect("a Type token"),
        type_value(builtin_image::RESULT),
    ));

    let mut overloads = BumpVec::new_in(scratch);
    for (overload, shape) in OVERLOADS.iter().zip(builtin_image::OVERLOAD_TYPES) {
        let key = symbols.record_key(overload.elements.iter().map(|element| match element {
            Element::Keyword(text) => Some(operator_keyword(text, symbols)),
            Element::Slot(_) => None,
        }));
        let function = builtin(writer, *shape, overload.native as u32);
        overloads.push((key, Value::Knotted(function)));
    }
    for shape in BUILTIN_SHAPES.iter().filter(|shape| shape.dispatched()) {
        let key = symbols.record_key(shape.elements.iter().map(|element| match element {
            ShapeElement::Keyword(name) => Some(symbols.record(*name)),
            ShapeElement::Slot { .. } => None,
        }));
        let handles = builtin_image::SHAPE_TYPES[shape.id as usize];
        for (handle, native) in handles.iter().zip(natives_of(shape.id)) {
            let function = builtin(writer, *handle, *native as u32);
            overloads.push((key, Value::Knotted(function)));
        }
    }
    Builtins::new(writer, scratch, &[], &names, &overloads)
}

/// The shape type of each overload in [`OVERLOADS`], in order: the recipe the builtin image is
/// generated from.
#[cfg(test)]
pub(crate) fn overload_types<'x>(
    types: &Chain<'_, '_, '_, '_>,
    symbols: &SymbolInterner,
    scratch: BumpAllocator<'x>,
) -> &'x [KType] {
    let mut shapes = BumpVec::with_capacity_in(OVERLOADS.len(), scratch);
    for overload in OVERLOADS {
        let mut elements = BumpVec::with_capacity_in(overload.elements.len(), scratch);
        elements.extend(overload.elements.iter().map(|element| match element {
            Element::Keyword(text) => {
                DispatchTokenElement::Keyword(operator_keyword(text, symbols))
            }
            Element::Slot(Takes::Is(slot)) => DispatchTokenElement::Slot(*slot),
            Element::Slot(Takes::ListOf(item)) => DispatchTokenElement::Slot(types.list(*item)),
        }));
        shapes.push(types.shape_type(&elements, &[], overload.returns));
    }
    shapes.leak()
}

/// The keyword an operator overload spells `text`, declared in `symbols`.
fn operator_keyword(text: &str, symbols: &SymbolInterner) -> KeywordSymbol {
    KeywordSymbol::declared(text, symbols).expect("an operator keyword")
}

/// Whether the operands of `native`, an arithmetic or a boolean operator, are the numbers or
/// booleans it computes over. Any other builtin reads its operands itself.
pub(super) fn takes(native: Native, operands: &[Operand<'_, '_>]) -> bool {
    let all = |computed: fn(&KValue<'_, '_>) -> bool| {
        (operands.iter()).all(|operand| operand.value().is_some_and(|value| computed(&value)))
    };
    match native {
        Native::Add
        | Native::Subtract
        | Native::Multiply
        | Native::Divide
        | Native::Less
        | Native::LessEqual
        | Native::Greater
        | Native::GreaterEqual => all(|value| matches!(value, Value::Number(_))),
        Native::And | Native::Not => all(|value| matches!(value, Value::Bool(_))),
        _ => true,
    }
}

/// Run `native` over the operands its overload admitted, for the call `node` evaluated through
/// `at`, building in `writer`'s region and taking transients from `scratch`: its value, or the
/// fault it raises.
pub(super) fn run<'graph, 'here>(
    native: Native,
    at: &Evaluation<'_, 'graph, 'here, '_, '_, '_, '_>,
    node: &KExpression<'_>,
    writer: Writer<'here, '_>,
    operands: &[Operand<'graph, 'here>],
    scratch: &Bump,
) -> Result<KValue<'graph, 'here>, KFault<'graph, 'here>> {
    let program = at.program;
    let types = &at.types;
    let value = |index: usize| {
        operands[index]
            .value()
            .expect("an evaluated slot holds a value")
    };
    let number = |index| match value(index) {
        Value::Number(number) => number,
        _ => unreachable!("a `Number` slot admits numbers alone"),
    };
    let flag = |index| match value(index) {
        Value::Bool(flag) => flag,
        _ => unreachable!("a `Bool` slot admits booleans alone"),
    };
    let handle = |value: KValue<'graph, 'here>| {
        value
            .as_type()
            .expect("a type slot admits type values alone")
            .handle()
    };
    let type_value = |handle| Value::Type(TypeValue::new(writer, handle, types));
    Ok(match native {
        Native::Print => {
            let mut prose = writer.prose();
            value(0)
                .render(&mut prose, types, program.symbols(), scratch)
                .expect("writing into a region does not fail");
            let text = prose.finish();
            (program.output().print)(text);
            Value::Str(text)
        }
        Native::Add => Value::Number(number(0) + number(1)),
        Native::Subtract => Value::Number(number(0) - number(1)),
        Native::Multiply => Value::Number(number(0) * number(1)),
        Native::Divide => Value::Number(number(0) / number(1)),
        Native::Less => Value::Bool(number(0) < number(1)),
        Native::LessEqual => Value::Bool(number(0) <= number(1)),
        Native::Greater => Value::Bool(number(0) > number(1)),
        Native::GreaterEqual => Value::Bool(number(0) >= number(1)),
        Native::And => Value::Bool(flag(0) && flag(1)),
        Native::Not => Value::Bool(!flag(0)),
        Native::Equal => {
            let (left, right) = (value(0), value(1));
            match left.equals(&right, types, scratch) {
                Ok(equal) => Value::Bool(equal),
                Err(_) => {
                    return Err(Fault::Incomparable { left, right });
                }
            }
        }
        Native::Union => type_value(types.union_of(scratch, &[handle(value(0)), handle(value(1))])),
        Native::UnionOf => {
            let mut members = BumpVec::new_in(scratch);
            members.extend(
                listed(value(0), types, scratch)
                    .iter()
                    .map(|item| handle(*item)),
            );
            type_value(types.union_of(scratch, &members))
        }
        Native::Meet => type_value(meet(types, scratch, handle(value(0)), handle(value(1)))),
        Native::MeetOf => {
            let met = listed(value(0), types, scratch)
                .iter()
                .fold(KType::ANY, |met, item| {
                    meet(types, scratch, met, handle(*item))
                });
            type_value(met)
        }
        Native::ModuleMember => {
            debug_assert!(
                value(0).as_module().is_some(),
                "a module slot admits modules alone"
            );
            let name = label(operands[1]);
            let facts = at.view.facts();
            let site = at.view.shape().site_of_node(node);
            let retype = facts.retype(&at.types, at.view.shape(), site);
            let Some(member) = layout::member(writer, value(0), (name, retype), types, scratch)
            else {
                return Err(Fault::NoMember {
                    of: value(0),
                    member: name.symbol(),
                });
            };
            // A quantified member is read at the instance the load solved at this site, or as it
            // is at a call's head.
            match facts.instance_at(
                &at.types,
                scratch,
                at.view.shape(),
                at.view.shape().site_of_node(node),
            ) {
                Some(InstanceRead::AsIs) => member,
                // Through a header at a scheme: a header at its instance over the same member.
                Some(InstanceRead::Solved(solution))
                    if let Value::Retyped(header) = member
                        && header.ktype().as_scheme().is_some() =>
                {
                    header_instance(writer, header, solution, types, scratch)
                }
                Some(InstanceRead::Solved(solution)) => match member.as_callable() {
                    Some(function) if function.function().is_some() => {
                        Value::Knotted(instance(writer, function, solution, types, scratch))
                    }
                    // Behind an opaque view's barrier: a barrier at the instance.
                    Some(barrier) if barrier.coerced().is_some() => {
                        Value::Knotted(barrier_instance(writer, barrier, solution, types, scratch))
                    }
                    _ => {
                        return Err(Fault::BarrierInstance {
                            name: name.symbol(),
                        });
                    }
                },
                // A member read the binding leaves open has no instance.
                None | Some(InstanceRead::Member { .. }) if member.ktype().as_type().is_none() => {
                    return Err(Fault::QuantifiedMember {
                        name: name.symbol(),
                    });
                }
                None | Some(InstanceRead::Member { .. }) => member,
                Some(InstanceRead::OfUse { .. }) => {
                    unreachable!("a read of a use's instance is resolved by its answer")
                }
            }
        }
        Native::Field => {
            let (record, name) = (value(0), label(operands[1]).symbol());
            // A type's field is the type its record declares the field with, as `:(Point.y)` reads.
            if let Some(owner) = record.as_type() {
                let owner = owner.handle();
                return match declared_field(types, scratch, owner, name) {
                    Some(declared) => Ok(type_value(declared)),
                    None => Err(Fault::NoField {
                        of: record,
                        field: name,
                    }),
                };
            }
            match field(record, name, writer, types, scratch) {
                Some(value) => value,
                None => {
                    return Err(Fault::NoField {
                        of: record,
                        field: name,
                    });
                }
            }
        }
        Native::Variant => {
            let (union, name) = (handle(value(0)), label(operands[1]).symbol());
            match declared_variant(types, scratch, union, name) {
                Some(variant) => type_value(variant),
                None => {
                    return Err(Fault::NoMember {
                        of: value(0),
                        member: name,
                    });
                }
            }
        }
        // A projection restamps the record at the fields it names, sharing its runs.
        Native::Project => {
            let record = value(1);
            let TypeNode::Record { fields } = types.node(record.concrete_ktype()) else {
                unreachable!("a record slot admits records alone")
            };
            let mut names = BumpVec::new_in(scratch);
            names.extend(
                listed(value(0), types, scratch)
                    .iter()
                    .map(|name| label(Operand::Value(Held::bare(*name)))),
            );
            let names = rules::distinct(&names, scratch);
            let mut projected = BumpVec::with_capacity_in(names.len(), scratch);
            for name in names {
                match fields.get(name.symbol()) {
                    Some(ktype) => projected.push((name, ktype)),
                    None => {
                        return Err(Fault::NoField {
                            of: record,
                            field: name.symbol(),
                        });
                    }
                }
            }
            let shown = record_type(types, scratch, projected.iter().copied());
            record.retyped(writer, shown, types, scratch)
        }
        Native::Using => {
            let code = value(0).as_code().expect("a `Code` slot admits code alone");
            match using(
                writer,
                &at.code,
                at.view.facts(),
                code,
                value(1),
                types,
                scratch,
            ) {
                Ok(filled) => Value::Knotted(filled),
                Err(refused) => return Err(Fault::Unfilled(refused)),
            }
        }
        // A list's or a dict's count is its memo, a view's included; a string counts code points,
        // and code its root's parts.
        Native::Length => {
            let count = match (value(0).as_text(), value(0).as_code()) {
                (Some(text), _) => text.len(),
                (_, Some(code)) => crate::knot::code_length(code),
                _ => (value(0).surface(types, scratch))
                    .expect("a list or dict slot admits containers alone")
                    .len(),
            };
            Value::Number(count as f64)
        }
        // Code its shape types already finishes as it is; the evaluator builds the rest under
        // their compositions.
        Native::Build => value(0),
        // The joined string is a view over its elements' texts and the separator's.
        Native::Join | Native::JoinBy => {
            let separator = (native == Native::JoinBy).then(|| {
                value(1)
                    .as_text()
                    .expect("a `Str` slot admits strings alone")
            });
            let mut joined = Concatenation::new();
            for (index, element) in listed(value(0), types, scratch).iter().enumerate() {
                if index > 0
                    && let Some(separator) = separator
                {
                    joined.push(writer, scratch, separator);
                }
                let text = element.rendered_text(writer, types, program.symbols(), scratch);
                joined.push(writer, scratch, text);
            }
            joined.finish(writer)
        }
    })
}

/// The elements of a list a slot admitted, read through its surface into `scratch`.
pub(super) fn listed<'graph, 'here, 'x>(
    value: KValue<'graph, 'here>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
) -> &'x [KValue<'graph, 'here>] {
    let list = value
        .surface(types, scratch)
        .expect("a list slot admits lists alone");
    let mut elements = BumpVec::with_capacity_in(list.len(), scratch);
    elements.extend((0..list.len()).map(|at| list.child(at, types, scratch).value()));
    elements.leak()
}

/// The name a label is: a bare one as written, or the name a one-name quote's code is.
fn label(operand: Operand<'_, '_>) -> BinderSymbol {
    match operand {
        Operand::Label(name) => name,
        Operand::Value(held) => {
            one_name(held.value).expect("a name slot admits one-name code alone")
        }
    }
}

/// The name `value` is, where it is a one-name quote's code.
fn one_name(value: KValue<'_, '_>) -> Option<BinderSymbol> {
    let code = value.as_code().and_then(|member| member.code())?;
    super::one_name(code.body()?)
}

/// The field `name` of `value`, restamped in `writer`'s region at the type it is seen at: a
/// record's, read through every tagged layer over it — a knot's data node's included — at the
/// representation that layer's identity names. `None` when the record under them does not show it.
fn field<'graph, 'here>(
    value: KValue<'graph, 'here>,
    name: Symbol,
    writer: Writer<'here, '_>,
    types: &Chain<'_, 'here, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Option<KValue<'graph, 'here>> {
    let seen = crate::knot::opened(value, types, scratch).field(name, types, scratch)?;
    Some(seen.restamped(writer, types))
}
