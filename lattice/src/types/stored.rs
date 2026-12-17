//! [`StoredNode`] — one interned type as a tier's table stores it: its handle — the digest under
//! the two flags it was laid with — beside its [`Content`]. Each node is laid alone in the half
//! its chain writes, and the table holds a reference to it.
//!
//! The table stores a node apart from the [`TypeNode`] a reader sees, so storage can pack what a
//! view spells out. Each variant whose probe answers its children decide carries a [`Flags`] word:
//! the nine answers — five about variables and carriers, porous and exposing, and two that see
//! inside a signature, a sibling and a carrier reachable there — folded at intern so each probe is
//! one read of the node. A signature's and a variable's word holds only the two that see inside a
//! signature, beside a constant of its kind. Every other variant's answers are a constant of its
//! kind, which [`Content::flags`] answers.
//!
//! A few fields a hot path never reads sit behind one `&'run` reference, laid in the half on an
//! intern miss: a carrier's key and name, a lexical variable's name, a projection's step and lower
//! end, a signature's schema, a deferred return's surface, and a sealed member's [`Component`]. A
//! lexical level and a member's index are stored narrowed to `u32`. A shape stores each slot's
//! priority class in that slot's element, where the view reads its ranking. A reader that needs
//! only inline fields, such as [`kind_of`](super::handle::KType::kind_of), matches the stored
//! content and skips the hop.
//!
//! Each child, and each concrete field — a bound, a lower end, a code kind, a carrier's met bound,
//! an application's signature — is a [`Linked`] reference to its node, so a walk steps from node to
//! node without the table. A group's bounds and a schema's members stay handles, which koan reads.
//!
//! Three conversions connect the shapes, each one exhaustive match: [`Content::lay`] lays a view
//! over references as stored content on an intern miss, [`StoredNode::view_as`] reads a node back
//! as a view, each child read as the reader names it — by its handle outside the lattice, by
//! reference inside ([`StoredNode::view`]) — and [`Content::transfer`] re-lays stored content in
//! another half, each child mapped to its copy there, for a crossing's copy
//! ([transfer.rs](super::transfer)). Every reader outside the lattice goes through
//! [`TypeChain::node`](super::chain::TypeChain::node) and never sees this layout.
//!
//! See [README.md](README.md) § The node vocabulary.

use std::fmt;
use std::hash::{Hash, Hasher};

use crate::symbols::{BinderSymbol, TypeSymbol};
use bumpstorage::LaysRuns;

use super::component::Component;
use super::digest::TypeDigest;
use super::handle::{DeclaredType, Handle, Naming, Parametric, wrap};
use super::kind::KKind;
use super::node::{
    ContentKey, DerivedId, Group, PathClass, Spelling, SpellingPiece, Step, TypeNode,
};
use super::record::Record;
use super::run::{Elements, Run};
use super::schema::SigSchema;
use super::shape::{DeferredReturnSurface, StoredElement};
use super::tiers::lay_one;

/// The nine probe answers, folded from a node's children when it is interned: a free
/// `Quantified`, any rigid variable, anything parametric, a variable no scheme binds, an opaque
/// carrier, the two porosity answers ([type tiers](../../../design/type-tiers.md#porosity)), and
/// the two [`DEEP`](Self::DEEP) answers, which alone fold through the handles a signature or an
/// application holds too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Flags(u16);

impl Flags {
    /// The flags whose word is `bits`: how a generated image writes a node's flags.
    #[doc(hidden)]
    pub const fn imaged(bits: u16) -> Self {
        Flags(bits)
    }

    /// The flags' word, for the emitter that writes it.
    #[cfg(any(test, feature = "generator"))]
    pub(super) fn bits(self) -> u16 {
        self.0
    }

    pub(super) const NONE: Self = Flags(0);
    /// A `Quantified` position is reachable without crossing a scheme.
    pub(super) const QUANTIFIED: Self = Flags(1);
    /// A rigid variable — `Quantified`, `Lexical`, `Path`, `Parameter` or a projection — is
    /// reachable.
    pub(super) const RIGID: Self = Flags(2);
    /// A free `Quantified`, a `Lexical`, a `Path`, a head `Parameter` or a scheme is reachable
    /// outside sealed content: the type is parametric rather than concrete.
    pub(super) const PARAMETRIC: Self = Flags(4);
    /// An opaque carrier is reachable outside sealed content.
    pub(super) const CARRIER: Self = Flags(8);
    /// A type minted at run, or one built over it, can lie under the type or fit it.
    pub(super) const POROUS: Self = Flags(16);
    /// A value seen at the type can expose a part or payload of a type minted at run.
    pub(super) const EXPOSING: Self = Flags(32);
    /// Both porosity answers.
    pub(super) const POROSITY: Self = Flags(16 | 32);
    /// A sibling is reachable, inside a signature or an application too: what the seal's two
    /// sibling walks stop early by.
    pub(super) const SIBLING: Self = Flags(64);
    /// An opaque carrier is reachable, inside a signature or an application too: what a carrier's
    /// read-back stops early by. Every node with [`CARRIER`](Self::CARRIER) has it.
    pub(super) const DEEP_CARRIER: Self = Flags(128);
    /// The answers that fold through the handles a signature or an application holds.
    pub(super) const DEEP: Self = Flags(64 | 128);
    /// A `Lexical`, a `Path`, a derived name, a head `Parameter` or a projection is reachable
    /// outside sealed content, a scheme's body included: a variable no scheme binds. Off a type
    /// that is no scheme, [`PARAMETRIC`](Self::PARAMETRIC) is it or a free `Quantified`.
    pub(super) const OUTSIDE: Self = Flags(256);

    /// These flags less `other`'s.
    pub(super) fn without(self, other: Self) -> Self {
        Flags(self.0 & !other.0)
    }

    /// The flags set both here and in `other`.
    pub(super) fn within(self, other: Self) -> Self {
        Flags(self.0 & other.0)
    }

    /// Whether every flag of `other` is set here.
    pub(super) fn holds(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for Flags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Flags(self.0 | other.0)
    }
}

/// A stored node's content: [`TypeNode`]'s variants in its order, each child and each concrete
/// field a reference to its node, and a [`Flags`] byte in each variant whose children decide its
/// probe answers. Nominally `pub` so a generated image can spell one ([image.rs](super::image)).
#[derive(Clone, Copy)]
pub enum Content<'run> {
    Number,
    Str,
    Bool,
    Null,
    Identifier,
    Symbol,
    TypeNameToken,
    Expression,
    SigiledTypeExpr,
    RecordType,
    Literal,
    Block,
    Declaration,
    Binder,
    Name,
    Keyword,
    Any,
    AnyValue,
    AnyCode,
    CodeNeeding {
        kind: Linked<'run>,
        names: &'run [BinderSymbol],
    },
    CodeUnbuilt {
        kind: Linked<'run>,
    },
    Never,
    OfKind(KKind),
    Parameter {
        /// Only [`Flags::DEEP`] answers, folded from its bound: every other is a variable's
        /// constant.
        flags: Flags,
        name: TypeSymbol,
        bound: Linked<'run>,
    },
    Carrier {
        /// The carrier's key and name, laid together.
        key: &'run (ContentKey, TypeSymbol),
        met: Linked<'run>,
    },
    List {
        flags: Flags,
        element: Linked<'run>,
    },
    Dict {
        flags: Flags,
        key: Linked<'run>,
        value: Linked<'run>,
    },
    Record {
        flags: Flags,
        fields: Record<'run, Linked<'run>>,
    },
    KFunction {
        flags: Flags,
        params: Record<'run, Linked<'run>>,
        ret: Linked<'run>,
    },
    ExpressionShape {
        flags: Flags,
        elements: Elements<'run, Linked<'run>>,
        ret: Linked<'run>,
    },
    Scheme {
        flags: Flags,
        group: &'run Group<'run>,
        body: Linked<'run>,
    },
    Quantified {
        /// Only [`Flags::DEEP`] answers, folded from its bound: every other is a variable's
        /// constant.
        flags: Flags,
        index: usize,
        bound: Linked<'run>,
    },
    Lexical {
        /// Only [`Flags::DEEP`] answers, folded from its two ends: every other is a variable's
        /// constant.
        flags: Flags,
        level: u32,
        name: &'run TypeSymbol,
        lower: Linked<'run>,
        bound: Linked<'run>,
    },
    Path {
        /// Only [`Flags::DEEP`] answers, folded from its bound: every other is a variable's
        /// constant.
        flags: Flags,
        class: &'run PathClass,
        name: &'run TypeSymbol,
        bound: Linked<'run>,
    },
    Derived {
        /// Only [`Flags::DEEP`] answers, folded from its two ends: every other is a variable's
        /// constant.
        flags: Flags,
        /// Its term's digest and its spelling, laid together so the content fits its word budget.
        named: &'run (DerivedId, Spelling<'run>),
        lower: Linked<'run>,
        bound: Linked<'run>,
    },
    Projection {
        /// Only [`Flags::DEEP`] answers, folded from its base: every other is a variable's
        /// constant.
        flags: Flags,
        /// Its step and its lower end, laid together: its bound is the one end the rigid rule
        /// reads on a hot path.
        step: &'run (Step, Linked<'run>),
        base: Linked<'run>,
        bound: Linked<'run>,
    },
    Union {
        flags: Flags,
        members: Run<'run, Linked<'run>>,
    },
    ConstructorApply {
        flags: Flags,
        constructor: Linked<'run>,
        arguments: Record<'run, Linked<'run>>,
    },
    Signature {
        /// Only [`Flags::DEEP`] answers: every other is a signature's constant.
        flags: Flags,
        schema: &'run SigSchema<'run>,
        schema_digest: TypeDigest,
    },
    SignatureApply {
        flags: Flags,
        signature: Linked<'run>,
        pins: Record<'run, Linked<'run>>,
    },
    SignatureMeet {
        flags: Flags,
        members: Run<'run, Linked<'run>>,
    },
    DeferredReturn(&'run DeferredReturnSurface<'run>),
    Sibling(usize),
    SetMember {
        kind: KKind,
        index: u32,
        component: &'run Component<'run>,
        name: TypeSymbol,
    },
}

/// A node named by reference: what the table holds, what a node names its children by, and what
/// every walk and relation inside the lattice reads.
pub type Linked<'run> = &'run StoredNode<'run>;

/// One interned node as the table stores it: its handle, then its content. Laid alone in the
/// half its chain writes on an intern miss, so a reference to it lives as long as that half.
/// Nominally `pub` so the sealed reading trait can name it; `stored` is private, so nothing
/// outside the lattice can.
///
/// Two nodes compare, order and hash by digest. A reference is an identity only within one table,
/// and a digest is one everywhere.
pub struct StoredNode<'run> {
    /// The node's handle: its digest under the two flags it was laid with.
    handle: Handle,
    content: Content<'run>,
}

// A node fills 48 B — its handle and 32 B of content — and the region releases it without running
// anything.
const _: () = assert!(std::mem::size_of::<Content<'static>>() == 32);
const _: () = assert!(std::mem::size_of::<StoredNode<'static>>() == 48);
const _: () = assert!(std::mem::align_of::<StoredNode<'static>>() == 16);
const _: () = assert!(!std::mem::needs_drop::<StoredNode<'static>>());

impl<'run> StoredNode<'run> {
    /// `content` under `digest`, ready to lay in the region: in the root's tier when `in_root`,
    /// and concrete when its content holds nothing parametric.
    pub(super) fn new(digest: TypeDigest, content: Content<'run>, in_root: bool) -> Self {
        let concrete = !content.flags().holds(Flags::PARAMETRIC);
        StoredNode {
            handle: Handle::new(digest, in_root, concrete),
            content,
        }
    }

    /// `content` under the handle whose word is `handle`, as a generated image writes a node. Its
    /// node lies in the root; the image's golden test checks the rest of the word.
    #[doc(hidden)]
    pub const fn imaged(handle: u128, content: Content<'run>) -> Self {
        let handle = Handle::from_bits(handle);
        assert!(handle.in_root(), "an imaged node lies in the root");
        StoredNode { handle, content }
    }

    /// `content` under `handle` as another chain laid it: a copy keeps its source's handle.
    pub(super) fn copied(handle: Handle, content: Content<'run>) -> Self {
        StoredNode { handle, content }
    }

    /// The digest the node is interned under.
    pub(super) fn digest(&self) -> TypeDigest {
        self.handle.digest()
    }

    /// The node's handle: its digest under its two flags. `const`, since a generated image reads
    /// it.
    pub(super) const fn handle(&self) -> Handle {
        self.handle
    }

    /// The node's content, by value.
    pub(super) fn content(&self) -> Content<'run> {
        self.content
    }

    /// The node's probe answers.
    pub(super) fn flags(&self) -> Flags {
        self.content.flags()
    }

    /// This node as the lattice reads it: every child and every concrete field by reference.
    pub(super) fn view(&self) -> TypeNode<'run, Linked<'run>> {
        self.view_as()
    }

    /// This node with its children read as `C` and its concrete fields as `C::Bound` — **the view
    /// table**, one exhaustive match, so a new variant is a compile error here. The caller answers
    /// for `C`'s promise: the chain reads a node as the handle it was named by, and a scheme's
    /// positions as [`Parametric`].
    pub(super) fn view_as<C: Naming<'run>>(&self) -> TypeNode<'run, C> {
        match self.content {
            Content::Number => TypeNode::Number,
            Content::Str => TypeNode::Str,
            Content::Bool => TypeNode::Bool,
            Content::Null => TypeNode::Null,
            Content::Identifier => TypeNode::Identifier,
            Content::Symbol => TypeNode::Symbol,
            Content::TypeNameToken => TypeNode::TypeNameToken,
            Content::Expression => TypeNode::Expression,
            Content::SigiledTypeExpr => TypeNode::SigiledTypeExpr,
            Content::RecordType => TypeNode::RecordType,
            Content::Literal => TypeNode::Literal,
            Content::Block => TypeNode::Block,
            Content::Declaration => TypeNode::Declaration,
            Content::Binder => TypeNode::Binder,
            Content::Name => TypeNode::Name,
            Content::Keyword => TypeNode::Keyword,
            Content::Any => TypeNode::Any,
            Content::AnyValue => TypeNode::AnyValue,
            Content::AnyCode => TypeNode::AnyCode,
            Content::CodeNeeding { kind, names } => TypeNode::CodeNeeding {
                kind: C::read_bound(kind),
                names,
            },
            Content::CodeUnbuilt { kind } => TypeNode::CodeUnbuilt {
                kind: C::read_bound(kind),
            },
            Content::Never => TypeNode::Never,
            Content::OfKind(kind) => TypeNode::OfKind(kind),
            Content::Parameter { name, bound, .. } => TypeNode::Parameter {
                name,
                bound: C::read_bound(bound),
            },
            Content::Carrier { key, met } => TypeNode::Carrier {
                name: key.1,
                key: key.0,
                met: C::read_bound(met),
            },
            Content::List { element, .. } => TypeNode::List {
                element: C::read(element),
            },
            Content::Dict { key, value, .. } => TypeNode::Dict {
                key: C::read(key),
                value: C::read(value),
            },
            Content::Record { fields, .. } => TypeNode::Record {
                fields: Record::over(fields.raw()),
            },
            Content::KFunction { params, ret, .. } => TypeNode::KFunction {
                params: Record::over(params.raw()),
                ret: C::read(ret),
            },
            Content::ExpressionShape { elements, ret, .. } => TypeNode::ExpressionShape {
                elements: Elements::over(elements.raw()),
                classes: elements.classes(),
                ret: C::read(ret),
            },
            Content::Scheme { group, body, .. } => TypeNode::Scheme {
                group,
                body: C::read(body),
            },
            Content::Quantified { index, bound, .. } => TypeNode::Quantified {
                index,
                bound: C::read_bound(bound),
            },
            Content::Lexical {
                level,
                name,
                lower,
                bound,
                ..
            } => TypeNode::Lexical {
                level: level as usize,
                name: *name,
                lower: C::read_bound(lower),
                bound: C::read_bound(bound),
            },
            Content::Path {
                class, name, bound, ..
            } => TypeNode::Path {
                class: *class,
                name: *name,
                bound: C::read_bound(bound),
            },
            Content::Derived {
                named: (term, spelling),
                lower,
                bound,
                ..
            } => TypeNode::Derived {
                term: *term,
                spelling,
                lower: C::read_bound(lower),
                bound: C::read_bound(bound),
            },
            Content::Projection {
                step, base, bound, ..
            } => TypeNode::Projection {
                base: C::read(base),
                step: step.0,
                lower: C::read_bound(step.1),
                bound: C::read_bound(bound),
            },
            Content::Union { members, .. } => TypeNode::Union {
                members: Run::over(members.raw()),
            },
            Content::ConstructorApply {
                constructor,
                arguments,
                ..
            } => TypeNode::ConstructorApply {
                constructor: C::read(constructor),
                arguments: Record::over(arguments.raw()),
            },
            Content::Signature {
                schema,
                schema_digest,
                ..
            } => TypeNode::Signature {
                schema: *schema,
                schema_digest,
            },
            Content::SignatureApply {
                signature, pins, ..
            } => TypeNode::SignatureApply {
                signature: C::read_bound(signature),
                pins: Record::over(pins.raw()),
            },
            Content::SignatureMeet { members, .. } => TypeNode::SignatureMeet {
                members: Run::over(members.raw()),
            },
            Content::DeferredReturn(surface) => TypeNode::DeferredReturn(*surface),
            Content::Sibling(index) => TypeNode::Sibling(index),
            Content::SetMember {
                kind,
                index,
                component,
                name,
            } => TypeNode::SetMember {
                component,
                index: index as usize,
                name,
                kind,
            },
        }
    }

    /// The node's own quantifier group and the type under it: a scheme's group and body, or the
    /// empty group over the node itself. How the lattice's relations read a callable that may be a
    /// scheme.
    pub(super) fn split(&'run self) -> (Group<'run>, Linked<'run>) {
        match self.content {
            Content::Scheme { group, body, .. } => (*group, body),
            _ => (Group::EMPTY, self),
        }
    }

    /// What the node is declared as: a [`Scheme`](super::handle::Scheme) where it is a scheme
    /// node, and a [`Parametric`] otherwise.
    pub(super) fn declared(&self) -> DeclaredType<Parametric> {
        if matches!(self.content, Content::Scheme { .. }) {
            DeclaredType::Scheme(wrap(self.handle()))
        } else {
            DeclaredType::Type(wrap(self.handle()))
        }
    }

    /// Whether any `Quantified` position is reachable from the node without crossing a scheme —
    /// the probe that lets a slot type with nothing to solve answer the relations in one step
    /// instead of walking under a unifier. Read off the flags interning stored in the node.
    pub(super) fn contains_quantified(&self) -> bool {
        self.flags().holds(Flags::QUANTIFIED)
    }

    /// Whether any rigid variable — `Quantified`, `Lexical`, `Path`, `Parameter` or a projection —
    /// is reachable from the node. Read off the flags interning stored in the node.
    ///
    /// The invariant a **bound** carries: a bound is a variable-free type. That is what keeps the
    /// order's two rigid clauses consistent, since below a rigid variable are only itself and
    /// `Never` while above it is everything above its bound — and a rigid bound would put a
    /// variable in both sets at once. A bound is a [`KType`](super::handle::KType), so it holds no variable; the doors
    /// that take a bound assert it holds no opaque carrier either.
    pub(super) fn contains_rigid(&self) -> bool {
        self.flags().holds(Flags::RIGID)
    }

    /// Whether the node is concrete: no free `Quantified`, `Lexical`, head `Parameter` or scheme is
    /// reachable outside sealed content. Read off the flags interning stored in the node.
    pub(super) fn is_concrete(&self) -> bool {
        !self.flags().holds(Flags::PARAMETRIC)
    }

    /// Whether a variable no scheme binds — a `Lexical`, a `Path`, a derived name, a head
    /// `Parameter` or a projection — is reachable from the node outside sealed content, a scheme's
    /// body included. A scheme free of one is closed: a value may carry it. Read off the flag
    /// interning stored in the node.
    pub(super) fn contains_outside(&self) -> bool {
        self.flags().holds(Flags::OUTSIDE)
    }

    /// Whether an opaque carrier is reachable from the node outside sealed content. Read off the
    /// flag interning stored in the node.
    pub(super) fn contains_carrier(&self) -> bool {
        self.flags().holds(Flags::CARRIER)
    }

    /// Whether a sibling is reachable from the node, inside a signature or an application too.
    /// Read off the flag interning stored in the node.
    pub(super) fn contains_sibling(&self) -> bool {
        self.flags().holds(Flags::SIBLING)
    }

    /// Whether an opaque carrier is reachable from the node, inside a signature or an application
    /// too, where [`contains_carrier`](Self::contains_carrier) stops at one. Read off the flag
    /// interning stored in the node.
    pub(super) fn contains_deep_carrier(&self) -> bool {
        self.flags().holds(Flags::DEEP_CARRIER)
    }

    /// Whether a type minted at run, or one built over it, can lie under or fit the node. Read off
    /// the flag interning stored in the node.
    pub(super) fn is_porous(&self) -> bool {
        self.flags().holds(Flags::POROUS)
    }

    /// Whether a value seen at the node can expose a part or payload of a type minted at run. Read
    /// off the flag interning stored in the node.
    pub(super) fn is_exposing(&self) -> bool {
        self.flags().holds(Flags::EXPOSING)
    }

    /// Whether the node is a function type — a function, a shape or a scheme — whose value keeps
    /// its own memo where it sits as a part.
    pub(super) fn is_function_type(&self) -> bool {
        matches!(
            self.content,
            Content::KFunction { .. } | Content::ExpressionShape { .. } | Content::Scheme { .. }
        )
    }
}

impl PartialEq for StoredNode<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.digest() == other.digest()
    }
}

impl Eq for StoredNode<'_> {}

impl PartialOrd for StoredNode<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for StoredNode<'_> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.digest().cmp(&other.digest())
    }
}

impl Hash for StoredNode<'_> {
    fn hash<S: Hasher>(&self, state: &mut S) {
        self.digest().hash(state);
    }
}

/// A node compares against a handle by digest, so a reference reads against a constant.
impl PartialEq<Handle> for &StoredNode<'_> {
    fn eq(&self, other: &Handle) -> bool {
        self.digest() == other.digest()
    }
}

impl fmt::Debug for StoredNode<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Linked(0x{:032x})", self.digest().0)
    }
}

impl<'run> Content<'run> {
    /// `node` as the table stores it, carrying `flags` where its variant does. Its slices already
    /// live in the region; a carrier's key and name and a deferred return's surface are laid out of
    /// line here.
    pub(super) fn lay(
        node: TypeNode<'run, Linked<'run>>,
        flags: Flags,
        lay: impl LaysRuns<'run>,
    ) -> Self {
        match node {
            TypeNode::Number => Content::Number,
            TypeNode::Str => Content::Str,
            TypeNode::Bool => Content::Bool,
            TypeNode::Null => Content::Null,
            TypeNode::Identifier => Content::Identifier,
            TypeNode::Symbol => Content::Symbol,
            TypeNode::TypeNameToken => Content::TypeNameToken,
            TypeNode::Expression => Content::Expression,
            TypeNode::SigiledTypeExpr => Content::SigiledTypeExpr,
            TypeNode::RecordType => Content::RecordType,
            TypeNode::Literal => Content::Literal,
            TypeNode::Block => Content::Block,
            TypeNode::Declaration => Content::Declaration,
            TypeNode::Binder => Content::Binder,
            TypeNode::Name => Content::Name,
            TypeNode::Keyword => Content::Keyword,
            TypeNode::Any => Content::Any,
            TypeNode::AnyValue => Content::AnyValue,
            TypeNode::AnyCode => Content::AnyCode,
            TypeNode::CodeNeeding { kind, names } => Content::CodeNeeding { kind, names },
            TypeNode::CodeUnbuilt { kind } => Content::CodeUnbuilt { kind },
            TypeNode::Never => Content::Never,
            TypeNode::OfKind(kind) => Content::OfKind(kind),
            TypeNode::Parameter { name, bound } => Content::Parameter {
                flags: flags.within(Flags::DEEP),
                name,
                bound,
            },
            TypeNode::Carrier { name, key, met } => Content::Carrier {
                key: lay_one(lay, (key, name)),
                met,
            },
            TypeNode::List { element } => Content::List { flags, element },
            TypeNode::Dict { key, value } => Content::Dict { flags, key, value },
            TypeNode::Record { fields } => Content::Record { flags, fields },
            TypeNode::KFunction { params, ret } => Content::KFunction { flags, params, ret },
            TypeNode::ExpressionShape {
                elements,
                classes,
                ret,
            } => {
                debug_assert!(
                    classes == elements.classes(),
                    "a shape's classes ride its elements"
                );
                Content::ExpressionShape {
                    flags,
                    elements,
                    ret,
                }
            }
            TypeNode::Scheme { group, body } => Content::Scheme { flags, group, body },
            TypeNode::Quantified { index, bound } => Content::Quantified {
                flags: flags.within(Flags::DEEP),
                index,
                bound,
            },
            TypeNode::Lexical {
                level,
                name,
                lower,
                bound,
            } => Content::Lexical {
                flags: flags.within(Flags::DEEP),
                level: u32::try_from(level).expect("a lexical level fits u32"),
                name: lay_one(lay, name),
                lower,
                bound,
            },
            TypeNode::Path { class, name, bound } => Content::Path {
                flags: flags.within(Flags::DEEP),
                class: lay_one(lay, class),
                name: lay_one(lay, name),
                bound,
            },
            TypeNode::Derived {
                term,
                spelling,
                lower,
                bound,
            } => Content::Derived {
                flags: flags.within(Flags::DEEP),
                named: lay_one(lay, (term, spelling)),
                lower,
                bound,
            },
            TypeNode::Projection {
                base,
                step,
                lower,
                bound,
            } => Content::Projection {
                flags: flags.within(Flags::DEEP),
                step: lay_one(lay, (step, lower)),
                base,
                bound,
            },
            TypeNode::Union { members } => Content::Union { flags, members },
            TypeNode::ConstructorApply {
                constructor,
                arguments,
            } => Content::ConstructorApply {
                flags,
                constructor,
                arguments,
            },
            TypeNode::Signature {
                schema,
                schema_digest,
            } => Content::Signature {
                flags: flags.within(Flags::DEEP),
                schema: lay_one(lay, schema),
                schema_digest,
            },
            TypeNode::SignatureApply { signature, pins } => Content::SignatureApply {
                flags,
                signature,
                pins,
            },
            TypeNode::SignatureMeet { members } => Content::SignatureMeet { flags, members },
            TypeNode::DeferredReturn(surface) => Content::DeferredReturn(lay_one(lay, surface)),
            TypeNode::Sibling(index) => Content::Sibling(index),
            TypeNode::SetMember {
                component,
                index,
                name,
                kind,
            } => Content::SetMember {
                kind,
                index: u32::try_from(index).expect("a component has fewer than 2^32 members"),
                component,
                name,
            },
        }
    }

    /// **The transfer table**: this content as another half stores it — the third conversion, one
    /// exhaustive match beside [`lay`](Self::lay) and [`StoredNode::view_as`]. Every scalar is
    /// copied, every slice re-laid through `lay`, every child reference mapped through `map`, and a
    /// sealed member's component through `component`. Nothing is re-digested or re-canonicalized:
    /// the content is already canonical, so it is laid again at its own digest and flags. A handle
    /// a side table holds — a group's bounds, a schema's members, a component's member schemas — is
    /// copied as it is; the caller makes it resolve once the node is laid.
    pub(super) fn transfer<'t>(
        self,
        lay: impl LaysRuns<'t>,
        map: &mut impl FnMut(Linked<'run>) -> Linked<'t>,
        component: &mut impl FnMut(&'run Component<'run>) -> &'t Component<'t>,
    ) -> Content<'t> {
        match self {
            Content::Number => Content::Number,
            Content::Str => Content::Str,
            Content::Bool => Content::Bool,
            Content::Null => Content::Null,
            Content::Identifier => Content::Identifier,
            Content::Symbol => Content::Symbol,
            Content::TypeNameToken => Content::TypeNameToken,
            Content::Expression => Content::Expression,
            Content::SigiledTypeExpr => Content::SigiledTypeExpr,
            Content::RecordType => Content::RecordType,
            Content::Literal => Content::Literal,
            Content::Block => Content::Block,
            Content::Declaration => Content::Declaration,
            Content::Binder => Content::Binder,
            Content::Name => Content::Name,
            Content::Keyword => Content::Keyword,
            Content::Any => Content::Any,
            Content::AnyValue => Content::AnyValue,
            Content::AnyCode => Content::AnyCode,
            Content::CodeNeeding { kind, names } => Content::CodeNeeding {
                kind: map(kind),
                names: copied(lay, names),
            },
            Content::CodeUnbuilt { kind } => Content::CodeUnbuilt { kind: map(kind) },
            Content::Never => Content::Never,
            Content::OfKind(kind) => Content::OfKind(kind),
            Content::Parameter { flags, name, bound } => Content::Parameter {
                flags,
                name,
                bound: map(bound),
            },
            Content::Carrier { key, met } => Content::Carrier {
                key: lay_one(lay, *key),
                met: map(met),
            },
            Content::List { flags, element } => Content::List {
                flags,
                element: map(element),
            },
            Content::Dict { flags, key, value } => Content::Dict {
                flags,
                key: map(key),
                value: map(value),
            },
            Content::Record { flags, fields } => Content::Record {
                flags,
                fields: Record::over(mapped_fields(lay, fields.raw(), map)),
            },
            Content::KFunction { flags, params, ret } => Content::KFunction {
                flags,
                params: Record::over(mapped_fields(lay, params.raw(), map)),
                ret: map(ret),
            },
            Content::ExpressionShape {
                flags,
                elements,
                ret,
            } => {
                let elements = elements.raw();
                Content::ExpressionShape {
                    flags,
                    elements: Elements::over(lay.lay(elements.len(), |at| match elements[at] {
                        StoredElement::Keyword(keyword) => StoredElement::Keyword(keyword),
                        StoredElement::Slot(kt, class) => StoredElement::Slot(map(kt), class),
                    })),
                    ret: map(ret),
                }
            }
            Content::Scheme { flags, group, body } => Content::Scheme {
                flags,
                group: lay_one(
                    lay,
                    Group {
                        names: copied(lay, group.names),
                        bounds: copied(lay, group.bounds),
                        binding: copied(lay, group.binding),
                    },
                ),
                body: map(body),
            },
            Content::Quantified {
                flags,
                index,
                bound,
            } => Content::Quantified {
                flags,
                index,
                bound: map(bound),
            },
            Content::Lexical {
                flags,
                level,
                name,
                lower,
                bound,
            } => Content::Lexical {
                flags,
                level,
                name: lay_one(lay, *name),
                lower: map(lower),
                bound: map(bound),
            },
            Content::Path {
                flags,
                class,
                name,
                bound,
            } => Content::Path {
                flags,
                class: lay_one(lay, *class),
                name: lay_one(lay, *name),
                bound: map(bound),
            },
            Content::Derived {
                flags,
                named,
                lower,
                bound,
            } => Content::Derived {
                flags,
                named: lay_one(lay, (named.0, spelled(lay, named.1, map))),
                lower: map(lower),
                bound: map(bound),
            },
            Content::Projection {
                flags,
                step,
                base,
                bound,
            } => Content::Projection {
                flags,
                step: lay_one(lay, (step.0, map(step.1))),
                base: map(base),
                bound: map(bound),
            },
            Content::Union { flags, members } => Content::Union {
                flags,
                members: Run::over(mapped(lay, members.raw(), map)),
            },
            Content::ConstructorApply {
                flags,
                constructor,
                arguments,
            } => Content::ConstructorApply {
                flags,
                constructor: map(constructor),
                arguments: Record::over(mapped_fields(lay, arguments.raw(), map)),
            },
            Content::Signature {
                flags,
                schema,
                schema_digest,
            } => Content::Signature {
                flags,
                schema: lay_one(lay, schema.copied_into(lay)),
                schema_digest,
            },
            Content::SignatureApply {
                flags,
                signature,
                pins,
            } => Content::SignatureApply {
                flags,
                signature: map(signature),
                pins: Record::over(mapped_fields(lay, pins.raw(), map)),
            },
            Content::SignatureMeet { flags, members } => Content::SignatureMeet {
                flags,
                members: Run::over(mapped(lay, members.raw(), map)),
            },
            Content::DeferredReturn(surface) => Content::DeferredReturn(lay_one(
                lay,
                match *surface {
                    DeferredReturnSurface::Type(name) => DeferredReturnSurface::Type(name),
                    DeferredReturnSurface::Expression(text) => {
                        DeferredReturnSurface::Expression(lay.text(text))
                    }
                },
            )),
            Content::Sibling(index) => Content::Sibling(index),
            Content::SetMember {
                kind,
                index,
                component: from,
                name,
            } => Content::SetMember {
                kind,
                index,
                component: component(from),
                name,
            },
        }
    }

    /// The node's probe answers — the one door every probe reads. A variant with a [`Flags`] field
    /// answers it; every other variant answers a constant of its kind. A variable's are a constant
    /// beside the [`DEEP`](Flags::DEEP) answers its byte folds from its ends, since its bound and
    /// lower end are concrete and carrier-free outside a signature, but may hold a sibling or a
    /// signature naming a carrier.
    pub(super) fn flags(&self) -> Flags {
        match *self {
            Content::List { flags, .. }
            | Content::Dict { flags, .. }
            | Content::Record { flags, .. }
            | Content::KFunction { flags, .. }
            | Content::ExpressionShape { flags, .. }
            | Content::Scheme { flags, .. }
            | Content::Union { flags, .. }
            | Content::ConstructorApply { flags, .. }
            | Content::SignatureApply { flags, .. }
            | Content::SignatureMeet { flags, .. } => flags,
            // Its byte holds what it reaches through its handles; the rest are its kind's.
            Content::Signature { flags, .. } => Flags::POROSITY | flags,
            Content::Quantified { flags, .. } => {
                Flags::QUANTIFIED | Flags::RIGID | Flags::PARAMETRIC | Flags::POROSITY | flags
            }
            Content::Lexical { flags, .. }
            | Content::Path { flags, .. }
            | Content::Derived { flags, .. }
            | Content::Parameter { flags, .. }
            | Content::Projection { flags, .. } => {
                Flags::RIGID | Flags::PARAMETRIC | Flags::OUTSIDE | Flags::POROSITY | flags
            }
            // An opaque carrier: a value carries it and dispatches on it, so it is concrete. Its
            // payload is read at its own type, so it exposes; nothing but itself lies under it.
            Content::Carrier { .. } => Flags::CARRIER | Flags::DEEP_CARRIER | Flags::EXPOSING,
            // Every type built over a minted one lies under these, and a part under them keeps its
            // own memo. A signature is the top of the signature types a view's lies under.
            // An application lies under the bare family it applies, and a pre-seal sibling has the
            // profile of the member it becomes.
            Content::Any
            | Content::AnyValue
            | Content::DeferredReturn(_)
            | Content::SetMember {
                kind: KKind::TypeConstructor,
                ..
            } => Flags::POROSITY,
            Content::Sibling(_) => Flags::SIBLING | Flags::POROSITY,
            // A type value's payload is the type it names; a nominal's is read at its
            // representation.
            Content::OfKind(_) | Content::SetMember { .. } => Flags::EXPOSING,
            // Sealed content and leaves: every walk treats them as leaves.
            Content::Number
            | Content::Str
            | Content::Bool
            | Content::Null
            | Content::Identifier
            | Content::Symbol
            | Content::TypeNameToken
            | Content::Expression
            | Content::SigiledTypeExpr
            | Content::RecordType
            | Content::Literal
            | Content::Block
            | Content::Declaration
            | Content::Binder
            | Content::Name
            | Content::Keyword
            | Content::AnyCode
            | Content::CodeNeeding { .. }
            | Content::CodeUnbuilt { .. }
            | Content::Never => Flags::NONE,
        }
    }
}

/// `items` copied through `lay`; an empty run needs no bytes.
pub(super) fn copied<'t, T: Copy>(lay: impl LaysRuns<'t>, items: &[T]) -> &'t [T] {
    if items.is_empty() {
        &[]
    } else {
        lay.lay(items.len(), |at| items[at])
    }
}

/// A derived name's `spelling` laid through `lay`, its text copied and each operand mapped
/// through `map`, as a projection's lower end is.
pub(super) fn spelled<'t, S: Copy>(
    lay: impl LaysRuns<'t>,
    spelling: &[SpellingPiece<'_, S>],
    map: &mut impl FnMut(S) -> Linked<'t>,
) -> Spelling<'t> {
    if spelling.is_empty() {
        return &[];
    }
    lay.lay(spelling.len(), |at| match spelling[at] {
        SpellingPiece::Text(text) => SpellingPiece::Text(lay.text(text)),
        SpellingPiece::Operand(operand) => SpellingPiece::Operand(map(operand)),
    })
}

/// `nodes` laid through `lay`, each mapped through `map`.
fn mapped<'s, 't>(
    lay: impl LaysRuns<'t>,
    nodes: &[Linked<'s>],
    map: &mut impl FnMut(Linked<'s>) -> Linked<'t>,
) -> &'t [Linked<'t>] {
    if nodes.is_empty() {
        &[]
    } else {
        lay.lay(nodes.len(), |at| map(nodes[at]))
    }
}

/// `fields` laid through `lay`, each type mapped to its node through `map`.
pub(super) fn mapped_fields<'t, S: Copy>(
    lay: impl LaysRuns<'t>,
    fields: &[(BinderSymbol, S)],
    map: &mut impl FnMut(S) -> Linked<'t>,
) -> &'t [(BinderSymbol, Linked<'t>)] {
    if fields.is_empty() {
        &[]
    } else {
        lay.lay(fields.len(), |at| (fields[at].0, map(fields[at].1)))
    }
}
