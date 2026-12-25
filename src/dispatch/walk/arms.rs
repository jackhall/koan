//! The walk's rule for a `MATCH`: its static type, each arm's `it`, the union clause's variants and
//! which arms a run can take.
//!
//! Each arm's guard is read as a type: a type guard's recorded expression, a value guard's scalar
//! type, a label's variant of the union clause, and none for `_`. A clause's variants are those
//! its text shows, a family applied at a run-bound name's among them, each written over the names
//! its arguments read; the labels and coverage were checked at load
//! ([`arms_under`](crate::elaborate::arms_under)). Its `it` is the
//! scrutinee retyped to that type ([`retyped_to`](crate::values::retyped_to)), as a parameter is
//! retyped to its declared type — a label's the variant's payload at the variant's representation —
//! and `_`'s the scrutinee as it is, or under `UNDER` a payload of a variant no label names. Under
//! a bare family clause, `UNDER Option`, a label's `it` is read off the scrutinee's static type
//! instead: the payload of the application its upper end shows, exact only where its lower end is
//! that application, and re-stamped at the run at the application the scrutinee carries
//! ([`Retype::Represented`](crate::values::Retype::Represented)); where the upper end shows none,
//! the family's bounds. Each arm is typed as
//! an inline block entered with `it` at that interval, which the `MATCH` also keeps at the arm's
//! site for a walk rooted at the arm ([`entering_of`](super::Pass::entering_of)), beside how the
//! run re-stamps `it`, which a binding decides as its restamp question does
//! ([`SiteRule::ArmRestamp`]).
//! The arm's `it` is a content tree too, an arm node over the scrutinee's tree, built from the
//! guards [`arm_guards_read`](super::Pass::arm_guards_read) reads ([trees.rs](super::trees)).
//!
//! The arms are then narrowed against the scrutinee's static type as
//! [static selection](super::super::select) narrows a keyworded use's candidates, reading both
//! ends of the scrutinee's static type: an arm whose guard can never admit, or that the
//! scrutinee's lower end lies outside, is dropped, not refused, since coverage forces arms a
//! narrow scrutinee never reaches; one a guard that always admits outranks is dropped too, as is
//! `_` beside such a guard. No arm left refuses the load, and so do arms that all always admit
//! with none ranking first. Where every arm left always admits, the one they rank first is
//! recorded as the arm the run takes. This choice is the arms question's own decision
//! ([`SiteRule::ArmsRun`]), each ask answered by the door the walk calls for it; where a binding
//! decides a verdict or a rank, the asks are laid with it, and a binding's choice decided by them.
//! How guarded arms rank — a value outranks every type, and a type another it lies strictly under
//! — is laid in a table where every guard is closed, which the run reads instead of ranking. A
//! `MATCH` has at most [`MOST_KEPT`] arms, a bit each of which arms run: the load refuses one with
//! more.
//!
//! The `MATCH` is the static types of the arms that may run spanned, as every binding agrees which
//! do ([`ArmChoice::runs`]): the chosen arm's, or else the plain union of their upper ends over the meet
//! of their lower ends. Where a binding decides which run, each arm's type is a decided name on
//! [`Question::Arms`], so the `MATCH` is the same at load and under every binding.
//!
//! See [README.md § Static types](../README.md#static-types).

use crate::elaborate::judge::{self, Derives, Marks};
use crate::elaborate::{
    applied_variant, arm_shapes, bare_family, variant_label, variant_named, variants,
};
use crate::memory::{BumpVec, Lays, resident};
use crate::parse::{ExpressionPart, KExpression};
use crate::scope::{
    Answer, ArmChoice, ArmClause, ArmGuard, Arms, ArmsLayout, ArmsRefusal, AsWritten, AskRole,
    AskedBy, BodyShape, Elimination, Guard, GuardAsks, GuardKind, MOST_KEPT, MatchArm, OpaqueUse,
    Payload, Posed, Question, Restamp, Rule, Run, Scalar, ScanSite, ShapeError, SiteAnswer,
    SiteAsk, SiteLayout, SiteQuestion, Store, Table, guard_outranks,
};
use crate::symbols::Symbol;
// The rules this file's docs name.
#[cfg(doc)]
use crate::scope::SiteRule;
use crate::type_lattice::{DeclaredType, Interval, KType, Parametric, TypeNode, Verdict};
use crate::values::{Restamping, payload_of, under, unknown};

use super::super::evaluate::{Form, of_node};
use super::{ChainLevel, Entering, Pass};

/// One arm as the walk reads it: what admits a value to it, and the interval its `it` lies in.
#[derive(Clone, Copy)]
struct Read<'graph> {
    guard: Guard<'graph>,
    /// The type the guard admits by: `None` for `_`, and for a guard the load cannot read.
    admits: Option<Parametric>,
    it: Interval,
}

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// The `MATCH` node of the shape at `level` whose arms include `block`, beside whether it reads
    /// its scrutinee under a union: in the statement holding `block`, at any depth.
    pub(super) fn match_of(
        &self,
        level: ChainLevel,
        block: &BodyShape<'graph>,
    ) -> Option<(&'graph KExpression<'graph>, bool)> {
        let shape = self.chain[level].shape();
        let (_, statement) = self.shapes.parent(block.segment())?;
        // A node grouping the `MATCH` alone is read as the `MATCH` it groups.
        let arms_of = |node: &'graph KExpression<'graph>| match of_node(shape, node) {
            Form::Match { node, under }
                if arm_shapes(shape, node).any(|arm| arm.segment() == block.segment()) =>
            {
                Some((node, under))
            }
            _ => None,
        };
        shape.own_nodes(statement as usize).find_map(arms_of)
    }

    /// The arms of the `MATCH` `node` of the shape at `level`, as an arm's `it` tree reads them,
    /// beside how it reads its scrutinee (`under` a union or not): each arm's block, and a type
    /// guard's type as [`read_arm`](Self::read_arm) reads it. `None` for a union clause the load
    /// does not read.
    pub(super) fn arm_guards_read(
        &self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        under: bool,
    ) -> Option<(ArmClause, BumpVec<'p, ArmGuard>)> {
        let shape = self.chain[level].shape();
        let clause = match under {
            true => match self.clause_of(self.declared(level, &node.parts[3].value)?) {
                Clause::Family(union) => ArmClause::Family(union),
                Clause::Shown(union) | Clause::Declared(union) => ArmClause::Under(union),
                Clause::Unread => return None,
            },
            false => ArmClause::With,
        };
        let mut guards = BumpVec::new_in(self.scratch);
        for arm in arm_shapes(shape, node) {
            let admits = match arm.arm().expect("an arm knows it is one").guard {
                Guard::Type(quote) => self.declared(level, quote),
                Guard::Value(_) | Guard::Label(_) | Guard::Default => None,
            };
            let arm = arm.segment();
            guards.push(ArmGuard { arm, admits });
        }
        Some((clause, guards))
    }

    /// `MATCH <scrutinee> WITH <arms>`, or, `under`, `MATCH <scrutinee> UNDER <union> WITH
    /// <arms>`: each arm typed with its `it`, the arms narrowed, and the kept arms' types spanned.
    pub(super) fn matched(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        under_union: bool,
    ) -> Result<Interval, ShapeError<'o>> {
        let scrutinee = self.part(level, &node.parts[1].value)?;
        // A guard compares an opaque scrutinee, which admits what an erasing type holds.
        if !under_union && crate::values::held_opaque(self.types, self.scratch, scrutinee) {
            let part = &node.parts[1].value;
            return Err(self.opaque_use(level, part, OpaqueUse::Guarded, node.source));
        }
        let clause = match under_union {
            true => self.declared(level, &node.parts[3].value),
            false => None,
        };
        self.armed(level, node, scrutinee, clause, under_union)
    }

    /// The arms of the `MATCH` `node` over a scrutinee of the static type `scrutinee`,
    /// under the union `clause` where `under_union`: each arm typed with its `it`, the arms
    /// narrowed, and the kept arms' types spanned.
    pub(super) fn armed(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        scrutinee: Interval,
        clause: Option<Parametric>,
        under_union: bool,
    ) -> Result<Interval, ShapeError<'o>> {
        let shape = self.chain[level].shape();
        let (types, scratch) = (self.types, self.scratch);
        let arms: BumpVec<'_, &'graph BodyShape<'graph>> = {
            let mut arms = BumpVec::new_in(scratch);
            arms.extend(arm_shapes(shape, node));
            arms
        };
        // Which arms run is a bit each of a word, so a `MATCH` has at most `MOST_KEPT` arms.
        if arms.len() > MOST_KEPT {
            return Err(ShapeError::TooManyArms {
                arms: arms.len(),
                at: node.source,
            });
        }
        // A clause that shows no variants was refused at load.
        let clause_read = match clause.filter(|_| under_union) {
            Some(union) => self.clause_of(union),
            None => Clause::Unread,
        };
        let mut reads = BumpVec::with_capacity_in(arms.len(), scratch);
        for arm in arms.iter() {
            let guard = arm.arm().expect("an arm knows it is one").guard;
            let (read, stamp) =
                self.read_arm(level, guard, scrutinee, under_union, clause_read, &arms);
            // The arm's site keeps its `it`'s interval and what the run re-stamps `it` at.
            let site = self.arm_site(level, arm);
            self.record_part(level, site, read.it);
            match stamp {
                Stamp::At(declared) => {
                    let rigid = judge::restamp(self, types, scratch, declared)
                        .map(|restamp| Answer::Restamps(restamp.how));
                    let segment = self.chain[level].shape().segment();
                    let scan = ScanSite::new(segment, site, SiteLayout::ArmRestamp, scratch);
                    if let Some(retype) = self.restamped(scan, declared, rigid) {
                        self.record_retype(level, site, retype);
                    }
                }
                Stamp::Represented => {
                    let how = Restamping::Represented;
                    let retype = Restamp {
                        how,
                        at: KType::ANY.into(),
                    };
                    self.record_retype(level, site, retype);
                }
                Stamp::Unread => {}
            }
            reads.push(read);
        }
        // Each arm typed as a block entered with its `it`.
        let tag = self.units.innermost();
        let mut typed = BumpVec::with_capacity_in(arms.len(), scratch);
        for (arm, read) in arms.iter().zip(reads.iter()) {
            let last = |pass: &mut Self, at: ChainLevel| Ok(pass.last_statement(at));
            let (last, popped) = self.inline(level, arm, Entering::Arm(read.it, tag), last)?;
            self.fold(level, &popped);
            typed.push(last.map_or_else(unknown, |last| self.leaving(arm, Entering::Plain, last)));
        }
        // A scrutinee that never arrives takes no arm.
        if self.never_arrives(&[scrutinee.upper]) {
            return Ok(Interval::point(KType::NEVER.into()));
        }
        let marks: &dyn Marks = &*self;
        // How each pair of arms ranks, decided where a binding does not decide it: the ranking
        // table the run reads where every pair is decided, else left to the run.
        let mut ranks = BumpVec::with_capacity_in(reads.len() * reads.len(), scratch);
        for a in 0..reads.len() {
            for b in 0..reads.len() {
                ranks.push(match a == b {
                    true => Some(false),
                    false => outranks(marks, types, scratch, &reads[a], &reads[b]),
                });
            }
        }
        let closed = ranks.iter().all(Option::is_some);
        let outranks = |a: usize, b: usize| ranks[a * reads.len() + b] == Some(true);
        let ranking = match closed {
            true => Elimination::Table(
                Table::laid(scratch, reads.len(), 1, |_, a, b| outranks(a, b), |_| false)
                    .expect("a table ranks every arm of a `MATCH`"),
            ),
            false => Elimination::Open,
        };
        // Which arms run is the question's decision, each ask answered by its door as it is
        // read, the answers kept for the question.
        let choice = self.arm_choice(scrutinee, clause, under_union, &reads);
        let mut answered = BumpVec::with_capacity_in(choice.layout.asks(), scratch);
        answered.resize(choice.layout.asks(), None);
        let mut open = false;
        let (taken, kept) = choice.kept(&mut AskedBy(|at: u16| {
            let at = usize::from(at);
            let answer = *answered[at].get_or_insert_with(|| self.arms_door(choice, at));
            open |= answer.is_none();
            answer
        }));
        let refusals = {
            let left = self.left_over(under_union, clause, scrutinee.upper, &reads);
            self.arms_refusals(level, node, choice, (scrutinee.upper, left), clause_read)
        };
        let kept = match (taken, kept) {
            (_, Ok(kept)) => kept,
            (SiteAnswer::Refused(at), Err(())) => {
                return Err(
                    refusals[usize::from(at)].expect("a `MATCH` refuses in a refusal's arm")
                );
            }
            (_, Err(())) => return Ok(Interval::point(KType::NEVER.into())),
        };
        if open {
            self.lay_arms(level, node, (choice, refusals), &answered);
        }
        let verdict = |at: MatchArm| match kept.always.contains(at) {
            true => Verdict::Always,
            false => Verdict::Maybe,
        };
        let arms = Arms {
            kept: self.lay.fill(kept.kept.len(), |at| {
                let at = kept.kept.iter().nth(at).expect("each kept arm is one");
                (at, verdict(at))
            }),
            ranking: match ranking {
                Elimination::Table(table) => Elimination::Table(table.relaid(self.lay)),
                Elimination::Open => Elimination::Open,
            },
            chosen: kept.chosen,
        };
        self.record_arms(level, self.node_site(level, node), arms);
        let armed = self.arms_type(choice, &typed);
        Ok(self.arriving(&[scrutinee.upper], armed))
    }

    /// Which of the arms read as `reads` run over a scrutinee of the static type `scrutinee`
    /// under the union `clause`, as a value: the asks the walk's verdicts and ranks read, in the
    /// walk's order, each arm by where its asks sit ([`ArmChoice`]).
    fn arm_choice(
        &self,
        scrutinee: Interval,
        clause: Option<Parametric>,
        under_union: bool,
        reads: &[Read<'graph>],
    ) -> ArmChoice<'p> {
        let (scratch, count) = (self.scratch, reads.len());
        let mut asks = BumpVec::new_in(scratch);
        // Whether a scrutinee holding a variable is `Never`: one that never arrives takes no arm.
        if judge::static_of(self.types, scrutinee.upper).is_none() {
            asks.push(Question::Same {
                a: scrutinee.upper.into(),
                b: DeclaredType::Type(Parametric::from(KType::NEVER)),
            });
        }
        let arriving = asks.len() as u16;
        // Under `WITH`, whether a binding makes the scrutinee opaque, which no guard compares.
        let opaque = (!under_union).then(|| {
            asks.push(Question::Under {
                a: Parametric::from(KType::ANY_VALUE),
                b: scrutinee.lower,
            });
            arriving
        });
        let covered = self.arms_admit(under_union, clause, reads).map(|admitted| {
            asks.push(Question::Satisfies {
                value: scrutinee,
                wanted: admitted,
            });
            asks.len() as u16 - 1
        });
        let mut guards = BumpVec::with_capacity_in(count, scratch);
        let mut typed = BumpVec::with_capacity_in(count, scratch);
        for read in reads {
            let guard = read.guard.kind();
            let (admits, may_always) = match (read.guard, read.admits) {
                (Guard::Default, _) => (clause, true),
                (Guard::Value(_), admits) => (admits, false),
                (_, admits) => (admits, true),
            };
            let mut never = None;
            let mut always = None;
            if let Some(wanted) = admits {
                never = Some(asks.len() as u16);
                asks.push(Question::NeverSatisfies {
                    value: scrutinee,
                    wanted,
                });
                if may_always {
                    always = Some(asks.len() as u16);
                    asks.push(Question::Fits {
                        a: scrutinee.upper.into(),
                        b: wanted.into(),
                    });
                }
            }
            let rank = match (guard, read.admits) {
                (GuardKind::Type, Some(admits)) => {
                    typed.push(admits);
                    Some(typed.len() as u16 - 1)
                }
                _ => None,
            };
            guards.push(GuardAsks {
                guard,
                never,
                always,
                rank,
            });
        }
        let layout = ArmsLayout {
            count: count as u16,
            arriving,
            opaque,
            covered,
            ranks: asks.len() as u16,
            ranked: typed.len() as u16,
        };
        ArmChoice {
            asks: asks.leak(),
            // A lone arm ranks against none.
            typed: match typed.len() > 1 {
                true => typed.leak(),
                false => &[],
            },
            layout,
            guards: guards.leak(),
        }
    }

    /// The union of what the arms read as `reads` admit whole, which a `MATCH`'s scrutinee lies
    /// under: under a union clause the union `clause`, whose labels the arms cover; else each type
    /// guard's type, `Bool` where both its values are guards, and `Null` where `null` is. `None`
    /// where a `_` arm of a `MATCH … WITH` admits the rest, and for a clause or a guard the load
    /// cannot read.
    fn arms_admit(
        &self,
        under_union: bool,
        clause: Option<Parametric>,
        reads: &[Read<'graph>],
    ) -> Option<Parametric> {
        if under_union {
            return clause;
        }
        let mut admitted = BumpVec::with_capacity_in(reads.len() + 2, self.scratch);
        let guards = |scalar| {
            (reads.iter()).any(|read| matches!(read.guard, Guard::Value(at) if at == scalar))
        };
        for read in reads {
            match read.guard {
                Guard::Default => return None,
                Guard::Type(_) => admitted.push(read.admits?),
                Guard::Value(_) | Guard::Label(_) => {}
            }
        }
        if guards(Scalar::Bool(true)) && guards(Scalar::Bool(false)) {
            admitted.push(KType::BOOL.into());
        }
        if guards(Scalar::Null) {
            admitted.push(KType::NULL.into());
        }
        Some(self.types.union_of(self.scratch, &admitted))
    }

    /// The members of the scrutinee's upper end `scrutinee` that no arm read as `reads` admits
    /// whole: all of it where each is admitted.
    fn left_over(
        &self,
        under_union: bool,
        clause: Option<Parametric>,
        scrutinee: Parametric,
        reads: &[Read<'graph>],
    ) -> Parametric {
        let (types, scratch) = (self.types, self.scratch);
        let (Some(admitted), TypeNode::Union { members }) = (
            self.arms_admit(under_union, clause, reads),
            judge::own_variable(types, scrutinee),
        ) else {
            return scrutinee;
        };
        let mut left = BumpVec::new_in(scratch);
        left.extend(members.iter().filter(|member| {
            let question = Question::Satisfies {
                value: Interval::point(*member),
                wanted: admitted,
            };
            judge::rigid(self, types, scratch, &question) != Some(Answer::Satisfiable)
        }));
        match left.is_empty() {
            true => scrutinee,
            false => types.union_of(scratch, &left),
        }
    }

    /// The union clause of the `MATCH … UNDER` `node` as its text spells it.
    fn clause_written(node: &KExpression<'_>) -> Option<AsWritten> {
        match node.parts.get(3)?.value {
            ExpressionPart::Type(name) => Some(AsWritten::Name(name)),
            ExpressionPart::Expression(node) | ExpressionPart::SigiledTypeExpr(node) => {
                Some(AsWritten::Source(node.source))
            }
            _ => None,
        }
    }

    /// The refusals of a binding that refuses the `MATCH` `node` laid out by `choice`, over a
    /// scrutinee whose upper end is `scrutinee`, `left` of it admitted by no arm, by arm as
    /// [`ArmsLayout::refusal`] names them, `None` at a `MATCH` arm's: no arm left, several ranked
    /// alike at each count, and guards over an opaque scrutinee.
    fn arms_refusals(
        &self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        choice: ArmChoice<'p>,
        (scrutinee, left): (Parametric, Parametric),
        clause: Clause,
    ) -> &'p [Option<ShapeError<'o>>] {
        let layout = choice.layout;
        self.scratch.fill(usize::from(layout.arms()), |arm| {
            Some(match layout.refusal(arm as u16)? {
                ArmsRefusal::NoAdmitting => ShapeError::NoAdmittingArm {
                    scrutinee: left,
                    union: clause.union(),
                    written: clause.union().and_then(|_| Self::clause_written(node)),
                    at: node.source,
                },
                ArmsRefusal::Ambiguous(count) => ShapeError::AmbiguousArms {
                    count,
                    scrutinee,
                    at: node.source,
                },
                ArmsRefusal::Opaque => {
                    let part = &node.parts[1].value;
                    self.opaque_use(level, part, OpaqueUse::Guarded, node.source)
                }
            })
        })
    }

    /// The answer to the ask at `at` of `choice` by the door the walk calls for it, marked where
    /// a binding decides it: each guard's verdict asks and each rank's order; any other ask's
    /// rigid answer.
    fn arms_door(&self, choice: ArmChoice<'p>, at: usize) -> Option<Answer> {
        let (types, scratch) = (self.types, self.scratch);
        match choice.ask(at as u16) {
            Question::NeverSatisfies { value, wanted } => {
                judge::never_satisfies_decided(self, types, scratch, value, wanted)
            }
            Question::Satisfies { value, wanted } => {
                judge::satisfies_decided(self, types, scratch, value, wanted)
            }
            Question::Fits { a, b } => {
                judge::fit_decided(self, types, scratch, a.ty, b).map(Answer::Bool)
            }
            Question::Under { a, b } if at >= usize::from(choice.layout.ranks) => {
                judge::under_decided(self, types, scratch, a, b).map(Answer::Bool)
            }
            question => judge::rigid(self, types, scratch, &question),
        }
    }

    /// Lay `choice`, which arms of the `MATCH` `node` of the shape at `level` run
    /// ([`SiteRule::ArmsRun`]), beside the refusals of a binding that refuses it, `refusals`
    /// ([`arms_refusals`](Self::arms_refusals)), each ask beside the answer its door gave where
    /// the decision read it (`answered`), else its rigid answer.
    fn lay_arms(
        &mut self,
        level: ChainLevel,
        node: &'graph KExpression<'graph>,
        (choice, refusals): (ArmChoice<'p>, &[Option<ShapeError<'o>>]),
        answered: &[Option<Option<Answer>>],
    ) {
        let (types, scratch, lay) = (self.types, self.scratch, self.lay);
        let guards = choice.guards;
        let asks = lay.fill(answered.len(), |at| {
            let question = choice.ask(at as u16);
            let rigid =
                answered[at].unwrap_or_else(|| judge::rigid(&*self, types, scratch, &question));
            SiteAsk {
                posed: Posed { question, rigid }.laid(lay),
                role: AskRole::Placed,
            }
        });
        let layout = choice.layout;
        let arms = lay.fill(usize::from(layout.arms()), |at| {
            match layout.match_arm_of(at as u16) {
                Some(arm) => Payload::Guard(guards[usize::from(arm.index())]),
                None => {
                    let refusal = refusals[at].expect("an arm past the `MATCH`'s refuses");
                    Payload::Refusal(resident(lay, refusal))
                }
            }
        });
        let question = SiteQuestion {
            segment: self.chain[level].shape().segment(),
            site: self.node_site(level, node),
            layout: SiteLayout::ArmsRun(choice.layout),
            asks,
            arms,
        };
        self.lay_question(question);
    }

    /// The type of arms typed as `typed`: each arm's type on what it does as every binding agrees
    /// (`choice`'s [`runs`](ArmChoice::runs)) — closed where they do, else a decided name per arm
    /// on [`Question::Arms`] — the plain union of the upper ends of those that may run, over the
    /// meet of their lower ends, so it is the same at load and under every binding. An arm that
    /// may run holding an opaque value makes the span opaque, exactly that union, where it runs.
    fn arms_type(&self, choice: ArmChoice<'p>, typed: &[Interval]) -> Interval {
        let (types, scratch) = (self.types, self.scratch);
        let (never, any) = (Parametric::from(KType::NEVER), Parametric::from(KType::ANY));
        let rigid = scratch.fill(choice.layout.asks(), |at| {
            judge::rigid(self, types, scratch, &choice.ask(at as u16))
        });
        let runs = choice.runs(&mut AskedBy(|ask: u16| rigid[usize::from(ask)]));
        let (mut lower, mut uppers) = (any, BumpVec::with_capacity_in(typed.len(), scratch));
        // Whether an opaque arm surely runs, and the questions deciding whether each other runs.
        let (mut opaque, mut opaque_where) = (false, BumpVec::new_in(scratch));
        for (arm, each) in choice.arms().zip(typed) {
            let held_opaque = opaque_arm(types, scratch, *each);
            let (low, up) = match runs.of(arm) {
                Some(Run::Never) => (any, never),
                Some(Run::May | Run::Selected) => {
                    opaque |= held_opaque;
                    (each.lower, each.upper)
                }
                None => {
                    let question = Question::Arms { choice, arm };
                    let decided = |arms: &[Parametric], undecided| {
                        judge::left_open(self, (question, arms), undecided)
                    };
                    let up = decided(&[never, each.upper, each.upper], each.upper);
                    if held_opaque {
                        opaque_where.push(question);
                        uppers.push(up);
                        continue;
                    }
                    (decided(&[any, each.lower, each.lower], never), up)
                }
            };
            lower = judge::met(self, types, scratch, lower, low).unwrap_or(never);
            uppers.push(up);
        }
        let upper = types.union_of(scratch, &uppers);
        if opaque {
            return Interval::point(upper);
        }
        // An opaque arm a binding decides makes the span opaque where it runs.
        for question in opaque_where {
            lower = judge::left_open(self, (question, &[lower, upper, upper]), never);
        }
        Interval { lower, upper }
    }

    /// How the arm guarded by `guard` reads a scrutinee of the static type `scrutinee` — under a
    /// union clause where `under_union`, read as `clause` — among `arms`, beside how the run
    /// re-stamps its `it`.
    fn read_arm(
        &self,
        level: ChainLevel,
        guard: Guard<'graph>,
        scrutinee: Interval,
        under_union: bool,
        clause: Clause,
        arms: &[&'graph BodyShape<'graph>],
    ) -> (Read<'graph>, Stamp) {
        let (types, scratch) = (self.types, self.scratch);
        let retyped = |declared: Option<Parametric>| match declared {
            Some(declared) => (
                judge::retyped(self, types, scratch, declared),
                Stamp::At(declared),
            ),
            None => (unknown(), Stamp::Unread),
        };
        let (admits, (it, retype)) = match guard {
            Guard::Type(quote) => {
                let admits = self.declared(level, quote);
                (admits, retyped(admits))
            }
            Guard::Value(scalar) => {
                let admits: Parametric = scalar_type(scalar).into();
                (Some(admits), (Interval::point(admits), Stamp::Unread))
            }
            Guard::Label(label) => match clause {
                // The scrutinee's application read where its static type shows one, and the
                // family's bounds where it does not.
                Clause::Family(union) if let Some(it) = self.family_read(label, scrutinee) => {
                    (variant_named(types, union, label), (it, Stamp::Represented))
                }
                Clause::Shown(union) | Clause::Family(union) => {
                    let variant = variant_named(types, union, label);
                    let payload = variant.and_then(|variant| payload_of(types, scratch, variant));
                    (variant, retyped(payload))
                }
                // A union declared over names: the variant and its payload a binding seals.
                Clause::Declared(union) => {
                    let operand = [DeclaredType::Type(union)];
                    let read = |rule| {
                        let Ok(read) = judge::ruled_one(self, types, scratch, rule, &operand);
                        read
                    };
                    (
                        read(Rule::Variant(label)),
                        retyped(read(Rule::Payload(label))),
                    )
                }
                Clause::Unread => (None, retyped(None)),
            },
            Guard::Default => {
                let it = match (under_union, clause) {
                    (false, _) => scrutinee,
                    (true, Clause::Shown(union) | Clause::Family(union)) => {
                        self.uncovered_payload(union, arms)
                    }
                    (true, Clause::Declared(union)) => self.uncovered_declared(union, arms),
                    (true, Clause::Unread) => unknown(),
                };
                (None, (it, Stamp::Unread))
            }
        };
        (Read { guard, admits, it }, retype)
    }

    /// How the load reads the `MATCH … UNDER` clause `union`: a bare family's, a union's its text
    /// shows, or one declared over run-bound names.
    fn clause_of(&self, union: Parametric) -> Clause {
        match variants(self.types, union) {
            Some(_) if bare_family(self.types, union) => Clause::Family(union),
            Some(_) => Clause::Shown(union),
            None if self.shown_variants(union).is_some() => Clause::Declared(union),
            None => Clause::Unread,
        }
    }

    /// The `it` of the arm labelled `label` under a bare family clause, read off the scrutinee's
    /// static type `scrutinee`: the payload of the application its upper end is, or of the member
    /// `label` names where it is a union of applications, retyped as a parameter is, and `Never`
    /// where no such member is. It is exact only where the lower end is that same application, so
    /// the scrutinee carries exactly it: a wider application admits payloads a narrower one's
    /// lies under. `None` — the family's bounds
    /// — where the upper end shows no application (the bare family, an erasing type) or the
    /// payload is erased.
    fn family_read(&self, label: Symbol, scrutinee: Interval) -> Option<Interval> {
        let (types, scratch, upper) = (self.types, self.scratch, scrutinee.upper);
        let applied = |variant: Parametric| applied_variant(types, variant);
        let never = Interval::point(KType::NEVER.into());
        // The application the label reads, where the load shows one, and its payload.
        let (member, payload) = if applied(upper) {
            if variant_label(types, upper) != Some(label) {
                return Some(never);
            }
            (Some(upper), payload_of(types, scratch, upper)?)
        } else if variants(types, upper).is_some() {
            let Some(variant) = variant_named(types, upper, label) else {
                return Some(never);
            };
            if !applied(variant) {
                return None;
            }
            (Some(variant), payload_of(types, scratch, variant)?)
        } else if self.shown_variants(upper).is_some() {
            // A union declared over run-bound names: the payload a binding seals.
            let operand = [DeclaredType::Type(upper)];
            let rule = Rule::Payload(label);
            let Ok(payload) = judge::ruled_one(self, types, scratch, rule, &operand);
            (None, payload?)
        } else {
            return None;
        };
        let it = judge::retyped(self, types, scratch, payload);
        if crate::values::held_opaque(types, scratch, it) {
            return None;
        }
        Some(match member == Some(scrutinee.lower) {
            true => it,
            false => Interval {
                lower: KType::NEVER.into(),
                upper: it.upper,
            },
        })
    }

    /// The payload a `_` arm under the union `union` binds: at most the union of the
    /// representations of the variants no label among `arms` names.
    fn uncovered_payload(&self, union: Parametric, arms: &[&'graph BodyShape<'graph>]) -> Interval {
        let (types, scratch) = (self.types, self.scratch);
        let labels = |variant: Parametric| {
            let label = variant_label(types, variant);
            arms.iter().any(|arm| {
                matches!(arm.arm().map(|arm| arm.guard), Some(Guard::Label(named))
                    if Some(named) == label)
            })
        };
        let mut payloads = BumpVec::new_in(scratch);
        for variant in variants(types, union).into_iter().flatten() {
            if labels(variant) {
                continue;
            }
            match payload_of(types, scratch, variant) {
                Some(payload) => payloads.push(payload),
                None => return unknown(),
            }
        }
        under(types.union_of(scratch, &payloads))
    }

    /// The payload a `_` arm under `union`, a union declared over run-bound names, binds: the
    /// derived name a binding reads the variants no label among `arms` names through
    /// ([`Rule::Uncovered`]).
    fn uncovered_declared(
        &self,
        union: Parametric,
        arms: &[&'graph BodyShape<'graph>],
    ) -> Interval {
        let (types, scratch) = (self.types, self.scratch);
        let mut operands = BumpVec::with_capacity_in(arms.len() + 1, scratch);
        operands.push(DeclaredType::Type(union));
        for arm in arms {
            if let Some(Guard::Label(label)) = arm.arm().map(|arm| arm.guard) {
                let operand = [DeclaredType::Type(union)];
                let Ok(variant) =
                    judge::ruled_one(self, types, scratch, Rule::Variant(label), &operand);
                operands.push(DeclaredType::Type(variant.unwrap_or(KType::ANY.into())));
            }
        }
        let undecided = [KType::NEVER.into(), KType::ANY.into()];
        match judge::ruled(
            self,
            types,
            scratch,
            (Rule::Uncovered, &operands),
            &undecided,
        ) {
            Some([lower, upper]) => Interval {
                lower: *lower,
                upper: *upper,
            },
            _ => unknown(),
        }
    }

    /// The variants the `MATCH … UNDER` clause `clause` shows, each beside its label: a union's
    /// members, each written over the names it reads, or a union declared over run-bound names'
    /// variants, each the derived name a binding seals it at. `None` where it shows none, as a
    /// bare run-bound name does.
    pub(super) fn shown_variants(
        &self,
        clause: Parametric,
    ) -> Option<BumpVec<'p, (Option<Symbol>, Parametric)>> {
        let (types, scratch) = (self.types, self.scratch);
        if let Some(members) = variants(types, clause) {
            let mut shown = BumpVec::new_in(scratch);
            shown.extend(members.map(|member| (variant_label(types, member), member)));
            return Some(shown);
        }
        let declared = judge::declared(self, types, clause)?;
        let mut shown = BumpVec::new_in(scratch);
        for label in declared.variants()? {
            let operand = [DeclaredType::Type(clause)];
            let Ok(variant) =
                judge::ruled_one(self, types, scratch, Rule::Variant(label), &operand);
            shown.push((Some(label), variant.unwrap_or(KType::ANY.into())));
        }
        Some(shown)
    }

    /// The site of the arm `arm` in the shape at `level`.
    fn arm_site(&self, level: ChainLevel, arm: &BodyShape<'graph>) -> crate::scope::Site {
        (self.chain[level].shape().nesting(arm.segment())).expect("an arm is nested in its shape")
    }
}

/// What the load reads of a `MATCH … UNDER`'s union clause.
#[derive(Clone, Copy)]
enum Clause {
    /// A family union with nothing applied, `UNDER Option`: each arm's `it` read off the
    /// scrutinee's static type where it shows an application.
    Family(Parametric),
    /// A union, its variants those its text shows, each written over the names it reads.
    Shown(Parametric),
    /// A union declared over run-bound names, its variants its declaration's.
    Declared(Parametric),
    /// A clause the load does not read: none, or one past a quote's chain.
    Unread,
}

impl Clause {
    /// The union clause a refusal names.
    fn union(self) -> Option<Parametric> {
        match self {
            Clause::Family(union) | Clause::Shown(union) | Clause::Declared(union) => Some(union),
            Clause::Unread => None,
        }
    }
}

/// How the run re-stamps an arm's `it`, as the walk reads it.
#[derive(Clone, Copy)]
enum Stamp {
    /// At this declared type, as a parameter is re-stamped at its own.
    At(Parametric),
    /// At the representation of the variant application the scrutinee carries.
    Represented,
    /// As the run finds it: no type the load reads.
    Unread,
}

/// The type a value guard's scalar is.
fn scalar_type(scalar: Scalar<'_>) -> KType {
    match scalar {
        Scalar::Number(_) => KType::NUMBER,
        Scalar::Str(_) => KType::STR,
        Scalar::Bool(_) => KType::BOOL,
        Scalar::Null => KType::NULL,
    }
}

/// Whether the arm read `a` strictly outranks `b` ([`guard_outranks`]).
fn outranks(
    marks: &dyn Marks,
    types: &crate::values::Chain<'_, '_, '_, '_>,
    scratch: crate::memory::BumpAllocator<'_>,
    a: &Read<'_>,
    b: &Read<'_>,
) -> Option<bool> {
    let (Guard::Type(_), Guard::Type(_), Some(x), Some(y)) = (a.guard, b.guard, a.admits, b.admits)
    else {
        // No other pair ranks by its types.
        return Some(guard_outranks(
            types,
            scratch,
            (a.guard.kind(), None),
            (b.guard.kind(), None),
        ));
    };
    if let (Some(x), Some(y)) = (judge::static_of(types, x), judge::static_of(types, y)) {
        return Some(guard_outranks(
            types,
            scratch,
            (a.guard.kind(), Some(x)),
            (b.guard.kind(), Some(y)),
        ));
    }
    // A type guard outranks one it lies strictly under: the order both ways.
    match judge::under_decided(marks, types, scratch, x, y)? {
        false => Some(false),
        true => Some(!judge::under_decided(marks, types, scratch, y, x)?),
    }
}

/// Whether an arm typed `typed` holds an opaque value ([`held_opaque`](crate::values::held_opaque))
/// where it arrives.
fn opaque_arm(
    types: &crate::values::Chain<'_, '_, '_, '_>,
    scratch: crate::memory::BumpAllocator<'_>,
    typed: Interval,
) -> bool {
    typed.upper != KType::NEVER.into() && crate::values::held_opaque(types, scratch, typed)
}

/// The static types `typed` spanned — an `EVAL … EXCEPT`'s code's beside its block's: the plain union of their
/// upper ends, over the meet of their lower ends through the meet rule ([`judge::met`]), so it is
/// the same at load and under every binding; exactly that union, opaque, where one holds an opaque
/// value.
pub(super) fn spanned<U>(
    marks: &dyn Derives<Unwalked = U>,
    types: &crate::values::Chain<'_, '_, '_, '_>,
    scratch: crate::memory::BumpAllocator<'_>,
    typed: &[Interval],
) -> Interval {
    let mut uppers = BumpVec::with_capacity_in(typed.len(), scratch);
    uppers.extend(typed.iter().map(|each| each.upper));
    let upper = types.union_of(scratch, &uppers);
    if typed.iter().any(|each| opaque_arm(types, scratch, *each)) {
        return Interval::point(upper);
    }
    let never = Parametric::from(KType::NEVER);
    let mut lower = Parametric::from(KType::ANY);
    for each in typed {
        lower = judge::met(marks, types, scratch, lower, each.lower).unwrap_or(never);
    }
    Interval { lower, upper }
}
