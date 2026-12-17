//! Surface-syntax rendering — the one recursion in the lattice written by hand.
//!
//! Rendering spells syntax *between* children and inherits the quantifier binder from above, which
//! a fold cannot express, so it is exempt from the driver rule: one exhaustive match per surface
//! ([`write_node`]), the binder threaded top-down, and a new node variant must be spelled here.
//!
//! Every entry point takes the chain and the symbol interner, never a bundle: the lattice
//! knows about types and symbols and nothing else. An entry point enters its handle once; the
//! recursion reads nodes by reference from there, and enters only the handles a group's bounds and
//! a signature's schema hold.
//!
//! **Two writers, one match.** [`write_node`] writes a node's own text and hands each child to a
//! [`Sink`]. The whole writer recurses at once, so a part a type holds twice is written twice:
//! what a program's own output reads ([`display_name_whole`]). The labelling writer, [`Labels`],
//! lays each distinct part once, as its text and the parts it holds, keyed by its digest and, where
//! a free quantified position lies in it, by the scheme binding that position. A text is then
//! written from its parts: a part it writes more than once whose text is longer than
//! [`THRESHOLD`] is a **label**, `@1`, at each use, defined once in a legend after the text,
//! `where @1 = …`, and any other part is written out. A type the text names is never itself a
//! label. Parts are laid children first, so a part's uses are counted in one pass over them in
//! reverse, and the text is linear in the distinct parts it names whatever their sharing. A
//! union's members are sorted by their whole text, compared part by part and skipping a part both
//! sides hold, so member order does not depend on labels.
//!
//! **Holes.** A message is a `Display` that names its types as it goes. Its writer names each one
//! with [`in_message`], a hole holding the type's handle, and the message's boundary reads the
//! holes back through the chain: [`labelled`] for one message, or a [`Labels`] its caller keeps
//! across a message and its trace lines. So every type a message names shares one legend. See
//! [README.md § Writing a new walk](README.md#writing-a-new-walk).

use std::collections::HashMap;
use std::fmt::{self, Write as _};

use crate::symbols::{BinderSymbol, Symbol, SymbolDisplay, SymbolInterner};

use super::chain::TypeChain;
use super::digest::TypeDigest;
use super::handle::{DeclaredType, Handle, KType, MODULE_NAME, Parametric, TypeHandle, leaf_name};
use super::node::{Binding, Group, PieceStep, SpellingPiece, Step, TypeNode};
use super::operators::{FoldDirection, ReductionMode};
use super::record::Record;
use super::run::{Elements, Run};
use super::schema::{DeclaredGroup, SigSchema, parameter_bound};
use super::shape::{Classes, DispatchTokenElement, Shape, StoredElement};
use super::stored::Linked;
use super::tiers::Habitat;

/// The length past which a part a text writes more than once is a label rather than written out
/// at each use.
pub const THRESHOLD: usize = 64;

/// The characters a hole opens and closes with: noncharacters, which no koan text holds.
const HOLE_OPEN: char = '\u{FDD0}';
const HOLE_CLOSE: char = '\u{FDD1}';

/// [`SymbolInterner::render`] as a `Display` view, so the text lands in the message's buffer
/// without a `String` of its own on the way. Rendering stays total: a miss prints a placeholder.
pub fn display_symbol(symbol: Symbol, symbols: &SymbolInterner) -> SymbolDisplay<'_> {
    symbols.display(symbol)
}

/// Where a child stands in the text of the node holding it, which decides how it opens.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum At {
    /// As itself.
    Bare,
    /// A union's member: a surface opening `:(` drops its sigil, as a union's members are written.
    Member,
    /// A field or a slot: a surface opening no sigil takes a `:`.
    Slot,
}

/// The quantifier group in force — the enclosing scheme's names, which its body's positions
/// dereference through [`TypeNode::Quantified`] — and the scheme that binds it, which keys a part
/// a free position of it lies in.
#[derive(Clone, Copy)]
struct Binder<'g> {
    group: Group<'g>,
    scheme: Option<TypeDigest>,
}

impl Binder<'_> {
    const NONE: Binder<'static> = Binder {
        group: Group::EMPTY,
        scheme: None,
    };
}

/// Where [`write_node`] writes: text by `fmt::Write`, and each child by [`child`](Self::child).
trait Sink<'x, 'run: 'x, H: Habitat<'run> + 'x>: fmt::Write {
    fn types(&self) -> &'x TypeChain<'run, H>;
    fn symbols(&self) -> &'x SymbolInterner;
    /// `kt`, read under `binder`, standing `at` in the node being written.
    fn child(&mut self, kt: Linked<'run>, at: At, binder: Binder<'_>) -> fmt::Result;
    /// `:(a | b)`: a union's members, sorted by their text.
    fn members(&mut self, members: Run<'run, Linked<'run>>, binder: Binder<'_>) -> fmt::Result;
}

/// Surface-syntax rendering of one node into `s`. The one place the surface arms are written.
///
/// `binder` is threaded rather than looked up, because a quantified leaf carries an index and
/// nothing else; a nested scheme rebinds it with its own names, exactly as it shadows them in the
/// relations.
fn write_node<'x, 'run: 'x, H: Habitat<'run> + 'x>(
    kt: Linked<'run>,
    s: &mut impl Sink<'x, 'run, H>,
    binder: Binder<'_>,
) -> fmt::Result {
    #[cfg(any(test, feature = "counters"))]
    RENDERED.with(|rendered| rendered.set(rendered.get() + 1));
    let symbols = s.symbols();
    let node = kt.view();
    match &node {
        TypeNode::Number
        | TypeNode::Str
        | TypeNode::Bool
        | TypeNode::Null
        | TypeNode::Identifier
        | TypeNode::Symbol
        | TypeNode::TypeNameToken
        | TypeNode::Expression
        | TypeNode::SigiledTypeExpr
        | TypeNode::RecordType
        | TypeNode::Literal
        | TypeNode::Block
        | TypeNode::Declaration
        | TypeNode::Binder
        | TypeNode::Name
        | TypeNode::Keyword
        | TypeNode::Any
        | TypeNode::AnyValue
        | TypeNode::AnyCode
        | TypeNode::Never => s.write_str(
            leaf_name(&node)
                .expect("a leaf has a fixed spelling")
                .text(),
        ),
        TypeNode::OfKind(kind) => s.write_str(kind.surface_keyword()),
        TypeNode::CodeNeeding { kind, names } => {
            s.write_str(":(")?;
            s.child(kind, At::Bare, binder)?;
            s.write_str(" NEEDING #[")?;
            for (index, name) in names.iter().enumerate() {
                if index > 0 {
                    s.write_str(" ")?;
                }
                match name {
                    BinderSymbol::Key(key) => write!(s, "({})", symbols.display(key.symbol()))?,
                    _ => write!(s, "{}", symbols.display(name.symbol()))?,
                }
            }
            s.write_str("])")
        }
        TypeNode::CodeUnbuilt { kind } => {
            s.write_str(":(UNBUILT ")?;
            s.child(kind, At::Bare, binder)?;
            s.write_str(")")
        }
        TypeNode::List { element } => {
            s.write_str(":(LIST OF ")?;
            s.child(element, At::Bare, binder)?;
            s.write_str(")")
        }
        TypeNode::Dict { key, value } => {
            s.write_str(":(MAP ")?;
            s.child(key, At::Bare, binder)?;
            s.write_str(" -> ")?;
            s.child(value, At::Bare, binder)?;
            s.write_str(")")
        }
        // `:{x :Number y :Str}` — the braced type-sigil surface. Fields render space-separated like
        // FN params, which the field-list parser accepts.
        TypeNode::Record { fields } => {
            s.write_str(":{")?;
            write_param_record(s, *fields, binder)?;
            s.write_str("}")
        }
        TypeNode::KFunction { params, ret } => {
            write_function(s, Group::EMPTY, None, *params, ret, binder)
        }
        // A scheme spells its group inside its body's own surface.
        TypeNode::Scheme { group, body } => match body.view() {
            TypeNode::KFunction { params, ret } => {
                write_function(s, **group, Some(kt.digest()), params, ret, binder)
            }
            TypeNode::ExpressionShape { .. } => write_shape(s, kt, binder),
            _ => unreachable!("a scheme's body is a function type or a shape"),
        },
        TypeNode::ExpressionShape { .. } => write_shape(s, kt, binder),
        // A quantified position renders as the name its enclosing scheme bound it to. The
        // placeholder is diagnostic-only: a bare leaf outside a scheme is unreachable from any
        // spelling, since the only doors that mint one are the two scheme doors.
        // A piece variable renders as its piece over its base's name.
        TypeNode::Quantified { index, .. } => match binder.group.names.get(*index) {
            Some(name) => match binder.group.piece_of(*index) {
                Some((of, step)) => write_piece(s, binder.group, of, step, symbols),
                None => write!(s, "{}", display_symbol(name.symbol(), symbols)),
            },
            None => write!(s, "<quantified {index}>"),
        },
        TypeNode::DeferredReturn(surface) => surface.write_surface(s, symbols),
        // `:(A | B)` — members separated by ` | ` and wrapped in the type sigil. A compound member
        // is written in bare parentheses inside it, as a union is spelled: `:((LIST OF Any) | Null)`.
        // Members print sorted by their text, not in the node's stored order, which is whichever
        // order the run first built the union in: the text is a function of the type alone.
        TypeNode::Union { members } => s.members(*members, binder),
        TypeNode::ConstructorApply {
            constructor,
            arguments,
        } => {
            s.write_str(":(")?;
            s.child(constructor, At::Bare, binder)?;
            s.write_str(" {")?;
            for (index, (name, argument)) in arguments.iter().enumerate() {
                if index > 0 {
                    s.write_str(", ")?;
                }
                write!(s, "{} = ", display_symbol(name.symbol(), symbols))?;
                s.child(argument, At::Bare, binder)?;
            }
            s.write_str("})")
        }
        TypeNode::Parameter { name, .. }
        | TypeNode::Carrier { name, .. }
        | TypeNode::Lexical { name, .. }
        | TypeNode::Path { name, .. } => {
            write!(s, "{}", display_symbol(name.symbol(), symbols))
        }
        // A derived name renders as its term's spelling, each operand as any type renders.
        TypeNode::Derived { spelling, .. } => {
            for piece in spelling.iter() {
                match *piece {
                    SpellingPiece::Text(text) => s.write_str(text)?,
                    SpellingPiece::Operand(operand) => s.child(operand, At::Bare, Binder::NONE)?,
                }
            }
            Ok(())
        }
        // A projection is render-only: no parser reads these words, so it opens no sigil.
        TypeNode::Projection { base, step, .. } => {
            write_step(s, *step, symbols)?;
            s.child(base, At::Bare, binder)?;
            s.write_str(")")
        }
        // A sealed nominal member renders by its own member name — a bare newtype (`:Wrapper`) or a
        // per-variant member reached through its union.
        TypeNode::SetMember { name, .. } => {
            write!(s, "{}", display_symbol(name.symbol(), symbols))
        }
        // A signature names itself by its content: the empty interface is the lattice top `Module`,
        // and any other interface renders its members structurally. There is no declaration label
        // to print — two textually identical `SIG` declarations are one type, so naming either one
        // would be a lie about the other.
        TypeNode::Signature { schema, .. } => {
            if kt == Handle::EMPTY_SIGNATURE {
                s.write_str(MODULE_NAME.text())
            } else {
                write_sig_schema(s, *schema)
            }
        }
        // `<signature> WITH {Elt = Number}`, the pins in their written order.
        TypeNode::SignatureApply { signature, pins } => {
            s.child(signature, At::Bare, binder)?;
            s.write_str(" WITH {")?;
            for (index, (name, pinned)) in pins.iter().enumerate() {
                if index > 0 {
                    s.write_str(", ")?;
                }
                write!(s, "{} = ", display_symbol(name.symbol(), symbols))?;
                s.child(pinned, At::Bare, binder)?;
            }
            s.write_str("}")
        }
        // Each application as it renders alone, joined by `&`; one with pins is parenthesized, as
        // a meet of applications is written.
        TypeNode::SignatureMeet { members } => {
            for (index, member) in members.iter().enumerate() {
                if index > 0 {
                    s.write_str(" & ")?;
                }
                let pinned = matches!(member.view(), TypeNode::SignatureApply { .. });
                if pinned {
                    s.write_str("(")?;
                }
                s.child(member, At::Bare, binder)?;
                if pinned {
                    s.write_str(")")?;
                }
            }
            Ok(())
        }
        // Diagnostic only: a sibling reference is meaningful against its window and never survives
        // a seal.
        TypeNode::Sibling(index) => write!(s, "<sibling {index}>"),
    }
}

/// A piece variable's spelling: its step over its base's name in `group`, `(FIELD size OF Elt)`
/// as a projection's, or `(MEMBER Carrier OF Outer)`.
fn write_piece(
    f: &mut impl fmt::Write,
    group: Group<'_>,
    of: usize,
    step: PieceStep,
    symbols: &SymbolInterner,
) -> fmt::Result {
    match step {
        PieceStep::Step(step) => write_step(f, step, symbols)?,
        PieceStep::Member { label, .. } => {
            write!(f, "(MEMBER {} OF ", display_symbol(label.symbol(), symbols))?
        }
    }
    match group.names.get(of) {
        Some(base) => write!(f, "{})", display_symbol(base.symbol(), symbols)),
        None => write!(f, "<quantified {of}>)"),
    }
}

/// The opening of a projection's spelling by `step`, `(ELEMENT OF `, up to its base.
pub fn write_step(f: &mut impl fmt::Write, step: Step, symbols: &SymbolInterner) -> fmt::Result {
    match step {
        Step::Field(name) => write!(f, "(FIELD {} OF ", display_symbol(name.symbol(), symbols)),
        Step::Element => f.write_str("(ELEMENT OF "),
        Step::Key => f.write_str("(KEY OF "),
        Step::Value => f.write_str("(VALUE OF "),
    }
}

/// `:(FN FOR ALL #[Elt] :{x :Elt} -> Elt)`, and without the group where `group` is empty — the
/// group writer emits its own trailing space and nothing at all for an empty group, so the
/// monomorphic surface is unchanged. Params and return read against the scheme's own group where
/// it has one, `scheme` keying it, and against the enclosing `binder` where it has none.
fn write_function<'x, 'run: 'x, H: Habitat<'run> + 'x>(
    s: &mut impl Sink<'x, 'run, H>,
    group: Group<'_>,
    scheme: Option<TypeDigest>,
    params: Record<'run, Linked<'run>>,
    ret: Linked<'run>,
    binder: Binder<'_>,
) -> fmt::Result {
    // A variable a parameter binds is written as that parameter's label.
    let mut sorted: Vec<BinderSymbol> = params.iter().map(|(name, _)| name).collect();
    sorted.sort_by_key(|name| name.symbol());
    let mut renamed = group.names.to_vec();
    for (variable, name) in renamed.iter_mut().enumerate() {
        if let Some(BinderSymbol::Type(label)) = group
            .named_by(variable)
            .and_then(|slot| sorted.get(usize::from(slot)))
        {
            *name = *label;
        }
    }
    let group = Group {
        names: &renamed,
        ..group
    };
    let inner = match group.names.is_empty() {
        true => binder,
        false => Binder { group, scheme },
    };
    s.write_str(":(FN ")?;
    write_quantifier_group(s, group)?;
    s.write_str(":{")?;
    write_param_record(s, params, inner)?;
    s.write_str("} -> ")?;
    s.child(ret, At::Bare, inner)?;
    s.write_str(")")
}

/// `:(EXPR …)` — a shape's type surface, or a shape scheme's, read through [`Shape::of`].
fn write_shape<'x, 'run: 'x, H: Habitat<'run> + 'x>(
    s: &mut impl Sink<'x, 'run, H>,
    kt: Linked<'run>,
    binder: Binder<'_>,
) -> fmt::Result {
    s.write_str(":(EXPR ")?;
    let shape = Shape::of(kt).expect("a shape or a shape scheme");
    write_shape_surface(s, shape, Some(kt.digest()), binder)?;
    s.write_str(")")
}

/// Whether this type's surface opens with the type sigil `:` — the predicate a parameter position
/// consults to decide whether to prefix one of its own, without inspecting rendered text.
pub(super) fn surface_opens_sigil(kt: Linked<'_>) -> bool {
    match &kt.view() {
        TypeNode::List { .. }
        | TypeNode::Dict { .. }
        | TypeNode::Record { .. }
        | TypeNode::KFunction { .. }
        | TypeNode::ExpressionShape { .. }
        | TypeNode::Scheme { .. }
        | TypeNode::Union { .. }
        | TypeNode::ConstructorApply { .. } => true,
        TypeNode::DeferredReturn(surface) => surface.opens_sigil(),
        _ => false,
    }
}

/// Write a record's fields as the comma-free `name :type` group the `:{…}` surface re-parses — a
/// record type's own body, and the parameter list of an `:(FN :{…} -> _)`. Each type stands at a
/// slot ([`At::Slot`]): a leaf surface gets a `:` prefix, one that already opens a sigil is left
/// as-is, decided by [`surface_opens_sigil`] rather than by looking at text already written.
fn write_param_record<'x, 'run: 'x, H: Habitat<'run> + 'x>(
    s: &mut impl Sink<'x, 'run, H>,
    params: Record<'run, Linked<'run>>,
    binder: Binder<'_>,
) -> fmt::Result {
    let symbols = s.symbols();
    for (index, (key, kt)) in params.iter().enumerate() {
        if index > 0 {
            s.write_str(" ")?;
        }
        write!(s, "{} ", display_symbol(key.symbol(), symbols))?;
        s.child(kt, At::Slot, binder)?;
    }
    Ok(())
}

/// `FOR ALL #{Elt: Number} #(PURE _ :Elt) -> :(Elt -> Wrap)` — an expression shape's surface below
/// the `:(EXPR …)` wrapper. The one spelling of a shape, shared by the type surface and by the head
/// a signature's rendered member is named with, so a declaration and the error naming it read
/// alike.
///
/// The group's bounds are read as the scheme stores them, one per quantifier. Slots and return
/// read against the scheme's own group where it has one, `scheme` keying it, and against the
/// enclosing `binder`'s where it has none, as a function type's do.
fn write_shape_surface<'x, 'run: 'x, H: Habitat<'run> + 'x>(
    s: &mut impl Sink<'x, 'run, H>,
    shape: Shape<'run>,
    scheme: Option<TypeDigest>,
    binder: Binder<'_>,
) -> fmt::Result {
    let group = shape.group();
    let inner = match group.names.is_empty() {
        true => binder,
        false => Binder { group, scheme },
    };
    write_quantifier_group(s, group)?;
    write_shape_head(s, shape.elements, shape.classes, group, inner)?;
    s.write_str(" -> ")?;
    s.child(shape.ret, At::Bare, inner)
}

/// `FOR ALL #[<names>] ` — the quantifier group a scheme's surface opens with, or nothing at all
/// when it quantifies over nothing. A group where some variable's bound is not `Any` is a dict of
/// each name to its bound, `FOR ALL #{Elt: Number, Key: Any} `. The trailing space is the group's,
/// so the head that follows spells the same either way. A variable a slot binds is written at its
/// slot, not here.
fn write_quantifier_group<'x, 'run: 'x, H: Habitat<'run> + 'x>(
    s: &mut impl Sink<'x, 'run, H>,
    group: Group<'_>,
) -> fmt::Result {
    let (types, symbols) = (s.types(), s.symbols());
    let (quantifiers, bounds) = (group.names, group.bounds);
    let listed = |index: &usize| group.binding_of(*index) == Binding::Solved;
    if !(0..quantifiers.len()).any(|index| listed(&index)) {
        return Ok(());
    }
    let bound_of = |index: usize| bounds.get(index).copied().unwrap_or(KType::ANY);
    let bounded = (0..quantifiers.len())
        .filter(listed)
        .any(|index| bound_of(index) != KType::ANY);
    s.write_str(if bounded { "FOR ALL #{" } else { "FOR ALL #[" })?;
    for (written, index) in (0..quantifiers.len()).filter(listed).enumerate() {
        let name = &quantifiers[index];
        if written > 0 {
            s.write_str(if bounded { ", " } else { " " })?;
        }
        write!(s, "{}", display_symbol(name.symbol(), symbols))?;
        if bounded {
            s.write_str(": ")?;
            let bound = types.enter(bound_of(index).raw());
            s.child(bound, At::Bare, Binder::NONE)?;
        }
    }
    s.write_str(if bounded { "} " } else { "] " })
}

/// `#(<keyword> _ :<Type> …)` — an expression shape's head, quoted as an `EXPR` head is written.
/// Every argument position is the wildcard `_`, as the type carries no argument names — or, in a
/// ranked shape, its priority class counted from 1, as a `SIG` member writes it (`#(MOVE 2 :Any TO
/// 1 :Any)`).
fn write_shape_head<'x, 'run: 'x, H: Habitat<'run> + 'x>(
    s: &mut impl Sink<'x, 'run, H>,
    elements: Elements<'run, Linked<'run>>,
    classes: Classes<'_>,
    group: Group<'_>,
    binder: Binder<'_>,
) -> fmt::Result {
    let symbols = s.symbols();
    s.write_str("#(")?;
    let ranked = !classes.is_written_order();
    let mut classes = classes.iter();
    let mut slot = 0;
    for (index, element) in elements.iter().enumerate() {
        if index > 0 {
            s.write_str(" ")?;
        }
        match element {
            DispatchTokenElement::Keyword(symbol) => {
                write!(s, "{}", display_symbol(symbol.symbol(), symbols))?;
            }
            DispatchTokenElement::Slot(kt) => {
                let class = classes.next().expect("one class per slot");
                let bound = group.bound_by(slot);
                slot += 1;
                if ranked {
                    write!(s, "{} ", u32::from(class) + 1)?;
                } else if let Some(variable) = bound {
                    // A slot binding a variable is written under the variable's name.
                    let name = group.names[variable].symbol();
                    write!(s, "{} ", display_symbol(name, symbols))?;
                } else {
                    s.write_str("_ ")?;
                }
                s.child(kt, At::Slot, binder)?;
            }
        }
    }
    s.write_str(")")
}

/// The structural rendering of a non-empty interface: `SIG FOR ALL #{Elt: Bound} (member: Type, …)`,
/// its head parameters in the group as a `SIG` declares them and every other member the schema
/// names in the parentheses — manifest members, then value slots, each table in its stored symbol
/// order, which is deterministic across runs because a symbol is a digest of its text.
fn write_sig_schema<'x, 'run: 'x, H: Habitat<'run> + 'x>(
    s: &mut impl Sink<'x, 'run, H>,
    schema: SigSchema<'_>,
) -> fmt::Result {
    let (types, symbols) = (s.types(), s.symbols());
    let members = schema
        .manifest_members
        .iter()
        .map(|(name, kt)| (name.symbol(), kt.raw()))
        .chain(
            schema
                .value_slots
                .iter()
                .map(|(name, kt)| (name.symbol(), kt.raw())),
        );
    s.write_str("SIG ")?;
    if !schema.parameters.is_empty() {
        s.write_str("FOR ALL #{")?;
        for (index, (name, parameter)) in schema.parameters.iter().enumerate() {
            if index > 0 {
                s.write_str(", ")?;
            }
            write!(s, "{}: ", display_symbol(name.symbol(), symbols))?;
            let bound = parameter_bound(types.enter(parameter.raw()));
            s.child(bound, At::Bare, Binder::NONE)?;
        }
        s.write_str("} ")?;
    }
    s.write_str("(")?;
    let mut written = 0;
    for (name, kt) in members {
        if written > 0 {
            s.write_str(", ")?;
        }
        write!(s, "{}: ", display_symbol(name, symbols))?;
        s.child(types.enter(kt), At::Bare, Binder::NONE)?;
        written += 1;
    }
    // Keyworded members follow the named ones, each as the head declaring it. They are named by a
    // call shape rather than by a name, so they follow the schema's canonical member order. A unary
    // triple's bridge entry names the same head as its list entry, so one of the two is dropped:
    // printing it twice would spell an interface no signature can be written to declare. Heads
    // compare by what they write, which is a function of the nodes they name.
    let mut heads: Vec<Head<'run>> = Vec::new();
    for member in schema.keyworded {
        let head = Head::of(types.enter(member.raw()), schema.operators);
        if !heads.contains(&head) {
            heads.push(head);
        }
    }
    for head in heads {
        if written > 0 {
            s.write_str(", ")?;
        }
        head.write(s)?;
        written += 1;
    }
    // The chaining records follow the members, each as the `GROUP` head declaring it. A record one
    // of its own members' heads already spells in full renders nothing.
    for group in schema.operators {
        let Some(head) = render_declared_group(group, symbols) else {
            continue;
        };
        if written > 0 {
            s.write_str(", ")?;
        }
        s.write_str(&head)?;
        written += 1;
    }
    s.write_str(")")
}

/// A keyworded member as the head declaring it: an operator's `OP` surface, an `EXPR` head minus
/// its keyword and its type sigil, `#(PURE _ :Number) -> Number`, or the member's type where it is
/// neither.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Head<'run> {
    /// `UNARY OP #(-) OVER Number -> Number`, `OP #(+) OVER Number`, or with a return the operand
    /// does not say.
    Operator {
        symbol: Symbol,
        unary: bool,
        operand: Linked<'run>,
        ret: Option<Linked<'run>>,
    },
    Shape(Linked<'run>),
    Type(Linked<'run>),
}

impl<'run> Head<'run> {
    fn of(member: Linked<'run>, operators: &[DeclaredGroup<'_>]) -> Self {
        if let Some(head) = operator_head(member, operators) {
            return head;
        }
        match Shape::of(member) {
            Some(_) => Head::Shape(member),
            None => Head::Type(member),
        }
    }

    fn write<'x, H: Habitat<'run> + 'x>(self, s: &mut impl Sink<'x, 'run, H>) -> fmt::Result
    where
        'run: 'x,
    {
        match self {
            Head::Operator {
                symbol,
                unary,
                operand,
                ret,
            } => {
                let symbol = display_symbol(symbol, s.symbols());
                if unary {
                    write!(s, "UNARY ")?;
                }
                write!(s, "OP #({symbol}) OVER ")?;
                s.child(operand, At::Bare, Binder::NONE)?;
                if let Some(ret) = ret {
                    s.write_str(" -> ")?;
                    s.child(ret, At::Bare, Binder::NONE)?;
                }
                Ok(())
            }
            Head::Shape(member) => {
                let shape = Shape::of(member).expect("a shape head is a shape");
                write_shape_surface(s, shape, Some(member.digest()), Binder::NONE)
            }
            Head::Type(member) => s.child(member, At::Bare, Binder::NONE),
        }
    }
}

/// The operator-surface reading of a keyworded member, or `None` when the member is not one.
///
/// A member is an operator member iff its key is one of the two an operator declaration writes —
/// `[Slot, Keyword(s), Slot]` or `[Keyword(s), Slot]` — **and** `s` is a member of one of the
/// schema's declared chaining records. That second half is what keeps the plain `EXPR`-head
/// spelling of an operator key reading as an `EXPR` head.
fn operator_head<'run>(shape: Linked<'run>, operators: &[DeclaredGroup<'_>]) -> Option<Head<'run>> {
    let shape = Shape::of(shape)?;
    let (symbol, is_list_form) = match shape.elements.raw() {
        [
            StoredElement::Slot(..),
            StoredElement::Keyword(symbol),
            StoredElement::Slot(..),
        ] => Some((*symbol, false)),
        [StoredElement::Keyword(symbol), StoredElement::Slot(..)] => Some((*symbol, true)),
        _ => None,
    }?;
    let mode = operators
        .iter()
        .find(|record| record.members.contains(&symbol))?
        .mode;
    let ret = shape.ret;
    let first_slot = shape.slots().next()?;
    // The list form's sole parameter is the whole run, so the declared operand is its element.
    let operand = if is_list_form {
        match first_slot.view() {
            TypeNode::List { element } => element,
            _ => return None,
        }
    } else {
        first_slot
    };
    let unary = mode == ReductionMode::Unary;
    Some(Head::Operator {
        symbol: symbol.symbol(),
        unary,
        operand,
        // A fold member's result is its operand type, which the bare head already says.
        ret: (unary || ret != first_slot).then_some(ret),
    })
}

/// Render one declared record as the `GROUP` head declaring it — `GROUP FOLD RIGHT {+ -}`.
///
/// `None` for a record one of its own members' heads already spells in full: a bare `OP` head
/// declares exactly a fold-left singleton, and a `UNARY OP` head exactly a unary one, so rendering
/// those again would print one declaration twice.
pub(super) fn render_declared_group(
    group: &DeclaredGroup<'_>,
    symbols: &SymbolInterner,
) -> Option<String> {
    let singleton = group.members.len() == 1;
    if singleton && matches!(group.mode, ReductionMode::FoldLeft | ReductionMode::Unary) {
        return None;
    }
    let mut head = String::from("GROUP ");
    match group.mode {
        ReductionMode::Unary => head.push_str("UNARY "),
        ReductionMode::FoldLeft => head.push_str("FOLD LEFT "),
        ReductionMode::FoldRight => head.push_str("FOLD RIGHT "),
        ReductionMode::Pairwise {
            combiner,
            direction,
        } => {
            let _ = write!(
                head,
                "PAIRWISE FOLD #({}) {} ",
                display_symbol(combiner.symbol(), symbols),
                match direction {
                    FoldDirection::Left => "LEFT",
                    FoldDirection::Right => "RIGHT",
                }
            );
        }
    }
    head.push('{');
    for (index, member) in group.members.iter().enumerate() {
        if index > 0 {
            head.push(' ');
        }
        let _ = write!(head, "{}", display_symbol(member.symbol(), symbols));
    }
    head.push('}');
    Some(head)
}

// --- The whole writer ---

/// The writer that spells every part at each use: what a program's own output reads.
struct Whole<'w, 'x, 'run, H> {
    out: &'w mut dyn fmt::Write,
    types: &'x TypeChain<'run, H>,
    symbols: &'x SymbolInterner,
}

impl<H> fmt::Write for Whole<'_, '_, '_, H> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.out.write_str(text)
    }
}

impl<'x, 'run: 'x, H: Habitat<'run> + 'x> Sink<'x, 'run, H> for Whole<'_, 'x, 'run, H> {
    fn types(&self) -> &'x TypeChain<'run, H> {
        self.types
    }

    fn symbols(&self) -> &'x SymbolInterner {
        self.symbols
    }

    fn child(&mut self, kt: Linked<'run>, at: At, binder: Binder<'_>) -> fmt::Result {
        match at {
            At::Bare => write_node(kt, self, binder),
            At::Slot => {
                if !surface_opens_sigil(kt) {
                    self.write_str(":")?;
                }
                write_node(kt, self, binder)
            }
            At::Member => {
                let text = self.whole(kt, binder)?;
                self.write_str(unsigiled(&text))
            }
        }
    }

    fn members(&mut self, members: Run<'run, Linked<'run>>, binder: Binder<'_>) -> fmt::Result {
        let mut texts = Vec::with_capacity(members.len());
        for member in members.iter() {
            let text = self.whole(member, binder)?;
            texts.push(unsigiled(&text).to_string());
        }
        texts.sort_unstable();
        self.write_str(":(")?;
        for (index, text) in texts.iter().enumerate() {
            if index > 0 {
                self.write_str(" | ")?;
            }
            self.write_str(text)?;
        }
        self.write_str(")")
    }
}

impl<'x, 'run: 'x, H: Habitat<'run> + 'x> Whole<'_, 'x, 'run, H> {
    /// `kt`'s whole text as its own `String`.
    fn whole(&self, kt: Linked<'run>, binder: Binder<'_>) -> Result<String, fmt::Error> {
        let mut text = String::new();
        let mut whole = Whole {
            out: &mut text,
            types: self.types,
            symbols: self.symbols,
        };
        write_node(kt, &mut whole, binder)?;
        Ok(text)
    }
}

/// `text` as a union's member writes it: without the type sigil a surface opens a parenthesis
/// with, `:(`, and with every other surface — a record's `:{`, a leaf name — as it is.
fn unsigiled(text: &str) -> &str {
    match text.strip_prefix(':') {
        Some(rest) if rest.starts_with('(') => rest,
        _ => text,
    }
}

/// A [`display_name_whole`] view.
pub struct WholeDisplay<'r, 'run, H> {
    ktype: Linked<'run>,
    types: &'r TypeChain<'run, H>,
    symbols: &'r SymbolInterner,
}

impl<'run, H: Habitat<'run>> fmt::Display for WholeDisplay<'_, 'run, H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut whole = Whole {
            out: f,
            types: self.types,
            symbols: self.symbols,
        };
        write_node(self.ktype, &mut whole, Binder::NONE)
    }
}

/// A type's surface with every part written at each use, as a `Display` view: what a program's
/// own output writes, `PRINT` of a type value. Its length is the type's as a tree, so a message
/// names a type through [`in_message`] or [`display_name`] instead.
pub fn display_name_whole<'r, 'run, H: Habitat<'run>>(
    kt: impl Into<DeclaredType<Parametric>>,
    types: &'r TypeChain<'run, H>,
    symbols: &'r SymbolInterner,
) -> WholeDisplay<'r, 'run, H> {
    WholeDisplay {
        ktype: types.enter(kt.into().raw()),
        types,
        symbols,
    }
}

#[cfg(any(test, feature = "counters"))]
thread_local! {
    /// How many nodes a writer has entered: once per distinct part where it labels, once per
    /// path where it writes whole.
    pub static RENDERED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

// --- The labelling writer ---

/// One distinct part a text names: its pieces, and what its whole text's opening and length are,
/// read off them as they are laid.
struct Part {
    /// Its pieces, a range of [`Labels::pieces`].
    pieces: (u32, u32),
    /// Its whole text's length, saturating.
    length: usize,
    /// Whether its whole text opens `:(`, which a union's member drops the sigil of.
    paren: bool,
    /// Whether its surface opens a sigil, so a field or a slot writes no `:` before it.
    opens: bool,
}

/// A run of a part's or a text's text, or a part it holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Piece {
    /// A range of [`Labels::text`].
    Text(u32, u32),
    /// A part, standing as `At` says.
    Part(u32, At),
    /// A type a text names, written out wherever its parts are labels.
    Root(u32),
}

/// The parts the texts a writer was handed name, each laid once, keyed by its digest and, where a
/// free quantified position lies in it, by the scheme that binds the position. See the module
/// comment.
#[derive(Default)]
pub struct Labels {
    text: String,
    pieces: Vec<Piece>,
    parts: Vec<Part>,
    keys: HashMap<(TypeDigest, Option<TypeDigest>), u32>,
}

/// A text with holes as [`Labels::read`] laid it: its runs of text and the types it names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Segment {
    pieces: (u32, u32),
}

impl Labels {
    pub fn new() -> Self {
        Self::default()
    }

    /// `text` laid as a segment: each hole [`in_message`] wrote is read through `types` as the type
    /// it holds, whose parts are laid where this writer lacks them. A hole naming no node the
    /// chain reaches reads as a placeholder: a message is never the thing that fails.
    pub fn read<'run, H: Habitat<'run>>(
        &mut self,
        text: &str,
        types: &TypeChain<'run, H>,
        symbols: &SymbolInterner,
    ) -> Segment {
        let mut pieces = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find(HOLE_OPEN) {
            let after = &rest[open + HOLE_OPEN.len_utf8()..];
            let Some(close) = after.find(HOLE_CLOSE) else {
                break;
            };
            self.push_text(&mut pieces, &rest[..open]);
            let named = u128::from_str_radix(&after[..close], 16)
                .ok()
                .and_then(|bits| types.resolve(Handle::from_bits(bits)));
            match named {
                Some(kt) => pieces.push(Piece::Root(self.part(kt, Binder::NONE, types, symbols))),
                None => self.push_text(&mut pieces, "<type>"),
            }
            rest = &after[close + HOLE_CLOSE.len_utf8()..];
        }
        self.push_text(&mut pieces, rest);
        Segment {
            pieces: self.lay(&pieces),
        }
    }

    /// A segment naming `kt` alone.
    fn named<'run, H: Habitat<'run>>(
        &mut self,
        kt: Linked<'run>,
        types: &TypeChain<'run, H>,
        symbols: &SymbolInterner,
    ) -> Segment {
        let root = self.part(kt, Binder::NONE, types, symbols);
        Segment {
            pieces: self.lay(&[Piece::Root(root)]),
        }
    }

    /// The part `kt` is under `binder`, laid where it is not yet, its children first.
    fn part<'run, H: Habitat<'run>>(
        &mut self,
        kt: Linked<'run>,
        binder: Binder<'_>,
        types: &TypeChain<'run, H>,
        symbols: &SymbolInterner,
    ) -> u32 {
        let scheme = binder.scheme.filter(|_| kt.contains_quantified());
        let key = (kt.digest(), scheme);
        if let Some(found) = self.keys.get(&key) {
            return *found;
        }
        let mut sink = Parts {
            labels: self,
            pieces: Vec::new(),
            types,
            symbols,
        };
        write_node(kt, &mut sink, binder).expect("a part's text writes");
        let pieces = sink.pieces;
        let length = pieces.iter().fold(0usize, |length, piece| {
            length.saturating_add(self.length(*piece))
        });
        let paren = match pieces.first() {
            Some(Piece::Text(start, end)) => {
                self.text[*start as usize..*end as usize].starts_with(":(")
            }
            Some(Piece::Part(part, At::Bare)) => self.parts[*part as usize].paren,
            _ => false,
        };
        let part = Part {
            pieces: self.lay(&pieces),
            length,
            paren,
            opens: surface_opens_sigil(kt),
        };
        let id = u32::try_from(self.parts.len()).expect("fewer than 2^32 parts");
        self.parts.push(part);
        self.keys.insert(key, id);
        id
    }

    /// `pieces` laid at the end of the pieces, as a range of them.
    fn lay(&mut self, pieces: &[Piece]) -> (u32, u32) {
        let start = self.pieces.len();
        self.pieces.extend_from_slice(pieces);
        let at = |index: usize| u32::try_from(index).expect("fewer than 2^32 pieces");
        (at(start), at(self.pieces.len()))
    }

    /// `text` written onto the end of the text and pushed onto `pieces`, joined to the run before
    /// it where that run ends the text.
    fn push_text(&mut self, pieces: &mut Vec<Piece>, text: &str) {
        if text.is_empty() {
            return;
        }
        let at = |index: usize| u32::try_from(index).expect("a text under 4 GiB");
        let start = at(self.text.len());
        self.text.push_str(text);
        let end = at(self.text.len());
        match pieces.last_mut() {
            Some(Piece::Text(_, last)) if *last == start => *last = end,
            _ => pieces.push(Piece::Text(start, end)),
        }
    }

    /// How long a piece's whole text is, saturating.
    fn length(&self, piece: Piece) -> usize {
        match piece {
            Piece::Text(start, end) => (end - start) as usize,
            Piece::Root(part) => self.parts[part as usize].length,
            Piece::Part(part, at) => {
                let part = &self.parts[part as usize];
                match at {
                    At::Member if part.paren => part.length - 1,
                    At::Slot if !part.opens => part.length.saturating_add(1),
                    _ => part.length,
                }
            }
        }
    }

    fn pieces_of(&self, (start, end): (u32, u32)) -> &[Piece] {
        &self.pieces[start as usize..end as usize]
    }

    fn text_of(&self, start: u32, end: u32) -> &str {
        &self.text[start as usize..end as usize]
    }

    /// How two parts standing as union members order by their whole text, read lazily: a part both
    /// sides hold at once is skipped, not read.
    fn compare(&self, a: u32, b: u32) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        if a == b {
            return Ordering::Equal;
        }
        let (mut x, mut y) = (Cursor::new(self, a), Cursor::new(self, b));
        loop {
            if x.bytes.is_empty() && y.bytes.is_empty() && x.drop == 0 && y.drop == 0 {
                match (x.peek(), y.peek()) {
                    (Some(Piece::Part(p, at)), Some(Piece::Part(q, bt))) if p == q && at == bt => {
                        x.skip();
                        y.skip();
                        continue;
                    }
                    _ => {}
                }
            }
            match (x.fill(), y.fill()) {
                (false, false) => return Ordering::Equal,
                (false, true) => return Ordering::Less,
                (true, false) => return Ordering::Greater,
                (true, true) => {}
            }
            let n = x.bytes.len().min(y.bytes.len());
            match x.bytes[..n].cmp(&y.bytes[..n]) {
                Ordering::Equal => {
                    x.bytes = &x.bytes[n..];
                    y.bytes = &y.bytes[n..];
                }
                unequal => return unequal,
            }
        }
    }

    /// A writer of `segments`, in the order it will write them: which parts are labels, by how many
    /// times the segments write each.
    pub fn writing(&self, segments: &[Segment]) -> Writing<'_> {
        let count = self.parts.len();
        // How many times a part is written where it stands as a child, and as a root; each
        // saturating at 2, which is all a label asks.
        let (mut uses, mut roots) = (vec![0u8; count], vec![0u8; count]);
        for segment in segments {
            for piece in self.pieces_of(segment.pieces) {
                if let Piece::Root(part) = piece {
                    roots[*part as usize] = roots[*part as usize].saturating_add(1).min(2);
                }
            }
        }
        let mut labelled = vec![false; count];
        // A part's children are laid before it, so in reverse every part's uses are complete
        // before it is read.
        for part in (0..count).rev() {
            let label = uses[part] >= 2 && self.parts[part].length > THRESHOLD;
            labelled[part] = label;
            let written = match label {
                true => 1,
                false => uses[part],
            }
            .saturating_add(roots[part])
            .min(2);
            if written == 0 {
                continue;
            }
            for piece in self.pieces_of(self.parts[part].pieces) {
                if let Piece::Part(child, _) = piece {
                    let child = &mut uses[*child as usize];
                    *child = child.saturating_add(written).min(2);
                }
            }
        }
        Writing {
            labels: self,
            labelled,
            numbers: vec![0; count],
            order: Vec::new(),
        }
    }
}

/// [`Labels::part`]'s sink: the pieces of the part being laid.
struct Parts<'l, 'x, 'run, H> {
    labels: &'l mut Labels,
    pieces: Vec<Piece>,
    types: &'x TypeChain<'run, H>,
    symbols: &'x SymbolInterner,
}

impl<H> fmt::Write for Parts<'_, '_, '_, H> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.labels.push_text(&mut self.pieces, text);
        Ok(())
    }
}

impl<'x, 'run: 'x, H: Habitat<'run> + 'x> Sink<'x, 'run, H> for Parts<'_, 'x, 'run, H> {
    fn types(&self) -> &'x TypeChain<'run, H> {
        self.types
    }

    fn symbols(&self) -> &'x SymbolInterner {
        self.symbols
    }

    fn child(&mut self, kt: Linked<'run>, at: At, binder: Binder<'_>) -> fmt::Result {
        let part = self.labels.part(kt, binder, self.types, self.symbols);
        self.pieces.push(Piece::Part(part, at));
        Ok(())
    }

    fn members(&mut self, members: Run<'run, Linked<'run>>, binder: Binder<'_>) -> fmt::Result {
        let mut parts: Vec<u32> = (members.iter())
            .map(|member| self.labels.part(member, binder, self.types, self.symbols))
            .collect();
        let labels = &*self.labels;
        parts.sort_by(|a, b| labels.compare(*a, *b));
        self.write_str(":(")?;
        for (index, part) in parts.into_iter().enumerate() {
            if index > 0 {
                self.write_str(" | ")?;
            }
            self.pieces.push(Piece::Part(part, At::Member));
        }
        self.write_str(")")
    }
}

/// A reader of a union member's whole text, a run of bytes at a time, for [`Labels::compare`].
struct Cursor<'l> {
    labels: &'l Labels,
    /// The pieces still to read, innermost last.
    stack: Vec<(u32, u32)>,
    /// The bytes of the run being read.
    bytes: &'l [u8],
    /// How many bytes the next run drops: a member's sigil.
    drop: usize,
}

impl<'l> Cursor<'l> {
    fn new(labels: &'l Labels, member: u32) -> Self {
        let mut cursor = Cursor {
            labels,
            stack: Vec::new(),
            bytes: &[],
            drop: 0,
        };
        cursor.enter(member, At::Member);
        cursor
    }

    fn enter(&mut self, part: u32, at: At) {
        let entered = &self.labels.parts[part as usize];
        match at {
            At::Member if entered.paren => self.drop += 1,
            At::Slot if !entered.opens => self.bytes = b":",
            _ => {}
        }
        self.stack.push(entered.pieces);
    }

    /// The next piece, its frame's finished ones dropped.
    fn peek(&mut self) -> Option<Piece> {
        while let Some((start, end)) = self.stack.last() {
            if start < end {
                return Some(self.labels.pieces[*start as usize]);
            }
            self.stack.pop();
        }
        None
    }

    fn skip(&mut self) {
        if let Some((start, _)) = self.stack.last_mut() {
            *start += 1;
        }
    }

    /// Read on until a run of bytes is pending; `false` at the end of the text.
    fn fill(&mut self) -> bool {
        while self.bytes.is_empty() {
            let Some(piece) = self.peek() else {
                return false;
            };
            self.skip();
            match piece {
                Piece::Text(start, end) => {
                    let bytes = self.labels.text_of(start, end).as_bytes();
                    let dropped = self.drop.min(bytes.len());
                    self.drop -= dropped;
                    self.bytes = &bytes[dropped..];
                }
                Piece::Part(part, at) => self.enter(part, at),
                Piece::Root(part) => self.enter(part, At::Bare),
            }
        }
        true
    }
}

/// A writer of segments a [`Labels`] laid, and of the legend defining the labels they used, each
/// numbered by its first use.
pub struct Writing<'l> {
    labels: &'l Labels,
    labelled: Vec<bool>,
    /// Each part's label's number, from 1; 0 for one not yet used.
    numbers: Vec<u32>,
    /// The labelled parts in the order of their numbers.
    order: Vec<u32>,
}

impl Writing<'_> {
    /// Write `segment`: its text, and each type it names written out, its labelled parts as their
    /// labels.
    pub fn segment(&mut self, segment: Segment, out: &mut dyn fmt::Write) -> fmt::Result {
        let labels = self.labels;
        for piece in labels.pieces_of(segment.pieces) {
            self.piece(*piece, 0, out)?;
        }
        Ok(())
    }

    /// The legend: `\n  where @1 = …`, a line for each label the written segments used, each
    /// definition written as a part is, so it may use labels of its own.
    pub fn legend(&mut self, out: &mut dyn fmt::Write) -> fmt::Result {
        let mut at = 0;
        while let Some(part) = self.order.get(at).copied() {
            out.write_str(if at == 0 { "\n  where " } else { "\n        " })?;
            write!(out, "@{} = ", at + 1)?;
            self.body(part, 0, out)?;
            at += 1;
        }
        Ok(())
    }

    /// Write `piece`, dropping the first `drop` bytes of its text.
    fn piece(&mut self, piece: Piece, drop: usize, out: &mut dyn fmt::Write) -> fmt::Result {
        let labels = self.labels;
        match piece {
            Piece::Text(start, end) => {
                let text = labels.text_of(start, end);
                out.write_str(&text[drop.min(text.len())..])
            }
            Piece::Root(part) => self.body(part, drop, out),
            Piece::Part(part, at) => {
                let entered = &labels.parts[part as usize];
                if self.labelled[part as usize] {
                    let number = match self.numbers[part as usize] {
                        0 => {
                            self.order.push(part);
                            let number = u32::try_from(self.order.len()).expect("few labels");
                            self.numbers[part as usize] = number;
                            number
                        }
                        number => number,
                    };
                    let sigil = if at == At::Slot { ":" } else { "" };
                    return write!(out, "{sigil}@{number}");
                }
                match at {
                    At::Bare => self.body(part, drop, out),
                    At::Member => self.body(part, drop + usize::from(entered.paren), out),
                    At::Slot => {
                        if !entered.opens {
                            out.write_str(":")?;
                        }
                        self.body(part, drop, out)
                    }
                }
            }
        }
    }

    /// Write `part`'s own text, its children as they stand.
    fn body(&mut self, part: u32, mut drop: usize, out: &mut dyn fmt::Write) -> fmt::Result {
        let labels = self.labels;
        for piece in labels.pieces_of(labels.parts[part as usize].pieces) {
            self.piece(*piece, drop, out)?;
            drop = 0;
        }
        Ok(())
    }
}

/// A type a message names: a hole holding its handle, which the message's boundary reads back
/// through its chain ([`Labels::read`], [`labelled`]).
pub struct Hole(Handle);

impl fmt::Display for Hole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{HOLE_OPEN}{:x}{HOLE_CLOSE}", self.0.bits())
    }
}

/// Name `kt` in a message, as a hole its boundary fills: see the module comment.
pub fn in_message(kt: impl Into<DeclaredType<Parametric>>) -> Hole {
    Hole(kt.into().raw())
}

/// `message`, its holes filled through `types` and its labels defined in a legend after it.
pub fn labelled<'run, H: Habitat<'run>>(
    message: impl fmt::Display,
    types: &TypeChain<'run, H>,
    symbols: &SymbolInterner,
) -> String {
    let text = message.to_string();
    if !text.contains(HOLE_OPEN) {
        return text;
    }
    let mut labels = Labels::new();
    let segment = labels.read(&text, types, symbols);
    let mut out = String::with_capacity(text.len());
    let mut writing = labels.writing(&[segment]);
    let written = writing
        .segment(segment, &mut out)
        .and_then(|()| writing.legend(&mut out));
    written.expect("a String takes any text");
    out
}

/// A [`display_name`] view.
pub struct TypeNameDisplay<'r, 'run, H> {
    ktype: Linked<'run>,
    types: &'r TypeChain<'run, H>,
    symbols: &'r SymbolInterner,
}

impl<'run, H: Habitat<'run>> fmt::Display for TypeNameDisplay<'_, 'run, H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut labels = Labels::new();
        let segment = labels.named(self.ktype, self.types, self.symbols);
        let mut writing = labels.writing(&[segment]);
        writing.segment(segment, f)?;
        writing.legend(f)
    }
}

/// One type's surface as a `Display` view, each part it repeats whose text is longer than
/// [`THRESHOLD`] written once, in a legend after it: what a diagnostic naming one type alone
/// uses. A message names its types through [`in_message`], so they share one legend. Any declared
/// type renders: a concrete one, a parametric one, or a scheme.
pub fn display_name<'r, 'run, H: Habitat<'run>>(
    kt: impl Into<DeclaredType<Parametric>>,
    types: &'r TypeChain<'run, H>,
    symbols: &'r SymbolInterner,
) -> TypeNameDisplay<'r, 'run, H> {
    display_handle(kt.into().raw(), types, symbols)
}

/// [`display_name`] over a raw handle, for the lattice's own diagnostics.
pub(super) fn display_handle<'r, 'run, H: Habitat<'run>>(
    kt: Handle,
    types: &'r TypeChain<'run, H>,
    symbols: &'r SymbolInterner,
) -> TypeNameDisplay<'r, 'run, H> {
    TypeNameDisplay {
        ktype: types.enter(kt),
        types,
        symbols,
    }
}
