//! The program record: what a loaded program's steps read at `'graph`, and what the embedder above
//! `program` supplies for it — the builtin table, the load-time check, the evaluator every node in
//! flight is handed to, and the sinks a program's output and uncaught fault are written to.
//!
//! A [`Contract`] is what a tail hands the evaluation that finishes a frame: the frame's
//! substituted return, which [`Program::fulfilled`] checks a value against and retypes it to, and
//! whose miss is a [fault](crate::scope::Fault). It travels as an [`Owed`], beside the extent of
//! the frame's call and its hop table, which the trace line a faulting cell owes is read off.

use std::cell::Cell;
use std::fmt;

use crate::build::lay::{GraphFacts, GraphKept, Instances};
use crate::knot::KFault;
use crate::knot::{KActivationView, KBuiltins, KValue};
use crate::memory::{Bump, BumpAllocator, ProgramBrand, Writer};
use crate::parse::SourceRef;
use crate::parse::{KExpression, ParseError};
use crate::scheduler::{ComposedFacts, Composes, Work};
use crate::scope::{
    BodyShape, ComposedRoot, ComposedSyntax, Facts, Fault, Hop, Line, LoadFacts, ShapeError,
    Shapes, Site, Slot, Store, Written,
};
use crate::symbols::{BinderSymbol, SymbolInterner};
use crate::type_lattice::{DeclaredType, KType, TypeNode, satisfied_by, substitute_quantified};
use crate::values::{Chain, KeptCell, Restamping, Retype, TypeTiers, satisfies};

use super::bundle::{KBirth, KBundle, Within};
use super::stack::Evaluator;

/// What the layer above `program` supplies: the builtin table a shape resolves builtin names
/// against, and the evaluator a node in flight is handed to. Dispatch implements it; the tests
/// implement a miniature.
///
/// A trait rather than a record of function pointers: a pointer ranked over `'graph` cannot name
/// the bundle's projections (rustc #100013), and a method generic over `'graph` is handed the one
/// the program loads at.
pub trait Language {
    /// Lay the builtin table down at `'graph`, through the writer of program storage's store.
    fn builtins<'graph>(
        writer: Writer<'graph, '_>,
        symbols: &'graph SymbolInterner,
        types: &Chain<'graph, 'graph, 'graph, '_>,
        scratch: BumpAllocator<'_>,
    ) -> &'graph KBuiltins<'graph, 'graph>;

    /// The function the evaluation stack calls on a node in flight: handed the
    /// step, the node and what was last delivered to it, it answers with what the node needs next.
    fn evaluator<'graph>() -> Evaluator<'graph>;

    /// Run the language's one walk over `shapes` from its root, every body nested in it walked,
    /// keeping every record it computes in `store` and interning through `types`: what the load
    /// decides over the program, and what a composition's miss decides over its code. Runs
    /// nothing by default, so the run elaborates where it reads, as it does wherever the load
    /// leaves a fact unknown.
    fn facts<'graph: 'o, 'tier: 'o, 'o, S: Store<'o>>(
        shapes: &'graph Shapes<'graph>,
        builtins: &'graph KBuiltins<'graph, 'graph>,
        store: &S,
        types: &Chain<'tier, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
    ) -> Result<(), ShapeError<'o>> {
        let _ = (shapes, builtins, store, types, scratch);
        Ok(())
    }

    /// Make the instances the load makes of the program's binding graph: the root's, binding
    /// nothing, and every one it reaches along a call the text selects or an arm an answer takes,
    /// resting in `resting`. The first refusal one of them answers, by its question, its template
    /// worded under the refusing instance's binding and the call that entered that instance,
    /// refuses the load. Makes none by default.
    fn instances<'graph, 'x>(
        bound: &mut bindgraph::Bound<'_, '_, 'graph, GraphFacts<'graph>>,
        resting: &bindgraph::Resting<'graph, GraphKept>,
        facts: &'graph GraphFacts<'graph>,
        load: &'graph LoadFacts<'graph>,
        types: &Chain<'graph, 'graph, 'graph, '_>,
        scratch: BumpAllocator<'x>,
        symbols: &SymbolInterner,
    ) -> Option<(
        bindgraph::QuestionId,
        &'x crate::scope::ShapeError<'x>,
        Option<bindgraph::EdgeId>,
    )>
    where
        'graph: 'x,
    {
        let _ = (bound, resting, facts, load, types, scratch, symbols);
        None
    }

    /// Make, or find filed among `instances`, the instance of `node` of their base's binding
    /// graph under what `bound` binds its names to, read off a frame's slots, and write its handle
    /// into `into`; with the first question it owns, in id order, that it answers with a refusal,
    /// by its arm. Makes none by default, leaving `into` as it was.
    fn instance<'graph>(
        instances: &Instances<'graph>,
        node: bindgraph::NodeId,
        bound: &[(bindgraph::NameId, crate::scope::Bound<'_>)],
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        into: &mut [u64],
    ) -> Option<(bindgraph::QuestionId, u16)> {
        let _ = (instances, node, bound, types, scratch, into);
        None
    }

    /// `ty`, a type a base record names, read in the body `segment`, with `binding` written in
    /// through the program's fact domain over `instances`' graph. Writes nothing in by default.
    fn rebind<'graph>(
        instances: &Instances<'graph>,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        segment: crate::scope::Segment,
        binding: crate::scope::Binding<'_>,
        ty: crate::type_lattice::DeclaredType<crate::type_lattice::Parametric>,
    ) -> crate::scope::Closed {
        let _ = (instances, types, scratch, segment, binding, ty);
        crate::scope::Closed::Same
    }

    /// The module `binding` reads the path class `class` off, met in a type a base record names in
    /// the body `segment`, where it gives the class no type. Reads none by default.
    fn unread<'graph>(
        instances: &Instances<'graph>,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        segment: crate::scope::Segment,
        binding: crate::scope::Binding<'_>,
        class: crate::type_lattice::PathClass,
    ) -> Option<crate::type_lattice::KType> {
        let _ = (instances, types, scratch, segment, binding, class);
        None
    }
}

/// Where a program's output goes: `print` takes what `PRINT` renders, and `error` the diagnostic
/// of the fault that ended the program. The embedder supplies both at load.
#[derive(Clone, Copy)]
pub struct Output {
    pub print: fn(&str),
    pub error: fn(&str),
}

/// How the top level of a program's last run ended: completed, or with an uncaught fault — one it
/// raised itself and rendered in its own step, or one a cell below it kept, which the run renders
/// once the drain ends. Laid in program storage, and without drop glue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ending {
    Completed,
    Rendered,
    Kept(KeptCell),
}

/// What the evaluation finishing a frame owes it: a value satisfying `returns`, the frame's
/// declared return with its own type-parameter solution substituted, retyped to it, then to
/// `retype`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contract {
    /// The frame's function type, which a miss names; `None` for the frame an `EVAL` runs.
    pub callee: Option<DeclaredType<KType>>,
    pub returns: KType,
    /// The return the frame's caller sees, which the value is retyped to after `returns`: the
    /// frame's own shown return, `returns` itself unless it was called through a wider type.
    pub retype: KType,
    /// What a retype to `returns` re-stamps the value at, where the load recorded it.
    pub restamp: Option<Retype>,
    /// Whether the value must satisfy `retype` too: a callee called past the type it shows, where
    /// either is quantified, so the order does not promise the node's return lies under the shown
    /// one.
    pub checked: bool,
}

/// What a tail owes, and so the trace line a cell owing it ends a fault with: the frame's
/// contract, the extent of its call, and its hop table — the frames tail hops replaced in its
/// chain, one entry per callee and call site, most recently reached first.
#[derive(Clone, Copy, Debug)]
pub struct Owed<'cell> {
    pub contract: Contract,
    pub call: SourceRef,
    pub hops: &'cell [Hop],
}

impl<'cell> Owed<'cell> {
    /// The trace line the frame this is owed for prints.
    pub fn line(&self) -> Line<'cell> {
        Line {
            callee: self.contract.callee,
            call: self.call,
            hops: self.hops,
        }
    }

    /// What a tail hop out of the frame this is owed for hands its successor, laid through
    /// `writer`: the hop table with the frame's own callee and call moved to the front, counting
    /// one frame more there.
    pub fn hopped<'w>(&self, writer: Writer<'w, '_>) -> Owed<'w> {
        let (live, mut rest) = self.line().folded();
        let len = self.hops.len() + usize::from(live.count == 1);
        let hops = writer.fill(len, |index| match index {
            0 => live,
            _ => rest.next().expect("the table less its live entry"),
        });
        Owed {
            contract: self.contract,
            call: self.call,
            hops,
        }
    }
}

impl Contract {
    /// Whether a call of a callable of type `callee` keeps this contract ([`kept`]).
    pub fn kept_by(
        self,
        types: &Chain<'_, '_, '_, '_>,
        callee: DeclaredType<KType>,
        solution: Option<&[KType]>,
    ) -> bool {
        kept(types, self.returns, callee, solution)
    }
}

/// Whether a call of a callable of type `callee` — a function type or an expression shape —
/// returns a type satisfying `returns`, a frame's contract, its group solved to `solution`, so the
/// evaluation owing the contract can hop to the callee's frame. The hop drops the frame's retype to
/// `returns`, so it keeps the contract only where that retype changes nothing the callee's own does
/// not: the callee's return is `returns` itself, or `returns` re-stamps nothing. With no solution,
/// as a call by name has before its frame solves, a quantified callee keeps nothing. The one answer
/// for every call, whether the load's walk or the call reads it.
pub fn kept(
    types: &Chain<'_, '_, '_, '_>,
    returns: KType,
    callee: DeclaredType<KType>,
    solution: Option<&[KType]>,
) -> bool {
    let scratch = Bump::new();
    let solution = match (callee, solution) {
        (DeclaredType::Type(_), _) => &[][..],
        (DeclaredType::Scheme(_), Some(solution)) => solution,
        (DeclaredType::Scheme(_), None) => return false,
    };
    let (TypeNode::KFunction { ret, .. } | TypeNode::ExpressionShape { ret, .. }) =
        callee.view(types).body
    else {
        return false;
    };
    // A run-time solution is concrete, and a scheme holds only its own group's variables.
    let ret = substitute_quantified(types, &scratch, ret, solution);
    types.concrete(ret).is_some_and(|ret| {
        satisfied_by(types, &scratch, returns, ret)
            && (ret == returns || Restamping::of(types, &scratch, returns) == Restamping::Keeps)
    })
}

/// How a call reached its callee. A keyworded call's arguments were admitted by the selection that
/// chose the callee, which also put each type parameter's solution in the record by name. A call by
/// name's were written by the caller, so the frame admits them and solves the group itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallKind {
    Keyworded,
    ByName,
}

/// What the body runner hands an evaluator: a whole statement, by its index into the body, or one
/// part of one, by its site. Plain data, so it crosses a park; the evaluator reads the node off the
/// shape its view binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evaluated {
    Statement(u32),
    Part(Site),
}

/// The miss a composition is built through, the language's monomorphized in:
/// [`composed`](super::compose::composed).
pub(super) type Compose<'graph> = for<'a> fn(
    &Program<'graph>,
    ProgramBrand<'a>,
    crate::scheduler::ComposedHome<'a>,
    (&'a KExpression<'a>, &'a [BinderSymbol]),
    &'a &'graph (),
) -> ComposedFacts<'a>;

impl<'graph> Composes<'graph> for Program<'graph> {
    fn compose<'a>(
        &self,
        syntax: &'a ComposedSyntax,
        home: crate::scheduler::ComposedHome<'a>,
        witness: &'a &'graph (),
    ) -> ComposedFacts<'a> {
        (self.compose)(
            self,
            syntax.brand(),
            home,
            (syntax.syntax(), syntax.parameters()),
            witness,
        )
    }
}

/// A loaded program's facts, laid down in program storage: its shape, its builtin table, the tiers
/// of the types the load built and the interner its names live in, the evaluator a node in flight
/// is handed to and the walk a composition's miss runs, the sinks it writes to, the builtin
/// `Result` union and `Fault` nominal, and how its last run ended. `Copy` and without drop glue, so it
/// rests in program storage beside the table it names; it is the door the graph composes a miss
/// through.
#[derive(Clone, Copy)]
pub struct Program<'graph> {
    facts: &'graph LoadFacts<'graph>,
    builtins: &'graph KBuiltins<'graph, 'graph>,
    tiers: TypeTiers<'graph>,
    symbols: &'graph SymbolInterner,
    evaluator: Evaluator<'graph>,
    compose: Compose<'graph>,
    output: Output,
    result: KType,
    fault: KType,
    /// Set by the top level when a fault reaches it; laid down in program storage.
    ending: &'graph Cell<Ending>,
}

impl<'graph> Program<'graph> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        facts: &'graph LoadFacts<'graph>,
        builtins: &'graph KBuiltins<'graph, 'graph>,
        tiers: TypeTiers<'graph>,
        (result, fault): (KType, KType),
        symbols: &'graph SymbolInterner,
        (evaluator, compose): (Evaluator<'graph>, Compose<'graph>),
        output: Output,
        ending: &'graph Cell<Ending>,
    ) -> Self {
        Program {
            facts,
            builtins,
            tiers,
            symbols,
            evaluator,
            compose,
            output,
            result,
            fault,
            ending,
        }
    }

    /// The function every node in flight is evaluated by.
    pub fn evaluator(&self) -> Evaluator<'graph> {
        self.evaluator
    }

    /// The top level's shape.
    pub fn shape(&self) -> &'graph BodyShape<'graph> {
        self.facts.shapes().root()
    }

    /// Every shape the load built, by segment.
    pub fn shapes(&self) -> &'graph Shapes<'graph> {
        self.facts.shapes()
    }

    /// What the load decided about every body. A step reads facts through its door instead.
    pub fn facts(&self) -> &'graph LoadFacts<'graph> {
        self.facts
    }

    /// The program's written code: what a value born of it keeps.
    pub fn written(&self) -> Written<'graph, 'graph, 'graph> {
        Written::of(self.facts)
    }

    /// The code a value born in a cell reading `facts` is born of: the program's, or the code
    /// composed at run time rooted at `root` whose composition the cell's chain rests on.
    pub fn written_under<'root, 'step>(
        &self,
        facts: &Facts<'step>,
        root: Option<ComposedRoot<'root>>,
    ) -> Written<'graph, 'root, 'step> {
        match (facts.composition(), root) {
            (Some(composition), Some(root)) => Written::of(self.facts).composed(root, composition),
            _ => Written::of(self.facts),
        }
    }

    pub fn builtins(&self) -> &'graph KBuiltins<'graph, 'graph> {
        self.builtins
    }

    /// The tiers of the types the load built: what the program's graph hands every step's chain to
    /// read first, and what a reader outside a step reads over.
    pub fn tiers(&self) -> TypeTiers<'graph> {
        self.tiers
    }

    pub fn symbols(&self) -> &'graph SymbolInterner {
        self.symbols
    }

    pub fn output(&self) -> Output {
        self.output
    }

    /// The builtin union `Result`, whose variants are `Ok` and `Error`: what every read answers.
    pub fn result_type(&self) -> KType {
        self.result
    }

    /// The builtin nominal `Fault`: what an `EVAL … EXCEPT`'s block takes its code's refusal as.
    pub fn fault_type(&self) -> KType {
        self.fault
    }

    pub(super) fn ending(&self) -> &'graph Cell<Ending> {
        self.ending
    }

    /// The door a top-level statement's evaluation is asked through: `node`, read through `view`,
    /// as a child the drain can create, run by the evaluation stack. The caller
    /// picks its placement and its `Use`; what the node means is the evaluator's, so nothing in
    /// `program` names an expression shape. `within` is [`KBirth::Evaluate`]'s.
    pub fn evaluate<'here>(
        &'graph self,
        node: Evaluated,
        view: KActivationView<'graph, 'here>,
        within: Within<'graph, 'here>,
    ) -> Work<'graph, 'here, KBundle> {
        Work {
            step: super::body::run,
            state: KBirth::Evaluate {
                program: self,
                node,
                view,
                within,
            },
        }
    }

    /// `value` held to `contract`: a value satisfying the contract's return is retyped to it, then,
    /// where the frame was called through a wider type, checked against that type's return where
    /// the contract asks and retyped to it; anything else is the fault naming the miss.
    pub fn fulfilled<'cell>(
        &self,
        writer: Writer<'cell, '_>,
        types: &Chain<'_, 'cell, '_, '_>,
        value: KValue<'graph, 'cell>,
        contract: Contract,
    ) -> Result<KValue<'graph, 'cell>, KFault<'graph, 'cell>> {
        let scratch = Bump::new();
        let missed = |value, returns| Fault::Returned {
            callee: contract.callee,
            value,
            returns,
        };
        if !satisfies(contract.returns, &value, types, &scratch) {
            return Err(missed(value, contract.returns));
        }
        let value = value.retyped_as(writer, contract.returns, contract.restamp, types, &scratch);
        if contract.retype == contract.returns {
            return Ok(value);
        }
        if contract.checked && !satisfies(contract.retype, &value, types, &scratch) {
            return Err(missed(value, contract.retype));
        }
        Ok(value.retyped_as(writer, contract.retype, None, types, &scratch))
    }

    /// `value`, bound by `LET <name> <type> = …`, held to `annotation`: a value satisfying it —
    /// `settled` where the load showed it always does — is retyped to it, by the load's record of
    /// the retype where it holds one, and anything else is the fault naming the miss.
    pub fn annotated<'cell>(
        &self,
        writer: Writer<'cell, '_>,
        types: &Chain<'_, 'cell, '_, '_>,
        value: KValue<'graph, 'cell>,
        (annotation, retype): (KType, Option<Retype>),
        settled: bool,
    ) -> Result<KValue<'graph, 'cell>, KFault<'graph, 'cell>> {
        let scratch = Bump::new();
        debug_assert!(
            !settled || satisfies(annotation, &value, types, &scratch),
            "a settled annotation always holds"
        );
        if settled || satisfies(annotation, &value, types, &scratch) {
            return Ok(value.retyped_as(writer, annotation, retype, types, &scratch));
        }
        Err(Fault::Annotated { value, annotation })
    }

    /// The top-level slot `name` binds, if the program declares it.
    pub fn binding(&self, name: &str) -> Option<Slot> {
        let name = BinderSymbol::declared(name, self.symbols)?;
        self.shape().slot(name).map(|(slot, _)| slot)
    }
}

/// `message` rendered into `writer`'s region.
pub(super) fn rendered<'cell>(writer: Writer<'cell, '_>, message: impl fmt::Display) -> &'cell str {
    let mut prose = writer.prose();
    fmt::Write::write_fmt(&mut prose, format_args!("{message}"))
        .expect("writing into a region does not fail");
    prose.finish()
}

/// Why a program did not load. Its `Display` is the whole diagnostic, with nothing else in hand.
#[derive(Debug)]
pub enum LoadError {
    Parse(ParseError),
    /// The shape error, rendered. The error borrows program storage and names symbols and types
    /// through the interner and the load's chain, all of which a refused load drops, so it is
    /// rendered while they stand.
    Shape {
        rendered: String,
    },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Parse(error) => write!(f, "{error}"),
            LoadError::Shape { rendered } => f.write_str(rendered),
        }
    }
}
