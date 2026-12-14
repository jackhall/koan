//! Static selection: every value expression and value binder given a **static type** where the
//! program loads, and every keyworded use's candidates narrowed by them.
//!
//! A static type is an [`Interval`]: every type the run carries at that expression lies within it.
//! An exact one is a point. The pass is local and bidirectional over what the
//! type half ([`unit`](crate::elaborate::TypeContext)) fixed — a parameter's declared type
//! is its reads', an ascription's type its own, a callee's declared return its calls', and a
//! literal's, a container's, a construction's and a selected candidate's own type flow up. A
//! parameter or an ascription is exactly its type where the retype makes it so — a list, dict or
//! record type or a nominal one — since the run retypes the value to it, and at most its type
//! otherwise. What the load cannot bound is `[Never, Any]`. A static type may hold the lexical
//! variables of its **chain** — the shapes from the program or a composed code down, a written
//! quote's code on its encloser's chain, at the levels the shape numbers them at. A capture is
//! followed to its source along the chain by the rule the shape builder and the shape table follow
//! it by ([`follow`]), which reports a crossing into code: a read crossing through a module
//! binder's capture is written over that capture, and any other reads as its source does, so a
//! candidate it reaches across the code's root is rigid over the chain's names.
//!
//! Each keyworded use **judges** each candidate class by class
//! ([`judge_by_class`](crate::type_lattice::judge_by_class)): *never* drops it, *always* means it
//! admits whatever the run carries, and a *maybe* one the call admits. An argument at a slot whose
//! class solves a variable ([`solving_slots`]) **contributes** its static upper end to the solve,
//! unless that is `Any`: the judge reads it as exactly that type, and the use records it for the
//! call. A contribution naming a lexical variable records where the use reads it — a hop per block,
//! and a **type capture** per callable or module between the use and the variable's home, which the
//! shape lays down past its builder's captures; a module body's `OVER` list must name each one it
//! holds, as it names a capture the builder made. A path a shape's type expressions spell, read
//! through a declared application naming a lexical variable, records where the shape reads each one
//! the same way, so the run can fit the module to it.
//!
//! The pass resolves each path variable off its module's content tree ([`paths`]) and reads every
//! fact the type half fixed through those resolutions. A member read through a name chain reads
//! each head parameter its module's signature leaves unpinned as the path through it, so two reads
//! through one module share a type; a path variable a use records is read off a root the reading
//! shape reaches. A module-valued call, ascription or member read whose tree is a view is at most
//! the view's application, and exactly its signature over a closed tree.
//! Which candidates the use keeps is its selection question's decision
//! ([`Selection::decide`](crate::scope::Selection::decide)), each ask answered rigidly, as a
//! binding answers it from the stored question: a use left with none refuses the load, a *maybe*
//! an *always* one outranks at class 0 drops, and where no *maybe* is left, a lone candidate, or
//! the one they rank first, is **selected** and runs without admitting; where they rank none
//! first, the load refuses the certain ambiguity. Where every candidate kept is one closed
//! function, the load records how they rank, a table of each pair's answer at each class, so a
//! call ranks nothing; a rigid one is ranked where the call closes it. A builtin candidate is
//! judged through its native's [type rule](super::rules) too: an argument whose lower end lies outside the type the rule needs drops it, and a use whose
//! last candidate a need dropped is refused in the native's words. A builtin's call is the return
//! its rule gives — `FROM`'s the projection of its record and `ATTR`'s the named field's type. An
//! `EVAL` is its declared type, as a registration's call is, and code the load traces to a written
//! quote is checked against it as a body is checked against its return. A
//! quantified candidate's return is read through its group's intervals. A use's type is the union
//! of each candidate's return on what it does at the call — never runs, may run, or is selected —
//! as the use's selection decides it at every binding
//! ([`Selection::runs`](crate::scope::Selection::runs)): closed where every binding agrees, else a
//! decided name per candidate on that question, so it hands back the same type at load and under
//! every binding, whatever the load decides of the selection. A call whose callee and
//! solve the load knows exactly — a selected registration, or a call by name of an exact callee —
//! is exactly the return its frame retypes to; a call in tail position never finishes, and is
//! typed as any other. A callable body's tail call is recorded with its **route**: per candidate,
//! as its selection question routes it, whether its return keeps the frame's contract where both
//! are closed, and whether it is a self
//! tail edge of a body whose name does not escape. A callable body whose static type meets its declared return at `Never`
//! refuses the load too, as does an ascription whose operand's static type meets its type at
//! `Never`; one whose operand's static upper end lies under its type is **settled**, and the run
//! checks nothing. An annotated binder, `LET <name> <type> = <value>`, is held to its type as an
//! ascription holds its operand, settled by its type part's site. Where the type is closed, the
//! walk records what the retype re-stamps at ([`Retype`](crate::values::Retype)) by that site, as
//! it does for a module member read over an exact module and, in a callable's closing, for each
//! parameter and its return: the run re-stamps by the record and computes no target.
//!
//! A call by name of an exact callee is judged as a keyworded use of its lone candidate: the
//! callee's parameters laid out as one class, in symbol order, and its argument's static type laid
//! onto them end by end. It contributes, records its contributions by its argument's site for the
//! frame — one per parameter, as a keyworded use records one per argument — and is refused where
//! the judge finds it *never*, or where its argument can never name the parameters exactly. What
//! the pass fixes rests in the records of the units that fixed it, which
//! [`evaluate`](super::evaluate) reads through [`LoadFacts`](crate::scope::LoadFacts).
//!
//! Where a unit settles a module binder — a slot at the unit's step 5, once its content tree is
//! known, a parameter at its seed, a part where it is held, a quote's code's capture at the code's
//! entry — the binder door ([`binders`]) decides who gives it its content and records it, the one
//! place a carried name is minted. A read of the binder notes what that decision says it reads.
//!
//! A node is read here exactly as the evaluator reads it, through its [`Form`]. A shape's code is
//! typed before its statements, so an `EVAL` finds it typed. It is typed twice: once for its records,
//! where an unmarked key's hole is a candidate the load cannot read, since a `USING` may fill it;
//! and once as a traced `EVAL` runs it, unfilled, the hole holding nothing — which fixes nothing.
//! Inside a quote's code a refusal, and the first registration overlapping a builtin, is kept in
//! the code's closing record, and the `EVAL` running it reports it.
//!
//! A `MATCH` types each arm as a block whose `it` is the scrutinee retyped to the arm's guard, keeps
//! the arms a run can take as static selection keeps a use's candidates, refusing a `MATCH` none of
//! whose arms can run or several of whose arms always admit with none ranking first, and is the
//! span of the kept arms' types ([`arms`]). A `MATCH … UNDER`'s arms are checked against its union
//! beside the guards, where the walk closes the union clause.
//!
//! A `MODULE` or `GROUP` binder's body is typed where its binder is, since it runs inline, and the
//! binder is exactly the signature the run ties where every member is exact or annotated at a
//! closed union, which it is born at ([`module_signature`](crate::elaborate::module_signature)),
//! else exactly the type it carries, which the run binds at its statement as a rooting seam: one
//! decided name, the signature where a binding makes every member exact.
//!
//! A `:|` ascription is a view: refused where every run's view door refuses it — an operand that
//! can never be a module, a closed type that is no one application of a signature — or where an
//! exact operand can never fit it; exactly the view's signature over a tree the load sees all of,
//! and at most the type otherwise. A `:!` is a retype, held to its type as an annotation is; a
//! module exact at a closed type is exactly the application the run pins it at ([`pinned_at_fit`]),
//! and refused where it fits none. A member read `m.f` is typed by its [rule](super::rules), which
//! reads the member off the operand's signature, and refused where a signature its lower end is
//! lacks the member. A value the run retypes by its fit at a signature leaving a head parameter
//! unpinned is typed exactly at that signature pinned at the paths through the binder it is rooted
//! at ([`paths`]). A `USING … SCOPE` body is typed as a block, each surfaced name at the member
//! read it names; a key it surfaces is a spread typed by the one head its operand declares there,
//! at most *maybe*, since a view carries every overload its member admits.
//!
//! A static type is over [`Parametric`] types: it may hold the lexical variables of its chain. A
//! binder of a quantified callable is typed by its scheme — a module body's plain `LET` member, or a
//! keyworded form's name — and a call's head reads it as a [`DeclaredType`]. Anywhere else a
//! quantified function is an **instance site**: a part is typed with the type it is **wanted** at —
//! an annotation's, an ascription's, a callable body's declared return for its last statement, a
//! container's element type where that is the container's own type, a call by name's parameter
//! record, and an argument's slot at each candidate — and the site is instantiated at the least
//! instance under it ([`instance_under`](crate::type_lattice::instance_under)). A member read of a
//! quantified member is a site too, where its operand is a name or a chain of member reads rooted
//! at one; one over a head parameter its signature leaves unpinned is refused there, and read only
//! at a call's head, whose site the instance table records as read as it is
//! ([`InstanceRead::AsIs`]). A quantified callee's other arguments solve its group first, each read
//! as the solve reads it — a contributing one exactly at its upper end — and the slot is read
//! through that solve: a variable a class before the slot's solves is taken from that class's
//! solving slots at their contributions, as the call solves it — class by class, each pinned to
//! what the classes before it solved — where a run reproduces the solve.
//! The candidates a use keeps must agree on each instance. A name's solution is recorded by its
//! site and a literal's in its body's born-instance cell; a site the wanted type fixes nothing at
//! refuses the load. A solution naming a lexical variable records where the site reads it, as a
//! contribution does, and the run reads the type it binds there. So a part's and a statement's
//! static type is never a scheme.
//!
//! The pass classifies every **frame body** — the program, a callable, a quote's code — as it
//! closes the body, the arms and module bodies it runs counted with it
//! ([type tiers](../../design/type-tiers.md#two-classes-of-body)). A value is porous where its
//! static type's upper end is porous or exposing, and, where that type is exact and closed, where it
//! is exposing ([`porous_site`]). A body is [porous](BodyClass::Porous) where a porous value leaves
//! it at a porous slot: its last statement at its declared return — a quote's code read as
//! returning `Any` — or an argument of a call it makes into a frame: a registration, a function
//! called by name, a surfaced head, a candidate the load cannot read, or any `EVAL`. A value that
//! holds nothing the body minted is no exit, at a call or at the return
//! ([`holds_nothing_minted`](Pass::holds_nothing_minted)): one at a site that is not porous; one
//! the body received — a parameter, a capture or a `LET` bound bare to one, named bare, or a member
//! of one read through the builtin `ATTR`; a record literal written in place whose every field holds nothing minted; or a
//! module whose content tree reaches no view, no closure, no module body holding a minting site
//! and no leaf but a value the body received. A builtin's
//! native runs in the caller's step and enters no frame. Any other body is sealed, and caches
//! where it is a callable or a quote's code that mints at run (`caching`). The walk records each
//! `:|` ascription and each component of nominal declarations the load leaves unknown as a
//! **minting site**, which the run's doors check in debug builds.
//!
//! The pass reads each `:|` ascription's operand as a [content tree](crate::scope::Tree) —
//! [`trees`] — and records the view's tree by the ascription's site. Over a closed tree it
//! lays every type the view door computes from types alone ([`exposure`](view::exposure)) in the
//! root, each nested module's view among them, read off what the underlying's tree shows each
//! member carries ([`views`]); a view of a view that shows a part its source hides is refused
//! there. At an exact `:!`, the types
//! a member read through the header reads. The run's door checks in debug builds that the tree
//! reads the view's digest.
//!
//! A rule a binding can decide otherwise than the load lays a **stored site question** in its
//! unit's record ([`SiteQuestion`]): its asks, each beside its door's rigid answer, the payload of
//! each outcome over names, and the outcome it took. A binding decides it again with no walk. A
//! use lays whether an argument is `Never`, and whether each it solves from is `Any`
//! ([`SiteRule::Contribution`]); and its selection, each candidate's verdict, needs, instance
//! slots, points and, at a tail call, its return's fit to the frame's contract, beside each ranked
//! pair, so the same decision the walk takes selects or keeps, and routes, under a binding
//! ([`SiteRule::Selection`]); each candidate that calls a callable body carries what its call
//! passes there over names ([`Passes`](crate::scope::Passes)), of which the trace records the
//! selected one's closed content. A call by name lays, at its argument's site, whether the argument
//! arrives, whether a binding can name the callee's parameters by it, what each slot solves from
//! and the verdict ([`SiteRule::ByName`]); in a callable body's tail, whether its callee is
//! exactly its head and its return keeps the frame's contract ([`SiteRule::TailRoute`]). An
//! instance wanted at a function type lays whether one lies under it, beside the instance
//! ([`SiteRule::InstanceAtFunction`]); a value member of a module the load cannot see, read at an
//! instance site, whether the binding's module gives it one there, the run instancing it under
//! the binding ([`SiteRule::MemberInstance`]); at an instance argument either ask is its
//! candidate's, or the call by name's, and a member argument is instanced at the type the
//! candidate the selection's answer runs wants it at, the candidates the text leaves it to
//! agreeing on it. A member read lays how its member is
//! re-stamped ([`SiteRule::MemberRetype`]), an application over names whether its rule is
//! defined ([`SiteRule::Application`]), and a registration which builtin overload it overlaps
//! ([`SiteRule::Overlap`]); a quote's splices and a list literal's spread, whether a binding puts
//! an operand outside a list ([`SiteRule::Splice`]); an `EVAL`, whether its operand arrives,
//! can be code, and returns what it declares ([`SiteRule::Eval`]); a `:|` view, whether its
//! operand can be a module, its type a signature, and whether it settles ([`SiteRule::View`]);
//! a `:!` hold or an annotated `LET`, whether its value can satisfy its type and settles
//! ([`SiteRule::Hold`]), and how it is re-stamped ([`SiteRule::HoldRetype`]).
//! A construction's type is a decided name on its fit, which no site
//! question holds. An operand that never arrives is an ask of its rule's
//! question. Each refusal a binding's answers may lead to is laid beside the outcomes
//! as a template over names, worded as the walk refuses under that binding: a use's
//! `NoAdmittingCandidate`, `NoInstanceAtCandidates`, `Ambiguous` at each count, a lone
//! candidate's own instance refusal and what a need's argument lacks, one per name a field read
//! reads (`Rule::NoField`); a call by name's `CallNeverSatisfied`; an instance's `NoInstance`.
//!
//! This file is the walk's driver: it enters and leaves each body and unit, and lays each unit's
//! record in the store as the unit ends. Every fact a rule reads or writes goes through the façade,
//! [`reads`]; the files here but the façade hold the walk's **rules**, which lay every value they
//! compute in the walk's scratch and never ask which store they run over — a load's or a
//! composition's. `tests::boundary` holds them to that. A chain level, a shape's address and a
//! unit the walk ran or only read are each a type of its own ([`indices`]).
//!
//! Under test, `unnarrowed` loads a program with every keyworded use left whole and none refused,
//! each contribution still recorded: the narrowing law compares a run so loaded with the narrowed
//! one.
//!
//! See [README.md § Static types](README.md#static-types).

use std::cell::Cell;

use crate::elaborate::judge::{self, Derives};
use crate::elaborate::{
    SignatureMember, born_at_annotation, declares_nominal, module_signing, signature_member,
};
use crate::knot::module::layout;
use crate::knot::module::view::{self, Ascription, Exposure, Operand};
use crate::knot::{BuiltinFunction, KBuiltins};
use crate::memory::{
    BumpAllocator, BumpBackedMap, BumpBackedSet, BumpVec, Lays, bump_set, bump_table, collect,
    resident,
};
use crate::parse::BuiltinShapeId;
use crate::parse::{ExpressionPart, KExpression, KLiteral, KeyElement, ListItem, template_fields};
use crate::scope::{
    Address, Arms, Bare, Binder, BinderAt, BodyClass, BodyShape, BodySignature, Born, BuiltinIndex,
    Candidate, CandidateList, CandidateRoute, CaptureChain, CaptureSlot, CaptureSource, Carrier,
    Closing, ComponentIndex, Contribution, Coordinate, Cut, Elimination, Frontier, Giver, Guard,
    Identity, InstanceRead, Kept, Keyed, Lands, Leaf, Listed, MemberWanted, Mention, NamedVariable,
    Narrowing, NeverSatisfied, Noted, Offer, OpaqueUse, PathEntry, PathName, Pick, Point, Points,
    Position, Resolution, Restamp, Retypes, Root, Route, Segment, ShapeError, ShapeKind, Shaped,
    Shapes, Site, Slot, Static, StaticInstance, StaticRegistered, StaticType, Store, Summary,
    SurfacedHead, Traced, Tree, Typed, UnitFacts, UnitId, UnitIndex, UnitRecord, UnitWork, Unknown,
    UseStatics, Variable as Located, Within, follow, part_of, source_of, traced_quote,
};
use crate::scope::{
    Answer, AskRole, Asked, AskedBy, AskedCounter, Contributing, Holder, LexicalLevel,
    ListPosition, MOST_KEPT, Payload, Posed, Question, Rule, Run, ScanSite, Selection,
    SelectionRefusal, SiteAnswer, SiteAsk, SiteLayout, SiteQuestion, WantedAt, answer, solve_read,
};
// The rules the walk's docs name, each decided at the site it lays.
#[cfg(doc)]
use crate::scope::SiteRule;
use crate::source::SourceRef;
use crate::symbols::{BinderSymbol, TypeSymbol, ValueSymbol};
use crate::type_lattice::{
    DeclaredType, DispatchTokenElement, Interval, KKind, KType, Parametric, PathClass, Scheme,
    Side, Step, TypeNode, Variable, Verdict, instantiate_quantified, scheme_return, scheme_slots,
    shape_return, shape_slots, solving_slots,
};
use crate::values::{
    Chain, Restamping, Value, list_type, pinned_at_fit, record_type, retype_target, under, unknown,
};
use refusals::Refusals;

mod arms;
pub(super) mod binders;
mod catching;
mod indices;
mod lookups;
mod paths;
mod reads;
mod refusals;
use reads::Part;
mod trees;
mod types;
mod views;

use binders::BoundBy;
use indices::{
    CapturesAddress, ChainLevel, LevelStack, RanUnit, ReadUnit, ReadUnits, ShapeAddress, Tag, Units,
};
use trees::Written;

use super::builtins::Native;
use super::evaluate::{Form, Wanted, of_node, of_part, slots};
use super::one_name;
use super::rules::{self, Given, Lackable, Lacks, member_read};
use super::select;

/// Walk the program or quote's code `shapes` holds, from its root, and every body nested in it,
/// into `store`, interning through `types`: a load's walk, or a composition's. A refusal of
/// written code stops the walk, worded by the store.
pub(super) fn walk<'graph: 'o, 'tier: 'o, 'o, S: Store<'o>>(
    shapes: &'graph Shapes<'graph>,
    builtins: &'graph KBuiltins<'graph, 'graph>,
    store: &S,
    types: &Chain<'tier, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
) -> Result<(), ShapeError<'o>> {
    #[cfg(test)]
    let _walking = crate::elaborate::Walking::enter();
    let mut pass = Pass {
        shapes,
        builtins,
        types,
        scratch,
        store,
        lay: store.lay(),
        chain: LevelStack::new(BumpVec::new_in(scratch)),
        units: Units::new(BumpVec::new_in(scratch)),
        started: bump_table(scratch),
        read: std::cell::RefCell::new(Read {
            units: ReadUnits::new(BumpVec::new_in(scratch)),
            tags: bump_table(scratch),
        }),
        open: BumpVec::new_in(scratch),
        scopes: std::cell::Cell::new(BumpVec::new_in(scratch)),
        walked: bump_set(scratch),
        demand: Demand {
            marks: bump_table(scratch),
            stack: BumpVec::new_in(scratch),
            next: 0,
            pending: BumpVec::new_in(scratch),
        },
        composed: bump_set(scratch),
        unfilled: false,
        unnarrowed: unnarrowed_now(),
        trees: bump_table(scratch),
        reading: BumpVec::new_in(scratch),
        holding: bump_table(scratch),
        holders: bump_table(scratch),
        held: BumpVec::new_in(scratch),
        fixings: 0,
        reached: std::cell::RefCell::new(bump_table(scratch)),
        binders: bump_table(scratch),
        shaped: trees::Shaped::NONE,
        views: bump_table(scratch),
        retyped_members: bump_table(scratch),
        view_trees: bump_table(scratch),
        steps: bump_table(scratch),
        rebuilds: bump_table(scratch),
        modules: bump_table(scratch),
        sides: bump_table(scratch),
        paths: BumpVec::new_in(scratch),
        module_mints: bump_table(scratch),
        unlisted: None,
        escaped: None,
        open_path: None,
        components: BumpVec::new_in(scratch),
        leaf_binders: std::cell::RefCell::new(bump_table(scratch)),
        carried: std::cell::RefCell::new(bump_table(scratch)),
    };
    pass.body(None, shapes.root())?;
    debug_assert!(
        pass.escaped.is_none(),
        "a `$` read's refusal reaches the program"
    );
    debug_assert!(
        pass.demand.pending.is_empty(),
        "a walk from the root finishes every callable a component reaches"
    );
    Ok(())
}

/// A binder's static type: a type's interval, or a quantified callable's scheme beside the bounds
/// its group writes over names.
type Bound<'o> = crate::scope::Holding<'o>;

/// `entries`, written in key order, laid through `lay` as a keyed table.
fn keyed<'o, K: Ord + Copy, V: Copy>(lay: impl Lays<'o>, entries: &[(K, V)]) -> Keyed<'o, (K, V)> {
    Keyed::from_sorted(collect(lay, entries.iter().copied()))
}

/// Keep the newest of `held`'s records at each key: the latest written last.
fn newest<K: Ord + Copy, T>(held: &mut BumpVec<'_, (K, T)>) {
    // A stable sort keeps the records at one site in order, the newest last.
    held.sort_by_key(|(site, _)| *site);
    held.reverse();
    held.dedup_by_key(|(site, _)| *site);
}

/// Whether a value of the static type `typed` can reach a type minted at run: where its upper end
/// is porous or exposing, and, where that is exact and closed, where it is exposing — an exact
/// closed site carries that very type, and the surface door hides what the type does not name.
fn porous_site(types: &Chain<'_, '_, '_, '_>, typed: Interval) -> bool {
    // A fold's reading, which is the load's alone.
    match judge::closed_point(types, typed) {
        Some(_) => types.exposing(typed.upper),
        None => porous_slot(types, typed.upper),
    }
}

/// Whether a value held to the declared type `slot` — a return, a parameter — can carry a type
/// minted at run.
fn porous_slot(types: &Chain<'_, '_, '_, '_>, slot: Parametric) -> bool {
    types.porous(slot) || types.exposing(slot)
}

/// What a view's sides memo holds: the sides beside the two types read, which a hit judges again
/// so its unit marks as the first did.
type SidesRead = (
    views::Sides,
    DeclaredType<Parametric>,
    DeclaredType<Parametric>,
);

/// Where a coordinate lands, its captures followed to their sources.
#[derive(Clone, Copy)]
enum Landing {
    Builtin(BuiltinIndex),
    /// A slot of the shape at `level`: a local, or the knot member a capture names.
    Slot {
        level: ChainLevel,
        slot: Slot,
    },
    /// A capture whose source the chain does not hold: a hole, a name offered, or a read past the
    /// chain's first shape.
    Open {
        hole: bool,
    },
}

/// A landing, and whether the walk to it crossed into a quote's code: took a capture of a shape
/// that roots a chain.
#[derive(Clone, Copy)]
struct Followed {
    landing: Landing,
    crossed: bool,
    /// The capture of a quote's code the walk took into it, or ended at: a hole, a `\` mark or a
    /// `$` name, each a name the code is run with.
    entered: Option<Unknown>,
}

/// The units whose records a walk read without running them — one a class's content is read off,
/// or one off the chain — each beside its record's frontier, which a read of one of
/// its facts gathers, and each one's tag. Kept apart from the walk's units, so a read door that
/// takes `&self` can tag one at its first read.
struct Read<'p, 'o> {
    units: ReadUnits<'p, 'o>,
    /// Each unit read, by its id.
    tags: BumpBackedMap<'p, UnitId, ReadUnit>,
}

/// How the walk enters an inline body's parameters: as a `USING … SCOPE` body, each surfaced name
/// the member read of an operand of this static type, written at this site of the encloser, or as
/// a `MATCH` arm, whose `it` lies within this interval — each beside the unit that fixed it. A
/// plain body binds no parameter.
#[derive(Clone, Copy)]
enum Entering {
    Plain,
    Surfaced(Interval, RanUnit, Site),
    Arm(Interval, RanUnit),
}

/// Where a value held to a type is pinned at its paths
/// ([`at_its_paths`](Pass::at_its_paths)): nowhere, at the binder an annotated `LET` binds
/// (re-stamped at its declared type, since a point over the binder's own class needs the binder
/// bound to stamp it), or in place at its operand's paths (re-stamped at the pinned point).
#[derive(Clone, Copy)]
enum PinnedAt<'c> {
    Nowhere,
    Binder(Binder),
    Operand(Binder, &'c [ValueSymbol]),
}

/// What a hold's value is read through, which names its refusals where the value is opaque.
#[derive(Clone, Copy)]
enum HeldFrom<'graph> {
    /// A `:!`'s operand, the `:!` at the source: refused where a binding makes it opaque, which a
    /// `:!` retypes nowhere, whatever the type.
    Ascribed(&'graph ExpressionPart<'graph>, SourceRef),
    /// An annotated `LET`'s value, where it has one: a refusal names the read that made it opaque
    /// where it is, as a binding decides ([`AskRole::Noted`]).
    Annotated(Option<&'graph ExpressionPart<'graph>>),
}

/// What a hold's retype re-stamps at as the load reads it, beside the question a binding decides.
#[derive(Clone, Copy)]
enum Restamped {
    /// An exact closed module, re-stamped at what the run retypes it to: a text fact.
    Exact(Restamp),
    /// How the restamp door answered, where the walk asked it.
    Asked(Option<Answer>),
    /// The door unasked.
    Unasked,
}

/// One running unit's gathering: each unknown it read itself beside why, and each ended frontier
/// it read, cut to the chain as it read it. Unsorted until its frontier lays it.
struct Gathering<'p, 'o> {
    noted: BumpVec<'p, Noted>,
    reads: BumpVec<'p, Cut<'o>>,
    /// Each question a door posed in the gathering's own unit, in order: never another's.
    posed: BumpVec<'p, Posed<'p>>,
}

impl<'p> Gathering<'p, '_> {
    fn new(scratch: BumpAllocator<'p>) -> Self {
        Gathering {
            noted: BumpVec::new_in(scratch),
            reads: BumpVec::new_in(scratch),
            posed: BumpVec::new_in(scratch),
        }
    }
}

/// Where a unit the walk ran stands.
#[derive(Clone, Copy)]
enum Phase<'o> {
    /// It runs: its gathering is the walk's.
    Running,
    /// It ended: its record's frontier.
    Ended(Frontier<'o>),
    /// A refusal unwound it before it ended: it wrote no record.
    Unwound,
}

/// One unit the walk ran, or one owning body's closing.
struct UnitState<'p, 'o> {
    id: UnitId,
    phase: Phase<'o>,
    /// What its record keeps beside its body's own facts: the signature of each module body it
    /// ran; each callable or quote's code it births; each path it resolved first on its chain;
    /// what the folds read.
    typed: BumpVec<'p, (Segment, Typed<'o>)>,
    born: BumpVec<'p, (Segment, Born<'o>)>,
    paths: BumpVec<'p, ((Segment, PathName), (PathEntry<'o>, Resolution<'o>))>,
    named_variables: BumpVec<'p, NamedVariable>,
    /// An entry unit's seed of each binder, by slot.
    seeds: BumpVec<'p, (Slot, Frontier<'o>)>,
    /// The rules it decided at sites of its bodies whose asks a binding answers again.
    questions: BumpVec<'p, SiteQuestion<'o>>,
    /// A seed's entry unit, whose record keeps what the seed fixes.
    owner: Option<RanUnit>,
    /// Where it wrote into its owning body's level: what its record lays.
    wrote: BumpVec<'p, Wrote>,
    /// What its facts give its owning body's class: a porous exit, how many of its minting sites
    /// are views over closed trees, and the run mints of the blocks and module bodies it ran.
    exits: bool,
    closed: u32,
    folded: u32,
}

impl<'p, 'o> UnitState<'p, 'o> {
    /// The state of `id` as it opens: a unit or a body's closing.
    fn new(id: UnitId, scratch: BumpAllocator<'p>) -> Self {
        UnitState {
            id,
            phase: Phase::Running,
            typed: BumpVec::new_in(scratch),
            born: BumpVec::new_in(scratch),
            paths: BumpVec::new_in(scratch),
            named_variables: BumpVec::new_in(scratch),
            seeds: BumpVec::new_in(scratch),
            questions: BumpVec::new_in(scratch),
            owner: None,
            wrote: BumpVec::new_in(scratch),
            exits: false,
            closed: 0,
            folded: 0,
        }
    }
}

/// Where a unit wrote a fact into its owning body's [`Level`]: a slot, a statement or a use of the
/// dense tables, a site or a level of the keyed ones, or an index into a list. A unit's record lays
/// what it wrote, never a scan of the whole body.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Wrote {
    Declared(Slot),
    Registered(Slot),
    Binder(Slot),
    Statement(usize),
    Use(usize),
    Part(Site),
    Expression(Site),
    Selection(Site),
    Traced(Site),
    Settled(usize),
    Minting(usize),
    Instance(usize),
    Named(usize),
    Route(usize),
    Arms(usize),
    Retype(usize),
    Tree(usize),
    Picks(usize),
    Giver(usize),
}

/// One shape on the chain, innermost last, with what the walk has fixed of it so far, each fact
/// beside the unit that fixed it.
struct Level<'p, 'o, 'graph> {
    shape: &'graph BodyShape<'graph>,
    /// Whether the shape roots a chain: the program or a quote's code.
    roots_chain: bool,
    /// The index in `Pass::paths` of the table of the chain the shape sits on.
    paths: usize,
    /// The type half's facts: each type binder's declaration and each registration's entry, by
    /// slot, and each recorded type expression's type, by site.
    declared: BumpVec<'p, Option<(StaticType<'o>, RanUnit)>>,
    registered: BumpVec<'p, Option<(StaticRegistered<'o>, RanUnit)>>,
    expressions: BumpBackedMap<'p, Site, (StaticType<'o>, RanUnit)>,
    /// Each part's static type, by site: its latest where the walk typed it twice.
    parts: BumpBackedMap<'p, Site, (Interval, RanUnit)>,
    /// Each part's [peek](Pass::peeked), by site, made once, beside the gathering it noted into: a
    /// part is peeked only while its statement's unit runs, so the miss already noted what it read
    /// into the gathering a hit would note into.
    peeks: BumpBackedMap<'p, Site, (Option<Interval>, Option<RanUnit>)>,
    /// Whether each part is a value the frame body [received](Pass::received), by site, read once:
    /// it reads only the chain's shapes and the builtins, which stay put while the level stands.
    received: BumpBackedMap<'p, Site, bool>,
    statements: BumpVec<'p, Option<(Interval, RanUnit)>>,
    binders: BumpVec<'p, (Bound<'o>, Option<RanUnit>)>,
    /// What the walk fixed about each keyworded use, by index into the shape's candidate lists.
    uses: BumpVec<'p, (UseStatics<'o>, Option<RanUnit>)>,
    /// Each keyworded use the walk selected a candidate at, by its node's site, beside the closed
    /// point each variable of the candidate's group solves to there, by group index.
    selections: BumpBackedMap<'p, Site, (Points<'o>, RanUnit)>,
    /// Each selected use of a callable body, by its node's site, beside what the site fixes of
    /// its callee's names.
    traced: BumpBackedMap<'p, Site, (Traced<'o>, RanUnit)>,
    /// Each `:!` whose operand's static upper end lies under its type, and each annotated binder's
    /// type part whose value's does.
    settled: BumpVec<'p, (Site, RanUnit)>,
    /// Each site where a quantified function is read, beside what the load fixed there.
    instances: BumpVec<'p, (Site, InstanceRead<'o>, RanUnit)>,
    /// Each call by name's contributions, by its argument part's site: per parameter in symbol
    /// order.
    named: BumpVec<'p, (Site, &'o [Contribution<'o>], RanUnit)>,
    /// Each tail call's route, by its node's site.
    routes: BumpVec<'p, (Site, Route<'o>, RanUnit)>,
    /// Each `MATCH`'s arms, by its node's site.
    arms: BumpVec<'p, (Site, Arms<'o>, RanUnit)>,
    /// Each retype to a closed declared type, by its settled site or member read's node site.
    retypes: BumpVec<'p, (Site, Restamp, RanUnit)>,
    /// Whether a porous value leaves the shape: through its return, or an argument of a call it
    /// makes into a frame. A block's and a module body's are folded into the shape enclosing them.
    exits: bool,
    /// The shape's own minting sites.
    minting: BumpVec<'p, (Site, RanUnit)>,
    /// Each part typed ahead of the member read reading it, which the read's typing takes as it
    /// is ([`Pass::typed_ahead`]).
    ahead: BumpVec<'p, Site>,
    /// How many of those are views over a closed content tree, which mint nothing at run.
    closed: u32,
    /// The minting sites of the blocks and module bodies the shape runs, folded in.
    folded: u32,
    /// Whether a block or module body the shape runs holds a minting site, a view over a closed
    /// tree included.
    minted_within: bool,
    /// Each `:|` ascription's site, beside its operand's content tree.
    trees: BumpVec<'p, (Site, &'o Tree<'o>, RanUnit)>,
    picks: BumpVec<'p, (Site, &'o [Pick<'o>], RanUnit)>,
    /// Who gives each module binder its content, by address — a slot or a part held in place —
    /// and a `MODULE` or `GROUP` body's closed built value ([`Typed::givers`]).
    givers: BumpVec<'p, (Address, Giver<'o>, RanUnit)>,
    /// A `MODULE` or `GROUP` body's signature, written over names, where the walk typed one: the
    /// decided name on whether every member is exact ([`Typed::signature`]).
    signature: Option<BodySignature>,
    /// The statement the walk is typing: where it looks for a part first.
    statement: usize,
    /// A `MODULE` body's builder captures' trees, resolved once a leaf on one of its binders is
    /// keyed on them.
    captures: Option<&'o [(u32, Tree<'o>)]>,
}

impl Level<'_, '_, '_> {
    /// The sites this shape and the blocks and module bodies it runs mint at at run: every minting
    /// site but a view over a closed content tree.
    fn run_mints(&self) -> u32 {
        self.minting.len() as u32 - self.closed + self.folded
    }
}

/// Tarjan's bookkeeping over the callable bodies the walk types, so a call into a body still
/// being typed — itself, or one of a cycle of them — never unfolds, whatever order the bodies are
/// walked in.
struct Demand<'p, 'o> {
    /// Each callable's mark, by segment, once the walk enters it.
    marks: BumpBackedMap<'p, Segment, Mark>,
    /// Each callable entered and not yet in a finished component, innermost last.
    stack: BumpVec<'p, Segment>,
    next: u32,
    /// Each closing computed whose component is not finished yet, beside its frontier.
    pending: BumpVec<'p, (Segment, Closing<'o>, Frontier<'o>)>,
}

/// One callable's place in [`Demand`].
#[derive(Clone, Copy)]
struct Mark {
    index: u32,
    low: u32,
    on_stack: bool,
    /// Whether a kept call of the body reaches the body itself.
    self_edge: bool,
}

/// The walk's state: the chain of enclosing shapes. Every value a record keeps is laid through
/// `lay`, at `'o`, and every other in `scratch`, at `'p`; every type is interned through `types`.
struct Pass<'p, 'o, 'x, 'graph, 'tier, 'pair, 'reg, S: Store<'o>> {
    shapes: &'graph Shapes<'graph>,
    builtins: &'graph KBuiltins<'graph, 'graph>,
    types: &'x Chain<'tier, 'pair, 'reg, 'x>,
    scratch: BumpAllocator<'p>,
    store: &'x S,
    lay: S::Lay,
    chain: LevelStack<'p, 'o, 'graph>,
    /// Every unit the walk ran, and every closing, by tag.
    units: Units<'p, 'o>,
    /// The tag of each unit the walk ran, by id: the newest where it has two.
    started: BumpBackedMap<'p, UnitId, RanUnit>,
    read: std::cell::RefCell<Read<'p, 'o>>,
    /// The units running, innermost last, beside each one's gathering: every unknown and ended
    /// frontier its facts read so far, unsorted until its frontier lays it.
    open: BumpVec<'p, RanUnit>,
    scopes: std::cell::Cell<BumpVec<'p, Gathering<'p, 'o>>>,
    /// Each owning body the walk has entered, by segment.
    walked: BumpBackedSet<'p, Segment>,
    demand: Demand<'p, 'o>,
    /// The levels of the type captures each body composes so far, beside its segment: a lexical
    /// variable a contribution or a solution names, read from inside the body and homed outside it.
    composed: BumpBackedSet<'p, (Segment, LexicalLevel)>,
    /// Whether the walk is typing a quote's code as a traced `EVAL` runs it, no hole filled: it
    /// fixes nothing.
    unfilled: bool,
    /// Whether the walk leaves every keyworded use whole and refuses none: the narrowing law's
    /// switch.
    unnarrowed: bool,
    /// Each content tree read on the chain, by its shape's address and where it is written.
    trees: BumpBackedMap<'p, (ShapeAddress, Written), (Tree<'o>, RanUnit)>,
    /// Each binder whose tree is being read, by its shape's address: a binder read through itself
    /// reads as a leaf.
    reading: BumpVec<'p, (ShapeAddress, Slot)>,
    /// Each module binder whose content tree the walk fixed, and each view written in place whose
    /// tree it recorded, by its shape and its holder: the tree, the unit that fixed it, and the
    /// identity of each module it holds, its own and a binder's members'.
    holding: BumpBackedMap<'p, (Segment, Holder), (Tree<'o>, RanUnit, &'o [Identity])>,
    /// Each holder holding a module of a tree of some identity, by its shape and that identity:
    /// the newest of [`held`](Self::held)'s entries for them. Where a class's variable is read
    /// through a root holding a module of its tree.
    holders: BumpBackedMap<'p, (Segment, Identity), u32>,
    /// Each holder `holders` lists, beside the index of the one listed before it.
    held: BumpVec<'p, (Holder, Option<u32>)>,
    /// How many module binders' content trees the walk fixed so far: a binder fixed again, to a
    /// tree holding nothing, counts.
    fixings: u32,
    /// Each class the walk asked a shape to reach, by the shape, the class and how many content
    /// trees the walk had fixed then ([`fixings`](Self::fixings)), beside the answer and the units
    /// the search gathered: a shape reaches a class alike until another content tree is fixed.
    reached: std::cell::RefCell<BumpBackedMap<'p, Reach, Reached<'p, 'o>>>,
    /// Each binder's tree, by its shape's address, its slot and, read through a body's tree, the
    /// address of that tree's captures: built once per binding.
    binders: BumpBackedMap<'p, (ShapeAddress, Slot, Option<CapturesAddress>), (Tree<'o>, RanUnit)>,
    /// What shaped the binder tree being built besides the program's text.
    shaped: trees::Shaped,
    /// What each view over a closed tree binds, by its identity: a chain of views reads each once.
    views: BumpBackedMap<'p, Identity, (Option<Exposure<'o, 'p>>, RanUnit)>,
    /// Each module value member of a module retyped to a signature a holder holds, by the retyped
    /// tree's identity: the member's label beside its tree, as a read through the header reads it.
    retyped_members: BumpBackedMap<'p, Identity, &'o [(ValueSymbol, Tree<'o>)]>,
    /// What each opaque view's fit solves, by its application and its source's identity, beside the
    /// type its source carries: a `:|` fits its source, and reads that type, once.
    view_trees: BumpBackedMap<'p, (KType, Identity), trees::Fitted>,
    /// What each read of a value a lay may reach twice yields, so a chain of views reads each
    /// member once.
    steps: BumpBackedMap<'p, (views::ViewIdentity, views::Step), Option<views::Carried<'o>>>,
    /// Each value a view rebuilt, by what it was rebuilt from.
    rebuilds: BumpBackedMap<'p, views::Rebuild, views::Carried<'o>>,
    /// The modules each rebuilt union of cells' signatures may be, cell by cell.
    modules: BumpBackedMap<'p, views::ViewIdentity, &'p [views::Carried<'o>]>,
    /// Each declared type a view reads either side, by its two sides' handles.
    sides: BumpBackedMap<'p, (DeclaredType<Parametric>, KType, KType), SidesRead>,
    /// The path table of each chain being typed, outermost first.
    paths: BumpVec<'p, paths::ChainPaths<'p, 'o, 'graph>>,
    /// Each `MODULE` or `GROUP` body the walk typed, by address: whether it, or a block or module
    /// body it runs, holds a minting site.
    module_mints: BumpBackedMap<'p, ShapeAddress, bool>,
    /// The first `MODULE` body found composing a type its `OVER` list does not name, beside the
    /// refusal it gives where it is typed.
    unlisted: Option<(Segment, ShapeError<'o>)>,
    /// The quote's code a `$` read refused by [`scheme_read`](Pass::scheme_read) left: its
    /// refusal is the program's error, not that quote's, so the code's walk hands it on.
    escaped: Option<Segment>,
    /// Where the root of the path the walk last resolved is written, where it is written in place
    /// and the path resolved to a class.
    open_path: Option<SourceRef>,
    /// Each component being typed, outermost first, by its shape's level and its members: a
    /// fellow's callable is not typed on demand while its component is, since its body reads the
    /// fellows' facts, not their seeds.
    components: BumpVec<'p, (ChainLevel, &'graph [Slot])>,
    /// Each binder a leaf of an open tree reads in the run being typed, by the tree's identity.
    leaf_binders: std::cell::RefCell<BumpBackedMap<'p, Identity, &'p [Binder]>>,
    /// The term of the name of the type each module binder carries, by binder: minted once
    /// ([`carried`](Pass::carried)).
    carried: std::cell::RefCell<BumpBackedMap<'p, Unknown, crate::scope::CarriedTerm>>,
}

/// A reach the walk keeps ([`Pass::reached`]): the reading shape, the class, and how many content
/// trees the walk had fixed when it searched.
type Reach = (Segment, PathClass, u32);

/// A kept reach's answer, beside the units its search gathered.
type Reached<'p, 'o> = (Option<paths::Witness<'o>>, &'p [Tag]);

/// What the load knows of one candidate's registered expression shape.
#[derive(Clone, Copy)]
enum Known<'x> {
    /// The same at every run.
    Closed(DeclaredType<KType>),
    /// Over lexical variables the run supplies, beside the bounds its group writes over names.
    Rigid(Shaped<'x>),
    Unknown,
}

impl<'x> Known<'x> {
    /// The shape, where the load knows it, each bound over names at its upper end.
    fn shape(self) -> Option<DeclaredType<Parametric>> {
        self.shaped().map(|shaped| shaped.ty)
    }

    /// The shape beside the bounds its group writes over names, where the load knows it.
    fn shaped(self) -> Option<Shaped<'x>> {
        match self {
            Known::Closed(shape) => Some(DeclaredType::<Parametric>::from(shape).into()),
            Known::Rigid(shape) => Some(shape),
            Known::Unknown => None,
        }
    }
}

/// One candidate a keyworded use kept: what the load knows of it, its verdict, its group's
/// intervals where the static solve succeeded, and the instance each instance argument takes.
#[derive(Clone, Copy)]
struct Judgement<'x> {
    candidate: Candidate,
    /// Its position among the candidates the use's selection asks of.
    asked: Asked,
    known: Known<'x>,
    verdict: Verdict,
    intervals: Option<&'x [Interval]>,
    /// The instance each of the use's instance arguments takes at this candidate, in argument
    /// order.
    instances: &'x [Made<'x>],
}

/// What a use's selection question asks of one candidate the load kept, gathered as the walk
/// judges it ([`SiteRule::Selection`]).
#[derive(Clone, Copy)]
struct Asking<'x, 'o> {
    candidate: Candidate,
    position: ListPosition,
    builtin: bool,
    /// The shape a table ranks it by, where it has one, beside its bounds over names.
    shape: Option<Shaped<'x>>,
    /// Its verdict's question, where the load reads its shape.
    verdict: Option<Question<'x>>,
    /// What each instance argument's slot asks of it, in the order the walk asks.
    checks: &'x [Check<'x, 'o>],
    /// What it takes each instance argument at ([`Selectable::wanted`](crate::scope::Selectable)):
    /// each member of a module the load cannot see, then each quantified function.
    wanted: &'x [WantedAt<'x>],
    /// Its builtin's needs, each beside its argument and what the argument may lack, where the
    /// rule narrowed the need by a name: each name's question whether the argument names no
    /// field by it, `None` where it lacks it at every binding, beside the refusal naming it.
    needs: &'x [(Interval, rules::SlotNeed<'x>, &'x [Lacking<'x, 'o>])],
    /// Where a surfaced key holds it, whether the key is exactly its head.
    surfaced: Option<bool>,
    /// Each variable of its group, as [`Pass::pointing`] reads it.
    points: Option<&'x [(Interval, Option<u16>)]>,
    /// Where it is a surfaced signature head in filled code, the head, which a frame retypes to
    /// once it is closed.
    retyped: Option<DeclaredType<Parametric>>,
}

/// What a use's selection question words its refusals by ([`Pass::selection_of`]): its key, the
/// `NoAdmittingCandidate` a use no candidate admits is refused in and each argument as a refusal
/// lists it, built only where the question is laid; beside the load's refusal over an instance
/// argument, and the first candidate the load dropped over a need, by its position, beside the
/// refusal naming what its argument lacks.
struct Refusing<'w, 'o> {
    key: &'o [KeyElement],
    /// `NoAdmittingCandidate`, worded through the read of the opaque argument at an index of
    /// `opaque`, where given.
    no_admitting: &'w dyn Fn(Option<usize>) -> ShapeError<'o>,
    uppers: &'w dyn Fn() -> &'o [DeclaredType<Parametric>],
    members: &'w dyn Fn() -> &'o [crate::scope::ListedMember],
    refused: Option<ShapeError<'o>>,
    dropped: Option<(ListPosition, Option<ShapeError<'o>>)>,
    /// Whether the text leaves the use to the call ([`Selecting::left`](crate::scope::Selecting)).
    left: bool,
    /// Each evaluated argument some binding may find opaque, in argument order: its lower end,
    /// beside the refusal of a use left to the call over it.
    opaque: Option<&'w [(Parametric, ShapeError<'o>)]>,
}

/// One name an argument a need drops may lack ([`Asking::needs`]): the question whether it lacks
/// it, `None` where it does at every binding, beside the refusal naming it.
type Lacking<'x, 'o> = (Option<Question<'x>>, ShapeError<'o>);

/// What a candidate where `sites` take `instances` takes each at ([`Asking::wanted`]): each member
/// of a module the load cannot see at its solution, the type it is wanted at, in argument order;
/// then each quantified function at its instance.
fn wanted_at<'x>(
    sites: &[InstanceArgument<'_, '_>],
    instances: &[Made<'x>],
    scratch: BumpAllocator<'x>,
) -> &'x [WantedAt<'x>] {
    let mut wanted = BumpVec::new_in(scratch);
    for (site, (_, solution)) in sites.iter().zip(instances) {
        if let (Instancing::Member { .. }, [at]) = (site.instancing, solution) {
            wanted.push(WantedAt::Member(*at));
        }
    }
    for (site, (typed, solution)) in sites.iter().zip(instances) {
        if let Instancing::Scheme(..) = site.instancing {
            wanted.push(WantedAt::Instance {
                ktype: typed.upper,
                solution,
            });
        }
    }
    wanted.leak()
}

/// The refusal naming what an argument whose lower end is `lower` lacks, a need narrowed by a name
/// dropping its candidate, at `at`.
fn lacking<'e>(lower: Parametric, lacks: Lacks, at: SourceRef) -> ShapeError<'e> {
    match lacks {
        Lacks::Field(field) => ShapeError::NoField {
            of: lower,
            written: None,
            field,
            at,
        },
        Lacks::Member(member) => ShapeError::NoMember {
            of: lower,
            member,
            at,
        },
    }
}

/// A use's selection built in scratch ([`Pass::selection_of`]), beside each ask's rigid answer —
/// `None` where every ask is over closed types, which its door answers where the decision reads
/// it — and the selection laid, once a reader keeps it.
struct Built<'p, 'o> {
    selection: Selection<'p>,
    rigid: Option<&'p [Option<Answer>]>,
    /// Each candidate's own refusals, in the order of their arms, the last of the question's.
    own: &'p [ShapeError<'o>],
    laid: Cell<Option<Selection<'o>>>,
}

impl<'p, 'o> Built<'p, 'o> {
    /// The selection laid through `lay`, once.
    fn laid(&self, lay: impl Lays<'o>) -> Selection<'o> {
        if let Some(laid) = self.laid.get() {
            return laid;
        }
        let laid = self.selection.laid(lay);
        self.laid.set(Some(laid));
        laid
    }

    /// The load's answer to the ask at `index`: its rigid answer, or its closed answer where every
    /// ask is over closed types.
    fn answer(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        index: u16,
    ) -> Option<Answer> {
        match self.rigid {
            Some(rigid) => rigid[usize::from(index)],
            None => answer(types, scratch, &self.selection.asks[usize::from(index)]),
        }
    }

    /// Whether a binding decides the selection: then its question is laid.
    fn varies(&self) -> bool {
        self.rigid.is_some_and(|rigid| rigid.contains(&None))
    }

    /// The selection's decision as the load takes it, each ask answered as
    /// [`answer`](Self::answer) answers it.
    fn decide(&self, types: &Chain<'_, '_, '_, '_>, scratch: BumpAllocator<'_>) -> SiteAnswer {
        let mut asks = AskedBy(|index: u16| self.answer(types, scratch, index));
        self.selection.decide(&mut asks)
    }

    /// What the candidate at `at` does at its call as the load decides it: `None` where a binding
    /// decides it.
    fn runs(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        at: Asked,
    ) -> Option<Run> {
        let mut asks = AskedBy(|index: u16| self.answer(types, scratch, index));
        self.selection.runs(at, &mut asks)
    }

    /// The refusal at the arm `arm` of a binding that refuses the use, worded by `refusing` at
    /// `at` as [`Selecting::refusal`](crate::scope::Selecting::refusal) names it: only where the
    /// question is laid or the load refuses the use.
    fn word(&self, refusing: &Refusing<'_, 'o>, at: SourceRef, arm: u16) -> ShapeError<'o> {
        let key = refusing.key;
        let refusal = (self.selection.layout.refusal(arm))
            .expect("a selection's refusal arm is one its layout records");
        match refusal {
            SelectionRefusal::NoAdmitting => (refusing.no_admitting)(None),
            SelectionRefusal::NoAdmittingThrough(index) => {
                (refusing.no_admitting)(Some(usize::from(index)))
            }
            SelectionRefusal::NoInstanceAt => ShapeError::NoInstanceAtCandidates { key, at },
            SelectionRefusal::Ambiguous(count) => ShapeError::Ambiguous {
                key,
                arguments: (refusing.uppers)(),
                members: (refusing.members)(),
                count,
                at,
            },
            SelectionRefusal::Refused => refusing.refused.expect("the load dropped one"),
            SelectionRefusal::Lacks => (refusing.dropped)
                .and_then(|(_, lacks)| lacks)
                .expect("the load dropped one over a need narrowed by a name"),
            SelectionRefusal::Split => ShapeError::AmbiguousInstance { key, at },
            SelectionRefusal::Opaque(index) => {
                let opaque = refusing.opaque.expect("an argument may be opaque");
                opaque[usize::from(index)].1
            }
            SelectionRefusal::Own(index) => self.own[usize::from(index)],
        }
    }

    /// Each arm's refusal ([`word`](Self::word)), by arm, `None` at a candidate's.
    fn worded(
        &self,
        refusing: &Refusing<'_, 'o>,
        at: SourceRef,
        scratch: BumpAllocator<'p>,
    ) -> &'p [Option<ShapeError<'o>>] {
        let layout = self.selection.layout;
        scratch.fill(usize::from(layout.arms()), |arm| {
            let arm = arm as u16;
            layout.refusal(arm).map(|_| self.word(refusing, at, arm))
        })
    }
}

/// A unit's statements in program order, beside the callables, quotes' code and blocks they nest,
/// each in program order: collected once per unit.
#[derive(Clone, Copy)]
struct UnitStatements<'p, 'graph> {
    statements: &'p [usize],
    callables: &'p [&'graph BodyShape<'graph>],
    codes: &'p [&'graph BodyShape<'graph>],
    blocks: &'p [&'graph BodyShape<'graph>],
}

/// What a keyworded use reads of one candidate, read once per use: what the load knows of its
/// registered shape, the heads it holds where it is a `USING … SCOPE` block's surfaced key, and the
/// slots its shape's solve reads, empty where the load does not know the shape.
#[derive(Clone, Copy)]
struct CandidateRead<'p, 'graph> {
    known: Known<'p>,
    surfaced: Option<&'graph [SurfacedHead<'graph>]>,
    solving: &'p [bool],
}

/// An instance: its exact static type beside the solution it is made at, scratch-lived until its
/// site is recorded.
type Made<'x> = (Interval, &'x [Parametric]);

/// The questions whether an instance lies under the type it is wanted at, where a binding decides
/// them: first whether that type is a function type, a no refused `unfixed`; then the instance's
/// own, any no refused `none` (`NoInstance`).
#[derive(Clone, Copy)]
struct AskedAt<'x, 'o> {
    function: Option<Question<'x>>,
    questions: &'x [Question<'x>],
    unfixed: ShapeError<'o>,
    none: ShapeError<'o>,
}

/// An instance made, beside the questions whether one lies under the type it is wanted at, where a
/// binding decides them ([`SiteRule::InstanceAtFunction`]).
type MadeAsked<'x, 'o> = (Made<'x>, Option<AskedAt<'x, 'o>>);

/// What [`Pass::instances`] makes at a candidate: each instance argument's instance, and what each
/// asks of it where a binding decides it, in the order the walk asks.
type MadeAt<'x, 'o> = (&'x [Made<'x>], &'x [Check<'x, 'o>]);

/// One check an instance argument's slot makes of a candidate where a binding decides it: the
/// question whether an argument the slot is solved from is `Any`, whether its interval is one
/// type (`exact`: undecided, the candidate is at most *maybe*), or whether an instance lies under
/// the slot; beside the answer that drops it, `when`, and the refusal of a lone candidate so
/// dropped.
#[derive(Clone, Copy)]
struct Check<'x, 'o> {
    question: Question<'x>,
    when: bool,
    exact: bool,
    refusal: ShapeError<'o>,
}

/// A check a binding decides of an instance slot's solve ([`Pass::slot_wanted`]): its question,
/// the answer that leaves the variables `shared` with the slot open, and whether an undecided
/// answer leaves the candidate at most *maybe*.
#[derive(Clone, Copy)]
struct Unfixing<'p> {
    question: Question<'p>,
    when: bool,
    exact: bool,
    shared: &'p [usize],
}

/// Another slot an instance slot's group is solved from ([`Pass::slot_wanted`]): its position,
/// its declared type, the type the solve reads there, whether it solves at a contribution the
/// load does not know, and the upper end a binding may make `Any`, where one may.
type Other = (usize, Parametric, Interval, bool, Option<Parametric>);

/// An instance site, where it is instanced, beside what it instances and where it is written.
type InstanceAt<'graph, 'o> = (Instanced<'graph>, Instancing<'o>, SourceRef);

/// What an instance site instances: a quantified function of a scheme, beside the bounds its group
/// writes over names; or the value member `name` of a module the load cannot see, which carries
/// `carried`, read at `typed`, whose scheme, if it has one, a binding gives
/// ([`Rule::MemberInstance`]).
#[derive(Clone, Copy)]
enum Instancing<'o> {
    Scheme(Scheme, crate::scope::Rebounds<'o>),
    Member {
        name: ValueSymbol,
        carried: Parametric,
        typed: Interval,
    },
}

/// Where an instance site is written: a name read there, a quantified `FN` written in place, whose
/// body the instance is born from, or a member read of a quantified member.
#[derive(Clone, Copy)]
enum Instanced<'graph> {
    Name(&'graph ExpressionPart<'graph>),
    Literal(&'graph BodyShape<'graph>),
    /// A member read, `m.f`, of a quantified member.
    Member(&'graph KExpression<'graph>),
}

/// An instance argument of a keyworded use: its slot's position, its part as written, where its
/// instance is made, what it instances and where it is written.
#[derive(Clone, Copy)]
struct InstanceArgument<'graph, 'o> {
    position: usize,
    part: &'graph ExpressionPart<'graph>,
    instanced: Instanced<'graph>,
    instancing: Instancing<'o>,
    at: SourceRef,
}

/// Why a quantified callee's other arguments give an instance argument's slot no wanted type.
enum Unsolved<'p> {
    /// One can never fit its own slot: the call can never be admitted.
    Misfit,
    /// They leave these variables of the group the slot names open.
    Open(BumpVec<'p, usize>),
}

/// Whether `group` reads a piece of one of its variables: a callable read only at a call's head
/// for that rather than for a slot binding a variable.
fn pieced(group: crate::type_lattice::Group<'_>) -> bool {
    (0..group.binding.len()).any(|variable| group.piece_of(variable).is_some())
}

/// A call by name's argument laid onto its callee's slots: the argument's static type, each slot's
/// static type, and each slot's contribution.
type Laid<'p, 'o> = (Interval, &'p [Interval], &'o [Contribution<'o>]);

/// A call by name over a record literal: its callee, the argument, the argument's fields, and the
/// call's node.
type ByNameLiteral<'p, 'graph> = (
    Callee<'p>,
    &'graph ExpressionPart<'graph>,
    &'graph [(BinderSymbol, ExpressionPart<'graph>)],
    &'graph KExpression<'graph>,
);

/// A call by name's callee, read as a keyworded use's lone candidate.
#[derive(Clone, Copy)]
struct Callee<'p> {
    /// The callee's type as the load reads it — its function type or scheme — which a refusal
    /// names.
    function: DeclaredType<Parametric>,
    /// The bounds `function`'s group writes over names, in its own numbering.
    rebounds: crate::scope::Rebounds<'p>,
    /// An expression shape over the callee's parameters, one slot each in symbol order, every slot
    /// in class 0, returning its return: a scheme over the callee's group where it has one, beside
    /// the bounds that group writes over names.
    shape: Shaped<'p>,
    /// The parameters' names in symbol order: slot `i` is `names[i]`'s.
    names: &'p [BinderSymbol],
    /// The type the argument is wanted at: an unquantified callee's parameter record.
    wanted: Option<Parametric>,
    /// Whether the load knows the callee exactly — a scheme, or a point at an unquantified
    /// function type. Only an exact callee is judged and records contributions: one known at most
    /// may bind a function admitting more, or naming other parameters.
    exact: bool,
    /// Where a binding decides whether the callee is exact, the question it asks: the call's type
    /// is the decided name on it.
    undecided: Option<Question<'p>>,
    /// The slots `shape`'s solve reads.
    solving: &'p [bool],
}

// The walk's chain, by level: a capture past its first shape is one the chain's root is run with.
impl<'o, 'graph: 'o, S: Store<'o>> CaptureChain for Pass<'_, 'o, '_, 'graph, '_, '_, '_, S> {
    type At = ChainLevel;

    fn outward(&self, level: ChainLevel, hops: u32) -> Option<ChainLevel> {
        level.outward(hops)
    }

    fn capture_source(&self, level: ChainLevel, capture: CaptureSlot) -> CaptureSource {
        self.shapes
            .capture_source(self.chain[level].shape.segment(), capture)
    }

    fn member(&self, level: ChainLevel, component: ComponentIndex, index: u32) -> Slot {
        self.chain[level].shape.components()[component.index()].members[index as usize]
    }
}

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// The shape the load built at `segment`.
    fn shape_at(&self, segment: Segment) -> &'graph BodyShape<'graph> {
        self.shapes.shape_at(segment)
    }

    /// The chain level of the frame body the shape at `level` runs in: the nearest at or below it
    /// that is the program, a callable or a quote's code.
    fn frame_level(&self, level: ChainLevel) -> ChainLevel {
        level
            .down_to_root()
            .find(|at| {
                matches!(
                    self.chain[*at].shape.kind(),
                    ShapeKind::Program | ShapeKind::Callable | ShapeKind::Code
                )
            })
            .expect("the chain's first shape is a frame body")
    }

    fn push(&mut self, shape: &'graph BodyShape<'graph>, roots_chain: bool) {
        debug_assert_eq!(
            self.shapes
                .parent(shape.segment())
                .map(|(parent, _)| parent),
            self.chain.last().map(|level| level.shape.segment()),
            "the chain is a root path: each level the body enclosing the next"
        );
        let scratch = self.scratch;
        let (body, slots, lists) = (
            shape.body().len(),
            shape.slots(),
            shape.candidate_lists().len(),
        );
        let mut statements = BumpVec::with_capacity_in(body, scratch);
        statements.resize(body, None);
        let mut binders = BumpVec::with_capacity_in(slots, scratch);
        binders.resize(slots, (Bound::Type(unknown()), None));
        let mut declared = BumpVec::with_capacity_in(slots, scratch);
        declared.resize(slots, None);
        let mut registered = BumpVec::with_capacity_in(slots, scratch);
        registered.resize(slots, None);
        let mut uses = BumpVec::with_capacity_in(lists, scratch);
        uses.resize(lists, (UseStatics::UNFIXED, None));
        // A chain's root opens its table next; any other shape shares the table of the one below.
        let paths = match roots_chain {
            true => self.paths.len(),
            false => {
                (self.chain.last())
                    .expect("an inline body has an encloser on the chain")
                    .paths
            }
        };
        self.chain.push(Level {
            shape,
            roots_chain,
            paths,
            declared,
            registered,
            expressions: bump_table(scratch),
            parts: bump_table(scratch),
            peeks: bump_table(scratch),
            received: bump_table(scratch),
            statements,
            binders,
            uses,
            selections: bump_table(scratch),
            traced: bump_table(scratch),
            settled: BumpVec::new_in(scratch),
            instances: BumpVec::new_in(scratch),
            named: BumpVec::new_in(scratch),
            routes: BumpVec::new_in(scratch),
            arms: BumpVec::new_in(scratch),
            retypes: BumpVec::new_in(scratch),
            exits: false,
            minting: BumpVec::new_in(scratch),
            ahead: BumpVec::new_in(scratch),
            closed: 0,
            folded: 0,
            minted_within: false,
            trees: BumpVec::new_in(scratch),
            picks: BumpVec::new_in(scratch),
            givers: BumpVec::new_in(scratch),
            signature: None,
            statement: 0,
            captures: None,
        });
    }

    /// Walk the owning body `shape` — the program, a callable, or a quote's code — nested in the
    /// shape at chain level `parent`: its entry, each unit and the callables it births, then its
    /// closing record. A quote's code that does not type keeps its refusal in its closing record,
    /// and the walk goes on.
    fn body(
        &mut self,
        parent: Option<ChainLevel>,
        shape: &'graph BodyShape<'graph>,
    ) -> Result<(), ShapeError<'o>> {
        let segment = shape.segment();
        if !self.walked.insert(segment) {
            return Ok(());
        }
        self.owning_body(parent, shape)
    }

    /// [`body`](Self::body) once the body is entered.
    fn owning_body(
        &mut self,
        parent: Option<ChainLevel>,
        shape: &'graph BodyShape<'graph>,
    ) -> Result<(), ShapeError<'o>> {
        let segment = shape.segment();
        let code = shape.kind() == ShapeKind::Code;
        let callable = shape.kind() == ShapeKind::Callable;
        let entered = self.demand.stack.len();
        if callable {
            self.enter(segment);
        }
        let (depth, open) = (self.chain.depth(), self.open.len());
        let roots_chain = parent.is_none();
        self.push(shape, roots_chain);
        let level = self.chain.innermost();
        if roots_chain {
            self.open_paths(shape);
        }
        // A quote whose code could not be built has nothing to type.
        let walked = match code && shape.refusal().is_some() {
            true => Err(*shape
                .refusal()
                .expect("a refused code shape holds its refusal")),
            false => (self.units_of(level, Entering::Plain)).and_then(|_| self.closing(level)),
        };
        // A quote's code keeps its first overlap for the `EVAL` running it to report.
        let walked = walked.map(|(mut closing, tag)| {
            if code {
                closing.overlap = self.overlap_in(shape);
            }
            (closing, tag)
        });
        if roots_chain {
            self.close_paths(shape);
        }
        self.chain.truncate(depth);
        let (closing, frontier) = match walked {
            Ok((mut closing, tag)) => {
                // A quote's code is typed a second time as a traced `EVAL` runs it, past its first.
                if code && parent.is_some() {
                    closing.ran = self.ran(shape);
                }
                self.note_named(segment, |each| closing.each_type(each));
                (closing, self.end(tag))
            }
            // A `$` read refused in the code is the error of the shape writing the quote.
            Err(error) if code && self.escaped == Some(segment) => {
                self.escaped = None;
                self.unwind(open);
                return Err(error);
            }
            Err(error) if code => {
                // A refused quote's rules closed nothing, but a binding may change its refusal.
                self.abandon(entered);
                self.unreached(shape);
                let frontier = self.unwound(open, shape);
                let refused = Closing {
                    class: None,
                    summary: Summary::Absent,
                    ran: None,
                    refusal: Some(resident(self.lay, error)),
                    overlap: None,
                    retypes: Retypes::NONE,
                    questions: Keyed::EMPTY,
                };
                (refused, frontier)
            }
            Err(error) => {
                self.unwind(open);
                return Err(error);
            }
        };
        self.leave(shape);
        match callable {
            true => self.finish(segment, closing, frontier),
            false => self.write_closing(segment, closing, frontier),
        }
        Ok(())
    }

    /// How the shape at `level` entered the inline body `block`, as its facts have it: as a
    /// `USING … SCOPE` body over its operand's static type, or as a `MATCH` arm over the interval
    /// the `MATCH` typed its `it` at, which it holds at the arm's site; each beside the unit that
    /// fixed it.
    fn entering_of(&self, level: ChainLevel, block: &BodyShape<'graph>) -> Entering {
        let shape = self.chain[level].shape;
        let Some((_, statement)) = self.shapes.parent(block.segment()) else {
            return Entering::Plain;
        };
        if block.arm().is_some() {
            let site = (shape.nested_in(statement as usize).iter())
                .find_map(|(site, nested)| (nested.segment() == block.segment()).then_some(*site))
                .expect("an arm is nested in its statement");
            return match self.part_held(level, site) {
                Some((typed, tag)) => Entering::Arm(typed, tag),
                None => Entering::Plain,
            };
        }
        let holding = &shape.body()[statement as usize];
        let surfaces = |node: &'graph KExpression<'graph>| {
            matches!(of_node(shape, node), Form::Using(_))
                && (shape.site_of_body(node).and_then(|site| shape.nested(site)))
                    .is_some_and(|body| body.segment() == block.segment())
        };
        let mut using = surfaces(holding).then_some(holding);
        crate::scope::each_part(holding, |part| {
            if let ExpressionPart::Expression(node) = part
                && surfaces(node)
            {
                using = Some(node);
            }
        });
        let Some(using) = using else {
            return Entering::Plain;
        };
        let [_, operand, _, _] = using.parts else {
            unreachable!("a `USING … SCOPE` has its keyword, its module, `SCOPE` and a body")
        };
        let site = self.site(level, &operand.value);
        match self.part_held(level, site) {
            Some((typed, tag)) => Entering::Surfaced(typed, tag, site),
            None => Entering::Plain,
        }
    }

    /// The first registration of the quote's code `shape`, or of a body nested in it short of
    /// another quote's code, that overlaps a builtin overload, each as the walk typed it.
    fn overlap_in(&self, shape: &'graph BodyShape<'graph>) -> Option<&'o ShapeError<'o>> {
        let typed = |body: &BodyShape<'graph>, slot| self.registered_cell(body, slot);
        let overlaps = super::check::overlaps_through(
            self,
            shape,
            &typed,
            self.builtins,
            self.types,
            self.scratch,
        );
        overlaps.err().map(|error| resident(self.lay, error))
    }

    /// Run the entry and each unit of the body at `level`, each callable a unit births walked
    /// right after it: an inline body's entry as `entering` says.
    fn units_of(&mut self, level: ChainLevel, entering: Entering) -> Result<(), ShapeError<'o>> {
        let shape = self.chain[level].shape;
        self.unit(level, UnitIndex::ENTRY, |pass| pass.entry(level, entering))?;
        for (index, unit) in shape.units().iter().enumerate() {
            let at = UnitIndex::of_run(index);
            let nests = self.unit_statements(shape, unit.work);
            self.unit(level, at, |pass| pass.steps(level, at, unit.work, nests))?;
            for born in nests.callables {
                self.body(Some(level), born)?;
            }
        }
        Ok(())
    }

    /// The statements of `shape` the unit doing `work` runs, and what they nest.
    fn unit_statements(
        &self,
        shape: &BodyShape<'graph>,
        work: UnitWork,
    ) -> UnitStatements<'p, 'graph> {
        let scratch = self.scratch;
        let mut statements = BumpVec::new_in(scratch);
        match work {
            UnitWork::Statement(index) => statements.push(index as usize),
            UnitWork::Component(index) => {
                statements.extend(
                    (shape.components()[index.index()].members.iter())
                        .filter_map(|member| shape.position_of(*member).statement_index()),
                );
                statements.sort_unstable();
                statements.dedup();
            }
        }
        let (mut callables, mut codes, mut blocks) = (
            BumpVec::new_in(scratch),
            BumpVec::new_in(scratch),
            BumpVec::new_in(scratch),
        );
        for index in statements.iter() {
            for (_, nested) in shape.nested_in(*index) {
                match nested.kind() {
                    ShapeKind::Callable => callables.push(*nested),
                    ShapeKind::Code => codes.push(*nested),
                    ShapeKind::Block => blocks.push(*nested),
                    _ => {}
                }
            }
        }
        UnitStatements {
            statements: statements.leak(),
            callables: callables.leak(),
            codes: codes.leak(),
            blocks: blocks.leak(),
        }
    }

    /// Run `run` as the unit `index` of the owning body at `level`, inside a gathering of its own,
    /// and write its record. The unfilled typing of a quote's code keeps no record: its reads go to
    /// the closing gathering it runs in.
    fn unit(
        &mut self,
        level: ChainLevel,
        index: UnitIndex,
        run: impl FnOnce(&mut Self) -> Result<(), ShapeError<'o>>,
    ) -> Result<(), ShapeError<'o>> {
        if self.unfilled {
            return run(self);
        }
        let id = UnitId {
            segment: self.chain[level].shape.segment(),
            unit: index,
        };
        let tag = self.open_unit(id, false);
        run(self)?;
        let facts = self.record(level, tag);
        // A record names each variable its types hold.
        self.note_named(id.segment, |each| facts.each_type(each));
        let frontier = self.end(tag);
        #[cfg(test)]
        tally(frontier);
        self.store.write(id, UnitRecord::Typed(facts, frontier));
        Ok(())
    }

    /// Open a gathering for `id`, a unit or — `closing` — a body's closing.
    fn open_unit(&mut self, id: UnitId, closing: bool) -> RanUnit {
        let scratch = self.scratch;
        let tag = self.units.push(UnitState::new(id, scratch));
        if !closing {
            self.started.insert(id, tag);
        }
        self.open.push(tag);
        let mut scopes = self.scopes.replace(BumpVec::new_in(scratch));
        scopes.push(Gathering::new(scratch));
        self.scopes.set(scopes);
        tag
    }

    /// End the innermost gathering, `tag`'s: its frontier, laid down.
    fn end(&mut self, tag: RanUnit) -> Frontier<'o> {
        let innermost = self.open.pop();
        debug_assert_eq!(innermost, Some(tag), "gatherings end innermost first");
        let mut scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        let mut gathered = scopes.pop().expect("a running unit has its gathering");
        self.scopes.set(scopes);
        let frontier = Frontier::laid(self.lay, &mut gathered.noted, &gathered.reads);
        #[cfg(test)]
        count(|counts| counts.frontier_entries += frontier.own().len() + frontier.reads().len());
        self.units[tag].phase = Phase::Ended(frontier);
        frontier
    }

    /// Mark unreached each unit of the refused code `code`, and of each body it nests, that this
    /// walk did not end while a walk beneath recorded it: the unit refusing and those past it. A
    /// fresh walk records none of them, so no reader may find one.
    fn unreached(&self, code: &BodyShape<'graph>) {
        if self.unfilled {
            return;
        }
        let enclosed = (self.shapes.bodies().iter())
            .filter(|shape| self.shapes.encloses(code.segment(), shape.segment()));
        for shape in enclosed {
            let units = std::iter::once(UnitIndex::ENTRY)
                .chain((0..shape.units().len()).map(UnitIndex::of_run));
            for unit in units {
                let id = UnitId {
                    segment: shape.segment(),
                    unit,
                };
                let reached = (self.started.get(&id))
                    .is_some_and(|tag| matches!(self.units[*tag].phase, Phase::Ended(_)));
                if !reached && self.store.fact(id).is_some() {
                    self.store.write(id, UnitRecord::Unreached);
                }
            }
        }
    }

    /// Unwind the gatherings opened past `depth` as [`unwind`](Self::unwind) does, handing back
    /// what they gathered beside the frontiers of the units of `code` that ended before its
    /// refusal: the refused closing's frontier, so a binding changing a question the code's typing
    /// reached walks the code again, and one naming its types closes them.
    fn unwound(&mut self, depth: usize, code: &BodyShape<'graph>) -> Frontier<'o> {
        let mut scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        let mut merged = Gathering::new(self.scratch);
        while self.open.len() > depth {
            let tag = self.open.pop().expect("a gathering is open");
            if let Some(gathered) = scopes.pop() {
                merged.noted.extend(gathered.noted);
                merged.reads.extend(gathered.reads);
            }
            self.units[tag].phase = Phase::Unwound;
        }
        self.scopes.set(scopes);
        // A code walked as the walk's root has no encloser on the chain: its own cut is its own.
        let from = match self.chain.is_empty() {
            true => code.segment(),
            false => self.meet(code.segment()),
        };
        let units =
            std::iter::once(UnitIndex::ENTRY).chain((0..code.units().len()).map(UnitIndex::of_run));
        for unit in units {
            let id = UnitId {
                segment: code.segment(),
                unit,
            };
            if let Some((_, frontier)) = self.store.fact(id)
                && !frontier.is_empty()
            {
                merged.reads.push(Cut { frontier, from });
            }
        }
        Frontier::laid(self.lay, &mut merged.noted, &merged.reads)
    }

    /// Unwind the gatherings opened past `depth`: a refused quote's rules closed nothing.
    fn unwind(&mut self, depth: usize) {
        let mut scopes = self.scopes.replace(BumpVec::new_in(self.scratch));
        while self.open.len() > depth {
            let tag = self.open.pop().expect("a gathering is open");
            scopes.pop();
            self.units[tag].phase = Phase::Unwound;
        }
        self.scopes.set(scopes);
    }

    /// The record of the unit `tag` of the owning body at `level`, once it has ended: the body's
    /// own facts the unit fixed, beside what the unit kept as it ran.
    fn record(&mut self, level: ChainLevel, tag: RanUnit) -> &'o UnitFacts<'o> {
        let lay = self.lay;
        let own = self.typed(level, tag);
        let state = &mut self.units[tag];
        let mut typed = BumpVec::with_capacity_in(state.typed.len() + 1, self.scratch);
        typed.push((self.chain[level].shape.segment(), own));
        typed.extend(state.typed.iter().copied());
        let facts = UnitFacts {
            typed: Keyed::sorted(lay, &mut typed),
            born: Keyed::sorted(lay, &mut state.born),
            paths: Keyed::sorted(lay, &mut state.paths),
            named_variables: collect(lay, state.named_variables.iter().copied()),
            seeds: Keyed::sorted(lay, &mut state.seeds),
            questions: Keyed::sorted(lay, &mut state.questions),
            posed: self.posed(lay),
        };
        resident(lay, facts)
    }

    /// The facts of the shape at `level` the unit `tag` fixed, laid down, from where it wrote them.
    /// The writes sort by kind, then by key, so each table keyed as its writes are comes out
    /// sorted.
    fn typed(&mut self, level: ChainLevel, tag: RanUnit) -> Typed<'o> {
        let (lay, scratch) = (self.lay, self.scratch);
        let unit = &mut self.units[tag];
        let mut wrote = std::mem::replace(&mut unit.wrote, BumpVec::new_in(scratch));
        wrote.sort_unstable();
        wrote.dedup();
        let (exits, closed, folded) = (unit.exits, unit.closed, unit.folded);
        let at = &self.chain[level];
        let units = &self.units;
        let ours = |held: RanUnit| held == tag || units[held].owner == Some(tag);
        let lists = at.shape.candidate_lists();
        let mut declared = BumpVec::new_in(scratch);
        let mut registered = BumpVec::new_in(scratch);
        let mut binders = BumpVec::new_in(scratch);
        let mut statements = BumpVec::new_in(scratch);
        let mut uses = BumpVec::new_in(scratch);
        let mut parts = BumpVec::new_in(scratch);
        let mut expressions = BumpVec::new_in(scratch);
        let mut selections = BumpVec::new_in(scratch);
        let mut traced = BumpVec::new_in(scratch);
        let mut settled = BumpVec::new_in(scratch);
        let mut minting = BumpVec::new_in(scratch);
        let mut instances = BumpVec::new_in(scratch);
        let mut named = BumpVec::new_in(scratch);
        let mut routes = BumpVec::new_in(scratch);
        let mut arms = BumpVec::new_in(scratch);
        let mut retypes = BumpVec::new_in(scratch);
        let mut trees = BumpVec::new_in(scratch);
        let mut picks = BumpVec::new_in(scratch);
        let mut givers = BumpVec::new_in(scratch);
        for wrote in wrote.iter().copied() {
            match wrote {
                Wrote::Declared(slot) => {
                    if let Some((typed, held)) = at.declared[slot.index()]
                        && ours(held)
                    {
                        declared.push((slot, typed));
                    }
                }
                Wrote::Registered(slot) => {
                    if let Some((typed, held)) = at.registered[slot.index()]
                        && ours(held)
                    {
                        registered.push((slot, typed));
                    }
                }
                Wrote::Binder(slot) => {
                    if let (typed, Some(held)) = at.binders[slot.index()]
                        && ours(held)
                    {
                        binders.push((slot, typed));
                    }
                }
                Wrote::Statement(index) => {
                    if let Some((typed, held)) = at.statements[index]
                        && ours(held)
                    {
                        statements.push((index as u32, typed));
                    }
                }
                Wrote::Use(index) => {
                    if let (fixed, Some(held)) = at.uses[index]
                        && ours(held)
                        && !fixed.is_unfixed()
                    {
                        uses.push((lists[index].0, fixed));
                    }
                }
                Wrote::Part(site) => {
                    if let Some((typed, held)) = at.parts.get(&site)
                        && ours(*held)
                    {
                        parts.push((site, *typed));
                    }
                }
                Wrote::Expression(site) => {
                    if let Some((typed, held)) = at.expressions.get(&site)
                        && ours(*held)
                    {
                        expressions.push((site, *typed));
                    }
                }
                Wrote::Selection(site) => {
                    if let Some((points, held)) = at.selections.get(&site)
                        && ours(*held)
                    {
                        selections.push((site, *points));
                    }
                }
                Wrote::Traced(site) => {
                    if let Some((call, held)) = at.traced.get(&site)
                        && ours(*held)
                    {
                        traced.push((site, *call));
                    }
                }
                Wrote::Settled(index) => {
                    let (site, held) = at.settled[index];
                    if ours(held) {
                        settled.push(site);
                    }
                }
                Wrote::Minting(index) => {
                    let (site, held) = at.minting[index];
                    if ours(held) {
                        minting.push(site);
                    }
                }
                Wrote::Instance(index) => {
                    let (site, read, held) = at.instances[index];
                    if ours(held) {
                        instances.push((site, read));
                    }
                }
                Wrote::Named(index) => {
                    let (site, read, held) = at.named[index];
                    if ours(held) {
                        named.push((site, read));
                    }
                }
                Wrote::Route(index) => {
                    let (site, route, held) = at.routes[index];
                    if ours(held) {
                        routes.push((site, route));
                    }
                }
                Wrote::Arms(index) => {
                    let (site, fixed, held) = at.arms[index];
                    if ours(held) {
                        arms.push((site, fixed));
                    }
                }
                Wrote::Retype(index) => {
                    let (site, retype, held) = at.retypes[index];
                    if ours(held) {
                        retypes.push((site, retype));
                    }
                }
                Wrote::Tree(index) => {
                    let (site, tree, held) = at.trees[index];
                    if ours(held) {
                        trees.push((site, tree));
                    }
                }
                Wrote::Picks(index) => {
                    let (site, picked, held) = at.picks[index];
                    if ours(held) {
                        picks.push((site, picked));
                    }
                }
                Wrote::Giver(index) => {
                    let (address, giver, held) = at.givers[index];
                    if ours(held) {
                        givers.push((address, giver));
                    }
                }
            }
        }
        let sites = |sites: &mut BumpVec<'_, Site>| {
            sites.sort_unstable();
            sites.dedup();
            Keyed::from_sorted(collect(lay, sites.iter().copied()))
        };
        let (settled, minting) = (sites(&mut settled), sites(&mut minting));
        newest(&mut givers);
        newest(&mut instances);
        newest(&mut named);
        newest(&mut routes);
        newest(&mut arms);
        newest(&mut retypes);
        newest(&mut trees);
        newest(&mut picks);
        Typed {
            declared: keyed(lay, &declared),
            registered: keyed(lay, &registered),
            expressions: keyed(lay, &expressions),
            parts: keyed(lay, &parts),
            statements: keyed(lay, &statements),
            binders: keyed(lay, &binders),
            settled,
            instances: Keyed::sorted(lay, &mut instances),
            uses: Keyed::sorted(lay, &mut uses),
            selections: keyed(lay, &selections),
            traced: keyed(lay, &traced),
            by_name: Keyed::sorted(lay, &mut named),
            routes: Keyed::sorted(lay, &mut routes),
            arms: Keyed::sorted(lay, &mut arms),
            retypes: Keyed::sorted(lay, &mut retypes),
            trees: Keyed::sorted(lay, &mut trees),
            picks: Keyed::sorted(lay, &mut picks),
            givers: Keyed::sorted(lay, &mut givers),
            minting,
            signature: at.signature,
            exits,
            closed,
            folded,
        }
    }

    /// Note that `holder` of `segment` holds `tree`, a module of each of `identities`, as the unit
    /// `tag` fixed it.
    fn hold(
        &mut self,
        segment: Segment,
        holder: Holder,
        tree: Tree<'o>,
        identities: &'o [Identity],
        tag: RanUnit,
    ) {
        self.fixings += 1;
        self.holding
            .insert((segment, holder), (tree, tag, identities));
        for identity in identities {
            let index = self.held.len() as u32;
            let before = self.holders.insert((segment, *identity), index);
            self.held.push((holder, before));
        }
    }

    /// Note that the view the `:|` at `site` of `segment` builds in place holds a module of its
    /// own tree `tree`, as the unit `tag` fixed it.
    fn hold_view(&mut self, segment: Segment, site: Site, tree: &'o Tree<'o>, tag: RanUnit) {
        let identity = tree.identity();
        if identity == Identity::Unnamed {
            return;
        }
        let identities = std::slice::from_ref(resident(self.lay, identity));
        self.hold(segment, Holder::Site(site), *tree, identities, tag);
    }

    /// The identity of each module `tree`, a module binder's content tree, holds: its own, then
    /// each one a value member of a module body it holds holds, as the body's units recorded the
    /// member's content tree, and each one a module member of a module retyped to a signature
    /// holds, as a read through the header at `site` reads it ([`Self::retyped_members`]). Read
    /// raw: a member's tree is the body's text over the captures `tree`'s identity keys, so it is
    /// fixed wherever `tree` is, and the body ran before its binder was bound; a reader naming the
    /// chain gathers what it reads.
    fn held_identities(&mut self, tree: Tree<'o>, site: Site) -> &'o [Identity] {
        let mut held = BumpVec::new_in(self.scratch);
        let mut bodies = BumpVec::new_in(self.scratch);
        let mut carried = BumpVec::new_in(self.scratch);
        let mut pending = BumpVec::new_in(self.scratch);
        pending.push(tree);
        while let Some(tree) = pending.pop() {
            let identity = tree.identity();
            if identity == Identity::Unnamed || held.contains(&identity) {
                continue;
            }
            held.push(identity);
            let body = match tree {
                Tree::Body { body, .. } => body,
                // A signature repeating along a chain of headers holds nothing more.
                Tree::Retyped { carried: by, .. } if !carried.contains(&by) => {
                    carried.push(by);
                    let members = self.retyped_members(tree, site);
                    pending.extend(members.iter().map(|(_, member)| *member));
                    continue;
                }
                _ => continue,
            };
            // A body holding itself through a member holds nothing more.
            if bodies.contains(&body) {
                continue;
            }
            bodies.push(body);
            let shape = self.shape_at(body);
            for slot in (0..shape.slots()).map(|at| Slot(at as u32)) {
                if !matches!(shape.slot_name(slot), BinderSymbol::Value(_)) {
                    continue;
                }
                let unit = self.shapes.slot_unit(body, slot);
                let member = (self.store.fact(unit))
                    .and_then(|(facts, _)| facts.typed.get(body))
                    .and_then(|(_, typed)| typed.givers.get(Address::Slot(slot)))
                    .and_then(|(_, giver)| giver.tree());
                pending.extend(member);
            }
        }
        held.sort_unstable();
        collect(self.lay, held.iter().copied())
    }

    /// Each module value member of `tree`, a module retyped to a signature, beside its label: read
    /// through the header at `site` as a member read reads it, at the type the carried signature
    /// declares, and kept by `tree`'s identity. None for any other tree.
    fn retyped_members(&mut self, tree: Tree<'o>, site: Site) -> &'o [(ValueSymbol, Tree<'o>)] {
        let Tree::Retyped { carried, .. } = tree else {
            return &[];
        };
        let identity = tree.identity();
        if let Some(members) = self.retyped_members.get(&identity) {
            return members;
        }
        let types = self.types;
        let signature = match judge::node_unless_variable(types, carried) {
            Some(TypeNode::Signature { .. }) => judge::static_of(types, carried),
            Some(TypeNode::SignatureApply { signature, .. }) => Some(signature),
            _ => None,
        };
        let schema = signature.and_then(|signature| crate::elaborate::schema_of(signature, types));
        let mut members = BumpVec::new_in(self.scratch);
        for (label, declared) in schema.iter().flat_map(|schema| schema.value_slots.iter()) {
            let module = declared.as_type().is_some_and(|declared| {
                matches!(
                    judge::node_unless_variable(types, declared),
                    Some(
                        TypeNode::Signature { .. }
                            | TypeNode::SignatureApply { .. }
                            | TypeNode::SignatureMeet { .. }
                    )
                )
            });
            if module && let Ok(Some(member)) = self.applying().read_member(tree, *label, site) {
                members.push((*label, member));
            }
        }
        let members: &'o [_] = collect(self.lay, members.iter().copied());
        self.retyped_members.insert(identity, members);
        members
    }

    /// Each holder in `segment` holding a module of `identity`'s tree, binders in slot order then
    /// views in site order, beside its tree and the newest unit that fixed it.
    fn holding_at(
        &self,
        segment: Segment,
        identity: Identity,
    ) -> BumpVec<'p, (Holder, RanUnit, Tree<'o>)> {
        let mut holders = BumpVec::new_in(self.scratch);
        let mut at = self.holders.get(&(segment, identity)).copied();
        while let Some(index) = at {
            let (holder, before) = self.held[index as usize];
            holders.push(holder);
            at = before;
        }
        holders.sort_unstable();
        holders.dedup();
        let mut found = BumpVec::with_capacity_in(holders.len(), self.scratch);
        for holder in holders {
            let (tree, tag, identities) = self.holding[&(segment, holder)];
            // A binder bound again since holds what its newest content holds.
            if identities.contains(&identity) {
                found.push((holder, tag, tree));
            }
        }
        found
    }

    /// The unit running, whose record keeps what the walk fixes now: none while an unfilled
    /// typing fixes nothing.
    fn fixing(&mut self) -> Option<&mut UnitState<'p, 'o>> {
        if self.unfilled {
            return None;
        }
        let tag = self.owner_of(*self.open.last()?);
        Some(&mut self.units[tag])
    }

    /// The unit whose record keeps what `tag` fixes: its entry unit for a seed, else itself.
    fn owner_of(&self, tag: RanUnit) -> RanUnit {
        self.units[tag].owner.unwrap_or(tag)
    }

    /// Mark the shape at `level` with a porous exit: a porous value leaves it.
    fn exit(&mut self, level: ChainLevel) {
        self.chain[level].exits = true;
        if let Some(unit) = self.fixing() {
            unit.exits = true;
        }
    }

    /// The entry of the owning body or inline body at `level`: each slot it binds before any
    /// statement runs seeded — a parameter, its own `FOR ALL` names, its `:Type` parameters, a
    /// block's surfaced names — a `USING … SCOPE` body's surfaced names at the member reads they
    /// name of the module its operand is typed, and an arm's `it` at the interval its `MATCH` typed
    /// it at, as `entering` says.
    fn entry(&mut self, level: ChainLevel, entering: Entering) -> Result<(), ShapeError<'o>> {
        let shape = self.chain[level].shape;
        self.settle_captures(level);
        for slot in shape.holds(UnitIndex::ENTRY).slots.iter().copied() {
            if self.unfilled {
                self.seed_entry_slot(level, slot, entering)?;
                continue;
            }
            // Each binder is seeded in a gathering of its own, which a read of it gathers alone.
            let entry = *self.open.last().expect("the entry unit runs");
            let id = self.units[entry].id;
            let seed = self.open_unit(id, true);
            self.units[seed].owner = Some(entry);
            self.seed_entry_slot(level, slot, entering)?;
            let posed = self.take_posed();
            let frontier = self.end(seed);
            self.repose(posed);
            // The paths the seed resolved rest in the entry unit's record, which lays its seeds.
            let paths =
                std::mem::replace(&mut self.units[seed].paths, BumpVec::new_in(self.scratch));
            self.units[entry].paths.extend(paths);
            self.units[entry].seeds.push((slot, frontier));
            self.gather(seed);
        }
        Ok(())
    }

    /// Seed the binder at `slot`, one of the entry unit's of the shape at `level`.
    fn seed_entry_slot(
        &mut self,
        level: ChainLevel,
        slot: Slot,
        entering: Entering,
    ) -> Result<(), ShapeError<'o>> {
        let shape = self.chain[level].shape;
        // A surfaced name reads the module's static type, which its `USING` read, and an arm's
        // `it` the interval its `MATCH` typed it at.
        let entered = match shape.position_of(slot) == Position::PARAMETER {
            true => entering,
            false => Entering::Plain,
        };
        if let Entering::Surfaced(_, tag, _) | Entering::Arm(_, tag) = entered {
            self.gather(tag);
        }
        // A block's surfaced key is a registration bound at its entry.
        if let Some(registration) = shape.registration(slot) {
            self.register(level, registration)?;
        }
        self.seed_slot(level, slot, entered)
    }

    /// Seed the binder at `slot` of the shape at `level` before its unit types anything: a
    /// parameter the run retypes by its fit at the paths through it
    /// ([`at_its_paths`](Self::at_its_paths)), once it holds its seed for them to read.
    fn seed_slot(
        &mut self,
        level: ChainLevel,
        slot: Slot,
        entering: Entering,
    ) -> Result<(), ShapeError<'o>> {
        let seeded = self.seeded(level, slot, entering);
        self.set_binder(level, slot, seeded);
        let mut own = seeded;
        if let (Bound::Type(typed), Some(declared)) =
            (seeded, self.retyped_parameter(level, slot, entering))
        {
            let binder = Binder::at_slot(self.chain[level].shape.segment(), slot);
            let pinned = self.at_its_paths(level, Root::Binder(binder), &[], declared, typed)?;
            // A `:Module` parameter is exactly the type its argument carries, which no other node
            // spells: the name a binding of it gives that type.
            let pinned = match (self.chain[level].shape.slot_name(slot), declared) {
                (BinderSymbol::Value(name), declared)
                    if judge::spelled_point(pinned).is_none()
                        && declared == Parametric::from(KType::EMPTY_SIGNATURE) =>
                {
                    let binder = self.unknown_at(level, slot);
                    Interval::point(
                        self.carried(binder, Carrier::Binder(name), under(declared))
                            .ty(),
                    )
                }
                _ => pinned,
            };
            if pinned != typed {
                own = Bound::Type(pinned);
                self.set_binder(level, slot, own);
            }
        }
        // The seed a binding of the binder writes into: pinned at its paths where it is.
        let shape = self.chain[level].shape;
        if !self.unfilled
            && shape.position_of(slot) == Position::PARAMETER
            && let Bound::Type(typed) = own
        {
            self.settle_binder(level, Address::Slot(slot), typed, None, BoundBy::Parameter);
        }
        Ok(())
    }

    /// The type the run retypes the parameter at `slot` of the shape at `level` to: a callable's
    /// declared type for its argument, and the upper end of an arm's `it` under a type or label
    /// guard, its scrutinee retyped to the guard. `None` for any other binder, and for one a
    /// binding or a surfacing seeds ([`seeded`](Self::seeded)).
    fn retyped_parameter(
        &self,
        level: ChainLevel,
        slot: Slot,
        entering: Entering,
    ) -> Option<Parametric> {
        let shape = self.chain[level].shape;
        let name = shape.slot_name(slot);
        if shape.position_of(slot) != Position::PARAMETER
            || !matches!(name, BinderSymbol::Value(_))
            || shape.registration(slot).is_some()
        {
            return None;
        }
        let guard = shape.arm().map(|arm| arm.guard);
        match entering {
            Entering::Plain if shape.kind() == ShapeKind::Callable => {
                self.in_body(level, Part::Parameter(name.symbol()))
            }
            Entering::Arm(it, _) if matches!(guard, Some(Guard::Type(_) | Guard::Label(_))) => {
                Some(it.upper)
            }
            _ => None,
        }
    }

    /// Run the unit `index` of the shape at `level`, doing `work`, in its five steps: the paths
    /// its statements spell, its declarations, its type expressions and registrations and the
    /// callables it births, its value statics, and its binder facts beside them. `nests` is its
    /// statements and what they nest.
    fn steps(
        &mut self,
        level: ChainLevel,
        index: UnitIndex,
        work: UnitWork,
        nests: UnitStatements<'p, 'graph>,
    ) -> Result<(), ShapeError<'o>> {
        let shape = self.chain[level].shape;
        let holds = shape.holds(index);
        for slot in holds.slots.iter().copied() {
            if !self.component_types(shape, slot) && shape.declarations(slot).is_none() {
                self.seed_slot(level, slot, Entering::Plain)?;
            }
        }
        // 1. Each path its statements spell, before anything reads it.
        for at in holds.spelled.iter() {
            self.resolve_spelled(level, *at as usize)?;
        }
        // 2. A component of type binders, declared.
        if let UnitWork::Component(component) = work {
            let component = &shape.components()[component.index()];
            if shape.declarations(component.members[0]).is_some() {
                self.declare(level, component)?;
                for member in component.members {
                    self.seed_slot(level, *member, Entering::Plain)?;
                }
            }
        }
        // 3. Each type expression, in program order, then the guards; each registration it binds;
        //    each callable it births.
        self.type_expressions(level, holds.expressions)?;
        for slot in holds.slots.iter().copied() {
            if let Some(registration) = shape.registration(slot) {
                self.register(level, registration)?;
                self.seed_slot(level, slot, Entering::Plain)?;
            }
        }
        for nested in nests.callables {
            self.birth(level, nested)?;
        }
        // 4 and 5. Each quote's code it births, walked first so an `EVAL` reads it typed; then its
        //    value statics, each binder's fact beside them.
        for nested in nests.codes {
            self.body(Some(level), nested)?;
            // The unit stands for its code's typing: reading the code's closing record gathers its
            // frontier into the unit's.
            let _ = self.closed(nested.segment());
        }
        match work {
            UnitWork::Statement(index) => {
                let index = index as usize;
                self.chain[level].statement = index;
                let wanted = self.tail(level, index);
                let typed = self.node(level, &shape.body()[index], wanted)?;
                self.set_statement(level, index, typed);
            }
            UnitWork::Component(index) => self.component(level, index.index())?,
        }
        // A block its value statics did not reach — a block a builtin's rule reads no further than
        // its value — is typed on its own, inside the unit.
        for nested in nests.blocks {
            if !self.walked.contains(&nested.segment()) {
                self.block(level, nested, Entering::Plain)?;
            }
        }
        // A statement no rule typed is at most `Any`.
        for index in nests.statements {
            if self.chain[level].statements[*index].is_none() {
                self.set_statement(level, *index, unknown());
            }
        }
        if !self.unfilled {
            self.contents(level, index)?;
        }
        Ok(())
    }

    /// 5. Each module binder the unit `index` of the shape at `level` binds: its content tree, which
    ///    a binding of it is read against; and each value binder of a `MODULE` or `GROUP` body
    ///    holding a record value or a variant the load closes.
    fn contents(&mut self, level: ChainLevel, index: UnitIndex) -> Result<(), ShapeError<'o>> {
        let shape = self.chain[level].shape;
        for slot in shape.holds(index).slots.iter().copied() {
            if shape.position_of(slot) == Position::PARAMETER {
                continue;
            }
            if (self.module_unknown(level, slot, self.binder_fact(level, slot))).is_none() {
                self.built_content(level, slot)?;
                continue;
            }
            let site = match (shape.rhs(slot), shape.birth_site(slot)) {
                (Some(rhs), _) => self.site(level, rhs),
                (None, Some(born)) => born,
                (None, None) => continue,
            };
            let tree = self.slot_tree(trees::Scope::Chain(level), slot, site)?;
            let Bound::Type(typed) = self.binder_fact(level, slot) else {
                continue;
            };
            self.settle_binder(
                level,
                Address::Slot(slot),
                typed,
                Some((tree, site)),
                BoundBy::Statement,
            );
        }
        Ok(())
    }

    /// Record the content of the value binder at `slot` of the shape at `level` where it is a record
    /// value or a variant the load closes, of a `MODULE` or `GROUP` body: a member read through the
    /// body reads it off the load's records. No reader reads the top level's so, and a chain of
    /// values each built over the last would cost its unit records' type visits the square of its
    /// length.
    fn built_content(&mut self, level: ChainLevel, slot: Slot) -> Result<(), ShapeError<'o>> {
        let shape = self.chain[level].shape;
        if shape.kind() != ShapeKind::Module
            || !matches!(shape.slot_name(slot), BinderSymbol::Value(_))
        {
            return Ok(());
        }
        let Some(rhs) = shape.rhs(slot) else {
            return Ok(());
        };
        let builds = match of_part(shape, rhs) {
            Form::Leaf(ExpressionPart::RecordLiteral(_)) => true,
            Form::Apply(node) => (node.parts.first())
                .is_some_and(|head| self.head_handle(level, &head.value).is_some()),
            _ => false,
        };
        if !builds {
            return Ok(());
        }
        let site = self.site(level, rhs);
        let tree = self.slot_tree(trees::Scope::Chain(level), slot, site)?;
        if let Bound::Type(typed) = self.binder_fact(level, slot) {
            let content = Some((tree, site));
            self.settle_binder(
                level,
                Address::Slot(slot),
                typed,
                content,
                BoundBy::Statement,
            );
        }
        Ok(())
    }

    /// Type the inline body `nested` — an arm, a block, a `USING … SCOPE` body, a `MODULE` or
    /// `GROUP` body, entered as `entering` says — inside the unit running it, nested in the shape at
    /// `level`: its entry and its units, each in a record of its own, each callable a unit births
    /// walked right after it. The running unit reads each of their frontiers, cut at it, so it
    /// waits on whatever one of them waits on outside `nested`, and keeps the body's signature.
    /// What `finish` makes of it.
    fn inline<T>(
        &mut self,
        level: ChainLevel,
        nested: &'graph BodyShape<'graph>,
        entering: Entering,
        finish: impl FnOnce(&mut Self, ChainLevel) -> Result<T, ShapeError<'o>>,
    ) -> Result<(T, Level<'p, 'o, 'graph>), ShapeError<'o>> {
        self.push(nested, false);
        let at = level.inner();
        let finished = match self.units_of(at, entering) {
            Ok(()) => finish(self, at),
            Err(error) => Err(error),
        };
        if finished.is_ok() && !self.unfilled {
            let units =
                (nested.units().iter().enumerate()).map(|(index, _)| UnitIndex::of_run(index));
            for unit in [UnitIndex::ENTRY].into_iter().chain(units) {
                let id = UnitId {
                    segment: nested.segment(),
                    unit,
                };
                if let Some(tag) = self.started.get(&id) {
                    self.gather(*tag);
                }
            }
            if let Some(signature) = self.chain[at].signature {
                self.keep_signature(nested.segment(), signature);
            }
        }
        let popped = self.chain.pop().expect("the body was pushed");
        self.leave(nested);
        self.walked.insert(nested.segment());
        finished.map(|finished| (finished, popped))
    }

    /// Type the block `nested` — an arm, or a `USING … SCOPE` body, entered as `entering` says —
    /// nested in the shape at `level`, folding its class in: its last statement's static type.
    fn block(
        &mut self,
        level: ChainLevel,
        nested: &'graph BodyShape<'graph>,
        entering: Entering,
    ) -> Result<Option<Interval>, ShapeError<'o>> {
        let last = |pass: &mut Self, at: ChainLevel| Ok(pass.last_statement(at));
        let (last, popped) = self.inline(level, nested, entering, last)?;
        self.fold(level, &popped);
        Ok(last.map(|last| self.leaving(nested, last)))
    }

    /// `typed`, a static type read in the body `nested`, as it leaves the body: each name the body
    /// binds — a type name its `USING … SCOPE` surfaces, the type a module binder of it carries —
    /// read through its ends, below at the lower end and above at the upper, as is each derived
    /// name over one. No question outside the body can read a name no binding there writes.
    fn leaving(&self, nested: &BodyShape<'_>, typed: Interval) -> Interval {
        let (types, scratch) = (self.types, self.scratch);
        let mut own = BumpVec::new_in(scratch);
        own.extend(
            (0..nested.slots() as u32).filter_map(|slot| {
                (self.shapes).level(nested.segment(), Address::Slot(Slot(slot)))
            }),
        );
        let segment = nested.segment();
        let mut leaves = |variable| self.reads_own(variable, segment, &own);
        Interval {
            lower: judge::read_outside(types, scratch, typed.lower, Side::Below, &mut leaves),
            upper: judge::read_outside(types, scratch, typed.upper, Side::Above, &mut leaves),
        }
    }

    /// Whether `variable` reads a name the body `segment` binds: a lexical variable at one of
    /// `levels`, its own, or the type a module binder of it carries; or a derived name whose term,
    /// through the derived names it reads in turn, names one.
    fn reads_own(&self, variable: Variable, segment: Segment, levels: &[LexicalLevel]) -> bool {
        let (types, scratch) = (self.types, self.scratch);
        let (mut pending, mut seen) = (BumpVec::new_in(scratch), BumpVec::new_in(scratch));
        pending.push(variable);
        while let Some(variable) = pending.pop() {
            match variable {
                Variable::Lexical { level, .. }
                    if levels.contains(&LexicalLevel::of_node(level)) =>
                {
                    return true;
                }
                Variable::Derived { term, .. } if !seen.contains(&term) => {
                    seen.push(term);
                    if let Some(name) = self.store.derived_name(term) {
                        if let crate::scope::DerivedTerm::Carried(carried) = name.term
                            && carried.binder().segment == segment
                        {
                            return true;
                        }
                        name.term.each_type(&mut |ty| {
                            pending
                                .extend(judge::free_variables(types, scratch, ty).iter().copied());
                        });
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Keep `signature`, the exact signature of the `MODULE` or `GROUP` body `segment` just typed,
    /// in the unit running it: the newest typing of a body the unit types twice stands.
    fn keep_signature(&mut self, segment: Segment, signature: BodySignature) {
        let tag = self.innermost();
        let held = &mut self.units[tag].typed;
        held.retain(|(each, _)| *each != segment);
        held.push((
            segment,
            Typed {
                signature: Some(signature),
                ..Typed::EMPTY
            },
        ));
    }

    /// The tag of the innermost unit running.
    fn innermost(&self) -> RanUnit {
        *self.open.last().expect("a unit is running")
    }

    /// The static type of a `MODULE` or `GROUP` binder whose body is `body`, nested in the shape at
    /// `level`. The body runs inline before its binder is tied, so it is typed here. Exactly the
    /// signature the run ties ([`module_signature`](crate::elaborate::module_signature)) where the
    /// load knows every member exactly — each value binder at a closed point or a closed scheme,
    /// or annotated at a closed union, which it is born at, each type binder and each registration
    /// closed — and exactly the type the binder carries otherwise ([`signed`](Self::signed)).
    fn module(
        &mut self,
        level: ChainLevel,
        body: &'graph BodyShape<'graph>,
    ) -> Result<Interval, ShapeError<'o>> {
        // The binder birthing `body`: the type it carries is the type where a member is inexact.
        let shape = self.chain[level].shape;
        let binder =
            (shape.birthing(body.segment())).and_then(|slot| match shape.slot_name(slot) {
                BinderSymbol::Value(name) => Some((self.unknown_at(level, slot), name)),
                _ => None,
            });
        let signed = |pass: &mut Self, at: ChainLevel| {
            if let Some((segment, error)) = pass.unlisted
                && segment == body.segment()
            {
                pass.unlisted = None;
                return Err(error);
            }
            let (typed, signature) = pass.signed(at, body, binder)?;
            if let Some(signature) = signature
                && !pass.unfilled
            {
                pass.chain[at].signature = Some(signature);
            }
            Ok(typed)
        };
        let (typed, popped) = self.inline(level, body, Entering::Plain, signed)?;
        self.fold(level, &popped);
        let mints = !popped.minting.is_empty() || popped.minted_within;
        self.module_mints.insert(ShapeAddress::of(body), mints);
        Ok(typed)
    }

    /// The signature of the `MODULE` or `GROUP` body at `level`, written over names, beside its
    /// static type: the point at it where each value member is one type or born at its annotation
    /// ([`member_born_at`](Self::member_born_at)), else, on whether each inexact member's ends are
    /// one, that point or the type `binder`, the body's binder, carries: one decided name, which
    /// is also the signature kept. The type `binder` carries alone where a member is unknown before
    /// the run; at most the empty signature for a body no value binder births.
    fn signed(
        &mut self,
        level: ChainLevel,
        body: &'graph BodyShape<'graph>,
        binder: Option<(Unknown, crate::symbols::ValueSymbol)>,
    ) -> Result<(Interval, Option<BodySignature>), ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let kept =
            |kept: Parametric| Some(BodySignature::of(kept, |ty| judge::static_of(types, ty)));
        let carried = |pass: &mut Self| {
            binder.map(|(binder, name)| {
                pass.carried(
                    binder,
                    Carrier::Binder(name),
                    under(KType::EMPTY_SIGNATURE.into()),
                )
                .ty()
            })
        };
        let unknown = |pass: &mut Self| {
            let typed = match carried(pass) {
                Some(carried) => Interval::point(carried),
                None => under(KType::EMPTY_SIGNATURE.into()),
            };
            Ok((typed, None))
        };
        let mut members = BumpVec::with_capacity_in(body.slots(), scratch);
        let mut keyworded = BumpVec::new_in(scratch);
        let mut inexact = BumpVec::new_in(scratch);
        for index in 0..body.slots() {
            let slot = Slot(index as u32);
            let (bound, _) = self.chain[level].binders[index];
            let member = match body.slot_name(slot) {
                BinderSymbol::Value(_) => match bound {
                    // A member annotated at a closed union is born at it, whatever it carries.
                    Bound::Type(_) if let Some(union) = self.member_born_at(level, body, slot) => {
                        DeclaredType::Type(union.into())
                    }
                    Bound::Type(typed) => {
                        // A member typed over a name the body binds is read through its ends;
                        // not spelled as one type, it asks whether they are the same.
                        let typed = self.leaving(body, typed);
                        if judge::spelled_point(typed).is_none() {
                            inexact.push(Question::Same {
                                a: typed.lower.into(),
                                b: typed.upper.into(),
                            });
                        }
                        DeclaredType::Type(typed.upper)
                    }
                    // A member's scheme, closed or written over names. One beside bounds over
                    // names is no lattice node: a signature's schemes bound closed types.
                    Bound::Scheme(_, rebounds) if !rebounds.is_empty() => return unknown(self),
                    Bound::Scheme(scheme, _) => {
                        if !self.signs_scheme(level, slot) {
                            return unknown(self);
                        }
                        DeclaredType::Scheme(scheme)
                    }
                },
                BinderSymbol::Type(_) => match self.declared_cell(body, slot) {
                    Static::Closed(held) => DeclaredType::Type(held.into()),
                    Static::Rigid { value, .. } => DeclaredType::Type(value),
                    Static::Unknown => return unknown(self),
                },
                BinderSymbol::Registration(_) => {
                    match self.resolved_registered(self.registered_cell(body, slot)) {
                        Static::Closed(registered) => keyworded.push(registered.shape.into()),
                        Static::Rigid { value, .. } => keyworded.push(value.shape),
                        Static::Unknown => return unknown(self),
                    }
                    continue;
                }
                BinderSymbol::Key(_) => unreachable!("no binder declares a key"),
            };
            members.push((slot, member));
        }
        let (signed, operands) = module_signing(body, members, keyworded, scratch);
        let Ok(signature) = judge::signature(self, types, scratch, &signed, operands);
        let lower = judge::when_all(
            self,
            types,
            scratch,
            &inexact,
            &mut || signature,
            KType::NEVER.into(),
        );
        let upper = judge::when_all(
            self,
            types,
            scratch,
            &inexact,
            &mut || signature,
            KType::EMPTY_SIGNATURE.into(),
        );
        // The signature every run ties is the lower end: the signature where every member is
        // exact, `Never` where one is not, so it is laid at load and under every binding alike.
        if !inexact.is_empty()
            && let Some(carried) = carried(self)
        {
            let typed = judge::when_all(self, types, scratch, &inexact, &mut || signature, carried);
            return Ok((Interval::point(typed), kept(typed)));
        }
        Ok((Interval { lower, upper }, kept(lower)))
    }

    /// The closed union the value member at `slot` of the module body `body`, at `level`, is born
    /// at: its `LET`'s annotation, where the load closed it and [`born_at_annotation`] holds, as
    /// the run's self-signature reads it. An annotation over names is left to the member's static
    /// type.
    fn member_born_at(
        &self,
        level: ChainLevel,
        body: &'graph BodyShape<'graph>,
        slot: Slot,
    ) -> Option<KType> {
        let annotation = body.annotation(slot)?;
        let typed = self.type_cell(body, self.site(level, annotation));
        match self.resolved_type(typed) {
            Static::Closed(closed) if born_at_annotation(self.types, closed) => Some(closed),
            _ => None,
        }
    }

    /// Whether the member at `slot` of the module body at `level`, holding a scheme, is signed at
    /// it: the callable it births is typed by the load, or it aliases one that is — a name followed
    /// through each alias to the binder birthing the callable, or a member read of a module whose
    /// static type the load already signed.
    fn signs_scheme(&self, level: ChainLevel, slot: Slot) -> bool {
        let (mut level, mut slot) = (level, slot);
        // An alias names an earlier binder, so the chain ends within the binders it passes.
        for _ in 0..=self.chain.iter().len() + self.chain[level].shape.slots() {
            let shape = self.chain[level].shape;
            if let Some(born) = shape.births(slot) {
                let typed = self.callable_cell(born);
                return !matches!(self.resolved_callable(typed), Static::Unknown);
            }
            let Some(rhs) = shape.rhs(slot) else {
                return false;
            };
            match of_part(shape, rhs) {
                Form::Name(name) => {
                    let Some((home, at)) = (shape.mention(shape.site(name)))
                        .and_then(|mention| self.landed_slot(level, mention.coordinate))
                    else {
                        return false;
                    };
                    (level, slot) = (home, at);
                }
                Form::Member { .. } => return true,
                _ => return false,
            }
        }
        false
    }

    /// Fold `inner`, a block or module body the shape at `level` runs, into it: its exits and
    /// its run's minting sites count toward the frame body enclosing it.
    fn fold(&mut self, level: ChainLevel, inner: &Level<'p, 'o, 'graph>) {
        let at = &mut self.chain[level];
        at.exits |= inner.exits;
        at.folded += inner.run_mints();
        at.minted_within |= inner.minted_within || !inner.minting.is_empty();
        // The unit running `inner` is the shape's own, which carries its class to the body.
        if let Some(unit) = self.fixing() {
            unit.exits |= inner.exits;
            unit.folded += inner.run_mints();
        }
    }

    /// The class of the shape at `level` where it is a frame body: porous where a porous value
    /// leaves it, and otherwise sealed, caching where it is a callable or a quote's code that
    /// mints at run. The program never caches: its bindings are read across its statements and
    /// nothing above it is parked.
    fn class(&self, level: ChainLevel) -> Option<BodyClass> {
        let at = &self.chain[level];
        let mints = at.run_mints();
        let cacheable = match at.shape.kind() {
            ShapeKind::Block | ShapeKind::Module => return None,
            ShapeKind::Program => false,
            ShapeKind::Callable | ShapeKind::Code => true,
        };
        Some(match at.exits {
            true => BodyClass::Porous { mints },
            false => BodyClass::Sealed {
                mints,
                caches: mints > 0 && cacheable,
            },
        })
    }

    /// A callable body's declared return, read off the function type its body runs at, where the
    /// load typed the callable.
    fn declared_return(&self, level: ChainLevel) -> Option<Parametric> {
        self.in_body(level, Part::Return)
    }

    /// Mark the shape at `level` porous where its return carries a porous value out: a callable
    /// whose last statement's value is porous and whose declared return — `Any` where the load did
    /// not type it — is too, and a quote's code whose last statement's value is porous, its
    /// `EVAL`'s declared return unknown to the shape. A body that never arrives returns nothing,
    /// and a value [holding nothing it minted](Self::returns_nothing_minted) carries nothing out.
    fn return_exits(&mut self, level: ChainLevel) -> Result<(), ShapeError<'o>> {
        let at = &self.chain[level];
        let Some(last) = self.last_statement(level) else {
            return Ok(());
        };
        let types = self.types;
        if judge::is(self, types, self.scratch, last.upper, KType::NEVER) {
            return Ok(());
        }
        let slot = match at.shape.kind() {
            ShapeKind::Callable => {
                (self.declared_return(level)).unwrap_or_else(|| KType::ANY.into())
            }
            ShapeKind::Code => KType::ANY.into(),
            ShapeKind::Program | ShapeKind::Module | ShapeKind::Block => return Ok(()),
        };
        if porous_site(types, last)
            && porous_slot(types, slot)
            && !self.returns_nothing_minted(level, last)?
        {
            self.exit(level);
        }
        Ok(())
    }

    /// Whether the last statement of the shape at `level`, of the static type `last`, returns a
    /// value [holding nothing](Self::holds_nothing_minted) the body minted. A binding statement
    /// returns what it binds: a `MODULE` or `GROUP` body's tree, or an unannotated `LET`'s
    /// right-hand side.
    fn returns_nothing_minted(
        &mut self,
        level: ChainLevel,
        last: Interval,
    ) -> Result<bool, ShapeError<'o>> {
        let shape = self.chain[level].shape;
        let node = shape
            .body()
            .last()
            .expect("a body returning a value has a statement");
        let Some(slot) = trees::last_binder(shape) else {
            let form = of_node(shape, node);
            return self.holds_nothing_minted(
                level,
                form,
                Written::Node(self.node_site(level, node)),
                last,
            );
        };
        if let Some(body) = shape.births(slot)
            && body.kind() == ShapeKind::Module
        {
            let scope = trees::Scope::Chain(level);
            let tree = self.slot_tree(scope, slot, self.node_site(level, node))?;
            return Ok(!self.reaches_minted(level, &tree));
        }
        match (shape.rhs(slot), shape.annotation(slot)) {
            (Some(rhs), None) => match self.typed_part(level, rhs) {
                Some(typed) => self.holds_nothing_minted_part(level, rhs, typed),
                None => Ok(false),
            },
            _ => Ok(false),
        }
    }

    /// The closing record of the owning body at `level`, its gathering left open for what reads
    /// the body once it leaves the chain: its return check and exits, its class, and a callable's
    /// summary. A module body's `OVER` check runs as its contract is folded. The questions its
    /// checks lay are the closing record's, since no unit record holds the closing's gathering.
    fn closing(&mut self, level: ChainLevel) -> Result<(Closing<'o>, RanUnit), ShapeError<'o>> {
        let shape = self.chain[level].shape;
        let tag = self.open_unit(
            UnitId {
                segment: shape.segment(),
                unit: UnitIndex::ENTRY,
            },
            true,
        );
        self.returns(level)?;
        self.return_exits(level)?;
        let summary = match shape.kind() {
            ShapeKind::Callable => self
                .summarize(level)?
                .map_or(Summary::Absent, Summary::Last),
            _ => Summary::Absent,
        };
        let closing = Closing {
            class: self.class(level),
            summary,
            ran: None,
            refusal: None,
            overlap: None,
            retypes: self.retypes(level),
            questions: Keyed::sorted(self.lay, &mut self.units[tag].questions),
        };
        Ok((closing, tag))
    }

    /// What a frame of the callable body at `level` re-stamps each argument and its value at, where
    /// the walk closes the declared type of each.
    fn retypes(&self, level: ChainLevel) -> Retypes<'o> {
        let (shape, types) = (self.chain[level].shape, self.types);
        if shape.kind() != ShapeKind::Callable {
            return Retypes::NONE;
        }
        let closed = |part| {
            let declared = self.in_body(level, part)?;
            judge::restamp(self, types, self.scratch, declared)
        };
        let mut parameters = BumpVec::new_in(self.scratch);
        parameters.extend((0..shape.slots() as u32).map(Slot).filter_map(|slot| {
            if shape.position_of(slot) != Position::PARAMETER {
                return None;
            }
            let BinderSymbol::Value(name) = shape.slot_name(slot) else {
                return None;
            };
            Some((name.symbol(), closed(Part::Parameter(name.symbol()))?))
        }));
        Retypes {
            parameters: collect(self.lay, parameters.iter().copied()),
            returns: closed(Part::Return),
        }
    }

    /// The quote's code `code`'s last statement's static type as a traced `EVAL` runs it: typed a
    /// second time, on the chain around it, with every unmarked hole empty. It fixes nothing, and
    /// a use it can never run refuses nothing: its `EVAL` faults.
    fn ran(&mut self, code: &'graph BodyShape<'graph>) -> Option<Interval> {
        let unfilled = std::mem::replace(&mut self.unfilled, true);
        let (depth, open) = (self.chain.depth(), self.open.len());
        self.push(code, true);
        let level = self.chain.innermost();
        self.open_paths(code);
        let walked = self.units_of(level, Entering::Plain);
        let last = self.last_statement(level);
        self.close_paths(code);
        self.unwind(open);
        self.chain.truncate(depth);
        self.leave(code);
        self.unfilled = unfilled;
        walked.ok().and(last)
    }

    /// Write the closing record `closing` of `segment`, beside the frontier its gathering read.
    fn write_closing(&mut self, segment: Segment, closing: Closing<'o>, frontier: Frontier<'o>) {
        self.store
            .write_close(segment, resident(self.lay, closing), frontier);
    }

    /// Drop each callable a refused quote's code entered and left unfinished, from `depth` of the
    /// demand stack up: a refusal inside one ended its walk, so none closes, and the code's
    /// refusal stands for them.
    fn abandon(&mut self, depth: usize) {
        let mut dropped = BumpVec::new_in(self.scratch);
        dropped.extend(self.demand.stack.drain(depth..));
        for member in dropped.iter() {
            if let Some(mark) = self.demand.marks.get_mut(member) {
                mark.on_stack = false;
            }
        }
        (self.demand.pending).retain(|(pending, _, _)| !dropped.contains(pending));
    }

    /// Enter the callable `segment` on the demand stack.
    fn enter(&mut self, segment: Segment) {
        let demand = &mut self.demand;
        demand.marks.insert(
            segment,
            Mark {
                index: demand.next,
                low: demand.next,
                on_stack: true,
                self_edge: false,
            },
        );
        demand.stack.push(segment);
        demand.next += 1;
    }

    /// Finish the callable `segment`, its closing computed: written at once where it heads its
    /// component, else kept until its component is finished. A component of more than one body,
    /// or of one that calls itself, is recursive: none of its bodies keeps a summary.
    fn finish(&mut self, segment: Segment, closing: Closing<'o>, frontier: Frontier<'o>) {
        self.demand.pending.push((segment, closing, frontier));
        let mark = self.demand.marks[&segment];
        if mark.low != mark.index {
            return;
        }
        let at = (self.demand.stack.iter())
            .rposition(|held| *held == segment)
            .expect("a callable heads its component on the stack");
        let mut members = BumpVec::new_in(self.scratch);
        members.extend(self.demand.stack.drain(at..));
        let recursive = members.len() > 1 || mark.self_edge;
        for member in members.iter() {
            if let Some(mark) = self.demand.marks.get_mut(member) {
                mark.on_stack = false;
            }
            let held = (self.demand.pending.iter())
                .position(|(pending, _, _)| pending == member)
                .expect("a component's members are closed before it finishes");
            let (_, mut closing, frontier) = self.demand.pending.remove(held);
            if recursive {
                closing.summary = Summary::Recursive;
            }
            self.write_closing(*member, closing, frontier);
        }
    }

    /// The innermost callable the walk is typing, where it is typing one.
    fn caller(&self) -> Option<Segment> {
        self.demand.stack.last().copied()
    }

    /// A kept call from the innermost callable the walk types into `callee`: whether it unfolds,
    /// walking `callee` first where the walk has not reached it. A call into a body still on the
    /// demand stack never unfolds.
    fn kept_call(&mut self, callee: &'graph BodyShape<'graph>) -> Result<bool, ShapeError<'o>> {
        let segment = callee.segment();
        let on_stack = |pass: &Self| {
            pass.demand
                .marks
                .get(&segment)
                .is_some_and(|mark| mark.on_stack)
        };
        let reaches = |pass: &mut Self, low: u32| {
            if let Some(caller) = pass.caller()
                && let Some(mark) = pass.demand.marks.get_mut(&caller)
            {
                mark.low = mark.low.min(low);
                if caller == segment {
                    mark.self_edge = true;
                }
            }
        };
        if on_stack(self) {
            let index = self.demand.marks[&segment].index;
            reaches(self, index);
            return Ok(false);
        }
        if !self.walked.contains(&segment) {
            if self.unfilled || !self.typed_on_demand(callee)? {
                return Ok(false);
            }
            if on_stack(self) {
                let low = self.demand.marks[&segment].low;
                reaches(self, low);
                return Ok(false);
            }
        }
        Ok(self
            .closed(segment)
            .is_some_and(|closing| !matches!(closing.summary, Summary::Recursive)))
    }

    /// The closing record of `segment` as the walk has it, its frontier gathered: `None` where it
    /// is not written yet.
    fn closed(&self, segment: Segment) -> Option<&'o Closing<'o>> {
        let (closing, frontier) = self.store.close(segment)?;
        self.note_frontier(frontier, segment);
        Some(closing)
    }

    /// Where the lexical variable at `variable`'s level is read from the shape at chain level
    /// `level`: its home in the shape that declares it, stepped in through every shape between — a
    /// hop per block, a type capture per callable or module, as the shape's layout lays it. The
    /// read is recorded for the contract fold, and each callable or module between composes it.
    fn coordinate_of(
        &mut self,
        level: ChainLevel,
        variable: LexicalLevel,
        (name, used): (TypeSymbol, SourceRef),
    ) -> Coordinate {
        const HOMED: &str = "a lexical variable a static type names has its home on its chain";
        let reading = self.chain[level].shape.segment();
        let coordinate = (self.shapes.coordinate_of(reading, variable)).expect(HOMED);
        if !self.unfilled {
            let tag = self.innermost();
            self.units[tag].named_variables.push(NamedVariable {
                reading,
                level: variable,
            });
            self.compose(level, variable, (name, used));
        }
        coordinate
    }

    /// Mark the lexical variable at `variable`'s level, named `name` and read for the use at
    /// `used`, composed by each callable or module body between the shape at chain level `level`
    /// and its home. A module body reads a type its enclosing callable binds only where its `OVER`
    /// list names it: it refuses where it is typed.
    fn compose(
        &mut self,
        level: ChainLevel,
        variable: LexicalLevel,
        (name, used): (TypeSymbol, SourceRef),
    ) {
        let mut at = level;
        loop {
            let shape = self.chain[at].shape;
            if self.shapes.home(shape.segment(), variable).is_some() {
                return;
            }
            if matches!(
                shape.kind(),
                ShapeKind::Callable | ShapeKind::Module | ShapeKind::Code
            ) {
                self.composed.insert((shape.segment(), variable));
            }
            let name = BinderSymbol::Type(name);
            if shape.kind() == ShapeKind::Module
                && !shape.over().unwrap_or(&[]).contains(&Listed::Name(name))
                && self.unlisted.is_none()
            {
                self.unlisted = Some((shape.segment(), ShapeError::Unlisted { name, at: used }));
            }
            match at.outer() {
                Some(outer) if !self.chain[at].roots_chain => at = outer,
                _ => return,
            }
        }
    }
}

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// What an argument of static type `typed`, in the shape at `level`, contributes to a solve
    /// where its call runs, read off its upper end `upper`: the carried type where the type is
    /// unknown, `upper` `Any` and the ends not one type; `upper` where it is closed, an opaque
    /// value's `Any` among them; and `upper` beside where each lexical variable it names is read.
    /// `None` where the load reads nothing of `upper`, at every binding alike, which its callers
    /// record as [`Unread`](Contribution::Unread): the call reads the carried type there too.
    fn contribution(
        &mut self,
        level: ChainLevel,
        typed: Interval,
        at: SourceRef,
    ) -> Option<Contribution<'o>> {
        let upper = typed.upper;
        if judge::is(self, self.types, self.scratch, upper, KType::ANY)
            && !judge::judged_point(self, self.types, self.scratch, typed)
        {
            return Some(Contribution::Carried);
        }
        let variables = self.located(level, &[typed.lower, upper], at);
        if let Some(closed) = judge::static_of(self.types, upper) {
            return Some(Contribution::Closed(closed));
        }
        if variables.is_empty() {
            return None;
        }
        Some(Contribution::Rigid {
            value: typed,
            variables,
        })
    }

    /// Each slot's contribution to its solve, the argument there of the static type in
    /// `arguments`: a slot `solves` reads holds its argument's upper end, read as
    /// [`contribution`](Self::contribution) reads it, and every other
    /// [`Unsolving`](Contribution::Unsolving). Into `site` it pushes the arrival asks of `uppers`
    /// not closed, then the open-end pair of each argument a solve reads whose upper end is not
    /// closed ([`open_ask`]): an argument whose upper end is `Any` and whose ends are not one type
    /// leaves the selection or the solve to the call. Each such argument joins `open`, beside its
    /// position. `Err` the decision where an arrival takes it: the call never runs.
    fn contributing(
        &mut self,
        level: ChainLevel,
        (arguments, uppers): (&[Interval], &[Parametric]),
        solves: impl Fn(usize) -> bool,
        at: SourceRef,
        (site, open): (&mut ScanSite<'_, 'p>, &mut BumpVec<'_, (usize, Interval)>),
    ) -> Result<&'o [Contribution<'o>], SiteAnswer> {
        let (types, scratch) = (self.types, self.scratch);
        self.scan_arrives(site, uppers);
        if let Some(decided) = site.decision() {
            return Err(decided);
        }
        let mut contributions = BumpVec::with_capacity_in(arguments.len(), scratch);
        let first = open.len();
        for (slot, argument) in arguments.iter().enumerate() {
            contributions.push(match solves(slot) {
                true => {
                    let contribution = self.contribution(level, *argument, at);
                    if contribution.is_some() && judge::static_of(types, argument.upper).is_none() {
                        open.push((slot, *argument));
                    }
                    contribution.unwrap_or(Contribution::Unread)
                }
                false => Contribution::Unsolving,
            });
        }
        for (_, argument) in open[first..].iter() {
            for (second, role) in [(false, AskRole::OpenAny), (true, AskRole::OpenPoint)] {
                let (a, b) = open_ask(*argument, second);
                let question = Question::Same { a, b };
                let rigid = judge::rigid(&*self, types, scratch, &question);
                site.ask(role, question, rigid);
            }
        }
        Ok(collect(self.lay, contributions.iter().copied()))
    }

    /// Lay the contribution question of the keyworded use at `node` of the shape at `level`
    /// ([`SiteRule::Contribution`]), its asks pushed onto `scan` by
    /// [`contributing`](Self::contributing): whether an argument never arrives, so the use never
    /// runs and contributes nothing; else whether one a solve reads is unknown, which leaves the
    /// use's selection to the call; else `contributions`, each argument's as laid. Laid only where
    /// it asks something.
    fn lay_contributions(&mut self, scan: ScanSite<'_, 'p>, contributions: &'o [Contribution<'o>]) {
        if scan.is_empty() {
            return;
        }
        let never = DeclaredType::Type(Parametric::from(KType::NEVER));
        let (_, laid) = scan.finish(self.lay, |arm| match arm {
            Contributing::CONTRIBUTIONS => Payload::Contributions(contributions),
            _ => Payload::Type(never),
        });
        if let Some(question) = laid {
            self.lay_question(question);
        }
    }

    /// The selection of the keyworded use at `node` of the shape at `level`
    /// ([`SiteRule::Selection`]), built in scratch, which lists `listed` and whose arguments'
    /// upper ends are `uppers`, `open` those holding a variable a solve reads, beside their
    /// positions; `askings` are what it asks of each candidate the load judged, in list order,
    /// beside the question whether each instance argument that is a member of a module the load
    /// cannot see is declared at a type ([`members_plain`](Self::members_plain)). Refused where it
    /// asks more questions than an ask's index numbers.
    fn selection_of(
        &self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        listed: &[Candidate],
        (uppers, open): (&[Parametric], &[(usize, Interval)]),
        (askings, plain): (&[Asking<'p, 'o>], &[Question<'p>]),
        refusing: &Refusing<'_, 'o>,
    ) -> Result<Built<'p, 'o>, ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let lay = scratch;
        let never = DeclaredType::Type(Parametric::from(KType::NEVER));
        let mut questions = BumpVec::new_in(scratch);
        let same = |a: Parametric, b| Question::Same { a: a.into(), b };
        questions.extend(
            (uppers.iter().copied())
                .filter(|upper| judge::static_of(types, *upper).is_none())
                .map(|upper| same(upper, never)),
        );
        let arriving = questions.len() as u16;
        questions.extend((0..2 * open.len()).map(|at| {
            let (a, b) = open_ask(open[at / 2].1, at % 2 == 1);
            Question::Same { a, b }
        }));
        let mut ranked = BumpVec::new_in(scratch);
        let mut candidates = BumpVec::with_capacity_in(askings.len(), scratch);
        let (shape, returns) = (self.chain[level].shape, self.tail_returns(level, node));
        // The candidates' arms from 0, then each refusal's, in the arm `arm` reserves and the
        // layout records: `Selecting::refusal` names what each words.
        let count = askings.len() as u16;
        let refusals = count;
        let next = Cell::new(refusals);
        let arm = || {
            next.set(next.get() + 1);
            next.get() - 1
        };
        let no_admitting = arm();
        let no_instance_at = arm();
        let ambiguous_from = next.get();
        (2..=count).for_each(|_| {
            arm();
        });
        let ambiguous = (ambiguous_from, next.get());
        let refused = refusing.refused.map(|_| arm());
        let dropped = (refusing.dropped).map(|(position, lacks)| (position, lacks.map(|_| arm())));
        // Candidates that may take an instance argument at different types: a member, or a
        // quantified function, each candidate taking each at its `Asking::wanted`.
        let schemes = askings
            .first()
            .map_or(0, |asking| asking.wanted.len() - plain.len());
        let split = ((!plain.is_empty() || schemes > 0) && count > 1).then(arm);
        // Whether each argument some binding may find opaque is: each refusing a use left to the
        // call in an arm, and naming its read in a use none admits in another.
        let opaque = refusing.opaque.map(|opaque| {
            let ask = questions.len() as u16;
            questions.extend(opaque.iter().map(|(lower, _)| Question::Under {
                a: Parametric::from(KType::ANY_VALUE),
                b: *lower,
            }));
            let first = next.get();
            next.set(first + opaque.len() as u16);
            let noted = next.get();
            next.set(noted + opaque.len() as u16);
            crate::scope::Opaques {
                ask,
                arm: first,
                noted,
                count: opaque.len() as u16,
            }
        });
        let mut own = BumpVec::new_in(scratch);
        let own_from = next.get();
        for asking in askings {
            let mut ask = |question| {
                questions.push(question);
                questions.len() as u16 - 1
            };
            let checks = lay.fill(asking.checks.len(), |at| {
                let check = asking.checks[at];
                own.push(check.refusal);
                crate::scope::InstanceCheck {
                    ask: ask(check.question),
                    when: check.when,
                    exact: check.exact,
                    refusal: arm(),
                }
            });
            let verdict = asking.verdict.map(&mut ask);
            let mut lacked = BumpVec::new_in(scratch);
            let needs = lay.fill(asking.needs.len(), |at| {
                let (value, need, lacks) = asking.needs[at];
                let outside = |bound: KType| Question::LowerEndOutside {
                    value,
                    bound: Parametric::from(bound).into(),
                };
                crate::scope::Need {
                    outside: ask(outside(need.need)),
                    narrowed: need.narrowed.map(|narrowed| {
                        let gate = ask(narrowed.gate);
                        (gate, narrowed.answer, ask(outside(narrowed.need)))
                    }),
                    lacks: {
                        let from = lacked.len() as u16;
                        for (question, refusal) in lacks {
                            own.push(*refusal);
                            lacked.push(crate::scope::Lack {
                                ask: question.map(&mut ask),
                                refusal: arm(),
                            });
                        }
                        (from, lacked.len() as u16)
                    },
                }
            });
            let points = asking.points.map(|points| {
                lay.fill(points.len(), |at| {
                    let (interval, carried) = points[at];
                    crate::scope::PointAsk {
                        exact: ask(same(interval.lower, interval.upper.into())),
                        upper: interval.upper,
                        carried,
                    }
                })
            });
            // How it routes its frame (`Selectable::routed`): a scheme's return at its group's
            // points.
            let route = returns.map(|returns| {
                let Candidate::One(coordinate) = asking.candidate else {
                    return crate::scope::Routing {
                        keeps: None,
                        exact: None,
                        hop: false,
                    };
                };
                let routes = !asking.builtin && asking.surfaced.is_none();
                let keeps = match (returns, asking.shape.map(|shaped| shaped.ty), asking.points) {
                    (Some(returns), Some(callee), Some(points)) if routes => {
                        let mut solution = BumpVec::with_capacity_in(points.len(), scratch);
                        if let DeclaredType::Scheme(_) = callee {
                            solution.extend(points.iter().map(|(interval, _)| interval.upper));
                        }
                        let keep = self.routed_return(callee, &solution).map(|ret| {
                            crate::scope::KeepAsks {
                                fits: ask(Question::Fits {
                                    a: ret.into(),
                                    b: returns.into(),
                                }),
                                same: Some(ask(Question::Same {
                                    a: ret.into(),
                                    b: returns.into(),
                                })),
                                restamps: ask(Question::Restamp { declared: returns }),
                            }
                        });
                        Some((keep, matches!(callee, DeclaredType::Scheme(_))))
                    }
                    _ => None,
                };
                crate::scope::Routing {
                    keeps,
                    exact: None,
                    hop: self.shapes.hops_at(shape, coordinate),
                }
            });
            let rank = asking.shape.map(|shape| {
                ranked.push(shape);
                ranked.len() as u16 - 1
            });
            candidates.push(crate::scope::Selectable {
                position: asking.position,
                one: matches!(asking.candidate, Candidate::One(_)),
                builtin: asking.builtin,
                rank,
                verdict,
                checks,
                needs,
                lacks: collect(lay, lacked.iter().copied()),
                surfaced: asking.surfaced,
                points,
                route,
                retyped: (asking.retyped).map(|ty| ask(Question::Closed { ty })),
                wanted: collect(lay, asking.wanted.iter().copied()),
            });
        }
        // Per member argument, whether it is declared at a type, then whether each pair of
        // candidates wants it at one type; then per quantified function, whether each pair takes
        // it at one instance, as `Selecting::plain` and `Selecting::agree` place them.
        let agrees = questions.len() as u16;
        if split.is_some() {
            for argument in 0..plain.len() + schemes {
                questions.extend(plain.get(argument).copied());
                for a in 0..askings.len() {
                    for b in a + 1..askings.len() {
                        let (a, b) = (askings[a].wanted[argument], askings[b].wanted[argument]);
                        questions.push(same(a.ty(), b.ty().into()));
                    }
                }
            }
        }
        let ranks = questions.len() as u16;
        let mut shapes = BumpVec::with_capacity_in(ranked.len(), scratch);
        shapes.extend(ranked.iter().map(|shaped| shaped.ty));
        let classes = crate::scope::Table::classes(types, &shapes);
        for class in 0..classes as u16 {
            for (a, b) in (0..ranked.len()).flat_map(|a| (0..ranked.len()).map(move |b| (a, b))) {
                if a != b {
                    questions.push(Question::Outranks {
                        a: ranked[a],
                        b: ranked[b],
                        class,
                    });
                }
            }
        }
        // An ask's index is a `u16`: a selection asking more is refused before any is read.
        if questions.len() > usize::from(u16::MAX) {
            return Err(ShapeError::TooManyAsks {
                key: refusing.key,
                asks: questions.len(),
                at: node.source,
            });
        }
        // A question over closed types alone is answered alike at every binding.
        let mut varies = false;
        for question in questions.iter() {
            question.each_type(&mut |ty| varies |= judge::static_declared(types, ty).is_none());
        }
        let rigid = varies.then(|| {
            collect(
                scratch,
                (questions.iter()).map(|question| judge::rigid(self, types, scratch, question)),
            )
        });
        let layout = crate::scope::Selecting {
            listed: listed.len() as u16,
            single: matches!(listed, [Candidate::One(_)]),
            arriving,
            open: open.len() as u16,
            ranked: ranked.len() as u16,
            classes: classes as u16,
            ranks,
            refusals,
            refused,
            dropped,
            members: match split {
                Some(_) => plain.len() as u16,
                None => 0,
            },
            schemes: match split {
                Some(_) => schemes as u16,
                None => 0,
            },
            agrees,
            split,
            left: refusing.left,
            opaque,
            no_admitting,
            no_instance_at,
            ambiguous,
            own: (own_from, next.get()),
        };
        Ok(Built {
            selection: Selection {
                asks: collect(scratch, questions.iter().copied()),
                layout,
                candidates: collect(scratch, candidates.iter().copied()),
            },
            rigid,
            own: own.leak(),
            laid: Cell::new(None),
        })
    }

    /// Lay the selection question of the keyworded use at `node` of the shape at `level`,
    /// `built`, its refusals `worded` by arm ([`Built::worded`]): laid only where some ask is left
    /// to a binding.
    fn lay_selection(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        (built, worded): (&Built<'p, 'o>, &[Option<ShapeError<'o>>]),
    ) {
        let (Some(rigid), true) = (built.rigid, built.varies()) else {
            return;
        };
        let lay = self.lay;
        let site = self.node_site(level, node);
        let selection = built.laid(lay);
        // What each candidate's call passes, laid on its arm, only where a binding may select it.
        let listed = (self.chain[level].shape.candidate_lists().get(site))
            .map(|(_, list)| list.candidates)
            .expect("a keyworded use's candidate list is recorded at its node");
        let mut passes = BumpVec::with_capacity_in(selection.candidates.len(), self.scratch);
        for candidate in selection.candidates {
            let passed = match listed.get(usize::from(candidate.position.0)) {
                Some(Candidate::One(coordinate)) if candidate.one => {
                    let types = self.types;
                    let solved =
                        |at: usize| match candidate.points.and_then(|points| points.get(at)) {
                            Some(point) if point.carried.is_some() => trees::Solved::Carried,
                            Some(point) => judge::static_of(types, point.upper)
                                .map_or(trees::Solved::Rigid(point.upper), trees::Solved::Closed),
                            None => trees::Solved::Other,
                        };
                    self.passing(level, node, *coordinate, site, &solved)
                }
                _ => None,
            };
            passes.push(passed.map(|(callee, slots)| crate::scope::Passes {
                callee,
                slots: collect(lay, slots.iter().copied()),
            }));
        }
        let layout = selection.layout;
        let arms = lay.fill(usize::from(layout.arms()), |at| {
            let at = at as u16;
            match layout.candidate_of(at) {
                Some(candidate) => Payload::Candidate {
                    candidate: &selection.candidates[usize::from(candidate.index())],
                    passes: passes[usize::from(candidate.index())],
                },
                None => {
                    let refusal =
                        worded[usize::from(at)].expect("an arm past the candidates refuses");
                    Payload::Refusal(resident(lay, refusal))
                }
            }
        });
        let question = SiteQuestion {
            segment: self.chain[level].shape.segment(),
            site,
            layout: SiteLayout::Selection(selection.layout),
            asks: lay.fill(rigid.len(), |at| SiteAsk {
                posed: Posed {
                    question: selection.asks[at],
                    rigid: rigid[at],
                },
                role: AskRole::Placed,
            }),
            arms,
        };
        self.lay_question(question);
    }

    /// The point each variable of `judgement`'s group solves to at every run of the call at `at`
    /// in the shape at `level`, whose arguments contribute `contributions`: closed where its
    /// interval is exactly a closed type, rigid where it is exactly one over the run's lexical
    /// variables — which the layer binding them closes before any run reads it — and the carried
    /// type where the variable is the whole type of one slot, which solves it alone — no other slot
    /// of its class or an earlier one names it — and
    /// [`judge_by_class`](crate::type_lattice::judge_by_class) admits as *always* at the variable's
    /// bound, and that slot's argument contributes nothing. `None` where a variable has none of the
    /// three.
    fn points(
        &mut self,
        level: ChainLevel,
        judgement: &Judgement<'_>,
        contributions: &[Contribution<'o>],
        at: SourceRef,
    ) -> Option<Points<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let pointing =
            self.pointing(judgement.known.shape(), judgement.intervals, contributions)?;
        if pointing.is_empty() {
            return Some(Points::NONE);
        }
        let mut points = BumpVec::with_capacity_in(pointing.len(), scratch);
        let mut rigid = BumpVec::new_in(scratch);
        for (interval, carried) in pointing.iter() {
            // An exact point is closed or rigid, which a binding closes alike.
            let exact = judge::judged_point(self, types, scratch, *interval);
            points.push(
                match exact.then(|| judge::static_of(types, interval.upper)) {
                    Some(Some(point)) => Point::Closed(point),
                    Some(None) => {
                        rigid.push(interval.upper);
                        Point::Rigid(interval.upper)
                    }
                    None => Point::Carried((*carried)?),
                },
            );
        }
        let variables = match rigid.is_empty() {
            true => &[][..],
            false => self.located(level, &rigid, at),
        };
        Some(Points {
            points: collect(self.lay, points.iter().copied()),
            variables,
        })
    }

    /// Each variable of the group of a candidate registered at `shape` whose solve gives
    /// `intervals`: its interval, beside the slot whose carried argument points it where the
    /// interval is no one type — the slot the variable is the whole type of, alone, which solves it
    /// alone (no other slot of its class or an earlier one names it), and whose argument
    /// contributes nothing among `contributions`. Empty for a shape of no group; `None` where the
    /// group did not solve.
    fn pointing(
        &self,
        shape: Option<DeclaredType<Parametric>>,
        intervals: Option<&[Interval]>,
        contributions: &[Contribution<'o>],
    ) -> Option<BumpVec<'p, (Interval, Option<u16>)>> {
        let (types, scratch) = (self.types, self.scratch);
        let Some(DeclaredType::Scheme(scheme)) = shape else {
            return Some(BumpVec::new_in(scratch));
        };
        let intervals = intervals?;
        let mut slots = BumpVec::new_in(scratch);
        slots.extend(scheme_slots(scheme, types));
        let TypeNode::ExpressionShape { classes, .. } = shape?.view(types).body else {
            unreachable!("a candidate's shape is an expression shape")
        };
        let mut pointing = BumpVec::with_capacity_in(intervals.len(), scratch);
        for (variable, interval) in intervals.iter().enumerate() {
            // No binding turns a lexical variable or a projection into the scheme's own variable,
            // so the match is bookkeeping.
            let bare = |slot: &Parametric| {
                matches!(judge::own_variable(types, *slot),
                TypeNode::Quantified { index, .. } if index == variable)
            };
            let names = |slot: usize| types.references_quantifier(scratch, slots[slot], variable);
            // The bare slot solves the variable alone only where no other slot of its class, or
            // of an earlier one, names it: admission solves it at its first class, jointly.
            let alone = |at: usize| {
                (0..slots.len())
                    .all(|slot| slot == at || !names(slot) || classes.get(slot) > classes.get(at))
            };
            let mut bares = (0..slots.len()).filter(|slot| bare(&slots[*slot]));
            let carried = match (bares.next(), bares.next()) {
                (Some(slot), None)
                    if alone(slot)
                        && (contributions.get(slot))
                            .is_none_or(|contributed| !contributed.contributes()) =>
                {
                    u16::try_from(slot).ok()
                }
                _ => None,
            };
            pointing.push((*interval, carried));
        }
        Some(pointing)
    }

    /// The instance made at `solution` of type `ktype`, at `at` in the shape at `level`: closed
    /// where both are, and otherwise rigid over the lexical variables they name, located once.
    fn instance(
        &mut self,
        level: ChainLevel,
        solution: &[Parametric],
        ktype: Parametric,
        at: SourceRef,
    ) -> StaticInstance<'o> {
        let types = self.types;
        let mut closed = BumpVec::with_capacity_in(solution.len(), self.scratch);
        closed.extend(
            solution
                .iter()
                .map_while(|each| judge::static_of(types, *each)),
        );
        if closed.len() == solution.len()
            && let Some(ktype) = judge::static_of(types, ktype)
        {
            return StaticInstance::Closed {
                solution: collect(self.lay, closed.iter().copied()),
                ktype,
            };
        }
        let mut named = BumpVec::with_capacity_in(solution.len() + 1, self.scratch);
        named.extend(solution.iter().copied());
        named.push(ktype);
        let variables = self.located(level, &named, at);
        assert!(
            !variables.is_empty(),
            "an instance names no variable but its chain's lexical ones"
        );
        StaticInstance::Rigid {
            solution: collect(self.lay, solution.iter().copied()),
            ktype,
            variables,
        }
    }

    /// Where the shape at `level` reads each lexical variable `values` name, by level: a hop per
    /// block and a type capture per callable or module between the read and the variable's home,
    /// each added for the use at `used`, and a path variable through the root of a path of its
    /// class. Empty where they name none.
    fn located(
        &mut self,
        level: ChainLevel,
        values: &[Parametric],
        used: SourceRef,
    ) -> &'o [Located] {
        let (types, scratch) = (self.types, self.scratch);
        let (mut levels, mut classes): (
            BumpVec<'_, (LexicalLevel, TypeSymbol)>,
            BumpVec<'_, PathClass>,
        ) = (BumpVec::new_in(scratch), BumpVec::new_in(scratch));
        let mut variables = BumpVec::new_in(scratch);
        for value in values {
            judge::read_points(types, scratch, *value, Side::Above, &mut |variable| {
                variables.push(variable);
                None
            });
        }
        // A derived name reads what its term reads.
        let (mut at, mut terms) = (0, BumpVec::new_in(scratch));
        while let Some(variable) = variables.get(at).copied() {
            at += 1;
            match variable {
                Variable::Lexical { level, name, .. }
                    if !levels
                        .iter()
                        .any(|(at, _)| *at == LexicalLevel::of_node(level)) =>
                {
                    levels.push((LexicalLevel::of_node(level), name));
                }
                Variable::Path { class, .. } if !classes.contains(&class) => {
                    classes.push(class);
                }
                Variable::Derived { term, .. } if !terms.contains(&term) => {
                    terms.push(term);
                    if let Some(name) = self.store.derived_name(term) {
                        name.term.each_type(&mut |ty| {
                            variables
                                .extend(judge::free_variables(types, scratch, ty).iter().copied());
                        });
                    }
                }
                _ => {}
            }
        }
        let mut located = BumpVec::with_capacity_in(levels.len() + classes.len(), scratch);
        for (variable, name) in levels.iter().copied() {
            let at = self.coordinate_of(level, variable, (name, used));
            located.push(Located::Type {
                level: variable.node_level(),
                at,
            });
        }
        // A path variable is read through a path of its class whose root this shape reaches, the
        // application it is read through located beside it.
        for class in classes.iter().copied() {
            let witness = (self.reachable(level, class))
                .expect("a path variable a static type names has a root its shape reaches");
            let entry = self.witnessed(level, witness);
            located.push(Located::Path {
                class,
                at: witness.coordinate,
                root: self.chain_root_segment(level),
                entry: entry.name,
            });
        }
        collect(self.lay, located.iter().copied())
    }

    /// A slot's static type before any unit runs: a registration's function type, a type name's
    /// type value's, a parameter's declared type as its body reads it, a name a `USING … SCOPE`
    /// body surfaces the member read it names of its operand ([`member_read`]), an arm's `it` the
    /// interval its `MATCH` typed it at, and `[Never, Any]` for a local its unit sets.
    fn seeded(&self, level: ChainLevel, slot: Slot, entering: Entering) -> Bound<'o> {
        let shape = self.chain[level].shape;
        if let (Entering::Arm(it, _), BinderSymbol::Value(_)) = (entering, shape.slot_name(slot)) {
            return Bound::Type(it);
        }
        if let (Entering::Surfaced(surfacing, ..), BinderSymbol::Value(_)) =
            (entering, shape.slot_name(slot))
            && shape.position_of(slot) == Position::PARAMETER
        {
            let name = shape.slot_name(slot);
            return match signature_member(self, self.types, self.scratch, surfacing.upper, name) {
                Some(SignatureMember {
                    declared: DeclaredType::Type(declared),
                    unpinned: None,
                }) => Bound::Type(member_read(
                    self,
                    self.types,
                    self.scratch,
                    surfacing,
                    declared,
                )),
                Some(SignatureMember {
                    declared: DeclaredType::Scheme(scheme),
                    unpinned: None,
                }) => Bound::scheme(scheme),
                _ => Bound::Type(unknown()),
            };
        }
        if shape.registration(slot).is_some() {
            return shape
                .births(slot)
                .map_or(Bound::Type(unknown()), |body| self.callable(body));
        }
        let name = shape.slot_name(slot);
        if let Some(exactly) = self.surfaced_type(level, slot) {
            return Bound::Type(Interval::point(
                KType::of_kind(exactly.kind_of(self.types)).into(),
            ));
        }
        if let BinderSymbol::Type(symbol) = name {
            return Bound::Type(match self.declared_cell(shape, slot) {
                Static::Closed(handle) if shape.declarations(slot).is_some() => {
                    Interval::point(KType::of_kind(handle.kind_of(self.types)).into())
                }
                _ => match self.shapes.level(shape.segment(), Address::Slot(slot)) {
                    Some(at) => {
                        let variable = self.types.lexical(at.node_level(), symbol, KType::ANY);
                        Interval::point(judge::kind_value(self, self.types, self.scratch, variable))
                    }
                    None => under(KType::ANY_TYPE.into()),
                },
            });
        }
        let is_parameter = shape.position_of(slot) == Position::PARAMETER;
        if shape.kind() != ShapeKind::Callable || !is_parameter {
            return Bound::Type(unknown());
        }
        let declared = self.in_body(level, Part::Parameter(name.symbol()));
        // Declared where the callable is written, a path there may not be reachable here.
        let typed = judge::retyped(
            self,
            self.types,
            self.scratch,
            declared.unwrap_or_else(|| KType::ANY.into()),
        );
        Bound::Type(self.sourced(level, typed))
    }

    /// Type a component's value binders: each callable it births at its declared type first, then
    /// every other member seeded ([`seed`](Self::seed)) and typed against its fellows' seeds
    /// ([`members`](Self::members)), so no member's type depends on the order the members are
    /// typed in. A component of type binders is the type channel's.
    fn component(&mut self, level: ChainLevel, index: usize) -> Result<(), ShapeError<'o>> {
        let shape = self.chain[level].shape;
        let component = &shape.components()[index];
        if let Some(first) = shape.declarations(component.members[0]) {
            // A nominal declared where it runs, a fresh identity each time its unit does.
            let nominal = (component.members.iter())
                .any(|member| shape.declarations(*member).is_some_and(declares_nominal));
            let closed = (component.members.iter())
                .all(|member| matches!(self.declared_cell(shape, *member), Static::Closed(_)));
            if nominal && !closed {
                self.record_minting(level, self.node_site(level, first));
            }
            return Ok(());
        }
        // A callable member is its declared type, which reads no fellow.
        for member in component.members {
            let Some(body) = shape.births(*member) else {
                continue;
            };
            if body.form().is_none() {
                continue;
            }
            let mut typed = match self.callable(body) {
                Bound::Scheme(scheme, rebounds) => {
                    self.bound(level, *member, body, (scheme, rebounds))?
                }
                typed => typed,
            };
            // The tie births an annotated member at its annotation, so a mention through a
            // fellow's edge reads the binder at its retype, as the slot does.
            if let (Bound::Type(held), Some(annotation)) = (typed, shape.annotation(*member)) {
                typed = Bound::Type(self.annotated(level, *member, annotation, held)?);
            }
            self.set_binder(level, *member, typed);
        }
        // Every other member is seeded before any is typed: a fellow read while the component is
        // typed is its seed, whatever order the members are typed in.
        for member in component.members {
            if let Some(seed) = self.seed(level, *member) {
                self.set_binder(level, *member, seed);
            }
        }
        self.components.push((level, component.members));
        let typed = self.members(level, component.members);
        self.components.pop();
        for (member, typed) in typed?.iter() {
            self.set_binder(level, *member, *typed);
        }
        // A binding statement's value is the one binder it writes, where it writes only one.
        let mut values = component
            .members
            .iter()
            .filter(|member| shape.registration(**member).is_none());
        if let (Some(only), None) = (values.next(), values.next()) {
            // A statement binding a quantified callable is typed by no scheme: its value is read
            // only by name, at a call's head.
            if let Some(statement) = self.statement_of(level, *only) {
                let typed = self.binder_fact(level, *only);
                let typed = typed.as_type().unwrap_or_else(unknown);
                self.set_statement(level, statement, typed);
            }
        }
        Ok(())
    }

    /// What a fellow reads `member`, a member of a component of the shape at `level` that births
    /// no callable, as while the component is typed: its annotation, as a retype to it reads, the
    /// signature a `MODULE` or `GROUP` body is at most, or `[Never, Any]`. `None` for a member
    /// that births a callable, which is its declared type already.
    fn seed(&self, level: ChainLevel, member: Slot) -> Option<Bound<'o>> {
        let shape = self.chain[level].shape;
        let body = shape.births(member);
        if body.is_some_and(|body| body.form().is_some()) {
            return None;
        }
        let module = body.is_some_and(|body| body.kind() == ShapeKind::Module);
        Some(Bound::Type(match shape.annotation(member) {
            Some(annotation) => match self.declared(level, annotation) {
                Some(declared) => judge::retyped(self, self.types, self.scratch, declared),
                None => unknown(),
            },
            None if module => under(KType::EMPTY_SIGNATURE.into()),
            None => unknown(),
        }))
    }

    /// Type `members`, the members of a component of the shape at `level` that birth no callable:
    /// each `MODULE` or `GROUP` body, and each data member from its right-hand side, held to its
    /// annotation. A plain `LET` whose value its body does not return reads a name or a member as
    /// a call's head does, so it holds a quantified value's scheme. What each is typed as, written
    /// once every one is typed.
    fn members(
        &mut self,
        level: ChainLevel,
        members: &[Slot],
    ) -> Result<BumpVec<'p, (Slot, Bound<'o>)>, ShapeError<'o>> {
        let shape = self.chain[level].shape;
        let mut typed = BumpVec::with_capacity_in(members.len(), self.scratch);
        for member in members {
            let annotation = shape.annotation(*member);
            if shape
                .births(*member)
                .is_some_and(|body| body.form().is_some())
                || (shape.births(*member).is_none() && shape.rhs(*member).is_none())
            {
                continue;
            }
            let value = match shape.births(*member) {
                Some(body) if body.form().is_some() => continue,
                Some(body) if body.kind() == ShapeKind::Module => self.module(level, body)?,
                Some(_) => unknown(),
                None => {
                    let Some(rhs) = shape.rhs(*member) else {
                        continue;
                    };
                    let wanted = match annotation {
                        Some(annotation) => self.declared(level, annotation),
                        None => (self.statement_of(level, *member))
                            .and_then(|index| self.tail(level, index)),
                    };
                    let holds = annotation.is_none() && wanted.is_none();
                    match of_part(shape, rhs) {
                        Form::Name(_) | Form::Member { .. } if holds => {
                            match self.head(level, rhs)? {
                                Bound::Type(typed) => self.held_member(level, rhs).unwrap_or(typed),
                                // A callable whose slot binds a variable, or whose variable is a
                                // piece of another, is held by no name but its own: it is read
                                // only at the head of a call.
                                Bound::Scheme(scheme, _)
                                    if scheme.group(self.types).binds_otherwise() =>
                                {
                                    let at = self.source(level, self.site(level, rhs));
                                    let piece = pieced(scheme.group(self.types));
                                    return Err(ShapeError::BindingRead { at, piece });
                                }
                                // An alias keeps the scheme of the function it names, where
                                // that name may be read as a value.
                                scheme => {
                                    if let Form::Name(name) = of_part(shape, rhs)
                                        && let Some(mention) = shape.mention(shape.site(name))
                                    {
                                        self.scheme_read(level, shape.site(name), mention)?;
                                    }
                                    typed.push((*member, scheme));
                                    continue;
                                }
                            }
                        }
                        _ => self.part_at(level, rhs, wanted)?,
                    }
                }
            };
            let value = match annotation {
                Some(annotation) => self.annotated(level, *member, annotation, value)?,
                None => value,
            };
            // A member's content tree, which its unit fixes once every member is typed: a module
            // binder's, or a holder's of a call, `EVAL` or `:|` of a module's kind, as a part held
            // in place is.
            let tree = match shape.rhs(*member) {
                Some(rhs)
                    if !self.unfilled
                        && (self
                            .module_unknown(level, *member, Bound::Type(value))
                            .is_some()
                            || self.holds_whole(of_part(shape, rhs), value)) =>
                {
                    let site = self.site(level, rhs);
                    Some(self.slot_tree(trees::Scope::Chain(level), *member, site)?)
                }
                _ => None,
            };
            // A module binder the run builds is exactly the type it carries, which no other node
            // spells where its static type is not one point over the names its read reads through:
            // the name a binding of it gives that type, under the static type's upper end, as a
            // `:Module` parameter is.
            let unknown = self.unknown_at(level, *member);
            let value = match (tree, shape.slot_name(*member)) {
                (Some(tree), BinderSymbol::Value(name)) => {
                    self.held_at(unknown, Carrier::Binder(name), value, tree)
                }
                _ => value,
            };
            typed.push((*member, Bound::Type(value)));
        }
        Ok(typed)
    }

    /// The one door a holder's type is derived through, a `LET` binder's and a part's held in
    /// place alike: `value`, the static type of what lands at `unknown` with content `tree`, or
    /// the name of the type it carries, spelled `name`, where the tree is not closed and the type
    /// is not one point over what its read reads through.
    fn held_at(
        &mut self,
        unknown: Unknown,
        name: Carrier,
        value: Interval,
        tree: Tree<'o>,
    ) -> Interval {
        if tree.closed() || self.exact_over_read(unknown, value, tree) {
            return value;
        }
        Interval::point(self.carried(unknown, name, value).ty())
    }

    /// The index of the statement that binds `member` in the shape at `level`, where one does.
    fn statement_of(&self, level: ChainLevel, member: Slot) -> Option<usize> {
        let shape = self.chain[level].shape;
        shape.position_of(member).statement_index()
    }

    /// The type the statement at `index` of the shape at `level` is wanted at: a callable body's
    /// declared return for its last statement, whose value is the body's.
    fn tail(&self, level: ChainLevel, index: usize) -> Option<Parametric> {
        let shape = self.chain[level].shape;
        if index + 1 != shape.body().len() {
            return None;
        }
        // A tail arm's last statement is its `MATCH`'s, the last of the body around it.
        if shape.arm().is_some_and(|arm| arm.tail) {
            let outer = level
                .outer()
                .expect("an arm is nested in its `MATCH`'s body");
            let around = self.chain[outer].shape.body().len();
            return self.tail(outer, around - 1);
        }
        if shape.kind() != ShapeKind::Callable {
            return None;
        }
        let ret = self.in_body(level, Part::Return)?;
        Some(self.sourced(level, under(ret)).upper)
    }

    /// The static type of `member`, a binder of the shape at `level` whose statement births the
    /// quantified function `body` typed by `scheme`. A plain `LET` keeps the scheme, read at a
    /// call's head or instantiated where it is read, unless its value is its body's result: the
    /// last statement of a callable body, an arm or a quote's code, wanted at what that body is
    /// wanted at. An annotated `LET` is an instance site wanted at its annotation. Either is
    /// refused where what it is wanted at fixes nothing. A keyworded form keeps its scheme.
    fn bound(
        &mut self,
        level: ChainLevel,
        member: Slot,
        body: &'graph BodyShape<'graph>,
        (scheme, rebounds): (Scheme, crate::scope::Rebounds<'o>),
    ) -> Result<Bound<'o>, ShapeError<'o>> {
        let shape = self.chain[level].shape;
        let held = Bound::Scheme(scheme, rebounds);
        let Some(index) = self.statement_of(level, member) else {
            return Ok(held);
        };
        let statement = &shape.body()[index];
        let valued = matches!(
            shape.kind(),
            ShapeKind::Callable | ShapeKind::Block | ShapeKind::Code
        ) && index + 1 == shape.body().len();
        let wanted = match shape.statement_form(index) {
            Some(BuiltinShapeId::LetAnnotated) => shape
                .annotation(member)
                .and_then(|annotation| self.declared(level, annotation)),
            Some(BuiltinShapeId::LetValue) if valued => self.tail(level, index),
            Some(BuiltinShapeId::LetValue) => return Ok(held),
            // A body whose value is read takes its last statement's: a keyworded form's quantified
            // function would hand on a value no type solves.
            _ if valued => {
                return Err(ShapeError::QuantifiedValue {
                    at: statement.source,
                });
            }
            _ => return Ok(held),
        };
        let ((typed, solution), question) =
            self.instantiate((scheme, rebounds), wanted, statement.source)?;
        if !self.unfilled {
            let solution = self.instance(level, solution, typed.upper, statement.source);
            self.fix_born_instance(body, InstanceRead::Solved(solution));
            let mut nested = shape.nested_shapes().iter();
            if let Some((site, _)) = nested.find(|(_, nested)| std::ptr::eq(*nested, body)) {
                self.lay_instance(level, *site, question, solution);
            }
        }
        Ok(Bound::Type(typed))
    }

    /// The instance of the quantified function typed by `scheme` at an instance site `at` wanted at
    /// `wanted`: its exact static type beside the solution it is made at, and the question whether
    /// an instance lies under `wanted` where a binding decides it ([`MadeAsked`]). Refused
    /// `Unfixed` where no function type is wanted, and `NoInstance` where no instance lies under
    /// it, or the wanted type reaches some variable of the group with nothing.
    fn instantiate(
        &self,
        (scheme, rebounds): (Scheme, crate::scope::Rebounds<'_>),
        wanted: Option<Parametric>,
        at: SourceRef,
    ) -> Result<MadeAsked<'p, 'o>, ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        // A wanted type cannot fix the type a slot's argument names, nor pin a piece from its
        // base: such a callable is read only at the head of a call.
        if scheme.group(types).binds_otherwise() {
            let piece = pieced(scheme.group(types));
            return Err(ShapeError::BindingRead { at, piece });
        }
        let Some(wanted) = wanted else {
            return Err(self.unfixed(scheme, None, at));
        };
        // A wanted type a binding may make a function type is a function type at a binding that
        // does: the instance is stored whole, for that binding to solve.
        let function = judge::is_function(self, types, scratch, wanted);
        let (record, questions) = match function {
            Some(false) => return Err(self.unfixed(scheme, Some(wanted), at)),
            Some(true) => judge::instance(self, types, scratch, (scheme, rebounds), wanted),
            None => judge::instance_stored(self, types, scratch, (scheme, rebounds), wanted),
        };
        let refusal = || ShapeError::NoInstance {
            scheme,
            rebounds: rebounds.laid(self.lay),
            wanted,
            at,
        };
        // A wanted type that reaches some variable with nothing has no instance under it, as
        // `Rule::InstanceAt` reads it under a binding.
        let Some(solved) = record.solved.filter(|_| !record.reached.contains(&false)) else {
            return Err(refusal());
        };
        let solution = solved.types;
        let instance = instantiate_quantified(types, scratch, scheme, solution);
        // A solve the judge cannot reproduce rests on questions a binding may answer no: each
        // condition's fit, or whether `Rule::InstanceAt` has an output.
        let mut open = BumpVec::with_capacity_in(questions.len(), scratch);
        open.extend(
            (questions.iter())
                .filter(|question| judge::rigid(self, types, scratch, question).is_none()),
        );
        let questions = open.leak();
        let function = function
            .is_none()
            .then_some(Question::IsFunction { ty: wanted });
        let asked = (function.is_some() || !questions.is_empty()).then(|| AskedAt {
            function,
            questions,
            unfixed: self.unfixed(scheme, Some(wanted), at),
            none: refusal(),
        });
        Ok(((Interval::point(instance), solution), asked))
    }

    /// Lay the questions whether an instance lies under the type the quantified function read at
    /// `site` of the shape at `level` is wanted at ([`SiteRule::InstanceAtFunction`]), where a
    /// binding decides them: `asked`, beside `instance`, the one the load makes. Its arms are the
    /// instance, `Unfixed` and `NoInstance`, in that order.
    fn lay_instance(
        &mut self,
        level: ChainLevel,
        site: Site,
        asked: Option<AskedAt<'p, 'o>>,
        instance: StaticInstance<'o>,
    ) {
        let Some(asked) = asked else {
            return;
        };
        let segment = self.chain[level].shape.segment();
        let layout = SiteLayout::InstanceAtFunction;
        let mut scan = ScanSite::new(segment, site, layout, self.scratch);
        let instanced = scan.arm();
        let (unfixed, none) = (scan.arm(), scan.arm());
        let roles = (asked.function.iter().map(|question| (question, unfixed)))
            .chain(asked.questions.iter().map(|question| (question, none)));
        for (question, refusal) in roles {
            let rigid = judge::rigid(&*self, self.types, self.scratch, question);
            scan.ask(AskRole::Rests { refusal }, *question, rigid);
        }
        let lay = self.lay;
        let (_, laid) = scan.finish(lay, |arm| match arm {
            _ if arm == instanced => Payload::Instance(instance),
            _ if arm == unfixed => Payload::Refusal(resident(lay, asked.unfixed)),
            _ => Payload::Refusal(resident(lay, asked.none)),
        });
        if let Some(question) = laid {
            self.lay_question(question);
        }
    }

    /// The refusal of the opaque value `operand`, a part of the shape at `level`, used at `at` as
    /// `use_` says, naming the read that made it opaque.
    pub(super) fn opaque_use(
        &self,
        level: ChainLevel,
        operand: &'graph ExpressionPart<'graph>,
        use_: OpaqueUse,
        at: SourceRef,
    ) -> ShapeError<'o> {
        self.opaque(level, operand, ShapeError::OpaqueUse { use_, at })
    }

    /// `refusal` of a use of the opaque value `operand`, a part of the shape at `level`, beside
    /// the read that made it opaque: through a name, its `LET`'s right-hand side, followed until a
    /// part that is no name; any other part is its own read.
    pub(super) fn opaque(
        &self,
        level: ChainLevel,
        operand: &'graph ExpressionPart<'graph>,
        refusal: ShapeError<'o>,
    ) -> ShapeError<'o> {
        let (mut level, mut part) = (level, operand);
        // A `LET` binds an earlier statement's value, so the chain ends within the body's binders.
        for _ in 0..self.chain[level].shape.body().len() {
            let shape = self.chain[level].shape;
            let Form::Name(name) = of_part(shape, part) else {
                break;
            };
            let Some((home, slot)) = (shape.mention(shape.site(name)))
                .and_then(|mention| self.landed_slot(level, mention.coordinate))
            else {
                break;
            };
            let Some(rhs) = self.chain[home].shape.rhs(slot) else {
                break;
            };
            (level, part) = (home, rhs);
        }
        ShapeError::Opaque {
            read: self.source(level, self.site(level, part)),
            refusal: resident(self.lay, refusal),
        }
    }

    /// [`opaque`](Self::opaque) of the statement `node` of the shape at `level`: a lone name is
    /// followed to its read, and any other statement is its own.
    fn opaque_statement(
        &self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        refusal: ShapeError<'o>,
    ) -> ShapeError<'o> {
        match node.parts {
            [only] => self.opaque(level, &only.value, refusal),
            _ => ShapeError::Opaque {
                read: node.source,
                refusal: resident(self.lay, refusal),
            },
        }
    }

    /// Where the part at `site` of the shape at `level` is written.
    fn source(&self, level: ChainLevel, site: Site) -> SourceRef {
        let statement = self.statement_holding(level, site);
        let shape = self.chain[level].shape;
        source_of(shape, &shape.body()[statement], site)
            .expect("a part lies in its shape's statements")
    }

    /// The site of `part` in the shape at `level`.
    pub(super) fn site(&self, level: ChainLevel, part: &ExpressionPart<'_>) -> Site {
        self.chain[level].shape.site(part)
    }

    /// The site of `node` in the shape at `level`.
    pub(super) fn node_site(&self, level: ChainLevel, node: &KExpression<'_>) -> Site {
        self.chain[level].shape.site_of_node(node)
    }

    /// The statement of the shape at `level` holding the part at `site`: the one the walk is
    /// typing, where it holds the part, else the one a scan of the body finds.
    pub(super) fn statement_holding(&self, level: ChainLevel, site: Site) -> usize {
        let at = &self.chain[level];
        let body = at.shape.body();
        if body
            .get(at.statement)
            .is_some_and(|node| part_of(at.shape, node, site).is_some())
        {
            return at.statement;
        }
        (body
            .iter()
            .position(|node| part_of(at.shape, node, site).is_some()))
        .expect("a part lies in its shape's statements")
    }

    /// Refuse the read `mention`, at `site` of the shape at `level`, of a binder holding a scheme
    /// where it is read as a value and may not be: the binder is call-only — a keyworded form's
    /// name, or a name a `USING … SCOPE` body surfaces, which has no statement — or the read is a
    /// fellow member's of its own component, before any instance exists. A `$` read of a
    /// call-only name is the program's error, not its quote's ([`escaped`](Pass::escaped)).
    fn scheme_read(
        &mut self,
        level: ChainLevel,
        site: Site,
        mention: &Mention,
    ) -> Result<(), ShapeError<'o>> {
        let followed = self.follow(level, mention.coordinate);
        let Landing::Slot { level: home, slot } = followed.landing else {
            return Ok(());
        };
        let call_only = match self.statement_of(home, slot) {
            Some(index) => matches!(
                self.chain[home].shape.statement_form(index),
                Some(
                    BuiltinShapeId::CombinedQuantifiedExpression
                        | BuiltinShapeId::CombinedExpression
                )
            ),
            None => true,
        };
        let at = self.source(level, site);
        if call_only {
            if let Some(entered) = followed.entered {
                self.escaped = Some(entered.segment);
            }
            return Err(ShapeError::QuantifiedRead {
                name: mention.name,
                site,
                at,
            });
        }
        if mention.fellow {
            return Err(ShapeError::FellowInstance {
                name: mention.name,
                at,
            });
        }
        Ok(())
    }

    /// The instance site `part` of the shape at `level` is, through one-part parentheses: a name
    /// bound to a quantified function, or a quantified `FN` written in place; beside its scheme and
    /// where it is written. `None` for any other part.
    fn instance_site(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Result<Option<InstanceAt<'graph, 'o>>, ShapeError<'o>> {
        let shape = self.chain[level].shape;
        Ok(match of_part(shape, part) {
            Form::Name(leaf) => {
                let Some(mention) = shape.mention(shape.site(leaf)) else {
                    return Ok(None);
                };
                let at = self.source(level, self.site(level, leaf));
                match self.read_declared(level, mention.coordinate) {
                    Bound::Scheme(scheme, rebounds) => {
                        self.scheme_read(level, self.site(level, leaf), mention)?;
                        Some((
                            Instanced::Name(leaf),
                            Instancing::Scheme(scheme, rebounds),
                            at,
                        ))
                    }
                    Bound::Type(typed) => self
                        .unseen(typed)
                        .map(|instancing| (Instanced::Name(leaf), instancing, at)),
                }
            }
            Form::Lambda(node) => {
                let Some(body) = shape.site_of_body(node).and_then(|site| shape.nested(site))
                else {
                    return Ok(None);
                };
                match self.callable(body) {
                    Bound::Scheme(scheme, rebounds) => Some((
                        Instanced::Literal(body),
                        Instancing::Scheme(scheme, rebounds),
                        node.source,
                    )),
                    Bound::Type(_) => None,
                }
            }
            // One naming a parameter the load cannot name is refused where it is typed.
            Form::Member {
                node,
                list,
                operand,
                label,
            } => {
                let peeked = match self.peek(level, operand) {
                    None => self.typed_ahead(level, operand)?,
                    peeked => peeked,
                };
                match self.peeked_member_scheme(level, operand, peeked, label)? {
                    Some((scheme, None)) => Some((
                        Instanced::Member(node),
                        Instancing::Scheme(scheme, crate::scope::Rebounds::NONE),
                        node.source,
                    )),
                    Some(_) => None,
                    None => match self.unseen_read(peeked, label) {
                        // Its read is narrowed as any other member read's, which the run
                        // re-stamps by.
                        Some(instancing) => {
                            self.narrow(level, node, list)?;
                            Some((Instanced::Member(node), instancing, node.source))
                        }
                        None => None,
                    },
                }
            }
            _ => None,
        })
    }

    /// The static type a `LET` holding the member read `rhs` of the shape at `level` holds, where
    /// it reads a value member of a module the load cannot see: the read as a peek reads it, so a
    /// read of the binder is an instance site of that member ([`unseen`](Self::unseen)), recorded
    /// by its site. `None` for any other part.
    fn held_member(
        &mut self,
        level: ChainLevel,
        rhs: &'graph ExpressionPart<'graph>,
    ) -> Option<Interval> {
        let Form::Member { operand, label, .. } = of_part(self.chain[level].shape, rhs) else {
            return None;
        };
        let peeked = self.peek(level, operand);
        let peeked = peeked.or_else(|| self.held_part(level, operand));
        let Some(Instancing::Member { typed, .. }) = self.unseen_read(peeked, label) else {
            return None;
        };
        self.record_part(level, self.site(level, rhs), typed);
        Some(typed)
    }

    /// The static type of `operand`, a call or an `EVAL` an argument's member read reads, where the
    /// walk holds it in place: typed ahead of the read, so the read is an instance site as a read
    /// of a binder is, and kept for the read's own typing of it. `None` for any other part.
    fn typed_ahead(
        &mut self,
        level: ChainLevel,
        operand: &'graph ExpressionPart<'graph>,
    ) -> Result<Option<Interval>, ShapeError<'o>> {
        if !matches!(
            of_part(self.chain[level].shape, operand),
            Form::Call(..) | Form::Eval(_)
        ) {
            return Ok(None);
        }
        let site = self.site(level, operand);
        let typed = self.part(level, operand)?;
        self.chain[level].ahead.push(site);
        Ok(self
            .held_part(level, operand)
            .inspect(|held| debug_assert_eq!(*held, typed)))
    }

    /// The static type of `part` of the shape at `level` where the walk held it in place: the
    /// name its holder gives the type it carries. `None` for any other part, and before the walk
    /// types it.
    fn held_part(
        &self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Option<Interval> {
        self.held_type(level, self.site(level, part))
    }

    /// The static type of the part held in place at `site` of the shape at `level`, where the
    /// walk holds it there.
    pub(super) fn held_type(&self, level: ChainLevel, site: Site) -> Option<Interval> {
        let at = &self.chain[level];
        (at.givers.iter())
            .any(|(held, _, _)| *held == Address::Held(site))
            .then(|| at.parts.get(&site).map(|(typed, _)| *typed))
            .flatten()
    }

    /// What the member read `label` off an operand [peeked](Self::peeked) as `peeked` instances,
    /// where it reads a value member of a module the load cannot see: read off the operand as a
    /// peek reads it, never through the read's candidates. `None` for any other.
    fn unseen_read(&self, peeked: Option<Interval>, label: BinderSymbol) -> Option<Instancing<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let operand = peeked?;
        let SignatureMember {
            declared: DeclaredType::Type(declared),
            unpinned: None,
        } = signature_member(self, types, scratch, operand.upper, label)?
        else {
            return None;
        };
        self.unseen(member_read(self, types, scratch, operand, declared))
    }

    /// What `typed` instances, where it is the type of a value member of a module the load cannot
    /// see ([`judge::unseen_member`]) over the type a module binder carries, which may declare the
    /// member at a scheme: `None` for any other.
    fn unseen(&self, typed: Interval) -> Option<Instancing<'o>> {
        let (name, carried) = judge::unseen_member(self, self.types, typed.upper)
            .filter(|(_, carried)| judge::is_carried(self, self.types, *carried))?;
        Some(Instancing::Member {
            name,
            carried,
            typed,
        })
    }

    /// [`member_scheme`](Self::member_scheme) where the operand is [peeked](Self::peeked) as
    /// `peeked`: `None` for any other.
    fn peeked_member_scheme(
        &mut self,
        level: ChainLevel,
        operand: &'graph ExpressionPart<'graph>,
        peeked: Option<Interval>,
        name: BinderSymbol,
    ) -> Result<Option<(Scheme, Option<BinderSymbol>)>, ShapeError<'o>> {
        match peeked {
            Some(peeked) => self.member_scheme(level, operand, peeked.upper, name),
            None => Ok(None),
        }
    }

    /// The member read `ATTR <operand> <label>`, its label written bare, where it reads a quantified
    /// member: the member's scheme, beside the unpinned head parameter it names, if it names one.
    /// `upper` is the operand's static upper end: read without typing it where the operand is a
    /// name or a chain of member reads rooted at one ([`peeked`](Self::peeked)), else once the
    /// read's use has typed it.
    fn member_scheme(
        &mut self,
        level: ChainLevel,
        operand: &'graph ExpressionPart<'graph>,
        upper: Parametric,
        name: BinderSymbol,
    ) -> Result<Option<(Scheme, Option<BinderSymbol>)>, ShapeError<'o>> {
        Ok(match self.member_read(level, operand, upper, name)? {
            Some(SignatureMember {
                declared: DeclaredType::Scheme(scheme),
                unpinned,
            }) => Some((scheme, unpinned.map(BinderSymbol::Type))),
            _ => None,
        })
    }

    /// The member read `node` of member `label`, a quantified one whose scheme `member_scheme`
    /// gave: its instance wanted at `wanted`, recorded for the run. Refused where the scheme is over
    /// a head parameter the load cannot name.
    fn member_instance(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        label: BinderSymbol,
        (scheme, unpinned): (Scheme, Option<BinderSymbol>),
        wanted: Option<Parametric>,
    ) -> Result<Interval, ShapeError<'o>> {
        if let Some(parameter) = unpinned {
            return Err(ShapeError::UnpinnedMember {
                member: label,
                parameter,
                at: node.source,
            });
        }
        let ((typed, solution), question) =
            self.instantiate((scheme, crate::scope::Rebounds::NONE), wanted, node.source)?;
        if !self.unfilled {
            let solution = self.instance(level, solution, typed.upper, node.source);
            let site = self.node_site(level, node);
            self.record_instance_read(level, site, InstanceRead::Solved(solution));
            self.lay_instance(level, site, question, solution);
        }
        Ok(typed)
    }

    /// [`peeked`](Self::peeked) through the level's memo: each part is peeked once.
    fn peek(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Option<Interval> {
        let (site, gathering) = (self.site(level, part), self.open.last().copied());
        if let Some((peeked, noted)) = self.chain[level].peeks.get(&site) {
            debug_assert_eq!(
                *noted, gathering,
                "a hit notes into the gathering its miss did"
            );
            return *peeked;
        }
        let peeked = self.peeked(level, part);
        // A part held in place peeks once the walk has typed it, so a miss before is not kept.
        if peeked.is_some()
            || !matches!(
                of_part(self.chain[level].shape, part),
                Form::Call(..) | Form::Eval(_)
            )
        {
            self.chain[level].peeks.insert(site, (peeked, gathering));
        }
        peeked
    }

    /// The static type of `part`, a name or a chain of member reads rooted at one, read without
    /// typing it: a name's binder's, and a member read's as its rule gives it. `None` for any other
    /// part. Read through [`peek`](Self::peek), which memoizes it.
    fn peeked(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Option<Interval> {
        #[cfg(test)]
        count(|counts| counts.peeks += 1);
        let shape = self.chain[level].shape;
        match of_part(shape, part) {
            Form::Name(leaf) => {
                let mention = shape.mention(shape.site(leaf))?;
                self.read_declared(level, mention.coordinate).as_type()
            }
            Form::Member { operand, label, .. } => {
                let operand = self.peek(level, operand)?;
                match signature_member(self, self.types, self.scratch, operand.upper, label)? {
                    SignatureMember {
                        declared: DeclaredType::Type(declared),
                        unpinned: None,
                    } => Some(member_read(
                        self,
                        self.types,
                        self.scratch,
                        operand,
                        declared,
                    )),
                    _ => None,
                }
            }
            // A part held in place reads as its holder does, once typed.
            Form::Call(..) | Form::Eval(_) => self.held_part(level, part),
            _ => None,
        }
    }

    /// The type a quantified function argument at the slot `slot` of a callee whose group is
    /// bounded by `bounds` is wanted at: the group solved from the `others` first — each other slot
    /// beside the type the solve reads there ([`solved_from`](Self::solved_from)) — then `slot`
    /// read from above through it. A variable an earlier class than the slot's solves is taken as
    /// `fixed` gives it, which is empty where none is. Any other variable the slot shares with the
    /// others comes out one point the call reproduces: a closed one, one of a reproducible solve
    /// ([`SolveRecord::reproducible`](crate::type_lattice::SolveRecord::reproducible)), or the
    /// derived name a solve stored whole types ([`judge::stored_solve`]). One only the slot names
    /// is read through `[Never, bound]`. Refused where the others admit no solve at any binding,
    /// leave a shared variable open, or one sharing a variable with the slot is at most `Any` or
    /// never one type: an instance site is fixed only by arguments the text types. One a binding
    /// may make one type is taken as one, read from above, and handed back beside the type where
    /// its being none refuses, and the variables it leaves open then: the candidate's instance
    /// holds only where it is one, so a binding decides whether the call keeps it; so too where a
    /// binding may make one `Any`. Each of the `others` is its slot's position beside the slot,
    /// the type the solve reads there, whether it solves at a contribution the load does not know,
    /// and the upper end a binding may make `Any`, where one may.
    fn slot_wanted(
        &self,
        (scheme, bounds): (Scheme, &[KType]),
        slot: Parametric,
        others: &[Other],
        fixed: &[Option<Parametric>],
    ) -> Result<(Parametric, &'p [Unfixing<'p>]), Unsolved<'p>> {
        let (types, scratch) = (self.types, self.scratch);
        let names = |declared: Parametric, variable: usize| {
            types.references_quantifier(scratch, declared, variable)
        };
        let fixed = |variable: usize| fixed.get(variable).copied().flatten();
        let named = || {
            let mut named = BumpVec::new_in(scratch);
            named.extend((0..bounds.len()).filter(|variable| names(slot, *variable)));
            Unsolved::Open(named)
        };
        let mut pinned = BumpVec::with_capacity_in(bounds.len(), scratch);
        pinned.extend((0..bounds.len()).map(fixed));
        let mut declared = BumpVec::with_capacity_in(others.len(), scratch);
        let mut admitted = BumpVec::with_capacity_in(others.len(), scratch);
        let mut involved = BumpVec::with_capacity_in(others.len(), scratch);
        let mut carried = BumpVec::with_capacity_in(others.len(), scratch);
        // Each exactness the load leaves undecided that was taken as exact, where no refuses.
        let mut undecided = BumpVec::new_in(scratch);
        let exact = |interval: Interval| judge::exact_decided(self, types, scratch, interval).1;
        for (position, other, argument, unknown, any) in others.iter() {
            let open = |variable: usize| names(*other, variable) && fixed(variable).is_none();
            // One naming only fixed variables is admitted against them by the call, and says
            // nothing of the rest.
            if !(0..bounds.len()).any(open) {
                continue;
            }
            let shared = || {
                let mut shared = BumpVec::new_in(scratch);
                shared.extend((0..bounds.len()).filter(|v| open(*v) && names(slot, *v)));
                shared
            };
            // A binding making it `Any` leaves what it shares with the slot to the run.
            if let Some(upper) = any {
                let shared = shared();
                if !shared.is_empty() {
                    undecided.push(Unfixing {
                        question: Question::Same {
                            a: (*upper).into(),
                            b: Parametric::from(KType::ANY).into(),
                        },
                        when: true,
                        exact: false,
                        shared: shared.leak(),
                    });
                }
            }
            // One at most `Any`, or not one type, leaves what it shares with the slot to the run.
            let exactly = match *unknown {
                true => Some(false),
                false => exact(*argument),
            };
            if exactly != Some(true) {
                let shared = shared();
                match (shared.is_empty(), exactly) {
                    (true, Some(false)) => continue,
                    (false, Some(false)) => return Err(Unsolved::Open(shared)),
                    (false, _) => undecided.push(Unfixing {
                        question: Question::Same {
                            a: argument.lower.into(),
                            b: argument.upper.into(),
                        },
                        when: false,
                        exact: true,
                        shared: shared.leak(),
                    }),
                    (true, _) => {}
                }
            }
            declared.push(*other);
            admitted.push((*other, *argument));
            involved.push((*other, argument.upper));
            carried.push((*position, argument.upper));
        }
        let record = judge::class_step(types, scratch, bounds, &pinned, &involved, true);
        // A solve a run may solve otherwise is written over names as far as its report allows,
        // and otherwise stored whole: whether it solves is the binding's question, and each
        // variable the slot names, or names a piece of, is the derived name its solution types.
        if !record.reproducible() {
            let reported = (scheme, &pinned[..], &carried[..], true);
            let stored = judge::reported_solve(self, types, scratch, record, reported);
            let solved = stored.ok_or(Unsolved::Misfit)?;
            // Each variable is its stored solve's, a piece's base included.
            let mut chosen = BumpVec::with_capacity_in(bounds.len(), scratch);
            chosen.extend(
                (0..bounds.len())
                    .map(|variable| Interval::point(fixed(variable).unwrap_or(solved[variable]))),
            );
            self.pieces_wanted(scheme, slot, &mut chosen)?;
            let wanted =
                judge::read_points(
                    types,
                    scratch,
                    slot,
                    Side::Above,
                    &mut |variable| match variable {
                        Variable::Quantified { index, .. } => chosen.get(index).copied(),
                        _ => None,
                    },
                );
            return Ok((wanted, undecided.leak()));
        }
        let Some(solved) = record.solved else {
            // Only an argument meeting its slot at `Never` never fits; an imprecise one fixes
            // nothing.
            let misfit = (admitted.iter()).any(|(other, argument)| {
                judge::never_satisfied(self, types, scratch, *argument, *other)
            });
            return Err(match misfit {
                true => Unsolved::Misfit,
                false => named(),
            });
        };
        let solved = solved.intervals;
        let mut chosen = BumpVec::with_capacity_in(bounds.len(), scratch);
        let mut open = BumpVec::new_in(scratch);
        for (variable, bound) in bounds.iter().enumerate() {
            if let Some(to) = fixed(variable) {
                chosen.push(Interval::point(to));
                continue;
            }
            // Never `intervals`' answer for a variable no other slot names: it reads as the bound.
            if !declared.iter().any(|other| names(*other, variable)) {
                chosen.push(Interval::within(*bound));
                continue;
            }
            let interval = solved[variable];
            if names(slot, variable) {
                match exact(interval) {
                    Some(true) => {}
                    Some(false) => open.push(variable),
                    None => undecided.push(Unfixing {
                        question: Question::Same {
                            a: interval.lower.into(),
                            b: interval.upper.into(),
                        },
                        when: false,
                        exact: true,
                        shared: scratch.alloc_slice_copy(&[variable]),
                    }),
                }
            }
            chosen.push(interval);
        }
        if !open.is_empty() {
            return Err(Unsolved::Open(open));
        }
        self.pieces_wanted(scheme, slot, &mut chosen)?;
        // Each of the group's own variables at its chosen point: a substitution, which commutes.
        let wanted =
            judge::read_points(
                types,
                scratch,
                slot,
                Side::Above,
                &mut |variable| match variable {
                    Variable::Quantified { index, .. } => chosen.get(index).copied(),
                    _ => None,
                },
            );
        Ok((wanted, undecided.leak()))
    }

    /// Want each piece variable of `scheme`'s group that `slot` names at the piece of its base's
    /// choice in `chosen`, whatever class solves the base: no class solves a piece, which is
    /// pinned off its base. `Open` naming the base where its choice is no one type, or the piece
    /// where the base has none.
    fn pieces_wanted(
        &self,
        scheme: Scheme,
        slot: Parametric,
        chosen: &mut [Interval],
    ) -> Result<(), Unsolved<'p>> {
        let (types, scratch) = (self.types, self.scratch);
        let group = scheme.group(types);
        let open = |variable: usize| {
            let mut open = BumpVec::new_in(scratch);
            open.push(variable);
            Unsolved::Open(open)
        };
        for variable in 0..chosen.len() {
            let Some((of, step)) = group.piece_of(variable) else {
                continue;
            };
            if !types.references_quantifier(scratch, slot, variable) {
                continue;
            }
            let base = chosen[of];
            if judge::exact_decided(self, types, scratch, base).1 != Some(true) {
                return Err(open(of));
            }
            let Ok(piece) = judge::piece_of(self, types, scratch, base.upper, step);
            chosen[variable] = Interval::point(piece.ok_or_else(|| open(variable))?);
        }
        Ok(())
    }

    /// The variables of the slot at `position` of the candidate `shape` that a class before that
    /// slot's solves, each solved as the call solves it: class by class, from each earlier class's
    /// solving slots, `solving`, at their contributions the load knows among `contributions`,
    /// pinned to what the classes before it solved: closed where that solve is reproducible
    /// ([`SolveRecord::reproducible`](crate::type_lattice::SolveRecord::reproducible)), else the
    /// derived name a solve stored whole types ([`judge::stored_solve`]). `None` for every other
    /// variable, and empty where there is none. `Misfit` where those contributions never admit at
    /// any binding, since the call then never runs; `Open` naming a variable a slot that solves it
    /// reads no contribution at — an instance argument's, or an argument at most `Any`. Beside
    /// them, each contribution a binding may make `Any`, which leaves what it shares open then.
    fn solved_earlier(
        &self,
        shape: DeclaredType<Parametric>,
        solving: &[bool],
        position: usize,
        contributions: &[Contribution<'o>],
    ) -> Result<(&'p [Option<Parametric>], BumpVec<'p, Unfixing<'p>>), Unsolved<'p>> {
        let (types, scratch) = (self.types, self.scratch);
        let mut anys = BumpVec::new_in(scratch);
        let DeclaredType::Scheme(scheme) = shape else {
            return Ok((&[], anys));
        };
        let mut slots = BumpVec::new_in(scratch);
        slots.extend(scheme_slots(scheme, types));
        let view = shape.view(types);
        let bounds = view.group.bounds;
        let TypeNode::ExpressionShape { classes, .. } = view.body else {
            unreachable!("a candidate's shape is an expression shape")
        };
        let class = |slot: usize| classes.get(slot);
        let names = |slot: usize, variable: usize| {
            types.references_quantifier(scratch, slots[slot], variable)
        };
        let earlier = |slot: usize| class(slot) < class(position);
        let mut shared = BumpVec::new_in(scratch);
        shared.extend((0..bounds.len()).filter(|variable| {
            names(position, *variable)
                && (0..slots.len()).any(|slot| earlier(slot) && names(slot, *variable))
        }));
        if shared.is_empty() {
            return Ok((&[], anys));
        }
        let open = |slot: usize| {
            let mut open = BumpVec::new_in(scratch);
            open.extend(shared.iter().copied().filter(|v| names(slot, *v)));
            Unsolved::Open(open)
        };
        // Each earlier class in order, in a collector of its own pinned to what the classes before
        // it solved, as `admit_by_class` admits the call. Only the shared variables are pinned: a
        // variable these slots name beside them may take contributions from slots skipped here.
        let first = |variable: usize| {
            (0..slots.len())
                .filter(|slot| names(*slot, variable))
                .map(class)
                .min()
        };
        let mut earlier_classes = BumpVec::new_in(scratch);
        earlier_classes.extend((0..slots.len()).filter(|slot| earlier(*slot)).map(class));
        earlier_classes.sort_unstable();
        earlier_classes.dedup();
        let mut fixed = BumpVec::with_capacity_in(bounds.len(), scratch);
        fixed.resize(bounds.len(), None);
        for current in earlier_classes.iter().copied() {
            let mut involved = BumpVec::new_in(scratch);
            let mut carried = BumpVec::new_in(scratch);
            let mut unknown = None;
            for slot in 0..slots.len() {
                if !(class(slot) == current
                    && solving[slot]
                    && shared.iter().any(|v| names(slot, *v)))
                {
                    continue;
                }
                let contribution = match contributions[slot] {
                    Contribution::Closed(contribution) => contribution.into(),
                    Contribution::Rigid { value, .. } => {
                        // A binding making its upper end `Any` leaves it no contribution unless
                        // its ends are one type, opaque; the load asks of the upper end alone, so
                        // such a call is at most *maybe*.
                        if judge::spelled_point(value).is_none() {
                            let Unsolved::Open(open) = open(slot) else {
                                unreachable!("a slot's variables are open")
                            };
                            anys.push(Unfixing {
                                question: Question::Same {
                                    a: value.upper.into(),
                                    b: Parametric::from(KType::ANY).into(),
                                },
                                when: true,
                                exact: false,
                                shared: open.leak(),
                            });
                        }
                        value.upper
                    }
                    // Any slot that contributes nothing stops the solve here.
                    Contribution::Unsolving | Contribution::Unread | Contribution::Carried => {
                        unknown = Some(slot);
                        break;
                    }
                };
                involved.push((slots[slot], contribution));
                carried.push((slot, contribution));
            }
            if involved.is_empty() && unknown.is_none() {
                continue;
            }
            // The contributions known before an unknown one are still admitted: a failure there
            // that a run reproduces never admits at any binding.
            let record = judge::class_step(types, scratch, bounds, &fixed, &involved, false);
            let solution = match (record.solved, record.reproducible(), unknown) {
                (None, true, _) => return Err(Unsolved::Misfit),
                (_, _, Some(slot)) => return Err(open(slot)),
                (Some(solved), true, None) => solved.types,
                // A solve a run may solve otherwise is written over names as far as its report
                // allows, and otherwise stored whole.
                (_, false, None) => {
                    let reported = (scheme, &fixed[..], &carried[..], false);
                    judge::reported_solve(self, types, scratch, record, reported)
                        .ok_or(Unsolved::Misfit)?
                }
            };
            for variable in shared.iter().copied() {
                if first(variable) == Some(current) {
                    fixed[variable] = Some(solution[variable]);
                }
            }
        }
        Ok((scratch.alloc_slice_fill_iter(fixed.iter().copied()), anys))
    }

    /// The slots `shape`'s solve reads: [`solving_slots`], which every walk read of them goes
    /// through.
    fn solving(&self, shape: DeclaredType<Parametric>) -> &'p [bool] {
        #[cfg(test)]
        count(|counts| counts.solving_reads += 1);
        solving_slots(self.types, self.scratch, shape)
    }

    /// What a shape's solve reads at each slot, where `solving` is the slots it solves from
    /// ([`solving`](Self::solving)): a slot that solves, whose argument contributes, exactly that
    /// argument's upper end — the call solves from that type — and every other slot its argument's
    /// static type. `contributions` past its end contribute nothing.
    fn solved_from(
        &self,
        solving: &[bool],
        arguments: &[Interval],
        contributions: &[Contribution<'o>],
    ) -> &'p [Interval] {
        let scratch = self.scratch;
        let mut read = BumpVec::with_capacity_in(arguments.len(), scratch);
        read.extend(arguments.iter().enumerate().map(|(position, argument)| {
            let solves = solving.get(position) == Some(&true);
            let contributed = solves
                && contributions
                    .get(position)
                    .is_some_and(|each| each.contributes());
            let argument = *argument;
            match contributed {
                true => Interval::point(argument.upper),
                false => argument,
            }
        }));
        read.leak()
    }

    /// The instance each of `sites`, the instance arguments of a use whose arguments' static types
    /// are `arguments` and whose contributions are `contributions`, takes at a candidate whose
    /// registered shape is `shape`, solving from `solving`: wanted at its slot's type, read through
    /// the candidate's group solved from its other arguments where it has one, each as the solve
    /// reads it ([`solved_from`](Self::solved_from)) — a variable a class before the slot's solves
    /// taken from that class's solving slots at their contributions, as the call solves it, class
    /// by class. Beside them, in the order the walk asks, each check a binding decides: whether an
    /// interval is one type, its being none leaving the slot unfixed
    /// ([`slot_wanted`](Self::slot_wanted)), and whether an instance lies under a slot. Refused where the load does
    /// not know the shape or makes no instance; `None` where the other arguments do not fit their
    /// slots, which the judge refuses.
    fn instances(
        &self,
        shape: Option<DeclaredType<Parametric>>,
        solving: &[bool],
        sites: &[InstanceArgument<'graph, 'o>],
        arguments: &[Interval],
        contributions: &[Contribution<'o>],
    ) -> Result<MadeAt<'p, 'o>, Option<ShapeError<'o>>> {
        let (types, scratch) = (self.types, self.scratch);
        let mut slots = BumpVec::new_in(scratch);
        let Some(shape) = shape else {
            return Err(Some(self.site_unfixed(&sites[0])));
        };
        let (scheme, bounds, quantifiers) = match shape {
            DeclaredType::Type(shape) => {
                slots.extend(shape_slots(shape, types));
                (None, &[][..], &[][..])
            }
            DeclaredType::Scheme(scheme) => {
                slots.extend(scheme_slots(scheme, types));
                let group = scheme.group(types);
                (Some(scheme), group.bounds, group.names)
            }
        };
        let read = self.solved_from(solving, arguments, contributions);
        let mut others = BumpVec::with_capacity_in(slots.len(), scratch);
        for (position, slot) in slots.iter().enumerate() {
            if !sites.iter().any(|site| site.position == position) {
                let unknown = solving.get(position) == Some(&true)
                    && !(contributions.get(position)).is_some_and(|each| each.contributes());
                // A binding may make an upper end a solve reads `Any`, which no static one is.
                let upper = arguments[position].upper;
                let any = (solving.get(position) == Some(&true) && !unknown)
                    .then_some(upper)
                    .filter(|upper| judge::static_of(types, *upper).is_none());
                let read = read[position];
                others.push((position, *slot, read, unknown, any));
            }
        }
        let mut made = BumpVec::with_capacity_in(sites.len(), scratch);
        let mut checks = BumpVec::new_in(scratch);
        for site in sites.iter() {
            let slot = slots[site.position];
            let wanted = if let (Some(scheme), false) = (scheme, bounds.is_empty()) {
                let fixed = self.solved_earlier(shape, solving, site.position, contributions);
                let wanted = |(fixed, mut anys): (_, BumpVec<'p, Unfixing<'p>>)| {
                    let (wanted, open) =
                        self.slot_wanted((scheme, bounds), slot, &others, fixed)?;
                    anys.extend(open.iter().copied());
                    Ok((wanted, anys))
                };
                match fixed.and_then(wanted) {
                    Ok((wanted, open)) => {
                        // Answered so, it leaves the variables it shares with the slot open.
                        checks.extend(open.iter().map(|unfixing| Check {
                            question: unfixing.question,
                            when: unfixing.when,
                            exact: unfixing.exact,
                            refusal: ShapeError::Unfixed {
                                variables: collect(
                                    self.lay,
                                    unfixing.shared.iter().map(|index| quantifiers[*index]),
                                ),
                                wanted: None,
                                at: site.at,
                            },
                        }));
                        wanted
                    }
                    Err(Unsolved::Misfit) => return Err(None),
                    Err(Unsolved::Open(open)) => {
                        return Err(Some(ShapeError::Unfixed {
                            variables: collect(
                                self.lay,
                                open.iter().map(|index| quantifiers[*index]),
                            ),
                            wanted: None,
                            at: site.at,
                        }));
                    }
                }
            } else {
                slot
            };
            match site.instancing {
                Instancing::Scheme(scheme, rebounds) => {
                    let (instance, asked) =
                        self.instantiate((scheme, rebounds), Some(wanted), site.at)?;
                    made.push(instance);
                    // Undecided whether the slot is a function type, the candidate is at most
                    // *maybe*: no instance is made at the load.
                    if let Some(asked) = asked {
                        checks.extend(asked.function.map(|question| Check {
                            question,
                            when: false,
                            exact: true,
                            refusal: asked.unfixed,
                        }));
                        checks.extend(asked.questions.iter().map(|question| Check {
                            question: *question,
                            when: false,
                            exact: false,
                            refusal: asked.none,
                        }));
                    }
                }
                Instancing::Member {
                    name,
                    carried,
                    typed,
                } => {
                    let (typed, asked) =
                        self.member_made((name, carried, typed), Some(wanted), site.at)?;
                    // A member's solution is its binding's: what it holds is the type it is
                    // wanted at, which the run instances it under.
                    made.push((typed, scratch.alloc_slice_copy(&[wanted])));
                    checks.extend(asked.map(|(question, refusal)| Check {
                        question,
                        when: false,
                        exact: false,
                        refusal,
                    }));
                }
            }
        }
        Ok((made.leak(), checks.leak()))
    }

    /// The refusal of the instance argument `site` where nothing is wanted of it: `Unfixed`, naming
    /// a scheme's whole group, or a member's under its binding.
    fn site_unfixed(&self, site: &InstanceArgument<'graph, 'o>) -> ShapeError<'o> {
        match site.instancing {
            Instancing::Scheme(scheme, _) => self.unfixed(scheme, None, site.at),
            Instancing::Member { name, carried, .. } => ShapeError::MemberUninstanced {
                name,
                carried,
                wanted: None,
                at: site.at,
            },
        }
    }

    /// The instance of the value member `name` of a module the load cannot see, which carries
    /// `carried`, read at `typed`, at an instance site at `at` wanted at `wanted`
    /// ([`judge::member_instance`]): its static type, the read's lower end below the instance's
    /// type, beside the question whether it has one there and the refusal of a binding that
    /// answers no, where a binding decides it. Refused where no binding gives it one.
    fn member_made(
        &self,
        member: (ValueSymbol, Parametric, Interval),
        wanted: Option<Parametric>,
        at: SourceRef,
    ) -> Result<(Interval, Option<(Question<'p>, ShapeError<'o>)>), ShapeError<'o>> {
        let (typed, (question, rigid, refusal)) = self.member_asked(member, wanted, at);
        if rigid == Some(Answer::Bool(false)) {
            return Err(refusal);
        }
        Ok((typed, rigid.is_none().then_some((question, refusal))))
    }

    /// [`member_made`](Self::member_made)'s instance, beside the question whether there is one,
    /// its door's answer and the refusal where it is no: an instance unknown where it is no.
    fn member_asked(
        &self,
        (name, carried, typed): (ValueSymbol, Parametric, Interval),
        wanted: Option<Parametric>,
        at: SourceRef,
    ) -> (Interval, (Question<'p>, Option<Answer>, ShapeError<'o>)) {
        let (types, scratch) = (self.types, self.scratch);
        let refusal = ShapeError::MemberUninstanced {
            name,
            carried,
            wanted,
            at,
        };
        let (question, rigid, instance) =
            judge::member_instance(self, types, scratch, (name, carried), wanted);
        let typed = instance.map_or_else(unknown, |upper| Interval {
            lower: typed.lower,
            upper,
        });
        (typed, (question, rigid, refusal))
    }

    /// For each of `sites` that is a member of a module the load cannot see, in argument order,
    /// the question whether the binding's module declares it at a type rather than a scheme: a
    /// member read as it is, which candidates wanting it at different types all take.
    fn members_plain(&self, sites: &[InstanceArgument<'graph, 'o>]) -> &'p [Question<'p>] {
        let (types, scratch) = (self.types, self.scratch);
        let mut plain = BumpVec::new_in(scratch);
        for site in sites {
            if let Instancing::Member { name, carried, .. } = site.instancing {
                let (question, _, _) =
                    judge::member_instance(self, types, scratch, (name, carried), None);
                plain.push(question);
            }
        }
        plain.leak()
    }

    /// The static type of the value member `name` of a module the load cannot see, which carries
    /// `carried`, read at `typed` at `site` of the shape at `level`, an instance site wanted at
    /// `wanted`: its
    /// instance there ([`member_made`](Self::member_made)), the read recorded for the run to
    /// instance, and the question whether it has one laid for a binding to answer.
    fn member_instanced(
        &mut self,
        level: ChainLevel,
        site: Site,
        (name, carried, typed): (ValueSymbol, Parametric, Interval),
        wanted: Option<Parametric>,
        at: SourceRef,
    ) -> Result<Interval, ShapeError<'o>> {
        let (instance, (question, rigid, refusal)) =
            self.member_asked((name, carried, typed), wanted, at);
        let mut chain = self.refusals(level, site, SiteLayout::MemberInstance);
        let role = |refusal| AskRole::Defined { refusal };
        chain.refuses(role, question, rigid, refusal)?;
        if !self.unfilled {
            let read = InstanceRead::Member {
                name,
                carried,
                wanted: wanted.map_or(MemberWanted::Nothing, MemberWanted::At),
            };
            self.record_instance_read(level, site, read);
            self.lay_refusals(chain);
        }
        Ok(instance)
    }

    /// `Unfixed` for the quantified function typed by `scheme` at `at`, naming its whole group.
    fn unfixed(&self, scheme: Scheme, wanted: Option<Parametric>, at: SourceRef) -> ShapeError<'o> {
        ShapeError::Unfixed {
            variables: collect(self.lay, scheme.group(self.types).names.iter().copied()),
            wanted,
            at,
        }
    }

    /// Refuse a callable body whose static type can never satisfy its declared return — every call
    /// of it would fault on its contract — and lay that check as a binding's
    /// ([`SiteRule::ReturnCheck`]).
    fn returns(&mut self, level: ChainLevel) -> Result<(), ShapeError<'o>> {
        let at = &self.chain[level];
        let shape = at.shape;
        if shape.kind() != ShapeKind::Callable || shape.body().is_empty() {
            return Ok(());
        }
        let Some(ret) = self.in_body(level, Part::Return) else {
            return Ok(());
        };
        let last = shape.body().len() - 1;
        let body = self.statement_at(level, last);
        let (types, scratch) = (self.types, self.scratch);
        // A return declared at a type that erases what it holds, or at `Module`, is refused, naming
        // the type the load gives the body where it erases nothing.
        if let Some(written) = judge::static_of(types, ret) {
            let at = (shape.form()).map_or(shape.body()[last].source, |form| {
                crate::scope::role_source(form, crate::parse::Role::TypeExpression)
            });
            if crate::values::erasing(types, scratch, written) {
                let hint = judge::static_of(types, body.upper)
                    .filter(|upper| !crate::values::erasing(types, scratch, *upper))
                    .filter(|upper| *upper != KType::NEVER);
                return Err(ShapeError::Erasing {
                    written,
                    binder: crate::scope::ErasingBinder::Return,
                    hint,
                    at,
                });
            }
            if written == KType::EMPTY_SIGNATURE {
                return Err(ShapeError::ModuleReturn {
                    binder: crate::scope::ErasingBinder::Return,
                    at,
                });
            }
        }
        // A body that never arrives returns nothing to check.
        if judge::is(self, types, scratch, body.upper, KType::NEVER) {
            return Ok(());
        }
        let statement = &shape.body()[last];
        let site = self.node_site(level, statement);
        let mut chain = self.refusals(level, site, SiteLayout::ReturnCheck);
        self.scan_arrives(chain.scan(), &[body.upper]);
        let refused = NeverSatisfied {
            value: body,
            wanted: ret,
        };
        let refusal = ShapeError::ReturnNeverSatisfied {
            refused,
            at: statement.source,
        };
        let rigid = judge::never_satisfies_decided(self, types, scratch, body, ret);
        // Worded through the opaque read where the body is opaque, where a binding may refuse it.
        if rigid != Some(Answer::Satisfiable) {
            let noted = chain.arm(self.opaque_statement(level, statement, refusal));
            let opaque = Question::Under {
                a: Parametric::from(KType::ANY_VALUE),
                b: body.lower,
            };
            let opaque_now = judge::rigid(self, types, scratch, &opaque);
            chain.ask(AskRole::Noted { noted }, opaque, opaque_now);
        }
        let question = Question::NeverSatisfies {
            value: body,
            wanted: ret,
        };
        let role = |refusal| AskRole::Unsatisfiable { refusal };
        chain.refuses(role, question, rigid, refusal)?;
        self.lay_refusals(chain);
        Ok(())
    }

    /// The static type of the part `part` of the shape at `level`, wanted at no type.
    fn part(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Result<Interval, ShapeError<'o>> {
        self.part_at(level, part, None)
    }

    /// The static type of the part `part` of the shape at `level`, wanted at `wanted`, recorded by
    /// its site.
    fn part_at(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
        wanted: Option<Parametric>,
    ) -> Result<Interval, ShapeError<'o>> {
        // A part typed ahead of the member read reading it is typed once ([`typed_ahead`]).
        let site = self.site(level, part);
        if let Some(at) = self.chain[level]
            .ahead
            .iter()
            .position(|ahead| *ahead == site)
            && let Some((typed, _)) = self.chain[level].parts.get(&site).copied()
        {
            self.chain[level].ahead.swap_remove(at);
            return Ok(typed);
        }
        let shape = self.chain[level].shape;
        let form = of_part(shape, part);
        let typed = self.form(level, form, wanted)?;
        let typed = self.viewed_tree(level, form, Written::Part(self.site(level, part)), typed)?;
        self.record_part(level, self.site(level, part), typed);
        Ok(typed)
    }

    /// The static type of the statement `node` of the shape at `level`, wanted at `wanted`.
    fn node(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        wanted: Option<Parametric>,
    ) -> Result<Interval, ShapeError<'o>> {
        let shape = self.chain[level].shape;
        let form = of_node(shape, node);
        let typed = self.form(level, form, wanted)?;
        self.viewed_tree(
            level,
            form,
            Written::Node(self.node_site(level, node)),
            typed,
        )
    }

    /// `typed`, the static type of a call, ascription, `EVAL` or member read at `site` of the shape
    /// at `level` the evaluator reads as `form`, [as its binder holds it](Self::viewed_whole): a
    /// call, an `EVAL` or a `:|` of a module that no `LET` binds whole is held in place, its own
    /// binder, so typed as a `LET` binder's right-hand side is and then held
    /// ([`hold_in_place`](Self::hold_in_place)). An annotated binder holds its right-hand side
    /// retyped to the annotation, whose hold pins it, so it names nothing here.
    fn viewed_tree(
        &mut self,
        level: ChainLevel,
        form: Form<'graph>,
        written: Written,
        typed: Interval,
    ) -> Result<Interval, ShapeError<'o>> {
        let held = self.held_in_place(level, form, written, typed);
        let shape = self.chain[level].shape;
        let named = match held {
            Some((site, _)) => Some(BinderAt::Held(site)),
            None => (self.binding_whole(level, written))
                .filter(|slot| shape.annotation(*slot).is_none())
                .map(BinderAt::Slot),
        };
        let viewed = self.viewed_whole(level, form, written, typed, named)?;
        let Some((site, source)) = held else {
            return Ok(viewed);
        };
        let tree = self.tree_form(trees::Scope::Chain(level), form, written, named)?;
        Ok(self.hold_in_place(level, (site, source), viewed, tree))
    }

    /// The site of the call, `EVAL` or `:|` `form`, written as `written` in the shape at `level`
    /// and of static type `typed`, beside its source, where it is held in place: a part of a
    /// module no `LET` binds whole.
    fn held_in_place(
        &self,
        level: ChainLevel,
        form: Form<'graph>,
        written: Written,
        typed: Interval,
    ) -> Option<(Site, SourceRef)> {
        let (
            Written::Part(site),
            Form::Call(node, _) | Form::Eval(node) | Form::Ascribe(node, Ascription::Opaque),
        ) = (written, form)
        else {
            return None;
        };
        (!self.unfilled
            && self.holds_whole(form, typed)
            && self.binding_whole(level, written).is_none())
        .then_some((site, node.source))
    }

    /// Whether `form`, of static type `typed`, is what a holder holds whole, a `LET` binder's
    /// right-hand side or a part held in place alike: a call, an `EVAL` or a `:|` of a module
    /// type ([`holds_module`](Self::holds_module)), whose module the run builds.
    fn holds_whole(&self, form: Form<'graph>, typed: Interval) -> bool {
        matches!(
            form,
            Form::Call(..) | Form::Eval(_) | Form::Ascribe(_, Ascription::Opaque)
        ) && self.holds_module(typed)
    }

    /// `typed`, the static type of the [part held in place](Self::held_in_place) at `site` of the
    /// shape at `level`, at `source`, with content `tree`: held through the door a `LET` binder's
    /// holder is, and recorded held where its tree is open or its type is not closed, so a leaf
    /// on it, or a path a `:|` view's rule reads through it, has a slot to read.
    fn hold_in_place(
        &mut self,
        level: ChainLevel,
        (site, source): (Site, SourceRef),
        typed: Interval,
        tree: Tree<'o>,
    ) -> Interval {
        let unknown = Unknown {
            segment: self.chain[level].shape.segment(),
            at: Address::Held(site),
        };
        let held = self.held_at(unknown, Carrier::Written(source), typed, tree);
        if !tree.closed() || judge::static_of(self.types, held.upper).is_none() {
            let content = Some((tree, site));
            self.settle_binder(level, Address::Held(site), held, content, BoundBy::Held);
        }
        held
    }

    /// `typed`, the static type of a call, ascription, `EVAL` or member read at `site` of the shape
    /// at `level` the evaluator reads as `form`, held whole by the binder `named` where one holds
    /// it, where its tree is a view or a header: exactly the view's signature over a closed tree
    /// and the header's carried type over a closed header. A view a binder holds, at a closed
    /// application or one written over names, or a `:|` writes in place at a closed application,
    /// is otherwise the view rule over its shown application, and at most the application where
    /// the rule does not type it; a `:|` in place at an application over names is as written.
    /// Any other call, ascription or `EVAL` the run retypes by its fit that a binder holds whole
    /// is pinned at the paths through that binder
    /// ([`bound_at_its_paths`](Self::bound_at_its_paths)). Any other part's, or one that can never
    /// be a module's, as it is.
    fn viewed_whole(
        &mut self,
        level: ChainLevel,
        form: Form<'graph>,
        written: Written,
        typed: Interval,
        named: Option<BinderAt>,
    ) -> Result<Interval, ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        // An `EVAL`'s value is retyped by its fit, as a call's is, and is never a view.
        if let Form::Eval(_) = form {
            return self.bound_at_its_paths(level, named, typed);
        }
        // The kind asks whether the value is a module's at every binding, to build its tree.
        if !matches!(
            form,
            Form::Call(..) | Form::Apply(_) | Form::Ascribe(..) | Form::Member { .. }
        ) || judge::kind_above(self, types, scratch, typed.upper) != KKind::Signature
        {
            return Ok(typed);
        }
        // The binder holding the part whole keys a leaf its tree falls back to.
        let tree = self.tree_form(trees::Scope::Chain(level), form, written, named)?;
        // A closed header is exactly the type the load computed for it with the run's own fit.
        if let Tree::Retyped { carried, .. } = tree
            && tree.closed()
        {
            return Ok(Interval::point(carried));
        }
        let Tree::View { application, .. } = tree else {
            // A member read is pinned where its rule reads it ([`read_through_paths`]).
            if matches!(form, Form::Member { .. }) {
                return Ok(typed);
            }
            return self.bound_at_its_paths(level, named, typed);
        };
        // A closed application's view the load builds is exactly its signature.
        let closed_application = judge::static_of(types, application);
        if closed_application.is_some()
            && let Some(built) =
                (self.applying().view_of(tree, written.site())?).and_then(|viewed| viewed.built)
        {
            return Ok(Interval::point(built.view.into()));
        }
        // A `:|` in place at an application over names is typed as written.
        if closed_application.is_none() && named.is_none() {
            return Ok(typed);
        }
        // A view a binder holds, or a `:|` writes in place, is the view rule over its shown
        // application, at every binding.
        let root = match named {
            Some(at) => Some(Root::Binder(Binder {
                body: self.chain[level].shape.segment(),
                at,
            })),
            None if matches!(form, Form::Ascribe(..)) => {
                let site = written.site();
                let statement = self.statement_holding(level, site) as u32;
                Some(Root::Inline {
                    body: self.chain[level].shape.segment(),
                    site,
                    statement,
                })
            }
            None => None,
        };
        if let Some(root) = root
            && let Some(shown) = self.shown_application(level, root, tree, application)?
        {
            let operands = [DeclaredType::Type(shown), DeclaredType::Type(application)];
            if let Ok(Some(view)) = judge::ruled_one(self, types, scratch, Rule::View, &operands) {
                return Ok(Interval::point(view));
            }
        }
        // A held view the rule does not type is at most its application, pinned at its paths.
        let Some(application) = closed_application else {
            return self.bound_at_its_paths(level, named, typed);
        };
        // A `:|` the rule does not type is read off its operand's tree, by the names it reads
        // through.
        if matches!(form, Form::Ascribe(..)) {
            self.note_named_of(tree);
        }
        // Narrowed to the application through the meet rule, which a binding meets.
        let narrows = judge::is(self, types, scratch, typed.lower, KType::NEVER)
            && !judge::judged_point(self, types, scratch, typed);
        Ok(
            match narrows.then(|| judge::met(self, types, scratch, application.into(), typed.upper))
            {
                Some(Ok(met)) => under(met),
                _ => typed,
            },
        )
    }

    /// The application a view at `application` (closed, or written over names) of the tree
    /// `tree`, held by `root` in the shape at `level` — a binder, or the `:|` writing it in
    /// place — shows: `application` where it is closed and pins every head parameter, else pinned
    /// at the path through the root for each it leaves unpinned, a class over the view's own
    /// tree. `None` where a path is out of reach.
    fn shown_application(
        &mut self,
        level: ChainLevel,
        root: Root,
        tree: Tree<'o>,
        application: Parametric,
    ) -> Result<Option<Parametric>, ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        if judge::static_of(types, application)
            .is_some_and(|closed| crate::scope::shown_view(types, scratch, closed).is_some())
        {
            return Ok(Some(application));
        }
        let view = matches!(root, Root::Inline { .. }).then_some(tree);
        let pinned = self.pinned(level, root, &[], application, view)?;
        Ok(pinned.map(|(signature, pins)| types.signature_apply(scratch, signature, &pins)))
    }

    /// The binder whose whole right-hand side the part `written` of the shape at `level` is.
    fn binding_whole(&self, level: ChainLevel, written: Written) -> Option<Slot> {
        let shape = self.chain[level].shape;
        match written {
            Written::Part(site) => (0..shape.slots() as u32)
                .map(Slot)
                .find(|slot| (shape.rhs(*slot)).is_some_and(|part| self.site(level, part) == site)),
            Written::Node(_) => None,
        }
    }

    /// `typed`, the static type of the value the run retypes by its fit that the binder `named` of
    /// the shape at `level` holds whole, pinned at the paths through that binder
    /// ([`at_its_paths`](Self::at_its_paths)). A value written in place has no binder for the run
    /// to read its paths through, so it stays as it is.
    fn bound_at_its_paths(
        &mut self,
        level: ChainLevel,
        named: Option<BinderAt>,
        typed: Interval,
    ) -> Result<Interval, ShapeError<'o>> {
        let Some(at) = named else {
            return Ok(typed);
        };
        let binder = Binder {
            body: self.chain[level].shape.segment(),
            at,
        };
        self.at_its_paths(level, Root::Binder(binder), &[], typed.upper, typed)
    }

    /// The static type of a node or part the evaluator reads as `form`, wanted at `wanted`. A
    /// quantified `FN` written here is an instance site, born as the instance `wanted` fixes; at a
    /// call's head it is read by [`head`](Self::head).
    fn form(
        &mut self,
        level: ChainLevel,
        form: Form<'graph>,
        wanted: Option<Parametric>,
    ) -> Result<Interval, ShapeError<'o>> {
        let shape = self.chain[level].shape;
        Ok(match form {
            Form::Leaf(part) => self.leaf(level, part, wanted)?,
            Form::Name(part) => self.name(level, part, wanted)?,
            Form::Block(nested) => {
                (self.block(level, nested, Entering::Plain)?).unwrap_or_else(unknown)
            }
            Form::Lambda(node) => {
                let site = shape.site_of_body(node);
                match site.and_then(|site| Some((site, shape.nested(site)?))) {
                    Some((site, body)) => match self.callable(body) {
                        Bound::Type(typed) => typed,
                        Bound::Scheme(scheme, rebounds) => {
                            let ((typed, solution), question) =
                                self.instantiate((scheme, rebounds), wanted, node.source)?;
                            if !self.unfilled {
                                let solution =
                                    self.instance(level, solution, typed.upper, node.source);
                                self.fix_born_instance(body, InstanceRead::Solved(solution));
                                self.lay_instance(level, site, question, solution);
                            }
                            typed
                        }
                    },
                    None => unknown(),
                }
            }
            Form::Declaration => Interval::point(KType::NULL.into()),
            Form::Ascribe(node, mode) => self.ascribe(level, node, mode)?,
            Form::Eval(node) => self.eval(level, node)?,
            Form::Except(node) => self.excepted(level, node)?,
            Form::Using(node) => self.using(level, node)?,
            Form::Match { node, under } => self.matched(level, node, under)?,
            Form::Member {
                node,
                list,
                operand,
                label,
            } => {
                // An operand held in place is typed ahead of the read, so the read is typed as a
                // read of a binder is.
                let ahead = self.chain[level].ahead.len();
                let peeked = match self.peek(level, operand) {
                    None => self.typed_ahead(level, operand)?,
                    peeked => peeked,
                };
                let scheme = self.peeked_member_scheme(level, operand, peeked, label)?;
                match scheme {
                    Some(scheme) => {
                        self.chain[level].ahead.truncate(ahead);
                        self.member_instance(level, node, label, scheme, wanted)?
                    }
                    None => {
                        let typed = self.narrow(level, node, list)?;
                        // An operand `peeked` cannot read is typed by the read's use.
                        let site = self.site(level, operand);
                        let operand_type = (peeked.is_none())
                            .then(|| self.part_type(level, site))
                            .flatten()
                            .map(|typed| typed.upper);
                        let scheme = match operand_type {
                            Some(upper) => self.member_scheme(level, operand, upper, label)?,
                            None => None,
                        };
                        match scheme {
                            Some(scheme) => {
                                self.member_instance(level, node, label, scheme, wanted)?
                            }
                            None => match self.unseen_read(peeked, label) {
                                Some(Instancing::Member {
                                    name,
                                    carried,
                                    typed,
                                }) => {
                                    let site = self.node_site(level, node);
                                    let member = (name, carried, typed);
                                    self.member_instanced(level, site, member, wanted, node.source)?
                                }
                                _ => self.read_through_paths(level, operand, label, typed)?,
                            },
                        }
                    }
                }
            }
            Form::Call(node, list) => self.narrow(level, node, list)?,
            Form::Apply(node) => self.apply(level, node)?,
            Form::Unevaluable(_) => unknown(),
        })
    }

    /// The static type of a call's head `head`: a quantified callable's scheme where it reads one —
    /// by name, or a quantified `FN` written in place — and otherwise its part's type, recorded by
    /// its site.
    fn head(
        &mut self,
        level: ChainLevel,
        head: &'graph ExpressionPart<'graph>,
    ) -> Result<Bound<'o>, ShapeError<'o>> {
        let shape = self.chain[level].shape;
        let read = match of_part(shape, head) {
            Form::Name(name) => shape
                .mention(self.site(level, name))
                .map(|mention| self.read_declared(level, mention.coordinate)),
            Form::Lambda(node) => (shape.site_of_body(node))
                .and_then(|site| shape.nested(site))
                .map(|body| self.callable(body)),
            // A member read at a call's head is read as it is, a quantified member by its scheme:
            // its site is recorded as read as it is, which the run reads as the head's mark.
            Form::Member {
                node,
                list,
                operand,
                label,
            } => {
                if !self.unfilled {
                    self.record_instance_read(
                        level,
                        self.node_site(level, node),
                        InstanceRead::AsIs,
                    );
                }
                let peeked = self.peek(level, operand);
                match self.peeked_member_scheme(level, operand, peeked, label)? {
                    Some((scheme, None)) => Some(Bound::scheme(scheme)),
                    // A scheme over a parameter the load cannot name: the run solves the call.
                    Some((_, Some(_))) => {
                        let typed = self.narrow(level, node, list)?;
                        self.record_part(level, self.site(level, head), typed);
                        return Ok(Bound::Type(unknown()));
                    }
                    // Any other member is read as it is, as `part` reads a member short of its
                    // instance, a member of a module the load cannot see included.
                    None => {
                        let typed = self.narrow(level, node, list)?;
                        let typed = self.read_through_paths(level, operand, label, typed)?;
                        let form = of_part(self.chain[level].shape, head);
                        let typed = self.viewed_tree(
                            level,
                            form,
                            Written::Part(self.site(level, head)),
                            typed,
                        )?;
                        self.record_part(level, self.site(level, head), typed);
                        // A member of a module the load cannot see is called as the type the
                        // module carries declares it, as a peek reads it.
                        if let Some(Instancing::Member { typed, .. }) =
                            self.unseen_read(peeked, label)
                        {
                            return Ok(Bound::Type(typed));
                        }
                        return Ok(Bound::Type(typed));
                    }
                }
            }
            _ => None,
        };
        match read {
            Some(scheme @ Bound::Scheme(..)) => Ok(scheme),
            // A name read at a call's head is called as it is, a member of a module the load
            // cannot see included: its call solves it.
            Some(Bound::Type(typed)) if matches!(of_part(shape, head), Form::Name(_)) => {
                self.record_part(level, self.site(level, head), typed);
                Ok(Bound::Type(typed))
            }
            // A name read at a call's head is called, not passed: escape is the text's.
            _ => self.part(level, head).map(Bound::Type),
        }
    }

    /// `<value> :! <Type>` or `<module> :| <Sig>`: under `:|` a view ([`viewed`](Self::viewed)),
    /// and under `:!` the value held to its type ([`held`](Self::held)), as an annotation holds it.
    fn ascribe(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        mode: Ascription,
    ) -> Result<Interval, ShapeError<'o>> {
        let [operand_part, _, ascribed] = node.parts else {
            unreachable!("an ascription has an operand, its keyword and a type")
        };
        let (types, scratch) = (self.types, self.scratch);
        let declared = self.declared(level, &ascribed.value);
        let typed = self.part_at(level, &operand_part.value, declared)?;
        if mode == Ascription::Opaque {
            // An opaque view hides each unpinned head parameter behind a carrier it mints.
            self.record_minting(level, self.node_site(level, node));
            let tree = self.tree(level, &operand_part.value)?;
            let tree = resident(self.lay, tree);
            let site = self.node_site(level, node);
            // A view is typed by the view rule over the paths through its tree, which a binding of
            // a name the tree reads through closes ([`viewed_tree`](Self::viewed_tree)). A module
            // binder the operand names is gathered where it is read.
            self.note_named_of(*tree);
            if tree.closed() {
                self.chain[level].closed += 1;
                if let Some(unit) = self.fixing() {
                    unit.closed += 1;
                }
            }
            if let Some(declared) = declared {
                // What the operand carries, read off its tree, beside the view's tree: an open
                // view over an application written over names, which a binding substitutes.
                let (viewed, seen, revealed) =
                    self.applying().view_tree_held(declared, *tree, site)?;
                let signature = judge::static_of(types, declared);
                if let (Some(member), Some(signature)) = (revealed, signature) {
                    return Err(ShapeError::ViewReveals {
                        member: member.symbol(),
                        ascribed: signature,
                        at: node.source,
                    });
                }
                self.record_view_tree(level, site, resident(self.lay, viewed));
                // Over a closed tree the load lays every type the view door computes from types
                // alone, so the run's view interns none of its own. The view's members are its
                // underlying's.
                if let Some(signature) = signature
                    && let Some(bare) = tree.bare().digest()
                {
                    // A closed tree's operand is closed where the load signs its body; one typed
                    // as the type its binder carries is closed by that binder's binding.
                    let exact = judge::judged_point(self, types, scratch, typed)
                        .then(|| judge::static_of(types, typed.upper))
                        .flatten();
                    debug_assert!(
                        exact.is_none() || seen.is_none() || exact == seen,
                        "a tree reads the type its operand carries"
                    );
                    let underlying = match viewed {
                        Tree::View { underlying, .. } => *underlying,
                        _ => *tree,
                    };
                    // The view's tree fit the source at what its tree shows; else by its exact
                    // type, a module known to the tree by no signature its own.
                    let (carried, types_of) = match (seen, exact, tree.bare()) {
                        (None, Some(exact), Tree::Body { .. }) => {
                            #[cfg(test)]
                            count(|counts| counts.fits += 1);
                            let operand = Operand {
                                held: Some(exact),
                                digest: Some(bare),
                                bare: Some(Bare {
                                    signature: Some(exact),
                                    sealing: None,
                                }),
                            };
                            let fit =
                                view::exposure(operand, signature, signature, &[], types, scratch);
                            (views::Carried::Typed(exact), fit.ok())
                        }
                        _ => (
                            views::Carried::Tree(underlying),
                            self.applying().view_of(viewed, site)?,
                        ),
                    };
                    if let Some(types_of) = types_of {
                        self.lay(&types_of, carried, site)?;
                        if let Tree::Body { body, .. } = *tree
                            && tree.closed()
                            && let Some(picks) = self.picks(body, &types_of)
                        {
                            self.record_picks(level, site, picks);
                        }
                    }
                }
            }
            return self.viewed(level, node, typed, declared);
        }
        // `:!` retypes no opaque value, whatever the type: the hold asks whether the value is
        // opaque, and refuses so.
        let from = HeldFrom::Ascribed(&operand_part.value, node.source);
        // A hold is see-through: a module a name chain reaches, held in place, is pinned at the
        // paths through that chain. One a `LET` binds whole is pinned at its binder's.
        let paths = match self.binds_whole(level, node) {
            true => None,
            false => self.held_chain(level, &operand_part.value),
        };
        let at = match &paths {
            Some((binder, chain)) => PinnedAt::Operand(*binder, chain),
            None => PinnedAt::Nowhere,
        };
        let site = self.node_site(level, node);
        let source = node.source;
        let refused = move |refused| ShapeError::AscriptionNeverSatisfied {
            refused,
            at: source,
        };
        self.held(level, (typed, &ascribed.value), site, at, (refused, from))
    }

    /// Whether a `LET` of the shape at `level` binds the ascription `node` whole.
    fn binds_whole(&self, level: ChainLevel, node: &'graph KExpression<'graph>) -> bool {
        let shape = self.chain[level].shape;
        (0..shape.slots() as u32).map(Slot).any(|slot| {
            (shape.rhs(slot)).is_some_and(|part| match of_part(shape, part) {
                Form::Ascribe(bound, _) => std::ptr::eq(bound, node),
                _ => false,
            })
        })
    }

    /// What a view of `viewed`'s signature over the module the body `body` births carries for each
    /// keyworded member, by its registrations' positions in its run: `None` where a registration's
    /// shape is not closed, or the view's fit leaves the source's side unknown.
    fn picks(&mut self, body: Segment, viewed: &Exposure<'_, '_>) -> Option<&'o [Pick<'o>]> {
        let registered = self.registered_run(body)?;
        let picks = view::picks(viewed, &registered, self.types, self.scratch)?;
        Some(self.laid_picks(&picks))
    }

    /// The shapes the registrations of the module the body `body` births register at, in their
    /// run's order: `None` where one is not closed.
    fn registered_run(&mut self, body: Segment) -> Option<BumpVec<'p, DeclaredType<KType>>> {
        let scratch = self.scratch;
        let shape = self.shapes.shape_at(body);
        // A module's registrations follow its named members in slot order.
        let mut slots = BumpVec::new_in(scratch);
        slots.extend(
            shape
                .registrations()
                .iter()
                .map(|registration| registration.slot),
        );
        slots.sort_unstable();
        let mut registered = BumpVec::with_capacity_in(slots.len(), scratch);
        for slot in slots.iter() {
            match self.registered_cell(shape, *slot) {
                Static::Closed(registration) => registered.push(registration.shape),
                Static::Rigid { .. } | Static::Unknown => return None,
            }
        }
        Some(registered)
    }

    fn laid_picks(&self, picks: &[(u16, BumpVec<'_, u32>)]) -> &'o [Pick<'o>] {
        let lay = self.lay;
        lay.fill(picks.len(), |at| Pick {
            member: picks[at].0,
            offered: collect(lay, picks[at].1.iter().copied()),
        })
    }

    /// Whether a value of one of the types `uppers` never arrives, so the rule over them refuses
    /// nothing and is `Never`: a discrete outcome, the rigid answer over names.
    fn never_arrives(&self, uppers: &[Parametric]) -> bool {
        (uppers.iter()).any(|upper| judge::is(self, self.types, self.scratch, *upper, KType::NEVER))
    }

    /// `result`, the type of a rule over values of the types `uppers` where each arrives, `Never`
    /// where one never does, at load and under every binding alike ([`judge::arrives`]).
    fn arriving(&self, uppers: &[Parametric], result: Interval) -> Interval {
        judge::arrives(self, self.types, self.scratch, uppers, result)
    }

    /// The view ascription `node` of the shape at `level`, its operand's static type `typed` and
    /// its type `declared` where the load knows it, refused only where every run faults:
    ///
    /// | The load sees | Typed |
    /// |---|---|
    /// | an operand that never arrives | `Never` |
    /// | an operand that can never be a module | refused: no module |
    /// | no type | unknown |
    /// | a closed type the view door never takes | refused: no signature |
    /// | an exact operand that never fits the type | refused |
    /// | otherwise | at most the type |
    ///
    /// Signatures meet to a set, never to `Never`, so only an exact operand can be refused for not
    /// fitting. Settled where the operand's upper end fits the type. A view over a tree the load
    /// sees all of is exact at the view's signature ([`viewed_tree`](Self::viewed_tree)).
    fn viewed(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        typed: Interval,
        declared: Option<Parametric>,
    ) -> Result<Interval, ShapeError<'o>> {
        if self.never_arrives(&[typed.upper]) {
            return Ok(Interval::point(KType::NEVER.into()));
        }
        let viewed = self.viewed_arriving(level, node, typed, declared)?;
        Ok(self.arriving(&[typed.upper], viewed))
    }

    /// [`viewed`](Self::viewed) where the operand arrives. What it asks, whether it refuses and
    /// whether it settles, the question decides ([`SiteRule::View`]), and a binding again.
    fn viewed_arriving(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        typed: Interval,
        declared: Option<Parametric>,
    ) -> Result<Interval, ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let site = self.node_site(level, node);
        let mut chain = self.refusals(level, site, SiteLayout::View);
        self.scan_arrives(chain.scan(), &[typed.upper]);
        let module = KType::EMPTY_SIGNATURE.into();
        let refused = NeverSatisfied {
            value: typed,
            wanted: module,
        };
        let never = Question::NeverSatisfies {
            value: typed,
            wanted: module,
        };
        let rigid = judge::never_satisfies_decided(self, types, scratch, typed, module);
        let refusal = ShapeError::NotAModule {
            refused,
            at: node.source,
        };
        chain.refuses(
            |refusal| AskRole::Unsatisfiable { refusal },
            never,
            rigid,
            refusal,
        )?;
        let Some(declared) = declared else {
            self.lay_scanned(chain)?;
            return Ok(unknown());
        };
        let not_a_signature = ShapeError::NotASignature {
            ascribed: declared,
            at: node.source,
        };
        let rigid = judge::module_decided(self, types, scratch, declared).map(Answer::Bool);
        let module = Question::Module { ty: declared };
        let role = |refusal| AskRole::DeclaredModule { refusal };
        chain.refuses(role, module, rigid, not_a_signature)?;
        // Where either kind is no signature's the view settles nothing; undecided, the load reads
        // the kind of its bound, and a binding the kind it decides.
        for (ty, declares) in [(typed.upper, false), (declared, true)] {
            let question = Question::Kind { ty };
            let rigid = match chain.decided() {
                false => judge::kind_decided(self, types, scratch, ty).map(Answer::Kind),
                true => judge::rigid(&*self, types, scratch, &question),
            };
            let bound = judge::kind_bound(types, scratch, ty);
            let role = match declares {
                false => AskRole::Kind { bound },
                true => AskRole::DeclaredKind { bound },
            };
            chain.ask(role, question, rigid);
        }
        let fits = Question::Fits {
            a: typed.upper.into(),
            b: declared.into(),
        };
        let settles = !chain.decided();
        let rigid = match settles {
            true => {
                judge::fit_decided(self, types, scratch, typed.upper, declared).map(Answer::Bool)
            }
            false => judge::rigid(&*self, types, scratch, &fits),
        };
        chain.ask(AskRole::Fits, fits, rigid);
        // An exact operand that does not fit its view is refused; one over names is decided by
        // the binding that closes it.
        let refusal = chain.arm(ShapeError::AscriptionNeverSatisfied {
            refused: NeverSatisfied {
                value: Interval::point(typed.upper),
                wanted: declared,
            },
            at: node.source,
        });
        let (exact, exactly) = match settles {
            true => judge::exact_decided(self, types, scratch, typed),
            false => {
                let exact = Question::Same {
                    a: typed.lower.into(),
                    b: typed.upper.into(),
                };
                (exact, None)
            }
        };
        let rigid = match settles {
            true => exactly.map(Answer::Bool),
            false => judge::rigid(&*self, types, scratch, &exact),
        };
        let role = AskRole::Exact {
            refusal: Some(refusal),
        };
        chain.refuses_in(role, exact, rigid)?;
        if self.lay_scanned(chain)? == SiteAnswer::Bool(true) {
            self.record_settled(level, site);
        }
        Ok(under(declared))
    }

    /// `LET <name> <type> = <value>`, the binder at `member` of the shape at `level`, whose value
    /// is `typed`: held to `annotation` as `:!` holds its operand, settled by the annotation's site,
    /// and pinned at the paths through the binder ([`at_its_paths`](Self::at_its_paths)).
    fn annotated(
        &mut self,
        level: ChainLevel,
        member: Slot,
        annotation: &'graph ExpressionPart<'graph>,
        typed: Interval,
    ) -> Result<Interval, ShapeError<'o>> {
        let shape = self.chain[level].shape;
        let binder = Binder::at_slot(shape.segment(), member);
        let site = self.site(level, annotation);
        // An annotation states the type a binder is held at: never one that erases what it holds.
        if let Some(written) = (self.declared(level, annotation))
            .and_then(|declared| judge::static_of(self.types, declared))
            .filter(|written| crate::values::erasing(self.types, self.scratch, *written))
        {
            let statement = shape.position_of(member).statement_index();
            let node = &shape.body()[statement.expect("an annotated binder is a statement's")];
            return Err(ShapeError::Erasing {
                written,
                binder: crate::scope::ErasingBinder::Annotation,
                hint: None,
                at: source_of(shape, node, site).unwrap_or(node.source),
            });
        }
        let at = PinnedAt::Binder(binder);
        let refused = move |refused| {
            let statement = shape.position_of(member).statement_index();
            ShapeError::AnnotationNeverSatisfied {
                refused,
                at: shape.body()[statement.expect("an annotated binder is a statement's")].source,
            }
        };
        let from = HeldFrom::Annotated(shape.rhs(member));
        self.held(level, (typed, annotation), site, at, (refused, from))
    }

    /// A value of the static type `typed` held to the type part `part`: that type, exactly where
    /// the retype makes it so ([`retyped_to`](crate::values::retyped_to)), pinned at the paths `at`
    /// names ([`at_its_paths`](Self::at_its_paths)), and settled at `site` where `typed`'s upper
    /// end lies under it. What the retype re-stamps at is recorded at `site`. A module exact at a
    /// closed type is exactly what the run retypes it to, pinned by the run's own
    /// [`pinned_at_fit`]. A refusal is worded by `refused`, and named as `from` names it. Whether
    /// it refuses and whether it settles the question decides ([`SiteRule::Hold`]), and the
    /// re-stamp likewise ([`SiteRule::HoldRetype`]), save a pinned point and an exact closed
    /// module's: text facts no binding changes.
    fn held(
        &mut self,
        level: ChainLevel,
        (typed, part): (Interval, &'graph ExpressionPart<'graph>),
        site: Site,
        at: PinnedAt<'_>,
        (refused, from): (impl Fn(NeverSatisfied) -> ShapeError<'o>, HeldFrom<'graph>),
    ) -> Result<Interval, ShapeError<'o>> {
        // A value that never arrives has nothing to check.
        if self.never_arrives(&[typed.upper]) {
            return Ok(Interval::point(KType::NEVER.into()));
        }
        let declared = self.declared(level, part);
        let (held, restamped) =
            self.held_arriving(level, (typed, declared), site, (&refused, from))?;
        let (paths, in_place) = match at {
            PinnedAt::Nowhere => (None, false),
            PinnedAt::Binder(binder) => (Some((binder, &[][..])), false),
            PinnedAt::Operand(binder, chain) => (Some((binder, chain)), true),
        };
        let pinned = match (paths, declared) {
            (Some((binder, chain)), Some(declared)) => self
                .at_its_paths(level, Root::Binder(binder), chain, declared, held)
                .map_err(|refusal| self.held_refusal(level, typed, from, refusal))?,
            _ => held,
        };
        // A hold pinned in place is re-stamped at its pinned point, as an exact closed module is;
        // a pinned point reads the module's paths, which no question asks yet.
        let restamp = match (in_place && pinned != held, declared) {
            (true, _) => Some(Restamp {
                how: Restamping::Point,
                at: pinned.upper,
            }),
            (false, Some(declared)) => {
                self.hold_retype(level, site, (typed, declared), from, restamped)
            }
            (false, None) => None,
        };
        if let Some(restamp) = restamp {
            self.record_retype(level, site, restamp);
        }
        Ok(self.arriving(&[typed.upper], pinned))
    }

    /// `refusal` of a hold whose value is read through `from`, named through the read that made
    /// the value opaque where an annotated `LET`'s value of the static type `typed` is at the load:
    /// a refusal no binding changes.
    fn held_refusal(
        &self,
        level: ChainLevel,
        typed: Interval,
        from: HeldFrom<'graph>,
        refusal: ShapeError<'o>,
    ) -> ShapeError<'o> {
        match from {
            HeldFrom::Annotated(Some(value))
                if crate::values::held_opaque(self.types, self.scratch, typed) =>
            {
                self.opaque(level, value, refusal)
            }
            _ => refusal,
        }
    }

    /// What a hold of a value of the static type `typed` asks first, pushed onto `scan`: whether
    /// the value arrives, and, where `opaque` gives its role, whether it is opaque: a `:!`'s
    /// [`Opaque`](AskRole::Opaque), since a `:!` retypes no opaque value, whatever the type; an
    /// annotated `LET`'s [`Noted`](AskRole::Noted), naming the read in its refusal.
    fn hold_opens(&self, scan: &mut ScanSite<'_, 'p>, typed: Interval, opaque: Option<AskRole>) {
        self.scan_arrives(scan, &[typed.upper]);
        if let Some(role) = opaque {
            let question = Question::Under {
                a: Parametric::from(KType::ANY_VALUE),
                b: typed.lower,
            };
            let rigid = judge::rigid(self, self.types, self.scratch, &question);
            scan.ask(role, question, rigid);
        }
    }

    /// What a hold of a value of the static type `typed` at `declared` asks before its last ask,
    /// pushed onto `scan`: [`hold_opens`](Self::hold_opens)' asks, `opaque` their arm; whether it
    /// can satisfy `declared`, `never` the walk's answer, refusing in `refusal`; and whether it is
    /// an exact module, which is held at what the run retypes it to.
    fn hold_asks(
        &self,
        scan: &mut ScanSite<'_, 'p>,
        (typed, declared): (Interval, Parametric),
        never: Option<Answer>,
        (refusal, opaque): (u16, Option<AskRole>),
    ) {
        let (types, scratch) = (self.types, self.scratch);
        self.hold_opens(scan, typed, opaque);
        let satisfies = Question::NeverSatisfies {
            value: typed,
            wanted: declared,
        };
        scan.ask(AskRole::Unsatisfiable { refusal }, satisfies, never);
        let kind = Question::Kind { ty: typed.upper };
        let bound = judge::kind_bound(types, scratch, typed.upper);
        let rigid = judge::rigid(self, types, scratch, &kind);
        scan.ask(AskRole::Kind { bound }, kind, rigid);
        let (exact, rigid) = match scan.decided() {
            false => {
                let (exact, exactly) = judge::exact_decided(self, types, scratch, typed);
                (exact, exactly.map(Answer::Bool))
            }
            true => {
                let exact = Question::Same {
                    a: typed.lower.into(),
                    b: typed.upper.into(),
                };
                (exact, judge::rigid(self, types, scratch, &exact))
            }
        };
        scan.ask(AskRole::Exact { refusal: None }, exact, rigid);
    }

    /// [`held`](Self::held) where the value arrives, held at `declared` where the load knows it,
    /// beside what the retype re-stamps at as the load reads it.
    fn held_arriving(
        &mut self,
        level: ChainLevel,
        (typed, declared): (Interval, Option<Parametric>),
        site: Site,
        (refused, from): (&impl Fn(NeverSatisfied) -> ShapeError<'o>, HeldFrom<'graph>),
    ) -> Result<(Interval, Restamped), ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let mut chain = self.refusals(level, site, SiteLayout::Hold);
        let opaque = match from {
            HeldFrom::Ascribed(operand, at) => {
                let refusal = chain.arm(self.opaque_use(level, operand, OpaqueUse::Ascribed, at));
                Some(AskRole::Opaque { refusal })
            }
            HeldFrom::Annotated(_) => None,
        };
        // Of a type the load cannot read, a `:!` asks only whether the value is opaque.
        let Some(declared) = declared else {
            if opaque.is_some() {
                self.hold_opens(chain.scan(), typed, opaque);
                self.lay_scanned(chain)?;
            }
            return Ok((unknown(), Restamped::Unasked));
        };
        let wanted = NeverSatisfied {
            value: typed,
            wanted: declared,
        };
        let never = Question::NeverSatisfies {
            value: typed,
            wanted: declared,
        };
        let fits = Question::Fits {
            a: typed.upper.into(),
            b: declared.into(),
        };
        let opaque_now = Question::Under {
            a: Parametric::from(KType::ANY_VALUE),
            b: typed.lower,
        };
        let opaque_now = opaque.is_some()
            && judge::rigid(self, types, scratch, &opaque_now) == Some(Answer::Bool(true));
        // The walk asks whether the value can satisfy the type, then the fit, before the rest,
        // where the hold does not refuse.
        let never = match opaque_now {
            false => judge::never_satisfies_decided(self, types, scratch, typed, declared),
            true => judge::rigid(self, types, scratch, &never),
        };
        let fit = match opaque_now || never == Some(Answer::Never) {
            false => {
                judge::fit_decided(self, types, scratch, typed.upper, declared).map(Answer::Bool)
            }
            true => judge::rigid(self, types, scratch, &fits),
        };
        let refusal = chain.arm(refused(wanted));
        // An annotated `LET`'s refusal names the read that made its value opaque, where a binding
        // may refuse it.
        let opaque = match from {
            HeldFrom::Annotated(Some(value)) if never != Some(Answer::Satisfiable) => {
                let noted = chain.arm(self.opaque(level, value, refused(wanted)));
                Some(AskRole::Noted { noted })
            }
            _ => opaque,
        };
        self.hold_asks(chain.scan(), (typed, declared), never, (refusal, opaque));
        chain.ask(AskRole::Fits, fits, fit);
        if self.lay_scanned(chain)? == SiteAnswer::Bool(true) {
            self.record_settled(level, site);
        }
        // Only a module may be exact at a signature, so a value no binding makes one asks nothing:
        // the kind asks exactness at a signature.
        let module = judge::kind_above(self, types, scratch, typed.upper) == KKind::Signature;
        // A module over names is pinned at its paths instead ([`held`](Self::held)).
        let exact = ((module && judge::judged_point(self, types, scratch, typed))
            .then(|| judge::static_of(types, typed.upper)))
        .flatten()
        .filter(|exact| exact.kind_of(types) == KKind::Signature);
        if let Some(exact) = exact
            && let Some(closed) = judge::static_of(types, declared)
        {
            // Signatures meet to a set, never to `Never`, so only an exact module can be refused.
            let signature = matches!(
                judge::closed_type_node(types, closed),
                TypeNode::Signature { .. }
                    | TypeNode::SignatureApply { .. }
                    | TypeNode::SignatureMeet { .. }
            );
            if signature && pinned_at_fit(types, scratch, exact, closed).is_none() {
                let wanted = NeverSatisfied {
                    value: Interval::point(exact.into()),
                    wanted: closed.into(),
                };
                return Err(self.held_refusal(level, typed, from, refused(wanted)));
            }
            let carried = retype_target(types, scratch, exact.into(), closed)
                .as_type()
                .expect("a module's type is a type");
            self.lay_carried(carried);
            let at = carried.into();
            let how = Restamping::Point;
            return Ok((
                Interval::point(carried.into()),
                Restamped::Exact(Restamp { how, at }),
            ));
        }
        // A module exact over names held at `Module` keeps its own point, since the restamp target
        // of any module at `Module` is that module.
        if module
            && judge::judged_point(self, types, scratch, typed)
            && judge::static_of(types, declared) == Some(KType::EMPTY_SIGNATURE)
        {
            return Ok((typed, Restamped::Unasked));
        }
        let restamp = judge::restamp(self, types, scratch, declared);
        let restamped = Restamped::Asked(restamp.map(|restamp| Answer::Restamps(restamp.how)));
        Ok((judge::retyped(self, types, scratch, declared), restamped))
    }

    /// How the retype of a hold of a value of the static type `typed` at `declared` re-stamps,
    /// as the question at `site` decides ([`SiteRule::HoldRetype`]), the load's reading
    /// `restamped`: an exact closed module's text fact where it has one.
    fn hold_retype(
        &mut self,
        level: ChainLevel,
        site: Site,
        (typed, declared): (Interval, Parametric),
        from: HeldFrom<'graph>,
        restamped: Restamped,
    ) -> Option<Restamp> {
        let (types, scratch) = (self.types, self.scratch);
        let segment = self.chain[level].shape.segment();
        let mut scan = ScanSite::new(segment, site, SiteLayout::HoldRetype, scratch);
        let never = Question::NeverSatisfies {
            value: typed,
            wanted: declared,
        };
        let never = judge::rigid(self, types, scratch, &never);
        // A retype refuses nothing, so its refusing asks name no arm of its own.
        let opaque =
            matches!(from, HeldFrom::Ascribed(..)).then_some(AskRole::Opaque { refusal: 0 });
        self.hold_asks(&mut scan, (typed, declared), never, (0, opaque));
        let rigid = match restamped {
            Restamped::Asked(rigid) => rigid,
            Restamped::Exact(_) | Restamped::Unasked => {
                judge::rigid(self, types, scratch, &Question::Restamp { declared })
            }
        };
        let decided = self.restamped(scan, declared, rigid);
        match restamped {
            Restamped::Exact(restamp) => Some(restamp),
            Restamped::Asked(_) | Restamped::Unasked => decided,
        }
    }

    /// `USING <module> SCOPE <body>`: its body's last statement's type, the body typed with each
    /// surfaced name at the member read of the operand it names.
    fn using(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
    ) -> Result<Interval, ShapeError<'o>> {
        let [_, operand, _, _] = node.parts else {
            unreachable!("a `USING … SCOPE` has its keyword, its module, `SCOPE` and a body")
        };
        let typed = self.part(level, &operand.value)?;
        let shape = self.chain[level].shape;
        let Some(body) = shape.site_of_body(node).and_then(|site| shape.nested(site)) else {
            return Ok(unknown());
        };
        // A surfaced key through a header over a module the load sees all of offers the overloads
        // the load picks here, by position.
        if !body.registrations().is_empty()
            && let Tree::Retyped {
                carried, source, ..
            } = self.tree(level, &operand.value)?
            && let Tree::Body { body: module, .. } = *source
            && source.closed()
            && let Some(registered) = self.registered_run(module)
            && let Some(picks) = layout::header_picks(
                carried,
                &registered,
                (self.types, self.scratch),
                &mut |a, b| judge::same(self, self.types, self.scratch, a, b),
                &mut |registered, declared| {
                    judge::fit_decided(self, self.types, self.scratch, registered, declared)
                },
            )
        {
            let picks = self.laid_picks(&picks);
            self.record_picks(level, self.node_site(level, node), picks);
        }
        let tag = self.innermost();
        let site = self.site(level, &operand.value);
        Ok(self
            .block(level, body, Entering::Surfaced(typed, tag, site))?
            .unwrap_or_else(unknown))
    }

    /// `EVAL <code> -> <Type>`: its declared type, exactly where the retype makes it so
    /// ([`retyped_to`](crate::values::retyped_to)), as a registration's call is. An operand that
    /// can never be code refuses the load, and so does traced code whose type meets the declared
    /// one at `Never`.
    fn eval(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
    ) -> Result<Interval, ShapeError<'o>> {
        let [_, operand, _, declared] = &node.parts[..4] else {
            unreachable!("an `EVAL` has its keyword, its code, `->` and a type")
        };
        let typed = self.part(level, &operand.value)?;
        self.offered(level, self.site(level, &operand.value), node.source)?;
        // An operand that never arrives runs nothing.
        if self.never_arrives(&[typed.upper]) {
            return Ok(Interval::point(KType::NEVER.into()));
        }
        let site = self.node_site(level, node);
        let mut chain = self.refusals(level, site, SiteLayout::Eval);
        self.scan_arrives(chain.scan(), &[typed.upper]);
        let parts = (&operand.value, &declared.value);
        let evaluated = self.evaluated(level, node, typed, parts, &mut chain)?;
        self.lay_refusals(chain);
        Ok(self.arriving(&[typed.upper], evaluated))
    }

    /// Refuse an offer, at `site` of the shape at `level` by the expression shape written at `at`,
    /// of a name whose binder holds a scheme: an offer passes the name's value into the code, and
    /// a quantified function's never is.
    pub(super) fn offered(
        &self,
        level: ChainLevel,
        site: Site,
        at: SourceRef,
    ) -> Result<(), ShapeError<'o>> {
        for (name, offer) in self.chain[level].shape.offers(site) {
            if let Offer::Name(coordinate) = offer
                && let Bound::Scheme(..) = self.read_declared(level, *coordinate)
            {
                return Err(ShapeError::QuantifiedPassed {
                    name: *name,
                    site,
                    at,
                });
            }
        }
        Ok(())
    }

    /// [`eval`](Self::eval) where its operand, of the static type `typed`, arrives. What it asks
    /// that refuses it joins `asks`, each beside its refusal ([`SiteRule::Eval`]).
    fn evaluated(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        typed: Interval,
        (operand, declared): (
            &'graph ExpressionPart<'graph>,
            &'graph ExpressionPart<'graph>,
        ),
        chain: &mut Refusals<'_, 'p, 'o>,
    ) -> Result<Interval, ShapeError<'o>> {
        // Every `EVAL` enters a frame whose code the load may not see.
        self.exit(level);
        let (types, scratch) = (self.types, self.scratch);
        let at = node.source;
        // Each check, asked beside its refusal after whether the value it checks arrives where
        // `arriving`: the walk skips it otherwise.
        let check = |pass: &Self,
                     chain: &mut Refusals<'_, 'p, 'o>,
                     (value, arriving): (Interval, bool),
                     wanted,
                     refusal: fn(_, _) -> _| {
            let refusal = refusal(NeverSatisfied { value, wanted }, at);
            if arriving {
                pass.scan_arrives(chain.scan(), &[value.upper]);
            }
            let rigid = judge::never_satisfies_decided(pass, types, scratch, value, wanted);
            let question = Question::NeverSatisfies { value, wanted };
            let role = |refusal| AskRole::Unsatisfiable { refusal };
            chain.refuses(role, question, rigid, refusal)
        };
        let not_code = |refused, at| ShapeError::NotCode { refused, at };
        check(
            self,
            chain,
            (typed, false),
            KType::ANY_CODE.into(),
            not_code,
        )?;
        let written = declared;
        let Some(declared) = self.declared(level, declared) else {
            return Ok(unknown());
        };
        // Code states no result, so the `EVAL` declares the one it checks and stamps, as a return
        // does: never a type that erases what it holds, nor `Module`.
        if let Some(closed) = judge::static_of(types, declared) {
            let shape = self.chain[level].shape;
            let at = source_of(shape, node, self.site(level, written)).unwrap_or(at);
            if crate::values::erasing(types, scratch, closed) {
                return Err(ShapeError::Erasing {
                    written: closed,
                    binder: crate::scope::ErasingBinder::Eval,
                    hint: None,
                    at,
                });
            }
            if closed == KType::EMPTY_SIGNATURE {
                return Err(ShapeError::ModuleReturn {
                    binder: crate::scope::ErasingBinder::Eval,
                    at,
                });
            }
        }
        // Code that never arrives returns nothing to check.
        if let Some(code) = self.traced(level, operand)
            && code != KType::NEVER.into()
        {
            let ran = Interval {
                lower: KType::NEVER.into(),
                upper: code,
            };
            let unsatisfied = |refused, at| ShapeError::EvalNeverSatisfied { refused, at };
            check(self, chain, (ran, true), declared, unsatisfied)?;
        }
        Ok(judge::retyped(self, types, scratch, declared))
    }

    /// The type the type part `part` of the shape at `level` denotes, where the load knows it.
    /// What an argument `part` of a use in the shape at `level` names as a type, for a slot binding
    /// a variable: `None` where it is not written as a type — a type name, a sigiled type or a
    /// record type — and `Some(None)` where it is but the load cannot know the type it names.
    fn named_type(
        &self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Option<Option<Parametric>> {
        if !matches!(
            part,
            ExpressionPart::Type(_)
                | ExpressionPart::SigiledTypeExpr(_)
                | ExpressionPart::RecordType(_)
        ) {
            return None;
        }
        Some(match self.type_value(level, part) {
            Some(Static::Closed(handle)) => Some(handle.into()),
            Some(Static::Rigid { value, .. }) => Some(value),
            Some(Static::Unknown) => None,
            // A name no declaration binds, a type parameter among them, reads as a run binds it.
            None => crate::elaborate::named(self, self.tools(), self.chain[level].shape, part),
        })
    }

    /// `shaped` with each variable a slot of its group binds pinned to the type `named` gives
    /// that slot's argument ([`named_type`](Self::named_type)), by position among the use
    /// `node`'s arguments, `wanted`, in the shape at `level`: a computed type at such a slot is
    /// refused, naming the argument. `None` where the load cannot know some pin: never read at its
    /// bound, the call is left to the run.
    fn slot_pinned<'to>(
        &self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        shaped: Shaped<'to>,
        named: &[Option<Option<Parametric>>],
        wanted: &[Wanted<'graph>],
    ) -> Result<Option<Shaped<'to>>, ShapeError<'o>>
    where
        'o: 'to,
    {
        let DeclaredType::Scheme(scheme) = shaped.ty else {
            return Ok(Some(shaped));
        };
        let group = scheme.group(self.types);
        if (0..group.binding.len()).all(|variable| group.named_by(variable).is_none()) {
            return Ok(Some(shaped));
        }
        let mut pins = BumpVec::new_in(self.scratch);
        for variable in 0..group.binding.len() {
            let Some(slot) = group.named_by(variable) else {
                continue;
            };
            let slot = usize::from(slot);
            match named.get(slot) {
                Some(Some(Some(pin))) => {
                    pins.push((u8::try_from(variable).expect("few variables"), *pin))
                }
                Some(Some(None)) => return Ok(None),
                _ => {
                    let shape = self.chain[level].shape;
                    let at = match wanted.get(slot) {
                        Some(Wanted::Evaluated(part)) => {
                            source_of(shape, node, self.site(level, part))
                        }
                        _ => None,
                    };
                    return Err(ShapeError::ComputedType {
                        parameter: group.names[variable],
                        at: at.unwrap_or(node.source),
                    });
                }
            }
        }
        Ok(Some(Shaped {
            pins: crate::scope::Pins(collect(self.lay, pins.iter().copied())),
            ..shaped
        }))
    }

    fn declared(
        &self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Option<Parametric> {
        let typed = self.type_cell(self.chain[level].shape, self.site(level, part));
        match self.resolved_type(typed) {
            Static::Closed(handle) => Some(handle.into()),
            Static::Rigid { value: handle, .. } => Some(handle),
            Static::Unknown => None,
        }
    }

    /// A leaf part other than a name ([`name`](Self::name)) wanted at `wanted`: a literal's type, a
    /// quote's code type, a type value's kind, or a container's over its parts, end by end. A
    /// container passes `wanted` on to its parts only where it is that container's own type.
    fn leaf(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
        wanted: Option<Parametric>,
    ) -> Result<Interval, ShapeError<'o>> {
        let shape = self.chain[level].shape;
        let (types, scratch) = (self.types, self.scratch);
        Ok(match part {
            ExpressionPart::Literal(KLiteral::Number(_)) => Interval::point(KType::NUMBER.into()),
            ExpressionPart::Literal(KLiteral::String(_)) => Interval::point(KType::STR.into()),
            ExpressionPart::Literal(KLiteral::Boolean(_)) => Interval::point(KType::BOOL.into()),
            ExpressionPart::Literal(KLiteral::Null) => Interval::point(KType::NULL.into()),
            // Code composed where it is born may be any code of its kind.
            ExpressionPart::QuotedExpression(node) => match shape.nested(self.site(level, part)) {
                None => unknown(),
                Some(code) if code.composing() => {
                    self.spliced(level, node, code)?;
                    under(code.code_type().into())
                }
                Some(code) => Interval::point(code.code_type().into()),
            },
            ExpressionPart::SigiledTypeExpr(_) | ExpressionPart::RecordType(_) => {
                match self.resolved_type(self.type_cell(shape, shape.site(part))) {
                    Static::Closed(handle) => {
                        Interval::point(KType::of_kind(handle.kind_of(types)).into())
                    }
                    // Over names, the kind each binding gives it, one type under every binding.
                    Static::Rigid { value, .. } => {
                        Interval::point(judge::kind_value(self, types, scratch, value))
                    }
                    Static::Unknown => under(KType::ANY_TYPE.into()),
                }
            }
            ExpressionPart::ListLiteral(items) => {
                let element = wanted
                    .and_then(|wanted| judge::piece(self, types, scratch, wanted, Step::Element));
                // An item stands for itself, and a spread for its list's elements.
                let mut typed = BumpVec::with_capacity_in(items.len(), scratch);
                let mut elements = BumpVec::with_capacity_in(items.len(), scratch);
                for item in items.iter() {
                    match item {
                        ListItem::Part(item) => {
                            let each = self.part_at(level, item, element)?;
                            typed.push(each);
                            elements.push(each);
                        }
                        ListItem::Spread(source) => {
                            let list = self.part(level, source)?;
                            typed.push(list);
                            elements.push(self.spread_elements(level, source, list)?);
                        }
                    }
                }
                list_interval(self, types, scratch, &elements)
            }
            // A rendered brace's value is written into the text, so its type constrains nothing.
            ExpressionPart::Template(template) => {
                let mut typed = BumpVec::with_capacity_in(template.slots.len(), scratch);
                for slot in template.slots.iter() {
                    typed.push(self.part(level, slot.part())?);
                }
                let mut kept = BumpVec::with_capacity_in(typed.len(), scratch);
                let each = template.slots.iter().zip(typed.iter());
                kept.extend(
                    each.filter(|(slot, _)| slot.is_kept())
                        .map(|(_, typed)| *typed),
                );
                if kept.is_empty() {
                    return Ok(Interval::point(KType::STR.into()));
                }
                let values = list_interval(self, types, scratch, &kept);
                let strings: Parametric =
                    list_type(types, scratch, [KType::STR].into_iter()).into();
                let [names, values_name] = template_fields();
                let record = |values| [(names, strings), (values_name, values)].into_iter();
                Interval {
                    lower: record_type(types, scratch, record(values.lower)),
                    upper: record_type(types, scratch, record(values.upper)),
                }
            }
            ExpressionPart::DictLiteral(pairs) => {
                let values = wanted
                    .and_then(|wanted| judge::piece(self, types, scratch, wanted, Step::Value));
                let mut typed = BumpVec::with_capacity_in(pairs.len(), scratch);
                for (key, value) in pairs.iter() {
                    let key = self.part(level, key)?;
                    typed.push((key, self.part_at(level, value, values)?));
                }
                let (mut keys, mut values) = (
                    BumpVec::with_capacity_in(typed.len(), scratch),
                    BumpVec::with_capacity_in(typed.len(), scratch),
                );
                for (key, value) in typed.iter() {
                    keys.push(*key);
                    values.push(*value);
                }
                // A key is exact where its ends meet, so the union of the lower ends is the keys'
                // fill wherever the run fills them: only the values read through the fill.
                let key = |end: fn(&Interval) -> Parametric| {
                    let mut ends = BumpVec::with_capacity_in(keys.len(), scratch);
                    ends.extend(keys.iter().map(end));
                    types.union_of(scratch, &ends)
                };
                let (lower, upper) = filled_ends(self, types, scratch, &values, &keys);
                Interval {
                    lower: types.dict(key(|k| k.lower), lower),
                    upper: types.dict(key(|k| k.upper), upper),
                }
            }
            ExpressionPart::RecordLiteral(fields) => {
                let mut typed = BumpVec::with_capacity_in(fields.len(), scratch);
                for (name, value) in fields.iter() {
                    let field = wanted.and_then(|wanted| {
                        judge::piece(self, types, scratch, wanted, Step::Field(*name))
                    });
                    typed.push((*name, self.part_at(level, value, field)?));
                }
                Interval {
                    lower: record_type(types, scratch, typed.iter().map(|(n, v)| (*n, v.lower))),
                    upper: record_type(types, scratch, typed.iter().map(|(n, v)| (*n, v.upper))),
                }
            }
            ExpressionPart::Keyword(_)
            | ExpressionPart::Expression(_)
            | ExpressionPart::MarkedUse(..)
            | ExpressionPart::FilledUse(..) => unknown(),
            _ => unreachable!("a name is a `Form::Name`, typed by `name`"),
        })
    }

    /// Refuse a splice of the composing quote `node`, of code shape `code`, whose operand's static
    /// type can never be a list of code: each operand is the quote's `$` capture of its name, read
    /// where the quote is written.
    fn spliced(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        code: &BodyShape<'_>,
    ) -> Result<(), ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let codes = types.list(KType::ANY_CODE);
        let mut refused = Ok(());
        let site = self.node_site(level, node);
        // Each splice's question, beside its refusal: a binding refuses at the first it holds.
        let mut chain = self.refusals(level, site, SiteLayout::Splice);
        each_splice(node, &mut |name, at| {
            let found = code.captures().iter().find(|capture| {
                capture.name == BinderSymbol::Value(name)
                    && capture.mark == Some(crate::parse::Mark::DOLLAR)
            });
            let Some(CaptureSource::Read(coordinate)) = found.map(|capture| capture.source) else {
                return;
            };
            // A splice reads its operand's value, which no instance is wanted at: a quantified
            // function there is refused at every binding.
            let Bound::Type(typed) = self.read_declared(level, coordinate) else {
                if refused.is_ok() {
                    refused = Err(ShapeError::QuantifiedPassed {
                        name: BinderSymbol::Value(name),
                        site,
                        at,
                    });
                }
                return;
            };
            let refusal = ShapeError::SpliceNeverCode {
                value: typed.upper,
                at,
            };
            if refused.is_err() {
                return;
            }
            let outside = Question::LowerEndOutside {
                value: typed,
                bound: codes.into(),
            };
            let rigid = judge::lower_end_outside_decided(self, types, scratch, typed, codes);
            let role = |refusal| AskRole::Outside { refusal };
            refused = chain.refuses(role, outside, rigid.map(Answer::Bool), refusal);
        });
        refused?;
        self.lay_refusals(chain);
        Ok(())
    }

    /// The static type of the elements a spread of `source`, typed `list`, lays into a list
    /// literal: each end's element where that end is a list, `Never` below and `Any` above where it
    /// is none. Refused where the lower end lies outside every list.
    fn spread_elements(
        &mut self,
        level: ChainLevel,
        source: &ExpressionPart<'_>,
        list: Interval,
    ) -> Result<Interval, ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let site = self.site(level, source);
        let refusal = ShapeError::SpreadNeverAList {
            value: list.upper,
            at: self.source(level, site),
        };
        let mut chain = self.refusals(level, site, SiteLayout::Splice);
        let outside = Question::LowerEndOutside {
            value: list,
            bound: KType::LIST_OF_ANY.into(),
        };
        let rigid =
            judge::lower_end_outside_decided(self, types, scratch, list, KType::LIST_OF_ANY);
        let role = |refusal| AskRole::Outside { refusal };
        chain.refuses(role, outside, rigid.map(Answer::Bool), refusal)?;
        self.lay_refusals(chain);
        let element = |end: Parametric, missing: KType| {
            judge::piece(self, types, scratch, end, Step::Element).unwrap_or(missing.into())
        };
        Ok(Interval {
            lower: element(list.lower, KType::NEVER),
            upper: element(list.upper, KType::ANY),
        })
    }

    /// The static type of the name `part`, wanted at `wanted`: its binder's, and a quantified
    /// function's — an instance site — the instance `wanted` fixes, recorded by its site.
    fn name(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
        wanted: Option<Parametric>,
    ) -> Result<Interval, ShapeError<'o>> {
        let site = self.site(level, part);
        let Some(mention) = self.chain[level].shape.mention(site) else {
            return Ok(unknown());
        };
        Ok(match self.read_declared(level, mention.coordinate) {
            Bound::Type(typed) => match self.unseen(typed) {
                Some(Instancing::Member { name, carried, .. }) => {
                    let at = self.source(level, site);
                    self.member_instanced(level, site, (name, carried, typed), wanted, at)?
                }
                _ => typed,
            },
            Bound::Scheme(scheme, rebounds) => {
                self.scheme_read(level, site, mention)?;
                let at = self.source(level, site);
                let ((typed, solution), question) =
                    self.instantiate((scheme, rebounds), wanted, at)?;
                if !self.unfilled {
                    let solution = self.instance(level, solution, typed.upper, at);
                    self.record_instance_read(level, site, InstanceRead::Solved(solution));
                    self.lay_instance(level, site, question, solution);
                }
                typed
            }
        })
    }

    /// The static type of what `coordinate`, read in the shape at `level`, holds, a quantified
    /// callable's its scheme. A capture along the chain reads its source's, each path variable
    /// there no path of whose class this shape reaches read through its bounds. One crossing into a
    /// quote's code is typed over the code's capture ([`crossing`](Self::crossing)), else read
    /// through its bounds.
    fn read_declared(&self, level: ChainLevel, coordinate: Coordinate) -> Bound<'o> {
        let Followed {
            landing,
            crossed,
            entered,
        } = self.follow(level, coordinate);
        if crossed
            && let Some(entered) = entered
            && let Some(typed) = self.crossing(entered)
        {
            return Bound::Type(typed);
        }
        self.read_landed(level, landing)
    }

    /// The type of a read crossing into a quote's code through its capture `entered`, written over
    /// the capture, where the code binds the capture itself: a module
    /// binder's capture holds the module whose carried type a binding of the capture names
    /// ([`DerivedTerm::Carried`]). A source exact at a closed type is the type every module it holds
    /// carries. `None` for any other capture, read as its source is.
    ///
    /// [`DerivedTerm::Carried`]: crate::scope::DerivedTerm::Carried
    fn crossing(&self, entered: Unknown) -> Option<Interval> {
        let Address::Capture(capture) = entered.at else {
            return None;
        };
        match self.shape_at(entered.segment).captures()[capture.index()].name {
            BinderSymbol::Value(_) => {
                // The source is the one `settle_captures` named the capture over, found the
                // same way; the read gathers and notes it.
                let (level, slot) =
                    self.capture_source(self.level_of(entered.segment)?, capture)?;
                self.binder_at(level, slot);
                let (_, exact) = self.captured_module(level, slot)?;
                let given = match self.giver(entered) {
                    Some(Giver::Entry(Some(carried))) => Some(carried.ty()),
                    _ => None,
                };
                Some(Interval::point(match (exact, given) {
                    (Some(exact), _) => exact.into(),
                    (None, Some(carried)) => {
                        self.note_named_unknown(entered);
                        carried
                    }
                    (None, None) => unreachable!("a module capture is settled at its code's entry"),
                }))
            }
            _ => None,
        }
    }

    /// The static type of what a coordinate read in the shape at `level` lands at.
    fn read_landed(&self, level: ChainLevel, landing: Landing) -> Bound<'o> {
        match landing {
            Landing::Builtin(index) => self
                .builtins
                .get(index)
                .ktype()
                .map(|ktype| Interval::point(ktype.into()))
                .into(),
            Landing::Slot { level: at, slot } if at < level => {
                self.sourced_bound(level, self.binder_at(at, slot))
            }
            Landing::Slot { level, slot } => self.binder_at(level, slot),
            Landing::Open { .. } => Bound::Type(unknown()),
        }
    }

    /// Follow `coordinate`, read in the shape at `level`, to where it lands on the chain, by the
    /// shapes' one rule: whether it crossed into a quote's code is whether it took a capture of a
    /// shape rooting a chain through to a shape outside it.
    fn follow(&self, level: ChainLevel, coordinate: Coordinate) -> Followed {
        let mut entered = None;
        let landed = follow(self, level, coordinate, |at, capture| {
            if self.chain[at].shape.kind() == ShapeKind::Code && entered.is_none() {
                let segment = self.chain[at].shape.segment();
                entered = Some((
                    at,
                    Unknown {
                        segment,
                        at: Address::Capture(capture),
                    },
                ));
            }
        });
        // The level a landing ends at a capture of; every capture taken before it was passed.
        let (landing, ends) = match landed {
            Some(Lands::Builtin(index)) => (Landing::Builtin(index), None),
            Some(Lands::Binder { at, slot }) => (Landing::Slot { level: at, slot }, None),
            Some(Lands::Hole { at, .. }) => (Landing::Open { hole: true }, Some(at)),
            Some(Lands::Offered { at, .. } | Lands::Entry { at, .. }) => {
                (Landing::Open { hole: false }, Some(at))
            }
            None => (Landing::Open { hole: false }, None),
        };
        Followed {
            landing,
            crossed: entered.is_some_and(|(rooted, _)| ends.is_none_or(|ends| rooted > ends)),
            entered: entered.map(|(_, unknown)| unknown),
        }
    }

    /// The slot `coordinate`, read in the shape at `level`, lands at, whether or not the walk to
    /// it crossed into a quote's code.
    fn landed_slot(&self, level: ChainLevel, coordinate: Coordinate) -> Option<(ChainLevel, Slot)> {
        match self.follow(level, coordinate).landing {
            Landing::Slot { level, slot } => Some((level, slot)),
            Landing::Builtin(_) | Landing::Open { .. } => None,
        }
    }

    /// `(head argument)`: a construction's identity when the head is a type the load knows,
    /// exactly what it builds; a read's `Result` when
    /// it is a list, a dict or a string ([lookups.rs](walk/lookups.rs)); a call by name's
    /// [judged](Self::called) return when the head is a function; else `[Never, Any]`.
    fn apply(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
    ) -> Result<Interval, ShapeError<'o>> {
        let [head, argument] = node.parts else {
            unreachable!("an application is a head and its argument")
        };
        let (head, argument) = (&head.value, &argument.value);
        let callee = self.head(level, head)?;
        let (types, scratch) = (self.types, self.scratch);
        if let Bound::Type(typed) = callee
            && crate::values::held_opaque(types, scratch, typed)
        {
            return Err(self.opaque_use(level, head, OpaqueUse::Applied, node.source));
        }
        if let Some(identity) = self.head_handle(level, head) {
            let payload = self.part(level, argument)?;
            // An unsolved family lies under the bare family; a misfit faults, so its upper end is
            // the bare head.
            let upper = judge::construction_upper(self, types, scratch, (identity, payload.upper));
            let never = Parametric::from(KType::NEVER);
            let lower = judge::construction(self, types, scratch, (identity, payload.lower))
                .unwrap_or(never);
            return Ok(Interval { lower, upper });
        }
        if let Some(Static::Rigid {
            value: head_type, ..
        }) = self.head_typed(level, head)
        {
            return self.built_over_names(level, head_type, argument);
        }
        if let Bound::Type(typed) = callee
            && self.applies_over_names(typed)
        {
            return self.applied_over_names(level, node, typed, argument);
        }
        // A list, a dict or a string at the head is read, never called: no route.
        if let Some(read) = self.read(level, node, (head, callee), argument)? {
            return Ok(read);
        }
        self.route_by_name(level, node, callee, None);
        match self.callee(callee) {
            Some(callee) => self.called(level, callee, argument, node),
            None => {
                let typed = self.part(level, argument)?;
                if porous_site(self.types, typed)
                    && !self.holds_nothing_minted_part(level, argument, typed)?
                {
                    self.exit(level);
                }
                Ok(unknown())
            }
        }
    }

    /// The function a call by name's head of the static type `head` calls, read as a keyworded
    /// use's lone candidate: its parameters laid out as one class, in symbol order. `None` where
    /// the load knows of no function there.
    fn callee(&self, head: Bound<'o>) -> Option<Callee<'p>> {
        let (types, scratch) = (self.types, self.scratch);
        let (function, rebounds, (question, exact)) = match head {
            Bound::Type(interval) => {
                let (question, exact) = judge::exact_decided(self, types, scratch, interval);
                let rebounds = crate::scope::Rebounds::NONE;
                (
                    DeclaredType::Type(interval.upper),
                    rebounds,
                    (Some(question), exact),
                )
            }
            Bound::Scheme(scheme, rebounds) => {
                (DeclaredType::Scheme(scheme), rebounds, (None, Some(true)))
            }
        };
        let view = function.view(types);
        // A run-bound head's call is typed by its rule ([`applied_over_names`]); any other
        // variable's is the run's.
        let body = match function {
            DeclaredType::Type(upper) => judge::node_unless_variable(types, upper)?,
            DeclaredType::Scheme(_) => view.body,
        };
        let TypeNode::KFunction { params, ret } = body else {
            return None;
        };
        let mut sorted = BumpVec::with_capacity_in(params.len(), scratch);
        sorted.extend(params.iter());
        sorted.sort_unstable_by_key(|(name, _)| name.symbol());
        let mut elements = BumpVec::with_capacity_in(sorted.len(), scratch);
        elements.extend(
            sorted
                .iter()
                .map(|(_, param)| DispatchTokenElement::Slot(*param)),
        );
        let classes = scratch.alloc_slice_fill_copy(sorted.len(), 0u16);
        // The shape's group may be numbered otherwise than the callee's, and nothing reads one
        // through the other: the shape is judged and returns through its own group, and the frame
        // solves the callee's.
        let shape = types
            .shape_scheme(
                scratch,
                view.group.names,
                view.group.bounds,
                view.group.binding,
                &elements,
                classes,
                ret,
            )
            .expect("a scheme's own group is never refused");
        let wanted = match function {
            DeclaredType::Type(_) => Some(record_type(types, scratch, params.iter())),
            DeclaredType::Scheme(_) => None,
        };
        let own = rebounds.laid(scratch);
        // Each bound over names, at its variable's position in the shape's group.
        let rebounds = crate::scope::Rebounds(
            scratch.alloc_slice_fill_iter(
                (rebounds.0.iter())
                    .map(|(at, bound)| (shape.quantifier_map[usize::from(*at)] as u8, *bound)),
            ),
        );
        Some(Callee {
            function,
            rebounds: own,
            shape: Shaped {
                ty: shape.handle,
                rebounds,
                pins: crate::scope::Pins::NONE,
            },
            names: scratch.alloc_slice_fill_iter(sorted.iter().map(|(name, _)| *name)),
            wanted,
            exact: exact == Some(true),
            undecided: exact.is_none().then_some(question).flatten(),
            solving: self.solving(shape.handle),
        })
    }

    /// The static type `payload` of a call by name's argument laid onto `callee`'s slots: each
    /// slot the field of its name at each end, `Never` below and `Any` above where that end is no
    /// record. Records are width-superset, so every carried record lies above the lower end and
    /// names no field it lacks, and lies under the upper end and names every field it names:
    /// `None` where the lower end is a record lacking a parameter, or the upper end a record naming
    /// a field no parameter declares — the call can never name the parameters exactly. An end
    /// that is a variable is laid through the rule a binding closes
    /// ([`laid_over_names`](Self::laid_over_names)), whose question joins `asks`.
    fn laid_out(
        &self,
        callee: Callee<'_>,
        payload: Interval,
        scan: &mut ScanSite<'_, 'p>,
    ) -> Option<&'p [Interval]> {
        let types = self.types;
        let variable = |end: Parametric| judge::node_unless_variable(types, end).is_none();
        if variable(payload.lower) || variable(payload.upper) {
            return self.laid_over_names(callee, payload, scan);
        }
        let fields = |end: Parametric| match judge::node_unless_variable(types, end)? {
            TypeNode::Record { fields } => Some(fields),
            _ => None,
        };
        let (lower, upper) = (fields(payload.lower), fields(payload.upper));
        let declares =
            |field: BinderSymbol| (callee.names.iter()).any(|name| name.symbol() == field.symbol());
        if lower.is_some_and(|lower| {
            (callee.names.iter()).any(|name| lower.get(name.symbol()).is_none())
        }) || upper.is_some_and(|upper| upper.keys().any(|field| !declares(field)))
        {
            return None;
        }
        let mut laid = BumpVec::with_capacity_in(callee.names.len(), self.scratch);
        laid.extend(callee.names.iter().map(|name| {
            Interval {
                lower: (lower.and_then(|lower| lower.get(name.symbol())))
                    .unwrap_or_else(|| KType::NEVER.into()),
                upper: (upper.and_then(|upper| upper.get(name.symbol())))
                    .unwrap_or_else(|| KType::ANY.into()),
            }
        }));
        Some(laid.leak())
    }

    /// [`laid_out`](Self::laid_out) where an end of `payload` is a variable, whose binding decides
    /// whether it is a record: each slot's ends the outputs of [`Rule::LaidOut`], whose closed rule
    /// is the closed layout, so they are the same at load and under every binding. `None` where
    /// every binding can never name the parameters, as the ask whether one can, pushed onto
    /// `scan`, decides.
    fn laid_over_names(
        &self,
        callee: Callee<'_>,
        payload: Interval,
        scan: &mut ScanSite<'_, 'p>,
    ) -> Option<&'p [Interval]> {
        let (types, scratch) = (self.types, self.scratch);
        let any = Parametric::from(KType::ANY);
        let mut fields = BumpVec::with_capacity_in(callee.names.len(), scratch);
        fields.extend(callee.names.iter().map(|name| (*name, any)));
        let names = types.record(scratch, &fields);
        let operands = [payload.lower, payload.upper, names].map(DeclaredType::Type);
        let rule = Rule::LaidOut {
            slots: callee.names.len() as u8,
        };
        let question = Question::Defined {
            rule,
            operands: collect(scratch, operands.iter().copied()),
        };
        let rigid = judge::defined(self, types, scratch, rule, &operands).0;
        let decided = scan.ask(AskRole::LaysOut, question, rigid.map(Answer::Bool));
        if let Some(SiteAnswer::Refused(_)) = decided {
            return None;
        }
        let mut undecided = BumpVec::with_capacity_in(callee.names.len() * 2, scratch);
        undecided
            .extend((0..callee.names.len()).flat_map(|_| [Parametric::from(KType::NEVER), any]));
        let ruled = judge::ruled(self, types, scratch, (rule, &operands), &undecided)?;
        // The outputs come in the record's field order: each name's pair read by its position.
        let Some(TypeNode::Record { fields: ordered }) = judge::node_unless_variable(types, names)
        else {
            unreachable!("a record type is a record")
        };
        let mut laid = BumpVec::with_capacity_in(callee.names.len(), self.scratch);
        for name in callee.names {
            let at = (ordered.iter())
                .position(|(field, _)| field.symbol() == name.symbol())
                .expect("each name is a field of the record over the names");
            laid.push(Interval {
                lower: ruled[2 * at],
                upper: ruled[2 * at + 1],
            });
        }
        Some(laid.leak())
    }

    /// A call by name `node` of `callee` over `argument`, judged as a keyworded use of its lone
    /// candidate: the argument [laid out](Self::laid_out) onto the slots, each solving slot's
    /// contribution recorded by the argument's site for the frame, and the shape judged class by
    /// class ([`judge_by_class`](crate::type_lattice::judge_by_class)). Refused where the argument
    /// can never name the parameters or fit them; `Never` where a field never arrives. Only an
    /// exact callee is judged: one known at most may bind a function admitting more, or naming
    /// other parameters, so its call is at most its return. A quantified callee's record literal
    /// types each field that is an instance site at its slot read through the group the other
    /// fields solve. A porous value at a porous slot is an exit unless it
    /// [holds nothing](Self::holds_nothing_minted) the body minted.
    fn called(
        &mut self,
        level: ChainLevel,
        callee: Callee<'p>,
        argument: &'graph ExpressionPart<'graph>,
        node: &'graph KExpression<'graph>,
    ) -> Result<Interval, ShapeError<'o>> {
        let mut uppers = BumpVec::new_in(self.scratch);
        let called = self.called_arriving(level, callee, argument, node, &mut uppers)?;
        Ok(self.arriving(&uppers, called))
    }

    /// [`called`](Self::called) where its argument arrives, each upper end the call runs only
    /// where it arrives pushed to `uppers`.
    fn called_arriving(
        &mut self,
        level: ChainLevel,
        callee: Callee<'p>,
        argument: &'graph ExpressionPart<'graph>,
        node: &'graph KExpression<'graph>,
        uppers: &mut BumpVec<'_, Parametric>,
    ) -> Result<Interval, ShapeError<'o>> {
        let never = Interval::point(KType::NEVER.into());
        // Known at most, the call is at most its return; where a binding decides the callee
        // exact, the decided name on that, `exact` the exact call's type.
        let at_most = |pass: &Self, exact: &dyn Fn(&Self) -> Interval| {
            let most = under(pass.returned(callee.shape.ty, None));
            Ok(match callee.undecided {
                Some(question) => pass.on_exact(question, most, exact(pass)),
                None => most,
            })
        };
        // The argument's whole static type, where it was typed whole.
        let mut whole = None;
        // What the call asks, in the order it is read ([`SiteRule::ByName`]): its fixed arms
        // first, then each instance slot check's refusal, in its own arm.
        let segment = self.chain[level].shape.segment();
        let site = self.site(level, argument);
        let mut scan = ScanSite::new(segment, site, SiteLayout::ByName, self.scratch);
        for _ in 0..=Contributing::NEVER_CALLED {
            scan.arm();
        }
        let mut checks = BumpVec::new_in(self.scratch);
        let (arguments, contributions, never_called) = match (callee.function, argument) {
            (DeclaredType::Scheme(_), ExpressionPart::RecordLiteral(fields)) => {
                let asked = (&mut scan, &mut checks);
                match self.literal(level, (callee, argument, fields, node), asked)? {
                    Some(((_, arguments, contributions), misfit)) => {
                        uppers.extend(arguments.iter().map(|each| each.upper));
                        (arguments, contributions, misfit)
                    }
                    None => return Ok(never),
                }
            }
            _ => {
                let payload = self.part_at(level, argument, callee.wanted)?;
                uppers.push(payload.upper);
                self.scan_arrives(&mut scan, &[payload.upper]);
                if self.never_arrives(&[payload.upper]) {
                    return Ok(never);
                }
                // A callee known at most may bind a function whose parameters admit more.
                let inexact = !callee.exact
                    && porous_site(self.types, payload)
                    && !self.holds_nothing_minted_part(level, argument, payload)?;
                let Some(arguments) = self.laid_out(callee, payload, &mut scan) else {
                    return match callee.exact {
                        true => Err(self.never(callee, payload, node)),
                        false => {
                            if inexact {
                                self.exit(level);
                            }
                            at_most(self, &|_| never)
                        }
                    };
                };
                uppers.extend(arguments.iter().map(|each| each.upper));
                if self.never_arrives(&uppers[1..]) {
                    return Ok(never);
                }
                if !callee.exact {
                    if inexact {
                        self.exit(level);
                    }
                    return at_most(self, &|pass| pass.exactly_called(callee, arguments));
                }
                let solving = callee.solving;
                let solves = |slot: usize| solving.get(slot) == Some(&true);
                let mut open = BumpVec::new_in(self.scratch);
                let asked = (&mut scan, &mut open);
                let contributions = match self.contributing(
                    level,
                    (arguments, &uppers[1..]),
                    solves,
                    node.source,
                    asked,
                ) {
                    Ok(contributions) => contributions,
                    Err(_) => return Ok(never),
                };
                whole = Some(payload);
                (arguments, contributions, self.never(callee, payload, node))
            }
        };
        if !self.unfilled && (contributions.iter()).any(|each| each.contributes()) {
            let recorded = collect(self.lay, contributions.iter().copied());
            self.record_named(level, self.site(level, argument), recorded);
        }
        let (types, scratch) = (self.types, self.scratch);
        // A call whose pin the load cannot know is left to the run, never read at the bound.
        let Some(shape) = self.by_name_pinned(level, node, callee, argument)? else {
            return Ok(unknown());
        };
        let callee = Callee { shape, ..callee };
        let minted_free = self.minted_free_fields(level, callee.names, argument, whole)?;
        if self.slot_exits(callee.shape.ty, arguments, minted_free) {
            self.exit(level);
        }
        // As a keyworded call's selection, the solve reads each slot that solves where its argument
        // contributes.
        let solved = (callee.solving.iter().zip(contributions).enumerate())
            .filter(|(_, (solves, each))| **solves && each.contributes())
            .fold(0u64, |mask, (position, _)| mask | 1 << position);
        let verdict = Question::verdict(types, scratch, callee.shape, arguments, solved);
        let judged = judge::verdict(self, types, scratch, verdict);
        let rigid = judge::rigid(&*self, types, scratch, &verdict);
        if let Some(SiteAnswer::Refused(_)) = scan.ask(AskRole::Verdict, verdict, rigid) {
            return Err(never_called);
        }
        let (lay, never) = (self.lay, DeclaredType::Type(Parametric::from(KType::NEVER)));
        let (_, laid) = scan.finish(lay, |arm| match arm {
            Contributing::CONTRIBUTIONS => Payload::Contributions(contributions),
            Contributing::NEVER => Payload::Type(never),
            Contributing::NEVER_CALLED => Payload::Refusal(resident(lay, never_called)),
            at => {
                let (_, check) = (checks.iter())
                    .find(|(arm, _)| *arm == at)
                    .expect("every arm past the fixed ones is a check's");
                Payload::Refusal(resident(lay, *check))
            }
        });
        if let Some(question) = laid {
            self.lay_question(question);
        }
        if !self.unfilled {
            self.trace_by_name(level, node, judged.solve.intervals());
        }
        Ok(self.registered_return(callee.shape.ty, judged.solve.intervals(), false))
    }

    /// `callee`'s shape with each variable a parameter binds pinned to the type the call by name
    /// `node`'s `argument` names at that parameter: a field of a record literal, written as a type
    /// ([`slot_pinned`](Self::slot_pinned)). An argument that is no record literal writes no type,
    /// so a callee one of whose parameters binds a variable refuses it. `None` where the load
    /// cannot know some pin.
    fn by_name_pinned(
        &self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        callee: Callee<'p>,
        argument: &'graph ExpressionPart<'graph>,
    ) -> Result<Option<Shaped<'p>>, ShapeError<'o>> {
        let DeclaredType::Scheme(scheme) = callee.shape.ty else {
            return Ok(Some(callee.shape));
        };
        let group = scheme.group(self.types);
        if (0..group.binding.len()).all(|variable| group.named_by(variable).is_none()) {
            return Ok(Some(callee.shape));
        }
        let fields: &[(BinderSymbol, ExpressionPart<'graph>)] = match argument {
            ExpressionPart::RecordLiteral(fields) => fields,
            _ => &[],
        };
        let mut named = BumpVec::with_capacity_in(callee.names.len(), self.scratch);
        let mut wanted = BumpVec::with_capacity_in(callee.names.len(), self.scratch);
        for name in callee.names {
            match fields.iter().find(|(field, _)| field == name) {
                Some((_, part)) => {
                    named.push(self.named_type(level, part));
                    wanted.push(Wanted::Evaluated(part));
                }
                None => {
                    named.push(None);
                    wanted.push(Wanted::Evaluated(argument));
                }
            }
        }
        self.slot_pinned(level, node, callee.shape, &named, &wanted)
    }

    /// The type of a call by name of `callee` over `arguments` where the callee is exact, as a
    /// binding deciding it exact types it: its verdict's return, `Never` where it never runs. An
    /// unquantified callee's slots solve nothing, so none contributes.
    fn exactly_called(&self, callee: Callee<'_>, arguments: &[Interval]) -> Interval {
        let (types, scratch) = (self.types, self.scratch);
        let verdict = Question::verdict(types, scratch, callee.shape, arguments, 0);
        let judged = judge::verdict(self, types, scratch, verdict);
        match judged.verdict {
            Verdict::Never => Interval::point(KType::NEVER.into()),
            _ => self.registered_return(callee.shape.ty, judged.solve.intervals(), false),
        }
    }

    /// The type on whether a call by name's callee is exact, `question`: each end the decided name
    /// on it, `most` where it is not and `exact` where it is.
    fn on_exact(&self, question: Question<'_>, most: Interval, exact: Interval) -> Interval {
        let (types, scratch) = (self.types, self.scratch);
        let end = |no, yes| judge::on_answer(self, types, scratch, (question, None), (no, yes));
        Interval {
            lower: end(most.lower, exact.lower),
            upper: end(most.upper, exact.upper),
        }
    }

    /// A quantified callee's record literal `fields`, the argument of the call by name `node`:
    /// each field that is no instance site typed, then each that is at its slot, wanted at the
    /// slot read through the group the others solve ([`instances`](Self::instances)), and the
    /// record recorded by the argument's site. `None` where a field never arrives. Refused where
    /// the fields do not name the parameters exactly, or where the other fields can never fit their
    /// slots. What it asks is pushed onto the call's question, each instance slot check's refusal
    /// joining `checks` in an arm of its own ([`called_arriving`](Self::called_arriving)). Beside
    /// what it lays, the call's refusal as worded over the fields' upper ends.
    fn literal(
        &mut self,
        level: ChainLevel,
        (callee, argument, fields, node): ByNameLiteral<'p, 'graph>,
        (scan, checks): (
            &mut ScanSite<'_, 'p>,
            &mut BumpVec<'_, (u16, ShapeError<'o>)>,
        ),
    ) -> Result<Option<(Laid<'p, 'o>, ShapeError<'o>)>, ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let slot_of = |name: BinderSymbol| {
            (callee.names.iter()).position(|each| each.symbol() == name.symbol())
        };
        let mut typed = BumpVec::with_capacity_in(fields.len(), scratch);
        let mut sites = BumpVec::new_in(scratch);
        for (name, value) in fields.iter() {
            let Some((instanced, instancing, at)) = self.instance_site(level, value)? else {
                typed.push(Some(self.part(level, value)?));
                continue;
            };
            // A field naming no parameter refuses the call below, before it is made.
            if let Some(position) = slot_of(*name) {
                sites.push(InstanceArgument {
                    position,
                    part: value,
                    instanced,
                    instancing,
                    at,
                });
            }
            typed.push(None);
        }
        // Each field's upper end, an untyped instance field's at `Any`: what a refusal names.
        let uppers = |typed: &[Option<Interval>]| {
            let each = fields.iter().zip(typed.iter());
            record_type(
                types,
                scratch,
                each.map(|((name, _), typed)| {
                    (*name, typed.map_or(KType::ANY.into(), |typed| typed.upper))
                }),
            )
        };
        let names_exactly = fields.len() == callee.names.len()
            && fields.iter().all(|(name, _)| slot_of(*name).is_some());
        if !names_exactly {
            return Err(self.never(callee, under(uppers(&typed)), node));
        }
        let mut arriving = BumpVec::new_in(scratch);
        arriving.extend((typed.iter().flatten()).map(|typed| typed.upper));
        if self.never_arrives(&arriving) {
            let never = Interval::point(KType::NEVER.into());
            self.record_part(level, self.site(level, argument), never);
            return Ok(None);
        }
        let mut arguments = BumpVec::with_capacity_in(callee.names.len(), scratch);
        arguments.resize(callee.names.len(), unknown());
        for ((name, _), typed) in fields.iter().zip(typed.iter()) {
            if let (Some(typed), Some(slot)) = (typed, slot_of(*name)) {
                arguments[slot] = *typed;
            }
        }
        let solving = callee.solving;
        let solves = |slot: usize| {
            solving.get(slot) == Some(&true) && !sites.iter().any(|site| site.position == slot)
        };
        let mut open = BumpVec::new_in(scratch);
        let contributions = match self.contributing(
            level,
            (&arguments, &arriving),
            solves,
            node.source,
            (&mut *scan, &mut open),
        ) {
            Ok(contributions) => contributions,
            Err(_) => return Ok(None),
        };
        let misfit = self.never(callee, under(uppers(&typed)), node);
        // A slot's instance is wanted through what the others contribute: asked after them.
        if !sites.is_empty() {
            let made = match self.instances(
                Some(callee.shape.ty),
                callee.solving,
                &sites,
                &arguments,
                contributions,
            ) {
                // One callee: a binding leaving its slot unfixed refuses the call there, as one
                // leaving no instance under it does.
                Ok((made, made_checks)) => {
                    for check in made_checks.iter() {
                        let refusal = scan.arm();
                        checks.push((refusal, check.refusal));
                        let role = AskRole::Check {
                            when: check.when,
                            refusal,
                        };
                        let rigid = judge::rigid(&*self, types, scratch, &check.question);
                        scan.ask(role, check.question, rigid);
                    }
                    made
                }
                Err(None) => return Err(misfit),
                Err(Some(error)) => return Err(error),
            };
            for (site, made) in sites.iter().zip(made.iter()) {
                self.record_instance(level, site, *made);
                arguments[site.position] = made.0;
                let field = fields
                    .iter()
                    .position(|(_, value)| std::ptr::eq(value, site.part));
                typed[field.expect("an instance site is a field's value")] = Some(made.0);
            }
        }
        let field = |index: usize| typed[index].expect("every field is typed");
        let ends = |end: fn(Interval) -> Parametric| {
            let each = fields.iter().enumerate();
            record_type(
                types,
                scratch,
                each.map(|(index, (name, _))| (*name, end(field(index)))),
            )
        };
        let payload = Interval {
            lower: ends(|each| each.lower),
            upper: ends(|each| each.upper),
        };
        let fields = collect(scratch, arguments.iter().map(|each| each.upper));
        let recorded = self.arriving(fields, payload);
        self.record_part(level, self.site(level, argument), recorded);
        Ok(Some(((payload, arguments.leak(), contributions), misfit)))
    }

    /// `CallNeverSatisfied` for the call by name `node` of `callee`, read through its bounds, over
    /// an argument of the static type `payload` [shown against](crate::scope::shown_against) its
    /// parameters, which the refusal names beside it unless `callee` is quantified and names them
    /// itself.
    fn never(
        &self,
        callee: Callee<'_>,
        payload: Interval,
        node: &KExpression<'_>,
    ) -> ShapeError<'o> {
        let (types, scratch) = (self.types, self.scratch);
        let TypeNode::KFunction { params, .. } = callee.function.view(types).body else {
            unreachable!("a callee is a function")
        };
        let parameters = record_type(types, scratch, params.iter());
        ShapeError::CallNeverSatisfied {
            callee: callee.function,
            rebounds: callee.rebounds.laid(self.lay),
            payload,
            parameters,
            at: node.source,
        }
    }

    /// `ret`, a return under its own group, read through that group's `intervals` — each variable
    /// at `[Never, bound]` where there are none — keeping every lexical variable.
    fn through(&self, ret: Parametric, intervals: Option<&[Interval]>) -> Parametric {
        // The group's own variables at their solve's intervals: a substitution, which commutes.
        judge::read_points(
            self.types,
            self.scratch,
            ret,
            Side::Above,
            &mut |variable| match variable {
                Variable::Quantified { index, bound } => Some(
                    intervals
                        .and_then(|all| all.get(index).copied())
                        .unwrap_or(Interval::within(bound)),
                ),
                _ => None,
            },
        )
    }

    /// `shape`'s declared return read through its own group's `intervals`.
    fn returned(
        &self,
        shape: DeclaredType<Parametric>,
        intervals: Option<&[Interval]>,
    ) -> Parametric {
        let ret = match shape {
            DeclaredType::Type(shape) => shape_return(shape, self.types),
            DeclaredType::Scheme(scheme) => scheme_return(scheme, self.types),
        };
        self.through(ret.expect("a registered shape returns"), intervals)
    }

    /// The type an application's head denotes, where the load knows it closed.
    fn head_handle(
        &self,
        level: ChainLevel,
        head: &'graph ExpressionPart<'graph>,
    ) -> Option<KType> {
        match self.head_typed(level, head)? {
            Static::Closed(handle) => Some(handle),
            _ => None,
        }
    }

    /// The type an application's head denotes, as the load types it — closed, or rigid over the
    /// run-bound names it reads: a builtin type, a type binder, or a type expression. `None` for
    /// any other head.
    fn head_typed(
        &self,
        level: ChainLevel,
        head: &'graph ExpressionPart<'graph>,
    ) -> Option<StaticType<'o>> {
        let shape = self.chain[level].shape;
        match head {
            ExpressionPart::Type(_) => {
                let coordinate = shape.mention(shape.site(head))?.coordinate;
                if let Coordinate::Builtin(index) = coordinate {
                    return match self.builtins.get(index) {
                        Value::Type(value) => Some(Static::Closed(value.handle())),
                        _ => None,
                    };
                }
                let (at, slot) = self.landed_slot(level, coordinate)?;
                let holder = self.chain[at].shape;
                holder.declarations(slot)?;
                Some(self.declared_cell(holder, slot))
            }
            ExpressionPart::SigiledTypeExpr(_) | ExpressionPart::RecordType(_) => {
                Some(self.type_cell(shape, shape.site(head)))
            }
            _ => None,
        }
    }

    /// Whether an application whose head is of the static type `typed` is read over names: its
    /// upper end a run-bound name, or a piece of one, whose bound guarantees no container, so a
    /// binding decides whether it reads, calls or neither.
    fn applies_over_names(&self, typed: Interval) -> bool {
        let (types, scratch) = (self.types, self.scratch);
        let upper = typed.upper;
        let piece = |step| judge::projection(types, scratch, upper, step).is_some();
        let container = piece(Step::Element)
            || (piece(Step::Key) && piece(Step::Value))
            || judge::rigid_within(types, scratch, upper, KType::STR)
            || judge::rigid_within(types, scratch, upper, KType::ANY_CODE);
        judge::node_unless_variable(types, upper).is_none()
            && judge::names_held(types, scratch, upper) == judge::Names::RunBound
            && !container
    }

    /// `(head argument)` over a head of the static type `typed`, written over run-bound names
    /// ([`applies_over_names`](Self::applies_over_names)): its ends the outputs of
    /// [`Rule::Application`], whose closed rule is the closed walk's read or call by name, so it is
    /// the same at load and under every binding. The argument is typed at the record a call wants
    /// ([`Rule::Wanted`]). Refused where a binding refuses it: the closed walk words the refusal.
    /// Routed, and porous, as a call of a callee the load does not know.
    fn applied_over_names(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        typed: Interval,
        argument: &'graph ExpressionPart<'graph>,
    ) -> Result<Interval, ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let head = [DeclaredType::Type(typed.upper)];
        let Ok(wanted) = judge::ruled_one(self, types, scratch, Rule::Wanted, &head);
        let payload = self.part_at(level, argument, wanted)?;
        let result = Parametric::from(super::builtins::result_type(self.builtins));
        // A member read off a module the load cannot see may be quantified, which no type written
        // over names holds: its call reads the member whole off the type the module carries.
        let member = judge::unseen_member(self, types, typed.upper);
        let (rule, read) = match member {
            Some((name, carried)) => (Rule::MemberApplication(name), carried),
            None => (Rule::Application, typed.upper),
        };
        let operands =
            [typed.lower, read, payload.lower, payload.upper, result].map(DeclaredType::Type);
        let refusal = ShapeError::ReadNeverSatisfied {
            container: typed.upper,
            argument: payload.upper,
            member,
            at: node.source,
        };
        // Refused where a binding makes the head opaque, which no application reads, then where
        // the rule is undefined, here or under a binding, as the closed walk words it.
        let site = self.node_site(level, node);
        let mut chain = self.refusals(level, site, SiteLayout::Application);
        let opaque = Question::Under {
            a: Parametric::from(KType::ANY_VALUE),
            b: typed.lower,
        };
        let opaque_now = judge::rigid(self, types, scratch, &opaque);
        let applied = self.opaque_use(level, &node.parts[0].value, OpaqueUse::Applied, node.source);
        let role = |refusal| AskRole::Opaque { refusal };
        chain.refuses(role, opaque, opaque_now, applied)?;
        let rigid = judge::defined(self, types, scratch, rule, &operands).0;
        let defined = Question::Defined {
            rule,
            operands: collect(scratch, operands.iter().copied()),
        };
        let role = |refusal| AskRole::Defined { refusal };
        chain.refuses(role, defined, rigid.map(Answer::Bool), refusal)?;
        self.lay_refusals(chain);
        let undecided = [KType::NEVER.into(), KType::ANY.into()];
        let ruled = judge::ruled(self, types, scratch, (rule, &operands), &undecided);
        let applied = match ruled {
            Some([lower, upper]) => Interval {
                lower: *lower,
                upper: *upper,
            },
            _ => unknown(),
        };
        // A member read off an unseen module may be quantified, which a call by name never solves:
        // the call decides its route.
        let over_names = member.is_none().then_some(applied.upper);
        self.route_by_name(level, node, Bound::Type(typed), over_names);
        if porous_site(self.types, payload)
            && !self.holds_nothing_minted_part(level, argument, payload)?
        {
            self.exit(level);
        }
        Ok(applied)
    }

    /// `(head argument)` where the head denotes `head_type`, a type written over run-bound names:
    /// each end the construction of the type a binding gives the head over the payload's end
    /// ([`Rule::Construction`]), so it is the type a fresh load with the binding declared
    /// constructs.
    fn built_over_names(
        &mut self,
        level: ChainLevel,
        head_type: Parametric,
        argument: &'graph ExpressionPart<'graph>,
    ) -> Result<Interval, ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let payload = self.part(level, argument)?;
        let end = |upper: bool, end: Parametric| {
            let operands = [DeclaredType::Type(head_type), DeclaredType::Type(end)];
            let rule = Rule::Construction { upper };
            let undecided = Parametric::from(if upper { KType::ANY } else { KType::NEVER });
            judge::ruled(self, types, scratch, (rule, &operands), &[undecided])
                .map_or(undecided, |ended| ended[0])
        };
        let ends = Interval {
            lower: end(false, payload.lower),
            upper: end(true, payload.upper),
        };
        Ok(ends)
    }

    /// A keyworded use: its arguments typed, each candidate judged against them — a builtin through
    /// its rule too, over what each slot holds as written — and the use narrowed, or a candidate
    /// selected, where no *maybe* one is left and one ranks first. Its static type is
    /// [`selection_type`](Self::selection_type)'s: each candidate's return on what it does at the
    /// call as every binding agrees, so it is the same at load and under every binding.
    fn narrow(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        list: &'graph CandidateList<'graph>,
    ) -> Result<Interval, ShapeError<'o>> {
        let mut uppers = BumpVec::new_in(self.scratch);
        // A part this use typed ahead and did not take again is typed afresh by any other.
        let ahead = self.chain[level].ahead.len();
        let narrowed = self.narrow_arriving(level, node, list, &mut uppers);
        self.chain[level].ahead.truncate(ahead);
        Ok(self.arriving(&uppers, narrowed?))
    }

    /// [`narrow`](Self::narrow) where its arguments arrive, their upper ends pushed to `uppers`.
    fn narrow_arriving(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        list: &'graph CandidateList<'graph>,
        uppers: &mut BumpVec<'_, Parametric>,
    ) -> Result<Interval, ShapeError<'o>> {
        let (types, scratch) = (self.types, self.scratch);
        let wanted = slots(node, scratch);
        let mut given = BumpVec::with_capacity_in(wanted.len(), scratch);
        // Each argument that is an instance site is typed per candidate, at the slot it fills.
        let mut sites = BumpVec::new_in(scratch);
        for (position, wanted) in wanted.iter().enumerate() {
            let site = match wanted {
                Wanted::Evaluated(part) => {
                    self.instance_site(level, part)?.map(|site| (part, site))
                }
                Wanted::Label(_) => None,
            };
            if let Some((part, (instanced, instancing, at))) = site {
                sites.push(InstanceArgument {
                    position,
                    part,
                    instanced,
                    instancing,
                    at,
                });
                given.push(Given {
                    typed: unknown(),
                    names: None,
                });
                continue;
            }
            let each = match wanted {
                Wanted::Label(name) => Given {
                    typed: Interval::point(
                        match name {
                            BinderSymbol::Type(_) => KType::TYPE_NAME_TOKEN,
                            _ => KType::IDENTIFIER,
                        }
                        .into(),
                    ),
                    names: Some(std::slice::from_ref(scratch.alloc(*name))),
                },
                Wanted::Evaluated(part) => Given {
                    typed: self.part(level, part)?,
                    names: written_names(part, scratch),
                },
            };
            given.push(each);
        }
        // A field read through a run-bound name whose bound licenses no such member is refused
        // where the program loads, never by a binding.
        if node.cache().builtin_shape().map(|form| form.id) == Some(BuiltinShapeId::Attribute)
            && let [receiver, label] = &given[..]
            && let Some([name]) = label.names
            && judge::read_licensed(self, types, scratch, receiver.typed.upper, *name)
                == Some(false)
        {
            let shape = self.chain[level].shape;
            let written = judge::lexical_level(types, receiver.typed.upper).and_then(|variable| {
                (self.shapes).written_bound(shape.segment(), LexicalLevel::of_node(variable))
            });
            return Err(ShapeError::NoField {
                of: receiver.typed.upper,
                written,
                field: *name,
                at: node.source,
            });
        }
        // A `MODULE` body's value members are its text's, whatever its members carry, and a module
        // the load computes declares its signature's: a read of one it never binds refuses the
        // load, as a type member's does.
        if node.cache().builtin_shape().map(|form| form.id) == Some(BuiltinShapeId::Attribute)
            && let [receiver, label] = &given[..]
            && let Some([member @ BinderSymbol::Value(_)]) = label.names
            && judge::closed_point(types, receiver.typed).is_none()
            && let Some(Wanted::Evaluated(part)) = wanted.first()
        {
            let lacking = match self.tree(level, part)? {
                Tree::Body { body, .. } if self.shapes.shape_at(body).slot(*member).is_none() => {
                    let signature = self.signature_of(self.shapes.shape_at(body));
                    Some(signature.unwrap_or(KType::EMPTY_SIGNATURE))
                }
                Tree::Digest(
                    _,
                    Some(Bare {
                        signature: Some(signature),
                        ..
                    }),
                ) if !judge::bound_declares(
                    &judge::NoMarks,
                    types,
                    scratch,
                    (*signature).into(),
                    *member,
                ) =>
                {
                    Some(*signature)
                }
                _ => None,
            };
            if let Some(of) = lacking {
                return Err(ShapeError::NoMember {
                    of: of.into(),
                    member: *member,
                    at: node.source,
                });
            }
        }
        let arguments = typed_of(&given, scratch);
        // What each argument names as a type, for a candidate's slot binding a variable.
        let mut named = BumpVec::with_capacity_in(wanted.len(), scratch);
        named.extend(wanted.iter().map(|wanted| match wanted {
            Wanted::Evaluated(part) => self.named_type(level, part),
            Wanted::Label(_) => None,
        }));
        // Only a porous argument's judgement is read.
        let mut minted_free = BumpVec::with_capacity_in(wanted.len(), scratch);
        for (wanted, typed) in wanted.iter().zip(arguments.iter()) {
            minted_free.push(match wanted {
                Wanted::Evaluated(part) if porous_site(types, *typed) => {
                    self.holds_nothing_minted_part(level, part, *typed)?
                }
                _ => false,
            });
        }
        let minted_free = minted_free.leak();
        let shape = self.chain[level].shape;
        let index = shape
            .candidate_lists()
            .position(self.node_site(level, node))
            .expect("a keyworded use's candidate list is recorded at its node");
        // A use one of whose arguments never arrives never runs its call.
        uppers.extend(arguments.iter().map(|argument| argument.upper));
        if self.never_arrives(uppers) {
            // Its lone candidate is the one the text selects, whose tree a call it never runs
            // keeps: a binding making an argument `Never` changes no tree.
            if let [Candidate::One(coordinate)] = list.candidates {
                self.set_narrowing(level, index, Narrowing::Selected(*coordinate));
            }
            return Ok(Interval::point(KType::NEVER.into()));
        }
        // What each argument contributes where some candidate's slot solves from it: an instance
        // argument and a label their carried types. No other argument is read, so a type capture
        // is added only where a solve reads it.
        let mut solved = BumpVec::with_capacity_in(wanted.len(), scratch);
        solved.resize(wanted.len(), false);
        let mut reads = BumpVec::with_capacity_in(list.candidates.len(), scratch);
        reads.extend(
            (list.candidates.iter()).map(|candidate| self.read_candidate(level, *candidate)),
        );
        let reads = reads.leak();
        for read in reads.iter() {
            for (each, solves) in solved.iter_mut().zip(read.solving) {
                *each |= *solves;
            }
        }
        let segment = self.chain[level].shape.segment();
        let site = self.node_site(level, node);
        let mut scan = ScanSite::new(segment, site, SiteLayout::Contribution, scratch);
        scan.arm();
        scan.arm();
        let solves = |position: usize| {
            matches!(wanted[position], Wanted::Evaluated(_))
                && solved[position]
                && !sites.iter().any(|site| site.position == position)
        };
        // The upper ends holding a variable whose contribution a binding decides.
        let mut open = BumpVec::new_in(scratch);
        let contributions = match self.contributing(
            level,
            (arguments, uppers),
            solves,
            node.source,
            (&mut scan, &mut open),
        ) {
            Ok(contributions) => contributions,
            Err(_) => return Ok(Interval::point(KType::NEVER.into())),
        };
        // The positions whose upper end a solve reads, at every binding alike: a bit each. Only a
        // quantified shape solves, and the load refuses one too wide for a bit each.
        let mut pinned = 0u64;
        // Whether an argument a solve reads is unknown, or a candidate the load cannot read — a
        // hole a `USING` fills — either of which leaves the use to the call.
        let mut left_to_call = reads
            .iter()
            .any(|read| matches!(read.known, Known::Unknown));
        for (position, contribution) in contributions.iter().enumerate() {
            left_to_call |= matches!(contribution, Contribution::Carried);
            if !matches!(contribution, Contribution::Unsolving | Contribution::Unread) {
                pinned |= 1 << position;
            }
        }
        let contributes = contributions
            .iter()
            .any(|contribution| contribution.contributes());
        if contributes {
            self.lay_contributions(scan, contributions);
        }
        let ends: &[Parametric] = uppers;

        // Each argument as a refusal lists it: its upper end, or an instance argument's scheme.
        let lay = self.lay;
        let typed = |position: usize, argument: Interval| match sites
            .iter()
            .find(|site| site.position == position)
        {
            Some(InstanceArgument {
                instancing: Instancing::Scheme(scheme, _),
                ..
            }) => DeclaredType::Scheme(*scheme),
            Some(InstanceArgument {
                instancing: Instancing::Member { typed, .. },
                ..
            }) => DeclaredType::Type(typed.upper),
            None => DeclaredType::Type(argument.upper),
        };
        let uppers = || {
            collect(
                lay,
                (arguments.iter().enumerate()).map(|(at, each)| typed(at, *each)),
            )
        };
        // Each member argument, which a refusal lists at the type its module declares it at.
        let listed_members = || {
            let mut listed = BumpVec::new_in(scratch);
            for site in sites.iter() {
                if let Instancing::Member { name, carried, .. } = site.instancing {
                    listed.push((site.position as u16, name, carried));
                }
            }
            collect(lay, listed.iter().copied())
        };

        let mut judged = BumpVec::with_capacity_in(list.candidates.len(), scratch);
        // What the selection question asks of each judged candidate, beside it.
        let mut askings = BumpVec::with_capacity_in(list.candidates.len(), scratch);
        // What each judged candidate returns where it runs, and whether one the load does not know
        // is among them.
        let mut answered = false;
        let mut arms = BumpVec::with_capacity_in(list.candidates.len(), scratch);
        let mut unknown_kept = false;
        // The first candidate a builtin's need dropped, by its position, beside the refusal naming
        // what its argument lacks.
        let mut dropped = None;
        // The last refusal of an instance argument a candidate was dropped over.
        let mut refused = None;
        // Each judged candidate's position among those asked, and how many judged past the most
        // a use keeps.
        let (mut counter, mut excess) = (AskedCounter::default(), 0);
        for (position, (candidate, read)) in list.candidates.iter().zip(reads.iter()).enumerate() {
            // Unfilled code holds no function at an unmarked key's hole.
            if self.unfilled && self.hole(level, *candidate) {
                continue;
            }
            let known = read.known;
            // At this candidate, each instance argument is exactly the instance its slot makes.
            let (mut here, mut given_here) = (arguments, &given[..]);
            let mut instances: &[Made<'_>] = &[];
            // What each instance argument's slot asks of the candidate where a binding decides it.
            let mut checks: &[Check<'_, '_>] = &[];
            if !sites.is_empty() {
                match self.instances(
                    known.shape(),
                    read.solving,
                    &sites,
                    arguments,
                    contributions,
                ) {
                    Ok((made, asked)) => (instances, checks) = (made, asked),
                    Err(error) => {
                        refused = error.or(refused);
                        continue;
                    }
                }
                let mut read = BumpVec::with_capacity_in(given.len(), scratch);
                read.extend(given.iter().copied());
                for (site, (instance, _)) in sites.iter().zip(instances.iter()) {
                    read[site.position].typed = *instance;
                }
                given_here = read.leak();
                here = typed_of(given_here, scratch);
            }
            // A surfaced key's list is exactly its head where one head is the whole of the key: a
            // body definition, or a closed signature head, which every function a header or view
            // offers there is retyped to. Otherwise it may hold functions admitting more than the
            // head it is typed by, so it is at most *maybe*.
            let surfaced = read.surfaced;
            let exact = surfaced.is_some_and(|heads| match heads {
                [SurfacedHead::Body { .. }] => true,
                [SurfacedHead::Signature { .. }] => matches!(known, Known::Closed(_)),
                _ => false,
            });
            let builtin = self.builtin(*candidate);
            // What every binding judges alike, beside what the walk judges, its rigid answer
            // among it: the call's type reads the first, its selection the second.
            let mut asked = None;
            let shaped = match known.shaped() {
                Some(shaped) => match self.slot_pinned(level, node, shaped, &named, &wanted) {
                    Ok(shaped) => shaped,
                    Err(error) => {
                        refused = Some(error);
                        continue;
                    }
                },
                None => None,
            };
            let (mut verdict, intervals, running) = match shaped {
                Some(shaped) => {
                    let registered = shaped.ty;
                    let solves = (read.solving.iter().enumerate())
                        .filter(|(_, solves)| **solves)
                        .fold(0u64, |mask, (position, _)| mask | 1 << position);
                    let alike = solve_read(types, scratch, here, pinned & solves);
                    let rigid = judge::judged(types, scratch, shaped, alike);
                    // The verdict over the arguments as the solve reads them, which a binding
                    // making an upper end `Any` reads whole, as a fresh load does.
                    let question = Question::verdict(types, scratch, shaped, here, pinned & solves);
                    if contributes {
                        here = self.solved_from(read.solving, here, contributions);
                    }
                    debug_assert!(here == alike, "the solve reads the arguments alike");
                    asked = Some(question);
                    let judged = judge::judged_verdict(self, types, scratch, question, rigid);
                    (
                        judged.verdict,
                        judged.solve.intervals(),
                        Some((registered, rigid, alike)),
                    )
                }
                None => {
                    unknown_kept = true;
                    (Verdict::Maybe, None, None)
                }
            };
            let alike = running.map_or(Verdict::Maybe, |(_, rigid, _)| rigid.verdict);
            // A verdict a binding may give otherwise selects only through an answer.
            answered |= running.is_some() && verdict != alike;
            let mut ruled = None;
            let mut needs: &[(Interval, rules::SlotNeed<'_>, &[Lacking<'_, '_>])] = &[];
            if let Some(builtin) = builtin.filter(|_| alike != Verdict::Never) {
                let native = Native::of(builtin.id());
                let typed = rules::typed(self, native, builtin.ktype(), given_here, types, scratch);
                let lacked = |slot: usize, lacks: Option<Lacks>| {
                    lacks.map(|lacks| lacking(given_here[slot].typed.lower, lacks, node.source))
                };
                needs = scratch.alloc_slice_fill_iter(
                    (given_here.iter().zip(typed.needs.iter()).enumerate()).map(
                        |(slot, (at, need))| {
                            let lower = at.typed.lower;
                            let named = |name| match native {
                                Native::ModuleMember => {
                                    lacking(lower, Lacks::Member(name), node.source)
                                }
                                _ => lacking(lower, Lacks::Field(name), node.source),
                            };
                            let lacks: &[Lacking<'_, '_>] =
                                match rules::lacks(native, given_here, slot, types, scratch) {
                                    Lackable::Nothing => &[],
                                    Lackable::Rigid(lacks) => scratch.alloc_slice_copy(&[(
                                        None,
                                        lacking(lower, lacks, node.source),
                                    )]),
                                    Lackable::Named(names) => {
                                        scratch.alloc_slice_fill_iter(names.iter().map(|name| {
                                            let operands = [DeclaredType::Type(lower)];
                                            let asked = Question::Defined {
                                                rule: Rule::Lacks(*name),
                                                operands: scratch.alloc_slice_copy(&operands),
                                            };
                                            (Some(asked), named(*name))
                                        }))
                                    }
                                };
                            (at.typed, *need, lacks)
                        },
                    ),
                );
                if native == Native::ModuleMember && verdict != Verdict::Never {
                    self.member_retype(level, node, given_here, asked);
                }
                if let Some((slot, lacks)) = typed.dropped.filter(|_| verdict != Verdict::Never) {
                    verdict = Verdict::Never;
                    dropped =
                        dropped.or(Some((ListPosition(position as u16), lacked(slot, lacks))));
                }
                ruled = Some(typed.read);
            }
            if surfaced.is_some() {
                verdict = match verdict {
                    Verdict::Never if exact => Verdict::Never,
                    _ => Verdict::Maybe,
                };
            }
            // A candidate whose instance a binding may refuse runs only where it does not.
            if checks.iter().any(|check| check.exact) && verdict == Verdict::Always {
                verdict = Verdict::Maybe;
            }
            // A header's or view's frame retypes its value to the closed signature head's return,
            // a scheme's under the selection's own solution.
            let retyped = matches!(surfaced, Some([SurfacedHead::Signature { .. }]))
                && matches!(known, Known::Closed(_));
            let asked_at = match verdict {
                Verdict::Never => None,
                _ => {
                    let next = counter.mint();
                    excess += usize::from(next.is_none());
                    next
                }
            };
            if let Some(asked_at) = asked_at {
                // What it returns where it runs.
                arms.push(match (ruled, running) {
                    (Some(ruled), _) => ruled,
                    (None, Some((registered, rigid, read))) => {
                        let read = (registered, read);
                        let solved = judge::judged_intervals(self, types, scratch, read, rigid);
                        let surfaced = surfaced.is_some() && !retyped;
                        self.registered_return(registered, solved, surfaced)
                    }
                    (None, None) => unknown(),
                });
                let points = self.pointing(known.shape(), intervals, contributions);
                askings.push(Asking {
                    candidate: *candidate,
                    position: ListPosition(position as u16),
                    builtin: builtin.is_some(),
                    shape: known.shaped(),
                    verdict: asked,
                    checks,
                    wanted: wanted_at(&sites, instances, scratch),
                    needs,
                    surfaced: surfaced.is_some().then_some(exact),
                    points: points.map(|points| &*points.leak()),
                    retyped: known.shape().filter(|_| {
                        !self.unfilled && matches!(surfaced, Some([SurfacedHead::Signature { .. }]))
                    }),
                });
                judged.push(Judgement {
                    candidate: *candidate,
                    asked: asked_at,
                    known,
                    verdict,
                    intervals,
                    instances,
                });
            }
        }
        // A use keeps at most `MOST_KEPT` candidates, a bit each of its selection's kept set.
        if excess > 0 {
            return Err(ShapeError::TooManyKept {
                key: list.elements,
                kept: MOST_KEPT + excess,
                at: node.source,
            });
        }
        if contributes && !self.unfilled {
            let contributions = collect(self.lay, contributions.iter().copied());
            self.set_contributions(level, index, contributions);
        }
        // The narrowing law's unnarrowed load: see `unnarrowed`.
        if self.unnarrowed {
            self.use_exits(level, arguments, minted_free, &sites, &judged);
            return Ok(unknown());
        }
        // Each evaluated argument some binding may find opaque: one opaque at the load, or whose
        // lower end a binding may make an erasing type.
        let mut opaque = BumpVec::new_in(scratch);
        let mut opaque_parts = BumpVec::new_in(scratch);
        for (at, wanted) in wanted.iter().enumerate() {
            let Wanted::Evaluated(part) = wanted else {
                continue;
            };
            let lower = arguments[at].lower;
            if judge::may_erase(types, scratch, lower) {
                let refusal = self.opaque_use(level, part, OpaqueUse::LeftToCall, node.source);
                opaque.push((lower, refusal));
                opaque_parts.push(*part);
            }
        }
        // The refusal of a use no candidate admits where none was dropped over an instance
        // argument or a need narrowed by a name: each candidate with a shape names its refusal on
        // a line of its own, worded where it renders, and through the read of the opaque argument
        // `through`, where one is.
        let no_admitting = |through: Option<usize>| {
            let mut shapes = BumpVec::new_in(scratch);
            for (candidate, read) in list.candidates.iter().zip(reads.iter()) {
                let Some(shape) = read.known.shape() else {
                    continue;
                };
                if self.unfilled && self.hole(level, *candidate) {
                    continue;
                }
                shapes.push(shape);
            }
            let refusal = ShapeError::NoAdmittingCandidate {
                key: list.elements,
                arguments: collect(lay, arguments.iter().copied()),
                listed: match sites.is_empty() {
                    true => &[],
                    false => uppers(),
                },
                members: listed_members(),
                shapes: collect(lay, shapes.into_iter()),
                at: node.source,
            };
            match through {
                Some(at) => self.opaque(level, opaque_parts[at], refusal),
                None => refusal,
            }
        };
        // One candidate's own instance refusal, or every candidate's at once.
        let refused = refused.map(|refused| match list.candidates {
            [_] => refused,
            _ => ShapeError::NoInstanceAtCandidates {
                key: list.elements,
                at: node.source,
            },
        });
        // The selection question, laid at each outcome the walk takes below.
        let open = &open[..];
        let refusing = Refusing {
            key: list.elements,
            no_admitting: &no_admitting,
            uppers: &uppers,
            members: &listed_members,
            refused,
            dropped,
            left: left_to_call,
            opaque: Some(&*opaque.leak()).filter(|opaque| !opaque.is_empty()),
        };
        let plain = self.members_plain(&sites);
        let built = self.selection_of(
            level,
            node,
            list.candidates,
            (ends, open),
            (&askings, plain),
            &refusing,
        )?;
        let built = &built;
        // The load takes the selection's decision, each ask answered rigidly, as a binding answers
        // it from the stored question.
        let decision = built.decide(types, scratch);
        let layout = built.selection.layout;
        if let SiteAnswer::Refused(arm) = decision {
            let worded = built.worded(&refusing, node.source, scratch);
            self.lay_selection(level, node, (built, worded));
            return Err(worded[usize::from(arm)].expect("a selection refuses in a refusal's arm"));
        }
        // The call's type, from which candidates run as every binding agrees.
        let ran = match unknown_kept {
            true => unknown(),
            false => self.selection_type(built, &arms),
        };
        // Where the text selects no one candidate, an answer selects among those kept, and the
        // use's content tree is keyed on the call.
        let undecided = Some(built).filter(|_| !unknown_kept);
        let worded = match built.varies() {
            true => built.worded(&refusing, node.source, scratch),
            false => &[],
        };
        self.lay_selection(level, node, (built, worded));
        let (kept, always) = match decision {
            SiteAnswer::Arm(arm) => {
                let chosen = (layout.candidate_of(arm))
                    .and_then(|at| judged.iter().find(|judgement| judgement.asked == at))
                    .copied()
                    .expect("the candidate a selection selects is judged");
                let points = (self.points(level, &chosen, contributions, node.source))
                    .expect("a selected candidate's points are exact");
                let Candidate::One(coordinate) = chosen.candidate else {
                    unreachable!("an always candidate is no spread");
                };
                self.use_exits(level, arguments, minted_free, &sites, &[chosen]);
                self.made(level, node, &sites, &[chosen]);
                let site = self.node_site(level, node);
                if !self.unfilled {
                    self.record_selection(level, site, points);
                }
                self.set_narrowing(level, index, Narrowing::Selected(coordinate));
                if let Some(undecided) = undecided.filter(|_| answered) {
                    let undecided = resident(self.lay, undecided.laid(self.lay));
                    self.set_undecided(level, index, undecided);
                }
                if !self.unfilled {
                    self.trace(level, node, coordinate, site);
                }
                self.route_use(level, node, built, &[(chosen, true)]);
                return Ok(ran);
            }
            SiteAnswer::Kept { kept, always, .. } => (kept, always),
            // A selection refuses, selects or keeps: a use one of whose arguments never arrives
            // returned already.
            _ => unreachable!("a selection's decision at the load: {decision:?}"),
        };
        // Those the decision keeps, each *always* where it holds so.
        let mut left = BumpVec::with_capacity_in(judged.len(), scratch);
        left.extend(
            (judged.iter())
                .filter(|judgement| kept.contains(judgement.asked))
                .map(|judgement| Judgement {
                    verdict: match always.contains(judgement.asked) {
                        true => Verdict::Always,
                        false => Verdict::Maybe,
                    },
                    ..*judgement
                }),
        );
        let judged = left;

        // Where every candidate kept is one closed function, how they rank is the same at every
        // run: the table of each pair's answer, in scratch until a kept list records it. Over a
        // rigid one each pair is a question ([`judge::outranks`]), so a binding ranks it as a
        // fresh load does, and the table is laid where every pair is answered; else it is ranked
        // at the call. A spread — a surfaced key's, typed by its head — is ranked at the call
        // that knows its functions.
        let mut shaped: BumpVec<'_, Shaped<'_>> = BumpVec::with_capacity_in(judged.len(), scratch);
        shaped.extend(
            judged
                .iter()
                .map_while(|judgement| match judgement.candidate {
                    Candidate::One(_) => judgement.known.shaped(),
                    Candidate::Spread(_) => None,
                }),
        );
        let mut shapes = BumpVec::with_capacity_in(shaped.len(), scratch);
        shapes.extend(shaped.iter().map(|shaped| shaped.ty));
        let ranks = shapes.len() == judged.len();
        let closed =
            ranks && (judged.iter()).all(|judgement| matches!(judgement.known, Known::Closed(_)));
        let builtin = |at: usize| self.builtin(judged[at].candidate).is_some();
        // A lone candidate ranks against nothing.
        let table = match (ranks && judged.len() > 1, closed) {
            (false, _) => None,
            (true, true) => select::table(scratch, types, scratch, &shapes, builtin),
            (true, false) => {
                let mut asked = |class, a: usize, b: usize| {
                    judge::outranks(self, types, scratch, (shaped[a], shaped[b]), class)
                };
                crate::scope::Table::asked(scratch, types, scratch, &shapes, builtin, &mut asked)
            }
        };
        // Each *always* candidate's points, which the decision read exact.
        let mut points = BumpVec::with_capacity_in(judged.len(), scratch);
        for judgement in judged.iter() {
            points.push(match judgement.verdict {
                Verdict::Always => (self.points(level, judgement, contributions, node.source))
                    .expect("an always candidate's points are exact"),
                _ => Points::NONE,
            });
        }
        if judged.len() < list.candidates.len()
            || table.is_some()
            || judged
                .iter()
                .any(|judgement| judgement.verdict == Verdict::Always)
        {
            let entries = collect(
                self.lay,
                judged
                    .iter()
                    .map(|judgement| (judgement.candidate, judgement.verdict)),
            );
            let points = collect(self.lay, points.iter().copied());
            let elimination = match table {
                Some(table) => Elimination::Table(table.relaid(self.lay)),
                None => Elimination::Open,
            };
            let kept = resident(
                self.lay,
                Kept {
                    entries,
                    points,
                    elimination,
                },
            );
            self.set_narrowing(level, index, Narrowing::Kept(kept));
        }
        if let Some(undecided) = undecided {
            let undecided = resident(self.lay, undecided.laid(self.lay));
            self.set_undecided(level, index, undecided);
        }
        let mut routed = BumpVec::with_capacity_in(judged.len(), scratch);
        routed.extend(
            (judged.iter()).map(|judgement| (*judgement, judgement.verdict == Verdict::Always)),
        );
        self.route_use(level, node, built, &routed);
        self.use_exits(level, arguments, minted_free, &sites, &judged);
        self.made(level, node, &sites, &judged);
        // A lone closed signature head, with no hole skipped, is the only list that may admit, and
        // every function in it returns retyped to the head's return.
        Ok(ran)
    }

    /// The type of a call whose selection is `built`, each judged candidate returning its `arms`
    /// entry where it runs: the union, per end, of each candidate's return on what it does
    /// ([`Run`]) — closed where every binding agrees, else a decided name per candidate on
    /// [`Question::Runs`], so a binding gives what a fresh load selects.
    fn selection_type(&self, built: &Built<'p, 'o>, arms: &[Interval]) -> Interval {
        let (types, scratch) = (self.types, self.scratch);
        let never = Parametric::from(KType::NEVER);
        let (mut lowers, mut uppers) = (
            BumpVec::with_capacity_in(arms.len(), scratch),
            BumpVec::with_capacity_in(arms.len(), scratch),
        );
        for ((candidate, _), arm) in built.selection.asked().zip(arms) {
            let (lower, upper) = match built.runs(types, scratch, candidate) {
                Some(Run::Never) => (never, never),
                Some(Run::May) => (never, arm.upper),
                Some(Run::Selected) => (arm.lower, arm.upper),
                None => {
                    let question = Question::Runs {
                        selection: built.laid(self.lay),
                        candidate,
                    };
                    let decided = |arms: &[Parametric], undecided| {
                        judge::decided(self, types, scratch, (question, arms), undecided)
                    };
                    (
                        decided(&[never, never, arm.lower], never),
                        decided(&[never, arm.upper, arm.upper], arm.upper),
                    )
                }
            };
            lowers.push(lower);
            uppers.push(upper);
        }
        Interval {
            lower: types.union_of(scratch, &lowers),
            upper: types.union_of(scratch, &uppers),
        }
    }

    /// Record what the member read `node`, given `given`, re-stamps the member at, where its module
    /// operand is exact: the run reads the member there, at its declared type written over names,
    /// re-stamped as the [restamp](judge::restamp) question answers. Where a binding decides it,
    /// lay that question ([`SiteRule::MemberRetype`]), first asking the candidate's `verdict`.
    fn member_retype(
        &mut self,
        level: ChainLevel,
        node: &KExpression<'graph>,
        given: &[Given<'_>],
        verdict: Option<Question<'p>>,
    ) {
        let (types, scratch) = (self.types, self.scratch);
        let [module, label] = given else {
            return;
        };
        let Some([name @ BinderSymbol::Value(_)]) = label.names else {
            return;
        };
        let (exactly, exact) = judge::exact_decided(self, types, scratch, module.typed);
        if exact == Some(false) {
            return;
        }
        let Some(declared) = signature_member(self, types, scratch, module.typed.upper, *name)
            .and_then(|read| read.declared.as_type())
        else {
            return;
        };
        let site = self.node_site(level, node);
        let rigid = match exact {
            Some(true) => judge::restamp(self, types, scratch, declared)
                .map(|restamp| Answer::Restamps(restamp.how)),
            _ => judge::rigid(self, types, scratch, &Question::Restamp { declared }),
        };
        let segment = self.chain[level].shape.segment();
        let mut scan = ScanSite::new(segment, site, SiteLayout::MemberRetype, scratch);
        if let Some(verdict) = verdict {
            let rigid = judge::rigid(self, types, scratch, &verdict);
            scan.ask(AskRole::Verdict, verdict, rigid);
        }
        scan.ask(
            AskRole::Exact { refusal: None },
            exactly,
            exact.map(Answer::Bool),
        );
        if let Some(restamp) = self.restamped(scan, declared, rigid)
            && !self.unfilled
        {
            self.record_retype(level, site, restamp);
        }
    }

    /// The return of the callable body whose tail call `node` is, as the contract its frame owes
    /// holds it, written over names: `node` the last statement's call of the body at `level`, the
    /// callable or a tail arm's block in it. `Some(None)` where that return is open.
    fn tail_returns(
        &self,
        level: ChainLevel,
        node: &KExpression<'graph>,
    ) -> Option<Option<Parametric>> {
        let shape = self.chain[level].shape;
        let owner = self.shapes.tail_owner(shape)?;
        if self.unfilled || owner.kind() != ShapeKind::Callable {
            return None;
        }
        let tail = self.shapes.tail_call(shape)?;
        if !std::ptr::eq(tail, node) {
            return None;
        }
        let owned = level
            .down_to_root()
            .find(|at| self.chain[*at].shape.segment() == owner.segment())?;
        Some(self.in_body(owned, Part::Return))
    }

    /// What a call of `callee`, its group at `solution`, returns, written over names, which a
    /// tail call's route fits against its frame's contract. `None` where the callee is no
    /// function, which keeps nothing.
    fn routed_return(
        &self,
        callee: DeclaredType<Parametric>,
        solution: &[Parametric],
    ) -> Option<Parametric> {
        let (types, scratch) = (self.types, self.scratch);
        let (TypeNode::KFunction { ret, .. } | TypeNode::ExpressionShape { ret, .. }) =
            callee.view(types).body
        else {
            return None;
        };
        Some(crate::type_lattice::substitute_quantified(
            types, scratch, ret, solution,
        ))
    }

    /// Record the route of the keyworded use `node` where it is the tail call of the callable body
    /// at `level`, whose selection is `built`: per candidate the call reads, in its order — each
    /// kept, beside whether the decision solves it, selecting it or keeping it *always* — the
    /// route its [`Selectable::routed`](crate::scope::Selectable::routed) gives over the load's
    /// answers, the fit door the walk calls feeding the ask it answers.
    fn route_use(
        &mut self,
        level: ChainLevel,
        node: &KExpression<'graph>,
        built: &Built<'p, 'o>,
        judged: &[(Judgement<'_>, bool)],
    ) {
        if self.tail_returns(level, node).is_none() {
            return;
        }
        let (types, scratch) = (self.types, self.scratch);
        let selection = built.selection;
        let per = self.lay.fill(judged.len(), |at| {
            let (judgement, solved) = judged[at];
            let candidate = &selection.candidates[usize::from(judgement.asked.index())];
            let fits = match candidate.route.and_then(|route| route.keeps) {
                Some((Some(keep), _)) => Some(keep.fits),
                _ => None,
            };
            let mut asks = AskedBy(|index: u16| match selection.asks[usize::from(index)] {
                Question::Fits { a, b } if Some(index) == fits => {
                    judge::fit_decided(self, types, scratch, a.ty, b).map(Answer::Bool)
                }
                _ => built.answer(types, scratch, index),
            });
            (candidate.routed(solved, &mut asks)).expect("a tail call's candidate is routed")
        });
        self.record_route(level, self.node_site(level, node), Route { per });
    }

    /// Record the route of the call by name `node` of a callee whose static type is `head` where it
    /// is the tail call of the callable body at `level`: whether an exact callee's return keeps the
    /// frame's contract, and whether it hops into the frame's own body. A variable head's call
    /// keeps it where its result's upper end `over_names`, the output of the rule that types the
    /// call ([`applied_over_names`](Self::applied_over_names)), fits the contract: the function's
    /// return wherever the call runs. A variable head no rule types leaves it to the run. Where a
    /// binding decides what the load leaves to the call, the route's question is laid
    /// ([`SiteRule::TailRoute`]), its asks those the doors ask, in their order.
    fn route_by_name(
        &mut self,
        level: ChainLevel,
        node: &KExpression<'graph>,
        head: Bound<'o>,
        over_names: Option<Parametric>,
    ) {
        let Some(returns) = self.tail_returns(level, node) else {
            return;
        };
        let (shape, types, scratch) = (self.chain[level].shape, self.types, self.scratch);
        let hop = self.shapes.hops_by_name(shape, &node.parts[0].value);
        let mut asks = crate::scope::RoutingAsks::new(scratch);
        let rigid =
            |pass: &Self, question: &Question<'p>| judge::rigid(pass, types, scratch, question);
        let fit_of = |a: Parametric, b: Parametric| Question::Fits {
            a: a.into(),
            b: b.into(),
        };
        let same_of = |a: Parametric, b: Parametric| Question::Same {
            a: a.into(),
            b: b.into(),
        };
        // An exact callee over names is read as written; a scheme, never solved here, keeps
        // nothing. Only a variable head is typed over names. Each door the walk calls feeds its
        // ask; the route is the routing's decision over them.
        let (keeps, exact) = match (returns, head) {
            (None, _) => (None, None),
            (Some(returns), Bound::Type(head))
                if judge::node_unless_variable(types, head.upper).is_some() =>
            {
                let (same, exact) = judge::exact_decided(self, types, scratch, head);
                let exactly = asks.ask(same, exact.map(Answer::Bool));
                let ret = self.routed_return(DeclaredType::Type(head.upper), &[]);
                let keep = ret.map(|ret| {
                    let fits = fit_of(ret, returns);
                    let fit = match exact {
                        Some(true) => {
                            judge::fit_decided(self, types, scratch, ret, returns).map(Answer::Bool)
                        }
                        _ => rigid(self, &fits),
                    };
                    let same = same_of(ret, returns);
                    let restamps = Question::Restamp { declared: returns };
                    crate::scope::KeepAsks {
                        fits: asks.ask(fits, fit),
                        same: Some(asks.ask(same, rigid(self, &same))),
                        restamps: asks.ask(restamps, rigid(self, &restamps)),
                    }
                });
                (Some((keep, false)), Some(exactly))
            }
            // The call's return lies under `upper`, so only a contract that re-stamps nothing
            // tells that a hop drops no retype.
            (Some(returns), Bound::Type(_)) => match over_names {
                Some(upper) => {
                    let fit = judge::fit_decided(self, types, scratch, upper, returns);
                    let restamps = Question::Restamp { declared: returns };
                    let keep = crate::scope::KeepAsks {
                        fits: asks.ask(fit_of(upper, returns), fit.map(Answer::Bool)),
                        same: None,
                        restamps: asks.ask(restamps, rigid(self, &restamps)),
                    };
                    (Some((Some(keep), false)), None)
                }
                None => (None, None),
            },
            (Some(_), Bound::Scheme(..)) => (Some((None, false)), None),
        };
        let site = self.node_site(level, node);
        let routing = crate::scope::Routing { keeps, exact, hop };
        let (kept, laid) = asks.finish(self.lay, (shape.segment(), site), routing);
        let per = self.lay.fill(1, |_| CandidateRoute { kept, hop });
        self.record_route(level, site, Route { per });
        if let Some(question) = laid {
            self.lay_question(question);
        }
    }

    /// Mark the shape at `level` porous where the keyworded use whose arguments are typed
    /// `arguments` hands a porous value to a porous slot of a frame it may enter: at a kept
    /// candidate that is not a builtin — a builtin's native runs in the caller's step — whose slot
    /// at that argument is porous, or which the load cannot read: an unknown one, a spread, a hole
    /// or a surfaced key. Each instance argument is read at the instance its candidate makes. An
    /// argument `minted_free` marks as [holding nothing minted](Self::holds_nothing_minted) is no
    /// exit.
    fn use_exits(
        &mut self,
        level: ChainLevel,
        arguments: &[Interval],
        minted_free: &[bool],
        sites: &[InstanceArgument<'graph, 'o>],
        kept: &[Judgement<'_>],
    ) {
        // One scratch copy of the arguments, patched per candidate with its instances.
        let mut here = BumpVec::with_capacity_in(arguments.len(), self.scratch);
        let exits = kept.iter().any(|judgement| {
            if self.builtin(judgement.candidate).is_some() {
                return false;
            }
            here.clear();
            here.extend(arguments.iter().copied());
            for (site, (instance, _)) in sites.iter().zip(judgement.instances) {
                here[site.position] = *instance;
            }
            match (judgement.candidate, judgement.known.shape()) {
                (Candidate::One(_), Some(shape)) => self.slot_exits(shape, &here, minted_free),
                _ => (here.iter().zip(minted_free))
                    .any(|(typed, free)| !free && porous_site(self.types, *typed)),
            }
        });
        if exits {
            self.exit(level);
        }
    }

    /// Whether some argument of the static types `arguments`, not one `minted_free` marks as holding
    /// nothing the frame body minted, is porous where `shape`'s slot at it is too.
    fn slot_exits(
        &self,
        shape: DeclaredType<Parametric>,
        arguments: &[Interval],
        minted_free: &[bool],
    ) -> bool {
        let types = self.types;
        let exits = |slots: &mut dyn Iterator<Item = Parametric>| {
            (slots.zip(arguments).zip(minted_free)).any(|((slot, typed), free)| {
                !free && porous_site(types, *typed) && porous_slot(types, slot)
            })
        };
        match shape {
            DeclaredType::Type(shape) => exits(&mut shape_slots(shape, types)),
            DeclaredType::Scheme(scheme) => exits(&mut scheme_slots(scheme, types)),
        }
    }

    /// Whether `part` is a value the frame body at `level` received — a parameter of that body, a
    /// capture, a hole or a name offered, or a `LET` bound bare to one, named bare, or a member read
    /// of one through the builtin `ATTR` alone — which cannot hold what the body mints, so passing
    /// it on is no exit
    /// ([type tiers](../../design/type-tiers.md#two-classes-of-body)). Read once per part, through
    /// the level's memo.
    fn received(&mut self, level: ChainLevel, part: &'graph ExpressionPart<'graph>) -> bool {
        let site = self.site(level, part);
        if let Some(received) = self.chain[level].received.get(&site) {
            return *received;
        }
        #[cfg(test)]
        count(|counts| counts.receipts += 1);
        let received = self.received_form(level, of_part(self.chain[level].shape, part));
        self.chain[level].received.insert(site, received);
        received
    }

    /// [`received`](Self::received) over what the evaluator reads as `form`.
    fn received_form(&mut self, level: ChainLevel, form: Form<'graph>) -> bool {
        let shape = self.chain[level].shape;
        let name = match form {
            Form::Name(name) => name,
            // A registration at `ATTR`'s key may hand back anything its body reaches.
            Form::Member { list, operand, .. } => {
                return (list.candidates.iter()).all(|each| self.builtin(*each).is_some())
                    && self.received(level, operand);
            }
            _ => return false,
        };
        let Some(mention) = shape.mention(shape.site(name)) else {
            return false;
        };
        let frame = self.frame_level(level);
        match self.follow(level, mention.coordinate).landing {
            Landing::Slot { level: at, slot } => self.received_binder(at, slot, frame),
            Landing::Open { .. } | Landing::Builtin(_) => true,
        }
    }

    /// Whether the binder at `slot` of the shape at `at` holds a value the frame body at `frame`
    /// received: a binder of a body around the frame body, a parameter of the frame body, or a
    /// `LET` bound bare to such a value, which holds that very value. A fellow read is the cyclic
    /// rule's, and is no such value.
    fn received_binder(&mut self, at: ChainLevel, slot: Slot, frame: ChainLevel) -> bool {
        let shape = self.chain[at].shape;
        if at < frame || (at == frame && shape.position_of(slot) == Position::PARAMETER) {
            return true;
        }
        shape.rhs(slot).is_some_and(|rhs| {
            rhs.is_name()
                && shape
                    .mention(shape.site(rhs))
                    .is_some_and(|mention| !mention.fellow)
                && self.received(at, rhs)
        })
    }

    /// The static type the pass recorded for `part` of the shape at `level`, where it typed it.
    fn typed_part(
        &self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Option<Interval> {
        self.part_type(level, self.site(level, part))
    }

    /// Whether the value `form`, written as `written` in the shape at `level` and of the static
    /// type `typed`, holds nothing its frame body minted: a value that is not
    /// [porous](self::porous_site), a value it [received](Self::received_form), a record literal
    /// written in place of such values, or a module whose content tree
    /// [reaches](Self::reaches_minted) nothing minted
    /// ([type tiers](../../design/type-tiers.md#two-classes-of-body)). A record bound by `LET` is
    /// read by its static type alone.
    fn holds_nothing_minted(
        &mut self,
        level: ChainLevel,
        form: Form<'graph>,
        written: Written,
        typed: Interval,
    ) -> Result<bool, ShapeError<'o>> {
        if !porous_site(self.types, typed) || self.received_form(level, form) {
            return Ok(true);
        }
        if let Form::Leaf(ExpressionPart::RecordLiteral(fields)) = form {
            for (_, value) in fields.iter() {
                let Some(typed) = self.typed_part(level, value) else {
                    return Ok(false);
                };
                if !self.holds_nothing_minted_part(level, value, typed)? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        let (types, scratch) = (self.types, self.scratch);
        // The kind asks whether the value is a module's at every binding, to search its tree.
        if judge::kind_above(self, types, scratch, typed.upper) != KKind::Signature {
            return Ok(false);
        }
        let tree = self.tree_form(trees::Scope::Chain(level), form, written, None)?;
        Ok(!self.reaches_minted(level, &tree))
    }

    /// [`holds_nothing_minted`](Self::holds_nothing_minted) over the part `part`.
    fn holds_nothing_minted_part(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
        typed: Interval,
    ) -> Result<bool, ShapeError<'o>> {
        let form = of_part(self.chain[level].shape, part);
        self.holds_nothing_minted(level, form, Written::Part(self.site(level, part)), typed)
    }

    /// Whether the content tree `tree`, read in the shape at `level`, reaches content its frame
    /// body minted: a view, open or closed, since a closed one may still mint past the tree's
    /// horizon; a closure, whose type or captures may name it; a module body holding a minting
    /// site, in itself or in a block or module body it runs, or capturing what reaches it; or a
    /// leaf on anything but a value the frame body received. A leaf reading a member, or keyed on
    /// an unfolded call, reaches it too: the tree does not say the member read was the builtin's.
    fn reaches_minted(&mut self, level: ChainLevel, tree: &Tree<'o>) -> bool {
        let frame = self.frame_level(level);
        let mut stack = BumpVec::new_in(self.scratch);
        stack.push(*tree);
        while let Some(tree) = stack.pop() {
            match tree {
                Tree::Digest(..) => {}
                // A type over names may name what the frame minted, by a path through it; over
                // run-bound names the frame received alone, it names nothing minted.
                Tree::TypeValue { named, .. } => {
                    if !self.names_received(level, frame, named) {
                        return true;
                    }
                }
                Tree::Retyped { source, .. } => stack.push(*source),
                // A record value reaches what its fields do. A variant's head, or an arm's guard,
                // may be a type the frame minted.
                Tree::Building {
                    built: crate::scope::Built::Record(fields),
                    ..
                } => stack.extend(fields.iter().map(|(_, part)| part.tree)),
                Tree::Building { .. } | Tree::Arm { .. } => return true,
                Tree::Body { body, captures, .. } => {
                    let shape = self.shape_at(body);
                    let mints = self.module_mints.get(&ShapeAddress::of(shape)).copied();
                    // A read of the program's top level is no capture the tree holds; it is the
                    // program's own where the program is the frame body.
                    let reads_top = frame == ChainLevel::ROOT
                        && (0..self.capture_count(shape))
                            .any(|at| shape.top_capture(CaptureSlot(at as u32)).is_some());
                    if mints != Some(false) || reads_top {
                        return true;
                    }
                    stack.extend(captures.iter().map(|(_, at)| *at));
                }
                Tree::View { .. }
                | Tree::Knot { .. }
                | Tree::Leaf(Leaf::Unnamed(_) | Leaf::Call { .. }) => {
                    return true;
                }
                Tree::Leaf(Leaf::Bound {
                    binder,
                    chain,
                    within,
                    ..
                }) => {
                    if !chain.is_empty() || matches!(within, Some(Within::Call(_))) {
                        return true;
                    }
                    let at = level
                        .down_to_root()
                        .find(|at| self.chain[*at].shape.segment() == binder.body);
                    // A part held in place is received only from outside the frame.
                    let received = at.is_some_and(|at| match binder.at {
                        BinderAt::Slot(slot) => self.received_binder(at, slot, frame),
                        BinderAt::Held(_) => at < frame,
                    });
                    if !received {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Whether `named`, a type value written over names read in the shape at `level`, holds only
    /// lexical variables, each homed at a binder the frame body at `frame` received.
    fn names_received(&mut self, level: ChainLevel, frame: ChainLevel, named: Parametric) -> bool {
        let mut levels = BumpVec::new_in(self.scratch);
        let mut other = false;
        judge::read_points(
            self.types,
            self.scratch,
            named,
            Side::Above,
            &mut |variable| {
                match variable {
                    Variable::Lexical { level, .. } => levels.push(LexicalLevel::of_node(level)),
                    _ => other = true,
                }
                None
            },
        );
        if other {
            return false;
        }
        levels.into_iter().all(|variable| {
            let home = level.down_to_root().find_map(|at| {
                match self.shapes.home(self.chain[at].shape.segment(), variable)? {
                    crate::scope::Target::Local(slot) => Some((at, slot)),
                    crate::scope::Target::Capture(_) => None,
                }
            });
            home.is_some_and(|(at, slot)| self.received_binder(at, slot, frame))
        })
    }

    /// For each of `names`, the slots of a call by name, whether `argument` passes it a value that
    /// [holds nothing](Self::holds_nothing_minted) the frame body at `level` minted: a record
    /// literal field by field, any other argument whole, of the static type `whole`.
    fn minted_free_fields(
        &mut self,
        level: ChainLevel,
        names: &[BinderSymbol],
        argument: &'graph ExpressionPart<'graph>,
        whole: Option<Interval>,
    ) -> Result<&'p [bool], ShapeError<'o>> {
        let scratch = self.scratch;
        let mut free = BumpVec::with_capacity_in(names.len(), scratch);
        match argument {
            ExpressionPart::RecordLiteral(fields) => {
                for name in names {
                    let value = (fields.iter())
                        .find(|(field, _)| field.symbol() == name.symbol())
                        .map(|(_, value)| value);
                    let typed =
                        value.and_then(|value| Some((value, self.typed_part(level, value)?)));
                    free.push(match typed {
                        Some((value, typed)) => {
                            self.holds_nothing_minted_part(level, value, typed)?
                        }
                        None => false,
                    });
                }
            }
            _ => {
                let free_whole = match whole {
                    Some(typed) => self.holds_nothing_minted_part(level, argument, typed)?,
                    None => false,
                };
                free.resize(names.len(), free_whole);
            }
        }
        Ok(free.leak())
    }

    /// Record the instance each of `sites`, the instance arguments of the keyworded use `node`,
    /// takes at the candidates `kept`: where they disagree, as the selection's answer takes it
    /// ([`InstanceRead::OfUse`]), by its index among the candidates' `wanted`. The selection's
    /// question refuses a binding whose candidates left disagree.
    fn made(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        sites: &[InstanceArgument<'graph, 'o>],
        kept: &[Judgement<'_>],
    ) {
        let (types, scratch) = (self.types, self.scratch);
        let members = (sites.iter())
            .filter(|site| matches!(site.instancing, Instancing::Member { .. }))
            .count() as u16;
        let (mut member, mut scheme) = (0, members);
        for (index, site) in sites.iter().enumerate() {
            let made = kept[0].instances[index];
            let disagree = kept
                .iter()
                .any(|judgement| judgement.instances[index].1 != made.1);
            let argument = match site.instancing {
                Instancing::Member { .. } => &mut member,
                Instancing::Scheme(..) => &mut scheme,
            };
            *argument += 1;
            if !disagree {
                self.record_instance(level, site, made);
                continue;
            }
            // A member of a module the load cannot see, read at the type the candidate the answer
            // runs wants it at, else as it is where the binding's module declares it at a type;
            // a quantified function at that candidate's instance, typed by every one's.
            let (typed, member) = match site.instancing {
                Instancing::Member {
                    name,
                    carried,
                    typed,
                } => (typed, Some((name, carried))),
                Instancing::Scheme(..) => {
                    let mut uppers = BumpVec::with_capacity_in(kept.len(), scratch);
                    uppers.extend(kept.iter().map(|each| each.instances[index].0.upper));
                    let upper = types.union_of(scratch, &uppers);
                    let never = Parametric::from(KType::NEVER);
                    (
                        Interval {
                            lower: never,
                            upper,
                        },
                        None,
                    )
                }
            };
            let read = InstanceRead::OfUse {
                site: self.node_site(level, node),
                argument: *argument - 1,
                member,
            };
            self.record_of_use(level, site, typed, read);
        }
    }

    /// Record the instance `made` the instance argument `site` of the shape at `level` takes: its
    /// part's static type, and its solution by its site or in its body's born-instance cell.
    fn record_instance(
        &mut self,
        level: ChainLevel,
        site: &InstanceArgument<'graph, 'o>,
        made: Made<'_>,
    ) {
        let (typed, solution) = made;
        self.record_part(level, self.site(level, site.part), typed);
        if self.unfilled {
            return;
        }
        let read = match site.instancing {
            Instancing::Scheme(..) => {
                let solution = self.instance(level, solution, typed.upper, site.at);
                if let Instanced::Literal(body) = site.instanced {
                    self.fix_born_instance(body, InstanceRead::Solved(solution));
                    return;
                }
                InstanceRead::Solved(solution)
            }
            Instancing::Member { name, carried, .. } => InstanceRead::Member {
                name,
                carried,
                wanted: solution
                    .first()
                    .map_or(MemberWanted::Nothing, |wanted| MemberWanted::At(*wanted)),
            },
        };
        self.record_read(level, site, read);
    }

    /// Record the instance argument `site` of the shape at `level`, read at `typed`, as `read`
    /// reads it: a literal `FN` is born at it.
    fn record_of_use(
        &mut self,
        level: ChainLevel,
        site: &InstanceArgument<'graph, 'o>,
        typed: Interval,
        read: InstanceRead<'o>,
    ) {
        self.record_part(level, self.site(level, site.part), typed);
        if self.unfilled {
            return;
        }
        if let Instanced::Literal(body) = site.instanced {
            self.fix_born_instance(body, read);
        }
        self.record_read(level, site, read);
    }

    /// Record `read` where the instance argument `site` of the shape at `level` is read.
    fn record_read(
        &mut self,
        level: ChainLevel,
        site: &InstanceArgument<'graph, 'o>,
        read: InstanceRead<'o>,
    ) {
        match site.instanced {
            Instanced::Name(leaf) => self.record_instance_read(level, self.site(level, leaf), read),
            // Born in its body above.
            Instanced::Literal(_) => {}
            Instanced::Member(node) => {
                self.record_instance_read(level, self.node_site(level, node), read)
            }
        }
    }

    /// What a call of the registered shape `registered` returns, its group solved to `intervals`:
    /// its return read through them — exactly that return where the retype makes it so and the
    /// solve is the call's, the shape unquantified or every interval a point, since its frame
    /// retypes its value to it, and at most it otherwise. A `surfaced` head's return is at most
    /// whatever the solve: the module's own definition answers the call, and the head states only
    /// a bound on what it returns — save a closed signature head, which the call's frame retypes
    /// to under the selection's solution, and which the caller passes as not `surfaced`. The lower
    /// end is the type on the solve's exactness, the same at load and under every binding.
    fn registered_return(
        &self,
        registered: DeclaredType<Parametric>,
        intervals: Option<&[Interval]>,
        surfaced: bool,
    ) -> Interval {
        let (types, scratch) = (self.types, self.scratch);
        let returned = self.returned(registered, intervals);
        let solved = match (surfaced, registered, intervals) {
            (true, _, _) | (_, DeclaredType::Scheme(_), None) => return under(returned),
            (_, DeclaredType::Type(_), _) => &[][..],
            (_, DeclaredType::Scheme(_), Some(intervals)) => intervals,
        };
        // Exactly the return where every interval of the solve is exact: a decided lower end.
        let mut exact = BumpVec::with_capacity_in(solved.len(), scratch);
        exact.extend(solved.iter().map(|each| crate::scope::Question::Same {
            a: each.lower.into(),
            b: each.upper.into(),
        }));
        let mut retyped = || judge::retyped(self, types, scratch, returned).lower;
        let lower = judge::when_all(
            self,
            types,
            scratch,
            &exact,
            &mut retyped,
            KType::NEVER.into(),
        );
        Interval {
            lower,
            upper: returned,
        }
    }

    /// The type of the code the part `operand` runs, where the load traces it to a written quote:
    /// its last statement's upper end as it runs unfilled, over the names of the chain it lies on —
    /// traced code is written, so nothing composed or `USING` filled it.
    fn traced(
        &self,
        level: ChainLevel,
        operand: &'graph ExpressionPart<'graph>,
    ) -> Option<Parametric> {
        let code = self.traced_code(level, operand)?;
        let upper = self.ran_of(code)?.upper;
        // A result over a name a statement of the code binds reads it through its bound: the
        // code is staged, so the ask laid at the `EVAL` cannot read inside it.
        let mut inner = false;
        for variable in judge::free_variables(self.types, self.scratch, DeclaredType::Type(upper))
            .iter()
            .copied()
        {
            self.each_unknown_of(code.segment(), variable, &mut |unknown| {
                inner |= !matches!(unknown.at, Address::Capture(_))
                    && self.shapes.encloses(code.segment(), unknown.segment);
            });
        }
        if inner {
            return Some(judge::upper_end(self.types, self.scratch, upper).into());
        }
        Some(upper)
    }

    /// The code shape the part `operand` runs, where the load traces it to a written quote: the
    /// quote itself, or a name a `LET` binds to one, by [`traced_quote`]'s rule, which a callable's
    /// named body shares. Composed code has no shape at load.
    fn traced_code(
        &self,
        level: ChainLevel,
        operand: &'graph ExpressionPart<'graph>,
    ) -> Option<&'graph BodyShape<'graph>> {
        let shape = self.chain[level].shape;
        let traced = match operand {
            ExpressionPart::QuotedExpression(_) => shape.nested(shape.site(operand)),
            ExpressionPart::Identifier(_) => {
                let coordinate = shape.mention(shape.site(operand))?.coordinate;
                let (at, slot) = self.landed_slot(level, coordinate)?;
                let holder = self.chain[at].shape;
                let rhs = holder.rhs(slot)?;
                traced_quote(rhs)?;
                holder.nested(holder.site(rhs))
            }
            _ => None,
        };
        // Code composed where it is born has no shape at load.
        traced.filter(|code| !code.composing())
    }

    /// Whether `candidate`, read in the shape at `level`, is an unmarked key's hole: a spread a
    /// `USING` fills. A hole past a quote's code root is not this code's.
    fn hole(&self, level: ChainLevel, candidate: Candidate) -> bool {
        let Candidate::Spread(coordinate) = candidate else {
            return false;
        };
        matches!(
            self.follow(level, coordinate),
            Followed {
                landing: Landing::Open { hole: true },
                crossed: false,
                ..
            }
        )
    }

    /// The builtin `candidate` names, where it names one.
    fn builtin(&self, candidate: Candidate) -> Option<&'graph BuiltinFunction> {
        match candidate {
            Candidate::One(Coordinate::Builtin(index)) => self
                .builtins
                .get(index)
                .as_callable()
                .and_then(|member| member.builtin()),
            _ => None,
        }
    }

    /// The heads a `USING … SCOPE` block's surfaced key holds, where `candidate`, read from the
    /// shape at `level`, is one.
    fn surfaced(
        &self,
        level: ChainLevel,
        candidate: Candidate,
    ) -> Option<&'graph [SurfacedHead<'graph>]> {
        let Candidate::Spread(coordinate) = candidate else {
            return None;
        };
        let (at, slot) = self.landed_slot(level, coordinate)?;
        self.chain[at].shape.registration(slot)?.surfaced
    }

    /// What the load knows of `candidate`'s registered shape, read from the shape at `level`, where
    /// `surfaced` is the heads `candidate` holds where it is a surfaced key.
    fn candidate(
        &self,
        level: ChainLevel,
        candidate: Candidate,
        surfaced: Option<&'graph [SurfacedHead<'graph>]>,
    ) -> Known<'p> {
        #[cfg(test)]
        count(|counts| counts.candidate_reads += 1);
        let coordinate = match candidate {
            // A surfaced key's list is typed by its head; any other spread is unknown.
            Candidate::Spread(coordinate) if surfaced.is_some() => coordinate,
            Candidate::Spread(_) => return Known::Unknown,
            Candidate::One(Coordinate::Builtin(_)) => {
                return match self.builtin(candidate) {
                    Some(builtin) => Known::Closed(builtin.ktype().into()),
                    None => Known::Unknown,
                };
            }
            Candidate::One(coordinate) => coordinate,
        };
        let followed = self.follow(level, coordinate);
        if let Some(entered) = followed.entered {
            self.note(&[entered]);
        }
        let Followed {
            landing: Landing::Slot { level: at, slot },
            ..
        } = followed
        else {
            return Known::Unknown;
        };
        let holder = self.chain[at].shape;
        if holder.registration(slot).is_none() {
            return Known::Unknown;
        }
        let typed = self.registered_cell(holder, slot);
        // One reading a path no path of whose class this shape reaches is unknown here.
        if let Static::Rigid { variables, .. } = typed
            && !self.reaches(level, variables)
        {
            return Known::Unknown;
        }
        match self.resolved_registered(typed) {
            Static::Closed(registered) => Known::Closed(registered.shape),
            Static::Rigid { value, .. } => Known::Rigid(Shaped {
                ty: value.shape,
                rebounds: value.rebounds.laid(self.scratch),
                pins: crate::scope::Pins::NONE,
            }),
            Static::Unknown => Known::Unknown,
        }
    }

    /// What a keyworded use at the shape at `level` reads of `candidate`.
    fn read_candidate(&self, level: ChainLevel, candidate: Candidate) -> CandidateRead<'p, 'graph> {
        let surfaced = self.surfaced(level, candidate);
        let known = self.candidate(level, candidate, surfaced);
        let solving = match known.shape() {
            Some(shape) => self.solving(shape),
            None => &[],
        };
        CandidateRead {
            known,
            surfaced,
            solving,
        }
    }
}

/// The names the part `part` holds as written: a one-name quote's name, or a list literal of
/// one-name quotes' names. `None` for anything else, which the load cannot read.
fn written_names<'x>(
    part: &ExpressionPart<'_>,
    scratch: BumpAllocator<'x>,
) -> Option<&'x [BinderSymbol]> {
    let quoted = |part: &ExpressionPart<'_>| match part {
        ExpressionPart::QuotedExpression(node) => one_name(node),
        _ => None,
    };
    let mut names = BumpVec::new_in(scratch);
    match part {
        ExpressionPart::ListLiteral(items) => {
            for item in items.iter() {
                names.push(quoted(item.as_part()?)?);
            }
        }
        part => names.push(quoted(part)?),
    }
    Some(names.leak())
}

/// Each argument's static type, read off what a call is given.
fn typed_of<'p>(given: &[Given<'_>], scratch: BumpAllocator<'p>) -> &'p [Interval] {
    let mut typed = BumpVec::with_capacity_in(given.len(), scratch);
    typed.extend(given.iter().map(|each| each.typed));
    typed.leak()
}

/// The static type of a list literal whose elements' static types are `elements`: a list over
/// [`filled_ends`].
fn list_interval<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    elements: &[Interval],
) -> Interval {
    let (lower, upper) = filled_ends(marks, types, scratch, elements, &[]);
    Interval {
        lower: types.list(lower),
        upper: types.list(upper),
    }
}

/// The ends of a container literal's element type over `filled`, its elements' static types, and
/// `gates`, the static types of what else must be exact for the run to fill it — a dict's keys:
/// [`Rule::Fill`] through its door, so the run's fill where every one
/// is exact and the plain ends otherwise are one type at load and under every binding. Outside a
/// walk, `Never` up to the union of the uppers, which the fill only narrows.
fn filled_ends<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    filled: &[Interval],
    gates: &[Interval],
) -> (Parametric, Parametric) {
    let mut operands = BumpVec::with_capacity_in(2 * (filled.len() + gates.len()), scratch);
    for each in filled.iter().chain(gates) {
        operands.push(DeclaredType::Type(each.lower));
        operands.push(DeclaredType::Type(each.upper));
    }
    let mut uppers = BumpVec::with_capacity_in(filled.len(), scratch);
    uppers.extend(filled.iter().map(|each| each.upper));
    let undecided = [KType::NEVER.into(), types.union_of(scratch, &uppers)];
    let rule = crate::scope::Rule::Fill {
        filled: filled.len() as u32,
    };
    match judge::ruled(marks, types, scratch, (rule, &operands), &undecided) {
        Some([lower, upper]) => (*lower, *upper),
        _ => (undecided[0], undecided[1]),
    }
}

#[cfg(test)]
thread_local! {
    /// Whether the walk leaves every keyworded use whole and refuses none: what the narrowing law
    /// loads a program under to see the call a narrowing or a refusal stands for.
    static UNNARROWED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `load` with every keyworded use left whole — no narrowing, no refusal — and each argument's
/// contribution still recorded.
#[cfg(test)]
pub(super) fn unnarrowed<R>(load: impl FnOnce() -> R) -> R {
    /// Clears the switch however `load` ends, so a panicking case leaves it off for the next.
    struct Cleared;
    impl Drop for Cleared {
        fn drop(&mut self) {
            UNNARROWED.with(|switch| switch.set(false));
        }
    }
    UNNARROWED.with(|switch| switch.set(true));
    let _cleared = Cleared;
    load()
}

#[cfg(test)]
/// What a load did, counted for the tests that bound it: each a kind of work the pass's memos keep
/// linear in the program.
#[cfg(test)]
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct LoadCounts {
    /// Reads of what a view binds ([`view_of`](Pass::view_of)).
    pub view_reads: usize,
    /// Fits the walk computed for a `:|`'s view.
    pub fits: usize,
    /// Reads of the type a view's source carries, made to fit it.
    pub source_reads: usize,
    /// Labels laid in program storage for leaves' chains.
    pub chain_labels: usize,
    /// Slices laid in program storage for bodies' captures.
    pub capture_slices: usize,
    /// Entries laid in frontiers: each unknown a unit gathered itself, and each frontier it read.
    pub frontier_entries: usize,
    /// Entries the walk's gatherings took: an unknown, or a read of an ended frontier.
    pub noted: usize,
    /// Reads of what the load knows of a candidate's registered shape
    /// ([`candidate`](Pass::candidate)).
    pub candidate_reads: usize,
    /// Reads of the slots a shape's solve reads ([`solving`](Pass::solving)).
    pub solving_reads: usize,
    /// Peeks computed at a part ([`peeked`](Pass::peeked)), past the level's memo.
    pub peeks: usize,
    /// Reads of whether a part is a value its frame body received
    /// ([`received`](Pass::received)), past the level's memo.
    pub receipts: usize,
    /// Questions the doors posed over run-bound names ([`asked`](crate::elaborate::judge::Marks::asked)).
    pub posed: usize,
}

#[cfg(test)]
thread_local! {
    /// The open marks each unit record a walk laid holds of its own, by kind: the records holding
    /// one of the kind, and its marks. Tests reset it.
    pub(crate) static TALLY: std::cell::Cell<[Tallied; UNMARKED]> =
        const { std::cell::Cell::new([Tallied { records: 0, marks: 0 }; UNMARKED]) };
    /// How many units a walk re-ran for an undecided mark: none, the load walking each unit once.
    /// Tests reset it.
    pub(crate) static HELD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One kind's row of [`TALLY`].
#[cfg(test)]
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Tallied {
    pub records: usize,
    pub marks: usize,
}

/// Count the open marks of `frontier`'s own in [`TALLY`].
#[cfg(test)]
fn tally(frontier: Frontier<'_>) {
    TALLY.with(|tally| {
        let mut rows = tally.get();
        let mut seen = [false; UNMARKED];
        for noted in frontier.own() {
            if let crate::scope::Mark::Open(open) = noted.mark {
                rows[open.kind as usize].marks += 1;
                seen[open.kind as usize] = true;
            }
        }
        (rows.iter_mut().zip(seen)).for_each(|(row, seen)| row.records += usize::from(seen));
        tally.set(rows);
    });
}

/// How many open-mark kinds [`TALLY`] counts.
#[cfg(test)]
pub(crate) const UNMARKED: usize = crate::scope::OpenKind::COUNT;

#[cfg(test)]
impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
}

#[cfg(test)]
thread_local! {
    /// What the loads on this thread did since [`counted`] last began.
    static COUNTS: std::cell::Cell<LoadCounts> = std::cell::Cell::new(LoadCounts::default());
}

/// The ask of the pair an argument of static type `typed`, whose upper end holds a variable a solve
/// reads, asks — whether its upper end is `Any`, then (`second`) whether its ends are one type —
/// as the two sides of a `Same`: the argument is unknown, leaving its use to the call, where the
/// first holds and the second does not. An opaque value's ends are both `Any`.
fn open_ask(typed: Interval, second: bool) -> (DeclaredType<Parametric>, DeclaredType<Parametric>) {
    match second {
        false => (typed.upper.into(), DeclaredType::Type(KType::ANY.into())),
        true => (typed.lower.into(), typed.upper.into()),
    }
}

/// Add to one of the load's counts.
#[cfg(test)]
fn count(bump: impl FnOnce(&mut LoadCounts)) {
    COUNTS.with(|counts| {
        let mut now = counts.get();
        bump(&mut now);
        counts.set(now);
    });
}

/// Run `load` from zero counts, beside what it counted.
#[cfg(test)]
pub(super) fn counted<R>(load: impl FnOnce() -> R) -> (R, LoadCounts) {
    COUNTS.with(|counts| counts.set(LoadCounts::default()));
    let read = load();
    (read, COUNTS.with(std::cell::Cell::get))
}

/// Whether loads leave every keyworded use whole now.
fn unnarrowed_now() -> bool {
    #[cfg(test)]
    return UNNARROWED.with(std::cell::Cell::get);
    #[cfg(not(test))]
    false
}

/// Each splice the quote `node` owns, its operand beside where it is written: among its own parts,
/// its groups', each literal element's, and those of each quote a builtin reads as written.
fn each_splice(node: &KExpression<'_>, out: &mut dyn FnMut(ValueSymbol, SourceRef)) {
    let slots = node.written_slots();
    for (index, part) in node.parts.iter().enumerate() {
        match &part.value {
            ExpressionPart::Splice(name) => out(
                *name,
                SourceRef {
                    span: part.span.unwrap_or(node.source.span),
                    ..node.source
                },
            ),
            part => each_splice_under(part, slots.at(index), out),
        }
    }
}

/// Each splice the quote around `part` owns under it, `written` whether its slot is read as written:
/// in a group, a quote a builtin reads as written, or a literal's elements, read as their literal is.
fn each_splice_under(
    part: &ExpressionPart<'_>,
    written: bool,
    out: &mut dyn FnMut(ValueSymbol, SourceRef),
) {
    match part {
        ExpressionPart::Expression(inner) => each_splice(inner, out),
        ExpressionPart::QuotedExpression(inner) if written => each_splice(inner, out),
        literal if literal.is_literal() => {
            let mut at = 0;
            while let Some(element) = literal.child(at) {
                each_splice_under(element, written, out);
                at += 1;
            }
        }
        _ => {}
    }
}
