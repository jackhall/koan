//! `TypeDigest` — the wide content-hash that *is* a type handle's identity, and the one recipe that
//! produces one.
//!
//! Every type carries a digest computed bottom-up from its children (a recursive set at seal,
//! over its finite SCC presentation). Equality is one digest compare and hashing keys on the
//! digest. A digest is the low 126 bits of the hash, so the two flag bits a handle keeps above it
//! never reach a recipe, a child digest or a verdict key; the width is chosen so an accidental
//! collision is less likely than a hardware fault, so digest equality is type equality with no
//! repair path.
//!
//! The digest is a pure function of type content, so two independently built types with the same
//! content digest equal with no shared interner. An opaque view's carrier is the one node keyed on
//! something outside type content: a [`ContentKey`] the module layer computes, folded into the
//! carrier's digest ahead of its name.
//!
//! **There is one recipe.** A node's digest is its tag byte, its own scalar payload, and its
//! children's digests — which are already known, because a child is a handle or a node holding its
//! digest. Nothing here walks
//! a type: `node_digest` is one layer deep, and [`schema_content_digest`] reads a schema's
//! members by their handles, each table straight through in the canonical order it is stored in.
//! The only buffer a recipe needs is the symbol sort an order-blind record or union digests under,
//! which stages in the caller's scratch. A signature's members read its head parameters by name,
//! so a textually identical declaration already presents identical handles and there is nothing
//! left for a deep canonicalizing walk to do.
//!
//! **The hasher lives here and only here.** Every payload begins with a distinct domain tag byte
//! so no two variants can share a digest, every text run is length-prefixed so concatenation is
//! unambiguous, and every child digest / [`ContentKey`] / integer is fed little-endian.

use crate::symbols::{BinderSymbol, Symbol, TypeSymbol};
use bumpstorage::{BumpAllocator, BumpVec};

use super::handle::{KType, Naming};
use super::kind::KKind;
#[cfg(any(test, feature = "generator"))]
use super::node::TypeNode;
use super::node::{
    Binding, ContentKey, DerivedId, NodeSchema, PathClass, PieceStep, SpellingPiece, Step,
};
use super::schema::{SigOrigin, SigSchema};
use super::shape::{DeferredReturnSurface, DispatchTokenElement};

/// A type's content identity: the low 126 bits of a BLAKE3 hash of its content.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct TypeDigest(pub(super) u128);

impl TypeDigest {
    /// The digest whose bits are `bits`, as a generated image writes one.
    #[doc(hidden)]
    pub const fn imaged(bits: u128) -> Self {
        assert!(bits & !DIGEST_BITS == 0, "a digest holds no flag bit");
        TypeDigest(bits)
    }
}

/// The bits of a word a digest keeps: the low 126. A handle keeps its two flags in the top two
/// ([`Handle`](super::handle::Handle)), so no digest holds a flag.
pub(super) const DIGEST_BITS: u128 = u128::MAX >> 2;

/// The digest's hexadecimal spelling — the one reading a caller outside the lattice has of the
/// bits, for a diagnostic that names a handle by identity.
impl std::fmt::LowerHex for TypeDigest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::LowerHex::fmt(&self.0, f)
    }
}

// Domain tag bytes — one per digestible shape, so no two variants can share a digest even with
// identical trailing payloads. These values are identity-load-bearing: never reorder or reuse a
// retired one. The tag table is hand-written because the tags *are* the identity;
// `tag_table_covers_every_variant` in the golden module pins that every node kind has one.
#[cfg(any(test, feature = "generator"))]
const TAG_NUMBER: u8 = 0x01;
#[cfg(any(test, feature = "generator"))]
const TAG_STR: u8 = 0x02;
#[cfg(any(test, feature = "generator"))]
const TAG_BOOL: u8 = 0x03;
#[cfg(any(test, feature = "generator"))]
const TAG_NULL: u8 = 0x04;
#[cfg(any(test, feature = "generator"))]
const TAG_IDENTIFIER: u8 = 0x05;
#[cfg(any(test, feature = "generator"))]
const TAG_EXPRESSION: u8 = 0x06;
#[cfg(any(test, feature = "generator"))]
const TAG_SIGILED_TYPE_EXPR: u8 = 0x07;
#[cfg(any(test, feature = "generator"))]
const TAG_RECORD_TYPE: u8 = 0x08;
#[cfg(any(test, feature = "generator"))]
const TAG_ANY: u8 = 0x09;
#[cfg(any(test, feature = "generator"))]
const TAG_OF_KIND: u8 = 0x0A;
const TAG_LIST: u8 = 0x0B;
const TAG_DICT: u8 = 0x0C;
const TAG_RECORD: u8 = 0x0D;
const TAG_KFUNCTION: u8 = 0x0E;
// 0x0F is retired — never reuse it.
const TAG_DEFERRED_RETURN: u8 = 0x10;
const TAG_SET_LOCAL: u8 = 0x11;
// 0x12, 0x13, 0x15 and 0x18 are retired — never reuse them.
const TAG_SET_REF: u8 = 0x14;
const TAG_UNION: u8 = 0x16;
const TAG_SIGNATURE: u8 = 0x17;
// 0x19 is retired — never reuse it.
const TAG_CONSTRUCTOR_APPLY: u8 = 0x1A;
const TAG_RECURSIVE_SET: u8 = 0x1B;
const TAG_SIG_CONTENT: u8 = 0x1C;
// 0x1D is retired: it tagged the deep canonicalizing walk's self-reference leaf, which no longer
// exists — projection's sentinel re-sourcing makes an own-member reference content-determined.
#[cfg(any(test, feature = "generator"))]
const TAG_SYMBOL: u8 = 0x1E;
#[cfg(any(test, feature = "generator"))]
const TAG_TYPE_NAME_TOKEN: u8 = 0x1F;
#[cfg(any(test, feature = "generator"))]
const TAG_NEVER: u8 = 0x20;
const TAG_EXPRESSION_SHAPE: u8 = 0x21;
const TAG_QUANTIFIED: u8 = 0x22;
#[cfg(any(test, feature = "generator"))]
const TAG_ANY_VALUE: u8 = 0x23;
#[cfg(any(test, feature = "generator"))]
const TAG_ANY_CODE: u8 = 0x24;
#[cfg(any(test, feature = "generator"))]
const TAG_LITERAL: u8 = 0x25;
#[cfg(any(test, feature = "generator"))]
const TAG_BLOCK: u8 = 0x26;
#[cfg(any(test, feature = "generator"))]
const TAG_BINDER: u8 = 0x27;
#[cfg(any(test, feature = "generator"))]
const TAG_NAME: u8 = 0x28;
#[cfg(any(test, feature = "generator"))]
const TAG_KEYWORD: u8 = 0x29;
#[cfg(any(test, feature = "generator"))]
const TAG_DECLARATION: u8 = 0x2A;
const TAG_CODE_NEEDING: u8 = 0x2B;
const TAG_LEXICAL: u8 = 0x2C;
const TAG_PARAMETER: u8 = 0x2D;
const TAG_SIGNATURE_APPLY: u8 = 0x2E;
const TAG_SIGNATURE_MEET: u8 = 0x2F;
const TAG_CARRIER: u8 = 0x30;
const TAG_SCHEME: u8 = 0x31;
const TAG_MEMO_GROUP: u8 = 0x32;
const TAG_CODE_UNBUILT: u8 = 0x33;
const TAG_PATH: u8 = 0x34;
const TAG_PROJECTION: u8 = 0x35;
const TAG_DERIVED: u8 = 0x36;

/// The one place the hash function is touched. Feeds a domain-tagged, length-prefixed,
/// little-endian byte stream into a BLAKE3 hasher and truncates the result to a `u128`.
struct DigestHasher {
    inner: blake3::Hasher,
}

impl DigestHasher {
    fn new(tag: u8) -> Self {
        let mut inner = blake3::Hasher::new();
        inner.update(&[tag]);
        Self { inner }
    }

    fn byte(&mut self, b: u8) -> &mut Self {
        self.inner.update(&[b]);
        self
    }

    fn short(&mut self, s: u16) -> &mut Self {
        self.inner.update(&s.to_le_bytes());
        self
    }

    fn count(&mut self, n: usize) -> &mut Self {
        self.inner.update(&(n as u64).to_le_bytes());
        self
    }

    /// A text run, unambiguously: its byte length as a `u64` LE, then its bytes.
    fn string(&mut self, s: &str) -> &mut Self {
        self.inner.update(&(s.len() as u64).to_le_bytes());
        self.inner.update(s.as_bytes());
        self
    }

    fn digest(&mut self, d: TypeDigest) -> &mut Self {
        self.inner.update(&d.0.to_le_bytes());
        self
    }

    /// A [`Symbol`], fixed-width: its 128 bits little-endian. No length prefix — every symbol is
    /// the same width, so the stream stays unambiguous without one.
    fn symbol(&mut self, symbol: Symbol) -> &mut Self {
        self.inner.update(&symbol.0.to_le_bytes());
        self
    }

    fn key(&mut self, key: ContentKey) -> &mut Self {
        self.inner.update(&key.0.to_le_bytes());
        self
    }

    fn finish(&self) -> TypeDigest {
        let hash = self.inner.finalize();
        let low: [u8; 16] = hash.as_bytes()[..16]
            .try_into()
            .expect("BLAKE3 output is 32 bytes");
        TypeDigest(u128::from_le_bytes(low) & DIGEST_BITS)
    }
}

/// Stable one-byte tag for a `KKind` — its own discriminant is unstable across enum reordering,
/// so map explicitly.
fn kkind_tag(k: KKind) -> u8 {
    match k {
        KKind::ProperType => 0,
        KKind::Signature => 1,
        KKind::AnyType => 2,
        KKind::NewType => 3,
        KKind::TypeConstructor => 4,
    }
}

/// The digest of a [`TypeNode`] — the identity of the type it interns as, and the key every tier
/// stores it under.
///
/// Two recipes are not derived from child handles. A [`TypeNode::Sibling`] is its bare index under
/// `TAG_SET_LOCAL`, meaningful only against an ambient window. A [`TypeNode::SetMember`] is
/// `(component digest, index in component)` — its schema is *not* re-fed here, because the
/// component digest was computed over exactly that content at seal.
///
/// Every per-shape builder below is also reachable from the chain, so each door interns
/// probe-first: an arm here is its builder over the node's own fields, so a digest taken off a
/// caller's borrowed slices equals the digest of the node those slices would build.
#[cfg(any(test, feature = "generator"))]
pub(super) fn node_digest<'run, C: Naming<'run>>(
    scratch: BumpAllocator<'_>,
    node: &TypeNode<'run, C>,
) -> TypeDigest {
    match node {
        TypeNode::Number => leaf_digest(TAG_NUMBER),
        TypeNode::Str => leaf_digest(TAG_STR),
        TypeNode::Bool => leaf_digest(TAG_BOOL),
        TypeNode::Null => leaf_digest(TAG_NULL),
        TypeNode::Identifier => leaf_digest(TAG_IDENTIFIER),
        TypeNode::Symbol => leaf_digest(TAG_SYMBOL),
        TypeNode::TypeNameToken => leaf_digest(TAG_TYPE_NAME_TOKEN),
        TypeNode::Expression => leaf_digest(TAG_EXPRESSION),
        TypeNode::SigiledTypeExpr => leaf_digest(TAG_SIGILED_TYPE_EXPR),
        TypeNode::RecordType => leaf_digest(TAG_RECORD_TYPE),
        TypeNode::Literal => leaf_digest(TAG_LITERAL),
        TypeNode::Block => leaf_digest(TAG_BLOCK),
        TypeNode::Declaration => leaf_digest(TAG_DECLARATION),
        TypeNode::Binder => leaf_digest(TAG_BINDER),
        TypeNode::Name => leaf_digest(TAG_NAME),
        TypeNode::Keyword => leaf_digest(TAG_KEYWORD),
        TypeNode::Any => leaf_digest(TAG_ANY),
        TypeNode::AnyValue => leaf_digest(TAG_ANY_VALUE),
        TypeNode::AnyCode => leaf_digest(TAG_ANY_CODE),
        TypeNode::Never => leaf_digest(TAG_NEVER),
        TypeNode::CodeNeeding { kind, names } => code_needing_digest(kind.digest(), names),
        TypeNode::CodeUnbuilt { kind } => code_unbuilt_digest(kind.digest()),
        TypeNode::OfKind(k) => of_kind_digest(*k),
        TypeNode::DeferredReturn(surface) => deferred_return_digest(*surface),
        TypeNode::Parameter { name, bound } => parameter_digest(*name, bound.digest()),
        TypeNode::Carrier { name, key, met } => carrier_digest(*name, *key, met.digest()),
        TypeNode::List { element } => list_digest(element.digest()),
        TypeNode::Dict { key, value } => dict_digest(key.digest(), value.digest()),
        TypeNode::Record { fields } => record_digest(scratch, fields.raw()),
        TypeNode::KFunction { params, ret } => function_digest(scratch, params.raw(), ret.digest()),
        TypeNode::ExpressionShape {
            elements,
            classes,
            ret,
        } => {
            let ranked = !classes.is_written_order();
            shape_digest(
                elements.iter(),
                classes.iter().filter(move |_| ranked),
                ret.digest(),
            )
        }
        TypeNode::Scheme { group, body } => {
            scheme_digest(group.bounds, group.binding, body.digest())
        }
        TypeNode::Quantified { index, bound } => quantified_digest(*index, bound.digest()),
        TypeNode::Lexical {
            level,
            name,
            lower,
            bound,
        } => lexical_digest(*level, *name, lower.digest(), bound.digest()),
        TypeNode::Path { class, name, bound } => path_digest(*class, *name, bound.digest()),
        TypeNode::Derived {
            term,
            spelling,
            lower,
            bound,
        } => derived_digest(*term, spelling, lower.digest(), bound.digest()),
        TypeNode::Projection { base, step, .. } => projection_digest(base.digest(), *step),
        TypeNode::Union { members } => union_digest(scratch, members.raw()),
        TypeNode::ConstructorApply {
            constructor,
            arguments,
        } => constructor_apply_digest(scratch, constructor.digest(), arguments.raw()),
        TypeNode::Signature { schema_digest, .. } => signature_digest(*schema_digest),
        TypeNode::SignatureApply { signature, pins } => {
            signature_apply_digest(scratch, signature.digest(), pins.raw())
        }
        TypeNode::SignatureMeet { members } => signature_meet_digest(members.raw()),
        TypeNode::Sibling(index) => sibling_digest(*index),
        TypeNode::SetMember {
            component, index, ..
        } => member_ref_digest(component.digest, *index),
    }
}

/// A leaf type: its domain tag and nothing else.
#[cfg(any(test, feature = "generator"))]
fn leaf_digest(tag: u8) -> TypeDigest {
    DigestHasher::new(tag).finish()
}

/// A kind-carrying slot: the tag plus the stable [`kkind_tag`] byte.
#[cfg(any(test, feature = "generator"))]
fn of_kind_digest(kind: KKind) -> TypeDigest {
    DigestHasher::new(TAG_OF_KIND)
        .byte(kkind_tag(kind))
        .finish()
}

/// A deferred FN return: a discriminant byte for the surface shape, then the shape's own identity
/// — a bare name's symbol bits, a captured expression's canonical render.
pub(super) fn deferred_return_digest(surface: DeferredReturnSurface<'_>) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_DEFERRED_RETURN);
    match surface {
        DeferredReturnSurface::Type(name) => h.byte(0).symbol(name.symbol()),
        DeferredReturnSurface::Expression(text) => h.byte(1).string(text),
    }
    .finish()
}

/// A relative sibling reference: its bare index under `TAG_SET_LOCAL`, so computing an enclosing
/// component's digest never recurses back into the component.
pub(super) fn sibling_digest(index: usize) -> TypeDigest {
    DigestHasher::new(TAG_SET_LOCAL).count(index).finish()
}

/// A head parameter's identity fields: its name, then its bound.
pub(super) fn parameter_digest(name: TypeSymbol, bound: TypeDigest) -> TypeDigest {
    DigestHasher::new(TAG_PARAMETER)
        .symbol(name.symbol())
        .digest(bound)
        .finish()
}

/// An opaque view's carrier: the key it is minted under first, then its name and the bound its
/// view's source met.
pub(super) fn carrier_digest(name: TypeSymbol, key: ContentKey, met: TypeDigest) -> TypeDigest {
    DigestHasher::new(TAG_CARRIER)
        .key(key)
        .symbol(name.symbol())
        .digest(met)
        .finish()
}

/// An application of a declared signature: the signature's digest, then its pins as an order-blind
/// record.
pub(super) fn signature_apply_digest<'run, H: Naming<'run>>(
    scratch: BumpAllocator<'_>,
    signature: TypeDigest,
    pins: &[(BinderSymbol, H)],
) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_SIGNATURE_APPLY);
    h.digest(signature);
    feed_record(&mut h, scratch, pins);
    h.finish()
}

/// A set of applications: its members' digests in the stored order, which is sorted by handle, so
/// the set digests order-blind.
pub(super) fn signature_meet_digest<'run, H: Naming<'run>>(members: &[H]) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_SIGNATURE_MEET);
    h.count(members.len());
    for member in members {
        h.digest(member.digest());
    }
    h.finish()
}

/// A code kind needing names: the kind, then the names in the symbol-sorted order the node stores
/// them in.
pub(super) fn code_needing_digest(kind: TypeDigest, names: &[BinderSymbol]) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_CODE_NEEDING);
    h.digest(kind).count(names.len());
    for name in names {
        h.symbol(name.symbol());
    }
    h.finish()
}

/// An unbuilt code kind: the kind.
pub(super) fn code_unbuilt_digest(kind: TypeDigest) -> TypeDigest {
    DigestHasher::new(TAG_CODE_UNBUILT).digest(kind).finish()
}

// Per-shape digest builders. Each takes its children as handles or nodes — each holds its digest
// — so the work is shallow: one hash over one tag and a few `u128`s, never a walk.

/// `List<element>`.
pub(super) fn list_digest(element: TypeDigest) -> TypeDigest {
    DigestHasher::new(TAG_LIST).digest(element).finish()
}

/// `Dict<key, value>`.
pub(super) fn dict_digest(key: TypeDigest, value: TypeDigest) -> TypeDigest {
    DigestHasher::new(TAG_DICT)
        .digest(key)
        .digest(value)
        .finish()
}

/// A structural record type.
pub(super) fn record_digest<'run, H: Naming<'run>>(
    scratch: BumpAllocator<'_>,
    fields: &[(BinderSymbol, H)],
) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_RECORD);
    feed_record(&mut h, scratch, fields);
    h.finish()
}

/// A function type `(params) -> ret`.
pub(super) fn function_digest<'run, H: Naming<'run>>(
    scratch: BumpAllocator<'_>,
    params: &[(BinderSymbol, H)],
    ret: TypeDigest,
) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_KFUNCTION);
    feed_record(&mut h, scratch, params);
    h.digest(ret).finish()
}

/// An expression shape: its element run in order, each element a keyword's symbol bits behind a
/// `1` byte or a slot type's digest behind a `0`, then the return. Order is identity here where a
/// `KFunction`'s parameter record is order-blind: a shape's argument positions are what dispatch
/// reads.
pub(super) fn shape_digest<'run, H: Naming<'run>>(
    elements: impl ExactSizeIterator<Item = DispatchTokenElement<H>>,
    ranking: impl IntoIterator<Item = u16>,
    ret: TypeDigest,
) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_EXPRESSION_SHAPE);
    h.count(elements.len());
    for element in elements {
        match element {
            DispatchTokenElement::Keyword(symbol) => h.byte(1).symbol(symbol.symbol()),
            DispatchTokenElement::Slot(kt) => h.byte(0).digest(kt.digest()),
        };
    }
    // A ranking follows the elements, whose count fixes where it starts; written order feeds
    // nothing, so an unranked shape digests as it always has. Each class is two bytes.
    for class in ranking {
        h.short(class);
    }
    h.digest(ret).finish()
}

/// A scheme: its group's arity and each variable's bound in group order — never the names, so
/// alpha-variants are one type — then each variable's binding, then its body's digest. A variable
/// no position names carries its bound nowhere but here.
pub(super) fn scheme_digest(bounds: &[KType], binding: &[Binding], body: TypeDigest) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_SCHEME);
    h.count(bounds.len());
    for bound in bounds {
        h.digest(bound.digest());
    }
    // A binding is identity: the same body bound at another slot, or with a variable a piece of
    // another, is another type. A piece's base is a group index.
    for variable in 0..bounds.len() {
        match binding.get(variable).copied().unwrap_or(Binding::Solved) {
            Binding::Solved => h.byte(0),
            Binding::Names(slot) => h.byte(1).count(usize::from(slot)),
            Binding::Piece { of, step } => {
                h.byte(2).count(usize::from(of));
                match step {
                    PieceStep::Step(Step::Field(name)) => h.byte(0).symbol(name.symbol()),
                    PieceStep::Step(Step::Element) => h.byte(1),
                    PieceStep::Step(Step::Key) => h.byte(2),
                    PieceStep::Step(Step::Value) => h.byte(3),
                    PieceStep::Member { through, label } => {
                        h.byte(4).digest(through.digest()).symbol(label.symbol())
                    }
                }
            }
        };
    }
    h.digest(body).finish()
}

/// A positional rigid variable: its index in the enclosing scheme's quantifier group, then the
/// variable's bound. The bound is identity — two schemes differing only in a variable's bound
/// admit different arguments.
pub(super) fn quantified_digest(index: usize, bound: TypeDigest) -> TypeDigest {
    DigestHasher::new(TAG_QUANTIFIED)
        .count(index)
        .digest(bound)
        .finish()
}

/// A lexical variable: its level, its name and its bound — every field is identity.
pub(super) fn lexical_digest(
    level: usize,
    name: TypeSymbol,
    lower: TypeDigest,
    bound: TypeDigest,
) -> TypeDigest {
    DigestHasher::new(TAG_LEXICAL)
        .count(level)
        .symbol(name.symbol())
        .digest(lower)
        .digest(bound)
        .finish()
}

/// A path class's variable: its class's digest, its label and its bound.
pub(super) fn path_digest(class: PathClass, name: TypeSymbol, bound: TypeDigest) -> TypeDigest {
    DigestHasher::new(TAG_PATH)
        .count(class.0[0] as usize)
        .count(class.0[1] as usize)
        .symbol(name.symbol())
        .digest(bound)
        .finish()
}

/// A derived name: its term's digest, its spelling — each run of text, and each operand's digest —
/// and its two ends.
pub(super) fn derived_digest<'a, H: Naming<'a>>(
    term: DerivedId,
    spelling: &[SpellingPiece<'_, H>],
    lower: TypeDigest,
    bound: TypeDigest,
) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_DERIVED);
    h.count(term.0[0] as usize)
        .count(term.0[1] as usize)
        .count(spelling.len());
    for piece in spelling {
        match piece {
            SpellingPiece::Text(text) => h.byte(0).string(text),
            SpellingPiece::Operand(operand) => h.byte(1).digest(operand.digest()),
        };
    }
    h.digest(lower).digest(bound).finish()
}

/// A projection: its base and its step. Its two ends are a function of its base, so they feed
/// nothing.
pub(super) fn projection_digest(base: TypeDigest, step: Step) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_PROJECTION);
    h.digest(base);
    match step {
        Step::Field(name) => h.byte(0).symbol(name.symbol()),
        Step::Element => h.byte(1),
        Step::Key => h.byte(2),
        Step::Value => h.byte(3),
    };
    h.finish()
}

/// A union — order-blind, matching its set-based identity: the member digests feed sorted, staged
/// in `scratch`. The node keeps its members in the order first written; rendering sorts them by text.
pub(super) fn union_digest<'run, H: Naming<'run>>(
    scratch: BumpAllocator<'_>,
    members: &[H],
) -> TypeDigest {
    let mut member_digests = BumpVec::with_capacity_in(members.len(), scratch);
    member_digests.extend(members.iter().map(|m| m.digest()));
    member_digests.sort_unstable();
    let mut h = DigestHasher::new(TAG_UNION);
    h.count(member_digests.len());
    for d in member_digests.iter() {
        h.digest(*d);
    }
    h.finish()
}

/// A set of types a memo is keyed by: its members' digests, which the caller sorts. Not a type's
/// digest — its own domain — so it never names a node.
pub(super) fn group_digest(sorted: impl ExactSizeIterator<Item = TypeDigest>) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_MEMO_GROUP);
    h.count(sorted.len());
    for d in sorted {
        h.digest(d);
    }
    h.finish()
}

/// `ConstructorApply(ctor, args)` — the args feed symbol-keyed and symbol-sorted (see
/// [`feed_record`]), matching the order-blind identity of the args `Record`.
pub(super) fn constructor_apply_digest<'run, H: Naming<'run>>(
    scratch: BumpAllocator<'_>,
    ctor: TypeDigest,
    args: &[(BinderSymbol, H)],
) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_CONSTRUCTOR_APPLY);
    h.digest(ctor);
    feed_record(&mut h, scratch, args);
    h.finish()
}

/// A module-signature type's digest: its schema's content digest — identity by interface, not by
/// mint.
pub(super) fn signature_digest(content_digest: TypeDigest) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_SIGNATURE);
    h.digest(content_digest);
    h.finish()
}

/// The content digest of a normalized signature schema — a pure function of its members, read one
/// layer deep.
///
/// The origin feeds first, then the parameters, manifest members and value slots as their names
/// and their handles' own digests, then the keyworded shapes' digests, then the operator records'
/// member runs and modes. Every channel is stored in its canonical order — the named tables
/// symbol-sorted, the keyworded group and the operator records in the schema's own canonical order
/// — so each is fed straight through and the declaration order never reaches the digest.
pub(super) fn schema_content_digest(schema: SigSchema<'_>) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_SIG_CONTENT);
    h.byte(origin_byte(schema.origin));
    feed_named_types(
        &mut h,
        schema
            .parameters
            .iter()
            .map(|(n, kt)| (n.symbol(), kt.digest())),
    );
    feed_named_types(
        &mut h,
        schema
            .manifest_members
            .iter()
            .map(|(n, kt)| (n.symbol(), kt.digest())),
    );
    feed_named_types(
        &mut h,
        schema
            .value_slots
            .iter()
            .map(|(n, kt)| (n.symbol(), kt.digest())),
    );

    // Keyworded members: each declared shape's own digest. The bucket key rides inside the shape's
    // recipe, so it is fed once rather than beside each member.
    h.count(schema.keyworded.len());
    for member in schema.keyworded {
        h.digest(member.digest());
    }

    // Operator members: each declared chaining record as its member run then its mode. A pairwise
    // mode additionally feeds its combiner symbol and direction — two records differing only in
    // how they chain are two interfaces.
    h.count(schema.operators.len());
    for group in schema.operators {
        h.count(group.members.len());
        for member in group.members {
            h.symbol(member.symbol());
        }
        let (tag, combiner, direction) = group.mode.canonical_key();
        h.byte(tag);
        if let Some(combiner) = combiner {
            h.symbol(combiner.symbol()).byte(direction);
        }
    }
    h.finish()
}

/// A schema's origin as the byte its digest feeds.
fn origin_byte(origin: SigOrigin) -> u8 {
    match origin {
        SigOrigin::Declared => 0,
        SigOrigin::Module => 1,
    }
}

/// Feed a `name -> type` member table into `h` in its stored symbol order, each type by its handle's
/// own digest. Shared by the manifest members (Type-keyed) and the value slots (value-keyed), which
/// is why it takes raw [`Symbol`]s rather than one classified key type.
fn feed_named_types(
    h: &mut DigestHasher,
    members: impl ExactSizeIterator<Item = (Symbol, TypeDigest)>,
) {
    h.count(members.len());
    for (name, digest) in members {
        h.symbol(name).digest(digest);
    }
}

/// A sealed member's identity: its strongly-connected component's digest plus its index in that
/// component's canonical (member-name) order. The single derivation of a member handle — the seal
/// mints one per member, and every later consumer that knows a component recomputes the same value
/// rather than storing a sibling list.
///
/// The `byte(1)` is a fixed prefix of the recipe, not a discriminant: nothing pre-seal is
/// digestible, so there is no second arm to distinguish.
pub(super) fn member_ref_digest(scc_digest: TypeDigest, index: usize) -> TypeDigest {
    DigestHasher::new(TAG_SET_REF)
        .byte(1)
        .digest(scc_digest)
        .count(index)
        .finish()
}

/// Order-blind record digest: `(symbol, field digest)` pairs in canonical order — the numeric order
/// of the symbols, staged in `scratch`. Matches `Record`'s order-blind equality. Shared by `Record`
/// and `KFunction` params and `ConstructorApply` arguments.
fn feed_record<'run, H: Naming<'run>>(
    h: &mut DigestHasher,
    scratch: BumpAllocator<'_>,
    fields: &[(BinderSymbol, H)],
) {
    let mut pairs = BumpVec::with_capacity_in(fields.len(), scratch);
    pairs.extend(
        fields
            .iter()
            .map(|(key, value)| (key.symbol(), value.digest())),
    );
    pairs.sort_unstable_by_key(|pair| pair.0);
    h.count(pairs.len());
    for (symbol, d) in pairs.iter() {
        h.symbol(*symbol).digest(*d);
    }
}

/// One member as the component recipe presents it: its name, its kind, and its schema with every
/// sibling handle already re-encoded — intra-component references as a relative
/// [`TypeNode::Sibling`](super::node::TypeNode::Sibling) into the component's own canonical order,
/// cross-component references as the referent's finished member handle.
#[derive(Clone, Copy)]
pub struct ComponentMember<'m> {
    pub name: TypeSymbol,
    pub kind: KKind,
    pub schema: NodeSchema<'m>,
}

/// The content digest of one strongly-connected component of a recursive-group window — the
/// identity half of every member handle it contains (see [`member_ref_digest`]).
///
/// `members` arrive in the component's canonical order — the numeric order of their name symbols —
/// so two independently declared components with the same content present identically whatever
/// order they were written in. Intra-component sibling references digest as bare relative indices,
/// so computing a component's digest never recurses back into the component.
///
/// A singleton component is byte-identical to the whole-declaration recipe it generalizes: count
/// `1`, one member, its own self-reference relative index `0`.
pub(super) fn component_digest(members: &[ComponentMember<'_>]) -> TypeDigest {
    let mut h = DigestHasher::new(TAG_RECURSIVE_SET);
    h.count(members.len());
    for member in members {
        h.symbol(member.name.symbol()).byte(kkind_tag(member.kind));
        match member.schema {
            NodeSchema::NewType(repr) => {
                h.byte(0).digest(repr.digest());
            }
            NodeSchema::TypeConstructor {
                representation,
                param_names,
            } => {
                h.byte(1);
                match representation {
                    Some(representation) => h.byte(1).digest(representation.digest()),
                    None => h.byte(0),
                };
                // Stored symbol-sorted, so the names feed in their stored order.
                h.count(param_names.len());
                for p in param_names {
                    h.symbol(p.symbol());
                }
            }
        }
    }
    h.finish()
}
