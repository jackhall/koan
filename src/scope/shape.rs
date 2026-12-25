//! The **shape**: one per body, built once into program storage and shared by every activation of
//! that body.
//!
//! It holds the body's declared names as one three-channel run — value names first, type names
//! after, and each keyworded definition's registration last, each channel sorted by symbol and
//! each entry at its slot — every mention with its class and coordinate, each bucket declaration's
//! ranking and the ranking each registration carries, each keyworded use's candidate list,
//! the capture layout a callable's closure bindings are born through, the strongly connected
//! components of the body's bindings, the shapes nested in it — found by site, which numbers them
//! in program order ([`sites`]) — the form node a callable's body sits in, and the order its units
//! run in. What it knows of each binder — the body it births, a `LET` binder's right-hand
//! side and annotation, a type binder's declaration node, the registration bound there — is one
//! record per slot. [`build`] is the one builder every kind goes through.
//!
//! A **registration** is a binder no text names: the slot a definition's function is bound to
//! under its bucket key. A keyworded use reaches it by key, through a [`CandidateList`] fixed where
//! the shape is built — the builtin overloads at the key, then each registration visible to the
//! use — and each registration in the list is resolved as an eager read at the use's statement, so
//! captures, components and units treat it as they treat a name.
//!
//! A quote value's code is a [`ShapeKind::Code`] shape nested at the quote's site, built where the
//! program loads. Its captures are its `$` names and `$(…)` uses' registrations, bound where the
//! quote is written, its open holes, its open `\` marks and the type its `EVAL` declares. A
//! keyworded use in it lists the builtin overloads and the code's own registrations, or — under
//! `\(…)` — its key alone, which the `EVAL` running the code offers: a [`Candidate::Spread`], a
//! capture named by the key. An unmarked use's key is also a hole a `USING` fills in the new code
//! it makes: a capture named by the key, kept beside the candidates ([`CandidateList::hole`]) and
//! never one of them. The shape records the holes some use selects from alone, carries its type
//! and, when its code is malformed, the error an `EVAL` of it reports.
//! See [README.md § Quotes](README.md#quotes).
//!
//! A shape holds no cell: it is a function of the text, the builtin table and the operator claims,
//! so it is covariant in its lifetime and shared across threads. Every type fact the load fixes
//! rests in the load's records, read through [`LoadFacts`](super::LoadFacts). See
//! [README.md § Load-time types](README.md#load-time-types).
//!
//! **Visibility** is one comparison, [`Position::sees`]: a binding is visible to a reader whose
//! position is strictly greater than the binding's own. A parameter writes at `0`, statement `i` at
//! `i + 1`, and the body's end is one past its last statement. An eager mention reads at its
//! statement's position and a deferred one at the end.
//!
//! See [README.md § Resolution](README.md#resolution).

use std::fmt;

use super::rigid::spelled_point;
use super::runs::GuardKind;
use crate::memory::BumpAllocator;
use crate::parse::BuiltinShapeId;
use crate::parse::{BodyKind, DefinitionKind, Heads, Role};
use crate::parse::{ExpressionPart, KExpression, KLiteral, KeyElement, Mark, Scope};
use crate::source::SourceRef;
use crate::symbols::{
    BinderSymbol, HeadRead, KeySymbol, KeywordSymbol, Symbol, SymbolInterner, TypeSymbol,
    ValueSymbol,
};
use crate::type_lattice::{
    DeclaredGroup, DeclaredType, Interval, KType, Parametric, Scheme, TypeNode, in_message,
    instantiate_quantified, labelled,
};
use crate::values::{Chain, ContentDigest};

use super::channels::Channels;
use super::groups::GroupFrame;
use super::keyed::{Keyed, KeyedEntry};
use super::typed::{
    AsWritten, Elaboration, ErasingBinder, OpaqueUse, Rebounds, Root, Static, StaticCallable,
    written_or,
};

mod build;
mod sites;

pub use sites::{Located, Site, Sites};

pub(crate) use build::IMPLICIT;
pub(super) use build::{code as build_code, program as build_program};

/// An index into an activation's slot run: value slots first, type slots after, registration slots
/// last.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Slot(pub(crate) u32);

/// An index into a callable's closure bindings.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CaptureSlot(pub(crate) u32);

/// A body's index among the shapes one load builds, assigned in the order the shapes are sealed:
/// distinct per shape, the same in every load of one source text, and unrelated to where the shape
/// lies in memory.
///
/// A body's nested bodies take the indices before its own, in program order, so its index exceeds
/// every body's it encloses, and along one chain indices fall from the root inward. A frontier's
/// cut reads that order ([`Cut`](super::facts::Cut)); a builder numbering any other way breaks
/// every cut.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Segment(pub(crate) u32);

impl Segment {
    /// The index itself.
    pub fn index(self) -> u32 {
        self.0
    }
}

/// An index into the builtin table: values first, types after, overloads last.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct BuiltinIndex(pub(crate) u32);

/// An index into a shape's components.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ComponentIndex(pub(crate) u32);

impl Slot {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl CaptureSlot {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl BuiltinIndex {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl ComponentIndex {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A lexical position within one shape: `0` for a parameter, `i + 1` for statement `i`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Position(pub(crate) u32);

impl Position {
    /// Where every parameter writes.
    pub const PARAMETER: Position = Position(0);

    /// Where statement `index` writes and where its eager mentions read.
    pub fn statement(index: usize) -> Position {
        Position(index as u32 + 1)
    }

    /// The statement that writes here, or `None` for a parameter.
    pub fn statement_index(self) -> Option<usize> {
        (self.0 as usize).checked_sub(1)
    }

    /// Whether a binding declared at `declared` is visible to a reader at this position — the one
    /// visibility comparison.
    pub fn sees(self, declared: Position) -> bool {
        declared < self
    }
}

/// Where a resolved read lands in the activation its hops reach.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Target {
    Local(Slot),
    Capture(CaptureSlot),
}

/// A resolved read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Coordinate {
    /// Through any activation's header: no hops.
    Builtin(BuiltinIndex),
    /// `hops` enclosing block activations out (`0` for the reader's own), then `target` there.
    Activation { hops: u32, target: Target },
}

impl Coordinate {
    /// This coordinate read from a block nested one activation further in.
    pub(crate) fn through_block(self) -> Coordinate {
        match self {
            Coordinate::Builtin(index) => Coordinate::Builtin(index),
            Coordinate::Activation { hops, target } => Coordinate::Activation {
                hops: hops + 1,
                target,
            },
        }
    }
}

/// Whether a mention needs its value where it is read, or only stores or captures it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MentionClass {
    Eager,
    Deferred,
}

/// One identifier or type-name occurrence a body reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mention {
    pub site: Site,
    pub name: BinderSymbol,
    /// The position the mention reads at: its statement's when eager, the shape's end when
    /// deferred.
    pub at: Position,
    pub class: MentionClass,
    pub coordinate: Coordinate,
    /// Where the coordinate lands once each capture is followed to its source.
    pub lands: Lands,
    /// Whether the mention reads a fellow member of the component its own statement binds, with no
    /// callable between: a read the cyclic rule answers from the member's annotation alone.
    pub fellow: bool,
    /// Whether the mention is a call's head: a callable it names is called there, not passed.
    pub head: bool,
}

/// Where a coordinate lands: a builtin, a binder of some body by its slot there, or an open
/// capture of a quote's code: a hole its filling binds, what its `EVAL` gives it (a `\` name it
/// offers, or the type it declares, under the code's name for its result), or a `$` binding
/// composed code carries to its entry. A body is named by `At`: its segment once the shapes are
/// sealed, its level on a chain while one is walked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lands<At = Segment> {
    Builtin(BuiltinIndex),
    Binder { at: At, slot: Slot },
    Hole { at: At, capture: CaptureSlot },
    Offered { at: At, capture: CaptureSlot },
    Entry { at: At, capture: CaptureSlot },
}

impl<At> Lands<At> {
    /// This landing with its body renamed by `rename`.
    pub fn map<To>(self, rename: impl FnOnce(At) -> To) -> Lands<To> {
        match self {
            Lands::Builtin(index) => Lands::Builtin(index),
            Lands::Binder { at, slot } => Lands::Binder {
                at: rename(at),
                slot,
            },
            Lands::Hole { at, capture } => Lands::Hole {
                at: rename(at),
                capture,
            },
            Lands::Offered { at, capture } => Lands::Offered {
                at: rename(at),
                capture,
            },
            Lands::Entry { at, capture } => Lands::Entry {
                at: rename(at),
                capture,
            },
        }
    }
}

/// Bodies a coordinate is followed out through, each named by `At`: the builder's drafts, the
/// sealed shapes, the walk's chain. [`follow`] is the one rule each follows a capture by.
pub trait CaptureChain {
    type At: Copy;

    /// The body `hops` activations out from `at`; `None` past the chain.
    fn outward(&self, at: Self::At, hops: u32) -> Option<Self::At>;

    /// The source of capture `capture` of the body at `at`.
    fn capture_source(&self, at: Self::At, capture: CaptureSlot) -> CaptureSource;

    /// Member `index` of `component` of the body at `at`.
    fn member(&self, at: Self::At, component: ComponentIndex, index: u32) -> Slot;
}

/// Where `coordinate`, read in the body at `at`, lands once each capture is followed to its
/// source, handing `taken` each capture it takes, the one it ends at included; `None` past the
/// chain.
pub fn follow<C: CaptureChain>(
    chain: &C,
    mut at: C::At,
    mut coordinate: Coordinate,
    mut taken: impl FnMut(C::At, CaptureSlot),
) -> Option<Lands<C::At>> {
    loop {
        let (hops, target) = match coordinate {
            Coordinate::Builtin(index) => return Some(Lands::Builtin(index)),
            Coordinate::Activation { hops, target } => (hops, target),
        };
        at = chain.outward(at, hops)?;
        let capture = match target {
            Target::Local(slot) => return Some(Lands::Binder { at, slot }),
            Target::Capture(capture) => capture,
        };
        taken(at, capture);
        match chain.capture_source(at, capture) {
            CaptureSource::Read(inner) => (at, coordinate) = (chain.outward(at, 1)?, inner),
            CaptureSource::Member { component, index } => {
                let outer = chain.outward(at, 1)?;
                let slot = chain.member(outer, component, index);
                return Some(Lands::Binder { at: outer, slot });
            }
            CaptureSource::Hole => return Some(Lands::Hole { at, capture }),
            CaptureSource::Offered | CaptureSource::Returned => {
                return Some(Lands::Offered { at, capture });
            }
            CaptureSource::Entry { .. } => return Some(Lands::Entry { at, capture }),
        }
    }
}

impl KeyedEntry for Mention {
    type Key = Site;

    fn key(&self) -> Site {
        self.site
    }
}

/// A path's identity on its chain: where its root lands — a binder of a body on the chain, or the
/// expression written in place — the value members read from it, and its label. Two spellings with
/// one identity on one chain are one path, and share its level.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PathId<'graph> {
    pub root: Root,
    pub chain: &'graph [ValueSymbol],
    pub label: TypeSymbol,
}

/// One path a body's types spell: the part holding it, its statement, and its identity — `None`
/// where its root lands past the chain, which no level names.
#[derive(Clone, Copy, Debug)]
pub struct SpelledPath<'graph> {
    pub part: &'graph ExpressionPart<'graph>,
    pub statement: u32,
    pub id: Option<PathId<'graph>>,
}

/// Which of a definition's bucket keys a registration is under: its only one, or for a `UNARY OP`,
/// its unary key `⊕ _` or its binary key `_ ⊕ _`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    Only,
    Unary,
    Binary,
}

impl Which {
    /// Which of a definition's `count` bucket keys the one at `index` is: a `UNARY OP` names two,
    /// its unary key and then its binary key; every other definition names one.
    pub fn of(count: usize, index: usize) -> Which {
        debug_assert!(
            index < count && count <= 2,
            "a definition names one or two keys"
        );
        match (count == 2, index) {
            (false, _) => Which::Only,
            (true, 0) => Which::Unary,
            (true, _) => Which::Binary,
        }
    }
}

/// One registration a body declares: a keyworded definition's function, bound at `slot`, under one
/// of its bucket keys — or, in a `USING … SCOPE` block, a bodyless head its operand's signature
/// declares.
#[derive(Clone, Copy, Debug)]
pub struct Registration<'graph> {
    pub slot: Slot,
    pub key: KeySymbol,
    /// The key as its keywords and slots.
    pub elements: &'graph [KeyElement],
    /// Each slot's dense priority class, in element order: the ranking of the declaration visible
    /// where the definition is written, an operator's chaining, a surfaced head's own ranking, or
    /// written order.
    pub classes: &'graph [u16],
    pub which: Which,
    /// In a `USING … SCOPE` block, every head its operand declares at the key; `None` for a
    /// definition's registration.
    pub surfaced: Option<&'graph [SurfacedHead<'graph>]>,
}

/// A keyworded head a `USING … SCOPE` operand declares, which the block holds under its key as one
/// registration parameter per key: typed where the program loads, and bound where the block runs
/// to the list of the functions the module offers at the key. Each place is named by how many
/// shapes out from the block it lies, so the load pass reads it off the chain of shapes it keeps.
#[derive(Clone, Copy, Debug)]
pub enum SurfacedHead<'graph> {
    /// A bodyless head the operand's signature declares.
    Signature {
        /// The head's statement in the signature's body.
        head: &'graph KExpression<'graph>,
        /// The `SIG` declaration's type binder: its shape's hops out, and its slot there.
        signature: (u32, Slot),
        /// The ascription naming the signature: its shape's hops out, and its type part's site
        /// there.
        ascription: (u32, Site),
    },
    /// A definition the operand's `MODULE` or `GROUP` body holds.
    Body {
        /// The definition's statement in the body.
        definition: &'graph KExpression<'graph>,
        /// The module's binder: its shape's hops out, and its slot there.
        module: (u32, Slot),
    },
}

impl SurfacedHead<'_> {
    /// Where the head is written.
    pub fn source(&self) -> SourceRef {
        match self {
            SurfacedHead::Signature { head, .. } => head.source,
            SurfacedHead::Body { definition, .. } => definition.source,
        }
    }
}

/// A bucket declaration a body holds, `EXPR #(MOVE 2 TO 1)`: the ranking it gives its key, from
/// the position it is written at. It binds nothing.
#[derive(Clone, Copy, Debug)]
pub struct Ranking<'graph> {
    pub key: KeySymbol,
    pub elements: &'graph [KeyElement],
    pub at: Position,
    pub classes: &'graph [u16],
}

/// One callable, or list of callables, a keyworded use may select.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Candidate {
    /// A builtin overload, or a registration read where the use resolves it.
    One(Coordinate),
    /// A capture whose value is a list of functions: a key a `USING` filled, a `\(…)` use's key
    /// the `EVAL` running the code offers, or a key a module surfaces.
    Spread(Coordinate),
}

/// What a keyworded use may select, fixed where its shape is built: the builtin overloads at its
/// key, in table order, then each registration at the key visible to it, the enclosing bodies
/// innermost first, then — in a quote's code — the capture its marked key names. Every candidate a
/// shape sees carries one ranking, `classes`; a spread's is checked where it is filled.
#[derive(Clone, Copy, Debug)]
pub struct CandidateList<'graph> {
    pub key: KeySymbol,
    pub elements: &'graph [KeyElement],
    pub classes: &'graph [u16],
    pub candidates: &'graph [Candidate],
    /// Where an unmarked use in a quote's code reads the hole its key leaves, which a `USING` fills
    /// in the new code it makes. It holds no function in any frame, so it is no candidate.
    pub hole: Option<Coordinate>,
}

/// The five kinds of body a shape describes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShapeKind {
    /// The top level: no captures and no enclosing activation.
    Program,
    /// A `FN`, `EXPR` or `OP` body: captures, and is a deferring boundary.
    Callable,
    /// A `MODULE` or `GROUP` body: captures, and is an eager context.
    Module,
    /// A `MATCH` arm, or a `USING … SCOPE` body: activated in the enclosing frame beside a
    /// pointer to the enclosing activation.
    Block,
    /// A quote value's code: captures its `$` names where the quote is written, like a callable,
    /// and leaves every other free name an open hole or an open `\` mark. An `EVAL` activates it
    /// with no enclosing activation.
    Code,
}

/// One closure binding a birth fills, and where from. `mark` is the mark the name was read through
/// — `None` for an unmarked name — so a hole `x`, a `$x` and a `\x` read in one body are three
/// captures.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CaptureSpec {
    pub name: BinderSymbol,
    pub mark: Option<Mark>,
    pub source: CaptureSource,
}

impl CaptureSpec {
    /// The scope a code value carries this capture's binding at: its mark's, the pin included, and
    /// written code's for an unmarked name or a `\` mark.
    pub fn scope(&self) -> Scope {
        self.mark.and_then(Mark::scope).unwrap_or(Scope::WRITTEN)
    }
}

/// Where a closure binding comes from at birth.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaptureSource {
    /// Read this coordinate of the enclosing activation.
    Read(Coordinate),
    /// Member `index` of `component` of the enclosing shape — the component the callable itself
    /// belongs to — held as an edge into the knot that component is born in.
    Member {
        component: ComponentIndex,
        index: u32,
    },
    /// An open hole of a code shape, a name or a keyworded use's key: a `USING` supplies it, or it
    /// stays unbound — a key's then holds no function, unless some use selects from it alone.
    Hole,
    /// An open `\` mark of a code shape: the `EVAL` that runs the code offers it.
    Offered,
    /// The type the `EVAL` that runs a code shape declares its result at, which its entry binds as
    /// a called generic's binds a `FOR ALL` name. No text reads it ([`BodyShape::returned`]).
    Returned,
    /// A `$` name or `$(…)` key at the root of code built alone, composed at run time: the code
    /// value carries its binding, bound at its entry. `head` while every read of it is a call's
    /// head, the one place a quantified function may be read.
    Entry { head: bool },
}

/// A strongly connected component of a shape's bindings.
#[derive(Clone, Copy, Debug)]
pub struct Component<'graph> {
    /// The members, in slot order.
    pub members: &'graph [Slot],
    /// Whether every mention between members is deferred — the component a knot can tie.
    pub deferred_only: bool,
    /// Whether the component holds more than one member or a member reads itself. A caller ties a
    /// component of value binders when it is cyclic or when every member births a callable or a
    /// module; a non-cyclic data binder is an ordinary value, and a component of type binders is the
    /// elaborator's. A component never mixes the two channels: a schema names types only, so no
    /// mention leaves a type binder for a value binder.
    pub cyclic: bool,
}

/// What one unit of a body performs: a component of its bindings, or a statement that binds
/// nothing, by index into [`BodyShape::body`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnitWork {
    Component(ComponentIndex),
    Statement(u32),
}

/// A unit of a body by its place in the order the body binds in: the **entry** first — the
/// parameters, the body's own `FOR ALL` names, its `:Type` parameters, a block's surfaced names and
/// a code shape's captures, all bound before any statement runs — then each of
/// [`BodyShape::units`] in order, `UnitIndex(i + 1)` for `units()[i]`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct UnitIndex(pub(crate) u32);

impl UnitIndex {
    /// The body's entry.
    pub const ENTRY: UnitIndex = UnitIndex(0);

    /// The unit `units()[index]` is.
    pub fn of_run(index: usize) -> UnitIndex {
        UnitIndex(index as u32 + 1)
    }

    /// The index into [`BodyShape::units`] of this unit; `None` for the entry.
    pub fn run_index(self) -> Option<usize> {
        (self.0 as usize).checked_sub(1)
    }

    pub fn index(self) -> u32 {
        self.0
    }
}

/// One unit of a body, in the order its body runs them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unit {
    pub work: UnitWork,
    /// Whether this unit holds the body's last statement — whose value a called body's is.
    pub last: bool,
}

#[cfg(test)]
thread_local! {
    /// How many slots, statements, parts held in place and keyed entries the lookups over a body
    /// have visited: what a test reads to see a body's facts looked up without scanning the body.
    pub static LOOKED_UP: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Count `visited` entries a lookup over a body visits, in a test build.
#[inline]
pub(in crate::scope) fn looked_up(visited: usize) {
    #[cfg(test)]
    LOOKED_UP.with(|count| count.set(count.get() + visited));
    #[cfg(not(test))]
    let _ = visited;
}

/// What one unit of a body holds: the statements it runs, the slots it binds, the paths its
/// statements spell and the type expressions they hold, so a unit's steps walk its own entries and never the whole body.
#[derive(Clone, Copy, Debug)]
pub struct UnitHolds<'graph> {
    /// The statements it runs, in program order.
    pub statements: &'graph [u32],
    /// In slot order.
    pub slots: &'graph [Slot],
    /// Indices into [`BodyShape::spelled`], in its order.
    pub spelled: &'graph [u32],
    /// Indices into [`BodyShape::type_expressions`], in program order.
    pub expressions: &'graph [u32],
}

/// A type expression the shape records, which the load pass types on its own: a `:(…)` or `:{…}`
/// in value position, a type part of an expression shape that births no callable, or a
/// `MATCH … WITH` guard. A type nested in a recorded one is part of it, and a callable's signature
/// or a declaration's definition is typed with its callable or binder instead.
pub struct TypeExpression<'graph> {
    pub site: Site,
    /// The part as written; for a guard, its quote.
    pub part: &'graph ExpressionPart<'graph>,
    /// The statement it is written in, by index into [`BodyShape::body`] — where a refusal about it
    /// is located.
    pub statement: u32,
    /// For a guard: the site of its arm set, and its place among the arms in written order.
    pub guard: Option<(Site, u32)>,
    /// Whether it is a `MATCH … UNDER`'s union clause, read as a projection's owner is: unknown
    /// where it reads a run-bound name, so the union's check waits for the binding that closes it.
    pub clause: bool,
}

impl KeyedEntry for TypeExpression<'_> {
    type Key = Site;

    fn key(&self) -> Site {
        self.site
    }
}

/// What a body knows about one of its binders, at the binder's slot: each fact the builder found
/// where the binder is written.
struct Binder<'graph> {
    /// The body the binder's right-hand side births, beside where that body sits in this shape.
    birth: Option<(Site, &'graph BodyShape<'graph>)>,
    /// A `LET` binder's right-hand side part.
    rhs: Option<&'graph ExpressionPart<'graph>>,
    /// The type part of the `LET <name> <type> = <value>` statement that writes the binder.
    annotation: Option<&'graph ExpressionPart<'graph>>,
    /// A type binder's whole declaration node.
    declaration: Option<&'graph KExpression<'graph>>,
    /// The registration bound here, in [`BodyShape::registrations`].
    registration: Option<&'graph Registration<'graph>>,
}

/// One body's resolved lexical structure. See the module documentation.
#[derive(Clone, Copy)]
pub struct BodyShape<'graph> {
    kind: ShapeKind,
    /// This body's index among the shapes its load built.
    segment: Segment,
    /// Each declared name at its slot, beside the position it writes at.
    names: Channels<'graph, Position>,
    /// A callable body's hidden slots: one per head read of its parameters.
    head_reads: &'graph [HeadReadSlot],
    /// This body's own statements, rewritten — the run every reader takes them from, and the one
    /// every site this shape records lies inside.
    body: &'graph [KExpression<'graph>],
    /// Each part and node `body` holds, by site.
    sites: Sites<'graph>,
    /// The operator groups the shapes enclosing this body hold, this body's own included.
    group_frame: &'graph GroupFrame<'graph>,
    /// The groups this body itself holds: a `GROUP`'s own group, or the groups a `USING … SCOPE`
    /// operand surfaces. Empty for every other body.
    held: &'graph [&'graph DeclaredGroup<'graph>],
    /// The position in the enclosing shape this one is entered at: the statement's for an eager
    /// boundary, the enclosing body's end for a deferred one.
    entered_at: Position,
    component_of: &'graph [ComponentIndex],
    components: &'graph [Component<'graph>],
    mentions: Keyed<'graph, Mention>,
    captures: &'graph [CaptureSpec],
    /// A `MODULE` or `GROUP` body's `OVER` list, where it writes one; `None` for every other body,
    /// and for a module body written with none, which captures nothing from outside.
    over: Option<&'graph [Listed<'graph>]>,
    /// The top-level bindings a module body's `OVER` list names, sorted: part of its content
    /// whether or not the body reads them.
    listed_top: &'graph [TopLevel],
    /// The body's code as resolved, digested where it was built.
    code: ContentDigest,
    /// Each capture's top-level slot, where it reads the program's top level, parallel to
    /// `captures`.
    top_captures: &'graph [Option<Slot>],
    /// Each nested shape by its site, so in program order.
    nested: Keyed<'graph, (Site, &'graph BodyShape<'graph>)>,
    /// The `FN`, `EXPR` or `OP` node a callable's body sits in.
    form: Option<&'graph KExpression<'graph>>,
    /// Each binder's record, by slot.
    binders: &'graph [Binder<'graph>],
    /// The body's units in the order they are performed.
    units: &'graph [Unit],
    /// The unit binding each slot, by slot: the entry for a parameter.
    unit_of_slot: &'graph [UnitIndex],
    /// The unit running each statement, by statement.
    unit_of_statement: &'graph [UnitIndex],
    /// The slots each statement binds, by statement.
    statement_slots: &'graph [&'graph [Slot]],
    /// What each unit holds, by unit: the entry's first.
    holds: &'graph [UnitHolds<'graph>],
    /// Where each statement's nested shapes start in `nested_order`, by statement, then the end.
    nested_starts: &'graph [u32],
    /// The binders and the last statement's argument parts a tail call of this body hands on that
    /// its frame built itself, each sorted; see [`threaded`](BodyShape::threaded).
    threaded: &'graph [Slot],
    threaded_parts: &'graph [Site],
    /// What this body is to the `MATCH` holding it, when it is an arm.
    arm: Option<Arm<'graph>>,
    /// A code shape's carried type: its code kind needing its open `\` marks. `Code` for every
    /// other kind.
    code_type: KType,
    /// Why a code shape's code cannot be built, reported when an `EVAL` runs it. A code shape the
    /// builder refuses holds its `$` captures and nothing else.
    refusal: Option<&'graph ShapeError<'graph>>,
    /// Whether a code shape composes its code where it is born: its code holds a splice among the
    /// parts it owns. It holds its `$` captures and its splice operands' and nothing else, and is
    /// typed unbuilt.
    composing: bool,
    /// Whether this is a callable's untraced body: a body written as code the load cannot trace,
    /// holding no statements. Its callable's closure is the code its body part was read to where
    /// the callable was born, then the record of what that scope offers it; its call builds the
    /// code as a composition binding the callable's parameters.
    deferred: bool,
    /// Each `EVAL` of a code parameter whose type needs names, by its operand's site, beside each
    /// needed name or key and what the `EVAL` offers for it.
    offers: Keyed<'graph, (Site, &'graph [(BinderSymbol, Offer<'graph>)])>,
    /// Each registration this body declares, by slot.
    registrations: &'graph [Registration<'graph>],
    /// Each bucket declaration this body holds, in statement order.
    rankings: &'graph [Ranking<'graph>],
    /// Each keyworded use's candidates, by the use's node site.
    candidates: Keyed<'graph, (Site, CandidateList<'graph>)>,
    /// A code shape's keyworded holes some use selects from alone, sorted.
    required: &'graph [KeySymbol],
    /// Each type expression this body records, by site.
    type_expressions: Keyed<'graph, TypeExpression<'graph>>,
    /// Each path one of this body's types spells, as the builder met them, beside its statement
    /// and its identity.
    spelled: &'graph [SpelledPath<'graph>],
    /// Each of those paths' index, by its part's site.
    spelled_at: Keyed<'graph, (Site, u32)>,
}

/// One **hidden slot** of a callable's body: the type-channel slot holding a head read of one of
/// its parameters, `elem.Carrier` or `TYPE OF elem`. It takes no argument, and no written name
/// equals its key ([`TypeSymbol::head_read`]): the frame fills it with `read` applied to the type
/// it declares `parameter` at that call ([the body runner](../program/README.md#the-body-runner)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeadReadSlot {
    pub slot: Slot,
    pub parameter: ValueSymbol,
    pub read: HeadRead,
}

/// One entry of a `MODULE` or `GROUP` body's `OVER` list: a name, or a registration's key written
/// with `_` in each slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listed<'graph> {
    Name(BinderSymbol),
    Key(&'graph [KeyElement]),
}

/// A top-level binding a module's `OVER` list names: a slot of the program's own shape, or a
/// builtin. The run never reads one through a capture, so it is part of the module's content alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TopLevel {
    Root(Slot),
    Builtin(BuiltinIndex),
}

/// What an `EVAL` of a code parameter offers the code it runs for one name its `NEEDING` list
/// names.
#[derive(Clone, Copy, Debug)]
pub enum Offer<'graph> {
    /// A name, where it resolves at the `EVAL`.
    Name(Coordinate),
    /// A bucket key, as a use at the key written at the `EVAL` resolves it.
    Key(&'graph CandidateList<'graph>),
}

/// What a `MATCH` arm's block is to the expression shape holding it.
#[derive(Clone, Copy, Debug)]
pub struct Arm<'graph> {
    /// What admits a value to the arm.
    pub guard: Guard<'graph>,
    /// Whether a type or value (`MATCH … WITH`) or a label (`MATCH … UNDER`) is written
    /// there.
    pub heads: Heads,
    /// Whether the block's last statement is in tail position.
    pub tail: bool,
}

/// An arm's guard, as written.
#[derive(Clone, Copy, Debug)]
pub enum Guard<'graph> {
    /// A type, the guard's quote read as a type expression (`MATCH … WITH`).
    Type(&'graph ExpressionPart<'graph>),
    /// A scalar literal (`MATCH … WITH`).
    Value(Scalar<'graph>),
    /// A variant label (`MATCH … UNDER`).
    Label(Symbol),
    /// `_`, the default arm.
    Default,
}

impl Guard<'_> {
    /// What kind of guard it is, as an arm's ranking reads it.
    pub fn kind(&self) -> GuardKind {
        match self {
            Guard::Type(_) => GuardKind::Type,
            Guard::Value(_) => GuardKind::Value,
            Guard::Label(_) => GuardKind::Label,
            Guard::Default => GuardKind::Default,
        }
    }
}

/// A scalar literal compared by value, so `1` and `1.0` are one: a number by its bits, with `-0`
/// read as `0`, and a string by its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scalar<'graph> {
    Number(u64),
    Str(&'graph str),
    Bool(bool),
    Null,
}

impl<'graph> Scalar<'graph> {
    pub fn of(literal: &KLiteral<'graph>) -> Self {
        match *literal {
            KLiteral::Number(number) => Scalar::Number((number + 0.0).to_bits()),
            KLiteral::String(text) => Scalar::Str(text),
            KLiteral::Boolean(truth) => Scalar::Bool(truth),
            KLiteral::Null => Scalar::Null,
        }
    }

    /// The literal this scalar is written as.
    pub fn literal(self) -> KLiteral<'graph> {
        match self {
            Scalar::Number(bits) => KLiteral::Number(f64::from_bits(bits)),
            Scalar::Str(text) => KLiteral::String(text),
            Scalar::Bool(truth) => KLiteral::Boolean(truth),
            Scalar::Null => KLiteral::Null,
        }
    }
}

/// A guard [`ShapeError::RepeatedGuard`] finds written twice in one arm set: a type by the handle
/// it elaborates to, however each is spelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeated<'graph> {
    Type(Parametric),
    Value(Scalar<'graph>),
    Label(Symbol),
    Default,
}

const _: () = assert!(!std::mem::needs_drop::<BodyShape<'static>>());
const _: () = assert!(!std::mem::needs_drop::<Binder<'static>>());
// A shape holds no cell, so one load's table is shared across threads.
const _: fn() = || {
    fn sync<Shared: Sync>() {}
    sync::<BodyShape<'static>>();
};

impl<'graph> BodyShape<'graph> {
    pub fn kind(&self) -> ShapeKind {
        self.kind
    }

    /// This body's index among the shapes its load built.
    pub fn segment(&self) -> Segment {
        self.segment
    }

    /// How many slots an activation of this shape holds.
    pub fn slots(&self) -> usize {
        self.names.len()
    }

    pub fn statements(&self) -> u32 {
        self.body.len() as u32
    }

    /// This body's statements, **rewritten**: every operator run in them is already chained, and
    /// every site this shape records names a part or node inside this run. A reader takes a body's
    /// statements from here and never from the parse.
    pub fn body(&self) -> &'graph [KExpression<'graph>] {
        self.body
    }

    /// The builtin expression shape of the statement at `index`, read through any parentheses
    /// around it: `None` for a statement that is no builtin expression shape.
    pub fn statement_form(&self, index: usize) -> Option<BuiltinShapeId> {
        (self.body[index].statement_spine().cache().builtin_shape()).map(|shape| shape.id)
    }

    /// Each part and node this body's statements hold, by site.
    pub fn sites(&self) -> &Sites<'graph> {
        &self.sites
    }

    /// What `site` names: a part, or a whole node.
    pub fn located(&self, site: Site) -> Located<'graph> {
        self.sites.located(site)
    }

    /// The part at `site`, which names one.
    pub fn part_at(&self, site: Site) -> &'graph ExpressionPart<'graph> {
        match self.located(site) {
            Located::Part(part) => part,
            Located::Node(_) => unreachable!("the site names a part"),
        }
    }

    /// The site of `part`, which this body's statements hold.
    pub fn site(&self, part: &ExpressionPart<'_>) -> Site {
        self.sites.site(part)
    }

    /// The site of a whole node this body's statements hold.
    pub fn site_of_node(&self, node: &KExpression<'_>) -> Site {
        self.sites.site_of_node(node)
    }

    /// The site of `form`'s body part — where this shape, which holds `form`, records the body
    /// nested in it — or `None` for a node whose builtin shape declares no body.
    pub fn site_of_body(&self, form: &KExpression<'_>) -> Option<Site> {
        let shape = form.cache().builtin_shape()?;
        shape
            .roles()
            .zip(form.parts)
            .find(|(role, _)| matches!(role, Role::Body(_)))
            .map(|(_, part)| self.site(&part.value))
    }

    /// The operator-group frame this body was built under — what decides which groups an operator
    /// run here may chain under.
    pub fn group_frame(&self) -> &'graph GroupFrame<'graph> {
        self.group_frame
    }

    /// The groups this body itself holds. A `GROUP` module's self-signature carries them.
    pub fn held_groups(&self) -> &'graph [&'graph DeclaredGroup<'graph>] {
        self.held
    }

    /// One past the last statement — where a deferred mention reads.
    pub fn end(&self) -> Position {
        Position(self.body.len() as u32 + 1)
    }

    pub fn entered_at(&self) -> Position {
        self.entered_at
    }

    /// The slot and declared position of `name` in its own channel.
    pub fn slot(&self, name: BinderSymbol) -> Option<(Slot, Position)> {
        let index = self.names.find(name)?;
        Some((Slot(index as u32), self.names.get(index)))
    }

    /// A callable body's hidden slots, one per head read of its parameters.
    pub fn head_reads(&self) -> &'graph [HeadReadSlot] {
        self.head_reads
    }

    /// The head read the hidden slot `slot` holds, where `slot` is one.
    pub fn head_read(&self, slot: Slot) -> Option<HeadReadSlot> {
        self.head_reads
            .iter()
            .find(|held| held.slot == slot)
            .copied()
    }

    /// The slot of the type name `name`, where the shape declares it.
    pub fn type_slot(&self, name: TypeSymbol) -> Option<Slot> {
        self.slot(BinderSymbol::Type(name)).map(|(slot, _)| slot)
    }

    /// The name declared at `slot`.
    pub fn slot_name(&self, slot: Slot) -> BinderSymbol {
        self.names.name(slot.index())
    }

    /// The position the binder at `slot` writes at.
    pub fn position_of(&self, slot: Slot) -> Position {
        self.names.get(slot.index())
    }

    fn binder(&self, slot: Slot) -> &'graph Binder<'graph> {
        let binders: &'graph [Binder<'graph>] = self.binders;
        &binders[slot.index()]
    }

    /// Every mention, sorted by site.
    pub fn mentions(&self) -> &'graph [Mention] {
        self.mentions.entries()
    }

    /// The mention recorded for the name part at `site`, if the part is one this shape reads.
    pub fn mention(&self, site: Site) -> Option<&'graph Mention> {
        self.mentions.get(site)
    }

    /// The capture layout, in closure-slot order. Empty for a program and a block.
    ///
    /// A code shape's captures are its `$` names, each read where the quote is written, its open
    /// holes and its open `\` marks — every free name of its code, so nothing is searched when an
    /// `EVAL` runs it.
    pub fn captures(&self) -> &'graph [CaptureSpec] {
        self.captures
    }

    /// A `MODULE` or `GROUP` body's `OVER` list, where it writes one.
    pub fn over(&self) -> Option<&'graph [Listed<'graph>]> {
        self.over
    }

    /// The top-level bindings a module body's `OVER` list names, sorted.
    pub fn listed_top(&self) -> &'graph [TopLevel] {
        self.listed_top
    }

    /// The body's code digest: its code as resolved, a read of the program's top level named by
    /// the binding it reads ([build/digest.rs](shape/build/digest.rs)).
    pub fn code_digest(&self) -> ContentDigest {
        self.code
    }

    /// Whether capture `capture` reads the program's top level, which the run reads where it
    /// lives: the code digest names it, so a closure's or a module's digest does not compose it.
    pub fn composes(&self, capture: CaptureSlot) -> bool {
        self.top_captures
            .get(capture.index())
            .is_none_or(|top| top.is_none())
    }

    /// The top-level slot capture `capture` reads, where it reads the program's top level.
    pub fn top_capture(&self, capture: CaptureSlot) -> Option<Slot> {
        self.top_captures.get(capture.index()).copied().flatten()
    }

    pub fn components(&self) -> &'graph [Component<'graph>] {
        self.components
    }

    /// The body's units in the order they are performed: each after every unit it reads, two
    /// independent ones as they are written. A unit is a component whose members are not all
    /// parameters, or a statement that binds nothing.
    pub fn units(&self) -> &'graph [Unit] {
        self.units
    }

    /// The unit that binds `slot`: the [entry](UnitIndex::ENTRY) for a parameter.
    pub fn unit_of_slot(&self, slot: Slot) -> UnitIndex {
        self.unit_of_slot[slot.index()]
    }

    /// The statements, slots, spelled paths and type expressions of the unit `unit`.
    pub fn holds(&self, unit: UnitIndex) -> UnitHolds<'graph> {
        self.holds[unit.index() as usize]
    }

    /// The unit that runs statement `index` of [`body`](Self::body).
    pub fn unit_of_statement(&self, index: usize) -> UnitIndex {
        self.unit_of_statement[index]
    }

    /// The slots statement `index` binds, in slot order: its name's, then each registration's.
    pub fn statement_slots(&self, index: usize) -> &'graph [Slot] {
        let slots = self.statement_slots[index];
        looked_up(slots.len());
        slots
    }

    /// The binder whose whole right-hand side the part at `site` is.
    pub fn binding_whole(&self, site: Site) -> Option<Slot> {
        (self
            .statement_slots(self.sites.statement_of(site))
            .iter()
            .copied())
        .find(|slot| (self.rhs(*slot)).is_some_and(|part| self.site(part) == site))
    }

    /// The unit that runs the statement holding `site`.
    pub fn unit_of_site(&self, site: Site) -> UnitIndex {
        self.unit_of_statement(self.sites.statement_of(site))
    }

    /// The shapes nested in statement `index`, beside their sites, in program order: what the
    /// statement births or runs inline.
    pub fn nested_in(&self, index: usize) -> &'graph [(Site, &'graph BodyShape<'graph>)] {
        let (start, end) = (self.nested_starts[index], self.nested_starts[index + 1]);
        &self.nested.entries()[start as usize..end as usize]
    }

    /// The binders a callable's, a code body's or a tail arm's last statement hands on that its
    /// frame built itself, sorted: the backward closure over its read edges from that statement's
    /// reads, type slots, parameters — save an arm's `it` over a scrutinee the frame built — and
    /// every binder bound bare to a value the frame received excluded. Empty for any other body. A
    /// frame asks for each one's value to be built where it outlives the hop — in its loop's cell
    /// — so a tail call hands it on from there.
    pub fn threaded(&self) -> &'graph [Slot] {
        self.threaded
    }

    /// The last statement's argument parts a tail call of this body hands on that are no name and
    /// no literal and not a value the frame received — a parameter's member read through the
    /// builtin `ATTR` alone, say — and a last `MATCH`'s scrutinee a tail arm hands on as `it`,
    /// sorted: what the frame's evaluation of that statement asks to be built where it outlives
    /// the hop, as it asks for [`threaded`](Self::threaded) binders.
    pub fn threaded_parts(&self) -> &'graph [Site] {
        self.threaded_parts
    }

    /// The component `slot` belongs to, by index into [`components`](Self::components).
    pub fn component_index(&self, slot: Slot) -> ComponentIndex {
        self.component_of[slot.index()]
    }

    pub fn component_of(&self, slot: Slot) -> &'graph Component<'graph> {
        &self.components[self.component_index(slot).index()]
    }

    /// The shape of the body or arm whose part sits at `site`.
    pub fn nested(&self, site: Site) -> Option<&'graph BodyShape<'graph>> {
        self.nested.get(site).map(|(_, body)| *body)
    }

    /// The shape of the body the part at `site` is written as: [`nested`](Self::nested)'s, but
    /// for a callable's body written as a part it evaluates — a name, a member read, a call —
    /// which is a part of this shape as well, read where its callable is born.
    pub fn nested_in_place(&self, site: Site) -> Option<&'graph BodyShape<'graph>> {
        let body = self.nested(site)?;
        let evaluated = body.kind == ShapeKind::Callable
            && !matches!(
                self.located(site),
                Located::Part(ExpressionPart::QuotedExpression(_))
            );
        (!evaluated).then_some(body)
    }

    /// Every nested shape beside its site, in program order.
    pub fn nested_shapes(&self) -> &'graph [(Site, &'graph BodyShape<'graph>)] {
        self.nested.entries()
    }

    /// The site of the body `segment`, where it is nested in this shape.
    pub fn nesting(&self, segment: Segment) -> Option<Site> {
        let nested = self.nested.entries();
        // Nested bodies take their segments in program order.
        let at = nested.binary_search_by_key(&segment, |(_, body)| body.segment());
        at.ok().map(|at| nested[at].0)
    }

    /// What this body is to the `MATCH` holding it: `Some` exactly for an arm.
    pub fn arm(&self) -> Option<Arm<'graph>> {
        self.arm
    }

    /// The `FN`, `EXPR` or `OP` node whose body this shape is — where a callable's signature and
    /// return type are read. `None` for every other kind.
    pub fn form(&self) -> Option<&'graph KExpression<'graph>> {
        self.form
    }

    /// The body the binder at `slot` births: `Some` for a binder whose right-hand side is a
    /// callable form at its root (`LET f = FN …`), for both binders of a combined form (`LET f =
    /// FN EXPR …`, `LET f = OP …`) and a bare definition's registration, and for a `MODULE` or
    /// `GROUP` binder, whose body shape is [`ShapeKind::Module`] and carries no
    /// [`form`](Self::form); `None` for a data binder, a parameter, and a body nested under
    /// anything else.
    pub fn births(&self, slot: Slot) -> Option<&'graph BodyShape<'graph>> {
        self.binder(slot).birth.map(|(_, body)| body)
    }

    /// The first slot whose binder births `body`, a body nested in statement `index` of this shape
    /// ([`Self::births`]).
    pub fn birthing(&self, index: usize, body: Segment) -> Option<Slot> {
        (self.statement_slots(index).iter().copied()).find(|slot| {
            self.births(*slot)
                .is_some_and(|born| born.segment() == body)
        })
    }

    /// Where the body the binder at `slot` births sits in this shape's own node — what a caller
    /// that must ask for that body by site names it by.
    pub fn birth_site(&self, slot: Slot) -> Option<Site> {
        self.binder(slot).birth.map(|(site, _)| site)
    }

    /// The right-hand side part of the `LET` binder at `slot`, the part a knot's data member is built
    /// from. `None` for a parameter, a type declaration and a module binder.
    pub fn rhs(&self, slot: Slot) -> Option<&'graph ExpressionPart<'graph>> {
        self.binder(slot).rhs
    }

    /// The site of the node a `LET` binder at `slot` holds whole: its right-hand side, where that
    /// is an expression.
    pub fn held_site(&self, slot: Slot) -> Option<Site> {
        match self.rhs(slot)? {
            ExpressionPart::Expression(node) => Some(self.site_of_node(node)),
            _ => None,
        }
    }

    /// Where the text at `at`, which this body writes, comes among all it writes, in written order:
    /// what the faults of one body are ordered by. Error path only.
    pub fn place(&self, at: SourceRef) -> usize {
        build::place_within(self.body, at)
    }

    /// The node written at `site`: a statement, or an expression nested in one. A node shares its
    /// site with its first part, which [`located`](Self::located) reads there, so this searches
    /// the statement holding `site` for it, a marked or filled use's node among the rest. `None`
    /// where no node sits at `site`.
    pub fn node_at(&self, site: Site) -> Option<&'graph KExpression<'graph>> {
        let index = self.sites.statement_of(site);
        let within = (self.sites.of_statement(index).iter()).filter_map(|at| match at {
            Located::Part(
                ExpressionPart::Expression(node)
                | ExpressionPart::MarkedUse(_, node)
                | ExpressionPart::FilledUse(_, _, node),
            ) => Some(*node),
            _ => None,
        });
        std::iter::once(&self.body[index])
            .chain(within)
            .find(|node| self.sites.find_node(node) == Some(site))
    }

    /// The statement `index`, then each expression node within it that is this body's own, in
    /// program order: none a nested body holds, nor a nested body's own node.
    pub fn own_nodes(
        &self,
        index: usize,
    ) -> impl Iterator<Item = &'graph KExpression<'graph>> + use<'graph> {
        let sites = self.sites;
        let body: &'graph [KExpression<'graph>] = self.body;
        let within = sites
            .of_statement(index)
            .iter()
            .filter_map(move |at| match at {
                Located::Part(ExpressionPart::Expression(node)) => {
                    sites.find_node(node).map(|_| *node)
                }
                _ => None,
            });
        std::iter::once(&body[index]).chain(within)
    }

    /// The site of the node the part at `site` holds, where the part is an expression: where a
    /// part held in place has its calls.
    pub fn held_node(&self, site: Site) -> Option<Site> {
        match self.located(site) {
            Located::Part(ExpressionPart::Expression(node)) => Some(self.site_of_node(node)),
            _ => None,
        }
    }

    /// Whether the part or node at `inner` lies within the expression part at `outer`, or is it.
    pub fn within(&self, outer: Site, inner: Site) -> bool {
        match self.located(outer) {
            _ if outer == inner => true,
            Located::Part(ExpressionPart::Expression(node)) => {
                source_of(self, node, inner).is_some()
            }
            _ => false,
        }
    }

    /// The type the value binder at `slot` is annotated with — the type part of the
    /// `LET <name> <type> = <value>` declaring it — or `None` for any other binder.
    pub fn annotation(&self, slot: Slot) -> Option<&'graph ExpressionPart<'graph>> {
        self.binder(slot).annotation
    }

    /// The declaration node of the type binder at `slot` — a `NEWTYPE`, `UNION`, `SIG` or a `LET`
    /// of a type name, whole, so the door reads which declaration it is and where its
    /// declared part sits off the node's builtin shape, as [`form`](Self::form) is where a
    /// callable's signature is read. `None` for a value binder and for a parameter.
    pub fn declarations(&self, slot: Slot) -> Option<&'graph KExpression<'graph>> {
        self.binder(slot).declaration
    }

    /// A code shape's carried type — its code kind needing its open `\` marks — and `Code` for
    /// every other kind.
    pub fn code_type(&self) -> KType {
        self.code_type
    }

    /// Why this code shape's code cannot be built, reported when an `EVAL` runs it.
    pub fn refusal(&self) -> Option<&'graph ShapeError<'graph>> {
        self.refusal
    }

    /// Whether this code shape composes its code where it is born.
    pub fn composing(&self) -> bool {
        self.composing
    }

    /// Whether this is a callable's untraced body; see the field.
    pub fn deferred(&self) -> bool {
        self.deferred
    }

    /// Every type expression this body records, sorted by site.
    pub fn type_expressions(&self) -> &'graph [TypeExpression<'graph>] {
        self.type_expressions.entries()
    }

    /// Each part holding a path one of this body's types spells ([`path_spelling`]), in the order
    /// the builder met them: what the shape table numbers each path identity from, however far the
    /// elaborator reads the type holding it.
    ///
    /// [`path_spelling`]: super::path_spelling
    /// Each path this body's types spell, in the order the builder met them, beside its statement
    /// and its identity.
    pub fn spelled(&self) -> &'graph [SpelledPath<'graph>] {
        self.spelled
    }

    /// The index into [`spelled`](Self::spelled) of the path whose part sits at `site`.
    pub fn spelled_at(&self, site: Site) -> Option<usize> {
        self.spelled_at.get(site).map(|(_, index)| *index as usize)
    }

    /// The names and keys the `EVAL` whose operand sits at `site` offers the code it runs, each
    /// beside what it offers. Empty for an `EVAL` of anything but a parameter needing names.
    pub fn offers(&self, site: Site) -> &'graph [(BinderSymbol, Offer<'graph>)] {
        self.offers.get(site).map_or(&[], |(_, offered)| *offered)
    }

    /// Every `EVAL` of a code parameter needing names, by its operand's site, beside what it offers
    /// for each ([`offers`](Self::offers)).
    pub fn offer_table(&self) -> Keyed<'graph, (Site, &'graph [(BinderSymbol, Offer<'graph>)])> {
        self.offers
    }

    /// Every registration this body declares, by slot.
    pub fn registrations(&self) -> &'graph [Registration<'graph>] {
        self.registrations
    }

    /// The registration bound at `slot`, or `None` for a name's slot.
    pub fn registration(&self, slot: Slot) -> Option<&'graph Registration<'graph>> {
        self.binder(slot).registration
    }

    /// Every bucket declaration this body holds, in statement order.
    pub fn rankings(&self) -> &'graph [Ranking<'graph>] {
        self.rankings
    }

    /// The capture a code shape binds the type its `EVAL` declares its result at to, beside its
    /// name. It is found by its source, so a program's own type of that name is another's.
    pub fn returned(&self) -> Option<(CaptureSlot, TypeSymbol)> {
        (self.captures.iter().enumerate()).find_map(|(at, capture)| {
            match (capture.source, capture.name) {
                (CaptureSource::Returned, BinderSymbol::Type(name)) => {
                    Some((CaptureSlot(at as u32), name))
                }
                _ => None,
            }
        })
    }

    /// A code shape's keyworded holes that some use of the code has no other candidate for: an
    /// `EVAL` refuses the code while one is unfilled, and binds any other unfilled hole to no
    /// function.
    pub fn required_holes(&self) -> &'graph [KeySymbol] {
        self.required
    }

    /// Whether every keyworded use at `key` that lists a candidate of its own, not only spreads —
    /// here, and in each body nested here short of another quote's code — carries the ranking
    /// `classes`: what a `USING` filling this code's hole at `key` must agree with.
    pub fn ranks_alike(&self, key: KeySymbol, classes: &[u16]) -> bool {
        let own = self.candidates.iter().all(|(_, list)| {
            list.key != key
                || list.classes == classes
                || list
                    .candidates
                    .iter()
                    .all(|candidate| matches!(candidate, Candidate::Spread(_)))
        });
        own && self
            .nested
            .iter()
            .all(|(_, body)| body.kind == ShapeKind::Code || body.ranks_alike(key, classes))
    }

    /// Every keyworded use's candidates, by the use's node site.
    pub fn candidate_lists(&self) -> Keyed<'graph, (Site, CandidateList<'graph>)> {
        self.candidates
    }

    /// The candidates of the keyworded use whose node sits at `site` ([`BodyShape::site_of_node`]).
    pub fn candidates(&self, site: Site) -> Option<&'graph CandidateList<'graph>> {
        self.candidates.get(site).map(|(_, list)| list)
    }
}

/// Where the part at `site` of `shape` within `node` is written: its own span, else the nearest
/// spanned part's or node's around it. `None` when `node` does not hold the part.
pub fn source_of(shape: &BodyShape<'_>, node: &KExpression<'_>, site: Site) -> Option<SourceRef> {
    build::source_within(node, shape.sites.address(site))
}

/// Where the part of `node` its builtin form gives `role` is written: its own span, else `node`'s.
pub fn role_source(node: &KExpression<'_>, role: crate::parse::Role) -> SourceRef {
    let part = (node.cache().builtin_shape())
        .and_then(|form| form.roles().zip(node.parts).find(|(each, _)| *each == role));
    match part.and_then(|(_, part)| part.span) {
        Some(span) => SourceRef {
            span,
            file: node.source.file,
        },
        None => node.source,
    }
}

/// Call `visit` on every part within `node`, at any depth, in written order: the bodies nested in
/// it included, where [`BodyShape::own_nodes`] keeps to one body.
#[cfg(test)]
pub fn each_part<'a>(node: &'a KExpression<'a>, mut visit: impl FnMut(&'a ExpressionPart<'a>)) {
    build::each_part_within(node, &mut visit)
}

/// `name` read through `mark` at `at` over one body's declared names and captures: a local visible
/// at `at`, else a capture of that name through the same mark. A `$` name never binds to a local,
/// since it resolves where the quote holding it is written.
fn resolve_here(
    names: Channels<'_, Position>,
    captures: &[CaptureSpec],
    name: BinderSymbol,
    mark: Option<Mark>,
    at: Position,
) -> Option<Target> {
    if !mark.is_some_and(Mark::is_bound)
        && let Some(index) = names.find(name)
        && at.sees(names.get(index))
    {
        return Some(Target::Local(Slot(index as u32)));
    }
    captures
        .iter()
        .position(|capture| capture.name == name && capture.mark == mark)
        .map(|index| Target::Capture(CaptureSlot(index as u32)))
}

/// Why a shape could not be built. Every error carries where it was found, as a [`SourceRef`]:
/// the part it is about when that part carries a span, else the nearest spanned part or node
/// around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeError<'graph> {
    /// A name declared twice in one shape, at where each declaration is written.
    Rebind {
        name: BinderSymbol,
        first: SourceRef,
        second: SourceRef,
    },
    /// A binding under a builtin's name, declared at `at`.
    ShadowsBuiltin { name: BinderSymbol, at: SourceRef },
    /// A name read at `at`, where no binding of it is visible.
    Unbound { name: BinderSymbol, at: SourceRef },
    /// The last statement of a body whose value is read — a callable's, an arm's, a quote's —
    /// binding a quantified function by a keyworded form at `at`: the statement's value is the
    /// body's, and a keyworded form's function is read only at the head of a call.
    QuantifiedValue { at: SourceRef },
    /// A quantified function read or bound where nothing fixes `variables`, in group order: no type
    /// is wanted there, or the `wanted` type is no function type. `wanted` is written over names,
    /// and named through its bound.
    Unfixed {
        variables: &'graph [TypeSymbol],
        wanted: Option<Parametric>,
        at: SourceRef,
    },
    /// A quantified function wanted at a type no instance of it lies under, or one that reaches
    /// some variable of its group with nothing, named through its bound. `rebounds` are the bounds
    /// its group writes over names, written into `scheme` once they close.
    NoInstance {
        scheme: Scheme,
        rebounds: Rebounds<'graph>,
        wanted: Parametric,
        at: SourceRef,
    },
    /// The value member `name` of a module the load cannot see, read at an instance site at `at`
    /// with no instance there under a binding: its module carries `carried`, and it is wanted at
    /// `wanted`, each written over names. Worded once they close as a fresh load words the read,
    /// [`Unfixed`](Self::Unfixed) or [`NoInstance`](Self::NoInstance).
    MemberUninstanced {
        name: ValueSymbol,
        carried: Parametric,
        wanted: Option<Parametric>,
        at: SourceRef,
    },
    /// A keyworded use whose kept candidates want a quantified function argument at different
    /// instances.
    AmbiguousInstance {
        key: &'graph [KeyElement],
        at: SourceRef,
    },
    /// A keyworded use keeping `kept` candidates, past [`MOST_KEPT`](super::MOST_KEPT): its
    /// selection's kept set is a bit each of a word.
    TooManyKept {
        key: &'graph [KeyElement],
        kept: usize,
        at: SourceRef,
    },
    /// A keyworded use whose selection asks `asks` questions, past what an ask's index numbers.
    TooManyAsks {
        key: &'graph [KeyElement],
        asks: usize,
        at: SourceRef,
    },
    /// A `MATCH` of `arms` arms, past [`MOST_KEPT`](super::MOST_KEPT): which of its arms run is a
    /// bit each of a word.
    TooManyArms { arms: usize, at: SourceRef },
    /// A keyworded use of several candidates, each dropped where none takes a quantified function
    /// argument at a type that fixes its group.
    NoInstanceAtCandidates {
        key: &'graph [KeyElement],
        at: SourceRef,
    },
    /// A name a keyworded form binds or a `USING … SCOPE` surfaces, bound to a quantified function
    /// and read at `at` anywhere but the head of a call. The load's walk raises it, from the
    /// binder's type. A `$` read is an error of the shape writing the quote it left, `left`, whose
    /// code it is written in.
    QuantifiedRead {
        name: BinderSymbol,
        site: Site,
        left: Option<Segment>,
        at: SourceRef,
    },
    /// A quantified function spliced, or offered by an `EVAL`, at `at`: either passes its value
    /// into code, where no instance of it is made. The load's walk raises it, from the binder's
    /// type.
    QuantifiedPassed {
        name: BinderSymbol,
        site: Site,
        at: SourceRef,
    },
    /// A quantified function read as a value at `at` by a fellow member of its own component: the
    /// read needs an instance before any of the component's values exists. The load's walk raises
    /// it; binding everything at load lifts it.
    FellowInstance { name: BinderSymbol, at: SourceRef },
    /// A component containing an eager mention of one of its own members, found at the statement
    /// of the member declared first: its named members, and the key of each registration in it.
    EagerCycle {
        members: &'graph [BinderSymbol],
        definitions: &'graph [&'graph [KeyElement]],
        at: SourceRef,
    },
    /// A `$` or `\` mark at `at` that no quote value holds.
    MarkOutsideQuote { at: SourceRef },
    /// A form the shape builder does not resolve.
    Unsupported { form: BuiltinShapeId, at: SourceRef },
    /// A form whose body or branches are not the shape it declares.
    Malformed { form: BuiltinShapeId, at: SourceRef },
    /// A `USING` whose operand, at `at`, does not say where the shape is built which names it
    /// surfaces.
    Unsurfaced { at: SourceRef, site: Site },
    /// An operator run naming a symbol, at `at`, whose group no enclosing body holds.
    Unchained {
        symbol: KeywordSymbol,
        at: SourceRef,
    },
    /// An operator run whose symbols chain under two different groups; `at` is the second's.
    MixedGroups {
        first: KeywordSymbol,
        second: KeywordSymbol,
        at: SourceRef,
    },
    /// A `GROUP` — or a `USING` surfacing one — over a symbol another group already covers, or
    /// over one a `UNARY OP` has marked unary.
    RedeclaresGroup {
        symbol: KeywordSymbol,
        at: SourceRef,
    },
    /// A binary `OP` declaring a result type of its own whose symbol does not chain pairwise.
    ResultOutsidePairwise {
        symbol: KeywordSymbol,
        at: SourceRef,
    },
    /// An operator run whose chained node would spell a builtin form; `at` is the operator's.
    SpellsForm {
        symbol: KeywordSymbol,
        at: SourceRef,
    },
    /// A declaration naming `!=`, which is always the opposite of `==` and is declared by nobody.
    Derived {
        symbol: KeywordSymbol,
        at: SourceRef,
    },
    /// A part read as a quote, or as a container of quotes, written some other way.
    Unquoted {
        form: BuiltinShapeId,
        part: QuotedPart,
        at: SourceRef,
    },
    /// A part read as written whose syntax admits none of its slot's types; `index` counts the
    /// form's elements from zero, and `slot` is the first overload's type there.
    Inadmissible {
        form: BuiltinShapeId,
        index: usize,
        slot: KType,
        at: SourceRef,
    },
    /// A value dict written with a `_` key, whose default has no reading yet.
    DictDefault { site: Site, at: SourceRef },
    /// A definition or bucket declaration at the key of a builtin expression shape, which is
    /// closed.
    ClosedBucket {
        key: &'graph [KeyElement],
        at: SourceRef,
    },
    /// A definition or bucket declaration whose key spells no keyword.
    NoKeyword { at: SourceRef },
    /// A definition whose head ranks a slot, which only a bucket declaration may.
    RankedDefinition { at: SourceRef },
    /// A binder or bucket declaration that is not its statement's own expression.
    NestedBinder { at: SourceRef },
    /// Two rankings of one key that meet: a declaration or definition seeing another, or a
    /// keyworded use seeing both.
    RankingDisagrees {
        key: &'graph [KeyElement],
        at: SourceRef,
    },
    /// A keyworded use at a key with no builtin overload and no registration visible to it.
    NoCandidate {
        key: &'graph [KeyElement],
        at: SourceRef,
    },
    /// A registration whose closed operand types meet those of the builtin overload `builtin` at
    /// its key, whose operands are not all `Any`.
    Overlaps {
        key: &'graph [KeyElement],
        builtin: KType,
        at: SourceRef,
    },
    /// A keyworded use none of whose candidates can admit its `arguments`' static types. Each of
    /// `shapes`, the candidates with a shape, names its refusal on a line of its own
    /// ([`refused_lines`]): each argument shown by the end that decides against its slot, or —
    /// where some argument is an instance argument — `listed`, each argument's upper end or scheme,
    /// against the whole shape.
    NoAdmittingCandidate {
        key: &'graph [KeyElement],
        arguments: &'graph [Interval],
        listed: &'graph [DeclaredType<Parametric>],
        members: &'graph [ListedMember],
        shapes: &'graph [DeclaredType<Parametric>],
        at: SourceRef,
    },
    /// A keyworded use whose last candidate a builtin's type rule dropped, the argument's static
    /// type `of`, named through its bound, naming no field `field` the rule needs; or a field read
    /// through a run-bound name whose bound, `written` as the program spells it, declares none.
    NoField {
        of: Parametric,
        written: Option<AsWritten>,
        field: BinderSymbol,
        at: SourceRef,
    },
    /// A member read whose operand's static type `of`, a signature named through its bound, names
    /// no member `member`.
    NoMember {
        of: Parametric,
        member: BinderSymbol,
        at: SourceRef,
    },
    /// A `MODULE` or `GROUP` body reading `name` from outside it — bound neither by the body nor by
    /// a top-level statement — where its `OVER` list does not name it. A registration is named by
    /// its key.
    Unlisted { name: BinderSymbol, at: SourceRef },
    /// A type expression reading a type member through a module built by an expression written in
    /// place, at `at`, whose content the load cannot see: the run builds no module there.
    OpenPathInType { at: SourceRef },
    /// A quantified member read anywhere but a call's head whose scheme names `parameter`, a head
    /// parameter its module's signature leaves unpinned, which the load cannot name there.
    UnpinnedMember {
        member: BinderSymbol,
        parameter: BinderSymbol,
        at: SourceRef,
    },
    /// A keyworded use every candidate of which always admits its arguments' static types, none of
    /// which ranks first, and no builtin among them.
    Ambiguous {
        key: &'graph [KeyElement],
        arguments: &'graph [DeclaredType<Parametric>],
        members: &'graph [ListedMember],
        count: usize,
        at: SourceRef,
    },
    /// A callable body whose static type can never satisfy its declared return.
    ReturnNeverSatisfied {
        refused: NeverSatisfied,
        at: SourceRef,
    },
    /// An ascription whose operand's static type can never satisfy its type.
    AscriptionNeverSatisfied {
        refused: NeverSatisfied,
        at: SourceRef,
    },
    /// A view of a view at `ascribed` that shows `member`, a value slot or a keyworded member's
    /// key, where its source hides it.
    ViewReveals {
        member: Symbol,
        ascribed: KType,
        at: SourceRef,
    },
    /// An annotated binder whose value's static type can never satisfy its annotation.
    AnnotationNeverSatisfied {
        refused: NeverSatisfied,
        at: SourceRef,
    },
    /// A call by name whose callee is exactly an unquantified function its argument's static type
    /// `payload` can never satisfy the parameters of, the record type `parameters`, or a quantified
    /// one whose group the argument's static type can never solve. Each is named through its bound.
    /// `rebounds` are the bounds a quantified callee's group writes over names, written into
    /// `callee` once they close.
    CallNeverSatisfied {
        callee: DeclaredType<Parametric>,
        rebounds: Rebounds<'graph>,
        payload: Interval,
        parameters: Parametric,
        at: SourceRef,
    },
    /// A spread, `..value`, whose static type, named through its bound, can never be a list.
    SpreadNeverAList { value: Parametric, at: SourceRef },
    /// A splice, `$..value`, whose static type, named through its bound, can never be a list of
    /// code.
    SpliceNeverCode { value: Parametric, at: SourceRef },
    /// A quote holding a splice whose `$` name names a fellow member of the knot its binder ties:
    /// it is composed when it is born, before that knot is tied.
    SpliceInKnot { at: SourceRef },
    /// A read whose argument's static type can never read its list, dict or string head, each
    /// named through its bound; worded as a call by name's where a binding closes the head to a
    /// function.
    ReadNeverSatisfied {
        container: Parametric,
        argument: Parametric,
        /// Where the head is a value member of a module the load cannot see: its name and the
        /// type the module carries, which a binding closes, the member read at its declaration.
        member: Option<(ValueSymbol, Parametric)>,
        at: SourceRef,
    },
    /// A construction whose payload does not satisfy the head's representation, `refused`'s wanted
    /// type; the head itself where it is a family the payload does not solve.
    PayloadNeverFits {
        refused: NeverSatisfied,
        head: Parametric,
        at: SourceRef,
    },
    /// A type applied to a payload that is no newtype and no family.
    ConstructsNothing { head: KType, at: SourceRef },
    /// A data member of a cyclic component whose value reaches itself through lists, dicts, records
    /// and constructions through families alone.
    NoFiniteType { name: BinderSymbol, at: SourceRef },
    /// A dict literal's key whose static type is no string, number or bool.
    KeyNeverScalar { value: Parametric, at: SourceRef },
    /// An `EVAL` whose operand's static type can never be code.
    NotCode {
        refused: NeverSatisfied,
        at: SourceRef,
    },
    /// A callable's body, not written as a quote, whose static type can never be code.
    BodyNotCode {
        refused: NeverSatisfied,
        at: SourceRef,
    },
    /// A callable's body, not written as a quote, reading `name`, one of the callable's own
    /// parameters, which only a body reads.
    ParameterOutsideBody { name: BinderSymbol, at: SourceRef },
    /// A view ascription whose operand's static type can never be a module.
    NotAModule {
        refused: NeverSatisfied,
        at: SourceRef,
    },
    /// A view ascription at a type the view door never takes: no one application of a signature.
    /// `ascribed` is written over names.
    NotASignature { ascribed: Parametric, at: SourceRef },
    /// An `EVAL` of traced code whose static type can never satisfy the type the `EVAL` declares.
    EvalNeverSatisfied {
        refused: NeverSatisfied,
        at: SourceRef,
    },
    /// A closed type that does not elaborate.
    Type { error: Elaboration, at: SourceRef },
    /// An arm set's key that is no guard: a nested quote, or a marked name as a label.
    NotAGuard { at: SourceRef },
    /// A `UNION` declaring one variant, which is the same type as that variant.
    LoneVariant { name: TypeSymbol, at: SourceRef },
    /// A `MATCH` none of whose arms can ever admit its scrutinee, of static type at most
    /// `scrutinee`; `union` is the union clause of a `MATCH … UNDER`, named as `written`.
    NoAdmittingArm {
        scrutinee: Parametric,
        union: Option<Parametric>,
        written: Option<AsWritten>,
        at: SourceRef,
    },
    /// A `MATCH` `count` of whose arms always admit its scrutinee, none ranking first: of static
    /// type at most `scrutinee`.
    AmbiguousArms {
        count: usize,
        scrutinee: Parametric,
        at: SourceRef,
    },
    /// A `MATCH … UNDER` clause that is no union.
    /// `written` is the bound a run-bound clause was written with, which the message suggests.
    NotUnion {
        clause: Parametric,
        written: Option<AsWritten>,
        at: SourceRef,
    },
    /// A `MATCH … UNDER` arm's `label` naming no variant of `union`.
    NoVariant {
        label: Symbol,
        union: Parametric,
        at: SourceRef,
    },
    /// A `MATCH … UNDER` with no `_` arm and no arm for the variant `variant` of `union`.
    Uncovered {
        union: Parametric,
        variant: Parametric,
        at: SourceRef,
    },
    /// Two guards of one arm set that are one `guard`; `at` is the second's.
    RepeatedGuard {
        guard: Repeated<'graph>,
        first: SourceRef,
        at: SourceRef,
    },
    /// A refusal an instance the load made answered, under the binding the call at `call` passes:
    /// the call that entered the refusing instance.
    UnderCall {
        call: SourceRef,
        refusal: &'graph ShapeError<'graph>,
    },
    /// `refusal` of a check a `FOR ALL` name's bound does not settle, beside what the bound leaves
    /// unstated.
    Unstated {
        unstated: Unstated,
        refusal: &'graph ShapeError<'graph>,
    },
    /// `refusal` of a use of an opaque value, beside `read`, the read that made it opaque: a part
    /// whose static type is exactly an erasing type.
    Opaque {
        read: SourceRef,
        refusal: &'graph ShapeError<'graph>,
    },
    /// An opaque value used at `at` as `use_` says, a use that admits what an erasing type holds.
    OpaqueUse { use_: OpaqueUse, at: SourceRef },
    /// A `binder` at `at` declared at `written`, a type that erases what it holds: a callable's
    /// slot or return, an `EVAL`'s result, or a `LET`'s annotation. `hint` is the closed type the
    /// load gives a return's body, where it erases nothing.
    Erasing {
        written: KType,
        binder: ErasingBinder,
        hint: Option<KType>,
        at: SourceRef,
    },
    /// A callable's return or an `EVAL`'s result, by `binder`, declared `Module` at `at`.
    ModuleReturn {
        binder: ErasingBinder,
        at: SourceRef,
    },
    /// A callable a slot of which binds a variable, or whose type reads a piece of a variable it
    /// solves (`piece`), read at `at` anywhere but the head of a call.
    BindingRead { at: SourceRef, piece: bool },
    /// A call's argument at `at`, at a slot binding the variable `parameter`, that is not written as
    /// a type: the type it names is computed at run, so no call's type could be read at load.
    ComputedType {
        parameter: TypeSymbol,
        at: SourceRef,
    },
    /// A recursion through the call at `at` whose calls, composed around it, give `name` a type
    /// built over itself, which no binding the load can bound gives: the name needs a declared
    /// recursive type.
    Grows { name: BinderSymbol, at: SourceRef },
}

/// Which part of a form a quote, or a container of quotes, was wanted for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum QuotedPart {
    Head,
    Symbol,
    Arms,
    Variants,
    Quantifiers,
    Members,
    Captures,
    Except,
}

impl QuotedPart {
    /// The part a slot under `role` holds, for a role read as a quote or a container.
    pub(crate) fn of(role: Role) -> QuotedPart {
        match role {
            Role::Head => QuotedPart::Head,
            Role::Data => QuotedPart::Symbol,
            Role::Branches(_) => QuotedPart::Arms,
            Role::Definition(DefinitionKind::Union) => QuotedPart::Variants,
            Role::Definition(DefinitionKind::Members) => QuotedPart::Members,
            Role::Quantifiers => QuotedPart::Quantifiers,
            Role::Captures => QuotedPart::Captures,
            Role::Body(BodyKind::Excepted) => QuotedPart::Except,
            _ => unreachable!("only a part read as a quote or a container of quotes is unquoted"),
        }
    }

    /// How the part is written, as a diagnostic tells the writer to write it.
    fn spelling(self) -> &'static str {
        match self {
            QuotedPart::Head => "head as a quote: write #(…)",
            QuotedPart::Symbol => "symbol as a quote: write #(…)",
            QuotedPart::Arms => "arms as a dict of quotes: write #{…}",
            QuotedPart::Variants => "variants as a dict of quotes: write #{…}",
            QuotedPart::Quantifiers => {
                "quantifiers as a list or dict of quotes: write #[…] or #{…}"
            }
            QuotedPart::Members => "members as a list of quotes: write #[…]",
            QuotedPart::Captures => "captures as a list of quotes: write #[…]",
            QuotedPart::Except => "`EXCEPT` block as a quote: write #(…)",
        }
    }
}

impl ShapeError<'_> {
    /// Where the error was found: a rebind's second declaration, every other error's `at`.
    pub fn at(&self) -> SourceRef {
        match self {
            ShapeError::Rebind { second, .. } => *second,
            ShapeError::ShadowsBuiltin { at, .. }
            | ShapeError::Unbound { at, .. }
            | ShapeError::QuantifiedValue { at }
            | ShapeError::Unfixed { at, .. }
            | ShapeError::NoInstance { at, .. }
            | ShapeError::MemberUninstanced { at, .. }
            | ShapeError::AmbiguousInstance { at, .. }
            | ShapeError::TooManyKept { at, .. }
            | ShapeError::TooManyAsks { at, .. }
            | ShapeError::TooManyArms { at, .. }
            | ShapeError::NoInstanceAtCandidates { at, .. }
            | ShapeError::QuantifiedRead { at, .. }
            | ShapeError::QuantifiedPassed { at, .. }
            | ShapeError::FellowInstance { at, .. }
            | ShapeError::EagerCycle { at, .. }
            | ShapeError::MarkOutsideQuote { at }
            | ShapeError::Unsupported { at, .. }
            | ShapeError::Malformed { at, .. }
            | ShapeError::Unsurfaced { at, .. }
            | ShapeError::Unchained { at, .. }
            | ShapeError::MixedGroups { at, .. }
            | ShapeError::RedeclaresGroup { at, .. }
            | ShapeError::ResultOutsidePairwise { at, .. }
            | ShapeError::SpellsForm { at, .. }
            | ShapeError::Derived { at, .. }
            | ShapeError::Unquoted { at, .. }
            | ShapeError::Inadmissible { at, .. }
            | ShapeError::NotAGuard { at }
            | ShapeError::NoAdmittingArm { at, .. }
            | ShapeError::AmbiguousArms { at, .. }
            | ShapeError::NotUnion { at, .. }
            | ShapeError::NoVariant { at, .. }
            | ShapeError::Uncovered { at, .. }
            | ShapeError::LoneVariant { at, .. }
            | ShapeError::DictDefault { at, .. }
            | ShapeError::ClosedBucket { at, .. }
            | ShapeError::NoKeyword { at }
            | ShapeError::RankedDefinition { at }
            | ShapeError::NestedBinder { at }
            | ShapeError::RankingDisagrees { at, .. }
            | ShapeError::NoCandidate { at, .. }
            | ShapeError::Overlaps { at, .. }
            | ShapeError::NoAdmittingCandidate { at, .. }
            | ShapeError::NoField { at, .. }
            | ShapeError::NoMember { at, .. }
            | ShapeError::Unlisted { at, .. }
            | ShapeError::BodyNotCode { at, .. }
            | ShapeError::ParameterOutsideBody { at, .. }
            | ShapeError::OpenPathInType { at }
            | ShapeError::UnpinnedMember { at, .. }
            | ShapeError::Ambiguous { at, .. }
            | ShapeError::ReturnNeverSatisfied { at, .. }
            | ShapeError::AscriptionNeverSatisfied { at, .. }
            | ShapeError::ViewReveals { at, .. }
            | ShapeError::AnnotationNeverSatisfied { at, .. }
            | ShapeError::CallNeverSatisfied { at, .. }
            | ShapeError::ReadNeverSatisfied { at, .. }
            | ShapeError::PayloadNeverFits { at, .. }
            | ShapeError::ConstructsNothing { at, .. }
            | ShapeError::KeyNeverScalar { at, .. }
            | ShapeError::NoFiniteType { at, .. }
            | ShapeError::SpreadNeverAList { at, .. }
            | ShapeError::SpliceNeverCode { at, .. }
            | ShapeError::SpliceInKnot { at }
            | ShapeError::NotCode { at, .. }
            | ShapeError::NotAModule { at, .. }
            | ShapeError::NotASignature { at, .. }
            | ShapeError::EvalNeverSatisfied { at, .. }
            | ShapeError::Type { at, .. }
            | ShapeError::RepeatedGuard { at, .. }
            | ShapeError::ComputedType { at, .. }
            | ShapeError::BindingRead { at, .. }
            | ShapeError::Erasing { at, .. }
            | ShapeError::ModuleReturn { at, .. }
            | ShapeError::Grows { at, .. } => *at,
            ShapeError::UnderCall { refusal, .. }
            | ShapeError::Unstated { refusal, .. }
            | ShapeError::Opaque { refusal, .. } => refusal.at(),
            ShapeError::OpaqueUse { at, .. } => *at,
        }
    }

    /// The error rendered, led by where it was found (`path:line:col: `), with its names spelled
    /// through `symbols` and its types through `types`.
    pub fn display<'x, 'run, 'p, 'reg>(
        &'x self,
        symbols: &'x SymbolInterner,
        types: &'x Chain<'run, 'p, 'reg, '_>,
    ) -> ShapeErrorDisplay<'x, 'run, 'p, 'reg> {
        ShapeErrorDisplay {
            error: self,
            symbols,
            types,
        }
    }
}

/// A [`ShapeError`] beside the interner its names render through and the registry its types
/// render through.
pub struct ShapeErrorDisplay<'x, 'run, 'p, 'reg> {
    error: &'x ShapeError<'x>,
    symbols: &'x SymbolInterner,
    types: &'x Chain<'run, 'p, 'reg, 'x>,
}

/// The message its boundary writes: its holes filled and its labels defined after it
/// ([`labelled`]).
impl fmt::Display for ShapeErrorDisplay<'_, '_, '_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&labelled(self.raw(), self.types, self.symbols))
    }
}

impl ShapeErrorDisplay<'_, '_, '_, '_> {
    /// The message with each type it names as a hole, for a message that holds it.
    pub fn raw(&self) -> impl fmt::Display + '_ {
        fmt::from_fn(move |f| self.holed(f))
    }

    fn holed(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.error.at())?;
        self.message(f)
    }
}

/// A [`ShapeErrorDisplay`] worded without where the error was found: what an `EXCEPT`'s `Fault`
/// holds as its `message`.
pub struct Unlocated<'x, 'run, 'p, 'reg>(ShapeErrorDisplay<'x, 'run, 'p, 'reg>);

impl fmt::Display for Unlocated<'_, '_, '_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = fmt::from_fn(|f| self.0.message(f));
        f.write_str(&labelled(message, self.0.types, self.0.symbols))
    }
}

impl<'x, 'run, 'p, 'reg> ShapeErrorDisplay<'x, 'run, 'p, 'reg> {
    /// The error's message alone, without where it was found.
    pub fn unlocated(self) -> Unlocated<'x, 'run, 'p, 'reg> {
        Unlocated(self)
    }
}

impl ShapeErrorDisplay<'_, '_, '_, '_> {
    /// The error's message, after where it was found.
    fn message(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = |name: &BinderSymbol| self.symbols.display(name.symbol());
        // A refusal stores the types it judged, written over names, and words them here.
        let bump = crate::memory::Bump::new();
        let scratch: BumpAllocator<'_> = &bump;
        let above = |ty: Parametric| crate::type_lattice::bound_above(self.types, scratch, ty);
        // A never-satisfies refusal a signature decided names the member its value's lacks, as a
        // member read's refusal does.
        let lacked = |f: &mut fmt::Formatter<'_>, refused: &NeverSatisfied| match refused
            .lacked(self.types)
        {
            Some(member) => write!(
                f,
                ": {} has no member {}",
                in_message(above(refused.value.lower)),
                name(&member)
            ),
            None => Ok(()),
        };
        // Two views' carriers of one name print alike, so a refusal between them says they are two.
        let alike = |f: &mut fmt::Formatter<'_>,
                     shown: Shown,
                     against: DeclaredType<Parametric>| {
            let carrier = |ty: DeclaredType<Parametric>| match ty {
                DeclaredType::Type(ty) => match self.types.node(ty) {
                    TypeNode::Carrier { name, .. } => Some((ty, name)),
                    _ => None,
                },
                DeclaredType::Scheme(_) => None,
            };
            match (shown, carrier(against)) {
                (Shown::Is(shown), Some((other, name)))
                    if carrier(shown).is_some_and(|(one, named)| one != other && named == name) =>
                {
                    write!(
                        f,
                        "\n  these are two different carriers, both named `{}`",
                        in_message(other)
                    )
                }
                _ => Ok(()),
            }
        };
        // Whether some value of the type `value` satisfies `wanted`, as a refusal of it says: one
        // `value` admits, where all of `wanted` lies within it.
        let may = |value: Parametric, wanted: KType| {
            let could = |value: Parametric| {
                let within = crate::type_lattice::meet(self.types, scratch, above(value), wanted);
                let value = Interval::point(value);
                within == wanted
                    || super::question::unsatisfiable(self.types, scratch, value, wanted.into())
                        .is_none()
            };
            may_satisfy(match self.types.node(value) {
                TypeNode::Union { members } => members.iter().any(could),
                _ => could(value),
            })
        };
        let operator = |symbol: &KeywordSymbol| self.symbols.display(symbol.symbol());
        match self.error {
            ShapeError::UnderCall { call, refusal } => {
                refusal.display(self.symbols, self.types).message(f)?;
                let text = call.text();
                write!(f, "\n  in ({}) at {call}", super::fault::ungrouped(&text))
            }
            ShapeError::Unstated { unstated, refusal } => {
                refusal.display(self.symbols, self.types).message(f)?;
                match unstated {
                    Unstated::Bound { name, bound } => write!(
                        f,
                        "\n  `{0}`'s bound does not say so; `FOR ALL #{{{0}: {1}}}` would",
                        in_message(*name),
                        in_message(*bound)
                    ),
                    Unstated::Never { name } => write!(
                        f,
                        "\n  no bound on `{0}` can say so: a bound says only what every `{0}` is \
                         at most",
                        in_message(*name)
                    ),
                }
            }
            ShapeError::Opaque { read, refusal } => {
                refusal.display(self.symbols, self.types).message(f)?;
                let text = read.text();
                write!(
                    f,
                    "\n  `{}` at {read} is read at a type that hides what it holds",
                    super::fault::ungrouped(&text)
                )
            }
            ShapeError::OpaqueUse { use_, .. } => f.write_str(match use_ {
                OpaqueUse::Applied => "an opaque value can't be applied",
                OpaqueUse::Compared => "an opaque value can't be compared",
                OpaqueUse::Guarded => "an opaque value can't be matched against guards",
                OpaqueUse::Ascribed => "an opaque value can't be retyped with `:!`",
                OpaqueUse::LeftToCall => {
                    "an opaque value can't be passed to a call whose overload the load can't select"
                }
            }),
            ShapeError::Erasing {
                written,
                binder,
                hint,
                ..
            } => {
                let shown = |ty: &KType| in_message(*ty).to_string();
                let hint = hint.as_ref().map(shown);
                super::typed::write_erasing(f, &shown(written), *binder, hint.as_deref())
            }
            ShapeError::ModuleReturn { binder, .. } => {
                super::typed::write_module_return(f, *binder)
            }
            ShapeError::BindingRead { piece: false, .. } => f.write_str(
                "a slot of this callable binds a type its call names, so it is read only at the \
                 head of a call; wrap it in an `FN` that writes the type, or pass it in a module \
                 typed by a signature that declares it",
            ),
            ShapeError::BindingRead { piece: true, .. } => f.write_str(
                "this callable's type reads a piece of a type its call solves, so it is read only \
                 at the head of a call; wrap it in an `FN` that writes the piece, or pass it in a \
                 module typed by a signature that declares it",
            ),
            ShapeError::ComputedType { parameter, .. } => {
                let parameter = self.symbols.display(parameter.symbol());
                write!(
                    f,
                    "the type `{parameter}` names is computed at run; write a type here, or pass \
                     it through a `:Type` parameter of a callable whose return does not read it"
                )
            }
            ShapeError::Grows { name: grown, at } => {
                let text = at.text();
                let grown = name(grown);
                write!(
                    f,
                    "each turn of the recursion through ({}) builds the type of `{grown}` over \
                     itself: declare `{grown}` at a recursive type",
                    super::fault::ungrouped(&text)
                )
            }
            ShapeError::Rebind {
                name: bound, first, ..
            } => write!(f, "`{}` is bound twice; first at {first}", name(bound)),
            ShapeError::ShadowsBuiltin { name: bound, .. } => write!(
                f,
                "`{}` names a builtin, which cannot be rebound",
                name(bound)
            ),
            ShapeError::Unbound { name: read, .. } => {
                write!(f, "`{}` names no binding visible here", name(read))
            }
            ShapeError::QuantifiedValue { .. } => f.write_str(
                "this keyworded form binds a quantified function as the body's value, which is \
                 read only at the head of a call; end the body with another statement",
            ),
            ShapeError::Unfixed {
                variables, wanted, ..
            } => {
                let types = |f: &mut fmt::Formatter<'_>| {
                    for (index, variable) in variables.iter().enumerate() {
                        let gap = if index == 0 { "" } else { " " };
                        write!(f, "{gap}`{}`", self.symbols.display(variable.symbol()))?;
                    }
                    Ok(())
                };
                match wanted {
                    None => {
                        f.write_str("nothing fixes ")?;
                        types(f)?;
                        f.write_str(
                            " here: a quantified function is read only at the head of a call, \
                             held by a `LET` whose value its body does not return, or where the \
                             type it is wanted at solves its group",
                        )
                    }
                    Some(wanted) => {
                        write!(f, "{} does not fix ", in_message(above(*wanted)))?;
                        types(f)
                    }
                }
            }
            ShapeError::NoInstance { scheme, wanted, .. } => write!(
                f,
                "{} has no instance under {}",
                in_message(*scheme),
                in_message(above(*wanted))
            ),
            ShapeError::MemberUninstanced {
                name: member,
                carried,
                wanted,
                at,
            } => {
                use super::application::{MemberInstance, member_instance_closed};
                let closed = |ty: Parametric| self.types.concrete(ty);
                let instanced = closed(*carried).and_then(|carried| {
                    let wanted = match wanted {
                        Some(wanted) => Some(closed(*wanted)?),
                        None => None,
                    };
                    Some(member_instance_closed(
                        self.types, scratch, carried, *member, wanted,
                    ))
                });
                let fresh = match instanced {
                    Some(MemberInstance::Unfixed { variables }) => ShapeError::Unfixed {
                        variables,
                        wanted: *wanted,
                        at: *at,
                    },
                    Some(MemberInstance::NoInstance(scheme)) => ShapeError::NoInstance {
                        scheme,
                        rebounds: Rebounds::NONE,
                        wanted: wanted.unwrap_or(KType::ANY.into()),
                        at: *at,
                    },
                    _ => {
                        return write!(
                            f,
                            "member {} has no instance here",
                            self.symbols.display(member.symbol())
                        );
                    }
                };
                fresh.display(self.symbols, self.types).message(f)
            }
            ShapeError::QuantifiedRead { name: read, .. } => write!(
                f,
                "`{}` is quantified, so it is read only at the head of a call; wrap it in an \
                 unquantified `FN` to pass it",
                name(read)
            ),
            ShapeError::QuantifiedPassed { name: read, .. } => write!(
                f,
                "`{}` is quantified, and a splice or an `EVAL`'s offer passes its value into code, \
                 where no instance of it is made; wrap it in an unquantified `FN` to pass it",
                name(read)
            ),
            ShapeError::FellowInstance { name: read, .. } => write!(
                f,
                "`{}` is generic, and a binding in the same cycle reads it as a value before any \
                 instance of it exists; call it inside a `FN` that writes its types instead",
                name(read)
            ),
            ShapeError::EagerCycle {
                members,
                definitions,
                ..
            } => {
                f.write_str("these bindings need each other's values before any of them exists:")?;
                for member in members.iter() {
                    write!(f, " `{}`", name(member))?;
                }
                for key in definitions.iter() {
                    write!(f, " `{}`", self.key(key))?;
                }
                Ok(())
            }
            ShapeError::MarkOutsideQuote { .. } => f.write_str(
                "a `$` or `\\` mark belongs to a quote value, and no quote value holds this one",
            ),
            ShapeError::Unsupported { form, .. } => {
                write!(f, "`{form:?}` is not supported here yet")
            }
            ShapeError::Malformed { form, .. } => {
                write!(f, "`{form:?}` is not the shape it declares")
            }
            ShapeError::Unsurfaced { .. } => f.write_str(
                "`USING` cannot tell which names this module surfaces; \
                 ascribe it here: `USING (m :! Sig) SCOPE (…)`",
            ),
            ShapeError::Unchained { symbol, .. } => write!(
                f,
                "`{}` chains under a group no body around it holds; \
                 surface it here: `USING <group> SCOPE (…)`",
                operator(symbol)
            ),
            ShapeError::MixedGroups { first, second, .. } => write!(
                f,
                "`{}` and `{}` chain under different groups, so this run has no one shape; \
                 parenthesize it",
                operator(first),
                operator(second)
            ),
            ShapeError::RedeclaresGroup { symbol, .. } => write!(
                f,
                "`{}` already chains another way; a symbol chains one way in one program",
                operator(symbol)
            ),
            ShapeError::ResultOutsidePairwise { symbol, .. } => write!(
                f,
                "`{}` declares a result of its own, which only a pairwise operator may do",
                operator(symbol)
            ),
            ShapeError::SpellsForm { symbol, .. } => write!(
                f,
                "a run of `{}` chains into a node spelling a builtin form",
                operator(symbol)
            ),
            ShapeError::Derived { symbol, .. } => write!(
                f,
                "`{}` is always the opposite of `==` and is declared by nobody",
                operator(symbol)
            ),
            ShapeError::Unquoted { form, part, .. } => {
                write!(f, "`{form:?}` takes its {}", part.spelling())
            }
            ShapeError::Inadmissible {
                form, index, slot, ..
            } => write!(
                f,
                "`{form:?}` takes {} as its part {index}",
                in_message(*slot)
            ),
            ShapeError::DictDefault { .. } => {
                f.write_str("a dict's `_` default is not supported yet")
            }
            ShapeError::NotAGuard { .. } => f.write_str(
                "an arm's guard is a type or a scalar literal under `MATCH … WITH`, and a label \
                 under `MATCH … UNDER`",
            ),
            ShapeError::NoAdmittingArm {
                scrutinee,
                union,
                written,
                ..
            } => {
                let union = union.map(|union| {
                    fmt::from_fn(move |f| written_or(f, *written, union, self.symbols))
                });
                arm_refused(f, *scrutinee, union, None)
            }
            ShapeError::AmbiguousArms {
                count, scrutinee, ..
            } => arm_refused(f, *scrutinee, None::<&str>, Some(*count)),
            ShapeError::NotUnion {
                clause, written, ..
            } => {
                write!(
                    f,
                    "`MATCH … UNDER` takes a union, and {} is not one",
                    in_message(*clause)
                )?;
                // A nominal or a family's application may be a variant, which names no union.
                match self.types.node(*clause) {
                    // A name a run binds may be bound to a lone variant at some binding.
                    TypeNode::Lexical { bound, .. }
                        if super::variants(self.types, bound).is_some() =>
                    {
                        f.write_str(
                            ": it is bound where the program runs, maybe to a lone variant; \
                             spell the clause UNDER ",
                        )?;
                        written_or(f, *written, bound, self.symbols)
                    }
                    TypeNode::Lexical { bound, .. } => {
                        f.write_str(": it is bound where the program runs, and its bound ")?;
                        written_or(f, *written, bound, self.symbols)?;
                        f.write_str(" is no union")
                    }
                    TypeNode::SetMember { .. } | TypeNode::ConstructorApply { .. } => {
                        write!(f, "; a lone variant is not its union")
                    }
                    _ => Ok(()),
                }
            }
            ShapeError::NoVariant { label, union, .. } => write!(
                f,
                "{} names no variant of {}",
                self.symbols.display(*label),
                in_message(*union)
            ),
            ShapeError::Uncovered { union, variant, .. } => write!(
                f,
                "this `MATCH … UNDER {}` has no arm for {}; add a `_` arm to default it",
                in_message(*union),
                in_message(*variant)
            ),
            ShapeError::LoneVariant { name, .. } => write!(
                f,
                "UNION {} declares one variant; declare a single tagged type with NEWTYPE",
                self.symbols.display(name.symbol())
            ),
            ShapeError::ClosedBucket { key, .. } => write!(
                f,
                "`{}` is a builtin expression shape, which no definition adds to",
                self.key(key)
            ),
            ShapeError::NoKeyword { .. } => {
                f.write_str("a definition's head must spell at least one keyword")
            }
            ShapeError::RankedDefinition { .. } => f.write_str(
                "a definition's head ranks no slot; declare the ranking on its own: `EXPR #(…)`",
            ),
            ShapeError::NestedBinder { .. } => {
                f.write_str("a binding must be its statement's own expression, not a part of one")
            }
            ShapeError::RankingDisagrees { key, .. } => {
                write!(f, "`{}` is ranked two ways here", self.key(key))
            }
            ShapeError::NoCandidate { key, .. } => {
                write!(f, "`{}` has no overload visible here", self.key(key))
            }
            ShapeError::Overlaps { key, builtin, .. } => write!(
                f,
                "this overload of `{}` takes operands the builtin {} already takes",
                self.key(key),
                in_message(*builtin)
            ),
            ShapeError::AmbiguousInstance { key, .. } => write!(
                f,
                "the overloads of `{}` this call keeps want this function at different types; \
                 ascribe it",
                self.key(key)
            ),
            ShapeError::TooManyKept { key, kept, .. } => write!(
                f,
                "this use of `{}` keeps {kept} overloads, but a use keeps at most {}, so its \
                 selection can be stored",
                self.key(key),
                super::MOST_KEPT
            ),
            ShapeError::TooManyAsks { key, asks, .. } => write!(
                f,
                "this use of `{}` asks {asks} questions to select among its overloads, but a \
                 selection stores at most {}",
                self.key(key),
                u16::MAX
            ),
            ShapeError::TooManyArms { arms, .. } => write!(
                f,
                "this `MATCH` has {arms} arms, but a `MATCH` has at most {}, so which arms run \
                 can be stored",
                super::MOST_KEPT
            ),
            ShapeError::NoInstanceAtCandidates { key, .. } => write!(
                f,
                "no overload of `{}` takes this function at a type that fixes its group",
                self.key(key)
            ),
            ShapeError::NoAdmittingCandidate {
                key,
                arguments,
                listed: listing,
                members,
                shapes,
                ..
            } => {
                let listing = member_listed(self.types, scratch, listing, members);
                // Listed against the whole shape only where some argument is quantified; else
                // each argument against its slot, a member at the type its module declares it at.
                let (arguments, listing) = match listing.iter().any(|ty| ty.as_scheme().is_some()) {
                    true => (&arguments[..], listing),
                    false => {
                        let arguments = scratch.alloc_slice_copy(arguments);
                        for (position, ..) in members.iter() {
                            let at = usize::from(*position);
                            if let Some(DeclaredType::Type(ty)) = listing.get(at) {
                                arguments[at] = Interval::point(*ty);
                            }
                        }
                        (&*arguments, &[][..])
                    }
                };
                let noun = match arguments.len() {
                    1 => "this argument",
                    _ => "these arguments",
                };
                write!(f, "no overload of `{}` admits {noun}:", self.key(key))?;
                // One type as it is, several in parentheses.
                let listed = |f: &mut fmt::Formatter<'_>,
                              count: usize,
                              one: &dyn Fn(&mut fmt::Formatter<'_>, usize) -> fmt::Result| {
                    if count > 1 {
                        f.write_str("(")?;
                    }
                    for index in 0..count {
                        if index > 0 {
                            f.write_str(", ")?;
                        }
                        one(f, index)?;
                    }
                    if count > 1 {
                        f.write_str(")")?;
                    }
                    Ok(())
                };
                for shape in shapes.iter() {
                    let (shown, against, may) =
                        refused_lines(self.types, scratch, arguments, listing, *shape);
                    f.write_str("\n  ")?;
                    listed(f, shown.len(), &|f, index| {
                        write!(f, "{}", shown[index].display())
                    })?;
                    write!(f, ", which {} satisfy ", may_satisfy(may))?;
                    listed(f, against.len(), &|f, index| {
                        write!(f, "{}", in_message(against[index]))
                    })?;
                    if let ([one], [other]) = (&shown[..], &against[..]) {
                        alike(f, *one, *other)?;
                    }
                }
                Ok(())
            }
            // `Module` declares no member, whatever name the module is carried at.
            ShapeError::NoField { of, field, .. }
                if above(*of) == KType::EMPTY_SIGNATURE
                    && !matches!(self.types.node(*of), TypeNode::Lexical { .. }) =>
            {
                write!(
                    f,
                    "{} declares no member {}; read it through a `MATCH … WITH` guard naming a \
                     signature that does",
                    in_message(above(*of)),
                    name(field)
                )
            }
            // A run-bound name's read is refused by its bound.
            // A read through a run-bound name, or a union holding one, its bound licenses.
            ShapeError::NoField {
                of, written, field, ..
            } if self.types.concrete(*of).is_none()
                && matches!(
                    self.types.node(*of),
                    TypeNode::Lexical { .. } | TypeNode::Projection { .. } | TypeNode::Union { .. }
                ) =>
            {
                write!(
                    f,
                    "{} has no field {}: its bound ",
                    in_message(*of),
                    name(field),
                )?;
                written_or(f, *written, above(*of), self.symbols)?;
                write!(
                    f,
                    " declares none; a body reads a field only some bindings have through \
                     `MATCH … WITH`"
                )
            }
            ShapeError::NoField { of, field, .. }
                if *of != above(*of).into()
                    || matches!(self.types.node(*of), TypeNode::Union { .. }) =>
            {
                write!(
                    f,
                    "{} may have no field {}; read it through a `MATCH`",
                    in_message(above(*of)),
                    name(field)
                )
            }
            ShapeError::NoField { of, field, .. } => {
                write!(f, "{} has no field {}", in_message(above(*of)), name(field))
            }
            ShapeError::NoMember { of, member, .. } => write!(
                f,
                "{} has no member {}",
                in_message(above(*of)),
                name(member)
            ),
            ShapeError::Unlisted { name: read, .. } => {
                // A key is listed as its use is written, in parentheses.
                let listed = match read {
                    BinderSymbol::Key(_) => format!("({})", name(read)),
                    _ => name(read).to_string(),
                };
                write!(
                    f,
                    "`{}` is read from outside this module; list it under its `OVER`, as \
                     `OVER #[{listed}]`",
                    name(read)
                )
            }
            ShapeError::OpenPathInType { .. } => f.write_str(
                "this type reads a member of a module built by a call written in place, and a \
                 call in a type is never made; bind the call with `LET` to name its type",
            ),
            ShapeError::UnpinnedMember {
                member, parameter, ..
            } => write!(
                f,
                "`{}` is quantified over `{}`, which the load cannot name here; call it, or \
                 ascribe its module with `{}` pinned",
                name(member),
                name(parameter),
                name(parameter)
            ),
            ShapeError::Ambiguous {
                key,
                arguments,
                members,
                count,
                ..
            } => {
                let arguments = member_listed(self.types, scratch, arguments, members);
                selection_refused(f, key, arguments, Some(*count), self.symbols)
            }
            ShapeError::ReturnNeverSatisfied { refused, .. } => {
                let Worded {
                    shown: body,
                    wanted: returns,
                    may,
                } = refused.worded(self.types, scratch);
                write!(
                    f,
                    "this body returns {}, which {may} satisfy its declared return {}",
                    body.display(),
                    in_message(returns)
                )?;
                lacked(f, refused)?;
                alike(f, body, DeclaredType::Type(returns))
            }
            ShapeError::AscriptionNeverSatisfied { refused, .. } => {
                let Worded {
                    shown: value,
                    wanted: ascribed,
                    may,
                } = refused.worded(self.types, scratch);
                write!(
                    f,
                    "this value is {}, which {may} satisfy its ascription {}",
                    value.display(),
                    in_message(ascribed)
                )?;
                lacked(f, refused)?;
                alike(f, value, DeclaredType::Type(ascribed))
            }
            ShapeError::ViewReveals { member, .. } => write!(
                f,
                "this view shows `{}` where its source hides it: a view of a view must hide \
                 again everything its source hides",
                self.symbols.display(*member)
            ),
            ShapeError::AnnotationNeverSatisfied { refused, .. } => {
                let Worded {
                    shown: value,
                    wanted: annotated,
                    may,
                } = refused.worded(self.types, scratch);
                write!(
                    f,
                    "this value is {}, which {may} satisfy its annotation {}",
                    value.display(),
                    in_message(annotated)
                )?;
                lacked(f, refused)?;
                alike(f, value, DeclaredType::Type(annotated))
            }
            ShapeError::CallNeverSatisfied {
                callee,
                payload,
                parameters,
                rebounds,
                ..
            } => {
                let never =
                    super::question::unsatisfiable(self.types, scratch, *payload, *parameters);
                write!(
                    f,
                    "this argument is {}, which {} satisfy the parameters ",
                    shown_against(self.types, scratch, *payload, *parameters).display(),
                    may_satisfy(
                        never.is_none()
                            && !never_given(self.types, scratch, payload.upper, *parameters)
                            && !(settled(self.types, payload.upper)
                                && (matches!(callee, DeclaredType::Scheme(_))
                                    && rebounds.is_empty()
                                    || self.types.concrete(*parameters).is_some())),
                    )
                )?;
                let callee = match *callee {
                    DeclaredType::Type(function) => {
                        write!(f, "{} ", in_message(*parameters))?;
                        DeclaredType::Type(function)
                    }
                    DeclaredType::Scheme(scheme) => DeclaredType::Scheme(
                        crate::type_lattice::scheme_bound_above(self.types, scratch, scheme),
                    ),
                };
                write!(f, "of {}", in_message(callee))
            }
            ShapeError::PayloadNeverFits { refused, head, .. } if refused.wanted == *head => {
                write!(
                    f,
                    "{} cannot be solved against {}",
                    in_message(*head),
                    in_message(refused.value.upper)
                )
            }
            ShapeError::PayloadNeverFits { refused, head, .. } => write!(
                f,
                "{} cannot wrap {}: its representation is {}",
                in_message(*head),
                in_message(refused.value.upper),
                in_message(refused.wanted)
            ),
            ShapeError::ConstructsNothing { head, .. } => {
                write!(f, "{} is not callable", in_message(*head))
            }
            ShapeError::NoFiniteType { name: member, .. } => write!(
                f,
                "`{}` holds itself with no newtype between, so its value has no finite type",
                name(member)
            ),
            ShapeError::KeyNeverScalar { value, .. } => {
                write!(f, "{} cannot be a dict key", in_message(*value))
            }
            ShapeError::SpreadNeverAList { value, .. } => write!(
                f,
                "`..` spreads a list, and this value is {}, which {} be one",
                in_message(*value),
                may(*value, KType::LIST_OF_ANY)
            ),
            ShapeError::SpliceNeverCode { value, .. } => write!(
                f,
                "`$..` splices a list of code, and this value is {}, which {} be one",
                in_message(*value),
                may(*value, self.types.list(KType::ANY_CODE))
            ),
            ShapeError::SpliceInKnot { .. } => f.write_str(
                "a quote holding a splice is composed when it is born, so it cannot name a fellow \
                 member of the knot its binder ties",
            ),
            ShapeError::ReadNeverSatisfied {
                container,
                argument,
                member,
                at,
            } => {
                // A head a binding closes to a function is a call by name's, worded as the walk
                // words one it judges closed: a member read off a module at its declaration, a
                // scheme included.
                let declared = member.and_then(|(name, carried)| {
                    let carried = self.types.concrete(carried)?;
                    super::heads::member_declared(self.types, scratch, carried, name)
                });
                let callee = declared.map_or(DeclaredType::Type(*container), DeclaredType::into);
                let function = match callee {
                    DeclaredType::Type(head) => above(head).into(),
                    DeclaredType::Scheme(_) => callee,
                };
                if let TypeNode::KFunction { params, .. } = function.view(self.types).body {
                    let called = ShapeError::CallNeverSatisfied {
                        rebounds: Rebounds::NONE,
                        callee,
                        payload: Interval::point(*argument),
                        parameters: crate::values::record_type(self.types, scratch, params.iter()),
                        at: *at,
                    };
                    return called.display(self.symbols, self.types).message(f);
                }
                // A name is read as what its bound says, where it says anything.
                let container = match self.types.node(*container) {
                    TypeNode::Lexical { bound, .. } if bound != KType::ANY => &bound.into(),
                    _ => container,
                };
                // A name, a union or an unknown type may be one that reads.
                let open = |ty: Parametric| {
                    self.types.concrete(ty).is_none_or(|ty| ty == KType::ANY)
                        || matches!(self.types.node(ty), TypeNode::Union { .. })
                };
                write!(
                    f,
                    "{} {} be read by {}",
                    in_message(*container),
                    may_satisfy(open(*container) || open(*argument)),
                    in_message(*argument)
                )
            }
            ShapeError::NotAModule { refused, .. } => view_refused(
                f,
                ViewRefused::NotAModule(refused.worded(self.types, scratch).shown),
            ),
            ShapeError::NotASignature { ascribed, .. } => {
                view_refused(f, ViewRefused::NotASignature(*ascribed))
            }
            ShapeError::NotCode { refused, .. } => {
                let worded = refused.worded(self.types, scratch);
                write!(
                    f,
                    "this value is {}, which {} be code for `EVAL` to run",
                    worded.shown.display(),
                    worded.may
                )
            }
            ShapeError::BodyNotCode { refused, .. } => {
                let worded = refused.worded(self.types, scratch);
                write!(
                    f,
                    "this body is {}, which {} be code: write the body as a quote, #(…), or name \
                     code",
                    worded.shown.display(),
                    worded.may
                )
            }
            ShapeError::ParameterOutsideBody { name: read, .. } => write!(
                f,
                "`{}` is a parameter, which only the body reads: write the body as a quote, #(…)",
                name(read)
            ),
            ShapeError::EvalNeverSatisfied { refused, .. } => {
                let Worded {
                    shown: code,
                    wanted: returns,
                    may,
                } = refused.worded(self.types, scratch);
                write!(
                    f,
                    "this `EVAL`'s code returns {}, which {may} satisfy its declared return {}",
                    code.display(),
                    in_message(returns)
                )?;
                lacked(f, refused)?;
                alike(f, code, DeclaredType::Type(returns))
            }
            ShapeError::Type { error, .. } => {
                write!(f, "{}", error.display(self.symbols, self.types).raw())
            }
            ShapeError::RepeatedGuard { guard, first, .. } => {
                match guard {
                    Repeated::Type(handle) => write!(f, "`{}`", in_message(*handle))?,
                    Repeated::Value(scalar) => {
                        f.write_str("`")?;
                        ExpressionPart::Literal(scalar.literal()).write_summary(f, self.symbols)?;
                        f.write_str("`")?
                    }
                    Repeated::Label(label) => write!(f, "`{}`", self.symbols.display(*label))?,
                    Repeated::Default => f.write_str("`_`")?,
                }
                write!(f, " guards two arms; first at {first}")
            }
        }
    }
}

impl ShapeErrorDisplay<'_, '_, '_, '_> {
    fn key<'k>(&'k self, key: &'k [KeyElement]) -> KeyDisplay<'k> {
        spelled(key, self.symbols)
    }
}

/// A member argument of a refused keyworded use, read off a module the load cannot see: its
/// position, the member's name and the type the module carries, which a binding closes.
pub type ListedMember = (u16, ValueSymbol, Parametric);

/// `listed` with each of `members` whose module's carried type is closed listed at the type it
/// declares the member at, a scheme included, as a load seeing the module lists it.
fn member_listed<'x>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    listed: &[DeclaredType<Parametric>],
    members: &[ListedMember],
) -> &'x [DeclaredType<Parametric>] {
    let listed = scratch.alloc_slice_copy(listed);
    for (position, name, carried) in members {
        let declared = types
            .concrete(*carried)
            .and_then(|carried| super::heads::member_declared(types, scratch, carried, *name));
        if let (Some(declared), Some(at)) = (declared, listed.get_mut(usize::from(*position))) {
            *at = declared.into();
        }
    }
    listed
}

/// A refused selection at `key` worded — no overload admits `arguments`, or (`ambiguous`) that
/// many admit and none ranks first — for the run's fault, and for the load's where it is ambiguous.
pub fn selection_refused<A: Copy + Into<Shown>>(
    f: &mut fmt::Formatter<'_>,
    key: &[KeyElement],
    arguments: &[A],
    ambiguous: Option<usize>,
    symbols: &SymbolInterner,
) -> fmt::Result {
    let key = spelled(key, symbols);
    match ambiguous {
        None => write!(f, "no overload of `{key}` admits (")?,
        Some(count) => write!(f, "ambiguous call of `{key}`: {count} overloads admit (")?,
    }
    for (index, argument) in arguments.iter().enumerate() {
        if index > 0 {
            f.write_str(", ")?;
        }
        write!(f, "{}", (*argument).into().display())?;
    }
    f.write_str(")")?;
    match ambiguous {
        None => Ok(()),
        Some(_) => f.write_str(" and none ranks first"),
    }
}

/// A `MATCH` that selects no arm worded — none admits `scrutinee`, or (`ambiguous`) that many admit
/// and none ranks first; `union` is a `MATCH … UNDER`'s clause — for the load's refusal and the
/// run's fault alike.
pub fn arm_refused(
    f: &mut fmt::Formatter<'_>,
    scrutinee: impl Into<DeclaredType<Parametric>>,
    union: Option<impl fmt::Display>,
    ambiguous: Option<usize>,
) -> fmt::Result {
    let scrutinee = in_message(scrutinee);
    match (ambiguous, union) {
        (Some(count), _) => write!(
            f,
            "ambiguous `MATCH`: {count} arms admit {scrutinee} and none ranks first"
        ),
        (None, Some(union)) => write!(f, "no arm of `MATCH … UNDER {union}` admits {scrutinee}"),
        (None, None) => write!(f, "no arm of `MATCH` admits {scrutinee}"),
    }
}

/// A refusal a never-satisfies door decided: the static type `value`, which can never satisfy
/// `wanted`, both written over names. It is worded by reading them through their bounds where it
/// renders, a binding written in where one closes them, so it holds no end read at the walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeverSatisfied {
    pub value: Interval,
    pub wanted: Parametric,
}

/// A [`NeverSatisfied`] as its refusal words it: the value shown, the type wanted of it, and
/// whether it `may not` or `can never` satisfy it.
#[derive(Clone, Copy)]
pub struct Worded {
    pub shown: Shown,
    pub wanted: Parametric,
    pub may: &'static str,
}

/// How a refusal says a value fails a check: some value of its type `may` satisfy it, or none can.
fn may_satisfy(may: bool) -> &'static str {
    match may {
        true => "may not",
        false => "can never",
    }
}

/// Whether a value of type `ty` is known through and through, so a check it fails it always fails:
/// a closed type holding none a value's own type may lie below: a union, `Any`, code whatever it
/// needs, a signature.
fn settled(types: &Chain<'_, '_, '_, '_>, ty: Parametric) -> bool {
    match types.node(ty) {
        _ if types.concrete(ty).is_none() || ty == KType::ANY.into() => false,
        TypeNode::Union { .. }
        | TypeNode::AnyCode
        | TypeNode::CodeUnbuilt { .. }
        | TypeNode::Signature { .. }
        | TypeNode::SignatureApply { .. } => false,
        TypeNode::List { element } => settled(types, element),
        TypeNode::Dict { key, value } => settled(types, key) && settled(types, value),
        TypeNode::Record { fields } => fields.iter().all(|(_, field)| settled(types, field)),
        _ => true,
    }
}

/// Whether no value of type `value` satisfies `wanted`, each read through its bounds.
fn apart_from(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    value: Parametric,
    wanted: Parametric,
) -> bool {
    use crate::type_lattice::{bound_above, meet};
    let (value, wanted) = (
        bound_above(types, scratch, value),
        bound_above(types, scratch, wanted),
    );
    value != KType::NEVER && meet(types, scratch, value, wanted) == KType::NEVER
}

/// Whether no argument of type `payload` gives the parameters `parameters`, both record types: it
/// names one they lack, or gives one a value no such parameter takes.
fn never_given(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    payload: Parametric,
    parameters: Parametric,
) -> bool {
    let (TypeNode::Record { fields }, TypeNode::Record { fields: wanted }) =
        (types.node(payload), types.node(parameters))
    else {
        return false;
    };
    (fields.iter()).any(|(name, field)| {
        (wanted.get(name.symbol())).is_none_or(|wanted| apart_from(types, scratch, field, wanted))
    })
}

/// What the bound of a `FOR ALL` name leaves unstated, for which a check over it is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unstated {
    /// The check holds under the bound `bound` of `name`.
    Bound { name: Parametric, bound: KType },
    /// The check is at `name` itself, which a bound describes from above alone.
    Never { name: Parametric },
}

impl NeverSatisfied {
    /// The value shown by the end that decides, beside `wanted` as it is written: what the refusal
    /// words. Where neither end decides, some value may satisfy it, and the upper end is shown.
    pub fn worded(self, types: &Chain<'_, '_, '_, '_>, scratch: BumpAllocator<'_>) -> Worded {
        let decided = super::question::unsatisfiable(types, scratch, self.value, self.wanted);
        Worded {
            shown: decided.map_or(Shown::Is(self.value.upper.into()), |(shown, _)| shown),
            wanted: self.wanted,
            may: may_satisfy(decided.is_none()),
        }
    }

    /// The member the closed signature `wanted` declares that the value's lower end, a signature,
    /// lacks ([`signature_lacked`](super::heads::signature_lacked)): what a refusal it decided
    /// names. `None` where it lacks none.
    pub fn lacked(self, types: &Chain<'_, '_, '_, '_>) -> Option<BinderSymbol> {
        let wanted = types.concrete(self.wanted)?;
        super::heads::signature_lacked(types, self.value.lower, wanted)
    }

    /// Hand `each` every type it names.
    pub fn each_type(self, each: &mut dyn FnMut(DeclaredType<Parametric>)) {
        each(self.value.lower.into());
        each(self.value.upper.into());
        each(self.wanted.into());
    }
}

/// `typed` as a refusal names it against `slot`: its upper end where that meets `slot` at `Never`
/// or is a record that names no field `slot` needs, or erases what one holds, at least its lower
/// end where that alone lies outside `slot`, each read through their bounds, and its upper end
/// otherwise.
pub fn shown_against(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    typed: Interval,
    slot: Parametric,
) -> Shown {
    use crate::type_lattice::{bound_above, lower_end_outside, meet};
    let (upper, bound) = (
        bound_above(types, scratch, typed.upper),
        bound_above(types, scratch, slot),
    );
    let lacks = match (types.node(upper), types.node(bound)) {
        (TypeNode::Record { fields }, TypeNode::Record { fields: needed }) => {
            (needed.iter()).any(|(name, wanted)| match fields.get(name.symbol()) {
                Some(field) => {
                    crate::values::erasing(types, scratch, field)
                        && !crate::values::erasing(types, scratch, wanted)
                }
                None => true,
            })
        }
        _ => false,
    };
    match !lacks
        && meet(types, scratch, upper, bound) != KType::NEVER
        && lower_end_outside(types, scratch, typed, bound)
    {
        true => Shown::at_least(types, scratch, typed),
        false => Shown::Is(typed.upper.into()),
    }
}

/// One candidate's line in a refused keyworded use: its arguments shown, beside what they can
/// never satisfy. Where some argument is an instance argument, `listed` lists each against the
/// whole shape. Else a quantified shape's slots read its group, so every argument, shown against
/// its slot, stands beside the whole shape; and an unquantified one names a lone argument it judges
/// *never* however the others lie beside its slot, else every argument beside every slot. Beside them, whether arguments of those
/// types may satisfy the shape all the same.
pub fn refused_lines<'x>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'x>,
    arguments: &[Interval],
    listed: &[DeclaredType<Parametric>],
    shape: DeclaredType<Parametric>,
) -> (
    crate::memory::BumpVec<'x, Shown>,
    crate::memory::BumpVec<'x, DeclaredType<Parametric>>,
    bool,
) {
    use crate::memory::BumpVec;
    use crate::type_lattice::{Verdict, judge_by_class, scheme_slots, shape_slots};
    let (mut shown, mut against) = (BumpVec::new_in(scratch), BumpVec::new_in(scratch));
    if !listed.is_empty() {
        shown.extend(listed.iter().map(|each| Shown::Is(*each)));
        against.push(shape);
        let mut slots = BumpVec::new_in(scratch);
        match shape {
            DeclaredType::Type(shape) => slots.extend(shape_slots(shape, types)),
            DeclaredType::Scheme(scheme) => slots.extend(scheme_slots(scheme, types)),
        }
        // Each argument but a quantified one is judged at its slot.
        let mut given = (slots.iter().zip(listed))
            .filter_map(|(slot, each)| each.as_type().map(|each| (*slot, each)));
        let may = given.clone().any(|(_, each)| !settled(types, each))
            && given.all(|(slot, each)| !apart_from(types, scratch, each, slot));
        return (shown, against, may);
    }
    let judged =
        |arguments: &[Interval]| judge_by_class(types, scratch, shape, &[], arguments).verdict;
    // An opaque argument is taken by none, whatever it holds.
    let opaque = |typed: &Interval| crate::values::held_opaque(types, scratch, *typed);
    let may = judged(arguments) != Verdict::Never && !arguments.iter().any(opaque);
    let mut slots = BumpVec::new_in(scratch);
    match shape {
        DeclaredType::Type(shape) => slots.extend(shape_slots(shape, types)),
        DeclaredType::Scheme(scheme) => slots.extend(scheme_slots(scheme, types)),
    }
    let shown_of = |at: usize| shown_against(types, scratch, arguments[at], slots[at]);
    if slots.iter().any(|slot| types.concrete(*slot).is_none()) {
        shown.extend((0..arguments.len()).map(shown_of));
        against.push(shape);
        return (shown, against, may);
    }
    // `arguments` with every other than the one at `position` unknown.
    let alone = |position: usize| {
        let mut read = BumpVec::with_capacity_in(arguments.len(), scratch);
        read.extend(
            (arguments.iter().enumerate()).map(|(at, each)| match at == position {
                true => *each,
                false => crate::values::unknown(),
            }),
        );
        read
    };
    let lone = (0..arguments.len()).find(|position| judged(&alone(*position)) == Verdict::Never);
    match lone {
        Some(position) => {
            shown.push(shown_of(position));
            against.push(DeclaredType::Type(slots[position]));
        }
        None => {
            shown.extend((0..arguments.len()).map(shown_of));
            against.extend(slots.iter().map(|slot| DeclaredType::Type(*slot)));
        }
    }
    (shown, against, may)
}

/// A refused value's static type as its refusal names it: its upper end, or — where the lower end
/// alone decides the refusal — at least that end, which every type the run can carry there lies
/// above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Is(DeclaredType<Parametric>),
    AtLeast(KType),
}

impl Shown {
    /// `typed` refused by its lower end: at least that end, read below its names
    /// ([`below_every`](super::below_every)), where that is neither `Never` nor the upper end,
    /// else the upper end.
    pub fn at_least(
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        typed: Interval,
    ) -> Shown {
        let lower = super::below_every(types, scratch, &[typed.lower]);
        match lower != KType::NEVER && spelled_point(typed).is_none() {
            // Not spelled as one, the refusal names the lower end.
            true => Shown::AtLeast(lower),
            false => Shown::Is(typed.upper.into()),
        }
    }

    /// This rendered: the type, or `at least` it.
    pub fn display(self) -> impl fmt::Display {
        fmt::from_fn(move |f| match self {
            Shown::Is(named) => write!(f, "{}", in_message(named)),
            Shown::AtLeast(lower) => {
                write!(f, "at least {}", in_message(lower))
            }
        })
    }
}

impl From<KType> for Shown {
    fn from(named: KType) -> Shown {
        Shown::Is(named.into())
    }
}

impl From<DeclaredType<Parametric>> for Shown {
    fn from(named: DeclaredType<Parametric>) -> Shown {
        Shown::Is(named)
    }
}

/// Why the view door refuses an ascription, whatever the operand's or the type's other faults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewRefused {
    /// The operand, of this type, is no module.
    NotAModule(Shown),
    /// The type ascribed is no one application of a signature.
    NotASignature(Parametric),
}

/// A refused view worded, for the load's refusal and the run's fault alike.
pub fn view_refused(f: &mut fmt::Formatter<'_>, refused: ViewRefused) -> fmt::Result {
    match refused {
        ViewRefused::NotAModule(Shown::AtLeast(value)) => write!(
            f,
            "a value at least {} is no module to ascribe",
            in_message(value)
        ),
        ViewRefused::NotAModule(Shown::Is(value)) => {
            write!(f, "{} is no module to ascribe", in_message(value))
        }
        ViewRefused::NotASignature(ascribed) => {
            write!(f, "{} is no signature", in_message(ascribed))
        }
    }
}

/// `key` spelled as it is written: its keywords, `_` at each slot.
pub fn spelled<'k>(key: &'k [KeyElement], symbols: &'k SymbolInterner) -> KeyDisplay<'k> {
    KeyDisplay { key, symbols }
}

/// A bucket key beside the interner its keywords render through.
pub struct KeyDisplay<'k> {
    key: &'k [KeyElement],
    symbols: &'k SymbolInterner,
}

impl fmt::Display for KeyDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, element) in self.key.iter().enumerate() {
            if index > 0 {
                f.write_str(" ")?;
            }
            match element {
                KeyElement::Keyword(keyword) => {
                    write!(f, "{}", self.symbols.display(keyword.symbol()))?
                }
                KeyElement::Slot => f.write_str("_")?,
            }
        }
        Ok(())
    }
}

/// A callable body's function type as its body reads it, its type `callable`'s own group
/// instantiated at `levels`: `None` where the load did not type the callable.
pub fn in_body_of(
    callable: StaticCallable<'_>,
    levels: &[Parametric],
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Option<Parametric> {
    let ktype = match callable {
        Static::Closed(callable) => callable.ktype.into(),
        Static::Rigid {
            value: callable, ..
        } => callable.ktype,
        Static::Unknown => return None,
    };
    match ktype {
        DeclaredType::Type(ktype) => Some(ktype),
        DeclaredType::Scheme(scheme) => {
            debug_assert_eq!(
                scheme.group(types).bounds.len(),
                levels.len(),
                "the type channel numbered the callable's own group"
            );
            Some(instantiate_quantified(types, scratch, scheme, levels))
        }
    }
}
