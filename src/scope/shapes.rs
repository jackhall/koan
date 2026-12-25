//! The **shape table**: every shape one load builds, by [`Segment`], beside where each sits in the
//! body enclosing it. It is laid once, where the root's shape is built, and every fact of the text
//! that spans bodies — where an unknown binds, the levels a chain numbers its type names at, the
//! layout a closure carries — is read through it, so no shape needs a pointer to any other. A step
//! reads it through [`Code`], built per step at the step's own lifetime, so what a cell parks names a
//! segment or a site rather than a shape.
//!
//! See [README.md § Load-time types](README.md#load-time-types).

use crate::memory::{
    BumpAllocator, BumpBackedMap, BumpVec, ProgramBrand, Writer, bump_table, collect,
};
use crate::parse::{
    ExpressionPart, KEYWORDS, KExpression, QuantifierEntry, Role, quantifier_entries,
};
use crate::source::SourceRef;
use crate::symbols::{BinderSymbol, SymbolInterner, TypeSymbol};
use crate::values::{Chain, Knotted};

use super::builtins::Builtins;
use super::facts::{Address, UnitId, Unknown};
use super::groups::Claims;
use super::question::free_variables;
use super::shape::{
    BodyShape, Candidate, CaptureChain, CaptureSlot, CaptureSource, ComponentIndex, Coordinate,
    Lands, PathId, Position, Segment, ShapeError, ShapeKind, Site, Slot, Target, UnitIndex, follow,
    source_of,
};
use super::signature::declare_quantifiers;
use super::tree::{Leaf, Tree};
use super::typed::{
    AsWritten, Handoff, PathEntry, Resolution, Static, StaticType, Unwalked, ViewSlots,
};
use crate::type_lattice::{Parametric, Variable};

mod memos;
mod tails;

use memos::Memos;
pub use tails::CallSite;
use tails::Tails;

/// What a step reads shapes through, at the step's own lifetime `'step`: the shape table of the base
/// its cell's chain rests on. Built per step from the cell's depot reference; what crosses a park
/// holds a segment or a site instead, so keeping one past the step does not compile:
///
/// ```compile_fail
/// use koan::memory::{Writer, resident};
/// use koan::scope::Code;
///
/// fn keep<'here>(writer: Writer<'here, '_>, code: Code<'_>) -> &'here Code<'here> {
///     resident(writer, code)
/// }
/// ```
#[derive(Clone, Copy)]
pub struct Code<'step>(&'step Shapes<'step>);

impl<'step> Code<'step> {
    /// The code `shapes` holds.
    pub fn of(shapes: &'step Shapes<'step>) -> Self {
        Code(shapes)
    }

    /// The shape at `segment`.
    pub fn shape(&self, segment: Segment) -> &'step BodyShape<'step> {
        self.0.shape_at(segment)
    }

    /// The shape table itself.
    pub fn shapes(&self) -> &'step Shapes<'step> {
        self.0
    }
}

/// Every shape one load built, by segment, and each one's place in its encloser.
#[derive(Clone, Copy)]
pub struct Shapes<'graph> {
    /// Each shape, at its segment. The root seals last, so it is the last.
    bodies: &'graph [&'graph BodyShape<'graph>],
    /// Each shape's encloser and the statement of it the shape sits in, at its segment: `None` for
    /// the root.
    parents: &'graph [Option<(Segment, u32)>],
    /// Each shape's levels, at its segment.
    levels: &'graph [Levels<'graph>],
    /// Each shape's tail-call facts, at its segment.
    tails: &'graph [Tails<'graph>],
    /// Each shape's digest memo facts, at its segment.
    memos: &'graph [Memos<'graph>],
    /// Every node the operator-run rewrite built, by its parts address, sorted, beside the written
    /// node it stands for.
    origins: &'graph [(usize, Origin<'graph>)],
    /// The syntax code built alone was built from: its root's written node. `None` for a program.
    syntax: Option<KExpression<'graph>>,
}

/// The written node a node the operator-run rewrite built stands for: the node it rebuilt over a
/// rewritten part, or the operator run it was chained from. A shape's statements are its written
/// statements but where the rewrite built a node, so a site in one is found in the syntax it came
/// from through this.
#[derive(Clone, Copy, Debug)]
pub enum Origin<'graph> {
    Rebuilt(KExpression<'graph>),
    Run(KExpression<'graph>),
}

/// A lexical variable's level along the lexical chain of bodies that declares it, as a type node
/// numbers it. Not a position on a walk's chain.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct LexicalLevel(usize);

impl LexicalLevel {
    /// The level a lattice node spells.
    pub fn of_node(level: usize) -> Self {
        LexicalLevel(level)
    }

    /// The level to spell in a lattice node.
    pub fn node_level(self) -> usize {
        self.0
    }
}

/// The levels one shape numbers along its chain.
#[derive(Clone, Copy)]
struct Levels<'graph> {
    /// Each run-bound type name the shape declares, by level, beside where its activation holds
    /// it: its own `FOR ALL` names in written order, its other type names in slot order, then its
    /// captures naming a type that no body around it binds — every one at a chain root, and at a
    /// quote's code each one its `EVAL` or its entry binds.
    homes: &'graph [(LexicalLevel, Target)],
    /// [`homes`](Self::homes) by where the activation holds each name, sorted.
    levels_by_home: &'graph [(Target, LexicalLevel)],
    /// The level of each of [`BodyShape::spelled`]'s paths, parallel to it: `None` for one that
    /// names no identity.
    paths: &'graph [Option<usize>],
    /// A callable's, a `MODULE` body's or a written quote's code's closure layout past its builder
    /// captures: each run-bound type name of the bodies around it on its chain that is bound when
    /// its birth runs, by level, beside where the birth reads it in the activation around it.
    layout: &'graph [(LexicalLevel, Coordinate)],
}

impl Levels<'_> {
    /// Where the activation holds the name at `level`, where the shape declares it: its homes'
    /// levels run on from the first.
    fn home(&self, level: LexicalLevel) -> Option<Target> {
        let (base, _) = self.homes.first()?;
        let (_, home) = self.homes.get(level.0.checked_sub(base.0)?)?;
        Some(*home)
    }
}

impl<'graph> Shapes<'graph> {
    /// The table of a load that built no shape.
    pub const EMPTY: Self = Shapes {
        bodies: &[],
        parents: &[],
        levels: &[],
        tails: &[],
        memos: &[],
        origins: &[],
        syntax: None,
    };

    /// The shapes of a program's top-level statements and of every body nested in them.
    pub fn of_program<X: Knotted>(
        brand: ProgramBrand<'graph>,
        statements: &[KExpression<'graph>],
        builtins: &Builtins<'_, X>,
        types: &Chain<'graph, 'graph, 'graph, '_>,
        symbols: &SymbolInterner,
        scratch: BumpAllocator<'_>,
    ) -> Result<&'graph Shapes<'graph>, ShapeError<'graph>> {
        super::shape::build_program(brand, statements, builtins, types, symbols, scratch)
    }

    /// The shapes of code composed at run time, built alone under the program's `claims`: see
    /// [`build::code`](super::shape::build_code).
    pub(crate) fn of_code<X: Knotted>(
        brand: ProgramBrand<'graph>,
        syntax: (&KExpression<'graph>, &[BinderSymbol]),
        claims: &'graph Claims<'graph>,
        builtins: &Builtins<'_, X>,
        types: &Chain<'graph, 'graph, 'graph, '_>,
        symbols: &SymbolInterner,
        scratch: BumpAllocator<'_>,
    ) -> &'graph Shapes<'graph> {
        super::shape::build_code(brand, syntax, claims, builtins, types, symbols, scratch)
    }

    /// The table over `bodies` and `parents`, its levels numbered along each chain, beside the
    /// rewrite's `origins` and, for code built alone, the `syntax` it was built from.
    pub(super) fn laid(
        writer: Writer<'graph, '_>,
        scratch: BumpAllocator<'_>,
        bodies: &'graph [&'graph BodyShape<'graph>],
        parents: &'graph [Option<(Segment, u32)>],
        origins: &'graph [(usize, Origin<'graph>)],
        syntax: Option<KExpression<'graph>>,
    ) -> Self {
        debug_assert_eq!(bodies.len(), parents.len());
        debug_assert!(
            parents.last().is_some_and(Option::is_none),
            "the root seals last, and has no encloser"
        );
        let mut levels = BumpVec::with_capacity_in(bodies.len(), scratch);
        levels.resize(
            bodies.len(),
            Levels {
                homes: &[],
                levels_by_home: &[],
                paths: &[],
                layout: &[],
            },
        );
        // The root numbers the one chain: a quote's code written in it lies on it too.
        let root = bodies.last().expect("a load builds its root");
        number_chain(writer, scratch, root, &mut levels);
        // A body's encloser seals after it, so walking the segments down lays each encloser's
        // layout before any body nested in it reads it.
        for body in bodies.iter().rev() {
            let nested = parents[body.segment().index() as usize].is_some();
            if matches!(body.kind(), ShapeKind::Callable | ShapeKind::Module)
                || (body.kind() == ShapeKind::Code && nested)
            {
                let table = Table {
                    bodies,
                    parents,
                    levels: &levels,
                };
                let layout = table.layout_of(writer, scratch, body.segment());
                levels[body.segment().index() as usize].layout = layout;
            }
        }
        let mut shapes = Shapes {
            bodies,
            parents,
            levels: collect(writer, levels.iter().copied()),
            tails: &[],
            memos: &[],
            origins,
            syntax,
        };
        let tails = tails::tails(writer, scratch, &shapes);
        shapes.tails = collect(writer, tails.iter().copied());
        let memos = memos::memos(writer, scratch, &shapes);
        shapes.memos = collect(writer, memos.iter().copied());
        shapes
    }

    /// The program's own shape.
    pub fn root(&self) -> &'graph BodyShape<'graph> {
        self.bodies.last().expect("a load builds its root")
    }

    /// The shape at `segment`.
    pub fn shape_at(&self, segment: Segment) -> &'graph BodyShape<'graph> {
        self.bodies[segment.index() as usize]
    }

    /// Every shape, by segment.
    pub fn bodies(&self) -> &'graph [&'graph BodyShape<'graph>] {
        self.bodies
    }

    /// The body enclosing `segment`, and the statement of it `segment` sits in: `None` for the root.
    pub fn parent(&self, segment: Segment) -> Option<(Segment, u32)> {
        self.parents[segment.index() as usize]
    }

    /// The written node the rewrite built `node` from, if it built it; otherwise `node` is written.
    pub fn origin(&self, node: &KExpression<'_>) -> Option<Origin<'graph>> {
        let address = node.parts.as_ptr().addr();
        let at = (self.origins).binary_search_by_key(&address, |(built, _)| *built);
        at.ok().map(|at| self.origins[at].1)
    }

    /// The written node the body at `segment` was built from: the syntax of code built alone at
    /// its root, else the node of the part its encloser records it at. `None` for a program.
    pub fn written(&self, segment: Segment) -> Option<KExpression<'graph>> {
        let Some((encloser, _)) = self.parent(segment) else {
            return self.syntax;
        };
        let encloser = self.shape_at(encloser);
        let site = (encloser.nesting(segment)).expect("an encloser records each body nested in it");
        match encloser.located(site) {
            super::Located::Part(
                ExpressionPart::QuotedExpression(node) | ExpressionPart::Expression(node),
            ) => Some(**node),
            super::Located::Node(node) => Some(*node),
            super::Located::Part(_) => None,
        }
    }

    /// The nearest body at or around `segment` that owns units: the program, a callable or a
    /// quote's code. A block and a `MODULE` or `GROUP` body run inline in their encloser's unit.
    pub fn owner(&self, mut segment: Segment) -> Segment {
        loop {
            match self.shape_at(segment).kind() {
                ShapeKind::Program | ShapeKind::Callable | ShapeKind::Code => return segment,
                ShapeKind::Block | ShapeKind::Module => {
                    segment = self
                        .parent(segment)
                        .expect("an inline body has an encloser")
                        .0;
                }
            }
        }
    }

    /// The type the module `resolution` read the path `entry` of `segment` off writes its own
    /// member at, where a binding of `segment`'s names reads it: the module is a body the callable
    /// reading the path runs, each capture its content composes still what its encloser holds, and
    /// `declared` leaves the member written over names that `segment` reads as the body does.
    pub fn own_member<'a>(
        &self,
        (entry, resolution): (&PathEntry<'_>, &Resolution<'_>),
        segment: Segment,
        (types, scratch): (&Chain<'_, '_, '_, '_>, BumpAllocator<'_>),
        declared: impl FnOnce(Segment, Slot) -> StaticType<'a>,
    ) -> Option<Parametric> {
        let (Tree::Body { body, captures, .. }, None) = (resolution.tree, entry.through) else {
            return None;
        };
        let held = |tree: &Tree<'_>| {
            let bare = matches!(tree, Tree::Leaf(Leaf::Bound { within: None, .. }));
            tree.closed() || bare
        };
        if self.owner(body) != self.owner(segment) || !captures.iter().all(|(_, tree)| held(tree)) {
            return None;
        }
        let (slot, _) = self.shape_at(body).slot(BinderSymbol::Type(entry.label))?;
        let Static::Rigid { value, .. } = declared(body, slot) else {
            return None;
        };
        let alike = |variable: &Variable| match *variable {
            Variable::Lexical { level, .. } => {
                let of = |reader| self.unknown_of_level(reader, LexicalLevel::of_node(level));
                of(body) == of(segment)
            }
            _ => true,
        };
        let variables = free_variables(types, scratch, value.into());
        variables.iter().all(alike).then_some(value)
    }

    /// The unit of `segment` that runs its statement `statement`. An inline body's units keep
    /// records of their own, as an owning body's do.
    pub fn running(&self, segment: Segment, statement: u32) -> UnitId {
        UnitId {
            segment,
            unit: self.shape_at(segment).unit_of_statement(statement as usize),
        }
    }

    /// The unit that births `body`, a callable or a quote's code, or runs it, an inline body:
    /// `None` for the root.
    pub fn birth_unit(&self, body: Segment) -> Option<UnitId> {
        let (parent, statement) = self.parent(body)?;
        Some(self.running(parent, statement))
    }

    /// The unit whose record holds the facts of the slot `slot` of `segment`: the unit binding it.
    pub fn slot_unit(&self, segment: Segment, slot: Slot) -> UnitId {
        UnitId {
            segment,
            unit: self.shape_at(segment).unit_of_slot(slot),
        }
    }

    /// The body `hops` enclosers out from `segment`: `None` past the root.
    pub fn up(&self, mut segment: Segment, hops: u32) -> Option<Segment> {
        for _ in 0..hops {
            segment = self.parent(segment)?.0;
        }
        Some(segment)
    }

    /// The unknown `unknown` reads, where it is a capture crossing into a quote's code: the name
    /// its source reads where the code is born. A module binder's capture carries the module its
    /// source holds, so a binding of the source gives the capture's carried type.
    pub fn crossed(&self, unknown: Unknown) -> Option<Unknown> {
        let Address::Capture(capture) = unknown.at else {
            return None;
        };
        let shape = self.shape_at(unknown.segment);
        if shape.kind() != ShapeKind::Code {
            return None;
        }
        let CaptureSource::Read(Coordinate::Activation { hops, target }) =
            shape.captures()[capture.index()].source
        else {
            return None;
        };
        let born = self.up(self.parent(unknown.segment)?.0, hops)?;
        Some(Unknown {
            segment: born,
            at: target.into(),
        })
    }

    /// Whether `outer` is `inner` or a body around it. A body's segment exceeds every body's it
    /// encloses ([`Segment`]), so the walk up stops once it reaches `outer`'s segment.
    pub fn encloses(&self, outer: Segment, mut inner: Segment) -> bool {
        while inner < outer {
            match self.parent(inner) {
                Some((parent, _)) => inner = parent,
                None => return false,
            }
        }
        inner == outer
    }

    /// How many bodies enclose `segment`: `0` for the root.
    pub fn depth(&self, mut segment: Segment) -> usize {
        let mut depth = 0;
        while let Some((parent, _)) = self.parent(segment) {
            segment = parent;
            depth += 1;
        }
        depth
    }
}

/// Where an unknown binds: its body's depth on the chain, the body, and the unit there. Two sites on
/// one chain order as the binding does — an outer body before an inner one, and in one body its entry
/// before its units in order — so a frontier's seam is the latest of its members' sites.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct BindSite {
    pub depth: u32,
    pub segment: Segment,
    pub unit: UnitIndex,
}

impl Shapes<'_> {
    /// Where `unknown` binds. A callable's parameter, `FOR ALL` name or `:Type` parameter, a
    /// block's parameter — a `USING … SCOPE` block's surfaced name, an arm's `it` — and a quote's
    /// code's capture bind at that body's entry; a local or a type binder at the unit that binds
    /// it; an inline holder at the unit holding its site.
    pub fn bind_site(&self, unknown: Unknown) -> BindSite {
        let segment = unknown.segment;
        let declaring = self.shape_at(segment);
        let at = |segment, unit| BindSite {
            depth: self.depth(segment) as u32,
            segment,
            unit,
        };
        let slot = match unknown.at {
            Address::Capture(_) => return at(segment, UnitIndex::ENTRY),
            Address::Held(site) => return at(segment, declaring.unit_of_site(site)),
            Address::Part(_) => unreachable!("a part binds where the binder it is read off does"),
            Address::Slot(slot) => slot,
        };
        match declaring.position_of(slot) == Position::PARAMETER {
            true => at(segment, UnitIndex::ENTRY),
            false => at(segment, declaring.unit_of_slot(slot)),
        }
    }
}

impl Shapes<'_> {
    /// Each run-bound type name `segment` declares, by level, beside where its activation holds it.
    pub fn homes(&self, segment: Segment) -> &[(LexicalLevel, Target)] {
        self.levels[segment.index() as usize].homes
    }

    /// Where `segment`'s activation holds the run-bound type name at `level`, where it declares it.
    pub fn home(&self, segment: Segment, level: LexicalLevel) -> Option<Target> {
        self.levels[segment.index() as usize].home(level)
    }

    /// The unknown the run-bound type name at `level` is, read from `segment`: the first body
    /// outward from it that homes the level.
    pub fn unknown_of_level(&self, mut segment: Segment, level: LexicalLevel) -> Option<Unknown> {
        loop {
            if let Some(target) = self.home(segment, level) {
                return Some(Unknown {
                    segment,
                    at: target.into(),
                });
            }
            segment = self.parent(segment)?.0;
        }
    }

    /// Whether the run-bound type name at `level`, read from `segment`, is a type binder the first
    /// body outward holding it in a slot of its own declares: a declaration the load left unknown,
    /// which no bound describes, rather than a `FOR ALL` name or a type parameter.
    pub fn declares_type(&self, mut segment: Segment, level: LexicalLevel) -> bool {
        loop {
            match self.home(segment, level) {
                Some(Target::Local(slot)) => {
                    return self.shape_at(segment).declarations(slot).is_some();
                }
                Some(Target::Capture(_)) | None => match self.parent(segment) {
                    Some((parent, _)) => segment = parent,
                    None => return false,
                },
            }
        }
    }

    /// Whether a check over the name `unknown` waits for what gives it its type: a type parameter,
    /// which declares no bound; a declaration the load left unknown; and a name a quote's code
    /// reads from its entry. A callable's `FOR ALL` name, or the one a path in its header stands
    /// for, is known by its bound alone, as a type name a `USING` block surfaces is by what the
    /// module declares it at. A value binder, a value held in place, or a part read off one, is
    /// known by its static type.
    pub fn waits(&self, unknown: Unknown) -> bool {
        let shape = self.shape_at(unknown.segment);
        let slot = match unknown.at {
            Address::Slot(slot) => slot,
            Address::Capture(_) => return true,
            Address::Held(_) | Address::Part(_) => return shape.kind() == ShapeKind::Code,
        };
        match shape.slot_name(slot) {
            BinderSymbol::Type(name) => {
                let surfaced = shape.kind() == ShapeKind::Block
                    && shape.position_of(slot) == Position::PARAMETER;
                !surfaced && shape.head_read(slot).is_none() && group_entry(shape, name).is_none()
            }
            _ => shape.kind() == ShapeKind::Code,
        }
    }

    /// Whether a call or an `EVAL`'s entry gives the value binder `binder` what it holds: a
    /// callable's parameter, or a name of a quote's code. An arm's `it` and a `LET` hold what
    /// the body around them reads. A capture is minted a binder only in a quote's code, whose
    /// entry fills it.
    pub fn given(&self, binder: Unknown) -> bool {
        let shape = self.shape_at(binder.segment);
        match (shape.kind(), binder.at) {
            _ if self.entered(binder) => true,
            (ShapeKind::Callable, Address::Slot(slot)) => {
                shape.position_of(slot) == Position::PARAMETER
            }
            _ => false,
        }
    }

    /// Whether an `EVAL`'s entry gives the value binder `binder` what it holds: a name of a quote's
    /// code, or a capture of one.
    pub fn entered(&self, binder: Unknown) -> bool {
        self.shape_at(binder.segment).kind() == ShapeKind::Code
            || matches!(binder.at, Address::Capture(_))
    }

    /// Whether a quote's code lies between `segment` and the body `home` around it: the code's
    /// entry gives it what that body holds.
    pub fn enters_code(&self, mut segment: Segment, home: Segment) -> bool {
        while segment != home {
            if self.shape_at(segment).kind() == ShapeKind::Code {
                return true;
            }
            match self.parent(segment) {
                Some((parent, _)) => segment = parent,
                None => return false,
            }
        }
        false
    }

    /// Whether the run-bound type name at `level`, read from `segment`, is one a callable's `FOR
    /// ALL` group declares, whose bound the program may write.
    pub fn declares_quantified(&self, segment: Segment, level: LexicalLevel) -> bool {
        (self.unknown_of_level(segment, level)).is_some_and(|unknown| self.quantified(unknown))
    }

    /// Whether `unknown` is a name a callable's `FOR ALL` group declares.
    pub fn quantified(&self, unknown: Unknown) -> bool {
        let Address::Slot(slot) = unknown.at else {
            return false;
        };
        let shape = self.shape_at(unknown.segment);
        match shape.slot_name(slot) {
            BinderSymbol::Type(name) => group_entry(shape, name).is_some(),
            _ => false,
        }
    }

    /// The bound the run-bound type name at `level`, read from `segment`, was written with: the
    /// first body outward that declares it in a slot of its own, its callable's `FOR ALL` group
    /// entry. `None` for a name written with no bound, and for one no callable's group declares.
    pub fn written_bound(&self, mut segment: Segment, level: LexicalLevel) -> Option<AsWritten> {
        let declared = loop {
            match self.home(segment, level) {
                Some(Target::Local(slot)) => break (self.shape_at(segment), slot),
                Some(Target::Capture(_)) | None => segment = self.parent(segment)?.0,
            }
        };
        let (shape, slot) = declared;
        let BinderSymbol::Type(name) = shape.slot_name(slot) else {
            return None;
        };
        let entry = group_entry(shape, name)?;
        match entry.bound? {
            ExpressionPart::Type(name) => Some(AsWritten::Name(*name)),
            ExpressionPart::Expression(node) | ExpressionPart::SigiledTypeExpr(node) => {
                Some(AsWritten::Source(node.source))
            }
            _ => None,
        }
    }

    /// The level of the run-bound type name `address` of `segment`; `None` for any other address.
    pub fn level(&self, segment: Segment, address: Address) -> Option<LexicalLevel> {
        let target = match address {
            Address::Slot(slot) => Target::Local(slot),
            Address::Capture(capture) => Target::Capture(capture),
            Address::Held(_) | Address::Part(_) => return None,
        };
        let by_home = self.levels[segment.index() as usize].levels_by_home;
        let at = by_home
            .binary_search_by_key(&target, |(home, _)| *home)
            .ok()?;
        Some(by_home[at].1)
    }

    /// The level of the path `segment`'s types spell at index `index` of [`BodyShape::spelled`];
    /// [`Unwalked`] where it names no identity: its root lands past the chain, where no binding is
    /// written in.
    pub fn path_level(&self, segment: Segment, index: usize) -> Result<usize, Unwalked> {
        self.levels[segment.index() as usize].paths[index].ok_or(Unwalked::outside_a_walk())
    }

    /// The chain root `segment` lies on: the program, or the composed code it lies in.
    pub fn chain_root(&self, mut segment: Segment) -> Segment {
        while let Some((parent, _)) = self.parent(segment) {
            segment = parent;
        }
        segment
    }
}

/// Number the chain `root` roots: each shape's names after its encloser's, siblings alike, then
/// each spelled path identity past every name level, in first-spelling order over the chain's
/// shapes in program order. An expression written in place is its shape's own: a quote and the
/// bodies traced from its code spell one site, and each evaluates it apart.
fn number_chain<'graph>(
    writer: Writer<'graph, '_>,
    scratch: BumpAllocator<'_>,
    root: &'graph BodyShape<'graph>,
    levels: &mut BumpVec<'_, Levels<'graph>>,
) {
    let mut order = BumpVec::new_in(scratch);
    let top = number_names(writer, scratch, root, true, 0, levels, &mut order);
    // Each path identity's index, handed out in first-spelling order.
    let mut identities: BumpBackedMap<'_, PathId<'graph>, usize> = bump_table(scratch);
    for shape in order.iter() {
        let mut paths = BumpVec::with_capacity_in(shape.spelled().len(), scratch);
        for spelled in shape.spelled() {
            paths.push(spelled.id.map(|id| {
                let next = identities.len();
                top + *identities.entry(id).or_insert(next)
            }));
        }
        levels[shape.segment().index() as usize].paths = collect(writer, paths.iter().copied());
    }
}

/// Number the names `shape` declares from `base`, then each shape nested in it on its chain from
/// past them; `order` gathers the chain's shapes in program order. Returns the first level past
/// every name level of the subtree.
fn number_names<'graph>(
    writer: Writer<'graph, '_>,
    scratch: BumpAllocator<'_>,
    shape: &'graph BodyShape<'graph>,
    root: bool,
    base: usize,
    levels: &mut BumpVec<'_, Levels<'graph>>,
    order: &mut BumpVec<'_, &'graph BodyShape<'graph>>,
) -> usize {
    order.push(shape);
    let mut homes = BumpVec::new_in(scratch);
    let mut own = BumpVec::new_in(scratch);
    if let Some(form) = shape.form() {
        own_quantifiers(form, &mut own);
    }
    let slot_of = |name| shape.slot(name).map(|(slot, _)| slot);
    for name in own.iter() {
        if let Some(slot) = slot_of(*name) {
            homes.push(Target::Local(slot));
        }
    }
    for index in 0..shape.slots() {
        let slot = Slot(index as u32);
        let name = shape.slot_name(slot);
        if matches!(name, BinderSymbol::Type(_)) && !own.contains(&name) {
            homes.push(Target::Local(slot));
        }
    }
    // A type name a quote's code reads through `$` is the name it reads; one bound at the code's
    // entry or by its `EVAL` is the code's own.
    for (index, capture) in shape.captures().iter().enumerate() {
        let entered = match capture.source {
            CaptureSource::Read(_) | CaptureSource::Member { .. } => root,
            CaptureSource::Hole
            | CaptureSource::Offered
            | CaptureSource::Returned
            | CaptureSource::Entry { .. } => true,
        };
        if entered && matches!(capture.name, BinderSymbol::Type(_)) {
            homes.push(Target::Capture(CaptureSlot(index as u32)));
        }
    }
    let next = base + homes.len();
    let laid = writer.fill(homes.len(), |index| {
        (LexicalLevel(base + index), homes[index])
    });
    let mut by_home = BumpVec::with_capacity_in(homes.len(), scratch);
    by_home.extend(laid.iter().map(|(level, home)| (*home, *level)));
    by_home.sort_unstable();
    let shape_levels = &mut levels[shape.segment().index() as usize];
    shape_levels.homes = laid;
    shape_levels.levels_by_home = collect(writer, by_home.iter().copied());
    let mut deepest = next;
    for (_, nested) in shape.nested_shapes() {
        let past = number_names(writer, scratch, nested, false, next, levels, order);
        deepest = deepest.max(past);
    }
    deepest
}

/// The `FOR ALL` names a callable's `form` writes, in written order.
fn own_quantifiers(form: &KExpression<'_>, into: &mut BumpVec<'_, BinderSymbol>) {
    let Some(shape) = form.cache().builtin_shape() else {
        return;
    };
    for (role, part) in shape.roles().zip(form.parts) {
        if role == Role::Quantifiers {
            declare_quantifiers(&part.value, into);
        }
    }
}

/// Which capture of a body's closure one of its slots holds, by its place among its own kind: the
/// captures the builder resolved, then the type captures the body's [layout](Shapes::layout) lists,
/// then the binder captures its folds add ([`Folds::binders`](super::Folds::binders)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClosureCapture {
    Builder(usize),
    Type(usize),
    Binder(usize),
}

impl Shapes<'_> {
    /// The type captures of `segment`, a callable's, a `MODULE` body's or a written quote's code's:
    /// entry `i` is [`ClosureCapture::Type`] `i`. Empty for any other kind, and for composed code,
    /// which roots a chain of its own.
    pub fn layout(&self, segment: Segment) -> &[(LexicalLevel, Coordinate)] {
        self.levels[segment.index() as usize].layout
    }

    /// Where an activation of `segment` reads the run-bound type name at `level`: its own slot or
    /// capture, a hop per block around it, or a slot of its closure's layout. `None` past the chain
    /// root, and for a level no body around it binds when it runs.
    pub fn coordinate_of(&self, segment: Segment, level: LexicalLevel) -> Option<Coordinate> {
        self.table().coordinate_of(segment, level)
    }

    /// Which capture the closure slot `capture` of `segment` holds.
    pub fn capture_place(&self, segment: Segment, capture: CaptureSlot) -> ClosureCapture {
        let (builders, types) = self.table().closure_parts(segment);
        let at = capture.index();
        if at < builders {
            ClosureCapture::Builder(at)
        } else if at < builders + types {
            ClosureCapture::Type(at - builders)
        } else {
            ClosureCapture::Binder(at - builders - types)
        }
    }

    /// The closure slot of `segment` holding the capture `place`.
    pub fn capture_at(&self, segment: Segment, place: ClosureCapture) -> CaptureSlot {
        self.table().capture_at(segment, place)
    }

    /// How many closure slots a birth of `segment` fills, whose folds add `binders` binder captures.
    pub fn capture_count(&self, segment: Segment, binders: usize) -> usize {
        self.capture_at(segment, ClosureCapture::Binder(binders))
            .index()
    }

    fn table(&self) -> Table<'_, '_> {
        Table {
            bodies: self.bodies,
            parents: self.parents,
            levels: self.levels,
        }
    }
}

/// The shape table's parts, over levels laid or still being laid.
struct Table<'a, 'graph> {
    bodies: &'a [&'graph BodyShape<'graph>],
    parents: &'a [Option<(Segment, u32)>],
    levels: &'a [Levels<'graph>],
}

impl<'graph> Table<'_, 'graph> {
    fn shape_at(&self, segment: Segment) -> &'graph BodyShape<'graph> {
        self.bodies[segment.index() as usize]
    }

    fn parent(&self, segment: Segment) -> Option<(Segment, u32)> {
        self.parents[segment.index() as usize]
    }

    /// The layout of `segment`, a callable, a `MODULE` body or a written quote's code: see
    /// [`Levels::layout`]. Reads the layouts of the bodies around it, which must be laid.
    fn layout_of(
        &self,
        writer: Writer<'graph, '_>,
        scratch: BumpAllocator<'_>,
        segment: Segment,
    ) -> &'graph [(LexicalLevel, Coordinate)] {
        let mut entries = BumpVec::new_in(scratch);
        let (mut holder, mut statement) = self.parent(segment).expect("a nested body has a parent");
        let reader = holder;
        loop {
            let enclosing = self.shape_at(holder);
            let birth = enclosing.unit_of_statement(statement as usize);
            for (level, home) in self.levels[holder.index() as usize].homes {
                let bound = match home {
                    Target::Local(slot) => enclosing.unit_of_slot(*slot) < birth,
                    Target::Capture(_) => true,
                };
                if bound {
                    let read = self
                        .coordinate_of(reader, *level)
                        .expect("a name bound around a birth reads there");
                    entries.push((*level, read));
                }
            }
            let Some(parent) = self.parent(holder) else {
                break;
            };
            (holder, statement) = parent;
        }
        entries.sort_unstable_by_key(|(level, _)| *level);
        collect(writer, entries.iter().copied())
    }

    /// How many builder captures and how many type captures the closure of `segment` holds.
    fn closure_parts(&self, segment: Segment) -> (usize, usize) {
        let types = self.levels[segment.index() as usize].layout.len();
        (self.shape_at(segment).captures().len(), types)
    }

    /// See [`Shapes::capture_at`].
    fn capture_at(&self, segment: Segment, place: ClosureCapture) -> CaptureSlot {
        let (builders, types) = self.closure_parts(segment);
        let at = match place {
            ClosureCapture::Builder(index) => index,
            ClosureCapture::Type(index) => builders + index,
            ClosureCapture::Binder(index) => builders + types + index,
        };
        CaptureSlot(at as u32)
    }

    fn coordinate_of(&self, segment: Segment, level: LexicalLevel) -> Option<Coordinate> {
        let mut at = segment;
        let mut hops = 0;
        loop {
            let levels = &self.levels[at.index() as usize];
            if let Some(home) = levels.home(level) {
                return Some(Coordinate::Activation { hops, target: home });
            }
            let shape = self.shape_at(at);
            match shape.kind() {
                ShapeKind::Block => {
                    at = self.parent(at)?.0;
                    hops += 1;
                }
                ShapeKind::Callable | ShapeKind::Module | ShapeKind::Code => {
                    let index = (levels.layout)
                        .binary_search_by_key(&level, |(held, _)| *held)
                        .ok()?;
                    let capture = self.capture_at(at, ClosureCapture::Type(index));
                    return Some(Coordinate::Activation {
                        hops,
                        target: Target::Capture(capture),
                    });
                }
                ShapeKind::Program => return None,
            }
        }
    }
}

impl CaptureChain for Shapes<'_> {
    type At = Segment;

    fn outward(&self, segment: Segment, hops: u32) -> Option<Segment> {
        self.up(segment, hops)
    }

    fn capture_source(&self, segment: Segment, capture: CaptureSlot) -> CaptureSource {
        Shapes::capture_source(self, segment, capture)
    }

    fn member(&self, segment: Segment, component: ComponentIndex, index: u32) -> Slot {
        self.shape_at(segment).components()[component.index()].members[index as usize]
    }
}

impl Shapes<'_> {
    /// Where `coordinate`, read in `segment`, lands once each capture is followed to its source;
    /// `None` past the chain.
    pub fn follow(&self, segment: Segment, coordinate: Coordinate) -> Option<Lands> {
        follow(self, segment, coordinate, |_, _| ())
    }

    /// Where the capture `capture` of the code shape at `code` is first read in the code's text —
    /// by a mention or a keyworded use spreading it, in `code` or a shape nested in it — written
    /// first: what an `EVAL` names when it refuses that capture unbound. Error path only.
    pub fn first_read(&self, code: Segment, capture: CaptureSlot) -> Option<SourceRef> {
        let reads = |lands: Option<Lands>| {
            matches!(lands,
                Some(Lands::Hole { at, capture: read }
                    | Lands::Offered { at, capture: read }
                    | Lands::Entry { at, capture: read }) if at == code && read == capture)
        };
        let mut first: Option<(usize, SourceRef)> = None;
        let mut pending = vec![self.shape_at(code)];
        while let Some(shape) = pending.pop() {
            pending.extend(shape.nested_shapes().iter().map(|(_, nested)| *nested));
            let segment = shape.segment();
            let mentioned = (shape.mentions().iter())
                .filter(|mention| reads(Some(mention.lands)))
                .map(|mention| mention.site);
            let mentioned = mentioned.filter_map(|site| {
                (shape.body().iter()).find_map(|statement| source_of(shape, statement, site))
            });
            // A keyworded use spreading it, or leaving it as its key's hole, is located at its node.
            let lists = shape.candidate_lists();
            let spread = lists.iter().filter_map(|(site, list)| {
                (list.candidates.iter())
                    .filter_map(|candidate| match candidate {
                        Candidate::Spread(coordinate) => Some(*coordinate),
                        Candidate::One(_) => None,
                    })
                    .chain(list.hole)
                    .any(|coordinate| reads(self.follow(segment, coordinate)))
                    .then(|| shape.node_at(*site).map(|node| node.source))
                    .flatten()
            });
            for at in mentioned.chain(spread) {
                let place = self.shape_at(code).place(at);
                if first.is_none_or(|(first, _)| place < first) {
                    first = Some((place, at));
                }
            }
        }
        first.map(|(_, at)| at)
    }

    /// The source of capture `capture` of `segment`: a builder capture's own, or a type capture
    /// of its layout, which reads its coordinate outside. A binder capture has none: the folds say
    /// what it reads.
    pub fn capture_source(&self, segment: Segment, capture: CaptureSlot) -> CaptureSource {
        match self.capture_place(segment, capture) {
            ClosureCapture::Builder(index) => self.shape_at(segment).captures()[index].source,
            ClosureCapture::Type(index) => CaptureSource::Read(self.layout(segment)[index].1),
            ClosureCapture::Binder(_) => unreachable!("a binder capture's source is the folds'"),
        }
    }

    /// Whether a frame of the callable `segment` may be born from anywhere: it is written in place,
    /// born in a `MODULE` or `GROUP` body, or named as a value anywhere but a call's head.
    pub fn escapes(&self, segment: Segment) -> bool {
        self.tails[segment.index() as usize].escapes
    }

    /// Every site in the text that calls the callable `segment` or offers it to code, sorted.
    pub fn calls_into(&self, segment: Segment) -> &[CallSite] {
        self.tails[segment.index() as usize].calls
    }

    /// Whether `segment` is a quote's code or nested in one.
    pub fn in_code(&self, segment: Segment) -> bool {
        self.tails[segment.index() as usize].in_code
    }
}

impl<'graph> Shapes<'graph> {
    /// The node of the tail call `shape`'s last statement makes, where `shape` is a callable, a
    /// quote's code or a tail arm's block and the statement is a call by name or a keyworded use.
    pub fn tail_call(
        &self,
        shape: &'graph BodyShape<'graph>,
    ) -> Option<&'graph KExpression<'graph>> {
        tails::tail_call(self, shape)
    }

    /// The callable or quote's code whose tail statement `shape`'s last statement is: `shape`
    /// itself, or for a tail arm's block, the body its `MATCH`, through every tail arm out, ends.
    pub fn tail_owner(
        &self,
        shape: &'graph BodyShape<'graph>,
    ) -> Option<&'graph BodyShape<'graph>> {
        tails::tail_owner(self, shape)
    }

    /// Whether a tail call in `shape`, a callable or a tail arm's block in one, whose callee is
    /// `callee` hops into the frame's own body: a self tail edge of a body whose name does not
    /// escape.
    fn hops(&self, shape: &'graph BodyShape<'graph>, callee: Option<&BodyShape<'graph>>) -> bool {
        let Some(owner) = tails::tail_owner(self, shape) else {
            return false;
        };
        callee.is_some_and(|callee| callee.segment() == owner.segment())
            && !self.escapes(owner.segment())
    }

    /// [`hops`](Self::hops) for a call by name of `head` in `shape`.
    pub fn hops_by_name(
        &self,
        shape: &'graph BodyShape<'graph>,
        head: &ExpressionPart<'_>,
    ) -> bool {
        self.hops(shape, tails::head_callable(self, shape, head))
    }

    /// The site of the name the head `head` of a call by name in `shape` reads as, through any
    /// one-part wrappers: where the text lists the call.
    pub fn head_site(&self, shape: &BodyShape<'graph>, head: &ExpressionPart<'_>) -> Option<Site> {
        Some(shape.site(tails::name_of(shape, head)?))
    }

    /// The parameter of the callable owning `shape` that `part`, read in `shape`, names bare:
    /// `None` for any other part, and where `shape`'s owner is no callable.
    pub fn passed_parameter(
        &self,
        shape: &BodyShape<'graph>,
        part: &'graph ExpressionPart<'graph>,
    ) -> Option<Slot> {
        let owner = self.shape_at(self.owner(shape.segment()));
        (owner.kind() == ShapeKind::Callable)
            .then(|| tails::bare_parameter(shape, owner, part))
            .flatten()
    }

    /// [`hops`](Self::hops) for a keyworded use's candidate at `coordinate` in `shape`.
    pub fn hops_at(&self, shape: &'graph BodyShape<'graph>, coordinate: Coordinate) -> bool {
        self.hops(shape, tails::candidate_callable(self, shape, coordinate))
    }

    /// How many of `segment`'s slots keep a digest memo.
    pub fn digested_count(&self, segment: Segment) -> usize {
        self.memos[segment.index() as usize].digested.len()
    }

    /// Where `slot`'s digest memo sits among `segment`'s, if it keeps one.
    pub fn digested_index(&self, segment: Segment, slot: Slot) -> Option<usize> {
        (self.memos[segment.index() as usize].digested)
            .binary_search(&slot)
            .ok()
    }

    /// Where the captures of the module the `:|` at `site` of `segment` views keep their digest
    /// memos, where it views a module binder read bare.
    pub fn view_slots(&self, segment: Segment, site: Site) -> Option<ViewSlots<'graph>> {
        (self.memos[segment.index() as usize].views)
            .get(site)
            .map(|(_, slots)| *slots)
    }

    /// The digested slots the call of `segment` keyed by `site` passes bare: empty where none.
    pub fn handoffs(&self, segment: Segment, site: Site) -> &'graph [Handoff] {
        (self.memos[segment.index() as usize].handoffs)
            .get(site)
            .map_or(&[], |(_, handed)| *handed)
    }
}

/// The entry of the `FOR ALL` group of the callable `shape` is the body of that declares `name`:
/// `None` where no group of it does, as for a type parameter.
fn group_entry<'graph>(
    shape: &BodyShape<'graph>,
    name: TypeSymbol,
) -> Option<QuantifierEntry<'graph>> {
    let form = shape.form()?;
    let group = form.parts.windows(2).find_map(|pair| match pair[0].value {
        ExpressionPart::Keyword(keyword) if keyword == KEYWORDS.all.symbol() => {
            Some(&pair[1].value)
        }
        _ => None,
    })?;
    quantifier_entries(group).find(|entry| entry.name == Some(name))
}
