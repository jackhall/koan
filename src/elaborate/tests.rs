//! Shared scaffolding for `elaborate`'s suites: a program shaped over a builtin table of type
//! values, activated in program storage with each slot bound — or left empty — as the test asks.
//! The passes under test are the load's, so they run as a program's load runs them: on the load's
//! chain, into the root builder.

mod boundary;
mod builtin;
mod declarations;
mod examples;
mod families;
mod judge;
mod module;
mod projections;
mod variants;

use crate::memory::{Bump, BumpAllocator, ProgramBrand, Writer, program_storage, resident};
use crate::parse::{KExpression, parse};
use crate::scope::{
    Activation, BodyShape, Builtins, ClosureBindings, Code, Coordinate, Facts, LoadFacts, Reading,
    Registration, Slot, Target, Which,
};
use crate::symbols::{BinderSymbol, SymbolInterner, TypeSymbol};
use crate::type_lattice::KType;
use crate::values::tests::TestTypes;
use crate::values::{Chain, TypeValue, Value};

use super::declaration::type_declarations;
use super::paths::{member_module, member_type};
use super::signature::callable_type;
use super::{Reads, TypeAt};
use crate::scope::Site;
use crate::scope::{Callable, Elaboration};
use crate::symbols::ValueSymbol;
use crate::type_lattice::TypeNode;
use crate::values::KnottedFamily;

/// The suites' reader: an activation's type names, read where a test bound them by hand, standing in
/// for the load's reader, beside the interner the program was parsed through. The run reads no type
/// through an activation, so this lives here.
pub(super) struct TestReading<'p, 'graph, 'cell> {
    pub reading: Reading<'graph, 'graph, 'cell>,
    pub symbols: &'p SymbolInterner,
}

impl<'graph, 'cell> std::ops::Deref for TestReading<'_, 'graph, 'cell> {
    type Target = Reading<'graph, 'graph, 'cell>;

    fn deref(&self) -> &Self::Target {
        &self.reading
    }
}

impl<'graph> Reads<'graph> for TestReading<'_, 'graph, '_> {
    type Unwalked = crate::scope::Unwalked;

    fn shape(&self) -> &'graph BodyShape<'graph> {
        Reading::shape(&self.reading)
    }

    fn symbols(&self) -> &SymbolInterner {
        self.symbols
    }

    /// A hand-bound value carries its type exactly.
    fn value_type(
        &self,
        at: Coordinate,
        _types: &Chain<'_, '_, '_, '_>,
    ) -> Result<super::ValueAt, crate::scope::Unresolved> {
        Ok(super::ValueAt::Exact(
            self.reading.read(at).concrete_ktype().into(),
        ))
    }

    fn type_at(&self, at: Coordinate) -> TypeAt {
        match self.reading.read(at) {
            Value::Type(value) => TypeAt::Type(value.handle()),
            _ => TypeAt::NotAType,
        }
    }

    fn member_type(
        &self,
        at: Coordinate,
        _site: Site,
        chain: &[ValueSymbol],
        name: TypeSymbol,
        types: &Chain<'_, '_, '_, '_>,
    ) -> Result<Option<(TypeAt, KType)>, crate::scope::Unresolved> {
        Ok(self.reading.module_member(at, chain, name, types))
    }

    /// No walk reads here, so no derived name is named.
    fn marks(&self) -> &dyn super::judge::Derives<Unwalked = crate::scope::Unwalked> {
        &super::judge::NoMarks
    }

    /// A path through an expression written in place, which a hand-bound activation never types.
    fn inline_member(
        &self,
        _site: Site,
        _root: Site,
        _chain: &[ValueSymbol],
        _name: TypeSymbol,
    ) -> Result<TypeAt, crate::scope::Unresolved> {
        Ok(TypeAt::Unknown(crate::scope::Unwalked::outside_a_walk()))
    }
}

impl<'step, 'graph, XF: KnottedFamily<'graph>> Reading<'step, 'graph, '_, XF> {
    /// The type member `name` of the module `at` holds, through `chain`, beside its signature.
    fn module_member(
        &self,
        at: Coordinate,
        chain: &[ValueSymbol],
        name: TypeSymbol,
        types: &Chain<'_, '_, '_, '_>,
    ) -> Option<(TypeAt, KType)> {
        let held = self.read(at);
        held.as_module()?;
        let signature = held.concrete_ktype();
        if !matches!(
            types.node(signature),
            TypeNode::Signature { .. }
                | TypeNode::SignatureApply { .. }
                | TypeNode::SignatureMeet { .. }
        ) {
            return None;
        }
        let scratch = Bump::new();
        let read = member_module(types, &scratch, signature, chain)
            .and_then(|inner| member_type(types, &scratch, inner, BinderSymbol::Type(name)));
        Some((read.map_or(TypeAt::NotAType, TypeAt::Type), signature))
    }
}

/// This activation's own `slot`.
fn local(slot: Slot) -> Coordinate {
    Coordinate::Activation {
        hops: 0,
        target: Target::Local(slot),
    }
}

/// What a slot of the program holds when the check runs.
pub(super) enum Held<'cell> {
    Bound(Value<'cell>),
    /// Empty: its unit has not run.
    Empty,
}

/// What a check reads: the fixture's storage and the program activated in it, its types through
/// the load's chain.
pub(super) struct Program<'p, 'graph, 'cell> {
    /// The load's chain, at the activation's brand.
    pub types: &'p Chain<'cell, 'cell, 'graph, 'p>,
    pub symbols: &'p SymbolInterner,
    pub scratch: BumpAllocator<'p>,
    pub lines: &'p [KExpression<'graph>],
    pub activation: &'cell Activation<'graph, 'cell>,
    /// The activation read through the load's door.
    pub reading: TestReading<'p, 'graph, 'cell>,
    pub writer: Writer<'cell, 'p>,
}

impl<'p, 'graph, 'cell> Program<'p, 'graph, 'cell> {
    pub fn type_name(&self, text: &str) -> TypeSymbol {
        TypeSymbol::declared(text, self.symbols).expect("a Type token")
    }

    /// Bring every component of type binders into being through the door, binding each member's
    /// slot as a type value. The first refusal comes back whole, having bound nothing of its own
    /// component.
    pub fn declare(&self) -> Result<(), Elaboration> {
        let shape = self.reading.shape();
        for component in shape.components() {
            let types_only = component
                .members
                .iter()
                .all(|slot| matches!(shape.slot_name(*slot), BinderSymbol::Type(_)));
            if !types_only {
                continue;
            }
            let handles = type_declarations(component, &self.reading, self.types, self.scratch)?;
            for (slot, handle) in component.members.iter().zip(handles) {
                let handle = super::judge::static_of(self.types, *handle)
                    .expect("a test program declares closed types");
                let value = Value::Type(TypeValue::new(self.writer, handle, self.types));
                self.activation
                    .bind(*slot, value)
                    .expect("an empty slot binds");
            }
        }
        Ok(())
    }

    /// The handle the type name `name` is bound to.
    pub fn bound(&self, name: &str) -> KType {
        let name = BinderSymbol::Type(self.type_name(name));
        let (slot, _) = self
            .reading
            .shape()
            .slot(name)
            .expect("a declared type binder");
        match self.activation.read(local(slot)) {
            Value::Type(value) => value.handle(),
            _ => panic!("`{name:?}` is bound to a type"),
        }
    }

    /// Whether the type name `name`'s slot is still empty. A read of an empty slot is a scheduler
    /// bug, so this probes by binding it: a slot takes a bind exactly when it was empty.
    pub fn unbound(&self, name: &str) -> bool {
        let name = BinderSymbol::Type(self.type_name(name));
        let (slot, _) = self
            .reading
            .shape()
            .slot(name)
            .expect("a declared type binder");
        self.activation.bind(slot, Value::Null).is_ok()
    }

    /// The activation of the module body the binder `name` births, every slot empty. The body
    /// must capture nothing: a test binds its slots by hand.
    pub fn module_body(&self, name: &str) -> &'cell Activation<'graph, 'cell> {
        let body = self.birth(name);
        assert!(body.captures().is_empty(), "this body captures nothing");
        resident(
            self.writer,
            Activation::of_module(
                self.writer,
                body,
                self.reading.facts(),
                ClosureBindings::empty(),
                self.activation.builtins(),
                (&[], None),
            ),
        )
    }

    /// Bind `name`'s slot in `body` to `value`.
    pub fn bind_member(&self, body: &Activation<'graph, 'cell>, name: &str, value: Value<'cell>) {
        let name = BinderSymbol::classify(name).expect("a binder name");
        let shape = self.reading.beside(body.view()).shape();
        let (slot, _) = shape.slot(name).expect("a declared binder");
        body.bind(slot, value).expect("an empty slot binds");
    }

    /// The body shape the binder `name` births.
    pub fn birth(&self, name: &str) -> &'graph BodyShape<'graph> {
        let name = BinderSymbol::classify(name).expect("a binder name");
        let (slot, _) = self.reading.shape().slot(name).expect("a declared binder");
        self.reading
            .shape()
            .births(slot)
            .expect("the binder births a body")
    }

    /// The registration `body` is born for — a `UNARY OP`'s keyword-first one of its two.
    pub fn registration(&self, body: &BodyShape<'graph>) -> &'graph Registration<'graph> {
        let shape = self.reading.shape();
        shape
            .registrations()
            .iter()
            .find(|registration| {
                registration.which != Which::Binary
                    && shape
                        .births(registration.slot)
                        .is_some_and(|born| std::ptr::eq(born, body))
            })
            .expect("the body is registered")
    }

    /// The type of the callable `name` births, born for its registration when `registered`.
    pub fn callable(&self, name: &str, registered: bool) -> Result<Callable<'p>, Elaboration> {
        let body = self.birth(name);
        let form = body.form().expect("a callable body sits in a form");
        let registration = registered.then(|| self.registration(body));
        callable_type(form, &self.reading, self.types, self.scratch, registration)
    }
}

/// Parse and shape `source` over the scalar types and `extra` builtin types, bind every slot to what
/// `hold` gives for its name, and run `check`.
pub(super) fn with_program<R>(
    source: &str,
    extra: impl FnOnce(
        &Chain<'_, '_, '_, '_>,
        BumpAllocator<'_>,
        &SymbolInterner,
    ) -> Vec<(&'static str, KType)>,
    hold: impl for<'cell> Fn(&str, Writer<'cell, '_>, &Chain<'cell, 'cell, '_, '_>) -> Held<'cell>,
    check: impl for<'p, 'graph, 'cell> FnOnce(Program<'p, 'graph, 'cell>) -> R,
) -> R {
    let storage = program_storage();
    let program: ProgramBrand<'_> = storage.brand();
    // The lattice's tiers keep a bump of their own; program storage is the one `cellgraph` store
    // everything else here is written into.
    let registry = Bump::new();
    let tiers = TestTypes::new(&registry);
    let types = tiers.load();
    let symbols = SymbolInterner::new();
    let scratch = Bump::new();
    let lines = parse(program, &symbols, source)
        .unwrap_or_else(|error| panic!("`{source}` parses: {error:?}"));
    let extra = extra(&types, &scratch, &symbols);
    // The passes under test are the load's: as a program's load does, they run on the load's
    // chain and lay their values in program storage.
    let writer = program.writer();
    let scalars = [
        ("Number", KType::NUMBER),
        ("Str", KType::STR),
        ("Bool", KType::BOOL),
        ("Null", KType::NULL),
        ("Any", KType::ANY),
    ];
    let table: Vec<_> = scalars
        .iter()
        .chain(extra.iter())
        .map(|(name, handle)| {
            let name = TypeSymbol::declared(name, &symbols).expect("a Type token");
            (name, Value::Type(TypeValue::new(writer, *handle, &types)))
        })
        .collect();
    let builtins: &Builtins = Builtins::new(writer, &scratch, &[], &table, &[]);
    let shapes =
        crate::scope::Shapes::of_program(program, &lines, builtins, &types, &symbols, &scratch)
            .unwrap_or_else(|error| {
                panic!("`{source}` shapes: {}", error.display(&symbols, &types))
            });
    let shape = shapes.root();
    let load = resident(writer, LoadFacts::unwalked(writer, shapes));
    let activation: &Activation = resident(
        writer,
        Activation::of_program(writer, shape, &Facts::under(load), builtins),
    );
    for slot in 0..shape.slots() {
        let slot = Slot(slot as u32);
        let name = symbols.display(shape.slot_name(slot).symbol()).to_string();
        if let Held::Bound(value) = hold(&name, writer, &types) {
            activation.bind(slot, value).expect("an empty slot binds");
        }
    }
    check(Program {
        types: &types,
        symbols: &symbols,
        scratch: &scratch,
        // A reader takes a body's statements from its shape, never from the parse: the shape owns
        // them rewritten, and every site it records names a part inside them.
        lines: shape.body(),
        activation,
        reading: TestReading {
            reading: activation
                .view()
                .reading(&Code::of(shapes), Facts::under(load)),
            symbols: &symbols,
        },
        writer,
    })
}

/// Shape and activate `source` with every slot empty, run the door over every component of type
/// binders, and hand the result to `check`.
pub(super) fn declared<R>(
    source: &str,
    check: impl for<'p, 'graph, 'cell> FnOnce(Program<'p, 'graph, 'cell>, Result<(), Elaboration>) -> R,
) -> R {
    with_program(
        source,
        scalars,
        |_, _, _| Held::Empty,
        |program| {
            let brought = program.declare();
            check(program, brought)
        },
    )
}

/// `source` declares its types, or the test fails with the refusal.
pub(super) fn brought<R>(
    source: &str,
    check: impl for<'p, 'graph, 'cell> FnOnce(Program<'p, 'graph, 'cell>) -> R,
) -> R {
    declared(source, |program, brought| {
        brought.unwrap_or_else(|refusal| panic!("`{source}` declares: {refusal:?}"));
        check(program)
    })
}

/// Every slot bound to `Null`.
pub(super) fn nulls<'cell>(
    _: &str,
    _: Writer<'cell, '_>,
    _: &Chain<'cell, 'cell, '_, '_>,
) -> Held<'cell> {
    Held::Bound(Value::Null)
}

/// No builtin type past the scalars.
pub(super) fn scalars(
    _: &Chain<'_, '_, '_, '_>,
    _: BumpAllocator<'_>,
    _: &SymbolInterner,
) -> Vec<(&'static str, KType)> {
    Vec::new()
}
