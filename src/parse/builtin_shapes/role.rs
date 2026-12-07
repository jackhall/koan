//! What one part of a builtin shape is to name resolution.
//!
//! A part's role decides whether a name in it is a mention at all, and how the mention's class
//! moves on the way down — see
//! [scope/README.md § Visibility](../../scope/README.md#visibility). Every
//! [`BUILTIN_SHAPES`](super::BUILTIN_SHAPES) element carries its own role, so a shape added to the
//! table gives its parts roles where it is spelled.

use crate::parse::ast::ExpressionPart;
use crate::symbols::BinderSymbol;

/// What one part of a builtin shape is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// A fixed token of the shape.
    Keyword,
    /// The binder's own name, or a `VAL`'s member name: declared, not read.
    Name,
    /// A binding's right-hand side: classification starts here.
    Rhs,
    /// A slot whose value the shape needs where it runs.
    Argument,
    /// A type expression, read where the shape runs.
    TypeExpression,
    /// A `FN`'s `:{…}` schema: names declared by the body, types read where the shape runs.
    Signature,
    /// An `EXPR` head: a quote whose names the body declares as parameters, with the types read
    /// where the shape runs.
    Head,
    /// A `FOR ALL` group: a list of name quotes, or a dict of name quotes to bound quotes — type
    /// parameters the body declares.
    Quantifiers,
    /// A `MODULE` or `GROUP` body's `OVER` list: a list of quotes, each a name or a key, read as
    /// written and never as a mention.
    Captures,
    /// A body that is its own body shape.
    Body(BodyKind),
    /// A dict of guard quotes to arm quotes, each arm a block shape.
    Branches(Heads),
    /// A type declaration's definition, after the `=`: a constructor context whose own symbols and
    /// declarations are not mentions.
    Definition(DefinitionKind),
    /// A quoted symbol: data, never read.
    Data,
    /// A field label: a bare name is the label itself; any other part is evaluated.
    Field,
    /// A part of a shape the builder does not resolve.
    Unsupported,
}

/// How the shape builder reads one part of a builtin shape. A part that runs later, conditionally
/// or never is a quote, except a callable's body, which is code: a quote or a part evaluated to
/// code; one that declares, or runs where it is written, once, is bare; one that names things as
/// data is a container of quotes; every other part is evaluated.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reading {
    /// A written quote.
    Quote,
    /// A callable's body: a written quote, or an evaluated part whose value is code.
    Code,
    /// Bare syntax that declares, or runs where it is written, once.
    Bare,
    /// A bare list or dict literal whose every element is a written quote.
    Container,
    /// A bare name is read as written; any other part is evaluated.
    Label,
    /// Evaluated where the shape runs.
    Evaluated,
}

impl Role {
    /// How the builder reads a part under this role — the one authority the builder and the
    /// operator claims scan ask, so no position list sits beside the table.
    pub const fn reading(self) -> Reading {
        match self {
            Role::Body(BodyKind::Excepted) => Reading::Quote,
            Role::Body(kind) => match kind.is_callable() {
                true => Reading::Code,
                false => Reading::Bare,
            },
            Role::Head | Role::Data => Reading::Quote,
            Role::Definition(DefinitionKind::Plain)
            | Role::Name
            | Role::TypeExpression
            | Role::Keyword => Reading::Bare,
            Role::Branches(_)
            | Role::Quantifiers
            | Role::Captures
            | Role::Definition(DefinitionKind::Union | DefinitionKind::Members) => {
                Reading::Container
            }
            Role::Field => Reading::Label,
            Role::Argument | Role::Rhs | Role::Signature | Role::Unsupported => Reading::Evaluated,
        }
    }

    /// Whether the part is a callable's body.
    pub const fn is_callable(self) -> bool {
        match self {
            Role::Body(kind) => kind.is_callable(),
            _ => false,
        }
    }

    /// The label a part under this role is read as: a bare name under `Field`, the label itself.
    /// `None` for every other part, which is evaluated.
    pub fn label_reads(self, part: &ExpressionPart<'_>) -> Option<BinderSymbol> {
        match (self, part) {
            (Role::Field, ExpressionPart::Identifier(name)) => Some(BinderSymbol::Value(*name)),
            (Role::Field, ExpressionPart::Type(name)) => Some(BinderSymbol::Type(*name)),
            _ => None,
        }
    }
}

/// What a body slot opens, and the parameters it declares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BodyKind {
    /// A `FN` or `EXPR` body: the signature's parameters.
    Lambda,
    /// A binary `OP` body: `left` and `right`.
    Operator,
    /// A `UNARY OP` body: `operands`.
    UnaryOperator,
    /// A `MODULE` or `GROUP` body: no parameters, an eager context.
    Module,
    /// A `USING` body: a block whose parameters are the names its operand surfaces.
    Surfaced,
    /// An `EVAL … EXCEPT` block: a written quote, since it runs only on a refusal, opened as a
    /// block whose one parameter is `it`, never in tail position.
    Excepted,
}

/// What a body slot opens: the kind of body shape the builder makes of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Opens {
    /// A callable's body, whose mentions take the enclosing state's class.
    Callable,
    /// A module's body, an eager context.
    Module,
    /// A block, an eager context.
    Block,
}

impl BodyKind {
    /// What the body opens — the one place a body kind is classified.
    pub const fn opens(self) -> Opens {
        match self {
            BodyKind::Lambda | BodyKind::Operator | BodyKind::UnaryOperator => Opens::Callable,
            BodyKind::Module => Opens::Module,
            BodyKind::Surfaced | BodyKind::Excepted => Opens::Block,
        }
    }

    /// Whether the body is a callable's: a `FN` or `EXPR` body, or an operator's.
    pub const fn is_callable(self) -> bool {
        matches!(self.opens(), Opens::Callable)
    }
}

/// What an arm's head is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Heads {
    /// A type read where the match runs, or a scalar literal (`MATCH … WITH`).
    Types,
    /// A variant label (`MATCH … UNDER`).
    Labels,
}

/// How a definition lays out its symbols.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DefinitionKind {
    /// `UNION`: a dict of tag quotes to payload-type quotes.
    Union,
    /// A list of member declarations: a `SIG` body, or the heads a bodyless `GROUP` declares.
    Members,
    /// `NEWTYPE`'s representation: a type expression whose own symbols are not mentions.
    Plain,
}
