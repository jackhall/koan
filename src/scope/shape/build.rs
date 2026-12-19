//! The **shape builder**: one recursive walk that every kind of shape goes through.
//!
//! A body is built in four passes over a draft kept in scratch. The binders pass lays out the
//! declared names and refuses a repeated name or a builtin's, then lays out each definition's
//! registrations — and a `USING … SCOPE` block's surfaced heads, as registration parameters — and
//! reads each bucket declaration's ranking, ranking each registration by its chaining, its head or
//! the declaration it sees and refusing two rankings of one key that meet. The
//! mention pass walks each statement from its root, carrying the class a mention met there would
//! take, resolving each mention and each keyworded use's candidates as it is met and building each
//! nested body or arm as a draft of its own on top of the chain of enclosing drafts; a binder or
//! declaration it meets anywhere but at its statement's root is refused. The components pass
//! condenses the bindings' reference graph, with every binder of one statement forced into one
//! component, refuses a component with an eager internal mention, turns a nested callable's capture
//! of a fellow member into a knot edge, and seals the nested drafts into program storage. The units
//! pass orders the body's units — its components and the statements that bind nothing — so each
//! follows every unit it reads and independent ones come out as written; the runner performs them
//! in that order.
//!
//! A `MODULE` or `GROUP` body is held to its **capture contract**: a name it reads from outside —
//! bound neither by the body nor by a top-level statement — is captured only where its `OVER` list
//! names it, a registration by its key, and the first that is not refuses the body. An entry the
//! body never reads is captured all the same, and a top-level one counts by its binding, recorded
//! on the shape, since the run reads it where it lives.
//!
//! A nested draft takes everything it needs from its statement through one [`Entry`] — its
//! parameters, signature, surfaced heads, held groups and capture contract — and is built under
//! [`Builder::nested`], which sets the enclosing walk's state aside and restores it whether or not
//! the draft is built, so nothing one draft leaves is taken by the next.
//!
//! A keyworded node inside a type expression is a type the elaborator reads, not a use, so the walk
//! counts the type expressions it is inside and resolves no candidates there. It records each path
//! a type spells by its tokens ([`path_spelling`]), so every path has its identity and level
//! however far the elaborator reads the type holding it.
//!
//! A callable body records the form node holding it. Each binder's facts land in a per-slot draft
//! record as the walk finds them — the body a binder whose right-hand side is a callable form at
//! its root (or a combined form that is one, or a `MODULE`/`GROUP` binder) births, a `LET` binder's
//! right-hand side and annotation, a type binder's declaration node — and the seal freezes it, so a
//! component's tie reads each member's signature, body or data off the shape.
//!
//! A quote value's code is built here too, as a [`ShapeKind::Code`] draft entered where the quote
//! is written ([`Builder::enter_code`]): under the builtin groups and the groups its code holds,
//! with its `$` names and `$(…)` uses resolved outward and every other free name and key left open.
//! A group mark covers the use it wraps and, when that use tops an operator run, every use the
//! rewrite built for that operator run — never one in an operand. A code draft that cannot be built is not an
//! error of the program; its error is kept for the `EVAL` that runs it, and only a `$` mark nothing
//! binds where the quote is written refuses the program.
//!
//! A callable's body written as any part but a quote is walked as an eager part of the statement
//! declaring the callable. Where it is a lone name traced to a `LET`'s written quote holding no
//! splice ([`traced_quote`]), the body is a callable draft over the quote's statements, under the
//! code's own claims as the quote's code shape is, keyed at the body part as a written body is. In
//! it ([`Draft::named`]) an unmarked name stops at the body, a `\` name resolves outward from it,
//! and a `$` name resolves where the quote is written, captured down the chain. Any other body is
//! untraced: a callable draft holding no statements ([`BodyShape::deferred`]), beside what a lone
//! code parameter's type offers it, as an `EVAL` of that parameter is offered; its code is built
//! alone at the callable's first call, binding the callable's parameters ([`code`]).
//!
//! See [README.md § Visibility](../README.md#visibility) and
//! [§ Building code](../README.md#building-code).

use crate::memory::{
    BumpAllocator, BumpBackedMap, BumpVec, ProgramBrand, bump_table, collect, resident,
    strongly_connected_components,
};
use crate::parse::{
    BinderSurface, DeclaredElement, SlotLabel, declared_element, head_run, needed_key, needed_name,
    needing, next_is_type_slot, slot_label,
};
use crate::parse::{BuiltinShape, BuiltinShapeId, ShapeElement, builtin_shape_for};
use crate::parse::{
    ExpressionPart, KExpression, KeyElement, ListItem, Mark, declared_type_name,
    type_decl_binder_name,
};
use crate::source::SourceRef;
use crate::symbols::{
    BinderSymbol, KeySymbol, RegistrationSymbol, StaticName, SymbolInterner, TypeSymbol,
    ValueSymbol,
};
use crate::values::{Chain, ContentDigest, Knotted, Types, admits_part};

use crate::type_lattice::{DeclaredGroup, Interval, KType, ReductionMode, dense_classes};

use super::super::builtins::{BuiltinNames, Builtins};
use super::super::channels::Channels;
use super::super::groups::{self, Claim, Claims, GroupFrame};
use super::super::keyed::Keyed;
use super::super::shapes::{Origin, Shapes};
use super::super::signature::{
    body_of, callable_head, declare_family_parameters, declare_parameters, declare_quantifiers,
    pair_label, quantifier_bounds, quoted_body, read_head_reads, signature_run, traced_quote,
};
use super::super::spelling::{SpelledRoot, path_spelling, type_of_operand, value_chain_root};
use super::super::tree::Binder as TreeBinder;
use super::super::typed::Root;
use super::{
    Arm, Binder, BodyShape, BuiltinIndex, Candidate, CandidateList, CaptureChain, CaptureSlot,
    CaptureSource, CaptureSpec, Component, ComponentIndex, Coordinate, Guard, HeadReadSlot, Lands,
    Listed, Mention, MentionClass, Offer, PathId, Position, QuotedPart, Ranking, Registration,
    Repeated, Scalar, Segment, ShapeError, ShapeKind, Site, Sites, Slot, SpelledPath, SurfacedHead,
    Target, TopLevel, TypeExpression, Unit, UnitHolds, UnitIndex, UnitWork, Which, follow,
    looked_up, resolve_here,
};
use crate::parse::{BodyKind, DefinitionKind, Heads, Opens, Reading, Role};
use std::cell::Cell;

mod digest;
mod locate;
mod rewrite;
mod surface;
mod threaded;

#[cfg(test)]
pub(in crate::scope) use locate::each_part_within;
pub(in crate::scope) use locate::{place_within, source_within};

use rewrite::{Built, BuiltKind, chained};
use surface::{Surfaced, SurfacedKey};

/// The names a body binds that no signature writes. The shape builder binds them, and the
/// elaborator reads an operator's function type over them, so the two cannot disagree.
pub(crate) struct ImplicitNames {
    /// An arm's matched value.
    pub(crate) it: StaticName<ValueSymbol>,
    /// A binary operator's operands.
    pub(crate) left: StaticName<ValueSymbol>,
    pub(crate) right: StaticName<ValueSymbol>,
    /// A unary operator's operand run.
    pub(crate) operands: StaticName<ValueSymbol>,
    /// The type a quote's code returns, which the `EVAL` running it declares.
    pub(crate) returned: StaticName<TypeSymbol>,
}

pub(crate) static IMPLICIT: ImplicitNames = ImplicitNames {
    it: crate::static_name!(ValueSymbol, "it"),
    left: crate::static_name!(ValueSymbol, "left"),
    right: crate::static_name!(ValueSymbol, "right"),
    operands: crate::static_name!(ValueSymbol, "operands"),
    returned: crate::static_name!(TypeSymbol, "Returned"),
};

/// The shapes of a program's top-level statements and of every body nested in them.
pub(in crate::scope) fn program<'graph, X: Knotted>(
    brand: ProgramBrand<'graph>,
    statements: &[KExpression<'graph>],
    builtins: &Builtins<'_, X>,
    types: &Chain<'graph, 'graph, 'graph, '_>,
    symbols: &SymbolInterner,
    scratch: BumpAllocator<'_>,
) -> Result<&'graph Shapes<'graph>, ShapeError<'graph>> {
    // Every claim the program makes over an operator symbol is collected before the first draft, so
    // how a symbol chains never depends on where its declarations sit.
    let claims = groups::claims(brand, scratch, statements.iter(), None)?;
    let frame = resident(brand.writer(), GroupFrame::new(&[], None, claims));
    let mut builder = Builder::new(brand, scratch, builtins, types, symbols, claims, frame);
    let statements = statements
        .iter()
        .enumerate()
        .map(|(index, statement)| (statement, index + 1));
    let draft = builder.draft(
        ShapeKind::Program,
        Entry::PLAIN,
        Position::PARAMETER,
        statements,
    )?;
    builder.seal(draft, &[]);
    let writer = brand.writer();
    let bodies = collect(writer, builder.sealed.iter().copied());
    let parents = collect(writer, builder.parents.iter().copied());
    let origins = builder.sealed_origins();
    Ok(resident(
        writer,
        Shapes::laid(writer, scratch, bodies, parents, origins, None),
    ))
}

/// The shapes of code composed at run time, built alone: one code root drafted by a fresh builder,
/// so its segments number from zero with the root last, binding `parameters` — a callable's whose
/// untraced body the code is — which fill its holes and its `\` marks. Its claims chain to `claims`, the
/// program's, so an operator a program `GROUP` claims is refused here as it is in a written quote
/// that cannot see the group. Its `$` names and `$(…)` uses are captures at its entry, which the
/// code value binds. Nothing is refused: code that cannot be built keeps its error as the root's
/// refusal, for the `EVAL` that runs it.
pub(in crate::scope) fn code<'c, X: Knotted>(
    brand: ProgramBrand<'c>,
    (syntax, parameters): (&KExpression<'c>, &[BinderSymbol]),
    claims: &'c Claims<'c>,
    builtins: &Builtins<'_, X>,
    types: &Chain<'c, 'c, 'c, '_>,
    symbols: &SymbolInterner,
    scratch: BumpAllocator<'_>,
) -> &'c Shapes<'c> {
    let frame = resident(brand.writer(), GroupFrame::new(&[], None, claims));
    let mut builder = Builder::new(brand, scratch, builtins, types, symbols, claims, frame);
    let mut paired = BumpVec::with_capacity_in(parameters.len(), scratch);
    paired.extend(parameters.iter().map(|name| (*name, syntax.source)));
    let draft = match builder.code_draft(Position::PARAMETER, syntax, &paired) {
        Ok(mut draft) => {
            draft.code_type = builder.code_type(&draft, syntax);
            draft
        }
        Err(refusal) => builder.refused_root(syntax, refusal),
    };
    builder.seal(draft, &[]);
    let writer = brand.writer();
    let bodies = collect(writer, builder.sealed.iter().copied());
    let parents = collect(writer, builder.parents.iter().copied());
    let origins = builder.sealed_origins();
    resident(
        writer,
        Shapes::laid(writer, scratch, bodies, parents, origins, Some(*syntax)),
    )
}

/// The parameters a node declares before any of its parts is read: a signature's or an `EXPR`
/// head's names, a `FOR ALL` group's, and a parameterized union's family parameters. One walk,
/// shared by the statement walk and the definition walk.
fn declared_parameters(
    form: &BuiltinShape,
    node: &KExpression<'_>,
    into: &mut BumpVec<'_, BinderSymbol>,
) {
    let union = form.id == BuiltinShapeId::Union;
    for (role, part) in form.roles().zip(node.parts) {
        match role {
            Role::Signature | Role::Head => declare_parameters(&part.value, into),
            Role::Quantifiers => declare_quantifiers(&part.value, into),
            Role::Name if union => declare_family_parameters(&part.value, into),
            _ => {}
        }
    }
}

/// The guard a key of an arm set is written as, under `heads`: `_`, or a quote holding a label, a
/// type or a lone scalar literal. `None` for a nested quote, or a marked name as a label.
fn written_guard<'graph>(
    key: &'graph ExpressionPart<'graph>,
    heads: Heads,
) -> Option<Guard<'graph>> {
    if key.is_wildcard() {
        return Some(Guard::Default);
    }
    let body = quoted_body(key).expect("the static check admits only quotes");
    match (heads, body.parts) {
        (Heads::Labels, [label]) => match label.value {
            ExpressionPart::Type(name) => Some(Guard::Label(name.symbol())),
            ExpressionPart::Identifier(name) => Some(Guard::Label(name.symbol())),
            _ => None,
        },
        (Heads::Labels, _) => unreachable!("the slot type admits only a name"),
        (Heads::Types, [only]) => match &only.value {
            ExpressionPart::Literal(literal) => Some(Guard::Value(Scalar::of(literal))),
            ExpressionPart::QuotedExpression(_) => None,
            _ => Some(Guard::Type(key)),
        },
        (Heads::Types, _) => Some(Guard::Type(key)),
    }
}

/// The static check of a builtin node, before any part is walked: each part its role reads as
/// written — as a quote, as bare syntax or as a container of quotes — is written as the reading
/// says, and admits one of its slot's types by [`admits_part`], the one admission rule — a type
/// expression's type is the value it denotes, so only its spelling is checked. A binder name is a bare name, or a family
/// head `(<P>… -> <Name>)` for `UNION` and `NEWTYPE`. Code written where a quote or a container of
/// quotes is wanted is `Unquoted`, a quote where bare syntax is wanted `Malformed`, and a part
/// whose syntax fills no slot type `Inadmissible`. The readers after it assume a well-formed part.
fn written_as_read<'e>(
    form: &'static BuiltinShape,
    node: &KExpression<'_>,
    types: &Chain<'_, '_, '_, '_>,
) -> Result<(), ShapeError<'e>> {
    let declarator = matches!(
        form.id,
        BuiltinShapeId::Union | BuiltinShapeId::NewTypeDeclaration
    );
    let quoted = |part: &ExpressionPart<'_>| matches!(part, ExpressionPart::QuotedExpression(_));
    for (index, (element, part)) in form.elements.iter().zip(node.parts).enumerate() {
        let ShapeElement::Slot {
            role,
            types: slot_types,
        } = element
        else {
            continue;
        };
        let reading = role.reading();
        let at = part.span.map_or(node.source, |span| SourceRef {
            span,
            file: node.source.file,
        });
        let part = &part.value;
        let written = match reading {
            // A callable's body that is not written as a quote is evaluated, its type the walk's
            // to check.
            Reading::Code if !quoted(part) => continue,
            Reading::Quote | Reading::Code => quoted(part),
            Reading::Bare if *role == Role::Name => match part {
                ExpressionPart::Identifier(_) | ExpressionPart::Type(_) => true,
                ExpressionPart::Expression(_) => declarator && declared_type_name(part).is_some(),
                _ => false,
            },
            Reading::Bare => !quoted(part),
            Reading::Container => match part {
                ExpressionPart::ListLiteral(items) => {
                    (items.iter()).all(|item| item.as_part().is_some_and(quoted))
                }
                ExpressionPart::DictLiteral(pairs) => pairs
                    .iter()
                    .all(|(key, value)| (key.is_wildcard() || quoted(key)) && quoted(value)),
                _ => false,
            },
            Reading::Label | Reading::Evaluated => continue,
        };
        let code = part.code_kind().is_some()
            || matches!(
                part,
                ExpressionPart::ListLiteral(_) | ExpressionPart::DictLiteral(_)
            );
        let inadmissible = ShapeError::Inadmissible {
            form: form.id,
            index,
            slot: slot_types[0],
            at,
        };
        if !written {
            return Err(match reading {
                Reading::Quote | Reading::Code | Reading::Container if code => {
                    ShapeError::Unquoted {
                        form: form.id,
                        part: QuotedPart::of(*role),
                        at,
                    }
                }
                Reading::Quote | Reading::Code | Reading::Container => inadmissible,
                _ => ShapeError::Malformed { form: form.id, at },
            });
        }
        // A type expression is typed by the value it denotes, so only its spelling is checked here.
        let typed_by_code = *role != Role::TypeExpression;
        if typed_by_code
            && !slot_types
                .iter()
                .any(|slot| admits_part((*slot).into(), part, types))
        {
            return Err(inadmissible);
        }
    }
    // A union of one variant is that variant's type, so it is no union.
    if form.id == BuiltinShapeId::Union
        && let [.., definition] = node.parts
        && let ExpressionPart::DictLiteral([_]) = definition.value
        && let Some(BinderSymbol::Type(name)) = type_decl_binder_name(node)
    {
        return Err(ShapeError::LoneVariant {
            name,
            at: node.source,
        });
    }
    Ok(())
}

/// The type part a signature run pairs with the parameter `name`.
fn parameter_type<'graph>(
    run: &'graph KExpression<'graph>,
    name: BinderSymbol,
) -> Option<&'graph ExpressionPart<'graph>> {
    let mut index = 0;
    while index < run.parts.len() {
        match pair_label(run, index) {
            Some(label) if label.name() == Some(name) => return Some(&run.parts[index + 1].value),
            Some(_) => index += 2,
            None => index += 1,
        }
    }
    None
}

/// What a mark in a quote's code is written over: a name, or the keyworded use a group mark wraps.
#[derive(Clone, Copy)]
enum Marked<'graph> {
    Name(BinderSymbol),
    Use(&'graph KExpression<'graph>),
}

/// Every mark `node` holds outside the quote values nested in it, each beside where an error about
/// it points: what a code draft that could not be built would have met. A quote a builtin reads as
/// written is syntax of the code around it, so its marks are the code's, and so is every quote
/// part of a node holding a splice, which the splice may make a builtin's body. A group mark over
/// an operator run is left out: which uses the operator run becomes is the rewrite's, and the code
/// was not built.
fn code_marks<'graph>(
    node: &KExpression<'graph>,
    out: &mut BumpVec<'_, (Mark, Marked<'graph>, SourceRef)>,
) {
    let slots = node.written_slots();
    for (index, part) in node.parts.iter().enumerate() {
        let at = part.span.map_or(node.source, |span| SourceRef {
            span,
            file: node.source.file,
        });
        part_marks(&part.value, at, slots.at(index), out);
    }
}

/// [`code_marks`] for one part, located at `at`; `written` when a builtin reads it as written.
fn part_marks<'graph>(
    part: &ExpressionPart<'graph>,
    at: SourceRef,
    written: bool,
    out: &mut BumpVec<'_, (Mark, Marked<'graph>, SourceRef)>,
) {
    match part {
        ExpressionPart::MarkedName(mark, name) => out.push((*mark, Marked::Name(*name), at)),
        ExpressionPart::QuotedExpression(node) if written => code_marks(node, out),
        ExpressionPart::MarkedUse(mark, node) => {
            let keyed = node
                .parts
                .iter()
                .any(|part| matches!(part.value, ExpressionPart::Keyword(_)));
            if keyed && !chained(node) {
                out.push((*mark, Marked::Use(node), node.source));
            }
            code_marks(node, out)
        }
        // A filled use's mark names its fill, which nothing resolves where the code is written.
        ExpressionPart::Expression(node)
        | ExpressionPart::SigiledTypeExpr(node)
        | ExpressionPart::RecordType(node)
        | ExpressionPart::FilledUse(_, _, node) => code_marks(node, out),
        ExpressionPart::ListLiteral(items) => {
            for item in items.iter() {
                part_marks(item.part(), at, written, out);
            }
        }
        ExpressionPart::Template(template) => {
            for slot in template.slots.iter() {
                part_marks(slot.part(), at, written, out);
            }
        }
        ExpressionPart::DictLiteral(pairs) => {
            for (key, value) in pairs.iter() {
                part_marks(key, at, written, out);
                part_marks(value, at, written, out);
            }
        }
        ExpressionPart::RecordLiteral(fields) => {
            for (_, value) in fields.iter() {
                part_marks(value, at, written, out);
            }
        }
        // A splice's operand is read where the quote is written, as a `$` name is.
        ExpressionPart::Splice(name) => {
            out.push((Mark::DOLLAR, Marked::Name(BinderSymbol::Value(*name)), at))
        }
        ExpressionPart::QuotedExpression(_)
        | ExpressionPart::Identifier(_)
        | ExpressionPart::Type(_)
        | ExpressionPart::Keyword(_)
        | ExpressionPart::Literal(_) => {}
    }
}

/// What the next part the walk reaches may be beyond what any part may: set right before a call's
/// head is walked, and taken by the first part there that is not a one-part wrapper. The load's
/// walk decides where else a name bound to a quantified function may be read.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Admits {
    #[default]
    Nothing,
    /// A call's head: a quantified `FN` written there, or a name bound to one.
    Head,
}

/// The class a mention met in this context takes, before the context's own role applies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// A binding's right-hand side, before any context: a mention here is the root and eager.
    Root,
    /// Under constructor slots and at most one callable-body boundary.
    Deferred,
    /// Under any other context.
    Eager,
}

impl State {
    /// Entering a constructor slot: a list element, a dict value, a record field, a definition, a
    /// nominal construction's payload.
    fn constructor(self) -> State {
        match self {
            State::Root | State::Deferred => State::Deferred,
            State::Eager => State::Eager,
        }
    }

    fn class(self) -> MentionClass {
        match self {
            State::Deferred => MentionClass::Deferred,
            State::Root | State::Eager => MentionClass::Eager,
        }
    }
}

/// The reading end of a resolution: the level and statement a mention sits in, and its class.
#[derive(Clone, Copy)]
struct Reader {
    level: usize,
    statement: u32,
    class: MentionClass,
}

/// A group mark in force over the walk: the mark, the operator run the node it wraps tops, if it
/// tops one, whose every use the mark covers too, and for a filled use the keys it fills — a use
/// at any other key is unmarked. A `$(…)` or `\(…)` mark covers every key.
#[derive(Clone, Copy)]
struct Marking<'graph> {
    mark: Mark,
    run: Option<u32>,
    keys: Option<&'graph [KeySymbol]>,
}

/// Where [`Builder::listed`] lists a key's registrations from: the draft at `site` as a use at
/// `at` sees them, each resolved from the draft at `level` through `mark` for `reader`; a closed
/// listing holds the builtin overloads alone.
#[derive(Clone, Copy)]
struct Listing {
    level: usize,
    reader: Reader,
    site: usize,
    at: Position,
    mark: Option<Mark>,
    closed: bool,
}

/// Everything a nested body takes from the statement it is entered from: whether its last
/// statement is in tail position, for a `MATCH` arm the arm's facts, its parameters (each
/// beside where the node declaring it is written), a callable body's signature run, a `USING …
/// SCOPE` body's quantified names and surfaced heads, and the groups it holds.
#[derive(Clone, Copy)]
struct Entry<'e, 'graph> {
    tail: bool,
    arm: Option<Arm<'graph>>,
    /// An arm's: its `MATCH`'s scrutinee, which `it` is bound from.
    scrutinee: Option<&'graph ExpressionPart<'graph>>,
    parameters: &'e [(BinderSymbol, SourceRef)],
    signature: Option<&'graph KExpression<'graph>>,
    surfacing: Option<Surfacing<'e, 'graph>>,
    held: &'e [&'graph DeclaredGroup<'graph>],
    /// A `MODULE` or `GROUP` body's capture contract.
    over: Option<Over<'graph>>,
    /// The `FN`, `EXPR` or `OP` node a callable's body sits in.
    form: Option<&'graph KExpression<'graph>>,
    /// For a traced body, the level of the draft its quote is written in; see [`Draft::named`].
    named: Option<usize>,
}

/// A body slot's part as [`Builder::enter_body`] reads it: written syntax — a quote, or an in-place
/// body's group — a name traced to `code`, a quote written in the draft at level `written`, or
/// code the load cannot trace.
#[derive(Clone, Copy)]
enum Body<'graph> {
    Written(&'graph KExpression<'graph>),
    Traced {
        code: &'graph KExpression<'graph>,
        written: usize,
    },
    Untraced,
}

/// A `MODULE` or `GROUP` body's capture contract: its `OVER` list, `None` where it writes none
/// and so captures nothing from outside, beside where the list and the binder are written.
#[derive(Clone, Copy)]
struct Over<'graph> {
    listed: Option<&'graph [Listed<'graph>]>,
    at: SourceRef,
}

/// What a `USING … SCOPE` body takes from its operand beyond its parameters: each surfaced head
/// under each key it registers at.
#[derive(Clone, Copy)]
struct Surfacing<'e, 'graph> {
    heads: &'e [SurfacedKey<'graph>],
}

impl Entry<'_, '_> {
    /// A body that is no tail, no arm, binds nothing and holds no group: the program, a
    /// synthesized block.
    const PLAIN: Entry<'static, 'static> = Entry {
        tail: false,
        arm: None,
        scrutinee: None,
        parameters: &[],
        signature: None,
        surfacing: None,
        held: &[],
        over: None,
        form: None,
        named: None,
    };
}

/// The slots one statement binds: its name's first, then each registration's — at most three, a
/// combined `UNARY OP`'s name and two keys.
#[derive(Clone, Copy)]
struct Binders {
    slots: [Slot; 3],
    len: u8,
}

impl Binders {
    const NONE: Binders = Binders {
        slots: [Slot(0); 3],
        len: 0,
    };

    fn push(&mut self, slot: Slot) {
        self.slots[self.len as usize] = slot;
        self.len += 1;
    }

    fn iter(&self) -> impl ExactSizeIterator<Item = Slot> + '_ {
        self.slots[..self.len as usize].iter().copied()
    }

    /// The statement's first binder: its name's slot when it has one. Every binder of a statement
    /// is one component, so this one stands for all of them.
    fn first(&self) -> Option<Slot> {
        self.iter().next()
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// One registration a draft declares, before its slot is known.
#[derive(Clone, Copy)]
struct Registered<'graph> {
    symbol: RegistrationSymbol,
    at: Position,
    key: KeySymbol,
    elements: &'graph [KeyElement],
    classes: &'graph [u16],
    which: Which,
    surfaced: Option<&'graph [SurfacedHead<'graph>]>,
}

/// A ranking some statement gives a key, as a statement or a use at the same key sees it.
#[derive(Clone, Copy)]
enum Seen<'a, 'graph> {
    Declaration(&'a Ranking<'graph>),
    Registration(&'a Registered<'graph>),
}

impl<'graph> Seen<'_, 'graph> {
    fn classes(self) -> &'graph [u16] {
        match self {
            Seen::Declaration(ranking) => ranking.classes,
            Seen::Registration(registered) => registered.classes,
        }
    }
}

/// Whether an unmarked name read in a draft stops there, its keyed entries so far, and the position
/// a statement of it reads at.
type Own<'a, 'graph, 'x> = (bool, &'a KeyEntries<'graph, 'x>, Position);

/// A body's keyed entries so far.
struct KeyEntries<'graph, 'x> {
    /// Each registration.
    registered: ByKey<'x, Registered<'graph>>,
    /// Each ranking a bucket declaration gives.
    rankings: ByKey<'x, Ranking<'graph>>,
}

/// Entries in statement order, each chained to the entry of its key before it.
struct ByKey<'x, T> {
    entries: BumpVec<'x, (T, Option<u32>)>,
    /// The latest entry of each key.
    latest: BumpBackedMap<'x, KeySymbol, u32>,
}

impl<'x, T> ByKey<'x, T> {
    fn new(scratch: BumpAllocator<'x>) -> Self {
        ByKey {
            entries: BumpVec::new_in(scratch),
            latest: bump_table(scratch),
        }
    }

    fn push(&mut self, key: KeySymbol, entry: T) {
        let earlier = self.latest.insert(key, self.entries.len() as u32);
        self.entries.push((entry, earlier));
    }

    /// Every entry, in statement order.
    fn iter(&self) -> impl ExactSizeIterator<Item = &T> {
        self.entries.iter().map(|(entry, _)| entry)
    }

    /// The entries of `key`, the latest first.
    fn of(&self, key: KeySymbol) -> impl Iterator<Item = &T> {
        let at = |index: u32| &self.entries[index as usize];
        std::iter::successors(
            self.latest.get(&key).map(|index| at(*index)),
            move |(_, earlier)| earlier.map(at),
        )
        .inspect(|_| looked_up(1))
        .map(|(entry, _)| entry)
    }
}

/// How many slots `key` holds.
fn slots(key: &[KeyElement]) -> usize {
    key.iter()
        .filter(|element| matches!(element, KeyElement::Slot))
        .count()
}

/// Whether `classes` rank their slots in written order, as every builtin overload's do.
fn written_order(classes: &[u16]) -> bool {
    classes
        .iter()
        .enumerate()
        .all(|(index, class)| *class as usize == index)
}

/// Whether a definition's head writes a rank anywhere, which only a bucket declaration may.
fn ranked_head(node: &KExpression<'_>) -> bool {
    head_run(node).is_some_and(|run| {
        run.parts
            .iter()
            .any(|part| matches!(slot_label(&part.value), Some(SlotLabel::Ranked(_))))
    })
}

/// One body under construction, in scratch.
struct Draft<'graph, 'x> {
    kind: ShapeKind,
    entered_at: Position,
    /// The statement of the enclosing draft this body sits in.
    parent_statement: u32,
    statements: u32,
    values: BumpVec<'x, (ValueSymbol, Position)>,
    types: BumpVec<'x, (TypeSymbol, Position)>,
    registrations: BumpVec<'x, (RegistrationSymbol, Position)>,
    /// Its registrations and bucket declarations.
    entries: KeyEntries<'graph, 'x>,
    /// The slots each statement binds.
    statement_binders: BumpVec<'x, Binders>,
    /// Each keyworded use's candidates, by the use's node site.
    candidates: BumpVec<'x, (Site, CandidateList<'graph>)>,
    /// This body's statement spines, **rewritten**, copied into scratch so the surfaced-name reader
    /// can reach a binder's own statement. Each spine's parts run stays where it is in program
    /// storage.
    nodes: BumpVec<'x, KExpression<'graph>>,
    /// The same statements in program storage, and each part and node they hold by site: what
    /// every site this draft records indexes.
    body: &'graph [KExpression<'graph>],
    sites: Sites<'graph>,
    /// The group frame this body was built under, and the groups it holds itself.
    frame: &'graph GroupFrame<'graph>,
    held: &'graph [&'graph DeclaredGroup<'graph>],
    mentions: BumpVec<'x, DraftMention>,
    captures: BumpVec<'x, CaptureSpec>,
    /// `(binder, bound, class)`: the binder's statement reads the bound slot.
    edges: BumpVec<'x, (Slot, Slot, MentionClass)>,
    /// `(statement, bound)`: the statement reads the bound slot, whether or not it binds — what a
    /// unit waits on.
    reads: BumpVec<'x, (u32, Slot)>,
    /// The body's units in the order they are performed, once the components pass has run.
    units: BumpVec<'x, Unit>,
    /// The unit binding each slot and running each statement, once the units pass has run.
    unit_of_slot: BumpVec<'x, UnitIndex>,
    unit_of_statement: BumpVec<'x, UnitIndex>,
    /// Finished nested drafts, waiting on this draft's components to settle their captures, in
    /// program order, which numbers their segments alike at every load.
    children: BumpVec<'x, (Site, Draft<'graph, 'x>)>,
    /// How many drafts are nested in this one, at any depth: the segments they take before it
    /// seals. Counted as each finished child is adopted.
    descendants: u32,
    /// Each slot's binder as far as the walk has found it, by slot.
    binders: BumpVec<'x, DraftBinder<'graph>>,
    /// Each type expression the load pass types on its own, as met.
    type_expressions: BumpVec<'x, Recorded<'graph>>,
    /// Each part holding a path a type spells, as met, beside its statement.
    path_spellings: BumpVec<'x, (&'graph ExpressionPart<'graph>, u32)>,
    component_of: BumpVec<'x, ComponentIndex>,
    /// Every component's members, one run after another, each run sorted.
    members: BumpVec<'x, Slot>,
    /// Each component's run in `members`, whether every mention between its members is deferred,
    /// and whether it is cyclic.
    components: BumpVec<'x, DraftComponent>,
    /// A callable body's signature run, which an `EVAL` of one of its parameters reads that
    /// parameter's type off.
    signature: Option<&'graph KExpression<'graph>>,
    /// For a traced body — one written as a name the load traces to a quote — the level on the
    /// chain of the draft where that quote is written: a `$` name in the body resolves there, an
    /// unmarked one stops at the body, and a `\` one resolves outward from the body.
    named: Option<usize>,
    /// Each `EVAL` of a parameter needing names, by its operand's site, beside what it offers.
    offers: BumpVec<'x, (Site, &'graph [(BinderSymbol, Offer<'graph>)])>,
    /// A code draft's keyworded holes some use selects from alone.
    required: BumpVec<'x, KeySymbol>,
    /// A code draft's carried type, and why its code cannot be built; see [`BodyShape::code_type`].
    code_type: KType,
    refusal: Option<&'graph ShapeError<'graph>>,
    /// Whether a code draft composes its code where it is born; see [`BodyShape::composing`].
    composing: bool,
    /// Whether this is a callable's untraced body; see [`BodyShape::deferred`].
    deferred: bool,
    /// Whether this body's last statement is in tail position.
    tail: bool,
    /// Whether this is a `USING … SCOPE` body, whose operand's registrations the builder does not
    /// read: a use under one may select one, so none is refused for want of a candidate.
    surfaced: bool,
    /// What this body is to the `MATCH` holding it, when it is an arm.
    arm: Option<Arm<'graph>>,
    /// An arm's: its `MATCH`'s scrutinee, and whether `it` is a value its body received, as that
    /// scrutinee is to the body holding the `MATCH` — read at that body's seal, once its components
    /// are known.
    scrutinee: Option<&'graph ExpressionPart<'graph>>,
    it_received: bool,
    /// The statement being walked when a nested draft was entered, and the class that path takes
    /// at this level.
    current: (u32, MentionClass),
    /// A `MODULE` or `GROUP` body's capture contract.
    over: Option<Over<'graph>>,
    /// The `FN`, `EXPR` or `OP` node a callable's body sits in.
    form: Option<&'graph KExpression<'graph>>,
    /// The top-level bindings its `OVER` list names.
    listed_top: BumpVec<'x, TopLevel>,
    /// The first outer name it reads that its `OVER` list leaves out.
    unlisted: Option<BinderSymbol>,
    /// The body's code digest, once it is built.
    code: ContentDigest,
    /// Each top-level binding its code names, nested bodies' included, sorted.
    named_top: BumpVec<'x, TopLevel>,
    /// Each capture's top-level slot, where it reads one.
    top_captures: BumpVec<'x, Option<Slot>>,
}

/// A mention as the walk records it: where it lands by the draft's level on the chain, since no
/// segment is known before the seal, and the statement it is read in at the level it lands at.
#[derive(Clone, Copy)]
struct DraftMention {
    site: Site,
    name: BinderSymbol,
    at: Position,
    class: MentionClass,
    coordinate: Coordinate,
    /// Where it lands, by the level on the chain of the draft holding the binder or the capture.
    landing: Lands<usize>,
    /// Where it reads a binder: the statement of the landing level's draft it sits in, and whether
    /// a callable lies between that draft and the mention's own.
    read: Option<(u32, bool)>,
    /// Whether it lands on its own chain: no quote's code lies between.
    rooted: bool,
    /// Whether it is a call's head.
    head: bool,
}

/// What [`Builder::seal`] reads of a draft around the one it seals: its segment, decided before its
/// nested drafts seal, and what decides whether a read of it is a fellow's.
#[derive(Clone, Copy)]
struct Sealing<'a> {
    segment: Segment,
    component_of: &'a [ComponentIndex],
    statement_binders: &'a [Binders],
}

impl Sealing<'_> {
    /// Whether statement `statement`'s binder shares a component with `slot`.
    fn fellows(&self, statement: u32, slot: Slot) -> bool {
        self.statement_binders[statement as usize]
            .first()
            .is_some_and(|binder| {
                self.component_of[binder.index()] == self.component_of[slot.index()]
            })
    }
}

/// A type expression a draft records: see [`TypeExpression`].
#[derive(Clone, Copy)]
struct Recorded<'graph> {
    part: &'graph ExpressionPart<'graph>,
    statement: u32,
    guard: Option<(Site, u32)>,
    clause: bool,
}

/// What the builder has found about one slot's binder so far; [`seal`](Builder::seal) freezes
/// it into the shape's [`Binder`].
#[derive(Clone, Copy, Default)]
struct DraftBinder<'graph> {
    /// The site of the body the binder's right-hand side births.
    birth: Option<Site>,
    rhs: Option<&'graph ExpressionPart<'graph>>,
    annotation: Option<&'graph ExpressionPart<'graph>>,
    /// A type binder's whole declaration node, in program storage.
    declaration: Option<&'graph KExpression<'graph>>,
}

/// A component under construction: its run in [`Draft::members`].
#[derive(Clone, Copy)]
struct DraftComponent {
    start: u32,
    len: u32,
    deferred_only: bool,
    cyclic: bool,
}

impl DraftComponent {
    /// This component's run within every component's `members`.
    fn run(self, members: &[Slot]) -> &[Slot] {
        let start = self.start as usize;
        &members[start..start + self.len as usize]
    }
}

impl Draft<'_, '_> {
    /// Whether a name read inside this draft stops here, found or not: at a program, at a quote's
    /// code, and at a traced body unless the read is a `\(…)` use `through` it.
    fn closes(&self, through: bool) -> bool {
        matches!(self.kind, ShapeKind::Program | ShapeKind::Code)
            || (self.named.is_some() && !through)
    }

    /// Take the finished draft `child`, nested at `site`, counting it and its descendants.
    fn adopt(&mut self, site: Site, child: Self) {
        self.descendants += 1 + child.descendants;
        self.children.push((site, child));
    }

    fn members_of(&self, component: ComponentIndex) -> &[Slot] {
        self.components[component.index()].run(&self.members)
    }

    fn end(&self) -> Position {
        Position(self.statements + 1)
    }

    /// Whether `slot` is in the type channel, read through the one owner of the index split.
    fn is_type_slot(&self, slot: Slot) -> bool {
        matches!(self.channels().name(slot.index()), BinderSymbol::Type(_))
    }

    /// The declared names, once the binders pass has sorted them.
    fn channels(&self) -> Channels<'_, Position> {
        Channels::new(&self.values, &self.types, &self.registrations)
    }

    /// Where the path into the nested draft being walked reads at this level.
    fn boundary(&self) -> Position {
        match self.current.1 {
            MentionClass::Deferred => self.end(),
            MentionClass::Eager => Position::statement(self.current.0 as usize),
        }
    }
}

struct Builder<'graph, 'x, 'e> {
    brand: ProgramBrand<'graph>,
    scratch: BumpAllocator<'x>,
    builtins: &'e dyn BuiltinNames,
    /// The program's type registry, which the static check admits written parts through and a
    /// quote's carried type is interned in.
    types: &'e Types<'graph, 'e>,
    /// The program's interner, which records the spelling of each key a quote's code leaves open,
    /// so its carried type renders the key as written.
    symbols: &'e SymbolInterner,
    /// Every claim the code being built makes over an operator symbol, collected once up front.
    claims: &'graph Claims<'graph>,
    /// The frame of the draft being built: which groups an operator run written there sees.
    frame: &'graph GroupFrame<'graph>,
    /// Every node the operator-run rewrite built, by its parts address: a block the mention pass
    /// enters as a block rather than walking it as a call, and each use a group mark over its
    /// operator run covers.
    built: BumpBackedMap<'x, usize, Built>,
    /// Every node the operator-run rewrite built, by its parts address, beside the written node it
    /// came from: what [`Shapes::origin`] answers once the load seals.
    origins: BumpBackedMap<'x, usize, Origin<'graph>>,
    /// The operator run being chained, which every node built from here on is built for.
    run_node: Option<KExpression<'graph>>,
    /// How many operator runs the rewrite has chained, which numbers each run.
    runs: u32,
    /// The group mark over the node being walked, if any.
    marking: Option<Marking<'graph>>,
    chain: BumpVec<'x, Draft<'graph, 'x>>,
    /// Type parameters of the forms enclosing the current walk path: never mentions.
    skip: BumpVec<'x, TypeSymbol>,
    /// Where the current draft's own entries in `skip` start; a nested body declares its enclosing
    /// form's type parameters as parameters and reads them as mentions.
    skip_floor: usize,
    /// Value parameters of the heads enclosing the current walk path: a head read of one,
    /// `elem.Carrier` or `TYPE OF elem`, is no mention ([`read_head_reads`]).
    skip_values: BumpVec<'x, ValueSymbol>,
    /// Where the current draft's own entries in `skip_values` start, as `skip_floor` for `skip`.
    skip_values_floor: usize,
    /// How many type expressions the walk is inside: a keyworded node there is a type the
    /// elaborator reads, not a use dispatch selects for.
    in_type: u32,
    /// What the next part may be; see [`Admits`].
    admits: Admits,
    /// The segment index the next sealed shape takes, so every shape one load builds has its own.
    next_segment: Cell<u32>,
    /// Each shape sealed so far, at its segment.
    sealed: BumpVec<'x, &'graph BodyShape<'graph>>,
    /// Each sealed shape's encloser and statement there, at its segment, once the encloser seals.
    parents: BumpVec<'x, Option<(Segment, u32)>>,
}

impl<'graph, 'x, 'e> Builder<'graph, 'x, 'e> {
    fn new(
        brand: ProgramBrand<'graph>,
        scratch: BumpAllocator<'x>,
        builtins: &'e dyn BuiltinNames,
        types: &'e Chain<'graph, 'graph, 'graph, '_>,
        symbols: &'e SymbolInterner,
        claims: &'graph Claims<'graph>,
        frame: &'graph GroupFrame<'graph>,
    ) -> Self {
        Builder {
            brand,
            scratch,
            builtins,
            types,
            symbols,
            claims,
            frame,
            built: bump_table(scratch),
            origins: bump_table(scratch),
            run_node: None,
            runs: 0,
            marking: None,
            chain: BumpVec::new_in(scratch),
            skip: BumpVec::new_in(scratch),
            skip_floor: 0,
            skip_values: BumpVec::new_in(scratch),
            skip_values_floor: 0,
            in_type: 0,
            admits: Admits::Nothing,
            next_segment: Cell::new(0),
            sealed: BumpVec::new_in(scratch),
            parents: BumpVec::new_in(scratch),
        }
    }

    /// Build one body: its binders, its mentions (and every nested body, depth first), and its
    /// components. The draft comes back unsealed, since whether a capture is a knot edge is
    /// settled by the enclosing draft's components.
    fn draft<'n>(
        &mut self,
        kind: ShapeKind,
        entry: Entry<'_, 'graph>,
        entered_at: Position,
        statements: impl Iterator<Item = (&'n KExpression<'graph>, usize)>,
    ) -> Result<Draft<'graph, 'x>, ShapeError<'graph>>
    where
        'graph: 'n,
    {
        // A body holding a group is built under a frame of its own, which every operator run inside
        // it — and every body nested in it — chains against.
        let writer = self.brand.writer();
        let held: &'graph [&'graph DeclaredGroup<'graph>] =
            collect(writer, entry.held.iter().copied());
        if !held.is_empty() {
            self.frame = resident(writer, GroupFrame::new(held, Some(self.frame), self.claims));
        }
        self.body(kind, entry, held, entered_at, statements)
    }

    /// [`draft`](Self::draft) with this body's frame already standing: rewrite each statement's
    /// operator runs, lay out the binders over the rewritten statements, walk them, and condense.
    fn body<'n>(
        &mut self,
        kind: ShapeKind,
        entry: Entry<'_, 'graph>,
        held: &'graph [&'graph DeclaredGroup<'graph>],
        entered_at: Position,
        statements: impl Iterator<Item = (&'n KExpression<'graph>, usize)>,
    ) -> Result<Draft<'graph, 'x>, ShapeError<'graph>>
    where
        'graph: 'n,
    {
        let writer = self.brand.writer();
        let mut nodes: BumpVec<'x, &'n KExpression<'graph>> = BumpVec::new_in(self.scratch);
        nodes.extend(statements.map(|(node, _)| node));
        for index in 0..nodes.len() {
            if let Some(rewritten) = self.rewrite_statement(nodes[index])? {
                nodes[index] = resident(writer, rewritten);
            }
        }
        let parent_statement = self
            .chain
            .last()
            .map_or(u32::MAX, |parent| parent.current.0);
        let heads = entry.surfacing.map_or(&[][..], |surfacing| surfacing.heads);
        let mut draft = self.binders(
            kind,
            entry.named,
            entered_at,
            parent_statement,
            (entry.parameters, heads),
            &nodes,
        )?;
        draft.signature = entry.signature;
        draft.frame = self.frame;
        draft.held = held;
        draft.tail = entry.tail;
        draft.arm = entry.arm;
        draft.scrutinee = entry.scrutinee;
        draft.surfaced = entry.surfacing.is_some();
        draft.over = entry.over;
        draft.form = entry.form;
        draft.nodes.extend(nodes.iter().map(|node| **node));
        draft.body = collect(writer, nodes.iter().map(|node| **node));
        draft.sites = self.sites_of(draft.body);
        self.chain.push(draft);
        let level = self.chain.len() - 1;
        for (statement, node) in nodes.iter().enumerate() {
            if let Err(error) = self.walk_node(level, statement as u32, node, State::Root) {
                self.chain.pop();
                return Err(error);
            }
        }
        if let Err(error) = self.contract(level) {
            self.chain.pop();
            return Err(error);
        }
        self.digest_draft(level, self.chain[level].body);
        let mut draft = self.chain.pop().expect("this draft was pushed above");
        self.components(&mut draft)?;
        self.units(&mut draft);
        Ok(draft)
    }

    /// The binders pass: every parameter at `0` and every statement's name at its position, a
    /// repeated name and a builtin's name refused in that order; then each surfaced head's
    /// registration and each statement's registrations and bucket declarations, each ranked and
    /// checked against every ranking of its key it sees. Each parameter comes paired with where the
    /// node declaring it is written, which an error about it points at.
    fn binders(
        &self,
        kind: ShapeKind,
        named: Option<usize>,
        entered_at: Position,
        parent_statement: u32,
        (parameters, heads): (&[(BinderSymbol, SourceRef)], &[SurfacedKey<'graph>]),
        nodes: &[&KExpression<'graph>],
    ) -> Result<Draft<'graph, 'x>, ShapeError<'graph>> {
        let scratch = self.scratch;
        let declared = parameters
            .iter()
            .map(|(name, source)| (Some(*name), Position::PARAMETER, *source))
            .chain(nodes.iter().enumerate().map(|(index, node)| {
                let name = node.statement_binder_plan().and_then(|plan| plan.name);
                (name, Position::statement(index), node.source)
            }));
        let mut seen: BumpBackedMap<BinderSymbol, SourceRef> = bump_table(scratch);
        let mut values = BumpVec::new_in(scratch);
        let mut types = BumpVec::new_in(scratch);
        for (name, position, source) in declared {
            let Some(name) = name else { continue };
            if let Some(first) = seen.insert(name, source) {
                return Err(ShapeError::Rebind {
                    name,
                    first,
                    second: source,
                });
            }
            if self.builtins.lookup(name).is_some() {
                return Err(ShapeError::ShadowsBuiltin { name, at: source });
            }
            match name {
                BinderSymbol::Value(name) => values.push((name, position)),
                BinderSymbol::Type(name) => types.push((name, position)),
                BinderSymbol::Registration(_) | BinderSymbol::Key(_) => {
                    unreachable!("a plan's name is a written name")
                }
            }
        }
        values.sort_unstable_by_key(|(name, _)| *name);
        types.sort_unstable_by_key(|(name, _)| *name);
        let closes = matches!(kind, ShapeKind::Program | ShapeKind::Code) || named.is_some();
        let entries = self.keyed(closes, heads, nodes)?;
        let mut registrations = BumpVec::with_capacity_in(entries.registered.iter().len(), scratch);
        registrations.extend(
            entries
                .registered
                .iter()
                .map(|entry| (entry.symbol, entry.at)),
        );
        registrations.sort_unstable_by_key(|(symbol, _)| *symbol);
        let mut statement_binders = BumpVec::with_capacity_in(nodes.len(), scratch);
        statement_binders.resize(nodes.len(), Binders::NONE);
        let positions = values
            .iter()
            .map(|(_, position)| *position)
            .chain(types.iter().map(|(_, position)| *position))
            .chain(registrations.iter().map(|(_, position)| *position));
        for (slot, position) in positions.enumerate() {
            // A parameter writes at `0` and binds no statement.
            if let Some(statement) = position.0.checked_sub(1) {
                statement_binders[statement as usize].push(Slot(slot as u32));
            }
        }
        let slots = values.len() + types.len() + registrations.len();
        let mut draft_binders = BumpVec::with_capacity_in(slots, scratch);
        draft_binders.resize(slots, DraftBinder::default());
        // Every binder a statement writes carries the statement's annotation, a registration's too.
        // Its first binder carries its right-hand side, recorded here so a body naming the binder
        // traces it wherever the two are written.
        for (statement, node) in nodes.iter().enumerate() {
            if let Some(annotation) = annotation_of(node) {
                for binder in statement_binders[statement].iter() {
                    draft_binders[binder.index()].annotation = Some(annotation);
                }
            }
            if let Some(binder) = statement_binders[statement].first() {
                draft_binders[binder.index()].rhs = rhs_of(node);
            }
        }
        Ok(Draft {
            kind,
            entered_at,
            parent_statement,
            statements: nodes.len() as u32,
            values,
            types,
            registrations,
            entries,
            statement_binders,
            candidates: BumpVec::new_in(scratch),
            mentions: BumpVec::new_in(scratch),
            captures: BumpVec::new_in(scratch),
            edges: BumpVec::new_in(scratch),
            reads: BumpVec::new_in(scratch),
            units: BumpVec::new_in(scratch),
            unit_of_slot: BumpVec::new_in(scratch),
            unit_of_statement: BumpVec::new_in(scratch),
            children: BumpVec::new_in(scratch),
            descendants: 0,
            binders: draft_binders,
            type_expressions: BumpVec::new_in(scratch),
            path_spellings: BumpVec::new_in(scratch),
            nodes: BumpVec::new_in(scratch),
            form: None,
            body: &[],
            sites: Sites::EMPTY,
            frame: self.frame,
            held: &[],
            component_of: BumpVec::new_in(scratch),
            members: BumpVec::new_in(scratch),
            components: BumpVec::new_in(scratch),
            signature: None,
            named,
            offers: BumpVec::new_in(scratch),
            required: BumpVec::new_in(scratch),
            code_type: KType::ANY_CODE,
            refusal: None,
            composing: false,
            deferred: false,
            tail: false,
            surfaced: false,
            arm: None,
            scrutinee: None,
            it_received: false,
            current: (0, MentionClass::Eager),
            over: None,
            listed_top: BumpVec::new_in(scratch),
            unlisted: None,
            code: ContentDigest::NONE,
            named_top: BumpVec::new_in(scratch),
            top_captures: BumpVec::new_in(scratch),
        })
    }

    /// The keyed half of the binders pass: each surfaced head's registration, a parameter ranked as
    /// its head writes, then statement by statement each definition's registration under each of
    /// its keys, ranked by its chaining when it is an operator and otherwise by the declaration it
    /// sees, and each bucket declaration's ranking. Each is refused when it sees another ranking of
    /// its key, or a builtin overload there, that differs from its own.
    fn keyed(
        &self,
        closes: bool,
        heads: &[SurfacedKey<'graph>],
        nodes: &[&KExpression<'graph>],
    ) -> Result<KeyEntries<'graph, 'x>, ShapeError<'graph>> {
        let depth = self.chain.len() as u32;
        let mut entries = KeyEntries {
            registered: ByKey::new(self.scratch),
            rankings: ByKey::new(self.scratch),
        };
        // A surfaced key writes where a parameter does, under an index no statement takes: one
        // registration per key, over every head the operand declares there.
        let mut head_keys: BumpVec<'x, KeySymbol> =
            BumpVec::with_capacity_in(heads.len(), self.scratch);
        head_keys.extend(
            heads
                .iter()
                .map(|entry| KeyElement::key(entry.elements.iter().copied())),
        );
        let mut keys: BumpVec<'x, KeySymbol> = BumpVec::new_in(self.scratch);
        for key in head_keys.iter().copied() {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        for (index, key) in keys.iter().copied().enumerate() {
            let at = Position::PARAMETER;
            let at_key = || {
                heads
                    .iter()
                    .zip(head_keys.iter())
                    .filter(move |(_, head_key)| **head_key == key)
                    .map(|(entry, _)| entry)
            };
            let mut others = at_key();
            let first = *others.next().expect("a key has a head");
            let source = first.head.source();
            self.open_key(first.elements, source)?;
            let own = (closes, &entries, at);
            let classes = self.surfaced_classes(own, key, first);
            if others.any(|entry| self.surfaced_classes(own, key, *entry) != classes) {
                return Err(ShapeError::RankingDisagrees {
                    key: first.elements,
                    at: source,
                });
            }
            self.agrees(own, key, first.elements, classes, source)?;
            let surfaced = at_key().map(|entry| entry.head);
            let surfaced = {
                let mut staged = BumpVec::new_in(self.scratch);
                staged.extend(surfaced);
                collect(self.brand.writer(), staged.iter().copied())
            };
            let registered = Registered {
                symbol: RegistrationSymbol::of(key, depth, (nodes.len() + index) as u32, 0),
                at,
                key,
                elements: first.elements,
                classes,
                which: first.which,
                surfaced: Some(surfaced),
            };
            entries.registered.push(key, registered);
        }
        for (index, node) in nodes.iter().enumerate() {
            let spine = node.statement_spine();
            let at = Position::statement(index);
            let source = node.source;
            let form = spine.cache().builtin_shape();
            if form.is_some_and(|form| form.id == BuiltinShapeId::BucketDeclaration) {
                let ranking = self.declared(spine, at)?;
                let own = (closes, &entries, at);
                self.agrees(own, ranking.key, ranking.elements, ranking.classes, source)?;
                entries.rankings.push(ranking.key, ranking);
                continue;
            }
            let Some(buckets) = spine.binder_plan().and_then(|plan| plan.buckets) else {
                continue;
            };
            let operator = form
                .and_then(|form| form.binder)
                .is_some_and(|binder| binder.surface == BinderSurface::OperatorDef);
            if !operator && ranked_head(spine) {
                return Err(ShapeError::RankedDefinition { at: source });
            }
            for (which, elements) in buckets.iter().enumerate() {
                self.open_key(elements, source)?;
                let key = KeyElement::key(elements.iter().copied());
                let own = (closes, &entries, at);
                let classes = if operator {
                    self.operator_classes(elements)
                } else {
                    self.adopted(own, key, slots(elements))
                };
                self.agrees(own, key, elements, classes, source)?;
                let registered = Registered {
                    symbol: RegistrationSymbol::of(key, depth, index as u32, which as u8),
                    at,
                    key,
                    elements,
                    classes,
                    which: Which::of(buckets.count(), which),
                    surfaced: None,
                };
                entries.registered.push(key, registered);
            }
        }
        Ok(entries)
    }

    /// The ranking a bucket declaration at `at` gives its key: keywords, and an integer or `_` per
    /// slot. A name or a type in its head is `Malformed`.
    fn declared(
        &self,
        node: &KExpression<'graph>,
        at: Position,
    ) -> Result<Ranking<'graph>, ShapeError<'graph>> {
        let malformed = ShapeError::Malformed {
            form: BuiltinShapeId::BucketDeclaration,
            at: node.source,
        };
        let run = head_run(node).ok_or(malformed)?;
        let mut written = BumpVec::with_capacity_in(run.parts.len(), self.scratch);
        for part in run.parts {
            written.push(declared_element(&part.value).ok_or(malformed)?);
        }
        let writer = self.brand.writer();
        let elements = collect(writer, written.iter().map(|element| element.key()));
        self.open_key(elements, node.source)?;
        let mut raw = BumpVec::with_capacity_in(written.len(), self.scratch);
        raw.extend(written.iter().filter_map(|element| match element {
            DeclaredElement::Slot(rank) => Some(*rank),
            DeclaredElement::Keyword(_) => None,
        }));
        let classes = dense_classes(self.scratch, &raw);
        Ok(Ranking {
            key: KeyElement::key(elements.iter().copied()),
            elements,
            at,
            classes: collect(writer, classes.iter().copied()),
        })
    }

    /// Refuse a key a definition or declaration may not name: one spelling no keyword, and one a
    /// builtin expression shape closes.
    fn open_key(
        &self,
        elements: &'graph [KeyElement],
        at: SourceRef,
    ) -> Result<(), ShapeError<'graph>> {
        if !elements
            .iter()
            .any(|element| matches!(element, KeyElement::Keyword(_)))
        {
            return Err(ShapeError::NoKeyword { at });
        }
        if builtin_shape_for(elements.iter().copied()).is_some() {
            return Err(ShapeError::ClosedBucket { key: elements, at });
        }
        Ok(())
    }

    /// An operator registration's ranking, from how a run of its symbol chains: a fold-right
    /// operand first on the right, every other binary one left to right, and a unary key's one slot.
    fn operator_classes(&self, elements: &[KeyElement]) -> &'graph [u16] {
        let classes: &[u16] = match elements {
            [
                KeyElement::Slot,
                KeyElement::Keyword(symbol),
                KeyElement::Slot,
            ] => match self.frame.mode(*symbol) {
                Some(ReductionMode::FoldRight) => &[1, 0],
                _ => &[0, 1],
            },
            _ => &[0],
        };
        collect(self.brand.writer(), classes.iter().copied())
    }

    /// The ranking a surfaced head gives `key`: a signature's head the ranking its run writes, an
    /// operator its chaining, and a body's definition the ranking a definition at the block would
    /// adopt.
    fn surfaced_classes(
        &self,
        own: Own<'_, 'graph, 'x>,
        key: KeySymbol,
        entry: SurfacedKey<'graph>,
    ) -> &'graph [u16] {
        match entry.head {
            SurfacedHead::Signature { head, .. } => match head_run(head) {
                Some(run) => self.head_classes(run),
                None => self.operator_classes(entry.elements),
            },
            SurfacedHead::Body { .. } if entry.operator => self.operator_classes(entry.elements),
            SurfacedHead::Body { .. } => self.adopted(own, key, slots(entry.elements)),
        }
    }

    /// The ranking a signature member's head `run` writes: an integer per slot, or written order
    /// where it writes none.
    fn head_classes(&self, run: &KExpression<'graph>) -> &'graph [u16] {
        let parts = run.parts;
        let mut raw = BumpVec::with_capacity_in(parts.len() / 2, self.scratch);
        let mut index = 0;
        while index < parts.len() {
            if let Some(label) = slot_label(&parts[index].value)
                && next_is_type_slot(parts, index + 1)
            {
                raw.push(label.rank());
                index += 2;
                continue;
            }
            index += 1;
        }
        collect(
            self.brand.writer(),
            dense_classes(self.scratch, &raw).iter().copied(),
        )
    }

    /// A definition's ranking: the classes of the nearest bucket declaration of `key` it sees, or
    /// written order over its `slots`.
    fn adopted(&self, own: Own<'_, 'graph, 'x>, key: KeySymbol, slots: usize) -> &'graph [u16] {
        let declared = self.visible(own, self.chain.len(), false, key, |seen| match seen {
            Seen::Declaration(ranking) => Some(ranking.classes),
            Seen::Registration(_) => None,
        });
        declared
            .unwrap_or_else(|| collect(self.brand.writer(), (0..slots).map(|class| class as u16)))
    }

    /// Refuse `classes` for `key` where it meets another ranking of the key: a builtin overload's,
    /// which is written order, or one a statement it sees gives.
    fn agrees(
        &self,
        own: Own<'_, 'graph, 'x>,
        key: KeySymbol,
        elements: &'graph [KeyElement],
        classes: &[u16],
        at: SourceRef,
    ) -> Result<(), ShapeError<'graph>> {
        let disagrees = ShapeError::RankingDisagrees { key: elements, at };
        if !self.builtins.overloads(key).is_empty() && !written_order(classes) {
            return Err(disagrees);
        }
        let differs = self.visible(own, self.chain.len(), false, key, |seen| {
            (seen.classes() != classes).then_some(())
        });
        match differs {
            Some(()) => Err(disagrees),
            None => Ok(()),
        }
    }

    /// Visit each ranking of `key` a statement at `own`'s position sees, innermost first and the
    /// latest first within a body: `own`'s entries so far, then the drafts below `from` on the
    /// chain as a name read there reaches them, stopping past a draft that
    /// [closes](Draft::closes) — a `\(…)` use `through` a traced body. The walk ends at the first
    /// `Some` `visit` returns.
    fn visible<'a, R>(
        &'a self,
        (closes, entries, at): Own<'a, 'graph, 'x>,
        from: usize,
        through: bool,
        key: KeySymbol,
        mut visit: impl FnMut(Seen<'a, 'graph>) -> Option<R>,
    ) -> Option<R> {
        let mut here = |entries: &'a KeyEntries<'graph, 'x>, at: Position| {
            let declarations = (entries.rankings.of(key))
                .filter(|ranking| at.sees(ranking.at))
                .map(Seen::Declaration);
            let definitions = (entries.registered.of(key))
                .filter(|entry| at.sees(entry.at))
                .map(Seen::Registration);
            declarations.chain(definitions).find_map(&mut visit)
        };
        if let Some(found) = here(entries, at) {
            return Some(found);
        }
        if closes {
            return None;
        }
        for draft in self.chain[..from].iter().rev() {
            if let Some(found) = here(&draft.entries, draft.boundary()) {
                return Some(found);
            }
            if draft.closes(through) {
                break;
            }
        }
        None
    }

    /// Walk a node's parts under `state`, by its form's roles. A formless node is a call, a grouping
    /// or a construction: a single-part group is transparent; a two-part node headed by a type name
    /// is a nominal construction, its head eager and its payload a constructor slot — which also
    /// classifies a type-constructor application written in value position; every part of a call
    /// is eager, and a call spelling a keyword is a keyworded use, whose candidates are resolved
    /// here. A binder or a bucket declaration anywhere but at its statement's root is refused.
    ///
    /// A node the rewrite built for the operator run a group mark wraps stays under the mark; any
    /// other node leaves it, so the mark covers no use in an operand.
    fn walk_node(
        &mut self,
        level: usize,
        statement: u32,
        node: &KExpression<'graph>,
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        let run = self.built_as(node).map(|built| built.run);
        let marking = self
            .marking
            .filter(|marking| marking.run.is_some() && marking.run == run);
        self.walk_marked(level, statement, node, state, marking)
    }

    /// [`walk_node`](Self::walk_node) with `marking` over `node`.
    fn walk_marked(
        &mut self,
        level: usize,
        statement: u32,
        node: &KExpression<'graph>,
        state: State,
        marking: Option<Marking<'graph>>,
    ) -> Result<(), ShapeError<'graph>> {
        let outer = std::mem::replace(&mut self.marking, marking);
        let walked = self.visit_node(level, statement, node, state);
        self.marking = outer;
        walked
    }

    /// The walk of one node, under whatever mark [`walk_marked`](Self::walk_marked) set.
    fn visit_node(
        &mut self,
        level: usize,
        statement: u32,
        node: &KExpression<'graph>,
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        let wrapper = node.cache().builtin_shape().is_none()
            && matches!(node.parts, [only] if !matches!(only.value, ExpressionPart::Keyword(_)));
        if !wrapper {
            self.admits = Admits::Nothing;
        }
        let declares = node.cache().binder_plan().is_some()
            || node
                .cache()
                .builtin_shape()
                .is_some_and(|form| form.id == BuiltinShapeId::BucketDeclaration);
        let root = self.chain[level].nodes[statement as usize].statement_spine();
        if declares && !std::ptr::eq(node.parts, root.parts) {
            return Err(ShapeError::NestedBinder { at: node.source });
        }
        let Some(form) = node.cache().builtin_shape() else {
            // A one-part node is its part — save a lone keyword, which is a use of its key.
            if let [only] = node.parts
                && !matches!(only.value, ExpressionPart::Keyword(_))
            {
                return self.walk_part(level, statement, &only.value, state);
            }
            // A `NEEDING` list names what code needs; its quotes are syntax, not quote values.
            if let Some((kind, _)) = needing(node) {
                return self
                    .typed(|builder| builder.walk_part(level, statement, kind, State::Eager));
            }
            if let [head, payload] = node.parts
                && let ExpressionPart::Type(name) = &head.value
                && !self.skips(name)
            {
                self.walk_part(level, statement, &head.value, State::Eager)?;
                return self.walk_part(level, statement, &payload.value, state.constructor());
            }
            if self.in_type == 0
                && node
                    .parts
                    .iter()
                    .any(|part| matches!(part.value, ExpressionPart::Keyword(_)))
            {
                // The `NOT` a `!=` became is always the builtin's.
                let negation = self
                    .built_as(node)
                    .is_some_and(|built| built.kind == BuiltKind::Negation);
                self.candidates(level, statement, node, negation)?;
            }
            // `(f {…})`: a call by name, whose head may be a quantified `FN` or a name bound to one.
            let call = node.parts.len() == 2
                && !node
                    .parts
                    .iter()
                    .any(|part| matches!(part.value, ExpressionPart::Keyword(_)));
            for (index, part) in node.parts.iter().enumerate() {
                if call && index == 0 {
                    self.admits = Admits::Head;
                }
                self.walk_part(level, statement, &part.value, State::Eager)?;
            }
            return Ok(());
        };
        if !form.supported() {
            return Err(ShapeError::Unsupported {
                form: form.id,
                at: node.source,
            });
        }
        debug_assert_eq!(
            form.elements.len(),
            node.parts.len(),
            "a builtin shape's parts match its run"
        );
        written_as_read(form, node, self.types)?;
        // A builtin shape whose slots dispatch evaluates selects among its own builtin overloads.
        if form.dispatched() && self.in_type == 0 {
            self.candidates(level, statement, node, true)?;
        }
        // A binary operator declaring a result type of its own is admitted only where its symbol
        // chains pairwise: a fold hands its own result back as the next operand.
        if matches!(
            form.id,
            BuiltinShapeId::OperatorDefinitionReturning | BuiltinShapeId::CombinedOperatorReturning
        ) && let Ok(symbol) = groups::declaration_symbol(node)
            && !self.frame.pairwise(symbol)
        {
            return Err(ShapeError::ResultOutsidePairwise {
                symbol,
                at: node.source,
            });
        }
        if matches!(form.id, BuiltinShapeId::Eval | BuiltinShapeId::EvalExcept) {
            self.offer(level, statement, &node.parts[1].value, node.source, &[])?;
        }
        // A type binder records its whole declaration node: the door reads which declaration it
        // is, and where its declared part sits, off the node's own builtin shape. The statement's
        // own spine is reached first, so a declarator nested under it records nothing.
        let draft = &mut self.chain[level];
        if state == State::Root
            && let Some(binder) = draft.statement_binders[statement as usize].first()
            && draft.is_type_slot(binder)
            && draft.binders[binder.index()].declaration.is_none()
        {
            draft.binders[binder.index()].declaration = Some(resident(self.brand.writer(), *node));
        }

        // A callable's parameters are declared before any part is read, so a type parameter a
        // signature names is never taken for a mention of the enclosing shape. A parameterized
        // union's declarator declares the parameters its variants' payloads read. A callable's
        // body declares a hidden type slot for each head read of its parameters.
        let mut parameters = BumpVec::new_in(self.scratch);
        declared_parameters(form, node, &mut parameters);
        if let Some((signature, ret)) = callable_head(node) {
            for (parameter, read) in read_head_reads(signature, ret, self.scratch) {
                let hidden = self.symbols.record_head_read(parameter, read);
                parameters.push(BinderSymbol::Type(hidden));
            }
        }
        let mark = self.skip.len();
        self.skip
            .extend(parameters.iter().filter_map(|name| match name {
                BinderSymbol::Type(name) => Some(*name),
                _ => None,
            }));
        let values = self.skip_head_parameters(&parameters);
        let walked = self.walk_parts(level, statement, node, form, &parameters, state);
        self.skip.truncate(mark);
        self.skip_values.truncate(values);
        walked
    }

    /// Walk each of a form's parts by its role, with the form's type parameters on the skip stack.
    #[allow(clippy::too_many_arguments)]
    fn walk_parts(
        &mut self,
        level: usize,
        statement: u32,
        node: &KExpression<'graph>,
        form: &'static BuiltinShape,
        parameters: &[BinderSymbol],
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        for (role, part) in form.roles().zip(node.parts) {
            let part = &part.value;
            match role {
                // An `OVER` list names captures, read where the module body's shape is built.
                Role::Keyword | Role::Name | Role::Data | Role::Captures => {}
                // A bare name is the label itself; any other label is evaluated.
                Role::Field => {
                    if role.label_reads(part).is_none() {
                        self.walk_part(level, statement, part, State::Eager)?
                    }
                }
                // A group's names are the body's; its bounds are read where the form runs, as the
                // signature's types are. The group's own names are already skipped, so a bound
                // naming one records nothing and the elaborator refuses it.
                Role::Quantifiers => {
                    for bound in quantifier_bounds(part) {
                        self.typed(|builder| {
                            builder.walk_part(level, statement, bound, State::Eager)
                        })?;
                    }
                }
                Role::Rhs => {
                    let draft = &mut self.chain[level];
                    let mut declares_type = false;
                    if state == State::Root
                        && let Some(binder) = draft.statement_binders[statement as usize].first()
                    {
                        debug_assert!(
                            (draft.binders[binder.index()].rhs)
                                .is_some_and(|rhs| std::ptr::eq(rhs, part)),
                            "the binders pass records the right-hand side the walk meets"
                        );
                        declares_type = draft.is_type_slot(binder);
                    }
                    // A type `LET`'s right-hand side is its declaration's definition, typed with
                    // the binder rather than as a type expression of its own, and read deferred as
                    // a `NEWTYPE`'s definition is: an alias may name a later type binder, and a
                    // cycle through one is the declaration door's to cut.
                    if declares_type {
                        self.typed(|builder| {
                            builder.walk_definition(
                                level,
                                statement,
                                part,
                                DefinitionKind::Plain,
                                state.constructor(),
                            )
                        })?
                    } else {
                        self.walk_part(level, statement, part, state)?
                    }
                }
                // A path's root other than a name, `(MAKESET ints).Set`, is a value expression
                // even in a type: its uses resolve, and the load's walk types it.
                Role::Argument
                    if form.id == BuiltinShapeId::Attribute
                        && self.in_type > 0
                        && !rooted_at_name(part) =>
                {
                    let in_type = std::mem::replace(&mut self.in_type, 0);
                    let walked = self.walk_part(level, statement, part, State::Eager);
                    self.in_type = in_type;
                    walked?
                }
                Role::Argument => self.walk_part(level, statement, part, State::Eager)?,
                Role::TypeExpression => {
                    if self.in_type == 0 && !types_with_its_binder(form) {
                        self.record_type(level, statement, part, None);
                        if form.id == BuiltinShapeId::MatchUnder {
                            let recorded = self.chain[level].type_expressions.last_mut();
                            recorded.expect("the clause was just recorded").clause = true;
                        }
                    }
                    self.typed(|builder| builder.walk_part(level, statement, part, State::Eager))?
                }
                Role::Signature | Role::Head => {
                    self.typed(|builder| builder.walk_signature(level, statement, part))?
                }
                Role::Body(kind) => {
                    self.enter_body(level, statement, node, form, part, kind, parameters, state)?
                }
                Role::Branches(heads) => {
                    self.enter_arms(level, statement, node, part, heads, state)?
                }
                Role::Definition(kind) => self.typed(|builder| {
                    builder.walk_definition(level, statement, part, kind, state.constructor())
                })?,
                Role::Unsupported => unreachable!("an unsupported form returned above"),
            }
        }
        Ok(())
    }

    fn walk_part(
        &mut self,
        level: usize,
        statement: u32,
        part: &'graph ExpressionPart<'graph>,
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        // A node passes the allowance on to its own visit; every other part takes it here.
        let admits = if matches!(part, ExpressionPart::Expression(_)) {
            self.admits
        } else {
            std::mem::take(&mut self.admits)
        };
        // A head read is read with its head's group, so it is neither a mention nor a path.
        if let ExpressionPart::Expression(node) | ExpressionPart::SigiledTypeExpr(node) = part
            && self.reads_head_parameter(node)
        {
            return Ok(());
        }
        // A path a type spells is recorded by its tokens, so it has its identity and level however
        // far the elaborator reads the type holding it.
        if let ExpressionPart::Expression(node) | ExpressionPart::SigiledTypeExpr(node) = part
            && (self.in_type > 0 || matches!(part, ExpressionPart::SigiledTypeExpr(_)))
            && path_spelling(node, self.scratch).is_some()
        {
            self.chain[level].path_spellings.push((part, statement));
        }
        match part {
            ExpressionPart::Identifier(name) => self.mention_through(
                level,
                statement,
                part,
                BinderSymbol::Value(*name),
                None,
                state,
                admits == Admits::Head,
            ),
            ExpressionPart::Type(name) if !self.skips(name) => {
                self.mention(level, statement, part, BinderSymbol::Type(*name), state)
            }
            ExpressionPart::Expression(node) => {
                // A block the pairwise rewrite synthesized runs as a block: its hoists are its
                // binders, and its value is its last statement's.
                if self
                    .built_as(node)
                    .is_some_and(|built| built.kind == BuiltKind::Block)
                {
                    self.admits = Admits::Nothing;
                    return self.enter_child(
                        level,
                        statement,
                        MentionClass::Eager,
                        self.site(level, part),
                        ShapeKind::Block,
                        Entry::PLAIN,
                        node.body_statements(),
                    );
                }
                self.walk_node(level, statement, node, state)
            }
            ExpressionPart::SigiledTypeExpr(node) => {
                if self.in_type == 0 {
                    self.record_type(level, statement, part, None);
                }
                self.typed(|builder| builder.walk_node(level, statement, node, State::Eager))
            }
            ExpressionPart::RecordType(node) => {
                if self.in_type == 0 {
                    self.record_type(level, statement, part, None);
                }
                self.typed(|builder| builder.walk_fields(level, statement, node, State::Eager))
            }
            ExpressionPart::ListLiteral(items) => {
                for item in items.iter() {
                    self.walk_part(level, statement, item.part(), state.constructor())?;
                }
                Ok(())
            }
            // A brace is evaluated to build the string, so it reads its names eagerly, as an
            // argument does: no template is a knot construction.
            ExpressionPart::Template(template) => {
                for slot in template.slots.iter() {
                    self.walk_part(level, statement, slot.part(), State::Eager)?;
                }
                Ok(())
            }
            ExpressionPart::DictLiteral(pairs) => {
                // A value dict's `_` default has no reading yet; an arm set's `_` never reaches
                // here, since arms are read as a container.
                if pairs.iter().any(|(key, _)| key.is_wildcard()) {
                    return Err(ShapeError::DictDefault {
                        site: self.site(level, part),
                        at: self.part_source(level, statement, self.site(level, part)),
                    });
                }
                for (key, value) in pairs.iter() {
                    self.walk_part(level, statement, key, State::Eager)?;
                    self.walk_part(level, statement, value, state.constructor())?;
                }
                Ok(())
            }
            ExpressionPart::RecordLiteral(pairs) => {
                for (_, value) in pairs.iter() {
                    self.walk_part(level, statement, value, state.constructor())?;
                }
                Ok(())
            }
            ExpressionPart::QuotedExpression(node) => {
                self.enter_code(level, statement, part, node, state)
            }
            ExpressionPart::MarkedName(mark, name) => self.mention_through(
                level,
                statement,
                part,
                *name,
                Some(*mark),
                state,
                admits == Admits::Head,
            ),
            ExpressionPart::MarkedUse(..)
            | ExpressionPart::FilledUse(..)
            | ExpressionPart::Splice(_)
                if !self.in_quote(level) =>
            {
                Err(ShapeError::MarkOutsideQuote {
                    at: self.part_source(level, statement, self.site(level, part)),
                })
            }
            // A group mark says where the keyworded use it wraps resolves — and each use of the
            // operator run that node tops; the names inside it are read as any others are. A
            // filled use says it for the keys its fill covers.
            ExpressionPart::MarkedUse(mark, node) => {
                let marking = Marking {
                    mark: *mark,
                    run: self.built_as(node).map(|built| built.run),
                    keys: None,
                };
                self.walk_marked(level, statement, node, State::Eager, Some(marking))
            }
            ExpressionPart::FilledUse(scope, keys, node) => {
                let marking = Marking {
                    mark: Mark::Filled(*scope),
                    run: self.built_as(node).map(|built| built.run),
                    keys: Some(keys),
                };
                self.walk_marked(level, statement, node, State::Eager, Some(marking))
            }
            // A quote holding a splice is composed where it is born, so its walk never reaches one.
            ExpressionPart::Splice(_) => Ok(()),
            ExpressionPart::Type(_) | ExpressionPart::Keyword(_) | ExpressionPart::Literal(_) => {
                Ok(())
            }
        }
    }

    /// A field list or a signature run: each pair's name is a label, its type is read under
    /// `state`.
    fn walk_fields(
        &mut self,
        level: usize,
        statement: u32,
        run: &KExpression<'graph>,
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        let mut index = 0;
        while index < run.parts.len() {
            if pair_label(run, index).is_some() {
                self.walk_part(level, statement, &run.parts[index + 1].value, state)?;
                index += 2;
            } else {
                self.walk_part(level, statement, &run.parts[index].value, state)?;
                index += 1;
            }
        }
        Ok(())
    }

    fn walk_signature(
        &mut self,
        level: usize,
        statement: u32,
        part: &'graph ExpressionPart<'graph>,
    ) -> Result<(), ShapeError<'graph>> {
        match signature_run(part) {
            Some(run) => self.walk_fields(level, statement, run, State::Eager),
            None => self.walk_part(level, statement, part, State::Eager),
        }
    }

    /// A type declaration's definition, under the constructor state: symbols and every name the
    /// definition itself declares are not mentions, and every other type name is. A union's
    /// variants are a dict of tag quotes to payload quotes, and a signature's members a list of
    /// member quotes; each quote is read where it is written.
    fn walk_definition(
        &mut self,
        level: usize,
        statement: u32,
        part: &'graph ExpressionPart<'graph>,
        kind: DefinitionKind,
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        match (kind, part) {
            // A tag names a variant and is no mention; a payload is a type expression.
            (DefinitionKind::Union, ExpressionPart::DictLiteral(variants)) => {
                for (_, payload) in variants.iter() {
                    if let Some(payload) = quoted_body(payload) {
                        for inner in payload.parts {
                            self.walk_definition_part(level, statement, &inner.value, state)?;
                        }
                    }
                }
                Ok(())
            }
            (DefinitionKind::Members, ExpressionPart::ListLiteral(members)) => {
                // A signature declares its own names — its manifest `LET` members, beside the head
                // parameters its group declares — so a later member naming one is no mention of the
                // enclosing shape. The door resolves them against the definition it is elaborating.
                let mut own = BumpVec::new_in(self.scratch);
                own.extend(
                    members
                        .iter()
                        .filter_map(|member| quoted_body(member.as_part()?))
                        .filter_map(|member| match member.statement_binder_plan()?.name? {
                            BinderSymbol::Type(name) => Some(name),
                            _ => None,
                        }),
                );
                let mark = self.skip.len();
                self.skip.extend_from_slice(&own);
                let mut walked = Ok(());
                for member in members
                    .iter()
                    .filter_map(|member| quoted_body(member.as_part()?))
                {
                    let member = member.statement_spine();
                    if let Some(form) = member.cache().builtin_shape() {
                        walked =
                            self.walk_definition_statement(level, statement, member, form, state);
                        if walked.is_err() {
                            break;
                        }
                    }
                }
                self.skip.truncate(mark);
                walked
            }
            _ => self.walk_definition_part(level, statement, part, state),
        }
    }

    /// One statement of a definition, by its own builtin shape's roles — the same authority the
    /// top-level walk reads a form's parts through. Its name, symbols, quoted data and `FOR ALL`
    /// names are the statement's own; everything else is read under the definition's state, so a
    /// `SIG` body's `VAL` type is as deferred as the definition holding it.
    fn walk_definition_statement(
        &mut self,
        level: usize,
        statement: u32,
        node: &KExpression<'graph>,
        form: &'static BuiltinShape,
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        if !form.supported() {
            return Err(ShapeError::Unsupported {
                form: form.id,
                at: node.source,
            });
        }
        written_as_read(form, node, self.types)?;
        let mut parameters = BumpVec::new_in(self.scratch);
        declared_parameters(form, node, &mut parameters);
        let mark = self.skip.len();
        self.skip
            .extend(parameters.iter().filter_map(|name| match name {
                BinderSymbol::Type(name) => Some(*name),
                _ => None,
            }));
        let values = self.skip_head_parameters(&parameters);
        let walked = self.walk_definition_roles(level, statement, node, form, state);
        self.skip.truncate(mark);
        self.skip_values.truncate(values);
        walked
    }

    fn walk_definition_roles(
        &mut self,
        level: usize,
        statement: u32,
        node: &KExpression<'graph>,
        form: &'static BuiltinShape,
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        for (role, part) in form.roles().zip(node.parts) {
            let part = &part.value;
            match role {
                Role::Keyword | Role::Data | Role::Captures => {}
                Role::Quantifiers => {
                    for bound in quantifier_bounds(part) {
                        self.walk_definition_part(level, statement, bound, state)?;
                    }
                }
                Role::Name => {}
                Role::Definition(inner) => {
                    self.walk_definition(level, statement, part, inner, state)?
                }
                Role::Body(_) | Role::Branches(_) | Role::Unsupported => {
                    return Err(ShapeError::Unsupported {
                        form: form.id,
                        at: node.source,
                    });
                }
                // A bare name is the label itself; any other label is evaluated.
                Role::Field if role.label_reads(part).is_some() => {}
                Role::Rhs
                | Role::Argument
                | Role::Field
                | Role::TypeExpression
                | Role::Signature
                | Role::Head => self.walk_definition_part(level, statement, part, state)?,
            }
        }
        Ok(())
    }

    fn walk_definition_part(
        &mut self,
        level: usize,
        statement: u32,
        part: &'graph ExpressionPart<'graph>,
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        let run = match part {
            ExpressionPart::Type(name) if !self.skips(name) => {
                return self.mention(level, statement, part, BinderSymbol::Type(*name), state);
            }
            // A marked name never binds to a name the definition declares, so it skips nothing.
            ExpressionPart::MarkedName(mark, name) => {
                return self.mention_through(
                    level,
                    statement,
                    part,
                    *name,
                    Some(*mark),
                    state,
                    false,
                );
            }
            ExpressionPart::MarkedUse(..)
            | ExpressionPart::FilledUse(..)
            | ExpressionPart::Splice(_)
                if !self.in_quote(level) =>
            {
                return Err(ShapeError::MarkOutsideQuote {
                    at: self.part_source(level, statement, self.site(level, part)),
                });
            }
            // A module path, `m.Inner`, is read as any type reads one: spelled by its tokens, its
            // root an eager value read, as outside a definition.
            ExpressionPart::Expression(run) | ExpressionPart::SigiledTypeExpr(run)
                if path_spelling(run, self.scratch).is_some() =>
            {
                return self.walk_part(level, statement, part, State::Eager);
            }
            // A type expression written inside a definition, and a quoted head, are nodes with
            // builtin shapes of their own: read their parts by their roles rather than descending
            // into them blind.
            ExpressionPart::Expression(run) | ExpressionPart::SigiledTypeExpr(run)
                if let Some(form) = run.statement_spine().cache().builtin_shape() =>
            {
                return self.walk_definition_statement(
                    level,
                    statement,
                    run.statement_spine(),
                    form,
                    state,
                );
            }
            ExpressionPart::Expression(run)
            | ExpressionPart::SigiledTypeExpr(run)
            | ExpressionPart::RecordType(run)
            | ExpressionPart::QuotedExpression(run)
            | ExpressionPart::MarkedUse(_, run)
            | ExpressionPart::FilledUse(_, _, run) => run,
            ExpressionPart::ListLiteral(_)
            | ExpressionPart::Template(_)
            | ExpressionPart::DictLiteral(_)
            | ExpressionPart::RecordLiteral(_) => {
                return self.walk_part(level, statement, part, state);
            }
            ExpressionPart::Type(_)
            | ExpressionPart::Identifier(_)
            | ExpressionPart::Keyword(_)
            | ExpressionPart::Literal(_)
            | ExpressionPart::Splice(_) => return Ok(()),
        };
        for inner in run.parts {
            self.walk_definition_part(level, statement, &inner.value, state)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn enter_body(
        &mut self,
        level: usize,
        statement: u32,
        node: &KExpression<'graph>,
        form: &'static BuiltinShape,
        part: &'graph ExpressionPart<'graph>,
        kind: BodyKind,
        signature_names: &[BinderSymbol],
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        let operator = [
            BinderSymbol::Value(IMPLICIT.left.symbol()),
            BinderSymbol::Value(IMPLICIT.right.symbol()),
        ];
        let unary = [BinderSymbol::Value(IMPLICIT.operands.symbol())];
        let it = [BinderSymbol::Value(IMPLICIT.it.symbol())];
        let own_names: &[BinderSymbol] = match kind {
            BodyKind::Lambda => signature_names,
            BodyKind::Operator => &operator,
            BodyKind::UnaryOperator => &unary,
            BodyKind::Excepted => &it,
            BodyKind::Module | BodyKind::Surfaced => &[],
        };
        // A callable's body is a written quote, or any other part, read as code where the callable
        // is born; an `EXCEPT` block is a written quote; an in-place body is a bare group. The
        // static check has already refused any other spelling.
        let body = match (Role::Body(kind).reading(), part) {
            (Reading::Code | Reading::Quote, ExpressionPart::QuotedExpression(body)) => {
                Body::Written(body)
            }
            (Reading::Code, _) => self.named_body(level, statement, part, own_names)?,
            _ => match body_of(part) {
                Some(body) => Body::Written(body),
                None => {
                    return Err(ShapeError::Malformed {
                        form: form.id,
                        at: node.source,
                    });
                }
            },
        };
        // A module body has no callable type, so it records no form; it is still what its binder
        // births. A block — a `USING` body or an `EXCEPT` block — is a part of the enclosing shape
        // and births nothing.
        let site = self.site(level, part);
        let callable = kind.is_callable();
        if kind.opens() != Opens::Block {
            // Every binder of the statement births the one body: a combined form's name and each
            // registration alike.
            let draft = &mut self.chain[level];
            if state == State::Root {
                let binders = draft.statement_binders[statement as usize];
                for binder in binders.iter() {
                    debug_assert!(draft.binders[binder.index()].birth.is_none());
                    draft.binders[binder.index()].birth = Some(site);
                }
            }
        }
        let (shape_kind, class) = match kind.opens() {
            Opens::Callable => (ShapeKind::Callable, state.constructor().class()),
            Opens::Module => (ShapeKind::Module, MentionClass::Eager),
            Opens::Block => (ShapeKind::Block, MentionClass::Eager),
        };
        let at = node.source;
        let mut surfaced = Surfaced::new(self.scratch);
        let kept;
        let mut held: &[&'graph DeclaredGroup<'graph>] = &[];
        if kind == BodyKind::Surfaced {
            self.surfaced(level, statement, node, &mut surfaced)?;
            kept = self.surfaced_groups(at, &surfaced)?;
            held = &kept;
        }
        // A `GROUP`'s own body holds its group — the one record every equal declaration shares —
        // so an operator run of its members may be written inside it and nowhere else.
        let own;
        if kind == BodyKind::Module
            && let Some(declared) = groups::declared_group(node, self.scratch)
                .map_err(|()| ShapeError::Malformed { form: form.id, at })?
            && let Some(Claim::Group(record)) = self.claims.get(declared.members[0])
        {
            for member in record.members {
                if let Some(visible) = self.frame.visible(*member)
                    && !groups::groups_equal(visible, record)
                {
                    return Err(ShapeError::RedeclaresGroup {
                        symbol: *member,
                        at,
                    });
                }
            }
            own = [record];
            held = &own;
        }
        let signature = if kind == BodyKind::Lambda {
            form.roles()
                .zip(node.parts)
                .find(|(role, _)| matches!(role, Role::Signature | Role::Head))
                .and_then(|(_, part)| signature_run(&part.value))
        } else {
            None
        };
        let parameters: &[BinderSymbol] = match kind {
            BodyKind::Surfaced => &surfaced.names,
            _ => own_names,
        };
        let mut paired = BumpVec::with_capacity_in(parameters.len(), self.scratch);
        paired.extend(parameters.iter().map(|name| (*name, at)));
        let over = match kind {
            BodyKind::Module => Some(self.over(node, form)?),
            _ => None,
        };
        let entry = Entry {
            tail: shape_kind == ShapeKind::Callable,
            arm: None,
            scrutinee: None,
            parameters: &paired,
            signature,
            surfacing: (kind == BodyKind::Surfaced).then_some(Surfacing {
                heads: &surfaced.heads,
            }),
            held,
            over,
            form: callable.then(|| resident(self.brand.writer(), *node)),
            named: None,
        };
        match body {
            Body::Written(body) => self.enter_child(
                level,
                statement,
                class,
                site,
                shape_kind,
                entry,
                body.body_statements(),
            ),
            Body::Traced { code, written } => {
                let entry = Entry {
                    named: Some(written),
                    ..entry
                };
                self.enter_traced(level, statement, class, site, entry, code)
            }
            Body::Untraced => {
                // A lone parameter whose type needs names is offered them, as an `EVAL` of it is.
                self.offer(level, statement, part, node.source, own_names)?;
                let parent = &mut self.chain[level];
                parent.current = (statement, class);
                let entered_at = parent.boundary();
                let mut child = self.nested(|builder| {
                    builder.draft(shape_kind, entry, entered_at, std::iter::empty())
                })?;
                child.deferred = true;
                self.chain[level].adopt(site, child);
                Ok(())
            }
        }
    }

    /// A callable's body written as `part`, an evaluated part: walked as an eager part of the
    /// statement declaring the callable, so the statement's binders follow what it reads, and an
    /// eager cycle through it is refused. It is traced where it is a lone name the load follows to
    /// a written quote holding no splice. A part reading `own`, the callable's own parameters,
    /// is refused, as is a block the pairwise rewrite built, a chained comparison's `Bool`.
    fn named_body(
        &mut self,
        level: usize,
        statement: u32,
        part: &'graph ExpressionPart<'graph>,
        own: &[BinderSymbol],
    ) -> Result<Body<'graph>, ShapeError<'graph>> {
        if let ExpressionPart::Expression(node) = part
            && (self.built_as(node)).is_some_and(|built| built.kind == BuiltKind::Block)
        {
            let site = self.site(level, part);
            return Err(ShapeError::BodyNotCode {
                refused: super::NeverSatisfied {
                    value: Interval::point(KType::BOOL.into()),
                    wanted: KType::ANY_CODE.into(),
                },
                at: self.part_source(level, statement, site),
            });
        }
        match self.walk_part(level, statement, part, State::Eager) {
            Err(ShapeError::Unbound { name, at, .. }) if own.contains(&name) => {
                return Err(ShapeError::ParameterOutsideBody { name, at });
            }
            walked => walked?,
        }
        let ExpressionPart::Identifier(_) = part else {
            return Ok(Body::Untraced);
        };
        let mention =
            (self.chain[level].mentions.last()).expect("a name's walk records its mention");
        debug_assert_eq!(mention.site, self.site(level, part));
        let Lands::Binder { at, slot } = mention.landing else {
            return Ok(Body::Untraced);
        };
        Ok(
            match (self.chain[at].binders[slot.index()].rhs).and_then(traced_quote) {
                Some(code) => Body::Traced { code, written: at },
                None => Body::Untraced,
            },
        )
    }

    /// Build the traced body over `code`, the quote its name is bound to, as
    /// [`enter_child`](Self::enter_child) builds a written one, under the code's own claims and a
    /// frame holding nothing — as the quote value's code shape is built — so an operator run
    /// chains alike in both.
    fn enter_traced(
        &mut self,
        level: usize,
        statement: u32,
        class: MentionClass,
        site: Site,
        entry: Entry<'_, 'graph>,
        code: &'graph KExpression<'graph>,
    ) -> Result<(), ShapeError<'graph>> {
        let parent = &mut self.chain[level];
        parent.current = (statement, class);
        let entered_at = parent.boundary();
        let child = self.nested(|builder| {
            let statements = code.body_statements().map(|(statement, _)| statement);
            builder.claims = groups::claims(
                builder.brand,
                builder.scratch,
                statements,
                Some(builder.claims),
            )?;
            builder.frame = resident(
                builder.brand.writer(),
                GroupFrame::new(&[], None, builder.claims),
            );
            builder.draft(
                ShapeKind::Callable,
                entry,
                entered_at,
                code.body_statements(),
            )
        });
        self.chain[level].adopt(site, child?);
        Ok(())
    }

    /// An arm set: a dict of guard quotes to arm quotes, each arm a block binding `it`. A guard
    /// written under `MATCH … WITH` is a type read where the match runs, or a scalar literal; a
    /// label names a variant or an error kind and is no mention; `_` is the default arm. A label,
    /// `_` or value written twice is refused here, and a type written twice where the walk types
    /// it. An arm's last statement is in tail position exactly where the `MATCH` is: at
    /// the root of a body's last statement that binds nothing, in a tail body.
    fn enter_arms(
        &mut self,
        level: usize,
        statement: u32,
        node: &KExpression<'graph>,
        part: &ExpressionPart<'graph>,
        heads: Heads,
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        let ExpressionPart::DictLiteral(arms) = part else {
            unreachable!("the static check admits only a dict of quotes")
        };
        let draft = &self.chain[level];
        let tail = state == State::Root
            && draft.tail
            && draft.statement_binders[statement as usize].is_empty()
            && statement + 1 == draft.statements;
        let at = self.part_source(level, statement, self.site(level, part));
        let mut guards = BumpVec::with_capacity_in(arms.len(), self.scratch);
        for (guard, _) in arms.iter() {
            let guard = written_guard(guard, heads).ok_or(ShapeError::NotAGuard { at })?;
            let repeated = match guard {
                Guard::Type(_) => None,
                Guard::Value(scalar) => Some(Repeated::Value(scalar)),
                Guard::Label(label) => Some(Repeated::Label(label)),
                Guard::Default => Some(Repeated::Default),
            };
            if let Some(guard) = repeated
                && guards.contains(&Some(guard))
            {
                return Err(ShapeError::RepeatedGuard {
                    guard,
                    first: at,
                    at,
                });
            }
            guards.push(repeated);
        }
        for (index, (written, body_part)) in arms.iter().enumerate() {
            let guard = written_guard(written, heads).expect("each guard was read above");
            if let Guard::Type(quote) = guard {
                self.record_type(
                    level,
                    statement,
                    quote,
                    Some((self.site(level, part), index as u32)),
                );
                for inner in quoted_body(quote).expect("a type guard is a quote").parts {
                    self.typed(|builder| {
                        builder.walk_part(level, statement, &inner.value, State::Eager)
                    })?;
                }
            }
            let body = quoted_body(body_part).expect("the static check admits only quotes");
            let it = [(BinderSymbol::Value(IMPLICIT.it.symbol()), node.source)];
            let entry = Entry {
                tail,
                arm: Some(Arm { guard, heads, tail }),
                parameters: &it,
                scrutinee: Some(&node.parts[1].value),
                ..Entry::PLAIN
            };
            self.enter_child(
                level,
                statement,
                MentionClass::Eager,
                self.site(level, body_part),
                ShapeKind::Block,
                entry,
                body.body_statements(),
            )?;
        }
        Ok(())
    }

    /// A quote value: its code, drafted as a code shape nested at the quote's site and entered where
    /// the quote is written, as a callable body is — so a `$` name reads at the statement, or at
    /// the body's end under a constructor slot. The code chains its operator runs under the builtin
    /// groups and the groups it holds, never a frame around it, and a type parameter of a form
    /// around it is no parameter of its own. Code that cannot be built keeps its error as the
    /// shape's refusal; only a `$` name or `$(…)` use nothing binds where the quote is written
    /// refuses the program. The code's carried type needs each `\` name and `\(…)` key it leaves
    /// open.
    fn enter_code(
        &mut self,
        level: usize,
        statement: u32,
        part: &ExpressionPart<'graph>,
        code: &KExpression<'graph>,
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        let parent = &mut self.chain[level];
        parent.current = (statement, state.constructor().class());
        let entered_at = parent.boundary();
        let child = if code.composes() {
            self.marked_code(level, statement, entered_at, code, None)?
        } else {
            match self.nested(|builder| builder.code_draft(entered_at, code, &[])) {
                Ok(mut draft) => {
                    draft.code_type = self.code_type(&draft, code);
                    draft
                }
                Err(refusal) => {
                    self.marked_code(level, statement, entered_at, code, Some(refusal))?
                }
            }
        };
        let site = self.site(level, part);
        self.chain[level].adopt(site, child);
        Ok(())
    }

    /// The carried type of `code` built as `draft`: its kind, needing each `\` name and `\(…)` key
    /// it leaves open.
    fn code_type(&self, draft: &Draft<'graph, 'x>, code: &KExpression<'graph>) -> KType {
        let mut offered = BumpVec::new_in(self.scratch);
        offered.extend(
            (draft.captures.iter())
                .filter(|capture| capture.source == CaptureSource::Offered)
                .map(|capture| capture.name),
        );
        self.types
            .code_needing(self.scratch, code.code_kind(), &offered)
    }

    /// [`enter_code`](Self::enter_code)'s draft, under the code's own claims and a frame holding
    /// nothing. Its last capture is the type its `EVAL` declares, past every one its text reads.
    fn code_draft(
        &mut self,
        entered_at: Position,
        code: &KExpression<'graph>,
        parameters: &[(BinderSymbol, SourceRef)],
    ) -> Result<Draft<'graph, 'x>, ShapeError<'graph>> {
        let statements = code.body_statements().map(|(statement, _)| statement);
        self.claims = groups::claims(self.brand, self.scratch, statements, Some(self.claims))?;
        self.frame = resident(self.brand.writer(), GroupFrame::new(&[], None, self.claims));
        let entry = Entry {
            tail: true,
            parameters,
            ..Entry::PLAIN
        };
        let mut draft = self.draft(ShapeKind::Code, entry, entered_at, code.body_statements())?;
        draft.captures.push(CaptureSpec {
            name: BinderSymbol::Type(self.symbols.record(&IMPLICIT.returned)),
            mark: None,
            source: CaptureSource::Returned,
        });
        Ok(draft)
    }

    /// The code draft of a quote whose code is not built where it is written: no statements, its
    /// `$` names, `$(…)` uses and splice operands captured where the quote is written — each as the
    /// built draft would have captured it, an operand as an eager read. Code that could not be
    /// built keeps `refusal`, and its carried type needs every `\` name and `\(…)` key its code
    /// writes outside the quote values nested in it, since which of them its own binders fill is
    /// unknown. Code holding a splice, `refusal` `None`, composes where it is born, typed as
    /// [`composing_type`](Self::composing_type) says.
    fn marked_code(
        &mut self,
        level: usize,
        statement: u32,
        entered_at: Position,
        code: &KExpression<'graph>,
        refusal: Option<ShapeError<'graph>>,
    ) -> Result<Draft<'graph, 'x>, ShapeError<'graph>> {
        let mut marks = BumpVec::new_in(self.scratch);
        code_marks(code, &mut marks);
        let mut draft = self.binders(
            ShapeKind::Code,
            None,
            entered_at,
            statement,
            (&[], &[]),
            &[],
        )?;
        // Code that cannot be built digests as written, through sites of its own while it does.
        let writer = self.brand.writer();
        let mut statements = BumpVec::new_in(self.scratch);
        statements.extend(code.body_statements().map(|(node, _)| *node));
        let statements = collect(writer, statements.iter().copied());
        draft.sites = self.sites_of(statements);
        self.chain.push(draft);
        let inner = self.chain.len() - 1;
        let reader = Reader {
            level: inner,
            statement: 0,
            class: MentionClass::Eager,
        };
        let resolved = self.written_marks(level, inner, reader, &marks);
        self.digest_draft(inner, statements);
        let mut draft = self.chain.pop().expect("this draft was pushed above");
        draft.sites = Sites::EMPTY;
        resolved?;
        match refusal {
            Some(refusal) => {
                draft.code_type = self.refused_type(code, &marks);
                draft.refusal = Some(resident(self.brand.writer(), refusal));
            }
            None => {
                draft.code_type = self.composing_type(code);
                draft.composing = true;
            }
        }
        Ok(draft)
    }

    /// The carried type of code that composes where it is born: its kind unbuilt — the root's own
    /// kind where the root holds no splice, and otherwise an expression where a part beside its
    /// splices is no group, a block where none is.
    fn composing_type(&self, code: &KExpression<'graph>) -> KType {
        let kind = if !code.holds_splice() {
            code.code_kind()
        } else if code.parts.iter().any(|part| {
            !matches!(
                part.value,
                ExpressionPart::Expression(_) | ExpressionPart::Splice(_)
            )
        }) {
            KType::EXPRESSION
        } else {
            KType::BLOCK
        };
        self.types.code_unbuilt(kind)
    }

    /// The root draft of code built alone that could not be built: [`marked_code`]'s draft, with
    /// no site where it is written to resolve its `$` marks at, since its value binds them.
    ///
    /// [`marked_code`]: Self::marked_code
    fn refused_root(
        &mut self,
        code: &KExpression<'graph>,
        refusal: ShapeError<'graph>,
    ) -> Draft<'graph, 'x> {
        let mut draft = self
            .binders(
                ShapeKind::Code,
                None,
                Position::PARAMETER,
                0,
                (&[], &[]),
                &[],
            )
            .expect("a draft binding nothing is never refused");
        let writer = self.brand.writer();
        let mut statements = BumpVec::new_in(self.scratch);
        statements.extend(code.body_statements().map(|(node, _)| *node));
        let statements = collect(writer, statements.iter().copied());
        draft.sites = self.sites_of(statements);
        let mut marks = BumpVec::new_in(self.scratch);
        for statement in statements {
            code_marks(statement, &mut marks);
        }
        self.chain.push(draft);
        self.digest_draft(0, statements);
        let mut draft = self.chain.pop().expect("this draft was pushed above");
        draft.sites = Sites::EMPTY;
        draft.code_type = self.refused_type(code, &marks);
        draft.refusal = Some(resident(writer, refusal));
        draft
    }

    /// The carried type of refused code with `marks`: its kind, needing every `\` name and `\(…)`
    /// key it writes, since which of them its own binders fill is unknown.
    fn refused_type(
        &self,
        code: &KExpression<'graph>,
        marks: &[(Mark, Marked<'graph>, SourceRef)],
    ) -> KType {
        let mut built = BumpVec::new_in(self.scratch);
        built.extend(marks.iter().filter_map(|(mark, marked, _)| match marked {
            _ if *mark != Mark::Built => None,
            Marked::Name(name) => self.builtins.lookup(*name).is_none().then_some(*name),
            Marked::Use(node) => Some(BinderSymbol::Key(self.spelled(node.cache().stored_key()))),
        }));
        self.types
            .code_needing(self.scratch, code.code_kind(), &built)
    }

    /// Resolve each `$` mark of a refused code draft at `inner` where its quote is written, at
    /// `level`: a name is `Unbound`, and a use `NoCandidate`, when nothing there binds it.
    fn written_marks(
        &mut self,
        level: usize,
        inner: usize,
        reader: Reader,
        marks: &[(Mark, Marked<'graph>, SourceRef)],
    ) -> Result<(), ShapeError<'graph>> {
        for (mark, marked, at) in marks.iter().copied() {
            if !matches!(mark, Mark::Written(_)) {
                continue;
            }
            let written = Some(mark);
            match marked {
                Marked::Name(name) if self.builtins.lookup(name).is_some() => {}
                Marked::Name(name) => {
                    if self
                        .resolve(inner, name, written, Position::PARAMETER, reader)
                        .is_none()
                    {
                        return Err(ShapeError::Unbound { name, at });
                    }
                }
                Marked::Use(node) => {
                    let listing = Listing {
                        level: inner,
                        reader,
                        site: level,
                        at: self.chain[level].boundary(),
                        mark: written,
                        closed: false,
                    };
                    let elements = node.cache().stored_key();
                    let mut candidates = BumpVec::new_in(self.scratch);
                    self.listed(listing, elements, node.source, &mut candidates)?;
                    let surfaced = self.chain[..=level].iter().any(|draft| draft.surfaced);
                    if candidates.is_empty() && !surfaced {
                        return Err(ShapeError::NoCandidate {
                            key: elements,
                            at: node.source,
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// An `EVAL` of a callable's parameter whose type needs names — or a callable whose body is
    /// written as one — offers each of them to the code it runs: a name resolves here as an eager
    /// read at the statement written at `source` would, recorded as one for the units pass, and is
    /// `Unbound` when nothing binds it here; a key is listed as a use at the key written there
    /// would be, and is `NoCandidate` when that lists nothing. A name among `own`, the parameters
    /// of a callable whose body the code is, is the parameter's, and offered nothing. The load's
    /// walk refuses an offered quantified function.
    fn offer(
        &mut self,
        level: usize,
        statement: u32,
        operand: &ExpressionPart<'graph>,
        source: SourceRef,
        own: &[BinderSymbol],
    ) -> Result<(), ShapeError<'graph>> {
        let ExpressionPart::Identifier(name) = operand else {
            return Ok(());
        };
        let at = Position::statement(statement as usize);
        let Some(needed) = self.needed_by(level, BinderSymbol::Value(*name), at) else {
            return Ok(());
        };
        let reader = Reader {
            level,
            statement,
            class: MentionClass::Eager,
        };
        let writer = self.brand.writer();
        let mut offered = BumpVec::with_capacity_in(needed.len(), self.scratch);
        for entry in needed.iter() {
            if let Some(name) = entry.as_part().and_then(needed_name) {
                if own.contains(&name) {
                    continue;
                }
                let coordinate = match self.builtins.lookup(name) {
                    Some(index) => Coordinate::Builtin(index),
                    None => self
                        .resolve(level, name, None, at, reader)
                        .ok_or(ShapeError::Unbound { name, at: source })?,
                };
                offered.push((name, Offer::Name(coordinate)));
                continue;
            }
            // A malformed entry is the elaborator's to refuse.
            let Some(run) = entry.as_part().and_then(needed_key) else {
                continue;
            };
            let mut staged = BumpVec::new_in(self.scratch);
            staged.extend(run);
            let elements = collect(writer, staged.iter().copied());
            let key = KeyElement::key(elements.iter().copied());
            let listing = Listing {
                level,
                reader,
                site: level,
                at,
                mark: None,
                closed: false,
            };
            let mut candidates = BumpVec::new_in(self.scratch);
            let classes = self.listed(listing, elements, source, &mut candidates)?;
            let surfaced = self.chain[..=level].iter().any(|draft| draft.surfaced);
            if candidates.is_empty() && !surfaced {
                return Err(ShapeError::NoCandidate {
                    key: elements,
                    at: source,
                });
            }
            let list = CandidateList {
                key,
                elements,
                classes,
                candidates: collect(writer, candidates.iter().copied()),
                hole: None,
            };
            offered.push((BinderSymbol::Key(key), Offer::Key(resident(writer, list))));
        }
        let offered = collect(writer, offered.iter().copied());
        let site = self.site(level, operand);
        self.chain[level].offers.push((site, offered));
        Ok(())
    }

    /// The `NEEDING` list of the parameter `name` names, when `name` read at `at` in the draft at
    /// `level` is a callable's parameter typed `:(<kind> NEEDING #[…])`. A name a code draft does
    /// not bind is a hole of it, so the search stops there.
    fn needed_by(
        &self,
        mut level: usize,
        name: BinderSymbol,
        mut at: Position,
    ) -> Option<&'graph [ListItem<'graph>]> {
        loop {
            let draft = &self.chain[level];
            let channels = draft.channels();
            if let Some(index) = channels.find(name)
                && at.sees(channels.get(index))
            {
                if draft.kind != ShapeKind::Callable || channels.get(index) != Position::PARAMETER {
                    return None;
                }
                let ExpressionPart::SigiledTypeExpr(written) =
                    parameter_type(draft.signature?, name)?
                else {
                    return None;
                };
                return needing(written).map(|(_, names)| names);
            }
            if draft.closes(false) {
                return None;
            }
            level = level.checked_sub(1)?;
            at = self.chain[level].boundary();
        }
    }

    /// Build a nested draft from `entry` under the statement being walked at `level`, entered with
    /// `class`, and hold it under `site` until this draft's components settle its captures.
    #[allow(clippy::too_many_arguments)]
    fn enter_child<'n>(
        &mut self,
        level: usize,
        statement: u32,
        class: MentionClass,
        site: Site,
        kind: ShapeKind,
        entry: Entry<'_, 'graph>,
        statements: impl Iterator<Item = (&'n KExpression<'graph>, usize)>,
    ) -> Result<(), ShapeError<'graph>>
    where
        'graph: 'n,
    {
        let parent = &mut self.chain[level];
        parent.current = (statement, class);
        let entered_at = parent.boundary();
        let child = self.nested(|builder| builder.draft(kind, entry, entered_at, statements));
        self.chain[level].adopt(site, child?);
        Ok(())
    }

    /// Run `build` — one nested draft — with the walk state its enclosing draft's walk holds set
    /// aside: the claims, the group frame, the skip stack and its floor, the type depth, the group
    /// mark, what the next part admits, and the chain's height. Each is restored after `build`,
    /// whether or not it succeeded, so a refused code leaves nothing for the next draft. The nested
    /// draft starts with its own skip floor and outside any type expression.
    fn nested<R>(&mut self, build: impl FnOnce(&mut Self) -> R) -> R {
        let saved = (self.claims, self.frame, self.marking, self.admits);
        let (skip, floor, height) = (self.skip.len(), self.skip_floor, self.chain.len());
        let (values, values_floor) = (self.skip_values.len(), self.skip_values_floor);
        let in_type = std::mem::replace(&mut self.in_type, 0);
        self.skip_floor = skip;
        self.skip_values_floor = values;
        let built = build(self);
        (self.claims, self.frame, self.marking, self.admits) = saved;
        self.skip.truncate(skip);
        self.skip_floor = floor;
        self.skip_values.truncate(values);
        self.skip_values_floor = values_floor;
        self.chain.truncate(height);
        self.in_type = in_type;
        built
    }

    /// The sites of `statements`, a draft's body.
    fn sites_of(&self, statements: &'graph [KExpression<'graph>]) -> Sites<'graph> {
        let block = |node: &KExpression<'graph>| self.is_block(node);
        Sites::of(self.brand.writer(), self.scratch, statements, &block)
    }

    /// The site of `part` among the statements of the draft at `level`.
    fn site(&self, level: usize, part: &ExpressionPart<'_>) -> Site {
        self.chain[level].sites.site(part)
    }

    /// The site of `node` among the statements of the draft at `level`.
    fn node_site(&self, level: usize, node: &KExpression<'_>) -> Site {
        self.chain[level].sites.site_of_node(node)
    }

    /// Whether `name` is a type parameter of a form enclosing the walk within the current draft.
    fn skips(&self, name: &TypeSymbol) -> bool {
        self.skip[self.skip_floor..].contains(name)
    }

    /// Whether `node` reads a value parameter of a head enclosing the walk within the current
    /// draft, as a head read does or one through the parameter's members: a path rooted at it, or
    /// `TYPE OF` over it or a member chain rooted at it. The elaborator reads it with the head's
    /// group, so it is no mention.
    fn reads_head_parameter(&self, node: &KExpression<'graph>) -> bool {
        let skipped = &self.skip_values[self.skip_values_floor..];
        if skipped.is_empty() {
            return false;
        }
        if let Some(spelled) = path_spelling(node, self.scratch) {
            return matches!(
                spelled.root,
                SpelledRoot::Name(ExpressionPart::Identifier(root)) if skipped.contains(root)
            );
        }
        type_of_operand(node)
            .and_then(value_chain_root)
            .is_some_and(|(root, _)| skipped.contains(&root))
    }

    /// Push the value parameters among `parameters` onto the head-read skip stack, returning the
    /// mark to truncate it back to.
    fn skip_head_parameters(&mut self, parameters: &[BinderSymbol]) -> usize {
        let mark = self.skip_values.len();
        self.skip_values
            .extend(parameters.iter().filter_map(|name| match name {
                BinderSymbol::Value(name) => Some(*name),
                _ => None,
            }));
        mark
    }

    /// Record `part`, written in `statement` of the draft at `level`, as a type expression the load
    /// pass types on its own — for a guard, beside its arm set's site and its place there.
    fn record_type(
        &mut self,
        level: usize,
        statement: u32,
        part: &'graph ExpressionPart<'graph>,
        guard: Option<(Site, u32)>,
    ) {
        self.chain[level].type_expressions.push(Recorded {
            part,
            statement,
            guard,
            clause: false,
        });
    }

    /// Run `walk` inside a type expression.
    fn typed<R>(&mut self, walk: impl FnOnce(&mut Self) -> R) -> R {
        self.in_type += 1;
        let walked = walk(self);
        self.in_type -= 1;
        walked
    }

    /// Resolve the keyworded use `node`, read at its statement: the builtin overloads at its key,
    /// then — unless `closed`, a builtin shape's own bucket or a `!=`'s `NOT` — each registration
    /// at the key visible to it, resolved as an eager read there, so each is a mention of the use's
    /// statement. In a quote's code the use's mark decides: unmarked, the registrations it sees
    /// within the code and then its key as a hole a `USING` fills; `$(…)`, what a use written
    /// where the quote is sees, captured; `\(…)`, the registrations it sees within the code and
    /// then its key as a `\` capture, which the `EVAL` running the code offers. Every registration
    /// must carry one ranking, and a use with no candidate is refused — except under a
    /// `USING … SCOPE` body, whose operand's registrations are candidates this builder does not
    /// read.
    fn candidates(
        &mut self,
        level: usize,
        statement: u32,
        node: &KExpression<'graph>,
        closed: bool,
    ) -> Result<(), ShapeError<'graph>> {
        let elements = node.cache().stored_key();
        let key = KeyElement::key(elements.iter().copied());
        let at = Position::statement(statement as usize);
        let reader = Reader {
            level,
            statement,
            class: MentionClass::Eager,
        };
        // The nearest root a mark is spent at: a quote's code, or a traced body.
        let root = (self.chain[..=level].iter())
            .rposition(|draft| draft.kind == ShapeKind::Code || draft.named.is_some());
        let code = root.filter(|root| self.chain[*root].kind == ShapeKind::Code);
        let written = root.and_then(|root| self.chain[root].named);
        let mark = (self.marking.filter(|_| !closed))
            .filter(|marking| marking.keys.is_none_or(|keys| keys.contains(&key)))
            .map(|marking| marking.mark);
        let mut candidates = BumpVec::new_in(self.scratch);
        let mut hole = None;
        let classes = match (mark, code) {
            // In a traced body a `\(…)` use lists as a written body's use does, through the body,
            // and a `$(…)` use lists where its quote is written.
            (Some(Mark::Built), None) if written.is_some() => {
                let listing = Listing {
                    level,
                    reader,
                    site: level,
                    at,
                    mark: Some(Mark::Built),
                    closed: false,
                };
                self.listed(listing, elements, node.source, &mut candidates)?
            }
            (Some(mark @ Mark::Written(_)), None) if let Some(written) = written => {
                let listing = Listing {
                    level,
                    reader,
                    site: written,
                    at: self.chain[written].end(),
                    mark: Some(mark),
                    closed: false,
                };
                self.listed(listing, elements, node.source, &mut candidates)?
            }
            (Some(Mark::Built), _) => {
                // The listing an unmarked use makes, which stops at the code root, less the
                // builtins: a `\(…)` lists none.
                let listing = Listing {
                    level,
                    reader,
                    site: level,
                    at,
                    mark: None,
                    closed: false,
                };
                let classes =
                    self.registered(listing, elements, node.source, &mut candidates, None)?;
                let open = BinderSymbol::Key(self.spelled(elements));
                let offered = self
                    .resolve(level, open, Some(Mark::Built), at, reader)
                    .expect("a quote's code leaves a `\\` key open");
                candidates.push(Candidate::Spread(offered));
                classes
            }
            // Code built alone has no site where it is written: the builtins at the key, then the
            // key bound at its entry to a list of functions, ranked as written.
            (Some(mark @ Mark::Written(_)), Some(0)) => {
                let listing = Listing {
                    level,
                    reader,
                    site: level,
                    at,
                    mark: None,
                    closed: true,
                };
                let classes = self.listed(listing, elements, node.source, &mut candidates)?;
                let open = BinderSymbol::Key(self.spelled(elements));
                let entry = self
                    .resolve(level, open, Some(mark), at, reader)
                    .expect("code built alone binds a `$` key at its entry");
                candidates.push(Candidate::Spread(entry));
                classes
            }
            (Some(mark @ Mark::Written(_)), Some(code)) => {
                let site = code - 1;
                let written_at = self.chain[site].boundary();
                let listing = Listing {
                    level,
                    reader,
                    site,
                    at: written_at,
                    mark: Some(mark),
                    closed: false,
                };
                self.listed(listing, elements, node.source, &mut candidates)?
            }
            // A key a `USING` filled: listed as an unmarked use lists it, its hole read through the
            // fill's binding in place of a hole — at code built alone, an entry capture.
            (Some(mark @ Mark::Filled(_)), Some(_)) => {
                let listing = Listing {
                    level,
                    reader,
                    site: level,
                    at,
                    mark: None,
                    closed,
                };
                let classes = self.listed(listing, elements, node.source, &mut candidates)?;
                let open = BinderSymbol::Key(self.spelled(elements));
                let filled = self
                    .resolve(level, open, Some(mark), at, reader)
                    .expect("a quote's code reads a filled key through its binding");
                candidates.push(Candidate::Spread(filled));
                classes
            }
            (Some(_), None) => unreachable!("a mark outside a quote is refused"),
            (None, _) => {
                let listing = Listing {
                    level,
                    reader,
                    site: level,
                    at,
                    mark: None,
                    closed,
                };
                let classes = self.listed(listing, elements, node.source, &mut candidates)?;
                if let Some(code) = code
                    && !closed
                {
                    let required = &mut self.chain[code].required;
                    if candidates.is_empty() && !required.contains(&key) {
                        required.push(key);
                    }
                    let open = BinderSymbol::Key(self.spelled(elements));
                    hole = Some(
                        self.resolve(level, open, None, at, reader)
                            .expect("a quote's code leaves its holes open"),
                    );
                }
                classes
            }
        };
        let surfaced = self.chain[..=level].iter().any(|draft| draft.surfaced);
        if candidates.is_empty() && hole.is_none() && !closed && !surfaced {
            return Err(ShapeError::NoCandidate {
                key: elements,
                at: node.source,
            });
        }
        let list = CandidateList {
            key,
            elements,
            classes,
            candidates: collect(self.brand.writer(), candidates.iter().copied()),
            hole,
        };
        let site = self.node_site(level, node);
        self.chain[level].candidates.push((site, list));
        Ok(())
    }

    /// The builtin overloads at the key `elements` spell, then — unless the listing is closed —
    /// each registration at the key a use at the listing's site sees, each resolved from its
    /// level through its mark: pushed onto `candidates`, and the ranking they share returned. Two
    /// rankings among them are refused at `source`.
    fn listed(
        &mut self,
        listing: Listing,
        elements: &'graph [KeyElement],
        source: SourceRef,
        candidates: &mut BumpVec<'x, Candidate>,
    ) -> Result<&'graph [u16], ShapeError<'graph>> {
        let key = KeyElement::key(elements.iter().copied());
        let before = candidates.len();
        candidates.extend(
            self.builtins
                .overloads(key)
                .map(|index| Candidate::One(Coordinate::Builtin(BuiltinIndex(index)))),
        );
        let classes = (candidates.len() > before).then(|| self.written(elements));
        self.registered(listing, elements, source, candidates, classes)
    }

    /// [`listed`](Self::listed)'s registrations: unless the listing is closed, each registration
    /// at the key a use at the listing's site sees, resolved from its level through its mark and
    /// pushed onto `candidates`. Returns the ranking they share with `classes`, the ranking of the
    /// candidates listed before them, or written order when none ranks the key. Two rankings among
    /// them are refused at `source`.
    fn registered(
        &mut self,
        listing: Listing,
        elements: &'graph [KeyElement],
        source: SourceRef,
        candidates: &mut BumpVec<'x, Candidate>,
        mut classes: Option<&'graph [u16]>,
    ) -> Result<&'graph [u16], ShapeError<'graph>> {
        let key = KeyElement::key(elements.iter().copied());
        let mut found = BumpVec::new_in(self.scratch);
        if !listing.closed {
            let draft = &self.chain[listing.site];
            let through = listing.mark == Some(Mark::Built);
            let own = (draft.closes(through), &draft.entries, listing.at);
            self.visible(own, listing.site, through, key, |seen| {
                if let Seen::Registration(entry) = seen {
                    found.push((entry.symbol, entry.classes, entry.surfaced.is_some()));
                }
                None::<()>
            });
        }
        for (symbol, theirs, surfaced) in found.iter().copied() {
            if classes.is_some_and(|classes| classes != theirs) {
                return Err(ShapeError::RankingDisagrees {
                    key: elements,
                    at: source,
                });
            }
            classes = Some(theirs);
            let name = BinderSymbol::Registration(symbol);
            let coordinate = self
                .resolve(
                    listing.level,
                    name,
                    listing.mark,
                    listing.at,
                    listing.reader,
                )
                .expect("a visible registration resolves");
            // A surfaced key holds the list of the functions the module offers there.
            candidates.push(match surfaced {
                true => Candidate::Spread(coordinate),
                false => Candidate::One(coordinate),
            });
        }
        Ok(classes.unwrap_or_else(|| self.written(elements)))
    }

    /// The key `elements` spell, its spelling recorded: a key a quote's code leaves open is named
    /// by the code's carried type, which renders it as written.
    fn spelled(&self, elements: &[KeyElement]) -> KeySymbol {
        self.symbols
            .record_key(elements.iter().map(|element| element.keyword()))
    }

    /// Written-order classes over the slots of `elements`.
    fn written(&self, elements: &[KeyElement]) -> &'graph [u16] {
        collect(
            self.brand.writer(),
            (0..slots(elements)).map(|class| class as u16),
        )
    }

    /// Resolve and record the mention of `name` at `part`.
    fn mention(
        &mut self,
        level: usize,
        statement: u32,
        part: &ExpressionPart<'graph>,
        name: BinderSymbol,
        state: State,
    ) -> Result<(), ShapeError<'graph>> {
        self.mention_through(level, statement, part, name, None, state, false)
    }

    /// [`mention`](Self::mention) of a name read through `mark`, which only a quote value's code
    /// may hold, recording whether the read is a call's `head`: the load's walk decides from the
    /// binder's type where a quantified function may be read.
    #[allow(clippy::too_many_arguments)]
    fn mention_through(
        &mut self,
        level: usize,
        statement: u32,
        part: &ExpressionPart<'graph>,
        name: BinderSymbol,
        mark: Option<Mark>,
        state: State,
        head: bool,
    ) -> Result<(), ShapeError<'graph>> {
        if mark.is_some() && !self.in_quote(level) {
            return Err(ShapeError::MarkOutsideQuote {
                at: self.part_source(level, statement, self.site(level, part)),
            });
        }
        let class = state.class();
        let at = match class {
            MentionClass::Eager => Position::statement(statement as usize),
            MentionClass::Deferred => self.chain[level].end(),
        };
        let site = self.site(level, part);
        let reader = Reader {
            level,
            statement,
            class,
        };
        let coordinate = match self.builtins.lookup(name) {
            Some(index) => Coordinate::Builtin(index),
            None => {
                self.resolve(level, name, mark, at, reader)
                    .ok_or_else(|| ShapeError::Unbound {
                        name,
                        at: self.part_source(level, statement, site),
                    })?
            }
        };
        let (landing, read) = self.lands(level, coordinate, reader);
        // A quantified function bound at composed code's entry is refused there unless every read
        // of it is a call's head.
        if let Lands::Entry { at, capture } = landing
            && !head
        {
            self.chain[at].captures[capture.0 as usize].source =
                CaptureSource::Entry { head: false };
        }
        let rooted = match landing {
            Lands::Binder { at: landed, .. } => {
                !(self.chain[landed + 1..=level].iter()).any(|draft| draft.kind == ShapeKind::Code)
            }
            _ => false,
        };
        self.chain[level].mentions.push(DraftMention {
            site,
            name,
            at,
            class,
            coordinate,
            landing,
            read,
            rooted,
            head,
        });
        Ok(())
    }

    /// Where `coordinate`, resolved for `reader`, lands — each capture followed to its source — and,
    /// where it lands at a binder, the statement of the binder's draft the read sits in and whether
    /// a callable lies between.
    fn lands(
        &self,
        level: usize,
        coordinate: Coordinate,
        reader: Reader,
    ) -> (Lands<usize>, Option<(u32, bool)>) {
        let landing =
            follow(self, level, coordinate, |_, _| ()).expect("a resolved read lands on the chain");
        let Lands::Binder { at, .. } = landing else {
            return (landing, None);
        };
        let statement = match at == reader.level {
            true => reader.statement,
            false => self.chain[at].current.0,
        };
        let crossed = (self.chain[at + 1..=reader.level].iter())
            .any(|draft| draft.kind == ShapeKind::Callable);
        (landing, Some((statement, crossed)))
    }

    /// `name` read through `mark` at `at` in the draft at `level`: a visible local, else outward —
    /// a capturing draft captures what it finds there, a block steps one activation out. A code
    /// draft is where a mark is spent: a `$` name resolves outward from it, unmarked, and every
    /// other name it does not bind stays an open hole or an open `\` mark of the code.
    fn resolve(
        &mut self,
        level: usize,
        name: BinderSymbol,
        mark: Option<Mark>,
        at: Position,
        reader: Reader,
    ) -> Option<Coordinate> {
        let draft = &self.chain[level];
        let kind = draft.kind;
        // Code built alone is the root a pinned mark belongs to: there it is its unpinned mark,
        // sharing the root's entry capture of that scope and name.
        let mark = match (kind, mark) {
            (ShapeKind::Code, Some(Mark::Written(scope))) if level == 0 => {
                Some(Mark::Written(scope.unpinned()))
            }
            (ShapeKind::Code, Some(Mark::Filled(scope))) if level == 0 => {
                Some(Mark::Filled(scope.unpinned()))
            }
            _ => mark,
        };
        let named = draft.named;
        if let Some(target) = resolve_here(draft.channels(), &draft.captures, name, mark, at) {
            if let Target::Local(slot) = target {
                self.edge(level, slot, reader);
            }
            return Some(Coordinate::Activation { hops: 0, target });
        }
        let outer = |builder: &mut Self, mark| {
            let parent = level.checked_sub(1)?;
            let at = builder.chain[parent].boundary();
            builder.resolve(parent, name, mark, at, reader)
        };
        // A traced body's holes and `\` marks fill from its parameters alone, a `\` one then from
        // the scope declaring it, and its `$` names resolve where its quote is written.
        let source = match (named, mark) {
            (Some(_), None) => return None,
            (Some(_), Some(Mark::Built)) => CaptureSource::Read(outer(self, None)?),
            (Some(written), Some(mark)) => {
                return self.written_at(level, written, name, mark, reader);
            }
            (None, _) => match (kind, mark) {
                (ShapeKind::Program, _) => return None,
                (ShapeKind::Block, _) => return Some(outer(self, mark)?.through_block()),
                (ShapeKind::Module, _) => {
                    let read = outer(self, mark)?;
                    if let Some(unlisted) = self.unlisted(level, name, read) {
                        self.chain[level].unlisted.get_or_insert(unlisted);
                    }
                    CaptureSource::Read(read)
                }
                (ShapeKind::Callable, _) => CaptureSource::Read(outer(self, mark)?),
                // Code built alone, composed at run time: its value carries each `$` and filled
                // binding, keyed by scope.
                (ShapeKind::Code, Some(mark)) if mark.is_bound() && level == 0 => {
                    CaptureSource::Entry { head: true }
                }
                // A pinned mark belongs to the root past every quote around it, so it keeps its mark
                // across this quote's boundary; an unpinned one is an ordinary name of the encloser.
                (ShapeKind::Code, Some(mark)) if mark.scope().is_some_and(|scope| scope.pinned) => {
                    CaptureSource::Read(outer(self, Some(mark))?)
                }
                (ShapeKind::Code, Some(Mark::Written(_) | Mark::Filled(_))) => {
                    CaptureSource::Read(outer(self, None)?)
                }
                (ShapeKind::Code, Some(Mark::Built)) => CaptureSource::Offered,
                (ShapeKind::Code, None) => CaptureSource::Hole,
            },
        };
        let captures = &mut self.chain[level].captures;
        captures.push(CaptureSpec { name, mark, source });
        Some(Coordinate::Activation {
            hops: 0,
            target: Target::Capture(CaptureSlot(captures.len() as u32 - 1)),
        })
    }

    /// `name`, read through `mark`, a `$` mark, in the traced body at `level`: resolved where its
    /// quote is written, in the draft at `written`, as the quote's own code resolves it, then
    /// captured down the chain to the body — each callable or module between capturing what the
    /// draft outside it reads, and each block stepping through. A capture is shared by its name,
    /// mark and source together, since two traced quotes may read one name at two bindings.
    fn written_at(
        &mut self,
        level: usize,
        written: usize,
        name: BinderSymbol,
        mark: Mark,
        reader: Reader,
    ) -> Option<Coordinate> {
        let at = self.chain[written].end();
        let mut read = self.resolve(written, name, None, at, reader)?;
        for between in written + 1..=level {
            read = match self.chain[between].kind {
                ShapeKind::Block => read.through_block(),
                kind @ (ShapeKind::Callable | ShapeKind::Module) => {
                    if kind == ShapeKind::Module
                        && let Some(unlisted) = self.unlisted(between, name, read)
                    {
                        self.chain[between].unlisted.get_or_insert(unlisted);
                    }
                    let spec = CaptureSpec {
                        name,
                        mark: Some(mark),
                        source: CaptureSource::Read(read),
                    };
                    let captures = &mut self.chain[between].captures;
                    let index = match captures.iter().position(|capture| *capture == spec) {
                        Some(index) => index,
                        None => {
                            captures.push(spec);
                            captures.len() - 1
                        }
                    };
                    Coordinate::Activation {
                        hops: 0,
                        target: Target::Capture(CaptureSlot(index as u32)),
                    }
                }
                ShapeKind::Program | ShapeKind::Code => unreachable!(
                    "a name read past a quote's code is a hole of it, so no traced body lies past \
                     one"
                ),
            };
        }
        Some(read)
    }

    /// The capture contract of `node`, a `MODULE` or `GROUP` binder of builtin shape `form`: its
    /// `OVER` list read entry by entry — a name, or a key written with `_` in each slot — or `None`
    /// where it writes none.
    fn over(
        &self,
        node: &KExpression<'graph>,
        form: &'static BuiltinShape,
    ) -> Result<Over<'graph>, ShapeError<'graph>> {
        let malformed = ShapeError::Malformed {
            form: form.id,
            at: node.source,
        };
        let Some((_, part)) = form
            .roles()
            .zip(node.parts)
            .find(|(role, _)| *role == Role::Captures)
        else {
            return Ok(Over {
                listed: None,
                at: node.source,
            });
        };
        let ExpressionPart::ListLiteral(items) = &part.value else {
            return Err(malformed);
        };
        let writer = self.brand.writer();
        let mut listed = BumpVec::with_capacity_in(items.len(), self.scratch);
        for item in items.iter() {
            let Some(item) = item.as_part() else {
                return Err(malformed);
            };
            let entry = match (needed_name(item), needed_key(item)) {
                (Some(name), _) => Listed::Name(name),
                (None, Some(run)) => {
                    let mut staged = BumpVec::new_in(self.scratch);
                    staged.extend(run);
                    Listed::Key(collect(writer, staged.iter().copied()))
                }
                (None, None) => return Err(malformed),
            };
            listed.push(entry);
        }
        Ok(Over {
            listed: Some(collect(writer, listed.iter().copied())),
            at: node.source,
        })
    }

    /// `name` as a diagnostic spells it — a registration by its key — where the module body at
    /// `level` may not capture it, read at `read` in the shape outside it. A body may capture a
    /// binding of the program's top level, read where it lives; an open hole, `\` mark or entry
    /// binding of a quote's code it sits in, which the code's own filling binds before it runs, as
    /// a builtin fills a keyworded hole; or one its `OVER` list names.
    fn unlisted(&self, level: usize, name: BinderSymbol, read: Coordinate) -> Option<BinderSymbol> {
        let landed = follow(self, level - 1, read, |_, _| ());
        let landed = match landed {
            Some(Lands::Binder { at, .. }) if self.is_top_level(at) => return None,
            Some(Lands::Hole { .. } | Lands::Offered { .. } | Lands::Entry { .. }) => return None,
            Some(Lands::Binder { at, .. }) => Some(at),
            Some(Lands::Builtin(_)) | None => None,
        };
        let listed = self.chain[level]
            .over
            .and_then(|over| over.listed)
            .unwrap_or(&[]);
        let lists_key = |key: KeySymbol| {
            listed.iter().any(|listed| {
                matches!(listed, Listed::Key(elements) if KeyElement::key(elements.iter().copied()) == key)
            })
        };
        match name {
            BinderSymbol::Registration(symbol) => {
                let entry = landed.and_then(|at| {
                    (self.chain[at].entries.registered.iter()).find(|entry| entry.symbol == symbol)
                });
                match entry {
                    Some(entry) if lists_key(entry.key) => None,
                    Some(entry) => Some(BinderSymbol::Key(self.spelled(entry.elements))),
                    None => Some(name),
                }
            }
            // A quote's code's keyworded hole, which its filler binds.
            BinderSymbol::Key(key) => (!lists_key(key)).then_some(name),
            name => (!listed.contains(&Listed::Name(name))).then_some(name),
        }
    }

    /// Whether the draft at `level` is the program's own top level, where a binding is bound once
    /// per program.
    fn is_top_level(&self, level: usize) -> bool {
        level == 0 && self.chain[0].kind == ShapeKind::Program
    }

    /// The draft and slot `name` is bound at, read from the module body at `level` as its first
    /// statement would read it — `None` where nothing binds it, or the walk meets a quote's code,
    /// whose free names are holes.
    fn bound_outside(&self, level: usize, name: BinderSymbol) -> Option<(usize, Slot)> {
        let mut at = level;
        while let Some(parent) = at.checked_sub(1) {
            at = parent;
            let draft = &self.chain[at];
            let names = draft.channels();
            if let Some(index) = names.find(name)
                && draft.boundary().sees(names.get(index))
            {
                return Some((at, Slot(index as u32)));
            }
            if matches!(draft.kind, ShapeKind::Program | ShapeKind::Code) {
                return None;
            }
        }
        None
    }

    /// Hold the module body at `level` to its capture contract once every statement is walked:
    /// capture each `OVER` entry the body did not read — a top-level one recorded by its binding,
    /// since the run reads it where it lives — and refuse the first outer name read but not listed.
    fn contract(&mut self, level: usize) -> Result<(), ShapeError<'graph>> {
        let Some(over) = self.chain[level].over else {
            return Ok(());
        };
        let unbound = |name| ShapeError::Unbound { name, at: over.at };
        let reader = Reader {
            level,
            statement: 0,
            class: MentionClass::Eager,
        };
        for entry in over.listed.unwrap_or(&[]) {
            match *entry {
                // One the body reads is captured already, under whatever mark it reads it through.
                Listed::Name(name)
                    if self.chain[level]
                        .captures
                        .iter()
                        .any(|capture| capture.name == name) => {}
                Listed::Name(name) => {
                    if let Some(index) = self.builtins.lookup(name) {
                        self.chain[level].listed_top.push(TopLevel::Builtin(index));
                        continue;
                    }
                    match self.bound_outside(level, name) {
                        Some((at, slot)) if self.is_top_level(at) => {
                            self.chain[level].listed_top.push(TopLevel::Root(slot));
                        }
                        Some(_) => {
                            self.resolve(level, name, None, Position::PARAMETER, reader);
                        }
                        None => return Err(unbound(name)),
                    }
                }
                Listed::Key(elements) => {
                    let key = KeyElement::key(elements.iter().copied());
                    let builtin = self.builtins.overloads(key);
                    for index in builtin.clone() {
                        self.chain[level]
                            .listed_top
                            .push(TopLevel::Builtin(BuiltinIndex(index)));
                    }
                    let parent = level - 1;
                    let draft = &self.chain[parent];
                    let own = (draft.closes(false), &draft.entries, draft.boundary());
                    let mut found = BumpVec::new_in(self.scratch);
                    self.visible(own, parent, false, key, |seen| {
                        if let Seen::Registration(entry) = seen {
                            found.push(BinderSymbol::Registration(entry.symbol));
                        }
                        None::<()>
                    });
                    if found.is_empty() && builtin.is_empty() {
                        return Err(unbound(BinderSymbol::Key(key)));
                    }
                    for name in found.iter().copied() {
                        match self.bound_outside(level, name) {
                            Some((at, slot)) if self.is_top_level(at) => {
                                self.chain[level].listed_top.push(TopLevel::Root(slot));
                            }
                            _ => {
                                self.resolve(level, name, None, Position::PARAMETER, reader);
                            }
                        }
                    }
                }
            }
        }
        let draft = &mut self.chain[level];
        draft.listed_top.sort_unstable();
        draft.listed_top.dedup();
        match draft.unlisted {
            Some(name) => Err(ShapeError::Unlisted { name, at: over.at }),
            None => Ok(()),
        }
    }

    /// Whether the draft at `level` is a quote value's code or a traced body, or lies inside one —
    /// where a mark may be written.
    fn in_quote(&self, level: usize) -> bool {
        self.chain[..=level]
            .iter()
            .any(|draft| draft.kind == ShapeKind::Code || draft.named.is_some())
    }

    /// Record that the binder of the reading path's statement at `level` reads `slot`.
    fn edge(&mut self, level: usize, slot: Slot, reader: Reader) {
        let draft = &mut self.chain[level];
        let (statement, class) = if level == reader.level {
            (reader.statement, reader.class)
        } else {
            draft.current
        };
        draft.reads.push((statement, slot));
        if let Some(binder) = draft.statement_binders[statement as usize].first() {
            draft.edges.push((binder, slot, class));
        }
    }

    /// The components pass: condense, refuse an eager cycle, settle each nested draft's captures
    /// of a fellow member as edges, and seal the nested drafts.
    fn components(&mut self, draft: &mut Draft<'graph, 'x>) -> Result<(), ShapeError<'graph>> {
        let scratch = self.scratch;
        let count = draft.channels().len();
        // A statement's binders are one component: each reads the next and the last the first, as
        // deferred edges, since none of them is a mention.
        for binders in draft.statement_binders.iter() {
            let slots = &binders.slots[..binders.len as usize];
            if slots.len() > 1 {
                for (index, binder) in slots.iter().enumerate() {
                    let next = slots[(index + 1) % slots.len()];
                    draft.edges.push((*binder, next, MentionClass::Deferred));
                }
            }
        }
        // Compressed rows: `offsets[i]..offsets[i + 1]` of `targets` are the slots binder `i` reads.
        let mut offsets: BumpVec<'x, usize> = BumpVec::with_capacity_in(count + 1, scratch);
        offsets.resize(count + 1, 0);
        for (binder, _, _) in draft.edges.iter() {
            offsets[binder.index() + 1] += 1;
        }
        for index in 0..count {
            offsets[index + 1] += offsets[index];
        }
        let mut fill = BumpVec::with_capacity_in(count, scratch);
        fill.extend_from_slice(&offsets[..count]);
        let mut targets: BumpVec<'x, usize> = BumpVec::with_capacity_in(draft.edges.len(), scratch);
        targets.resize(draft.edges.len(), 0);
        for (binder, bound, _) in draft.edges.iter() {
            let at = &mut fill[binder.index()];
            targets[*at] = bound.index();
            *at += 1;
        }
        let mut borrowed: BumpVec<'x, &[usize]> = BumpVec::with_capacity_in(count, scratch);
        borrowed.extend((0..count).map(|index| &targets[offsets[index]..offsets[index + 1]]));
        let condensed = strongly_connected_components(scratch, &borrowed);

        draft.component_of.resize(count, ComponentIndex(0));
        for (index, mut members) in condensed.into_iter().enumerate() {
            members.sort_unstable();
            let start = draft.members.len() as u32;
            for member in members.iter() {
                draft.component_of[*member] = ComponentIndex(index as u32);
                draft.members.push(Slot(*member as u32));
            }
            draft.components.push(DraftComponent {
                start,
                len: members.len() as u32,
                deferred_only: true,
                cyclic: false,
            });
        }
        for (binder, bound, class) in draft.edges.iter() {
            let component = &mut draft.components[draft.component_of[binder.index()].index()];
            if draft.component_of[binder.index()] != draft.component_of[bound.index()] {
                continue;
            }
            component.cyclic |= binder == bound || component.len > 1;
            if *class == MentionClass::Eager {
                component.deferred_only = false;
            }
        }
        let refused = (0..draft.components.len())
            .map(|index| ComponentIndex(index as u32))
            .filter(|component| {
                let component = draft.components[component.index()];
                component.cyclic && !component.deferred_only
            })
            .min_by_key(|component| {
                draft
                    .members_of(*component)
                    .iter()
                    .map(|slot| draft.channels().get(slot.index()))
                    .min()
            });
        if let Some(component) = refused {
            let first = draft
                .members_of(component)
                .iter()
                .map(|slot| draft.channels().get(slot.index()))
                .min()
                .expect("a component has members");
            // A parameter reads nothing, so it is never on a cycle.
            let statement = first
                .0
                .checked_sub(1)
                .expect("a cyclic member binds a statement");
            // The member names and keys are written to program storage, where the shape would have
            // gone.
            let mut members = BumpVec::new_in(scratch);
            let mut definitions = BumpVec::new_in(scratch);
            for slot in draft.members_of(component) {
                match draft.channels().name(slot.index()) {
                    BinderSymbol::Registration(symbol) => definitions.extend(
                        draft
                            .entries
                            .registered
                            .iter()
                            .filter(|entry| entry.symbol == symbol)
                            .map(|entry| entry.elements),
                    ),
                    name => members.push(name),
                }
            }
            let writer = self.brand.writer();
            return Err(ShapeError::EagerCycle {
                members: collect(writer, members.iter().copied()),
                definitions: collect(writer, definitions.iter().copied()),
                at: draft.nodes[statement as usize].source,
            });
        }

        for (_, child) in draft.children.iter_mut() {
            let binder = draft.statement_binders[child.parent_statement as usize].first();
            let at = draft.nodes[child.parent_statement as usize].source;
            for capture in child.captures.iter_mut() {
                let CaptureSource::Read(Coordinate::Activation {
                    hops: 0,
                    target: Target::Local(bound),
                }) = capture.source
                else {
                    continue;
                };
                let component = draft.component_of[bound.index()];
                if binder.is_some_and(|binder| draft.component_of[binder.index()] == component) {
                    let members = draft.components[component.index()].run(&draft.members);
                    let index = members
                        .binary_search(&bound)
                        .expect("a slot sits in its own component");
                    if child.composing {
                        return Err(ShapeError::SpliceInKnot { at });
                    }
                    capture.source = CaptureSource::Member {
                        component,
                        index: index as u32,
                    };
                }
            }
        }
        Ok(())
    }

    /// The units pass: one unit per component whose members are not all parameters, keyed by its
    /// lowest statement, and one per statement that binds nothing, keyed by that statement; each
    /// unit waits on the units binding a slot it reads. The units are emitted in the smallest-key
    /// order that respects every wait, so independent units come out as they are written. Every
    /// read, wait and count is scratch: the shape keeps only the order.
    fn units(&self, draft: &mut Draft<'graph, 'x>) {
        let scratch = self.scratch;
        let statements = draft.statements as usize;
        let channels = draft.channels();
        // The unit each statement belongs to, and the key-ordered works: a statement belongs to
        // its binder's component's unit, or to a unit of its own.
        let mut component_key: BumpVec<'x, Option<u32>> =
            BumpVec::with_capacity_in(draft.components.len(), scratch);
        component_key.resize(draft.components.len(), None);
        for (slot, component) in draft.component_of.iter().enumerate() {
            if let Some(statement) = channels.get(slot).0.checked_sub(1) {
                let key = &mut component_key[component.index()];
                *key = Some(key.map_or(statement, |key| key.min(statement)));
            }
        }
        // A unit's key is a statement, and no two units share one, so a run indexed by statement
        // orders them.
        let mut by_key: BumpVec<'x, Option<UnitWork>> =
            BumpVec::with_capacity_in(statements, scratch);
        by_key.resize(statements, None);
        for (component, key) in component_key.iter().enumerate() {
            if let Some(key) = key {
                by_key[*key as usize] = Some(UnitWork::Component(ComponentIndex(component as u32)));
            }
        }
        for (statement, binders) in draft.statement_binders.iter().enumerate() {
            if binders.is_empty() {
                by_key[statement] = Some(UnitWork::Statement(statement as u32));
            }
        }
        let mut works: BumpVec<'x, UnitWork> = BumpVec::with_capacity_in(statements, scratch);
        let mut unit_of_key: BumpVec<'x, u32> = BumpVec::with_capacity_in(statements, scratch);
        unit_of_key.resize(statements, u32::MAX);
        for (key, work) in by_key.iter().enumerate() {
            if let Some(work) = work {
                unit_of_key[key] = works.len() as u32;
                works.push(*work);
            }
        }
        let unit_of_statement = |statement: u32| match draft.statement_binders[statement as usize]
            .first()
        {
            Some(binder) => {
                let component = draft.component_of[binder.index()];
                let key = component_key[component.index()].expect("a binder's component has a key");
                unit_of_key[key as usize]
            }
            None => unit_of_key[statement as usize],
        };
        let unit_of_slot = |slot: Slot| {
            let component = draft.component_of[slot.index()];
            component_key[component.index()].map(|key| unit_of_key[key as usize])
        };
        // The work running each statement and binding each slot, before any is emitted.
        let mut statement_works: BumpVec<'x, u32> = BumpVec::with_capacity_in(statements, scratch);
        statement_works.extend((0..statements as u32).map(unit_of_statement));
        let mut slot_works: BumpVec<'x, Option<u32>> =
            BumpVec::with_capacity_in(channels.len(), scratch);
        slot_works.extend((0..channels.len()).map(|slot| unit_of_slot(Slot(slot as u32))));
        // `(waited on, waiter)`, one per wait — duplicates only raise a count they also lower. The
        // reads are acyclic: a cycle among bindings is one component.
        let mut waits: BumpVec<'x, (u32, u32)> = BumpVec::new_in(scratch);
        for (statement, slot) in draft.reads.iter() {
            let waiter = unit_of_statement(*statement);
            if let Some(bound) = unit_of_slot(*slot)
                && bound != waiter
            {
                waits.push((bound, waiter));
            }
        }
        waits.sort_unstable();
        // Per unit: the waits outstanding.
        let mut pending: BumpVec<'x, u32> = BumpVec::with_capacity_in(works.len(), scratch);
        pending.resize(works.len(), 0);
        for (_, waiter) in waits.iter() {
            pending[*waiter as usize] += 1;
        }
        // Per work, where it is emitted: `None` until it is.
        let mut emitted: BumpVec<'x, Option<u32>> = BumpVec::with_capacity_in(works.len(), scratch);
        emitted.resize(works.len(), None);
        let last = statements
            .checked_sub(1)
            .map(|last| unit_of_statement(last as u32));
        let mut cursor = 0;
        while draft.units.len() < works.len() {
            let unit = (cursor..works.len())
                .find(|unit| emitted[*unit].is_none() && pending[*unit] == 0)
                .expect("the reads are acyclic, so some unit is always ready");
            emitted[unit] = Some(draft.units.len() as u32);
            draft.units.push(Unit {
                work: works[unit],
                last: last == Some(unit as u32),
            });
            cursor = unit + 1;
            let first = waits.partition_point(|(bound, _)| (*bound as usize) < unit);
            for (bound, waiter) in waits[first..].iter() {
                if *bound as usize != unit {
                    break;
                }
                pending[*waiter as usize] -= 1;
                if pending[*waiter as usize] == 0 {
                    cursor = cursor.min(*waiter as usize);
                }
            }
        }
        let placed = |work: u32| {
            UnitIndex::of_run(emitted[work as usize].expect("every unit is emitted") as usize)
        };
        draft
            .unit_of_statement
            .extend(statement_works.iter().map(|work| placed(*work)));
        draft
            .unit_of_slot
            .extend((slot_works.iter()).map(|work| work.map_or(UnitIndex::ENTRY, placed)));
    }

    /// Lay a finished draft down in program storage, its nested drafts first; `form` is the node
    /// holding a callable draft's body.
    fn seal(
        &mut self,
        mut draft: Draft<'graph, 'x>,
        around: &[Sealing<'_>],
    ) -> &'graph BodyShape<'graph> {
        let writer = self.brand.writer();
        // The nested drafts take the segments before this one's, in program order: a frontier's
        // cut (`Cut`) rests on segments falling from the root inward along a chain.
        let segment = Segment(self.next_segment.get() + draft.descendants);
        let children = std::mem::replace(&mut draft.children, BumpVec::new_in(self.scratch));
        let mut chain = BumpVec::with_capacity_in(around.len() + 1, self.scratch);
        chain.extend_from_slice(around);
        chain.push(Sealing {
            segment,
            component_of: &draft.component_of,
            statement_binders: &draft.statement_binders,
        });
        let mut nested = BumpVec::with_capacity_in(children.len(), self.scratch);
        // The children are drafted statement by statement, so each statement's are one run.
        let mut nested_starts =
            BumpVec::with_capacity_in(draft.statements as usize + 1, self.scratch);
        let mut nested_parents = BumpVec::with_capacity_in(children.len(), self.scratch);
        for (site, child) in children {
            debug_assert!(
                child.parent_statement < draft.statements
                    && nested_starts.len() <= child.parent_statement as usize + 1,
                "children are drafted in statement order"
            );
            while nested_starts.len() <= child.parent_statement as usize {
                nested_starts.push(nested.len() as u32);
            }
            let statement = child.parent_statement;
            let mut child = child;
            child.it_received = (child.scrutinee)
                .is_some_and(|scrutinee| threaded::received(&draft, around.len(), scrutinee));
            let sealed = self.seal(child, &chain);
            nested_parents.push((sealed.segment, statement));
            nested.push((site, sealed));
        }
        debug_assert!(
            (nested.iter().map(|(_, sealed)| sealed.segment))
                .chain([segment])
                .is_sorted_by(|one, next| one < next),
            "a body's nested bodies take the segments before its own, in program order"
        );
        nested_starts.resize(draft.statements as usize + 1, nested.len() as u32);
        // A site is numbered in program order, so the children, drafted in program order, are
        // sorted already.
        let nested = Keyed::from_sorted(collect(writer, nested.iter().copied()));
        // The walk pushes mentions in program order, which ascends by site as the parser lays a
        // body's parts in that order; the sort is what `spelled_paths`'s search over them rests on.
        draft.mentions.sort_unstable_by_key(|mention| mention.site);
        let mut mentions = BumpVec::with_capacity_in(draft.mentions.len(), self.scratch);
        mentions.extend(draft.mentions.iter().map(|mention| {
            let lands = mention.landing.map(|level| chain[level].segment);
            let fellow = match (mention.landing, mention.read) {
                (Lands::Binder { at, slot }, Some((statement, false))) => {
                    chain[at].fellows(statement, slot)
                }
                _ => false,
            };
            Mention {
                site: mention.site,
                name: mention.name,
                at: mention.at,
                class: mention.class,
                coordinate: mention.coordinate,
                lands,
                fellow,
                head: mention.head,
            }
        }));
        let spelled = self.spelled_paths(&draft, &chain);
        // A tail arm handing on an `it` its body built threads its `MATCH`'s scrutinee.
        let threads_it = nested.iter().any(|(_, child)| {
            let it = child.slot(BinderSymbol::Value(IMPLICIT.it.symbol()));
            child.arm().is_some_and(|arm| arm.tail)
                && it.is_some_and(|(slot, _)| child.threaded().binary_search(&slot).is_ok())
        });
        let (threaded, threaded_parts) =
            threaded::threaded(&draft, around.len(), threads_it, self.scratch);
        drop(chain);
        let mentions = Keyed::from_sorted(collect(writer, mentions.iter().copied()));
        let mut offers = draft.offers;
        let offers = Keyed::sorted(writer, &mut offers);
        let channels = Channels::new(&draft.values, &draft.types, &draft.registrations);
        let mut registrations =
            BumpVec::with_capacity_in(draft.entries.registered.iter().len(), self.scratch);
        registrations.extend(draft.entries.registered.iter().map(|entry| {
            let index = channels
                .find(BinderSymbol::Registration(entry.symbol))
                .expect("a registration has its slot");
            Registration {
                slot: Slot(index as u32),
                key: entry.key,
                elements: entry.elements,
                classes: entry.classes,
                which: entry.which,
                surfaced: entry.surfaced,
            }
        }));
        registrations.sort_unstable_by_key(|registration| registration.slot);
        let registrations = collect(writer, registrations.iter().copied());
        let base = draft.values.len() + draft.types.len();
        debug_assert!(
            (registrations.iter().enumerate()).all(|(at, held)| held.slot.index() == base + at),
            "the registration channel is the run's last"
        );
        let binders = writer.fill(draft.binders.len(), |index| {
            let found = draft.binders[index];
            Binder {
                birth: found.birth.map(|site| {
                    let (_, body) = nested.get(site).expect("a birth's body is a nested shape");
                    (site, *body)
                }),
                rhs: found.rhs,
                annotation: found.annotation,
                declaration: found.declaration,
                registration: index.checked_sub(base).map(|at| &registrations[at]),
            }
        });
        let mut candidates = draft.candidates;
        let candidates = Keyed::sorted(writer, &mut candidates);
        let mut required = draft.required;
        required.sort_unstable();
        // Recorded as the walk meets them, in program order, which is site order.
        let recorded = &draft.type_expressions;
        let type_expressions = Keyed::from_sorted(writer.fill(recorded.len(), |index| {
            let recorded = recorded[index];
            TypeExpression {
                site: draft.sites.site(recorded.part),
                part: recorded.part,
                statement: recorded.statement,
                guard: recorded.guard,
                clause: recorded.clause,
            }
        }));
        let holds = self.unit_holds(
            (&draft.unit_of_slot, &draft.unit_of_statement),
            draft.units.len(),
            spelled,
            &type_expressions,
        );
        let mut spelled_at = BumpVec::with_capacity_in(spelled.len(), self.scratch);
        spelled_at.extend(
            (spelled.iter().zip(0u32..)).map(|(path, at)| (draft.sites.site(path.part), at)),
        );
        let spelled_at = Keyed::sorted(writer, &mut spelled_at);
        let members = collect(writer, draft.members.iter().copied());
        let mut components = BumpVec::with_capacity_in(draft.components.len(), self.scratch);
        components.extend(draft.components.iter().map(|component| Component {
            members: component.run(members),
            deferred_only: component.deferred_only,
            cyclic: component.cyclic,
        }));
        debug_assert_eq!(segment.0, self.next_segment.get());
        self.next_segment.set(segment.0 + 1);
        let names = Channels::new(
            collect(writer, draft.values.iter().copied()),
            collect(writer, draft.types.iter().copied()),
            collect(writer, draft.registrations.iter().copied()),
        );
        // Each head read's hidden slot, which the frame fills from the read's parameter.
        let mut head_reads = BumpVec::new_in(self.scratch);
        if let Some((signature, ret)) = draft.form.and_then(callable_head) {
            head_reads.extend(read_head_reads(signature, ret, self.scratch).iter().map(
                |(parameter, read)| {
                    let hidden = TypeSymbol::head_read(*parameter, *read);
                    let slot = names
                        .find(BinderSymbol::Type(hidden))
                        .expect("a callable's body declares each head read's hidden slot");
                    HeadReadSlot {
                        slot: Slot(slot as u32),
                        parameter: *parameter,
                        read: *read,
                    }
                },
            ));
        }
        let shape = resident(
            writer,
            BodyShape {
                kind: draft.kind,
                segment,
                names,
                head_reads: collect(writer, head_reads.iter().copied()),
                body: draft.body,
                sites: draft.sites,
                group_frame: draft.frame,
                held: draft.held,
                entered_at: draft.entered_at,
                component_of: collect(writer, draft.component_of.iter().copied()),
                components: collect(writer, components.iter().copied()),
                mentions,
                captures: collect(writer, draft.captures.iter().copied()),
                over: draft.over.and_then(|over| over.listed),
                listed_top: collect(writer, draft.listed_top.iter().copied()),
                code: draft.code,
                top_captures: collect(writer, draft.top_captures.iter().copied()),
                nested,
                form: draft.form,
                binders,
                units: collect(writer, draft.units.iter().copied()),
                unit_of_slot: collect(writer, draft.unit_of_slot.iter().copied()),
                unit_of_statement: collect(writer, draft.unit_of_statement.iter().copied()),
                statement_slots: collect(
                    writer,
                    (draft.statement_binders.iter()).map(|binders| collect(writer, binders.iter())),
                ),
                holds,
                nested_starts: collect(writer, nested_starts.iter().copied()),
                threaded: collect(writer, threaded.iter().copied()),
                threaded_parts: collect(writer, threaded_parts.iter().copied()),
                arm: draft.arm,
                code_type: draft.code_type,
                refusal: draft.refusal,
                composing: draft.composing,
                deferred: draft.deferred,
                offers,
                registrations,
                rankings: collect(writer, draft.entries.rankings.iter().copied()),
                candidates,
                required: collect(writer, required.iter().copied()),
                type_expressions,
                spelled,
                spelled_at,
            },
        );
        debug_assert_eq!(
            self.sealed.len(),
            segment.index() as usize,
            "a shape seals at its segment"
        );
        self.sealed.push(shape);
        self.parents.push(None);
        for (child, statement) in nested_parents.iter() {
            self.parents[child.index() as usize] = Some((segment, *statement));
        }
        shape
    }
}

impl<'graph> Builder<'graph, '_, '_> {
    /// What each unit holds, the entry's first, from the unit binding each slot and running each
    /// statement among `runs` units past the entry: the statements it runs, the slots it binds, and
    /// the paths and type expressions of those statements.
    fn unit_holds(
        &self,
        (of_slot, of_statement): (&[UnitIndex], &[UnitIndex]),
        runs: usize,
        spelled: &[SpelledPath<'graph>],
        expressions: &Keyed<'graph, TypeExpression<'graph>>,
    ) -> &'graph [UnitHolds<'graph>] {
        let (brand, scratch) = (self.brand, self.scratch);
        let units = runs + 1;
        let running = |statement: u32| {
            (of_statement.get(statement as usize)).map(|unit| unit.index() as usize)
        };
        let statements = Grouped::lay(brand, scratch, units, {
            (of_statement.iter().zip(0u32..))
                .map(|(unit, statement)| (Some(unit.index() as usize), statement))
        });
        let slots = Grouped::lay(brand, scratch, units, {
            (of_slot.iter().zip(0u32..))
                .map(|(unit, slot)| (Some(unit.index() as usize), Slot(slot)))
        });
        let paths = Grouped::lay(brand, scratch, units, {
            (spelled.iter().zip(0u32..)).map(|(path, at)| (running(path.statement), at))
        });
        // Sorted by site, the expressions are in program order.
        let typed = Grouped::lay(brand, scratch, units, {
            (expressions.iter().zip(0u32..)).map(|(each, at)| (running(each.statement), at))
        });
        collect(
            brand.writer(),
            (0..units).map(|unit| UnitHolds {
                statements: statements.of(unit),
                slots: slots.of(unit),
                spelled: paths.of(unit),
                expressions: typed.of(unit),
            }),
        )
    }

    /// Each path `draft`'s types spell, beside its statement and its identity: its root's landing on
    /// the chain, or the expression written in place in its shape, its member chain and its label. A root
    /// landing anywhere else — past a quote's code, at a hole — names no identity.
    fn spelled_paths(
        &self,
        draft: &Draft<'graph, '_>,
        chain: &[Sealing<'_>],
    ) -> &'graph [SpelledPath<'graph>] {
        let writer = self.brand.writer();
        let mut spelled = BumpVec::with_capacity_in(draft.path_spellings.len(), self.scratch);
        for (part, statement) in draft.path_spellings.iter().copied() {
            let (ExpressionPart::Expression(node) | ExpressionPart::SigiledTypeExpr(node)) = part
            else {
                unreachable!("the builder records a path's node");
            };
            let spelling = path_spelling(node, self.scratch).expect("a recorded path spells one");
            let root = match spelling.root {
                SpelledRoot::Inline(root) => Some(Root::Inline {
                    body: chain.last().expect("the chain ends at the draft").segment,
                    site: draft.sites.site(root),
                    statement,
                }),
                SpelledRoot::Name(root) => {
                    let site = draft.sites.site(root);
                    (draft
                        .mentions
                        .binary_search_by_key(&site, |mention| mention.site)
                        .ok())
                    .map(|at| draft.mentions[at])
                    .and_then(|mention| match mention.landing {
                        Lands::Binder { at, slot } if mention.rooted => {
                            Some(Root::Binder(TreeBinder::at_slot(chain[at].segment, slot)))
                        }
                        _ => None,
                    })
                }
            };
            let id = root.map(|root| PathId {
                root,
                chain: collect(writer, spelling.chain.iter().copied()),
                label: spelling.label,
            });
            spelled.push(SpelledPath {
                part,
                statement,
                id,
            });
        }
        collect(writer, spelled.iter().copied())
    }
}

/// Whether an expression shape's type parts are typed with the callable it births or the binder it
/// declares, rather than each as a type expression of its own: a signature, a head, a `FOR ALL`
/// group, a declared name or definition, or a callable body. An annotated `LET`'s type is the one
/// its value is held to, a type expression of its own.
fn types_with_its_binder(form: &BuiltinShape) -> bool {
    form.id != BuiltinShapeId::LetAnnotated
        && form.roles().any(|role| {
            matches!(
                role,
                Role::Signature | Role::Head | Role::Quantifiers | Role::Name | Role::Definition(_)
            ) || role.is_callable()
        })
}

/// Whether `part`, a member read's operand, is a name or a member chain rooted at one (`m`,
/// `m.inner`): a path the type channel reads by name. Any other root is a value expression.
fn rooted_at_name(part: &ExpressionPart<'_>) -> bool {
    match part {
        ExpressionPart::Identifier(_) | ExpressionPart::MarkedName(..) => true,
        ExpressionPart::Expression(node) => match (node.cache().builtin_shape(), node.parts) {
            (Some(form), [_, operand, _]) if form.id == BuiltinShapeId::Attribute => {
                rooted_at_name(&operand.value)
            }
            (None, [only]) => rooted_at_name(&only.value),
            _ => false,
        },
        _ => false,
    }
}

/// The right-hand side of `node`'s statement, where its builtin shape binds one.
fn rhs_of<'graph>(node: &KExpression<'graph>) -> Option<&'graph ExpressionPart<'graph>> {
    let spine = node.statement_spine();
    let form = spine.cache().builtin_shape()?;
    form.roles()
        .zip(spine.parts)
        .find(|(role, _)| *role == Role::Rhs)
        .map(|(_, part)| &part.value)
}

/// The type part of `node`'s statement where it is a `LET <name> <type> = <value>`: what each
/// binder the statement writes is annotated with.
fn annotation_of<'graph>(node: &KExpression<'graph>) -> Option<&'graph ExpressionPart<'graph>> {
    let spine = node.statement_spine();
    let form = spine.cache().builtin_shape()?;
    if form.id != BuiltinShapeId::LetAnnotated {
        return None;
    }
    form.roles()
        .zip(spine.parts)
        .find(|(role, _)| *role == Role::TypeExpression)
        .map(|(_, part)| &part.value)
}

// The drafts on the chain, by level. A member edge is set as a draft's components are found, once
// it has left the chain, so no draft on it holds one.
impl CaptureChain for Builder<'_, '_, '_> {
    type At = usize;

    fn outward(&self, level: usize, hops: u32) -> Option<usize> {
        level.checked_sub(hops as usize)
    }

    fn capture_source(&self, level: usize, capture: CaptureSlot) -> CaptureSource {
        self.chain[level].captures[capture.index()].source
    }

    fn member(&self, _: usize, _: ComponentIndex, _: u32) -> Slot {
        unreachable!("a member edge is set once its draft leaves the chain")
    }
}

/// Items laid grouped by the unit each belongs to, each group in the order the items came.
struct Grouped<'graph, 'x, T> {
    items: &'graph [T],
    /// Where each unit's group starts, then the end.
    starts: BumpVec<'x, usize>,
}

impl<'graph, 'x, T: Copy> Grouped<'graph, 'x, T> {
    /// Lay `items`, each beside its unit among `units`; an item of no unit is dropped.
    fn lay(
        brand: ProgramBrand<'graph>,
        scratch: BumpAllocator<'x>,
        units: usize,
        items: impl Iterator<Item = (Option<usize>, T)>,
    ) -> Self {
        let mut keyed = BumpVec::new_in(scratch);
        keyed.extend(items.filter_map(|(unit, item)| Some((unit?, item))));
        // Stable, so a group keeps the items' order.
        keyed.sort_by_key(|(unit, _)| *unit);
        let mut starts = BumpVec::with_capacity_in(units + 1, scratch);
        for unit in 0..=units {
            starts.push(keyed.partition_point(|(held, _)| *held < unit));
        }
        Grouped {
            items: collect(brand.writer(), keyed.iter().map(|(_, item)| *item)),
            starts,
        }
    }

    /// The group of `unit`.
    fn of(&self, unit: usize) -> &'graph [T] {
        &self.items[self.starts[unit]..self.starts[unit + 1]]
    }
}
