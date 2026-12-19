//! Where an error found while a statement is walked points: at the part it is about when that part
//! carries a span, else at the nearest spanned part or node around it. A container's items carry
//! no span of their own, so an error about one points at the container.
//!
//! The walk records a part by its [`Site`], which its shape's table resolves to an address, so the
//! part is found again by searching the statement being walked for that address. Only the error
//! path searches: a shape that builds locates nothing.

use crate::parse::{ExpressionPart, KExpression};
use crate::source::SourceRef;

use super::super::Site;
use super::Builder;

impl Builder<'_, '_, '_> {
    /// Where an error about the part at `site`, found in `statement` of the draft at `level`,
    /// points. Valid while the draft at `level` is on the chain, since the part is searched for in
    /// the statement that draft holds.
    pub(super) fn part_source(&self, level: usize, statement: u32, site: Site) -> SourceRef {
        let draft = &self.chain[level];
        let node = &draft.nodes[statement as usize];
        let found = source_within(node, draft.sites.address(site));
        debug_assert!(found.is_some(), "a part the walk met lies in its statement");
        found.unwrap_or(node.source)
    }
}

/// The source of the part at `address` within `node`: its own span in `node`'s file, else the
/// nearest spanned part's or node's around it. `None` when `node` does not hold the part.
pub(in crate::scope) fn source_within(node: &KExpression<'_>, address: usize) -> Option<SourceRef> {
    located_in(node, &mut |part, _| {
        part.is_some_and(|part| std::ptr::from_ref(part).addr() == address)
    })
}

/// How far into `statements`, in written order, the text at `at` is first written: how many nodes
/// and parts come before the first that starts where `at` does, or all of them where none does.
/// A part spliced in from another quote counts where it was spliced, wherever its text lies.
/// Code the builder refused keeps no statement, and its one error has nothing to be ordered with.
pub(in crate::scope) fn place_within(statements: &[KExpression<'_>], at: SourceRef) -> usize {
    let mut before = 0;
    let mut reached = |here: SourceRef| {
        let starts = here.file == at.file && here.span.start == at.span.start;
        before += usize::from(!starts);
        starts
    };
    let found = (statements.iter())
        .any(|statement| located_in(statement, &mut |_, here| reached(here)).is_some());
    debug_assert!(
        found || statements.is_empty(),
        "a fault of a body is located at a node or part it writes"
    );
    before
}

/// Where the first of `node` and what it nests that `found` takes is located, in written order:
/// each part handed to it beside its location, and each node, as no part, beside its source.
fn located_in(
    node: &KExpression<'_>,
    found: &mut impl FnMut(Option<&ExpressionPart<'_>>, SourceRef) -> bool,
) -> Option<SourceRef> {
    if found(None, node.source) {
        return Some(node.source);
    }
    node.parts.iter().find_map(|part| {
        let here = part.span.map_or(node.source, |span| SourceRef {
            span,
            file: node.source.file,
        });
        located_at(&part.value, here, found)
    })
}

/// [`located_in`] for one part located at `here`. A nested node's own source is nearer than
/// `here`; a container's items carry none, so they are located at `here`.
fn located_at(
    part: &ExpressionPart<'_>,
    here: SourceRef,
    found: &mut impl FnMut(Option<&ExpressionPart<'_>>, SourceRef) -> bool,
) -> Option<SourceRef> {
    if found(Some(part), here) {
        return Some(here);
    }
    match part {
        ExpressionPart::Expression(node)
        | ExpressionPart::SigiledTypeExpr(node)
        | ExpressionPart::RecordType(node)
        | ExpressionPart::QuotedExpression(node)
        | ExpressionPart::MarkedUse(_, node)
        | ExpressionPart::FilledUse(_, _, node) => located_in(node, found),
        ExpressionPart::ListLiteral(items) => items
            .iter()
            .find_map(|item| located_at(item.part(), here, found)),
        ExpressionPart::Template(template) => {
            (template.slots.iter()).find_map(|slot| located_at(slot.part(), here, found))
        }
        ExpressionPart::DictLiteral(pairs) => pairs.iter().find_map(|(key, value)| {
            located_at(key, here, found).or_else(|| located_at(value, here, found))
        }),
        ExpressionPart::RecordLiteral(fields) => fields
            .iter()
            .find_map(|(_, value)| located_at(value, here, found)),
        ExpressionPart::Keyword(_)
        | ExpressionPart::Identifier(_)
        | ExpressionPart::Type(_)
        | ExpressionPart::MarkedName(..)
        | ExpressionPart::Splice(_)
        | ExpressionPart::Literal(_) => None,
    }
}

/// Call `visit` on every part within `node`, at any depth, in written order.
#[cfg(test)]
pub(in crate::scope) fn each_part_within<'a>(
    node: &'a KExpression<'a>,
    visit: &mut impl FnMut(&'a ExpressionPart<'a>),
) {
    for part in node.parts.iter() {
        each_part_in(&part.value, visit);
    }
}

/// [`each_part_within`] for one part.
#[cfg(test)]
fn each_part_in<'a>(part: &'a ExpressionPart<'a>, visit: &mut impl FnMut(&'a ExpressionPart<'a>)) {
    visit(part);
    match part {
        ExpressionPart::Expression(node)
        | ExpressionPart::SigiledTypeExpr(node)
        | ExpressionPart::RecordType(node)
        | ExpressionPart::QuotedExpression(node)
        | ExpressionPart::MarkedUse(_, node)
        | ExpressionPart::FilledUse(_, _, node) => each_part_within(node, visit),
        ExpressionPart::ListLiteral(items) => {
            for item in items.iter() {
                each_part_in(item.part(), visit);
            }
        }
        ExpressionPart::Template(template) => {
            for slot in template.slots.iter() {
                each_part_in(slot.part(), visit);
            }
        }
        ExpressionPart::DictLiteral(pairs) => {
            for (key, value) in pairs.iter() {
                each_part_in(key, visit);
                each_part_in(value, visit);
            }
        }
        ExpressionPart::RecordLiteral(fields) => {
            for (_, value) in fields.iter() {
                each_part_in(value, visit);
            }
        }
        ExpressionPart::Keyword(_)
        | ExpressionPart::Identifier(_)
        | ExpressionPart::Type(_)
        | ExpressionPart::MarkedName(..)
        | ExpressionPart::Splice(_)
        | ExpressionPart::Literal(_) => {}
    }
}
