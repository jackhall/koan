//! What a callable's signature declares for its body: the `<name> :<Type>` pairs of a quoted `EXPR`
//! head and a record schema's fields as parameters, the names of a `FOR ALL` list or dict — bounded
//! or not — as type parameters, `_` and a rank as nothing.
//!
//! The signature's *types*, a `FOR ALL` name's bound among them, are read where the form runs, so
//! they are mentions of the enclosing shape; only the names are the body's.

use crate::memory::BumpVec;
use crate::parse::{
    SlotLabel, declarator_parameters, next_is_type_slot, quantifier_entries, slot_label,
};

pub(crate) use crate::parse::quoted_body;
use crate::parse::{ExpressionPart, KExpression};
use crate::symbols::{BinderSymbol, TypeSymbol};

/// The label of the `<label> :<Type>` pair starting at `index`, if one starts there: a name, `_`, or
/// a rank. Only a name declares anything.
pub(crate) fn pair_label(run: &KExpression<'_>, index: usize) -> Option<SlotLabel> {
    let label = slot_label(&run.parts[index].value)?;
    next_is_type_slot(run.parts, index + 1).then_some(label)
}

/// The run of pairs a signature part holds: a `:{…}` schema's field list or a quoted `EXPR` head.
pub(crate) fn signature_run<'graph>(
    part: &ExpressionPart<'graph>,
) -> Option<&'graph KExpression<'graph>> {
    match part {
        ExpressionPart::RecordType(node) | ExpressionPart::QuotedExpression(node) => Some(node),
        _ => None,
    }
}

/// Push every name `part` declares as a signature onto `into`.
pub(crate) fn declare_parameters(part: &ExpressionPart<'_>, into: &mut BumpVec<'_, BinderSymbol>) {
    let Some(run) = signature_run(part) else {
        return;
    };
    let mut index = 0;
    while index < run.parts.len() {
        match pair_label(run, index) {
            Some(label) => {
                into.extend(label.name());
                index += 2;
            }
            None => index += 1,
        }
    }
}

/// The type parameters a callable's signature reads in its own types: each name a `<Name> :<Type>`
/// pair of `signature` declares that some pair's type part or the return `ret` reads, beside its
/// slot — the pair's position among the pairs. Each is a variable of the callable's own group,
/// which that slot **binds**: a call solves it to the type the slot's argument names.
pub(crate) fn read_type_parameters<'x>(
    signature: &ExpressionPart<'_>,
    ret: &ExpressionPart<'_>,
    scratch: crate::memory::BumpAllocator<'x>,
) -> BumpVec<'x, (u16, TypeSymbol)> {
    let mut read = BumpVec::new_in(scratch);
    let Some(run) = signature_run(signature) else {
        return read;
    };
    let mut types = BumpVec::new_in(scratch);
    let mut declared = BumpVec::new_in(scratch);
    let (mut index, mut slot) = (0, 0u16);
    while index < run.parts.len() {
        match pair_label(run, index) {
            Some(label) => {
                types.push(&run.parts[index + 1].value);
                if let Some(BinderSymbol::Type(name)) = label.name() {
                    declared.push((slot, name));
                }
                slot += 1;
                index += 2;
            }
            None => index += 1,
        }
    }
    read.extend(declared.iter().copied().filter(|(_, name)| {
        reads_type_name(ret, *name) || types.iter().any(|part| reads_type_name(part, *name))
    }));
    read
}

/// Whether a callable's signature reads any of its own type parameters in its own types or its
/// return `ret`: [`read_type_parameters`] non-empty, read without allocating.
pub(crate) fn reads_type_parameters(
    signature: &ExpressionPart<'_>,
    ret: &ExpressionPart<'_>,
) -> bool {
    let Some(run) = signature_run(signature) else {
        return false;
    };
    let pairs = || {
        let mut index = 0;
        std::iter::from_fn(move || {
            while index < run.parts.len() {
                match pair_label(run, index) {
                    Some(label) => {
                        index += 2;
                        return Some((label, &run.parts[index - 1].value));
                    }
                    None => index += 1,
                }
            }
            None
        })
    };
    pairs().any(|(label, _)| match label.name() {
        Some(BinderSymbol::Type(name)) => {
            reads_type_name(ret, name) || pairs().any(|(_, part)| reads_type_name(part, name))
        }
        _ => false,
    })
}

/// Whether the type expression `part` reads the type name `name` anywhere in it.
fn reads_type_name(part: &ExpressionPart<'_>, name: TypeSymbol) -> bool {
    match part {
        ExpressionPart::Type(read) => *read == name,
        ExpressionPart::Expression(node)
        | ExpressionPart::SigiledTypeExpr(node)
        | ExpressionPart::RecordType(node)
        | ExpressionPart::QuotedExpression(node) => node
            .parts
            .iter()
            .any(|inner| reads_type_name(&inner.value, name)),
        ExpressionPart::ListLiteral(items) => {
            items.iter().any(|item| reads_type_name(item.part(), name))
        }
        ExpressionPart::DictLiteral(pairs) => pairs
            .iter()
            .any(|(key, value)| reads_type_name(key, name) || reads_type_name(value, name)),
        _ => false,
    }
}

/// Push every type parameter a `FOR ALL` group declares onto `into`, bounded or not. A malformed
/// entry declares nothing; the elaborator refuses it.
pub(crate) fn declare_quantifiers(part: &ExpressionPart<'_>, into: &mut BumpVec<'_, BinderSymbol>) {
    into.extend(quantifier_entries(part).filter_map(|entry| entry.name.map(BinderSymbol::Type)));
}

/// Push every type parameter a `(<P>… -> <Name>)` family head names onto `into` — a parameterized
/// `UNION`'s, which its variants' payloads read.
pub(crate) fn declare_family_parameters(
    part: &ExpressionPart<'_>,
    into: &mut BumpVec<'_, BinderSymbol>,
) {
    into.extend(declarator_parameters(part).map(BinderSymbol::Type));
}

/// The bound parts a `FOR ALL` group writes, in written order. A bound is a type expression read
/// where the form runs, so its names are mentions of the enclosing shape.
pub(crate) fn quantifier_bounds<'g>(
    part: &ExpressionPart<'g>,
) -> impl Iterator<Item = &'g ExpressionPart<'g>> {
    quantifier_entries(part).filter_map(|entry| entry.bound)
}

/// The statements of an in-place body part, if it is a parenthesized body.
pub(crate) fn body_of<'graph>(
    part: &ExpressionPart<'graph>,
) -> Option<&'graph KExpression<'graph>> {
    match part {
        ExpressionPart::Expression(node) => Some(node),
        _ => None,
    }
}

/// The quote a binding's right-hand side `rhs` traces to: a written quote holding no splice, whose
/// code the load builds where it is written. The one rule an `EVAL`'s operand and a callable's
/// body share when the load follows a name to its quote.
pub(crate) fn traced_quote<'graph>(
    rhs: &'graph ExpressionPart<'graph>,
) -> Option<&'graph KExpression<'graph>> {
    match rhs {
        ExpressionPart::QuotedExpression(code) if !code.composes() => Some(code),
        _ => None,
    }
}
