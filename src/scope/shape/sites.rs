//! A body's **sites**: each of its own parts and nodes, numbered in program order. A [`Site`] is an
//! index into its shape's table, plain data that crosses a park and resolves back to its part
//! through the shape, so two builds of one text agree on every site however their parts are laid in
//! memory. Sites of two shapes never compare.
//!
//! The table stops where the builder enters a nested body: a callable's or a module's, a `MATCH`
//! arm's, a quote's code, and the block the pairwise rewrite hoists operands into. Such a body is
//! one part here, and its own table numbers what it holds. What of it the enclosing body evaluates
//! is that body's: a callable's body written as no quote, and the parts a composing quote owns. A
//! part reached twice — an operand the rewrite hoists stays where it is written — and a
//! node and its first part, which may share an address, take one site.

use std::ops::Range;

use crate::memory::{
    BumpAllocator, BumpBackedMap, BumpBackedSet, BumpVec, Lays, bump_set, bump_table, collect,
};
use crate::parse::{ExpressionPart, KExpression, Role};

use super::super::keyed::KeyedEntry;

/// A part's or a node's place among its shape's sites.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Site(pub(in crate::scope) u32);

impl Site {
    /// Its index into its shape's table.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl KeyedEntry for Site {
    type Key = Site;

    fn key(&self) -> Site {
        *self
    }
}

/// What a site names: a part, or a whole node no part shares an address with.
#[derive(Clone, Copy)]
pub enum Located<'graph> {
    Part(&'graph ExpressionPart<'graph>),
    Node(&'graph KExpression<'graph>),
}

/// One body's sites: each site by the address of what it names, and what each names.
#[derive(Clone, Copy)]
pub struct Sites<'graph> {
    by_address: &'graph [(usize, Site)],
    located: &'graph [Located<'graph>],
    /// Each statement's first site: a statement's sites run up to the next statement's first.
    starts: &'graph [Site],
}

impl<'graph> Sites<'graph> {
    /// A body with no statements.
    pub(in crate::scope) const EMPTY: Self = Sites {
        by_address: &[],
        located: &[],
        starts: &[],
    };

    /// The sites of `statements`, laid through `lay`; `block` says which nodes are blocks the
    /// pairwise rewrite built, each a body of its own.
    pub(in crate::scope) fn of<'x>(
        lay: impl Lays<'graph>,
        scratch: BumpAllocator<'x>,
        statements: &'graph [KExpression<'graph>],
        block: &'x dyn Fn(&KExpression<'graph>) -> bool,
    ) -> Self {
        let mut numbering = Numbering {
            block,
            located: BumpVec::new_in(scratch),
            by_address: BumpVec::new_in(scratch),
            numbered: bump_table(scratch),
            nodes: bump_set(scratch),
            parts: bump_set(scratch),
        };
        let mut starts = BumpVec::with_capacity_in(statements.len(), scratch);
        for node in statements {
            starts.push(Site(numbering.located.len() as u32));
            numbering.node(node);
        }
        numbering.by_address.sort_unstable();
        Sites {
            by_address: collect(lay, numbering.by_address.iter().copied()),
            located: collect(lay, numbering.located.iter().copied()),
            starts: collect(lay, starts.iter().copied()),
        }
    }

    /// The site of `part`, one of this body's own.
    pub fn site(&self, part: &ExpressionPart<'_>) -> Site {
        self.at(std::ptr::from_ref(part).addr())
    }

    /// The site of a whole node — its parts run's address, which every copy of the node shares.
    pub fn site_of_node(&self, node: &KExpression<'_>) -> Site {
        self.at(node.parts.as_ptr().addr())
    }

    /// The site of `part` where it is this body's own.
    pub fn find(&self, part: &ExpressionPart<'_>) -> Option<Site> {
        self.find_at(std::ptr::from_ref(part).addr())
    }

    /// The site of `node` where it is this body's own.
    pub fn find_node(&self, node: &KExpression<'_>) -> Option<Site> {
        self.find_at(node.parts.as_ptr().addr())
    }

    /// The site of whatever this body's statements hold at `address`.
    #[cfg(test)]
    pub fn find_at_address(&self, address: usize) -> Option<Site> {
        self.find_at(address)
    }

    /// The index of the statement holding `site`.
    pub fn statement_of(&self, site: Site) -> usize {
        debug_assert!(site.index() < self.located.len(), "a site of this shape");
        self.starts.partition_point(|start| *start <= site) - 1
    }

    /// What each site of the statement `index` names, in program order.
    pub fn of_statement(&self, index: usize) -> &'graph [Located<'graph>] {
        let sites = self.run_of(index);
        &self.located[sites.start.index()..sites.end.index()]
    }

    /// The sites of the statement `index`: from its first up to the next statement's first.
    pub fn run_of(&self, index: usize) -> Range<Site> {
        let end = Site(self.located.len() as u32);
        self.starts[index]..self.starts.get(index + 1).copied().unwrap_or(end)
    }

    /// What `site` names.
    pub fn located(&self, site: Site) -> Located<'graph> {
        debug_assert!(site.index() < self.located.len(), "a site of this shape");
        self.located[site.index()]
    }

    /// The address `site` names, which the searches through a statement compare against.
    pub(in crate::scope) fn address(&self, site: Site) -> usize {
        match self.located(site) {
            Located::Part(part) => std::ptr::from_ref(part).addr(),
            Located::Node(node) => node.parts.as_ptr().addr(),
        }
    }

    /// How many sites the body has.
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.located.len()
    }

    /// Every site of the body, in program order.
    #[cfg(test)]
    pub fn all(&self) -> impl Iterator<Item = Site> {
        (0..self.located.len() as u32).map(Site)
    }

    fn at(&self, address: usize) -> Site {
        self.find_at(address)
            .expect("a part or node of this shape's statements")
    }

    fn find_at(&self, address: usize) -> Option<Site> {
        (self
            .by_address
            .binary_search_by_key(&address, |(at, _)| *at))
        .ok()
        .map(|at| self.by_address[at].1)
    }
}

/// [`Sites::of`]'s walk: what it has numbered, and what it has walked into.
struct Numbering<'graph, 'x> {
    block: &'x dyn Fn(&KExpression<'graph>) -> bool,
    located: BumpVec<'x, Located<'graph>>,
    by_address: BumpVec<'x, (usize, Site)>,
    numbered: BumpBackedMap<'x, usize, Site>,
    nodes: BumpBackedSet<'x, usize>,
    parts: BumpBackedSet<'x, usize>,
}

impl<'graph> Numbering<'graph, '_> {
    /// Number `located` at `address`, unless something there already is.
    fn number(&mut self, address: usize, located: Located<'graph>) {
        if !self.numbered.contains_key(&address) {
            let site = Site(self.located.len() as u32);
            self.numbered.insert(address, site);
            self.located.push(located);
            self.by_address.push((address, site));
        }
    }

    /// Number `node` and each part of it that is this body's own, by its form's roles.
    fn node(&mut self, node: &'graph KExpression<'graph>) {
        let address = node.parts.as_ptr().addr();
        if !self.nodes.insert(address) {
            return;
        }
        self.number(address, Located::Node(node));
        let slots = node.written_slots();
        let mut roles = node.cache().builtin_shape().map(|form| form.roles());
        for (index, part) in node.parts.iter().enumerate() {
            let role = roles.as_mut().and_then(|roles| roles.next());
            match (role, &part.value) {
                (Some(Role::Body(kind)), body)
                    if !kind.is_callable()
                        || matches!(body, ExpressionPart::QuotedExpression(_)) =>
                {
                    self.alone(body);
                }
                (Some(Role::Branches(_)), arms @ ExpressionPart::DictLiteral(pairs)) => {
                    self.alone(arms);
                    for (guard, arm) in pairs.iter() {
                        self.part(guard, true);
                        self.alone(arm);
                    }
                }
                (_, part) => self.part(part, slots.at(index)),
            }
        }
    }

    /// Number `part` alone: `false` where it was already.
    fn alone(&mut self, part: &'graph ExpressionPart<'graph>) -> bool {
        let address = std::ptr::from_ref(part).addr();
        if !self.parts.insert(address) {
            return false;
        }
        // A node's first part may share the node's address: the part is what the site names.
        match self.numbered.get(&address) {
            Some(&site) => self.located[site.index()] = Located::Part(part),
            None => self.number(address, Located::Part(part)),
        }
        true
    }

    /// Number `part` and what it holds of this body's own; `written` where a builtin reads its
    /// quotes as syntax of the code around them.
    fn part(&mut self, part: &'graph ExpressionPart<'graph>, written: bool) {
        if !self.alone(part) {
            return;
        }
        match part {
            // A quote value's code is a body of its own, but one that composes holds no statement:
            // its parts are read where it is written.
            ExpressionPart::QuotedExpression(node) if !written => {
                if node.composes() {
                    self.number(node.parts.as_ptr().addr(), Located::Node(node));
                    node.each_owned(&mut |owned| {
                        self.alone(owned);
                    });
                }
            }
            ExpressionPart::Expression(node) if (self.block)(node) => {}
            ExpressionPart::Expression(node)
            | ExpressionPart::SigiledTypeExpr(node)
            | ExpressionPart::RecordType(node)
            | ExpressionPart::QuotedExpression(node)
            | ExpressionPart::MarkedUse(_, node)
            | ExpressionPart::FilledUse(_, _, node) => self.node(node),
            ExpressionPart::ListLiteral(items) => items
                .iter()
                .for_each(|item| self.part(item.part(), written)),
            ExpressionPart::Template(template) => template
                .slots
                .iter()
                .for_each(|slot| self.part(slot.part(), written)),
            ExpressionPart::DictLiteral(pairs) => {
                for (key, value) in pairs.iter() {
                    self.part(key, written);
                    self.part(value, written);
                }
            }
            ExpressionPart::RecordLiteral(fields) => fields
                .iter()
                .for_each(|(_, value)| self.part(value, written)),
            ExpressionPart::Keyword(_)
            | ExpressionPart::Identifier(_)
            | ExpressionPart::Type(_)
            | ExpressionPart::MarkedName(..)
            | ExpressionPart::Splice(_)
            | ExpressionPart::Literal(_) => {}
        }
    }
}
