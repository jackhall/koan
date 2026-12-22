//! *Fits* over two signature types, the two scheme relations *fits*' instantiation clauses read,
//! and the specificity verdict a dispatch ranks candidates by.
//!
//! [`sig_fits`] is *fits* for signatures: `offered` fits `asked` when, for each application `asked`
//! holds ([`signatures`](super::signatures)), the offered members — pooled across the offered
//! applications — supply every member the asked one names: each manifest member equal, each value
//! slot under the declared type, each keyworded member satisfied by some overload at its key, and
//! each operator record covered at an equal mode. Each pin of the asked application must lie
//! within its parameter's bound, unless the offered side pins that parameter alike
//! ([`within_head_bound`]). An application's unpinned head parameters are
//! solved first, as a call solves its group: pass A pools what the asked members contribute, one
//! offered overload per keyworded member and tried in turn, and takes the least instance; pass C
//! checks every member under that solution. A member's own `FOR ALL` variable is solved afresh on
//! the offered side and held rigid on the asked one.

use crate::symbols::{BinderSymbol, KeywordSymbol, TypeSymbol, ValueSymbol};
use bumpstorage::{BumpAllocator, BumpVec};

use super::chain::TypeChain;
use super::handle::{DeclaredType, KType, Naming, Parametric, TypeHandle};
use super::lattice::{join_iter, meet_through_variables};
use super::node::{Group, TypeNode};
use super::operators::ReductionMode;
use super::order::{fits, satisfied_by};
use super::ranking::{STAND_IN_LEVEL, admits_by_class, class_at_least, piece};
use super::schema::{
    DeclaredGroup, Members, SigOrigin, SigSchema, member as schema_member, parameter_bound,
};
use super::shape::{
    Shape, Specificity, elements_key_equal, keys_equal, shape_classes, shape_elements, slots_of,
};
use super::signatures::{Application, applications, applications_under};
use super::stored::Linked;
use super::substitute::{bound_above, instantiate_quantified, substitute_parameters};
use super::tiers::Habitat;
use super::unify::{
    Collector, Interval, Reported, Solution, SolveRecord, UnifyFailure, admits, within_head_bound,
};
use super::walk::Variance;
use super::walk::unary::{Visit, visit};

// --- Specificity ---

/// Whether `declared` admits `candidate` class by class — `declared`'s variables solved,
/// `candidate`'s rigid — then `declared`'s return under `candidate`'s: *fits*' instantiation
/// clause for two shapes.
///
/// Prenex instantiation through the collector: each slot pair asks the candidate's slot to lie
/// under the declared one (covariant for the collector, since a slot's own polarity is
/// contravariant), class by class, then the return pair asks the declared return to lie under the
/// candidate's. Since each candidate slot stands for every type a call carries under it, a later
/// class reads an earlier variable at its reach interval, not at the point a call would pin
/// (README § Priority classes). The candidate's `Quantified` nodes fall to the rigid rule
/// automatically, because the collector only ever solves declared-side variables and the carried
/// side is never substituted. Two things that are not both shapes under one key and one ranking
/// admit nothing.
pub(super) fn admits_shape<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    declared: Linked<'run>,
    candidate: Linked<'run>,
) -> bool {
    let (Some(declared), Some(candidate)) = (Shape::of(declared), Shape::of(candidate)) else {
        return false;
    };
    if !elements_key_equal(declared.elements, candidate.elements)
        || declared.classes != candidate.classes
    {
        return false;
    }
    admits_by_class(types, scratch, declared, candidate)
}

/// Whether `declared` admits `candidate` name by name — `declared`'s variables solved,
/// `candidate`'s rigid — with `declared`'s return under `candidate`'s. The function twin of
/// [`admits_shape`], reached from *fits* alone.
pub(super) fn admits_function<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    declared: Linked<'run>,
    candidate: Linked<'run>,
) -> bool {
    let (reported, _) = solve_function::<Linked<'run>>(types, scratch, declared, candidate);
    reported.solution.is_ok()
}

/// The solve [`admits_function`] and [`instance_under`] share: `declared`'s group, collected over
/// what `candidate` contributes ([`collect_function`]), and solved with its pieces
/// ([`solve_with_pieces`], the candidate's own variables rigid), beside which variables a
/// contribution reached.
fn solve_function<'s, 'run: 's, T: Naming<'run> + Eq>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    declared: Linked<'run>,
    candidate: Linked<'run>,
) -> (Reported<'s, T>, &'s [bool]) {
    let ((group, declared), (rigid, candidate)) = (declared.split(), candidate.split());
    let (reported, reach, _) =
        solve_with_pieces::<T>(types, scratch, group, rigid, &[], |collector, picks| {
            collect_function(types, scratch, declared, candidate, collector, picks)
        });
    (reported, reach)
}

/// Which step of [`solve_by_name`](super::typed::solve_by_name)'s solve refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolveRefused {
    /// A pair does not admit its argument.
    Unfit,
    /// The contributions leave some variable an empty interval.
    Unsolved,
    /// A piece variable's base, as solved, may lack the piece.
    NoPiece,
    /// A pair typed at a piece does not admit its argument with every variable at its solution.
    Again,
}

/// Solve `group` over what `collect` contributes, every variable `pinned` names pinned first,
/// beside which variables a contribution reached and which step refused, if one did. `collect`
/// admits each pair whose declared side the picker it is handed picks, into the collector it is
/// handed: whether each admits.
///
/// The pairs are one class, so where the group holds a piece variable, no contribution solves
/// it: each is pinned to the piece of its base's solution ([`piece`], `rigid`'s variables rigid),
/// and every pair typed at a piece is admitted again with each variable at its solution. The
/// solution holds each piece at its pin, which reaches what its base does; a piece that has none,
/// or a pair that does not admit again, fails it.
fn solve_with_pieces<'s, 'run: 's, T: Naming<'run> + Eq>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    group: Group<'_>,
    rigid: Group<'run>,
    pinned: &[Option<Linked<'run>>],
    collect: impl Fn(&mut Collector<'s, 'run, T>, &dyn Fn(Linked<'run>) -> bool) -> bool,
) -> (Reported<'s, T>, &'s [bool], Option<SolveRefused>) {
    let bound = |variable: usize| types.enter(group.bounds[variable].raw());
    let mut collector = Collector::<T>::new(types, scratch, group.bounds);
    for (variable, to) in pinned.iter().enumerate() {
        if let Some(to) = to {
            collector.pin_node(types, variable, bound(variable), to);
        }
    }
    let admitted = collect(&mut collector, &|_| true);
    let mut reported = collector.solve_reporting(types, admitted);
    let reach = collector.reach();
    let refused = match (&reported.solution, admitted) {
        (Ok(_), _) => None,
        (Err(_), false) => Some(SolveRefused::Unfit),
        (Err(_), true) => Some(SolveRefused::Unsolved),
    };
    let is_piece = |variable: usize| group.piece_of(variable).is_some();
    let arity = group.bounds.len();
    if !(0..arity).any(is_piece) {
        return (reported, reach, refused);
    }
    let Ok(solution) = &mut reported.solution else {
        return (reported, reach, refused);
    };
    let reach = scratch.alloc_slice_copy(reach);
    for variable in (0..arity).filter(|variable| is_piece(*variable)) {
        let (of, step) = group.piece_of(variable).expect("a piece");
        match piece(types, scratch, rigid, solution[of].linked(types), step) {
            Some(pinned) => solution[variable] = T::read(pinned),
            None => {
                reported.solution = Err(UnifyFailure::Mismatch);
                return (reported, reach, Some(SolveRefused::NoPiece));
            }
        }
        reach[variable] = reach.get(of).copied().unwrap_or(false);
    }
    let mut again = Collector::<T>::new(types, scratch, group.bounds);
    for (variable, solved) in solution.iter().enumerate() {
        again.pin_node(types, variable, bound(variable), solved.linked(types));
    }
    let at_piece = |position: Linked<'run>| {
        (0..arity).any(|variable| {
            is_piece(variable) && types.references_quantifier(scratch, position, variable)
        })
    };
    if !(collect(&mut again, &at_piece) && again.solve(types).is_ok()) {
        reported.solution = Err(UnifyFailure::Mismatch);
        return (reported, reach, Some(SolveRefused::Again));
    }
    (reported, reach, None)
}

/// [`solve_by_name`](super::typed::solve_by_name) over nodes: `group` solved from closed `pairs`,
/// each `(declared, given, variance)`, with every variable `pinned` names pinned first.
pub(super) fn solve_pairs<'s, 'run: 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    group: Group<'_>,
    pinned: &[Option<Linked<'run>>],
    pairs: &[(Linked<'run>, Linked<'run>, Variance)],
) -> Result<BumpVec<'s, KType>, SolveRefused> {
    let collect = |collector: &mut Collector<'s, 'run, KType>,
                   picks: &dyn Fn(Linked<'run>) -> bool| {
        (pairs.iter()).all(|(declared, given, variance)| {
            !picks(declared)
                || admits(types, scratch, declared, given, *variance, collector).is_ok()
        })
    };
    let (reported, _, refused) =
        solve_with_pieces::<KType>(types, scratch, group, Group::EMPTY, pinned, collect);
    match refused {
        None => Ok(reported
            .solution
            .expect("a solve no step refused is solved")),
        Some(refused) => Err(refused),
    }
}

/// Collect what `candidate` contributes to `declared`'s group into `collector`, opened over that
/// group's bounds, from each pair whose declared side `picks` picks: whether every such pair
/// admits, before any solve. The walk [`solve_function`] runs.
///
/// Width is the order's own: every name `declared` asks for, `candidate` must have, and a name
/// only `candidate` has is one `declared` never needs. A parameter pair asks the candidate's
/// parameter to lie under the declared one (covariant for the collector, since a parameter's own
/// polarity is contravariant) and the return pair asks the declared return to lie under the
/// candidate's.
fn collect_function<'run, T>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    declared: Linked<'run>,
    candidate: Linked<'run>,
    collector: &mut Collector<'_, 'run, T>,
    picks: impl Fn(Linked<'run>) -> bool,
) -> bool {
    let (
        TypeNode::KFunction {
            params: declared_params,
            ret: declared_ret,
            ..
        },
        TypeNode::KFunction {
            params: candidate_params,
            ret: candidate_ret,
            ..
        },
    ) = (declared.view(), candidate.view())
    else {
        return false;
    };
    for (name, slot) in declared_params.iter() {
        let Some(argument) = candidate_params.get(name.symbol()) else {
            return false;
        };
        if picks(slot) && admits(types, scratch, slot, argument, Variance::Co, collector).is_err() {
            return false;
        }
    }
    !picks(declared_ret)
        || admits(
            types,
            scratch,
            declared_ret,
            candidate_ret,
            Variance::Contra,
            collector,
        )
        .is_ok()
}

/// The least instance of `scheme` under `wanted`, a function type: *fits*' instantiation clause
/// for a function scheme, answering the solution in group order rather than whether one exists.
/// Each variable some contribution reaches takes its least instance; one none reaches is reported
/// unreached ([`SolveRecord::reached`]), never read as its bound. Unsolved where the scheme does not
/// fit `wanted`. Each interval is its solution: the instance is wanted at one type.
pub(super) fn instance_under<'s, 'run: 's, T: Naming<'run> + Eq>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    scheme: Linked<'run>,
    wanted: Linked<'run>,
) -> SolveRecord<'s, T> {
    let (group, body) = scheme.split();
    debug_assert!(!group.bounds.is_empty(), "a scheme binds a group");
    debug_assert!(
        matches!(body.view(), TypeNode::KFunction { .. }),
        "an instance is taken of a function scheme"
    );
    debug_assert!(
        matches!(wanted.view(), TypeNode::KFunction { .. }),
        "an instance is wanted at a function type"
    );
    let (reported, reached) = solve_function::<T>(types, scratch, scheme, wanted);
    SolveRecord {
        solved: reported.solution.ok().map(|solution| {
            let types = solution.leak();
            Solution {
                types,
                intervals: scratch
                    .alloc_slice_fill_iter(types.iter().map(|each| Interval::point(*each))),
            }
        }),
        reached,
        report: reported.report.map(|report| &*scratch.alloc(report)),
    }
}

/// Rank two candidates under one bucket key and ranking, lexicographically by class.
///
/// At each class in turn, `a` is at least as specific as `b` when `b`'s slots there admit `a`'s
/// ([`class_at_least`]); the first class at which exactly one side holds decides. For monomorphic
/// shapes each class is pointwise *fits* over its slots — wider than the order for signature
/// types, where a signature asking more members fits one asking fewer; for a generic candidate it
/// is the classic "more specific method" rule, so `(f _ :Number)` beats `(f FOR ALL (Elt) _ :Elt)`
/// and `(f _ :Any)` ties with it. Every class holding both ways is `Equal`; a pair no class orders
/// and some class leaves unrelated is `Incomparable`, as are shapes under different keys or
/// rankings.
pub(super) fn shape_specificity<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    a: Linked<'run>,
    b: Linked<'run>,
) -> Specificity {
    let (Some(ranked_a), Some(ranked_b)) = (Shape::of(a), Shape::of(b)) else {
        // Two things that are not both shapes have no bucket in common to rank under, which is a
        // refusal rather than a tie: the empty element run a non-shape reads as would otherwise
        // make every pair of leaves compare `Equal`.
        return Specificity::Incomparable;
    };
    if !elements_key_equal(ranked_a.elements, ranked_b.elements)
        || ranked_a.classes != ranked_b.classes
    {
        return Specificity::Incomparable;
    }
    let mut every_class_both = true;
    for class in ranked_a.class_indices() {
        let more = class_at_least(types, scratch, a, b, class);
        let less = class_at_least(types, scratch, b, a, class);
        match (more, less) {
            (true, false) => return Specificity::StrictlyMore,
            (false, true) => return Specificity::StrictlyLess,
            (true, true) => {}
            (false, false) => every_class_both = false,
        }
    }
    if every_class_both {
        Specificity::Equal
    } else {
        Specificity::Incomparable
    }
}

// --- Fits ---

/// Why `offered` does not fit an asked signature type — the per-member rule that rejected, carrying
/// the offending member's symbol and the handles that disagreed, each typed as a member type is: a
/// value slot or a keyworded member may be a scheme.
///
/// Symbols and handles rather than rendered text: rendering needs the symbol interner, which is the
/// caller's, so the caller words the failure.
/// `Copy` and unboxed, so a negative verdict allocates nothing it does not name. A run it names is
/// either an asked schema's own (`'run`) or staged in the caller's scratch (`'s`).
#[derive(Clone, Copy, Debug)]
pub enum FitsFailure<'run, 's> {
    MissingTypeMember {
        name: TypeSymbol,
    },
    ManifestMismatch {
        name: TypeSymbol,
        got: Parametric,
        expected: Parametric,
    },
    MissingValueSlot {
        name: ValueSymbol,
    },
    ValueSlotMismatch {
        name: ValueSymbol,
        got: DeclaredType<Parametric>,
        expected: DeclaredType<Parametric>,
    },
    /// The offered side declares no dispatch bucket under the asked member's key at all.
    MissingKeyworded {
        head: DeclaredType<Parametric>,
    },
    /// The bucket exists under a different ranking than the asked member's: one keyword pattern
    /// carries one order, so no overload in it can satisfy the member.
    RankingMismatch {
        head: DeclaredType<Parametric>,
        got: DeclaredType<Parametric>,
    },
    /// The bucket exists but no overload in it satisfies the asked member.
    KeywordedMismatch {
        head: DeclaredType<Parametric>,
        got: &'s [DeclaredType<Parametric>],
    },
    /// Every overload under the key failed, and the first failed at a position the asked member
    /// **quantifies** over: a concrete position there says the module implements one instantiation
    /// where the signature declares an operation holding at every one.
    QuantifiedMismatch {
        head: DeclaredType<Parametric>,
        parameter: TypeSymbol,
        got: Parametric,
    },
    /// No record in the offered operator registry covers the asked record's members.
    MissingOperatorGroup {
        members: &'run [KeywordSymbol],
    },
    /// A record covering the asked members exists, but chains them a different way.
    OperatorModeMismatch {
        members: &'run [KeywordSymbol],
        expected: ReductionMode,
        got: ReductionMode,
    },
    /// What the offered members contribute to a head parameter the application leaves unpinned
    /// denotes no type.
    Unsolved {
        parameter: TypeSymbol,
    },
    /// The asked application pins a head parameter outside the bound it was declared under, at a
    /// type the offered side does not pin it at: no module fits there.
    PinOutsideBound {
        parameter: TypeSymbol,
        pin: Parametric,
        bound: KType,
    },
    /// A module's self-signature is asked, and only a set holding that very handle fits it.
    SelfSignature {
        expected: KType,
    },
}

/// Whether `offered` fits every application `asked` holds — *fits*, the relation a question reads,
/// over two signature types. Each asked application is fitted on its own
/// ([`fits_application`]), so the solution each one takes is its own.
pub(super) fn sig_fits<'run: 's, 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    offered: Linked<'run>,
    asked: Linked<'run>,
) -> Result<(), FitsFailure<'run, 's>> {
    let asked = applications(scratch, asked).expect("fits asks a signature type");
    // *Fits* contains the order: a set under the asked one by R-5 fits it with nothing to solve.
    let held = applications(scratch, offered).expect("fits offers a signature type");
    if applications_under(&held, &asked) {
        return Ok(());
    }
    for application in asked.iter() {
        fits_one(types, scratch, offered, *application)?;
    }
    Ok(())
}

/// `offered` fitted against the one application of `signature` with `pins`, and what that solves
/// each of `signature`'s head parameters to: the pins, then the solution for each unpinned one.
/// What the view door reads as the source's bindings.
pub(super) fn fits_application<'run, 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    offered: Linked<'run>,
    signature: Linked<'run>,
    pins: &[(BinderSymbol, Linked<'run>)],
) -> Result<Members<'s, TypeSymbol, Linked<'run>>, FitsFailure<'run, 's>> {
    let pins = scratch.alloc_slice_copy(pins);
    fits_one(types, scratch, offered, Application { signature, pins })
}

/// [`fits_application`]'s solution where it fixes each parameter: `None` where `offered` does not
/// fit, or where the solution names a stand-in for one of the offered side's own unpinned
/// parameters or a rigid variable `offered` holds only inside a signature. A stand-in names a type
/// no reader may learn, and a binding never reaches sealed content, so a run would read the
/// variable unbound: a solution holding either fixes nothing. What a pin over a call's own
/// variable solves it to ([`Admits`](super::unify)).
pub(super) fn fits_at_open<'run, 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    offered: Linked<'run>,
    signature: Linked<'run>,
    fixed: &[(BinderSymbol, Linked<'run>)],
) -> Option<Members<'s, TypeSymbol, Linked<'run>>> {
    let solution = fits_application(types, scratch, offered, signature, fixed).ok()?;
    let held = applications(scratch, offered).map_or(0, |set| set.len());
    let stand_in = |level: usize| (OFFERED_LEVEL + 1 - held..=OFFERED_LEVEL).contains(&level);
    let rigid = |node: &TypeNode<'run, Linked<'run>>| {
        matches!(
            node,
            TypeNode::Lexical { .. } | TypeNode::Path { .. } | TypeNode::Derived { .. }
        )
    };
    // The rigid variables a binding reaches: those outside sealed content, on either side.
    let mut reached = BumpVec::new_in(scratch);
    for root in std::iter::once(offered).chain(fixed.iter().map(|(_, pin)| *pin)) {
        visit(scratch, root, &mut |at, node, _| {
            if !at.contains_rigid() {
                return Visit::Skip;
            }
            if rigid(node) {
                reached.push(at);
            }
            Visit::Descend
        });
    }
    let hidden = solution.iter().any(|(_, solved)| {
        visit(scratch, solved, &mut |at, node, _| match *node {
            _ if !at.contains_rigid() => Visit::Skip,
            TypeNode::Lexical { level, .. } if stand_in(level) => Visit::Stop,
            _ if rigid(node) && !reached.contains(&at) => Visit::Stop,
            _ => Visit::Descend,
        })
    });
    (!hidden).then_some(solution)
}

/// How one part of a meet, a signature or an application of one, declares its type member
/// `label`.
#[derive(Clone, Copy)]
enum PartMember<'run> {
    /// It declares no such member.
    Not,
    /// A head parameter its pins fix at this type.
    Pinned(Linked<'run>),
    /// A manifest member, at this type over the signature's own head parameters.
    Manifest(Linked<'run>),
    /// A head parameter its pins leave open.
    Open,
}

/// The signature `part`, one part of a meet, applies, its pins, and how it declares its type member
/// `label` ([`PartMember`]): what [`meet_piece`] reads of each part for one module, and
/// [`meet_member`] for every module fitting the meet.
fn part_member<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    part: Linked<'run>,
    label: TypeSymbol,
) -> (
    Linked<'run>,
    &'run [(BinderSymbol, Linked<'run>)],
    PartMember<'run>,
) {
    let (signature, pins) = match part.view() {
        TypeNode::SignatureApply { signature, pins } => (signature, pins.raw()),
        _ => (part, &[][..]),
    };
    let schema = schema_of(signature);
    let pinned = (pins.iter()).find(|(held, _)| *held == BinderSymbol::Type(label));
    let declares = match (pinned, schema_member(schema.parameters, label)) {
        (Some((_, pin)), _) => PartMember::Pinned(pin),
        (None, Some(_)) => PartMember::Open,
        (None, None) => match schema_member(schema.manifest_members, label) {
            Some(manifest) => PartMember::Manifest(types.enter(manifest.raw())),
            None => PartMember::Not,
        },
    };
    (signature, pins, declares)
}

/// The type member `label` the closed module type `base` has through the meet whose parts are
/// `parts`: the one type at which `base` fits every part declaring `label`, a head parameter or a
/// manifest member. A part fixing it — pinning the parameter, or declaring it manifest — fixes
/// that type, and the parts fixing it must agree; with none, it is the join of what `base`'s least
/// fit to each part leaving it open solves it to. `base` must fit each part leaving it open
/// pinned at that type. `None` where `base` fits some part declaring `label` not at all, or at no
/// one type: a module whose parts give `label` no common type has no such member.
pub(super) fn meet_piece<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    base: Linked<'run>,
    parts: impl Iterator<Item = Linked<'run>>,
    label: TypeSymbol,
) -> Option<Linked<'run>> {
    let name = BinderSymbol::Type(label);
    let mut fixed = None;
    let mut open = BumpVec::new_in(scratch);
    for part in parts {
        let (signature, pins, declares) = part_member(types, part, label);
        if let PartMember::Not = declares {
            continue;
        }
        let solution = fits_at_open(types, scratch, base, signature, pins)?;
        let at = match declares {
            PartMember::Pinned(pin) => pin,
            PartMember::Manifest(manifest) => {
                substitute_parameters(types, scratch, manifest, solution)
            }
            PartMember::Open => {
                open.push((signature, pins, schema_member(solution, label)?));
                continue;
            }
            PartMember::Not => unreachable!("a part declaring no such member is passed over"),
        };
        match fixed {
            None => fixed = Some(at),
            Some(earlier) if earlier == at => {}
            Some(_) => return None,
        }
    }
    if fixed.is_none() && open.is_empty() {
        return None;
    }
    let piece = fixed.unwrap_or_else(|| join_iter(types, scratch, open.iter().map(|(.., at)| *at)));
    for (signature, pins, _) in open.iter() {
        let mut at = BumpVec::with_capacity_in(pins.len() + 1, scratch);
        at.extend_from_slice(pins);
        at.push((name, piece));
        fits_at_open(types, scratch, base, signature, &at)?;
    }
    Some(piece)
}

/// What a meet's type member is for the modules fitting the meet, read off its parts alone: what
/// [`meet_piece`] answers for each module, where a load decides it for every one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MeetMember<T> {
    /// No part declares it.
    Absent,
    /// The parts fixing it fix it at types the caller's sameness does not call one: no module has
    /// it, where that sameness decides.
    Disagrees,
    /// A part declares it a manifest member over a head parameter its pins leave open, and no
    /// part declares it a manifest member closed under its pins, so each module fixes it at a type
    /// of its own. `guaranteed`: where every part declaring it declares it so, since each such
    /// manifest member is the module's own member, or where that part alone declares it.
    Varies { guaranteed: bool },
    /// `fixed`: the one type the parts fixing it fix it at, a pin or a manifest member under its
    /// part's pins, which a manifest member over an open parameter then equals too, since each
    /// manifest member is the module's own; `open`: whether some part leaves it an open head
    /// parameter, which each module fits at one type with `fixed`. `guaranteed`: whether every
    /// module fitting the meet has it — where one part declares it, where no part leaves it open,
    /// or where none fixes it and each leaves it open under one bound and reads it only
    /// covariantly, since then the least fits of a module to the parts join to a type it fits each
    /// at.
    Declared {
        fixed: Option<T>,
        open: bool,
        guaranteed: bool,
    },
}

/// What the type member `label` of the meet whose parts are `parts` is for the modules fitting it
/// ([`MeetMember`]), two types the parts fix it at told one by `same`: by handle where they are
/// closed, and where they hold variables, as the caller decides it.
pub(super) fn meet_member<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    parts: impl Iterator<Item = Linked<'run>>,
    label: TypeSymbol,
    same: &mut dyn FnMut(Linked<'run>, Linked<'run>) -> bool,
) -> MeetMember<Linked<'run>> {
    let (mut declaring, mut fixed, mut closed, mut varies) = (0usize, None, false, false);
    let mut open = BumpVec::new_in(scratch);
    for part in parts {
        let (signature, pins, declares) = part_member(types, part, label);
        let at = match declares {
            PartMember::Not => continue,
            PartMember::Pinned(pin) => pin,
            PartMember::Manifest(manifest) => {
                match under_pins(types, scratch, signature, pins, manifest) {
                    (read, None) => {
                        closed = true;
                        read
                    }
                    (_, Some(_)) => {
                        (declaring, varies) = (declaring + 1, true);
                        continue;
                    }
                }
            }
            PartMember::Open => {
                let parameter = schema_member(schema_of(signature).parameters, label);
                open.push((
                    signature,
                    parameter.expect("an open part names the parameter"),
                ));
                declaring += 1;
                continue;
            }
        };
        declaring += 1;
        match fixed {
            None => fixed = Some(at),
            Some(earlier) if same(earlier, at) => {}
            Some(_) => return MeetMember::Disagrees,
        }
    }
    let alone = declaring <= 1;
    if declaring == 0 {
        return MeetMember::Absent;
    }
    // Each manifest member is the module's own member: a closed one fixes every other.
    if varies && !closed {
        let only_manifest = fixed.is_none() && open.is_empty();
        return MeetMember::Varies {
            guaranteed: alone || only_manifest,
        };
    }
    let one_bound = open.windows(2).all(|pair| pair[0].1 == pair[1].1);
    let covariant = |(signature, _): &(Linked<'run>, _)| {
        matches!(
            parameter_occurs(types, scratch, signature, label).0,
            Occurs::Only(Variance::Co)
        )
    };
    let guaranteed =
        alone || open.is_empty() || (fixed.is_none() && one_bound && open.iter().all(covariant));
    MeetMember::Declared {
        fixed,
        open: !open.is_empty(),
        guaranteed,
    }
}

/// `read`, a member type of `signature`, under `pins`: each head parameter they pin replaced by its
/// pin, beside the first head parameter `read` reads that they leave open, which each module
/// fitting the application fixes at a type of its own.
pub(super) fn under_pins<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    signature: Linked<'run>,
    pins: &[(BinderSymbol, Linked<'run>)],
    read: Linked<'run>,
) -> (Linked<'run>, Option<TypeSymbol>) {
    let (mut bound, mut unpinned) = (BumpVec::new_in(scratch), None);
    for (parameter, _) in schema_of(signature).parameters.iter() {
        match (pins.iter()).find(|(held, _)| *held == BinderSymbol::Type(*parameter)) {
            Some((_, pin)) => bound.push((*parameter, *pin)),
            None if unpinned.is_none() => {
                let reads = DeclaredType::Type(Parametric::read(read));
                if types.mentions_parameter(scratch, reads, *parameter) {
                    unpinned = Some(*parameter);
                }
            }
            None => {}
        }
    }
    let read = substitute_parameters(types, scratch, read, Members::from_table(bound));
    (read, unpinned)
}

/// How a signature's head parameter occurs in the members a module's fit checks, which says which
/// pins within the parameter's bound a module fitting the signature at one pin fits it at too.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Occurs {
    /// Only at positions of this polarity in value slots and keyworded members: a module fitting at
    /// a pin fits at every pin above it (`Co`) or below it (`Contra`). A parameter no member reads
    /// is `Co`: a module fits at every pin within the bound, so at every one above a pin it fits at.
    Only(Variance),
    /// At both polarities, or where the fit compares it exactly — a manifest member, a signature
    /// type's pin, a projection or derived name — so a module fits at one pin at a time.
    Both,
}

/// How `signature`'s head parameter `name` occurs in its members ([`Occurs`]), beside the bound it
/// was declared under. A value slot or keyworded member is offered under its declared type, a
/// covariant position.
pub(super) fn parameter_occurs<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    signature: Linked<'run>,
    name: TypeSymbol,
) -> (Occurs, Linked<'run>) {
    let schema = schema_of(signature);
    let Some(parameter) = schema_member(schema.parameters, name) else {
        return (Occurs::Both, types.any());
    };
    let parameter = types.enter(parameter.raw());
    let holds = |root: Linked<'run>| {
        visit(scratch, root, &mut |at, _, _| match at == parameter {
            true => Visit::Stop,
            false if !at.contains_rigid() => Visit::Skip,
            false => Visit::Descend,
        })
    };
    let (mut co, mut contra, mut exact) = (false, false, false);
    let mut look = |root: Linked<'run>| {
        visit(scratch, root, &mut |at, node, context| {
            // The parameter is a `Parameter` node, which no subtree free of variables holds.
            if !at.contains_rigid() {
                return Visit::Skip;
            }
            if at == parameter {
                match context.variance() {
                    Variance::Co => co = true,
                    Variance::Contra => contra = true,
                }
                return Visit::Skip;
            }
            match node {
                TypeNode::Signature { .. }
                | TypeNode::SignatureApply { .. }
                | TypeNode::SignatureMeet { .. }
                | TypeNode::Projection { .. }
                | TypeNode::Derived { .. } => {
                    exact |= holds(at);
                    Visit::Skip
                }
                _ => Visit::Descend,
            }
        });
    };
    for (_, declared) in schema.value_slots.iter() {
        look(types.enter(declared.raw()));
    }
    for declared in schema.keyworded {
        look(types.enter(declared.raw()));
    }
    for (_, manifest) in schema.manifest_members.iter() {
        exact |= holds(types.enter(manifest.raw()));
    }
    for (other, bound) in schema.parameters.iter() {
        exact |= *other != name && holds(types.enter(bound.raw()));
    }
    let occurs = match (exact, co, contra) {
        (true, _, _) | (_, true, true) => Occurs::Both,
        (false, _, false) => Occurs::Only(Variance::Co),
        (false, false, true) => Occurs::Only(Variance::Contra),
    };
    (occurs, parameter_bound(parameter))
}

/// The class walks' stand-in level less one: the offered side's own unpinned parameters read as
/// lexical variables at `OFFERED_LEVEL - k` for its `k`th application, apart from every level the
/// elaborator mints and from the stand-ins an asked scheme opens its group to. Each is bounded by
/// `Any`: a head parameter's bound reveals nothing to a reader, so a signature over `Carrier`
/// bounded by `Number` offers no `Number`. Only an asked head parameter's bound reads the bound it
/// was declared under ([`within_head_bound`]).
const OFFERED_LEVEL: usize = STAND_IN_LEVEL - 1;

/// What the offered side's applications hold, pooled, every member type read under its
/// application's pins and stand-ins.
struct Offered<'run, 's> {
    /// Every manifest binding, in application order: a name two applications fix is listed twice,
    /// and each binding is read, so a meet fits wherever one of its applications does.
    manifest: BumpVec<'s, (TypeSymbol, Linked<'run>)>,
    /// Each value slot once, beside what its applications' offers pool to ([`pool_offers`]): the
    /// type a solve reads, then every other type the slot lies under at every binding.
    values: BumpVec<'s, (ValueSymbol, BumpVec<'s, Linked<'run>>)>,
    keyworded: BumpVec<'s, Linked<'run>>,
    operators: BumpVec<'s, DeclaredGroup<'run>>,
    /// Each unpinned parameter's stand-in, beside the bound it was declared under.
    declared: &'s [(Linked<'run>, Linked<'run>)],
}

impl<'run, 's> Offered<'run, 's> {
    /// The offered side's pool. Each member type and head parameter read out of a schema is a
    /// handle, entered once here.
    fn pool(
        types: &TypeChain<'run, impl Habitat<'run>>,
        scratch: BumpAllocator<'s>,
        offered: Linked<'run>,
    ) -> Self {
        let mut pool = Offered {
            manifest: BumpVec::new_in(scratch),
            values: BumpVec::new_in(scratch),
            keyworded: BumpVec::new_in(scratch),
            operators: BumpVec::new_in(scratch),
            declared: &[],
        };
        let mut declared = BumpVec::new_in(scratch);
        let set = applications(scratch, offered).expect("fits offers a signature type");
        for (k, application) in set.iter().enumerate() {
            let schema = schema_of(application.signature);
            let mut bindings = BumpVec::with_capacity_in(schema.parameters.len(), scratch);
            bindings.extend(schema.parameters.iter().map(|(name, parameter)| {
                let read = application.pin(name.symbol()).unwrap_or_else(|| {
                    let stand_in = types.lexical_node(
                        scratch,
                        OFFERED_LEVEL - k,
                        *name,
                        types.never(),
                        types.any(),
                    );
                    let bound = parameter_bound(types.enter(parameter.raw()));
                    declared.push((stand_in, bound));
                    stand_in
                });
                (*name, read)
            }));
            let bindings = Members::from_table(bindings);
            let read = |kt: Linked<'run>| substitute_parameters(types, scratch, kt, bindings);
            pool.manifest.extend(
                schema
                    .manifest_members
                    .iter()
                    .map(|(n, kt)| (*n, read(types.enter(kt.raw())))),
            );
            for (name, kt) in schema.value_slots.iter().copied() {
                let kt = read(types.enter(kt.raw()));
                match pool.values.iter_mut().find(|(held, _)| *held == name) {
                    Some((_, offers)) if offers.contains(&kt) => {}
                    Some((_, offers)) => offers.push(kt),
                    None => {
                        let mut offers = BumpVec::new_in(scratch);
                        offers.push(kt);
                        pool.values.push((name, offers));
                    }
                }
            }
            pool.keyworded.extend(
                schema
                    .keyworded
                    .iter()
                    .map(|kt| read(types.enter(kt.raw()))),
            );
            pool.operators.extend_from_slice(schema.operators);
        }
        for (_, offers) in pool.values.iter_mut() {
            pool_offers(types, scratch, offers);
        }
        pool.declared = declared.leak();
        pool
    }

    /// Each type the applications bind manifest member `name` to, once each, in application order.
    fn manifests(&self, name: TypeSymbol) -> impl Iterator<Item = Linked<'run>> + '_ {
        (self.manifest.iter().enumerate())
            .filter(move |(at, (held, kt))| {
                *held == name && !self.manifest[..*at].contains(&(name, *kt))
            })
            .map(|(_, (_, kt))| *kt)
    }

    /// The types value slot `name` lies under, the one a solve reads first.
    fn value(&self, name: ValueSymbol) -> Option<&[Linked<'run>]> {
        self.values
            .iter()
            .find(|(held, _)| *held == name)
            .map(|(_, offers)| &offers[..])
    }
}

/// Pool the types several applications offer for one value slot, whose type is their meet. Where
/// no offer holds a rigid variable, or the solver's meet is one of the offers, that meet is the
/// slot's type at every binding. Elsewhere a binding decides it: `Elt & Number` is `Never` by the
/// rigid rule and `Number` where a run binds `Elt` to it. So the slot is read from above: at the
/// meet of the offers read above their variables, then at each offer, under each of which every
/// binding's meet lies.
fn pool_offers<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    offers: &mut BumpVec<'_, Linked<'run>>,
) {
    if offers.len() < 2 {
        return;
    }
    let meet = |a, b| meet_through_variables(types, scratch, a, b);
    let met = (offers.iter().copied().reduce(meet)).expect("a slot some application offers");
    if offers.contains(&met) || offers.iter().all(|offer| !offer.contains_rigid()) {
        offers.clear();
        offers.push(met);
        return;
    }
    let above = (offers.iter())
        .map(|offer| bound_above(types, scratch, offer))
        .reduce(meet)
        .expect("a slot some application offers");
    offers.insert(0, above);
}

/// [`fits_application`] over an application already in hand.
fn fits_one<'run, 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    offered: Linked<'run>,
    asked: Application<'_, 'run>,
) -> Result<Members<'s, TypeSymbol, Linked<'run>>, FitsFailure<'run, 's>> {
    let schema = schema_of(asked.signature);
    // A module's self-signature on the asking side compares by handle.
    if schema.origin == SigOrigin::Module {
        let set = applications(scratch, offered).expect("fits offers a signature type");
        return if set
            .iter()
            .any(|held| held.signature == asked.signature && held.pins.is_empty())
        {
            Ok(Members::EMPTY)
        } else {
            Err(FitsFailure::SelfSignature {
                expected: KType::read(asked.signature),
            })
        };
    }
    let pool = Offered::pool(types, scratch, offered);
    let mut pinned = BumpVec::with_capacity_in(asked.pins.len(), scratch);
    pinned.extend(asked.pins.iter().map(|(name, kt)| {
        let BinderSymbol::Type(name) = name else {
            unreachable!("an application pins type parameters")
        };
        (*name, *kt)
    }));
    // No module fits a signature pinned outside a parameter's bound. A pin the offered side holds
    // alike is its own: its module fits there, or no value carries it.
    let held = applications(scratch, offered).expect("fits offers a signature type");
    for (name, pin) in pinned.iter().copied() {
        let Some(parameter) = schema_member(schema.parameters, name) else {
            continue;
        };
        let alike = |held: &Application<'_, 'run>| {
            held.signature == asked.signature && held.pin(name.symbol()) == Some(pin)
        };
        let bound = parameter_bound(types.enter(parameter.raw()));
        if !held.iter().any(alike) && !within_head_bound(types, scratch, pin, bound, pool.declared)
        {
            return Err(FitsFailure::PinOutsideBound {
                parameter: name,
                pin: Parametric::read(pin),
                bound: KType::read(bound),
            });
        }
    }
    let mut unpinned = BumpVec::new_in(scratch);
    unpinned.extend(
        schema
            .parameters
            .iter()
            .filter(|(name, _)| asked.pin(name.symbol()).is_none())
            .map(|(name, parameter)| (*name, types.enter(parameter.raw()))),
    );
    if unpinned.is_empty() {
        let solution = Members::from_table(pinned);
        return check(types, scratch, schema, &pool, solution).map(|()| solution);
    }
    let mut search = Search {
        types,
        scratch,
        schema,
        pool: &pool,
        pinned: &pinned,
        unpinned: &unpinned,
        forks: &[],
        first: None,
    };
    search.solve()
}

/// Pass A's choice search over one asked application with unpinned parameters: what each asked
/// member contributes to them, one offered overload per keyworded member, tried in turn.
struct Search<'a, 'run, 's, H> {
    types: &'a TypeChain<'run, H>,
    scratch: BumpAllocator<'s>,
    schema: SigSchema<'run>,
    pool: &'a Offered<'run, 's>,
    pinned: &'a [(TypeSymbol, Linked<'run>)],
    unpinned: &'a [(TypeSymbol, Linked<'run>)],
    /// Each asked manifest member the offered applications bind apart, read open, beside its name:
    /// a choice, as a keyworded member's overloads are.
    forks: &'s [(Linked<'run>, TypeSymbol)],
    /// The failure the first leaf gave, which is the one reported when no leaf passes.
    first: Option<FitsFailure<'run, 's>>,
}

impl<'run, 's, H: Habitat<'run>> Search<'_, 'run, 's, H> {
    fn solve(&mut self) -> Result<Members<'s, TypeSymbol, Linked<'run>>, FitsFailure<'run, 's>> {
        let (types, scratch) = (self.types, self.scratch);
        let mut bounds = BumpVec::with_capacity_in(self.unpinned.len(), scratch);
        bounds.extend(
            self.unpinned
                .iter()
                .map(|(_, parameter)| parameter_bound(parameter)),
        );
        let mut collector = Collector::heads(scratch, &bounds, self.pool.declared);
        // Manifest members bound once and value slots involve no choice, so they contribute first.
        let mut forks = BumpVec::new_in(scratch);
        for (name, declared) in self.schema.manifest_members.iter().copied() {
            let mut bindings = self.pool.manifests(name);
            let Some(got) = bindings.next() else {
                return Err(FitsFailure::MissingTypeMember { name });
            };
            let asked = self.read_open(types.enter(declared.raw()));
            if bindings.next().is_some() {
                forks.push((asked, name));
                continue;
            }
            contribute(
                types,
                scratch,
                &mut collector,
                &[(asked, got, Variance::Co)],
            );
            contribute(
                types,
                scratch,
                &mut collector,
                &[(asked, got, Variance::Contra)],
            );
        }
        for (name, declared) in self.schema.value_slots.iter().copied() {
            let Some(&[got, ..]) = self.pool.value(name) else {
                return Err(FitsFailure::MissingValueSlot { name });
            };
            if !got.view().binds_quantifiers() {
                let asked = self.read_open(types.enter(declared.raw()));
                contribute(
                    types,
                    scratch,
                    &mut collector,
                    &[(asked, got, Variance::Co)],
                );
            }
        }
        self.forks = forks.leak();
        match self.choose(&mut collector, 0) {
            Some(solution) => Ok(solution),
            None => Err(self.first.expect("the search reaches a leaf")),
        }
    }

    /// `declared`, a member type of the asked schema, read for pass A: a scheme's own group opened
    /// to stand-ins first, then each pin, and each unpinned parameter as the collector's variable.
    fn read_open(&self, declared: Linked<'run>) -> Linked<'run> {
        let opened = open_to_stand_ins(self.types, self.scratch, declared);
        self.read_quantified(opened)
    }

    /// `kt` with each pin, and each unpinned parameter as its `Quantified` in the collector.
    fn read_quantified(&self, kt: Linked<'run>) -> Linked<'run> {
        let mut bindings =
            BumpVec::with_capacity_in(self.pinned.len() + self.unpinned.len(), self.scratch);
        bindings.extend_from_slice(self.pinned);
        bindings.extend(
            self.unpinned
                .iter()
                .enumerate()
                .map(|(j, (name, parameter))| {
                    (
                        *name,
                        self.types.quantified_node(j, parameter_bound(parameter)),
                    )
                }),
        );
        substitute_parameters(self.types, self.scratch, kt, Members::from_table(bindings))
    }

    /// The search from choice `index` on: each fork's bindings in turn, then each asked keyworded
    /// member's candidates that contribute, then — where none did, or the key holds an offered
    /// overload with a group of its own — nothing. `Some` with the first solution pass C accepts.
    fn choose(
        &mut self,
        collector: &mut Collector<'s, 'run, Linked<'run>>,
        index: usize,
    ) -> Option<Members<'s, TypeSymbol, Linked<'run>>> {
        let (types, scratch, pool) = (self.types, self.scratch, self.pool);
        if let Some(&(asked, name)) = self.forks.get(index) {
            for got in pool.manifests(name) {
                let mark = collector.mark();
                contribute(types, scratch, collector, &[(asked, got, Variance::Co)]);
                contribute(types, scratch, collector, &[(asked, got, Variance::Contra)]);
                if let Some(solution) = self.choose(collector, index + 1) {
                    return Some(solution);
                }
                collector.rollback(mark);
            }
            return None;
        }
        let Some(declared) = self
            .schema
            .keyworded
            .get(index - self.forks.len())
            .map(|declared| types.enter(declared.raw()))
        else {
            return self.leaf(collector);
        };
        let opened = open_to_stand_ins(types, scratch, declared);
        let mut contributed = false;
        let mut quantified_at_key = false;
        for candidate in self.pool.keyworded.iter().copied() {
            if !keys_equal(declared, candidate)
                || shape_classes(declared) != shape_classes(candidate)
            {
                continue;
            }
            if Shape::of(candidate).is_some_and(|candidate| !candidate.quantifiers.is_empty()) {
                quantified_at_key = true;
                continue;
            }
            let mut pairs = BumpVec::new_in(scratch);
            let slots = |kt| slots_of::<Linked<'run>>(shape_elements(kt));
            for (asked, got) in slots(opened).zip(slots(candidate)) {
                pairs.push((self.read_quantified(asked), got, Variance::Contra));
            }
            let (Some(asked), Some(got)) = (
                Shape::of(opened).map(|shape| shape.ret),
                Shape::of(candidate).map(|shape| shape.ret),
            ) else {
                continue;
            };
            pairs.push((self.read_quantified(asked), got, Variance::Co));
            let mark = collector.mark();
            if !contribute(types, scratch, collector, &pairs) {
                continue;
            }
            contributed = true;
            if let Some(solution) = self.choose(collector, index + 1) {
                return Some(solution);
            }
            collector.rollback(mark);
        }
        if !contributed || quantified_at_key {
            return self.choose(collector, index + 1);
        }
        None
    }

    /// Past the last keyworded member: solve, then pass C.
    fn leaf(
        &mut self,
        collector: &Collector<'s, 'run, Linked<'run>>,
    ) -> Option<Members<'s, TypeSymbol, Linked<'run>>> {
        let (types, scratch) = (self.types, self.scratch);
        let outcome = match collector.solve(types) {
            Err(failure) => {
                let index = match failure {
                    UnifyFailure::Disagree { index, .. } => index,
                    UnifyFailure::Mismatch => 0,
                };
                Err(FitsFailure::Unsolved {
                    parameter: self.unpinned[index].0,
                })
            }
            Ok(least) => {
                let mut table =
                    BumpVec::with_capacity_in(self.pinned.len() + self.unpinned.len(), scratch);
                table.extend_from_slice(self.pinned);
                table.extend(
                    self.unpinned
                        .iter()
                        .zip(least.iter())
                        .map(|((name, _), solved)| (*name, *solved)),
                );
                let solution = Members::from_table(table);
                check(types, scratch, self.schema, self.pool, solution).map(|()| solution)
            }
        };
        match outcome {
            Ok(solution) => Some(solution),
            Err(failure) => {
                self.first.get_or_insert(failure);
                None
            }
        }
    }
}

/// Admit each `(asked, offered, variance)` pair into `collector`, all or nothing: `false`, with
/// nothing contributed, where any pair does not admit.
fn contribute<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    collector: &mut Collector<'_, 'run, Linked<'run>>,
    pairs: &[(Linked<'run>, Linked<'run>, Variance)],
) -> bool {
    let mark = collector.mark();
    for (asked, offered, variance) in pairs.iter().copied() {
        if admits(types, scratch, asked, offered, variance, collector).is_err() {
            collector.rollback(mark);
            return false;
        }
    }
    true
}

/// `kt` with its own group, where it is a scheme, opened to the class walks' stand-ins: a rigid
/// lexical variable per variable, named and bounded as declared, each bound entered once. A scheme
/// opens to its body.
fn open_to_stand_ins<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    kt: Linked<'run>,
) -> Linked<'run> {
    let group = kt.split().0;
    if group.names.is_empty() {
        return kt;
    }
    let mut stand_ins = BumpVec::with_capacity_in(group.names.len(), scratch);
    stand_ins.extend(group.names.iter().zip(group.bounds).map(|(name, bound)| {
        types.lexical_node(
            scratch,
            STAND_IN_LEVEL,
            *name,
            types.never(),
            types.enter(bound.raw()),
        )
    }));
    instantiate_quantified(types, scratch, kt, &stand_ins)
}

/// Pass C: each asked member of `schema`, read under `solution`, against the pooled offer.
fn check<'run, 's>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    schema: SigSchema<'run>,
    pool: &Offered<'run, 's>,
    solution: Members<'_, TypeSymbol, Linked<'run>>,
) -> Result<(), FitsFailure<'run, 's>> {
    let read = |declared: Linked<'run>| substitute_parameters(types, scratch, declared, solution);

    for (name, fixed) in schema.manifest_members.iter().copied() {
        let expected = read(types.enter(fixed.raw()));
        let Some(got) = pool.manifests(name).next() else {
            return Err(FitsFailure::MissingTypeMember { name });
        };
        if pool.manifests(name).all(|got| got != expected) {
            return Err(FitsFailure::ManifestMismatch {
                name,
                got: Parametric::read(got),
                expected: Parametric::read(expected),
            });
        }
    }

    for (name, declared) in schema.value_slots.iter().copied() {
        let Some(offers @ &[got, ..]) = pool.value(name) else {
            return Err(FitsFailure::MissingValueSlot { name });
        };
        let expected = read(types.enter(declared.raw()));
        if !(offers.iter()).any(|offer| satisfied_by(types, scratch, expected, offer)) {
            return Err(FitsFailure::ValueSlotMismatch {
                name,
                got: got.declared(),
                expected: expected.declared(),
            });
        }
    }

    // Keyworded members: each needs some offered overload at its key that satisfies it. A tie
    // among several is an ambiguity where a call meets it, not here.
    for head in schema.keyworded.iter().copied() {
        let declared = types.enter(head.raw());
        let ranking = shape_classes(declared);
        if let Some(got) = pool.keyworded.iter().copied().find(|candidate| {
            keys_equal(declared, candidate) && shape_classes(candidate) != ranking
        }) {
            return Err(FitsFailure::RankingMismatch {
                head,
                got: got.declared(),
            });
        }
        let mut candidates = BumpVec::with_capacity_in(pool.keyworded.len(), scratch);
        candidates.extend(
            pool.keyworded
                .iter()
                .copied()
                .filter(|candidate| keys_equal(declared, candidate)),
        );
        let expected = read(declared);
        if candidates
            .iter()
            .any(|candidate| satisfied_by(types, scratch, expected, candidate))
        {
            continue;
        }
        let Some(first) = candidates.first().copied() else {
            return Err(FitsFailure::MissingKeyworded { head });
        };
        if let Some((parameter, got)) = quantified_position_failure(types, scratch, expected, first)
        {
            // A slot holds no scheme.
            return Err(FitsFailure::QuantifiedMismatch {
                head,
                parameter,
                got: Parametric::read(got),
            });
        }
        return Err(FitsFailure::KeywordedMismatch {
            head,
            got: scratch
                .alloc_slice_fill_iter(candidates.iter().map(|candidate| candidate.declared())),
        });
    }

    // Operator members: each asked record needs an offered record whose member set **includes** it
    // — width, as for every other channel — under an **equal** mode. A run folded right and the
    // same run folded left compute different things, so a mode is matched exactly. Any covering
    // record will do, so a meet fits wherever one of its applications does.
    for declared in schema.operators.iter().copied() {
        let mut covering = (pool.operators.iter())
            .filter(|record| declared.members.iter().all(|m| record.members.contains(m)));
        let Some(first) = covering.next() else {
            return Err(FitsFailure::MissingOperatorGroup {
                members: declared.members,
            });
        };
        if first.mode != declared.mode && covering.all(|record| record.mode != declared.mode) {
            return Err(FitsFailure::OperatorModeMismatch {
                members: declared.members,
                expected: declared.mode,
                got: first.mode,
            });
        }
    }
    Ok(())
}

/// The schema of `signature`, a [`TypeNode::Signature`].
fn schema_of(signature: Linked<'_>) -> SigSchema<'_> {
    match signature.view() {
        TypeNode::Signature { schema, .. } => schema,
        _ => unreachable!("an application applies a signature"),
    }
}

/// Why `candidate` failed the asked member `declared`, when the reason is a **quantified**
/// position: the first slot whose declared type reads a quantifier and whose candidate slot is not
/// at least as general, as the parameter's name and the type the candidate fixes it to.
fn quantified_position_failure<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    declared: Linked<'run>,
    candidate: Linked<'run>,
) -> Option<(TypeSymbol, Linked<'run>)> {
    let (Some(declared), Some(candidate)) = (Shape::of(declared), Shape::of(candidate)) else {
        return None;
    };
    let quantifiers = declared.quantifiers;
    if quantifiers.is_empty() {
        return None;
    }
    let mut candidate_slots = candidate.slots();
    for declared_slot in declared.slots() {
        let candidate_slot = candidate_slots.next()?;
        // Contravariance: a candidate position fills a declared one by being equal or more general.
        if fits(types, scratch, declared_slot, candidate_slot) {
            continue;
        }
        let named = (0..quantifiers.len())
            .find(|i| types.references_quantifier(scratch, declared_slot, *i))?;
        return Some((quantifiers[named], candidate_slot));
    }
    None
}
