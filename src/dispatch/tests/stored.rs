//! The **stored-question laws**: a rule the walk decides at a site, laid whole in its unit's
//! record ([`SiteQuestion`]), decides as the walk did at the load, and as a fresh load with a
//! binding declared does under it; and its asks are **monotone**, each only narrowing as more of
//! the binding is written in.
//!
//! Every rule the walk lays is compared with the fresh load in
//! [`a_stored_question_decides_as_a_fresh_load_with_its_binding_declared`]: the load's question
//! decided with the binding's content written into each ask ([`ask`]), its taken arm's payload
//! applied ([`apply`]), and rendered by `SUBJECT`'s structure, which the restart shares, beside
//! what the restart's walk fixed at the same site. A question deciding a refusal words its
//! template with the binding written in ([`Applying`]); a restart refusing in a converted rule's
//! words refuses as one such does, unless a question the law does not compare may refuse first.
//! A traced quote's code is typed once, over a name for its result: its return check is decided
//! with the type its `EVAL` declares written in for that name ([`refused_results`]), and a restart
//! refuses an `EVAL`'s result exactly where it does.
//!
//! A body's class (porous or sealed) and its mint counts are no stored question: they stay load
//! facts (decision D9 of the binding-graph build), which only the base's folds read, so the load's
//! conservative class stands under every binding. The laws check only that a body
//! sealed at the load stays sealed.

use std::collections::HashMap;

use proptest::prelude::*;

use crate::memory::Bump;
use crate::parse::ExpressionPart;
use crate::program::{CellSubstrate, LoadError};
use crate::scope::{
    Answer, Asked, AskedBy, Asks, BodyShape, CandidateRoute, CloseLaying, Closed, Closer,
    Contribution, DerivedId, Fixed, InstanceRead, Laying, MatchArm, Members, NameAddress, Passing,
    Payload, Point, Question, Run, Segment, Selectable, Selection, ShapeError, SiteAnswer, SiteAsk,
    SiteQuestion, SiteRule, Slot, Spellings, StaticInstance, Target, Terms, decide, each_part,
    free_variables, rigid_answer,
};
use crate::symbols::SymbolInterner;
use crate::type_lattice::{
    DeclaredType, KKind, KType, Parametric, Variable, Verdict, display_name,
};
use crate::values::tests::reading;
use crate::values::{BuildBudget, Chain, Retype};

use super::super::graph::{Content, Named, Naming, apply, ask};
use super::generate::{Bound, Desc, ModuleAt, Resumable, Statement, inhabited, resumable};
use super::under::laws::{canonical, levels, narrowed, unlocated};
use super::under::{Door, opened, subject};
use super::{Koan, output};
use crate::build::lay::NameVariable;

/// What a decided line wording a refusal starts with.
const REFUSES: &str = "refuses ";

/// The decided line standing for a question the law does not compare, which may refuse.
const UNSEEN: &str = "unseen";

/// What a decided line marking a site whose question decides all the restart fixes there starts
/// with, then the restart's line's start: a member retype's, whose undecided outcome is that no
/// retype is recorded, a view's settlement, a decided hold's settlement and re-stamp, and which
/// arms of a `MATCH` run.
const WHOLE: &str = "whole ";

/// What the refusal of an `EVAL` whose code never satisfies its declared result starts with.
const RESULT: &str = "this `EVAL`'s code returns ";

/// Words only the refusals a converted rule lays a template for use: until every rule is
/// converted, a restart may refuse first at a site no stored question decides.
const TEMPLATED: &[&str] = &[
    "has no instance under",
    "no overload of `",
    "ambiguous call of `",
    "has no field ",
    "has no member ",
    "nothing fixes ",
    "which can never satisfy the parameters ",
    " can never be read by ",
    " takes operands the builtin ",
    "`..` spreads a list, and this value is ",
    "`$..` splices a list of code, and this value is ",
    ", which can never be code for `EVAL` to run",
    RESULT,
    " is no module to ascribe",
    " is no signature",
    ", which can never satisfy its ascription ",
    ", which can never satisfy its annotation ",
    ", which can never be code: write the body as a quote",
    " guards two arms; first at ",
    ", which can never satisfy its declared return ",
    "no arm of `MATCH",
    "ambiguous `MATCH`: ",
];

/// Each ask answered by its door's rigid answer at the load.
struct Rigid<'q>(&'q [SiteAsk<'q>]);

impl Asks for Rigid<'_> {
    fn ask(&mut self, index: u16) -> Option<Answer> {
        self.0[usize::from(index)].posed.rigid
    }
}

/// Each ask answered with a binding's content written in, by the binding graph's fact domain.
struct Written<'q, 'n, 'x, 'tier, 'pair, 'reg, 'door> {
    types: &'x Chain<'tier, 'pair, 'reg, 'door>,
    scratch: &'x Bump,
    naming: Naming<'n>,
    asks: &'q [SiteAsk<'q>],
    names: &'q [Named<'q>],
}

impl Asks for Written<'_, '_, '_, '_, '_, '_, '_> {
    fn ask(&mut self, index: u16) -> Option<Answer> {
        let question = &self.asks[usize::from(index)].posed.question;
        ask(
            self.types,
            self.scratch,
            self.naming,
            None,
            question,
            self.names,
        )
    }
}

/// Each type with a binding's content written in, by the binding graph's fact domain: a refusal
/// template worded under the binding.
struct Applying<'q, 'n, 'x, 'tier, 'pair, 'reg, 'door> {
    types: &'x Chain<'tier, 'pair, 'reg, 'door>,
    scratch: &'x Bump,
    naming: Naming<'n>,
    names: &'q [Named<'q>],
}

impl Closer for Applying<'_, '_, '_, '_, '_, '_, '_> {
    fn close(&mut self, ty: DeclaredType<Parametric>) -> Closed {
        match apply(self.types, self.scratch, self.naming, ty, self.names) {
            Some(applied) if applied != ty => Closed::Partial(applied),
            _ => Closed::Same,
        }
    }

    fn concrete(&self, ty: Parametric) -> Option<KType> {
        self.types.concrete(ty)
    }

    fn rebuilt(
        &mut self,
        scheme: crate::type_lattice::Scheme,
        rebounds: crate::scope::Rebounds<'_>,
    ) -> Option<DeclaredType<KType>> {
        let (types, scratch) = (self.types, self.scratch);
        crate::scope::rebuilt_closed(types, scratch, scheme, rebounds, &mut |ty| self.close(ty))
    }
}

impl<'x> Laying<'x> for Applying<'_, '_, 'x, '_, '_, '_, '_> {
    type Lay = &'x Bump;

    fn lay(&self) -> &'x Bump {
        self.scratch
    }
}

/// What [`stored`] hands each question to: the unit laying it, rendered, the question, and the
/// route the walk recorded at its site.
type EachStored<'e> = dyn FnMut(&str, &SiteQuestion<'_>, Option<&[CandidateRoute]>) + 'e;

/// Each stored question `source`'s load lays, handed to `each`.
fn stored(source: &str, each: &mut EachStored<'_>) {
    let Ok(mut substrate) =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
    else {
        return;
    };
    substrate.with(|running| {
        let (facts, shapes) = (running.program().facts(), running.program().shapes());
        let bump = Bump::new();
        let types = reading(running.program().tiers(), &bump);
        let units =
            (facts.own_units()).map(|(unit, (own, _))| (format!("{unit:?}"), own.questions));
        let closings = (facts.own_closings())
            .map(|(body, (closing, _))| (format!("closing {body:?}"), closing.questions));
        for (record, questions) in units.chain(closings) {
            for question in questions.iter() {
                let scratch = Bump::new();
                let route = facts.route(
                    &types,
                    &scratch,
                    shapes.shape_at(question.segment),
                    question.site,
                );
                each(&record, question, route.map(|route| route.per));
            }
        }
    });
}

/// Each ask of each stored question of `source`'s load whose laid rigid answer is not its
/// question's rigid answer, beside how many asks the law compared: a site passes its door's answer
/// in place of asking again, and a door's answer is its question's rigid answer.
fn rigid_drift(source: &str) -> (Vec<String>, usize) {
    let Ok(mut substrate) =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
    else {
        return (Vec::new(), 0);
    };
    substrate.with(|running| {
        let load = running.program().facts();
        let bump = Bump::new();
        let types = reading(running.program().tiers(), &bump);
        let terms = |id| load.derived_name(id).map(|name| name.term);
        let (mut drift, mut compared) = (Vec::new(), 0);
        for question in load.own_questions() {
            for (index, ask) in question.asks.iter().enumerate() {
                let scratch = Bump::new();
                let rigid = rigid_answer(&types, &scratch, &Terms(&terms), &ask.posed.question);
                compared += 1;
                // The walk knows the bounds of the names it reads, which this reader does not, so it
                // may lay an answer where this one has none.
                if rigid.is_some() && rigid != ask.posed.rigid {
                    drift.push(format!(
                        "{:?} at {:?} ask {index}: laid {:?}, rigid {rigid:?}",
                        question.rule(),
                        question.site,
                        ask.posed.rigid
                    ));
                }
            }
        }
        (drift, compared)
    })
}

/// Each site of `SUBJECT`'s body and the bodies nested in it that the restart under `bound`
/// shares, keyed as the laws' renderers key a use: by the path of nested bodies, the
/// statement's index among those the restart keeps, and the use's index in the statement.
fn site_keys(
    shape: &BodyShape<'_>,
    symbols: &SymbolInterner,
    bound: &[String],
    path: &str,
    keys: &mut HashMap<(Segment, crate::scope::Site), String>,
) {
    // A statement binding a bound name is the restart's own: what it holds is no shared site.
    let skipped: Vec<usize> = (0..shape.slots())
        .map(|at| crate::scope::Slot(at as u32))
        .filter(|at| {
            let spelled = symbols.display(shape.slot_name(*at).symbol()).to_string();
            path.is_empty() && bound.contains(&spelled)
        })
        .filter_map(|at| shape.position_of(at).statement_index())
        .collect();
    let statements =
        (shape.body().iter().enumerate()).filter(|(index, _)| !skipped.contains(index));
    for (written, (_, statement)) in statements.enumerate() {
        let (mut uses, mut parts) = (vec![shape.site_of_node(statement)], Vec::new());
        each_part(statement, |part| {
            if let ExpressionPart::Expression(node) = part {
                uses.extend(shape.sites().find_node(node));
            }
            parts.extend(shape.sites().find(part));
        });
        for (at, site) in uses.into_iter().enumerate() {
            keys.insert(
                (shape.segment(), site),
                format!("{path} #{written} use {at}"),
            );
        }
        // A part no use sits at, such as a call by name's argument, keyed by its order.
        for (at, site) in parts.into_iter().enumerate() {
            (keys.entry((shape.segment(), site)))
                .or_insert_with(|| format!("{path} #{written} part {at}"));
        }
    }
    let within = |site| skipped.contains(&shape.sites().statement_of(site));
    let nested = (shape.nested_shapes().iter()).filter(|(site, _)| !within(*site));
    for (index, (_, nested)) in nested.enumerate() {
        site_keys(nested, symbols, bound, &format!("{path}/{index}"), keys);
    }
}

/// The arms an arms question keeps, a bit each, beside those that always admit: as the walk
/// records them, each by its order beside its verdict.
fn kept_arms(kept: Members<MatchArm>, always: Members<MatchArm>) -> Vec<(u16, Verdict)> {
    (kept.iter())
        .map(|at| match always.contains(at) {
            true => (at.index(), Verdict::Always),
            false => (at.index(), Verdict::Maybe),
        })
        .collect()
}

/// The names a binding binds, as the laws leave them out of a render.
fn bound_names(bound: &Bound) -> Vec<String> {
    let mut names: Vec<String> = (bound.entries().iter())
        .map(|(name, _)| name.to_string())
        .collect();
    if bound.held.is_some() {
        names.push("hb".to_string());
    }
    names
}

/// A contribution as a line renders it: by its type's name, `None` for the carried type.
fn contribution(
    types: &Chain<'_, '_, '_, '_>,
    symbols: &SymbolInterner,
    typed: Contribution<'_>,
) -> Option<String> {
    let named = |ty: DeclaredType<Parametric>| display_name(ty, types, symbols).to_string();
    match typed {
        Contribution::Unsolving | Contribution::Unread | Contribution::Carried => None,
        Contribution::Closed(closed) => Some(named(Parametric::from(closed).into())),
        Contribution::Rigid { value, .. } => Some(named(value.upper.into())),
    }
}

/// An instance as a line renders it: by its type's name where that is closed, else `open`.
fn made(
    types: &Chain<'_, '_, '_, '_>,
    symbols: &SymbolInterner,
    ktype: Option<Parametric>,
) -> String {
    match ktype.filter(|ktype| types.concrete(*ktype).is_some()) {
        Some(ktype) => display_name(ktype, types, symbols).to_string(),
        None => "open".to_string(),
    }
}

/// Whether `question` reads a name the binding graph cannot write a binding's content into yet: a
/// path class's variable, or the type a module binder carries, directly or through a derived name's
/// term, whose module the graph's class door does not read (ruling R6 lays it with the frames).
fn reads_a_module(
    types: &Chain<'_, '_, '_, '_>,
    scratch: &Bump,
    load: &crate::scope::LoadFacts<'_>,
    question: &SiteQuestion<'_>,
) -> bool {
    let mut seen = Vec::new();
    let mut pending = Vec::new();
    for ask in question.asks {
        ask.posed.question.each_type(&mut |ty| pending.push(ty));
    }
    while let Some(ty) = pending.pop() {
        for variable in free_variables(types, scratch, ty).iter() {
            match variable {
                Variable::Path { .. } => return true,
                Variable::Derived { term, .. } if !seen.contains(term) => {
                    seen.push(*term);
                    let Some(name) = load.derived_name(*term) else {
                        continue;
                    };
                    if name.term.carries_a_module() {
                        return true;
                    }
                    name.term.each_type(&mut |ty| pending.push(ty));
                }
                _ => {}
            }
        }
    }
    false
}

/// Each type `bound` gives, named by its level as a stored question reads it.
fn named(door: &Door<'_, '_>, bound: &Bound) -> Vec<Named<'static>> {
    named_at(&levels(door, bound))
}

/// Each type `levels` gives a level, named by it as a stored question reads it.
fn named_at(levels: &[(usize, KType)]) -> Vec<Named<'static>> {
    (levels.iter())
        .map(|(level, ty)| Named {
            variable: Some(NameVariable::Level(*level)),
            address: NameAddress::Answered(DerivedId([*level as u64 + 1, 0])),
            lower: KType::NEVER,
            upper: KType::ANY,
            content: Some(Content::Type(Parametric::from(*ty).into())),
        })
        .collect()
}

/// What the stored-question law answers `question` with `levels`' types written in: `None` for a
/// question no law compares: one reading a module's content.
pub(super) fn decided_at(
    door: &Door<'_, '_>,
    levels: &[(usize, KType)],
    question: &SiteQuestion<'_>,
) -> Option<SiteAnswer> {
    let (types, load) = (door.types, door.load());
    let scratch = Bump::new();
    if reads_a_module(types, &scratch, load, question) {
        return None;
    }
    let named = named_at(levels);
    let names = |id| load.derived_name(id);
    let naming = Naming {
        names: &names,
        spellings: Spellings::new(door.symbols()),
        laid: &|_| {},
    };
    let mut asks = Written {
        types,
        scratch: &scratch,
        naming,
        asks: question.asks,
        names: &named,
    };
    Some(decide(question, &mut asks))
}

/// What the stored-question law answers each of the load's own questions under `bound`, in their
/// order: decided with the binding's content written into each ask. `None` for a question no law
/// compares: one reading a module's content.
pub(super) fn written(door: &Door<'_, '_>, bound: &Bound) -> Vec<Option<SiteAnswer>> {
    let (types, load) = (door.types, door.load());
    let scratch = Bump::new();
    let named = named(door, bound);
    let names = |id| load.derived_name(id);
    let naming = Naming {
        names: &names,
        spellings: Spellings::new(door.symbols()),
        laid: &|_| {},
    };
    (load.own_questions())
        .map(|question| {
            let unread = reads_a_module(types, &scratch, load, question);
            (!unread).then(|| {
                let mut asks = Written {
                    types,
                    scratch: &scratch,
                    naming,
                    asks: question.asks,
                    names: &named,
                };
                decide(question, &mut asks)
            })
        })
        .collect()
}

/// Each ask of each of the load's own questions, in their order, answered with `bound`'s content
/// written in: none for a question no law compares, or of a body outside `SUBJECT`, whose names
/// the binding does not bind.
fn asked(door: &Door<'_, '_>, bound: &Bound) -> Vec<Vec<Option<Answer>>> {
    let (types, load) = (door.types, door.load());
    let mut keys = HashMap::new();
    site_keys(subject(door.root()), door.symbols(), &[], "", &mut keys);
    let scratch = Bump::new();
    let named = named(door, bound);
    let names = |id| load.derived_name(id);
    let naming = Naming {
        names: &names,
        spellings: Spellings::new(door.symbols()),
        laid: &|_| {},
    };
    (load.own_questions())
        .map(|question| {
            if !keys.contains_key(&(question.segment, question.site))
                || reads_a_module(types, &scratch, load, question)
            {
                return Vec::new();
            }
            let mut asks = Written {
                types,
                scratch: &scratch,
                naming,
                asks: question.asks,
                names: &named,
            };
            (0..question.asks.len() as u16)
                .map(|index| asks.ask(index))
                .collect()
        })
        .collect()
}

/// The chain of bindings `bound`'s type names widen through, in the order `seed` draws: nothing
/// bound, then one more at each step, to all of them. Its modules stay bound throughout.
fn widening(bound: &Bound, seed: u64) -> Vec<Bound> {
    let mut order: Vec<usize> = (0..3).collect();
    let mut state = seed;
    for at in (1..order.len()).rev() {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        order.swap(at, (state >> 33) as usize % (at + 1));
    }
    let mut step = Bound {
        elt: None,
        key: None,
        item: None,
        ..bound.clone()
    };
    let mut chain = vec![step.clone()];
    for at in order {
        match at {
            0 => step.elt = bound.elt.clone(),
            1 => step.key = bound.key.clone(),
            _ => step.item = bound.item.clone(),
        }
        chain.push(step.clone());
    }
    chain
}

/// Whether `ask` reads a lexical variable at one of `levels`, directly or through a derived name's
/// term.
fn reads_levels(door: &Door<'_, '_>, scratch: &Bump, ask: &Question<'_>, levels: &[usize]) -> bool {
    let (types, load) = (door.types, door.load());
    let (mut seen, mut pending) = (Vec::new(), Vec::new());
    ask.each_type(&mut |ty| pending.push(ty));
    while let Some(ty) = pending.pop() {
        for variable in free_variables(types, scratch, ty).iter() {
            match variable {
                Variable::Lexical { level, .. } if levels.contains(level) => return true,
                Variable::Derived { term, .. } if !seen.contains(term) => {
                    seen.push(*term);
                    if let Some(name) = load.derived_name(*term) {
                        name.term.each_type(&mut |ty| pending.push(ty));
                    }
                }
                _ => {}
            }
        }
    }
    false
}

/// Whether the ask answer `narrow` is `wide` or narrower: no answer is the widest, a *maybe*
/// verdict or a run that *may* happen narrows to any verdict or run, and a type some value *may*
/// satisfy narrows to one none ever does; any other answer narrows to itself alone.
fn answer_narrows(wide: Option<Answer>, narrow: Option<Answer>) -> bool {
    match (wide, narrow) {
        _ if wide == narrow => true,
        (None, _) => true,
        (Some(Answer::Verdict(Verdict::Maybe)), Some(Answer::Verdict(_))) => true,
        (Some(Answer::Run(Run::May)), Some(Answer::Run(_))) => true,
        (Some(Answer::Satisfiable), Some(Answer::Never)) => true,
        _ => false,
    }
}

/// The lines each converted stored question of the load gives under `bound`: decided with its
/// content written into each ask, and its taken arm's payload applied.
fn decided_lines(door: &Door<'_, '_>, bound: &Bound) -> Vec<String> {
    let (types, symbols) = (door.types, door.symbols());
    let load = door.load();
    let mut keys = HashMap::new();
    site_keys(
        subject(door.root()),
        symbols,
        &bound_names(bound),
        "",
        &mut keys,
    );
    let scratch = Bump::new();
    let named = named(door, bound);
    let names = |id| load.derived_name(id);
    let naming = Naming {
        names: &names,
        spellings: Spellings::new(symbols),
        laid: &|_| {},
    };
    let written = |question: &SiteQuestion<'_>| {
        let mut asks = Written {
            types,
            scratch: &scratch,
            naming,
            asks: question.asks,
            names: &named,
        };
        decide(question, &mut asks)
    };
    let mut lines = Vec::new();
    refused_results(door, bound, &keys, &mut lines);
    // A use the binding refuses contributes nothing: in a quote's code, the refusal is no load's.
    let refused: Vec<_> = (load.own_questions())
        .filter(|question| question.rule() == SiteRule::Selection)
        .filter(|question| matches!(written(question), SiteAnswer::Refused(_)))
        .map(|question| (question.segment, question.site))
        .collect();
    for question in load.own_questions() {
        let Some(key) = keys.get(&(question.segment, question.site)) else {
            continue;
        };
        // A question over a module's content is not compared, so it may refuse unseen.
        if reads_a_module(types, &scratch, load, question) {
            lines.push(UNSEEN.to_string());
            continue;
        }
        let mut asks = Written {
            types,
            scratch: &scratch,
            naming,
            asks: question.asks,
            names: &named,
        };
        let decided = decide(question, &mut asks);
        // A refusal, worded from its template with the binding written in. One in a quote's
        // code refuses no load: the `EVAL` running the code reports it.
        if let SiteAnswer::Refused(at) = decided
            && !load.shapes().in_code(question.segment)
            && let Payload::Refusal(template) = question.arms[usize::from(at)]
        {
            let mut applying = Applying {
                types,
                scratch: &scratch,
                naming,
                names: &named,
            };
            let worded = template.closed_laying(&mut applying);
            let worded = worded.display(symbols, types).to_string();
            lines.push(format!("{REFUSES}{}", unlocated(&worded)));
        }
        match (question.rule(), decided.arm()) {
            (SiteRule::Contribution | SiteRule::ByName, Some(arm)) => {
                // A call that never runs contributes nothing.
                let Payload::Contributions(laid) = question.arms[usize::from(arm)] else {
                    continue;
                };
                if refused.contains(&(question.segment, question.site)) {
                    continue;
                }
                for (position, typed) in laid.iter().enumerate() {
                    // A contribution over names reads as a fresh load's under the binding: its
                    // upper end, or the carried type where that is `Any` and the ends differ.
                    let applied = match *typed {
                        Contribution::Rigid { value, variables } => {
                            let end = |end: Parametric| match apply(
                                types,
                                &scratch,
                                naming,
                                end.into(),
                                &named,
                            ) {
                                Some(DeclaredType::Type(end)) => Some(end),
                                _ => None,
                            };
                            let (Some(lower), Some(upper)) = (end(value.lower), end(value.upper))
                            else {
                                continue;
                            };
                            match (types.concrete(lower), types.concrete(upper)) {
                                (_, Some(upper)) if upper != KType::ANY => {
                                    Contribution::Closed(upper)
                                }
                                (Some(lower), Some(upper)) if lower == upper => {
                                    Contribution::Closed(upper)
                                }
                                (Some(_), Some(_)) => Contribution::Carried,
                                _ => Contribution::Rigid {
                                    value: crate::type_lattice::Interval { lower, upper },
                                    variables,
                                },
                            }
                        }
                        typed => typed,
                    };
                    if let Some(line) = contribution(types, symbols, applied) {
                        lines.push(canonical(&format!("{key} contributes {position} {line}")));
                    }
                }
            }
            // An undecided contribution leaves the use's selection, or the solve, to the
            // call; a refusal fixes nothing.
            (SiteRule::Contribution | SiteRule::ByName, None) => {}
            (SiteRule::InstanceAtFunction, Some(arm)) => {
                let Payload::Instance(instance) = question.arms[usize::from(arm)] else {
                    panic!("an instance question's arm is its instance");
                };
                let ktype = match instance {
                    StaticInstance::Closed { ktype, .. } => Some(Parametric::from(ktype)),
                    StaticInstance::Rigid { ktype, .. } => {
                        match apply(types, &scratch, naming, ktype.into(), &named) {
                            Some(DeclaredType::Type(ty)) => Some(ty),
                            _ => None,
                        }
                    }
                };
                let made = made(types, symbols, ktype);
                lines.push(canonical(&format!("{key} instance {made}")));
            }
            // No instance lies under the wanted type: the binding refuses.
            (SiteRule::InstanceAtFunction, None) => {}
            (SiteRule::TailRoute, _) => {
                let crate::scope::SiteLayout::TailRoute(routing) = question.layout else {
                    panic!("a tail route's layout is its routing");
                };
                let kept = match decided {
                    SiteAnswer::Bool(kept) => Some(kept),
                    _ => None,
                };
                let per = [CandidateRoute {
                    kept,
                    hop: routing.hop,
                }];
                lines.push(format!("{key} routes {per:?}"));
            }
            // A view settles where its operand fits, else nothing; a refusal is worded above.
            (SiteRule::View, _) => {
                lines.push(format!("{WHOLE}{key} settled"));
                if decided == SiteAnswer::Bool(true) {
                    lines.push(format!("{key} settled"));
                }
            }
            // A hold settles where its value fits, else nothing; an exact module's hold is
            // undecided. A refusal is worded above.
            (SiteRule::Hold, _) => {
                if decided != SiteAnswer::Undecided {
                    lines.push(format!("{WHOLE}{key} settled"));
                }
                if decided == SiteAnswer::Bool(true) {
                    lines.push(format!("{key} settled"));
                }
            }
            // A member read or a hold re-stamps at its declared type, applied. An undecided
            // member read is read at its value, recording no retype; an undecided hold never
            // arrives, is refused, or holds an exact module, re-stamped at its own type.
            (SiteRule::MemberRetype | SiteRule::HoldRetype | SiteRule::ArmRestamp, arm) => {
                if question.rule() != SiteRule::HoldRetype || arm.is_some() {
                    lines.push(format!("{WHOLE}{key} retypes"));
                }
                let Some(arm) = arm else {
                    continue;
                };
                let Payload::Restamp(restamp) = question.arms[usize::from(arm)] else {
                    panic!("a member retype's arms are its restamps");
                };
                let applied = apply(types, &scratch, naming, restamp.at.into(), &named);
                if let Some(DeclaredType::Type(at)) = applied
                    && let Some(at) = types.concrete(at)
                {
                    let line = retype_line(types, symbols, restamp.how.at(at));
                    lines.push(canonical(&format!("{key} retypes {line}")));
                }
            }
            // An application's type is its rule's decided names; a refusal is worded above.
            (
                SiteRule::Application
                | SiteRule::Overlap
                | SiteRule::Splice
                | SiteRule::Eval
                | SiteRule::NeverCode
                | SiteRule::ReadRefusal
                | SiteRule::ReturnCheck
                | SiteRule::RepeatedGuard,
                _,
            ) => {}
            // Which arms run: the chosen one, else those kept; none where the scrutinee never
            // arrives. A refusal is worded above.
            (SiteRule::ArmsRun, _) => {
                lines.push(format!("{WHOLE}{key} arms"));
                match decided {
                    SiteAnswer::Arm(arm) => {
                        let crate::scope::SiteLayout::ArmsRun(layout) = question.layout else {
                            panic!("an arms question's layout is its arms'");
                        };
                        let chosen = layout
                            .match_arm_of(arm)
                            .expect("an arm chosen is a guard's");
                        lines.push(format!("{key} arms chosen {}", chosen.index()));
                    }
                    SiteAnswer::ArmsKept { kept, always, .. } => {
                        let kept = kept_arms(kept, always);
                        lines.push(format!("{key} arms kept {kept:?}"));
                    }
                    _ => {}
                }
            }
            (SiteRule::Selection, _) => {
                if let Some(narrowed) = selected(question, decided) {
                    lines.push(canonical(&format!("{key} narrows {narrowed}")));
                }
                if let Some(per) = routes(question, decided, &mut asks) {
                    lines.push(format!("{key} routes {per:?}"));
                }
                // The selected candidate's points: each exact one its upper end applied.
                let SiteAnswer::Arm(arm) = decided else {
                    continue;
                };
                let Payload::Candidate {
                    candidate: chosen,
                    passes,
                } = question.arms[usize::from(arm)]
                else {
                    continue;
                };
                // What its call passes: each closed term, applied.
                let shapes = load.shapes();
                for (slot, passing) in passes.iter().flat_map(|passes| {
                    let callee = shapes.shape_at(passes.callee);
                    (passes.slots.iter()).map(move |(slot, passing)| {
                        (spelled_target(symbols, callee, *slot), *passing)
                    })
                }) {
                    let term = match passing {
                        Passing::Fixed(fixed) => {
                            let owner = shapes.shape_at(shapes.owner(question.segment));
                            let line = fixed_line(types, symbols, owner, fixed);
                            lines.push(canonical(&format!("{key} passes {slot} {line}")));
                            continue;
                        }
                        Passing::Point(at) => (chosen.points)
                            .and_then(|points| points.get(usize::from(at)))
                            .filter(|point| asks.ask(point.exact) == Some(Answer::Bool(true)))
                            .map(|point| point.upper),
                        Passing::Type(ty) => Some(ty),
                        Passing::Module(tree) => {
                            if let Some(line) = module_line(types, symbols, *tree) {
                                lines.push(canonical(&format!("{key} passes {slot} {line}")));
                            }
                            continue;
                        }
                    };
                    let closed =
                        |ty: Parametric| match apply(types, &scratch, naming, ty.into(), &named) {
                            Some(DeclaredType::Type(ty)) => types.concrete(ty),
                            _ => None,
                        };
                    if let Some(closed) = term.and_then(closed) {
                        let line = fixed_line(
                            types,
                            symbols,
                            shapes.shape_at(shapes.owner(question.segment)),
                            Fixed::Type(closed),
                        );
                        lines.push(canonical(&format!("{key} passes {slot} {line}")));
                    }
                }
                let Some(points) = chosen.points else {
                    continue;
                };
                let spelled = |ty: Parametric| display_name(ty, types, symbols).to_string();
                let mut solved = Vec::new();
                for point in points {
                    let exact = asks.ask(point.exact) == Some(Answer::Bool(true));
                    let applied = exact
                        .then(|| apply(types, &scratch, naming, point.upper.into(), &named))
                        .flatten();
                    solved.push(match applied {
                        Some(DeclaredType::Type(ty)) if types.concrete(ty).is_some() => spelled(ty),
                        _ => "open".to_string(),
                    });
                }
                lines.push(canonical(&format!("{key} solves {solved:?}")));
            }
            (rule, _) => panic!("{rule:?} is converted but has no comparison"),
        }
    }
    lines
}

/// The refusal of each `EVAL` at a site of `keys` whose code's return check refuses it under
/// `bound`, worded, pushed to `lines`: the question the quote's one typing laid over the declared
/// result, decided with the type that `EVAL` passes written in beside the binding's. A restart
/// declaring the binding refuses the load so.
fn refused_results(
    door: &Door<'_, '_>,
    bound: &Bound,
    keys: &HashMap<(Segment, crate::scope::Site), String>,
    lines: &mut Vec<String>,
) {
    let (types, symbols, load) = (door.types, door.symbols(), door.load());
    let scratch = Bump::new();
    let levels = levels(door, bound);
    let names = |id| load.derived_name(id);
    let naming = Naming {
        names: &names,
        spellings: Spellings::new(symbols),
        laid: &|_| {},
    };
    let traced = (load.own_units())
        .flat_map(|(_, (unit, _))| unit.typed.iter())
        .flat_map(|(at, typed)| {
            typed
                .traced
                .iter()
                .map(move |(site, traced)| ((*at, *site), traced))
        })
        .filter(|(at, _)| keys.contains_key(at));
    for (_, traced) in traced {
        let code = load.shapes().shape_at(traced.callee);
        let Some((returned, _)) = code.returned() else {
            continue;
        };
        let [(_, Passing::Type(declared))] = traced.passes else {
            panic!("an `EVAL` passes its code the type it declares");
        };
        let (level, _) = (load.homes(code).iter())
            .find(|(_, target)| *target == Target::Capture(returned))
            .expect("a code shape homes its result's name");
        // A result the binding leaves open decides nothing.
        let named = named_at(&levels);
        let Some(DeclaredType::Type(declared)) =
            apply(types, &scratch, naming, (*declared).into(), &named)
        else {
            continue;
        };
        let Some(declared) = types.concrete(declared) else {
            continue;
        };
        let mut passed = levels.clone();
        passed.push((level.node_level(), declared));
        let named = named_at(&passed);
        for question in load.own_questions() {
            if question.segment != traced.callee || question.rule() != SiteRule::ReturnCheck {
                continue;
            }
            if reads_a_module(types, &scratch, load, question) {
                lines.push(UNSEEN.to_string());
                continue;
            }
            let mut asks = Written {
                types,
                scratch: &scratch,
                naming,
                asks: question.asks,
                names: &named,
            };
            if let SiteAnswer::Refused(at) = decide(question, &mut asks)
                && let Payload::Refusal(template) = question.arms[usize::from(at)]
            {
                let mut applying = Applying {
                    types,
                    scratch: &scratch,
                    naming,
                    names: &named,
                };
                let worded = template.closed_laying(&mut applying);
                let worded = worded.display(symbols, types).to_string();
                lines.push(format!("{REFUSES}{}", unlocated(&worded)));
            }
        }
    }
}

/// The narrowing a use's selection question gives on `decided`, as [`narrowed`] renders the
/// restart's: by each candidate's position on the use's list. `None` where the call decides.
fn selected(question: &SiteQuestion<'_>, decided: SiteAnswer) -> Option<String> {
    let crate::scope::SiteLayout::Selection(layout) = question.layout else {
        panic!("a selection question's layout is its selection's");
    };
    let position = |at: Asked| match question.arms[usize::from(at.index())] {
        Payload::Candidate { candidate, .. } if candidate.one => usize::from(candidate.position.0),
        _ => usize::MAX,
    };
    Some(match decided {
        SiteAnswer::Verdict(Verdict::Never) if layout.single => "selected 0".to_string(),
        SiteAnswer::Verdict(Verdict::Never) => "full".to_string(),
        SiteAnswer::Arm(arm) => format!("selected {}", position(layout.candidate_of(arm)?)),
        SiteAnswer::Kept {
            kept,
            always,
            ranked,
        } => {
            if kept.len() == usize::from(layout.listed) && always.is_empty() && !ranked {
                return Some("full".to_string());
            }
            (kept.iter()).fold("kept".to_string(), |text, at| {
                let verdict = match always.contains(at) {
                    true => Verdict::Always,
                    false => Verdict::Maybe,
                };
                format!("{text} {}:{verdict:?}", position(at))
            })
        }
        _ => return None,
    })
}

/// Where the use's selection, read as a call's type reads it ([`Selection::runs`]), answers at
/// the load what a candidate does, the walk's outcome `decided` agrees: the one it selects runs,
/// one it drops never does, one it keeps may run or is selected, and one left to the call may
/// run.
fn runs_drift(question: &SiteQuestion<'_>, decided: SiteAnswer) -> Vec<String> {
    let crate::scope::SiteLayout::Selection(layout) = question.layout else {
        return Vec::new();
    };
    let asked = |index: u16| question.asks[usize::from(index)].posed.question;
    let candidates: Vec<Selectable<'_>> = (question.arms.iter())
        .filter_map(|arm| match arm {
            Payload::Candidate { candidate, .. } => Some(**candidate),
            _ => None,
        })
        .collect();
    let count = candidates.len() as u16;
    let plain = (0..layout.members).map(|member| layout.plain(member, count));
    let asks: Vec<Question<'_>> = (0..layout.agrees).chain(plain).map(asked).collect();
    let taken: Vec<Parametric> = (0..usize::from(layout.members + layout.schemes))
        .flat_map(|argument| (candidates.iter()).map(move |each| each.wanted[argument].ty()))
        .collect();
    let ranked: Vec<crate::scope::Shaped<'_>> = (0..layout.ranked)
        .filter(|_| layout.asks() > usize::from(layout.ranks))
        .map(
            |at| match asked(layout.outranks(0, at, u16::from(at == 0))) {
                Question::Outranks { a, .. } => a,
                other => panic!("a ranking ask pairs two shapes, not {other:?}"),
            },
        )
        .collect();
    let selection = Selection {
        asks: &asks,
        taken: &taken,
        ranked: &ranked,
        layout,
        candidates: &candidates,
    };
    let mut drifted = Vec::new();
    // A selection builds each ask its question lists.
    for index in 0..question.asks.len() as u16 {
        if selection.ask(index) != asked(index) {
            drifted.push(format!("the selection builds another ask at {index}"));
        }
    }
    let runs = selection.runs(&mut Rigid(question.asks));
    for (at, _) in selection.asked() {
        let Some(run) = runs.of(at) else {
            continue;
        };
        let agrees = match decided {
            SiteAnswer::Arm(arm) if arm == layout.arm_of(at) => run == Run::Selected,
            SiteAnswer::Arm(_) => run == Run::Never,
            SiteAnswer::Kept { kept, .. } if !kept.contains(at) => run == Run::Never,
            SiteAnswer::Kept { .. } => run != Run::Never,
            SiteAnswer::Undecided => run == Run::May,
            _ => true,
        };
        if !agrees {
            let at = at.index();
            drifted.push(format!("candidate {at} runs {run:?}, the walk {decided:?}"));
        }
    }
    drifted
}

/// The route a use's selection question gives on `decided`, per candidate the call reads, in its
/// order, as the walk records it ([`Selectable::routed`](crate::scope::Selectable::routed)).
/// `None` where the use is no tail call, or the decision leaves the call nothing to route.
fn routes(
    question: &SiteQuestion<'_>,
    decided: SiteAnswer,
    asks: &mut dyn Asks,
) -> Option<Vec<CandidateRoute>> {
    let crate::scope::SiteLayout::Selection(layout) = question.layout else {
        panic!("a selection question's layout is its selection's");
    };
    let candidate = |at: Asked| match question.arms[usize::from(at.index())] {
        Payload::Candidate { candidate, .. } => candidate,
        _ => panic!("a selection question's first arms are its candidates"),
    };
    match decided {
        SiteAnswer::Arm(arm) => {
            let chosen = candidate(layout.candidate_of(arm)?);
            Some(vec![chosen.routed(true, asks)?])
        }
        SiteAnswer::Kept { kept, always, .. } => (kept.iter())
            .map(|at| candidate(at).routed(always.contains(at), asks))
            .collect(),
        _ => None,
    }
}

/// A retype by its kind and the type it re-stamps at, displayed.
fn retype_line(types: &Chain<'_, '_, '_, '_>, symbols: &SymbolInterner, retype: Retype) -> String {
    let named = |ty: KType| display_name(Parametric::from(ty), types, symbols).to_string();
    match retype {
        Retype::Point(at) => format!("point {}", named(at)),
        Retype::Keeps => "keeps".to_string(),
        Retype::Represented => "represented".to_string(),
        Retype::Computed(at) => format!("computed {}", named(at)),
        Retype::Fit(at) => format!("fit {}", named(at)),
    }
}

/// `slot` of `body`, by its name: a body the restart declares a binding in numbers its slots anew.
fn spelled_slot(symbols: &SymbolInterner, body: &BodyShape<'_>, slot: Slot) -> String {
    symbols.display(body.slot_name(slot).symbol()).to_string()
}

/// What a call passes `body` at, by its name.
fn spelled_target(symbols: &SymbolInterner, body: &BodyShape<'_>, target: Target) -> String {
    match target {
        Target::Local(slot) => spelled_slot(symbols, body, slot),
        Target::Capture(capture) => {
            let name = body.captures()[capture.index()].name;
            symbols.display(name.symbol()).to_string()
        }
    }
}

/// What a call passes at a slot, as the trace records it: a closed type, or a type name of the
/// caller `owner`, passed on, by its name.
fn fixed_line(
    types: &Chain<'_, '_, '_, '_>,
    symbols: &SymbolInterner,
    owner: &BodyShape<'_>,
    fixed: Fixed,
) -> String {
    let named = |ty: KType| display_name(Parametric::from(ty), types, symbols).to_string();
    match fixed {
        Fixed::Type(ty) => format!("type {}", named(ty)),
        Fixed::Passed(from) => format!("on {}", spelled_slot(symbols, owner, from)),
    }
}

/// What a call passes a module parameter where its content tree is closed, which no binding
/// changes: the type a header retypes it to, else its bare module. `None` for an open tree, which
/// only a binding of a module binder closes.
fn module_line(
    types: &Chain<'_, '_, '_, '_>,
    symbols: &SymbolInterner,
    tree: crate::scope::Tree<'_>,
) -> Option<String> {
    if !tree.closed() {
        return None;
    }
    Some(match tree {
        crate::scope::Tree::Retyped { carried, .. } => {
            format!("module at {}", display_name(carried, types, symbols))
        }
        _ => "module bare".to_string(),
    })
}

/// What the restart `source`'s walk fixed at each site a converted rule decides, keyed as
/// [`decided_lines`] keys them, or the restart's refusal.
fn restarted_lines(source: &str, bound: &Bound) -> Result<Vec<String>, String> {
    let loaded = CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output());
    let mut substrate = match loaded {
        Ok(substrate) => substrate,
        Err(LoadError::Shape { rendered }) => return Err(rendered),
        Err(error) => panic!("the restart parses: {error}\n{source}"),
    };
    substrate.with(|running| {
        let bump = Bump::new();
        let types = reading(running.program().tiers(), &bump);
        let symbols = running.symbols();
        let facts = running.program().facts();
        let mut keys = HashMap::new();
        let root = running.program().shapes().root();
        site_keys(subject(root), symbols, &bound_names(bound), "", &mut keys);
        let shapes = running.program().shapes();
        // Each keyworded use's trace, by its body and site.
        let traced: HashMap<_, _> = (facts.own_units())
            .flat_map(|(_, (unit, _))| unit.typed.iter())
            .flat_map(|(at, typed)| {
                typed
                    .traced
                    .iter()
                    .map(move |(site, traced)| ((*at, *site), *traced))
            })
            .filter(|(_, traced)| !traced.by_name)
            .collect();
        let mut lines = Vec::new();
        for ((segment, site), key) in &keys {
            let shape = shapes.shape_at(*segment);
            let closing = Bump::new();
            let named = facts.named_contributions(&types, &closing, shape, *site);
            for (position, typed) in named.iter().enumerate() {
                if let Some(line) = contribution(&types, symbols, *typed) {
                    lines.push(canonical(&format!("{key} contributes {position} {line}")));
                }
            }
            // An instance read here, or the one a callable body nested here is born at.
            let read = match facts.instance_at(&types, &closing, shape, *site) {
                Some(InstanceRead::Solved(instance)) => Some(instance),
                _ => (shape.nested(*site))
                    .and_then(|body| facts.born_instance(&types, &closing, body)),
            };
            if let Some(instance) = read {
                let ktype = match instance {
                    StaticInstance::Closed { ktype, .. } => Some(Parametric::from(ktype)),
                    StaticInstance::Rigid { .. } => None,
                };
                let made = made(&types, symbols, ktype);
                lines.push(canonical(&format!("{key} instance {made}")));
            }
            if facts.settled(shape, *site) {
                lines.push(format!("{key} settled"));
            }
            if let Some(arms) = facts.arms(&Bump::new(), shape, *site) {
                lines.push(match arms.chosen {
                    Some(chosen) => format!("{key} arms chosen {}", chosen.index()),
                    None => {
                        let kept: Vec<_> = (arms.kept.iter())
                            .map(|(at, verdict)| (at.index(), *verdict))
                            .collect();
                        format!("{key} arms kept {kept:?}")
                    }
                });
            }
            if let Some(retype) = facts.retype(&types, shape, *site) {
                let line = retype_line(&types, symbols, retype);
                lines.push(canonical(&format!("{key} retypes {line}")));
            }
            let Some((_, list)) = shape.candidate_lists().get(*site) else {
                // A call by name's route, at its node.
                if let Some(route) = facts.route(&types, &Bump::new(), shape, *site) {
                    lines.push(format!("{key} routes {:?}", route.per));
                }
                continue;
            };
            let fixed = facts.use_statics(&types, &closing, shape, *site);
            let narrowing = narrowed(fixed.narrowing, list);
            lines.push(canonical(&format!("{key} narrows {narrowing}")));
            if let Some(route) = facts.route(&types, &Bump::new(), shape, *site) {
                lines.push(format!("{key} routes {:?}", route.per));
            }
            // What the call its walk selected passes, each slot the trace follows at.
            if let Some(traced) = traced.get(&(*segment, *site)) {
                let callee = shapes.shape_at(traced.callee);
                let owner = shapes.shape_at(shapes.owner(*segment));
                for (slot, passing) in traced.passes {
                    let line = match *passing {
                        Passing::Fixed(fixed) => Some(fixed_line(&types, symbols, owner, fixed)),
                        Passing::Type(ty) => types
                            .concrete(ty)
                            .map(|ty| fixed_line(&types, symbols, owner, Fixed::Type(ty))),
                        Passing::Module(tree) => module_line(&types, symbols, *tree),
                        Passing::Point(_) => None,
                    };
                    if let Some(line) = line {
                        let slot = spelled_target(symbols, callee, *slot);
                        lines.push(canonical(&format!("{key} passes {slot} {line}")));
                    }
                }
            }
            if let Some(points) = facts.selection(&types, &closing, shape, *site) {
                let named = |ty: Parametric| display_name(ty, &types, symbols).to_string();
                let solved: Vec<String> = (points.points.iter())
                    .map(|point| match point {
                        Point::Closed(point) => named(Parametric::from(*point)),
                        Point::Rigid(_) | Point::Carried(_) => "open".to_string(),
                    })
                    .collect();
                lines.push(canonical(&format!("{key} solves {solved:?}")));
            }
            for (position, typed) in fixed.contributions.iter().enumerate() {
                if let Some(line) = contribution(&types, symbols, *typed) {
                    lines.push(canonical(&format!("{key} contributes {position} {line}")));
                }
            }
        }
        Ok(lines)
    })
}

/// A use whose argument's type is a run-bound name lays its contribution question: the argument
/// `x :Elt` contributes `Elt`, never `Never`, and a binding making `Elt` `Any` leaves it to the call
/// only where its ends are then not one type — three asks.
///
/// ```text
/// EXPR FOR ALL #[Tee] #(PICK x :Tee) -> Tee = #(x)
/// EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(PICK x)
/// ```
#[test]
fn a_use_over_a_run_bound_argument_lays_its_contribution_question() {
    let source = "EXPR FOR ALL #[Tee] #(PICK x :Tee) -> Tee = #(x)\n\
                  EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(PICK x)";
    let mut laid = Vec::new();
    stored(source, &mut |_, question, _| {
        if question.rule() == SiteRule::Contribution {
            laid.push((
                question.asks.len(),
                decide(question, &mut Rigid(question.asks)),
            ));
        }
    });
    assert_eq!(laid, [(3, SiteAnswer::Arm(0))]);
}

/// A use whose argument a binding may make `Never` lays its selection question, which selects the
/// one candidate where the argument arrives.
///
/// ```text
/// EXPR FOR ALL #[Tee] #(PICK x :Tee) -> Tee = #(x)
/// EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(PICK x)
/// ```
#[test]
fn a_use_over_a_run_bound_argument_lays_its_selection_question() {
    let source = "EXPR FOR ALL #[Tee] #(PICK x :Tee) -> Tee = #(x)\n\
                  EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(PICK x)";
    let mut laid = Vec::new();
    stored(source, &mut |_, question, _| {
        if question.rule() == SiteRule::Selection {
            laid.push(decide(question, &mut Rigid(question.asks)));
        }
    });
    assert_eq!(laid, [SiteAnswer::Arm(0)]);
}

/// A use's selection question lays what each candidate's call passes its callee: `PICK`'s `x`
/// takes `x`'s tree, a module where a binding of `Elt` is a module's type, and its `Tee` the
/// candidate's point, `x`'s type, which a binding of `Elt` writes in.
///
/// ```text
/// EXPR FOR ALL #[Tee] #(PICK x :Tee) -> Tee = #(x)
/// EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(PICK x)
/// ```
#[test]
fn a_use_over_a_run_bound_argument_lays_what_its_candidate_passes() {
    let source = "EXPR FOR ALL #[Tee] #(PICK x :Tee) -> Tee = #(x)\n\
                  EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(PICK x)";
    let mut laid = Vec::new();
    stored(source, &mut |_, question, _| {
        if question.rule() == SiteRule::Selection {
            for arm in question.arms {
                if let Payload::Candidate { passes, .. } = arm {
                    let passes = passes.expect("PICK is a callable body");
                    laid.extend(passes.slots.iter().map(|(_, passing)| match passing {
                        Passing::Point(at) => Ok(*at),
                        Passing::Module(_) => Err("module"),
                        _ => Err("other"),
                    }));
                }
            }
        }
    });
    assert_eq!(
        laid,
        [Err("module"), Ok(0)],
        "x's tree, and one point, at the group's first variable"
    );
}

/// Each ask answered rigidly where its door answers, and every `Same` left open answered yes where
/// it asks of the constant `of`, as a binding making a name that constant would.
struct Making<'q>(&'q [SiteAsk<'q>], KType);

impl Asks for Making<'_> {
    fn ask(&mut self, index: u16) -> Option<Answer> {
        let posed = &self.0[usize::from(index)].posed;
        match posed.question {
            Question::Same { b, .. } if posed.rigid.is_none() => Some(Answer::Bool(
                b == DeclaredType::Type(Parametric::from(self.1)),
            )),
            _ => posed.rigid,
        }
    }
}

/// A call by name of a quantified callable over a run-bound argument lays its question: `x :Elt`
/// contributes `Elt` to the callee's `Tee`, unless a binding makes `Elt` `Never`, where the call
/// never runs, or `Any`, which leaves the solve to the call.
///
/// ```text
/// EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(
///   LET c = ((FN FOR ALL #[Tee] :{y :Tee} -> Tee = #(y)) {y = x})
///   c)
/// ```
#[test]
fn a_call_by_name_over_a_run_bound_argument_lays_its_question() {
    let source = "EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(\n  \
                  LET c = ((FN FOR ALL #[Tee] :{y :Tee} -> Tee = #(y)) {y = x})\n  \
                  c)";
    let mut laid = Vec::new();
    stored(source, &mut |_, question, _| {
        if question.rule() == SiteRule::ByName {
            let at = |made| decide(question, &mut Making(question.asks, made));
            laid.push((
                decide(question, &mut Rigid(question.asks)),
                at(KType::NEVER),
                at(KType::ANY),
            ));
        }
    });
    assert_eq!(
        laid,
        [(
            SiteAnswer::Arm(0),
            SiteAnswer::Arm(1),
            SiteAnswer::Undecided
        )]
    );
}

/// A call by name whose instance field is wanted at a type its other field solves lays that
/// slot's check: a binding making `Elt` `Any` leaves `Tee` unfixed, which refuses the call in the
/// slot's words, as a fresh load refuses it.
///
/// ```text
/// EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(
///   ((FN FOR ALL #[Tee] :{y :Tee, f :(FN :{z :Tee} -> Tee)} -> Tee = #(y)) {y = x, f = (FN FOR ALL #[Que] :{z :Que} -> Que = #(z))}))
/// ```
#[test]
fn a_call_by_name_leaving_its_instance_slot_unfixed_refuses_in_its_words() {
    let source = "EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(\n  \
                  ((FN FOR ALL #[Tee] :{y :Tee, f :(FN :{z :Tee} -> Tee)} -> Tee = #(y)) \
                  {y = x, f = (FN FOR ALL #[Que] :{z :Que} -> Que = #(z))}))";
    let mut laid = Vec::new();
    stored(source, &mut |_, question, _| {
        if question.rule() == SiteRule::ByName {
            let SiteAnswer::Refused(at) = decide(question, &mut Making(question.asks, KType::ANY))
            else {
                panic!("a binding making `Elt` `Any` refuses the call");
            };
            let Payload::Refusal(refusal) = question.arms[usize::from(at)] else {
                panic!("a refusal's arm is its template");
            };
            laid.push((
                decide(question, &mut Rigid(question.asks)),
                matches!(refusal, ShapeError::Unfixed { .. }),
            ));
        }
    });
    assert_eq!(laid, [(SiteAnswer::Arm(0), true)]);
}

/// A view of a run-bound name lays its question: a binding making `x` no module refuses the view
/// in its words, and one making it a module that fits settles it.
///
/// ```text
/// SIG Zeroed = #[(VAL zero :Any)]
/// EXPR #(SUBJECT x :Elt AT Elt :Type) -> Elt = #(
///   LET v = (x :| Zeroed)
///   x)
/// ```
#[test]
fn a_view_over_a_run_bound_name_lays_its_question() {
    let source = "SIG Zeroed = #[(VAL zero :Any)]\n\
                  EXPR #(SUBJECT x :Elt AT Elt :Type) -> Elt = #(\n  \
                  LET v = (x :| Zeroed)\n  \
                  x)";
    let mut laid = Vec::new();
    stored(source, &mut |_, question, _| {
        if question.rule() == SiteRule::View {
            // Each open ask answered as a binding to a module, or to no module, would.
            let at = |module: bool| {
                decide(
                    question,
                    &mut AskedBy(|index| {
                        let posed = question.asks[usize::from(index)].posed;
                        posed.rigid.or(Some(match posed.question {
                            Question::Satisfies { .. } if module => Answer::Satisfiable,
                            Question::Satisfies { .. } => Answer::Never,
                            Question::Kind { .. } => Answer::Kind(KKind::Signature),
                            // `x` arrives.
                            Question::Same { b, .. } if b == KType::NEVER.into() => {
                                Answer::Bool(false)
                            }
                            _ => Answer::Bool(true),
                        }))
                    }),
                )
            };
            let refused = match at(false) {
                SiteAnswer::Refused(arm) => matches!(
                    question.arms[usize::from(arm)],
                    Payload::Refusal(ShapeError::NotAModule { .. })
                ),
                _ => false,
            };
            laid.push((
                decide(question, &mut Rigid(question.asks)),
                refused,
                at(true),
            ));
        }
    });
    assert_eq!(
        laid,
        [(SiteAnswer::Bool(false), true, SiteAnswer::Bool(true))]
    );
}

/// A spread of a run-bound name lays its question: a binding putting `x` outside every list
/// refuses the spread in its words.
///
/// ```text
/// EXPR #(SUBJECT x :Elt AT Elt :Type) -> Elt = #(
///   LET sp = [..x 1]
///   x)
/// ```
#[test]
fn a_spread_over_a_run_bound_name_lays_its_refusal() {
    let source = "EXPR #(SUBJECT x :Elt AT Elt :Type) -> Elt = #(\n  \
                  LET sp = [..x 1]\n  \
                  x)";
    let mut laid = Vec::new();
    stored(source, &mut |_, question, _| {
        if question.rule() == SiteRule::Splice {
            let outside = decide(question, &mut AskedBy(|_| Some(Answer::Never)));
            let within = decide(question, &mut AskedBy(|_| Some(Answer::Satisfiable)));
            let worded = match outside {
                SiteAnswer::Refused(at) => matches!(
                    question.arms[usize::from(at)],
                    Payload::Refusal(ShapeError::SpreadNeverAList { .. })
                ),
                _ => false,
            };
            laid.push((decide(question, &mut Rigid(question.asks)), worded, within));
        }
    });
    assert_eq!(laid, [(SiteAnswer::Undecided, true, SiteAnswer::Undecided)]);
}

/// Two guards of one arm set a binding may make one type lay their question: a binding making
/// `Elt` `Number` refuses the later guard in its words.
///
/// ```text
/// EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(
///   LET rg = (MATCH x WITH #{:Elt: (1), :Number: (2), _: (0)})
///   x)
/// ```
#[test]
fn guards_a_binding_may_make_alike_lay_their_refusal() {
    let source = "EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(\n  \
                  LET rg = (MATCH x WITH #{:Elt: (1), :Number: (2), _: (0)})\n  \
                  x)";
    let mut laid = Vec::new();
    stored(source, &mut |_, question, _| {
        if question.rule() == SiteRule::RepeatedGuard {
            let alike = decide(question, &mut AskedBy(|_| Some(Answer::Bool(true))));
            let apart = decide(question, &mut AskedBy(|_| Some(Answer::Bool(false))));
            let worded = match alike {
                SiteAnswer::Refused(at) => matches!(
                    question.arms[usize::from(at)],
                    Payload::Refusal(ShapeError::RepeatedGuard { .. })
                ),
                _ => false,
            };
            laid.push((decide(question, &mut Rigid(question.asks)), worded, apart));
        }
    });
    assert_eq!(laid, [(SiteAnswer::Undecided, true, SiteAnswer::Undecided)]);
}

/// A callable's return check over a run-bound name lays its question in the closing record of
/// the callable: where `Elt` is `Str`, the body's `Number` can never satisfy the declared return.
///
/// ```text
/// EXPR #(SUBJECT x :Elt AT Elt :Type) -> Str = #(
///   LET g = (FN :{} -> Elt = #(0))
///   "s")
/// ```
#[test]
fn a_return_over_a_run_bound_name_lays_its_check_in_the_closing() {
    let source = "EXPR #(SUBJECT x :Elt AT Elt :Type) -> Str = #(\n  \
                  LET g = (FN :{} -> Elt = #(0))\n  \
                  \"s\")";
    let mut laid = Vec::new();
    stored(source, &mut |record, question, _| {
        if question.rule() == SiteRule::ReturnCheck {
            let never = decide(question, &mut AskedBy(|_| Some(Answer::Never)));
            let worded = match never {
                SiteAnswer::Refused(at) => matches!(
                    question.arms[usize::from(at)],
                    Payload::Refusal(ShapeError::ReturnNeverSatisfied { .. })
                ),
                _ => false,
            };
            laid.push((
                record.starts_with("closing"),
                decide(question, &mut Rigid(question.asks)),
                worded,
            ));
        }
    });
    assert_eq!(laid, [(true, SiteAnswer::Undecided, true)]);
}

/// A `MATCH` whose guard is a run-bound name lays which of its arms run: at the load `:Elt` always
/// admits `x` and `:Number` may, unranked against it, so both are kept; a binding that puts `x`
/// outside `Number` leaves `:Elt` alone, which the `MATCH` chooses.
///
/// ```text
/// EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(
///   LET rg = (MATCH x WITH #{:Elt: (1), :Number: (2), _: (0)})
///   x)
/// ```
#[test]
fn a_match_over_a_run_bound_guard_lays_which_arms_run() {
    let source = "EXPR FOR ALL #[Elt] #(SUBJECT x :Elt) -> Elt = #(\n  \
                  LET rg = (MATCH x WITH #{:Elt: (1), :Number: (2), _: (0)})\n  \
                  x)";
    let number = DeclaredType::Type(Parametric::from(KType::NUMBER));
    let mut laid = Vec::new();
    stored(source, &mut |_, question, _| {
        if question.rule() == SiteRule::ArmsRun {
            let outside = decide(
                question,
                &mut AskedBy(
                    |at: u16| match question.asks[usize::from(at)].posed.question {
                        Question::NeverSatisfies { wanted, .. }
                            if DeclaredType::Type(wanted) == number =>
                        {
                            Some(Answer::Never)
                        }
                        Question::NeverSatisfies { .. } => Some(Answer::Satisfiable),
                        Question::Fits { .. } => Some(Answer::Bool(true)),
                        _ => Some(Answer::Bool(false)),
                    },
                ),
            );
            laid.push((decide(question, &mut Rigid(question.asks)), outside));
        }
    });
    let kept = SiteAnswer::ArmsKept {
        kept: [MatchArm::testing(0), MatchArm::testing(1)]
            .into_iter()
            .collect(),
        always: Members::only(MatchArm::testing(0)),
        ranked: false,
    };
    assert_eq!(laid, [(kept, SiteAnswer::Arm(0))]);
}

/// An instance wanted at a type over a run-bound name lays its question: whether an instance of
/// `FOR ALL #[Tee] :{y :Tee} -> Tee` lies under `FN :{y :Elt} -> Number` is the binding's, which
/// refuses where `Elt` is no `Number`.
///
/// ```text
/// EXPR #(SUBJECT x :Elt AT Elt :Type) -> Elt = #(
///   LET w :(FN :{y :Elt} -> Number) = (FN FOR ALL #[Tee] :{y :Tee} -> Tee = #(y))
///   x)
/// ```
#[test]
fn an_instance_wanted_over_a_run_bound_name_lays_its_question() {
    let source = "EXPR #(SUBJECT x :Elt AT Elt :Type) -> Elt = #(\n  \
                  LET w :(FN :{y :Elt} -> Number) = (FN FOR ALL #[Tee] :{y :Tee} -> Tee = #(y))\n  \
                  x)";
    let mut laid = Vec::new();
    stored(source, &mut |_, question, _| {
        if question.rule() == SiteRule::InstanceAtFunction {
            let at = |holds| decide(question, &mut AskedBy(|_| Some(Answer::Bool(holds))));
            laid.push((
                decide(question, &mut Rigid(question.asks)),
                at(true),
                at(false),
            ));
        }
    });
    assert_eq!(
        laid,
        [(
            SiteAnswer::Arm(0),
            SiteAnswer::Arm(0),
            SiteAnswer::Refused(2)
        )]
    );
}

/// An instance wanted at a bound variable asks first whether a binding makes it a function type,
/// refusing `Unfixed` (arm 1) where none does, then whether the stored instance is defined,
/// refusing `NoInstance` (arm 2) where it is not.
///
/// ```text
/// EXPR #(GIVE x :Elt AT Elt :Type) -> Elt = #(
///   (FN FOR ALL #[Que] :{n :Que} -> Que = #(n)))
/// ```
#[test]
fn an_instance_wanted_at_a_bound_variable_asks_whether_it_is_a_function() {
    let source = "EXPR #(GIVE x :Elt AT Elt :Type) -> Elt = #(\n  \
                  (FN FOR ALL #[Que] :{n :Que} -> Que = #(n)))";
    let mut laid = Vec::new();
    stored(source, &mut |_, question, _| {
        if question.rule() == SiteRule::InstanceAtFunction {
            let first = question.asks[0].posed.question;
            assert!(matches!(first, Question::IsFunction { .. }), "{first:?}");
            let at = |function, defined| {
                decide(
                    question,
                    &mut AskedBy(|index| Some(Answer::Bool([function, defined][index as usize]))),
                )
            };
            laid.push((at(true, true), at(false, true), at(true, false)));
        }
    });
    assert_eq!(
        laid,
        [(
            SiteAnswer::Arm(0),
            SiteAnswer::Refused(1),
            SiteAnswer::Refused(2)
        )]
    );
}

/// Each ask answered rigidly where its door answers, and every fit left open answered `holds`, as
/// a binding that decides it would.
struct Fitting<'q>(&'q [SiteAsk<'q>], bool);

impl Asks for Fitting<'_> {
    fn ask(&mut self, index: u16) -> Option<Answer> {
        let posed = &self.0[usize::from(index)].posed;
        match posed.question {
            Question::Fits { .. } if posed.rigid.is_none() => Some(Answer::Bool(self.1)),
            _ => posed.rigid,
        }
    }
}

/// A tail call whose frame's contract is over a run-bound name routes as the call decides at the
/// load, and as a binding decides the fit of its return to the contract: `PICK x` returns `Elt`,
/// which keeps `SUBJECT`'s contract `Number` where `Elt` is `Number`.
///
/// ```text
/// EXPR FOR ALL #[Tee] #(PICK x :Tee) -> Tee = #(x)
/// EXPR #(SUBJECT x :Elt AT Elt :Type) -> Number = #(PICK x)
/// ```
#[test]
fn a_tail_call_over_a_run_bound_name_routes_as_its_binding_decides() {
    let source = "EXPR FOR ALL #[Tee] #(PICK x :Tee) -> Tee = #(x)\n\
                  EXPR #(SUBJECT x :Elt AT Elt :Type) -> Number = #(PICK x)";
    let mut routed = Vec::new();
    stored(source, &mut |_, question, recorded| {
        if question.rule() == SiteRule::Selection {
            let at = |holds| {
                let asks = &mut Fitting(question.asks, holds);
                routes(question, decide(question, asks), asks)
            };
            routed.push((recorded.map(<[_]>::to_vec), at(true), at(false)));
        }
    });
    let route = |kept| Some(vec![CandidateRoute { kept, hop: false }]);
    assert_eq!(
        routed,
        [(route(None), route(Some(true)), route(Some(false)))]
    );
}

/// A call by name in the tail of a frame whose contract is over a run-bound name lays its route's
/// question: the callee returns `Elt`, which keeps `SUBJECT`'s contract `Number` where `Elt` is
/// `Number`.
///
/// ```text
/// EXPR #(SUBJECT x :Elt AT Elt :Type) -> Number = #(
///   (FN :{y :Elt} -> Elt = #(y)) {y = x})
/// ```
#[test]
fn a_call_by_name_in_a_tail_over_a_run_bound_name_routes_as_its_binding_decides() {
    let source = "EXPR #(SUBJECT x :Elt AT Elt :Type) -> Number = #(\n  \
                  (FN :{y :Elt} -> Elt = #(y)) {y = x})";
    let mut routed = Vec::new();
    stored(source, &mut |_, question, _| {
        if question.rule() == SiteRule::TailRoute {
            let at = |holds| decide(question, &mut Fitting(question.asks, holds));
            routed.push((
                decide(question, &mut Rigid(question.asks)),
                at(true),
                at(false),
            ));
        }
    });
    assert_eq!(
        routed,
        [(
            SiteAnswer::Undecided,
            SiteAnswer::Bool(true),
            SiteAnswer::Bool(false)
        )]
    );
}

/// A module typed by a selection, under a binding where no candidate runs: the ends its carried
/// name is read between cross, so the name is `Never` there, and the stored question refuses in
/// the words a fresh load with the binding declared refuses in.
#[test]
fn a_carried_type_whose_selection_runs_no_candidate_under_a_binding_is_never() {
    let case = Resumable {
        key: false,
        list: false,
        item: false,
        module: false,
        maker: false,
        picks: false,
        outer: false,
        module_at: ModuleAt::Counter,
        local: false,
        pair: None,
        both: false,
        statements: vec![Statement::UndecidedModule(false)],
        bound: Bound {
            elt: Some(Desc::List(Box::new(Desc::Number))),
            ..Bound::default()
        },
    };
    let decided = opened(&case.render(), |door| decided_lines(door, &case.bound));
    let refused = restarted_lines(&case.restart(&case.bound), &case.bound)
        .expect_err("no candidate runs, so the restart refuses");
    let refused = format!("{REFUSES}{}", unlocated(&refused));
    assert!(
        decided.contains(&refused),
        "{refused} is no stored question's: {decided:#?}"
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(crate::tests::case_share(1, 4)))]

    /// Which candidates a selection runs, and how surely, is what its decision keeps under each
    /// ask's rigid answer: [`Selection::runs`] and [`decide`] agree.
    #[test]
    fn a_selection_runs_as_it_decides(case in resumable()) {
        let mut drifted = Vec::new();
        stored(&case.render(), &mut |unit, question, _| {
            if question.rule() == SiteRule::Selection {
                let decided = decide(question, &mut Rigid(question.asks));
                drifted.extend(runs_drift(question, decided).into_iter().map(|line| format!("{unit} {line}")));
            }
        });
        prop_assert!(drifted.is_empty(), "{:#?} in\n{}", drifted, case.render());
    }

    /// Each laid ask's rigid answer is its question's rigid answer, whichever door the walk read
    /// it from, or one the bounds only the walk knows add.
    #[test]
    fn each_laid_ask_s_rigid_answer_is_its_question_s(case in resumable()) {
        let (drift, _) = rigid_drift(&case.render());
        prop_assert!(drift.is_empty(), "{:#?} in\n{}", drift, case.render());
    }

    /// Under the case's binding, a converted stored question decides as the fresh load with the
    /// binding declared does at its site, and its taken arm's payload, applied, is what that load
    /// fixes there.
    #[test]
    fn a_stored_question_decides_as_a_fresh_load_with_its_binding_declared(case in resumable()) {
        let decided = opened(&case.render(), |door| decided_lines(door, &case.bound));
        let unseen = decided.iter().any(|line| line == UNSEEN);
        let (refusals, decided): (Vec<_>, Vec<_>) = (decided.into_iter())
            .filter(|line| line != UNSEEN)
            .partition(|line| line.starts_with(REFUSES));
        let (whole, decided): (Vec<_>, Vec<_>) =
            decided.into_iter().partition(|line| line.starts_with(WHOLE));
        let restart = case.restart(&case.bound);
        match restarted_lines(&restart, &case.bound) {
            Ok(restarted) => {
                // A binding a stored question refuses, outside a quote's code, refuses the load.
                prop_assert!(refusals.is_empty(), "{:?} but the restart loads\n{}\nrestarted as\n{}", refusals, case.render(), restart);
                for line in &decided {
                    prop_assert!(restarted.contains(line), "{} not in the restart\n{}\nrestarted as\n{}\n{:#?}", line, case.render(), restart, restarted);
                }
                // Where a question decides all the restart fixes at its site, it fixes no less.
                for line in &restarted {
                    let decides = whole.iter().any(|marked| line.starts_with(&marked[WHOLE.len()..]));
                    prop_assert!(!decides || decided.contains(line), "{} not decided\n{}\nrestarted as\n{}\n{:#?}", line, case.render(), restart, decided);
                }
            }
            // A restart that refuses fixes no site to compare; where a stored question refuses,
            // a restart refusing in a converted rule's words refuses as one does.
            Err(refused) => {
                let refused = format!("{REFUSES}{}", unlocated(&refused));
                let converted = TEMPLATED.iter().any(|words| refused.contains(words));
                let seen = refusals.is_empty() || unseen || !converted;
                // An `EVAL`'s result refuses a load only where its code's question does.
                let seen = seen && (unseen || !refused.contains(RESULT));
                prop_assert!(seen || refusals.contains(&refused), "the restart {} is no stored question's\n{}\nrestarted as\n{}\n{:#?}", refused, case.render(), restart, refusals);
            }
        }
    }

    /// **Monotone**: binding more of the case's type names, one more at a time in any order, only
    /// narrows each ask of each compared stored question: an ask answered over a name left open
    /// answers for every binding of it. Once a name is bound to a type no value carries, a call
    /// over a value of it never runs, and a verdict reading the name is vacuous: `Never` stands for
    /// any.
    #[test]
    fn a_stored_question_s_asks_narrow_as_its_binding_grows(case in resumable(), seed in any::<u64>()) {
        let chain = widening(&case.bound, seed);
        let reverted = opened(&case.render(), |door| {
            let steps: Vec<Vec<Vec<Option<Answer>>>> =
                chain.iter().map(|bound| asked(door, bound)).collect();
            let scratch = Bump::new();
            let mut reverted = Vec::new();
            for (step, pair) in steps.windows(2).enumerate() {
                // The levels of the names the step binds to a type no value carries.
                let bound = &chain[step + 1];
                let uninhabited = |desc: &Option<Desc>| desc.clone().filter(|desc| !inhabited(desc));
                let empty = Bound {
                    elt: uninhabited(&bound.elt),
                    key: uninhabited(&bound.key),
                    item: uninhabited(&bound.item),
                    ..Bound::default()
                };
                let empty: Vec<usize> = levels(door, &empty).iter().map(|(level, _)| *level).collect();
                let questions = door.load().own_questions();
                for ((wide, narrow), question) in pair[0].iter().zip(&pair[1]).zip(questions) {
                    for (index, (wide, narrow)) in wide.iter().zip(narrow).enumerate() {
                        let vacuous = matches!(
                            (wide, narrow),
                            (Some(Answer::Verdict(_)), Some(Answer::Verdict(Verdict::Never)))
                        ) && reads_levels(door, &scratch, &question.asks[index].posed.question, &empty);
                        if !(answer_narrows(*wide, *narrow) || vacuous) {
                            reverted.push(format!(
                                "step {step}: ask {index} of {:?} at {:?} of {:?}: {wide:?}, then {narrow:?}",
                                question.rule(), question.site, question.segment
                            ));
                        }
                    }
                }
            }
            reverted
        });
        prop_assert!(reverted.is_empty(), "{:#?} in\n{}\nunder {:?}", reverted, case.render(), case.bound);
    }
}

/// The monotone law bites: on a fixed seed, one of 128 cases narrows an ask as its binding grows.
#[test]
fn the_monotone_law_narrows_an_ask() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{RngAlgorithm, TestRng, TestRunner};
    let mut runner = TestRunner::new_with_rng(
        ProptestConfig::default(),
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let strategy = resumable();
    let narrowed = (0..128).any(|_| {
        let case = strategy.new_tree(&mut runner).expect("a case").current();
        opened(&case.render(), |door| {
            let chain = widening(&case.bound, 0);
            asked(door, &chain[0]) != asked(door, &chain[chain.len() - 1])
        })
    });
    assert!(narrowed, "no case narrows an ask");
}

/// The law compares a quote's declared result: on a fixed seed, one of 2,048 cases' bindings makes
/// the question of a traced quote's code refuse its `EVAL`'s result, in the words its restart
/// refuses the load in.
#[test]
fn the_law_refuses_a_quote_s_declared_result() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{RngAlgorithm, TestRng, TestRunner};
    let mut runner = TestRunner::new_with_rng(
        ProptestConfig::default(),
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let strategy = resumable();
    let refused = (0..2048).any(|_| {
        let case = strategy.new_tree(&mut runner).expect("a case").current();
        let lines = opened(&case.render(), |door| decided_lines(door, &case.bound));
        match restarted_lines(&case.restart(&case.bound), &case.bound) {
            Err(refused) if refused.contains(RESULT) => {
                lines.contains(&format!("{REFUSES}{}", unlocated(&refused)))
            }
            _ => false,
        }
    });
    assert!(refused, "no case refuses a declared result");
}
