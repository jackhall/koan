//! A read: a list, a dict, a string or code at an application's head, applied to its argument. A
//! list, a string or code applied to a `Number` reads the element, code point or part at that
//! zero-based index, and applied to a slice record — one naming `from` or `to` — slices it; a dict
//! applied to a key looks the key up. Code's part is a group part's node, or a one-part node of any
//! other part, and its slice the node of exactly those parts: each a code view, unbuilt
//! ([knot/view.rs](../knot/view.rs)). A slice record over code may name a `path` too, a list of
//! `Number`s: the read descends to part `path[0]`, then that part's part `path[1]`, and so on, then
//! slices what it reached; beside any other head a `path` is ignored. Every read answers the builtin
//! `Result`: `Ok` of what it read, or `Error` of the index, the first bound or the key that failed.
//!
//! A slice is half-open and zero-based. With `to` below `from`, or at -1, it runs backward from
//! `from` to just past `to`, -1 ≤ `to` ≤ `from` ≤ len - 1; otherwise forward, 0 ≤ `from` ≤ `to` ≤
//! len. An open end defaults `from` to 0 and `to` to the length. Its bounds are checked in order:
//! each an integer, `from` first, then the direction read off both, then `from`'s range for that
//! direction, then `to`'s. A slice is a view ([`List::sliced`], [`Text::anchored`]).
//!
//! The evaluator builds a read in the evaluation's home over its head and argument, as it builds a
//! construction ([evaluate.rs](super::evaluate)); the load types it ([walk/lookups.rs](walk/lookups.rs)).
//! An argument the load could not refuse — a record naming neither bound, a bound or an index of
//! another type, a dict key no dict holds — is a fault here: [`reading`] decides it before the
//! read is built, and hands the build how the argument reads.

use crate::knot::KFault;
use crate::knot::{KValue, Knotted, code_length, code_part, code_slice};
use crate::memory::{BumpAllocator, BumpVec, Writer};
use crate::program::Program;
use crate::scope::Fault;
use crate::symbols::{Symbol, TypeSymbol, ValueSymbol};
use crate::values::{Chain, Circular, Key, List, Seen, Tagged, Text, Value, construction};

/// The `Result` variant `name` names: `Ok` or `Error`.
fn variant_name(name: &str) -> Symbol {
    TypeSymbol::classify(name).expect("a Type token").symbol()
}

/// The slice bound `name` names: `from` or `to`.
pub(super) fn bound(name: &str) -> Symbol {
    ValueSymbol::classify(name).expect("a value name").symbol()
}

/// What a read's head is.
#[derive(Clone, Copy)]
enum Head<'graph, 'cell> {
    List,
    Dict,
    Str(Text<'cell>),
    Code(Knotted<'graph, 'cell>),
}

/// What `head` is read as, if it is a list, a dict, a string or code, plain or a knot's node.
fn head<'graph, 'cell>(head: KValue<'graph, 'cell>) -> Option<Head<'graph, 'cell>> {
    match head {
        Value::List(_) => Some(Head::List),
        Value::Dict(_) => Some(Head::Dict),
        _ => match (head.as_text(), head.as_circular(), head.as_code()) {
            (Some(text), _, _) => Some(Head::Str(text)),
            (_, Some((_, Circular::List(_))), _) => Some(Head::List),
            (_, Some((_, Circular::Dict(_))), _) => Some(Head::Dict),
            (_, _, Some(code)) => Some(Head::Code(code)),
            _ => None,
        },
    }
}

/// Whether `value` at an application's head is read by its argument rather than called.
pub(super) fn readable(value: KValue<'_, '_>) -> bool {
    head(value).is_some()
}

/// How a read takes its argument: as a dict's key, an index, or a slice's bounds, each an open end
/// where `None`, beside whether code is first descended by the record's `path`. Decided by the
/// argument alone, so it is asked before the read is built in its home, and handed to the build as
/// plain data.
#[derive(Clone, Copy)]
pub(super) enum Reading {
    Key,
    Index(f64),
    Slice {
        path: bool,
        from: Option<f64>,
        to: Option<f64>,
    },
}

/// How `container`, a [`readable`] value, reads `argument` — or the fault the read raises: a dict
/// read by what no key can be, another head read by neither a `Number` nor a slice record naming
/// `from` or `to` as `Number`s, or code by a slice record whose `path` is no list of `Number`s.
pub(super) fn reading<'graph, 'cell>(
    container: KValue<'graph, 'cell>,
    argument: KValue<'graph, 'cell>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Result<Reading, KFault<'graph, 'cell>> {
    let shape = head(container).expect("a read's head is readable");
    if let Head::Dict = shape {
        return Key::admits(&argument)
            .map(|()| Reading::Key)
            .map_err(|_| Fault::NotAKey { key: argument });
    }
    if let Value::Number(index) = argument {
        return Ok(Reading::Index(index));
    }
    // A record naming `from` or `to` is a slice record, whatever else it names.
    let named =
        |name| (Seen::of(argument).field(bound(name), types, scratch)).map(|seen| seen.value());
    let number = |bound: Option<KValue<'_, '_>>| match bound {
        None => Ok(None),
        Some(Value::Number(number)) => Ok(Some(number)),
        Some(_) => Err(()),
    };
    let (from, to) = (named("from"), named("to"));
    let path = match shape {
        Head::Code(_) => path_of(argument, types, scratch),
        _ => Ok(None),
    };
    match (number(from), number(to), path) {
        (Ok(from), Ok(to), Ok(path)) if from.is_some() || to.is_some() => Ok(Reading::Slice {
            path: path.is_some(),
            from,
            to,
        }),
        _ => Err(Fault::Unreadable {
            head: container,
            argument,
        }),
    }
}

/// The indices the slice record `argument`'s `path` names, in order: `None` where it names no
/// `path`, and `Err` where its `path` is no list of `Number`s.
fn path_of<'list>(
    argument: KValue<'_, '_>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'list>,
) -> Result<Option<BumpVec<'list, f64>>, ()> {
    let Some(path) = Seen::of(argument).field(bound("path"), types, scratch) else {
        return Ok(None);
    };
    let path = path.value();
    let Some(Head::List) = head(path) else {
        return Err(());
    };
    let items = path.surface(types, scratch).expect("a list opens");
    let mut indices = BumpVec::with_capacity_in(items.len(), scratch);
    for at in 0..items.len() {
        match items.child(at, types, scratch).value() {
            Value::Number(index) => indices.push(index),
            _ => return Err(()),
        }
    }
    Ok(Some(indices))
}

/// `head`, a [`readable`] value, read by `argument` as `reading` says, in `writer`'s region: the
/// `Result` of the read.
pub(super) fn read<'graph, 'cell>(
    program: &Program<'graph>,
    writer: Writer<'cell, '_>,
    types: &Chain<'_, 'cell, '_, '_>,
    (container, argument): (KValue<'graph, 'cell>, KValue<'graph, 'cell>),
    reading: Reading,
    scratch: BumpAllocator<'_>,
) -> KValue<'graph, 'cell> {
    let variant = |name| {
        types
            .union_member_named(program.result_type(), variant_name(name))
            .expect("the builtin `Result` names both variants")
    };
    let answer = |name, value: KValue<'graph, 'cell>| {
        let identity = construction(types, scratch, variant(name), value.concrete_ktype())
            .expect("a `Result` variant wraps any value");
        Value::Tagged(Tagged::hold(writer, value, identity, types))
    };
    let mut shape = head(container).expect("a read's head is readable");
    let (from, to) = match reading {
        Reading::Key => {
            let key = Key::of(&argument, writer).expect("a key the reading admitted");
            let entries = container.surface(types, scratch).expect("a dict opens");
            return match entries.key_index(&key) {
                Some(at) => answer(
                    "Ok",
                    entries.child(at, types, scratch).restamped(writer, types),
                ),
                None => answer("Error", argument),
            };
        }
        Reading::Index(index) => {
            let at = whole(index).and_then(|at| usize::try_from(at).ok());
            let read = at.and_then(|at| match shape {
                Head::Str(text) => text.code_point(writer, at),
                Head::Code(code) => code_part(writer, code, at, types).map(Value::Knotted),
                _ => {
                    let items = container.surface(types, scratch).expect("a list opens");
                    (at < items.len())
                        .then(|| items.child(at, types, scratch).restamped(writer, types))
                }
            });
            return match read {
                Some(value) => answer("Ok", value),
                None => answer("Error", argument),
            };
        }
        Reading::Slice { path, from, to } => {
            // Code is descended by its `path` first, one part per index.
            if let (true, Head::Code(mut code)) = (path, shape) {
                let indices = path_of(argument, types, scratch)
                    .ok()
                    .flatten()
                    .expect("a path the reading admitted");
                for index in indices {
                    let at = whole(index).and_then(|at| usize::try_from(at).ok());
                    match at.and_then(|at| code_part(writer, code, at, types)) {
                        Some(part) => code = part,
                        None => return answer("Error", Value::Number(index)),
                    }
                }
                shape = Head::Code(code);
            }
            (from, to)
        }
    };
    // A string is counted, and its crumbs laid, in the one scan its slice needs.
    let anchored = match shape {
        Head::Str(text) => Some(text.anchored(writer, scratch)),
        _ => None,
    };
    let len = match (anchored, shape) {
        (Some(anchored), _) => anchored.len(),
        (None, Head::Code(code)) => code_length(code),
        (None, _) => container
            .surface(types, scratch)
            .expect("a list opens")
            .len(),
    };
    let (from, to) = (from.unwrap_or(0.0), to.unwrap_or(len as f64));
    let (from, to) = match (whole(from), whole(to)) {
        (None, _) => return answer("Error", Value::Number(from)),
        (_, None) => return answer("Error", Value::Number(to)),
        (Some(from), Some(to)) => (from, to),
    };
    let len = len as i64;
    let backward = to < from || to == -1;
    let (from_range, to_range) = match backward {
        true => (-1..=len - 1, -1..=from),
        false => (0..=len, from..=len),
    };
    if !from_range.contains(&from) {
        return answer("Error", Value::Number(from as f64));
    }
    if !to_range.contains(&to) {
        return answer("Error", Value::Number(to as f64));
    }
    // A backward slice holds `from` down to just past `to`: the forward run `[to + 1, from + 1)`.
    let range = match backward {
        true => ((to + 1) as usize, (from + 1) as usize),
        false => (from as usize, to as usize),
    };
    answer(
        "Ok",
        match (anchored, shape) {
            (Some(anchored), _) => anchored.sliced(writer, range, backward),
            (None, Head::Code(code)) => {
                Value::Knotted(code_slice(writer, code, range, backward, types))
            }
            (None, _) => Value::List(List::sliced(writer, container, range, backward, types)),
        },
    )
}

/// `number` as a whole number, where it is one.
fn whole(number: f64) -> Option<i64> {
    (number.is_finite() && number.fract() == 0.0 && number.abs() < 2f64.powi(53))
        .then_some(number as i64)
}
