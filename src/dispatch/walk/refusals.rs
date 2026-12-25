//! The walk's **refusal chains**: a scan rule whose arms are refusals ([`Refusals`]), made
//! through the one scan builder ([`ScanSite`]) — a chain whose asks each refuse the site or not,
//! the first that refuses deciding, and a hold's or a view's question, which may also settle.
//!
//! The walk pushes each ask beside the answer of the door it calls there and takes its refusal,
//! and any other outcome, from the decision, never from a door of its own: so the walk and the
//! stored question decide alike by construction. Each arm is a refusal's template, worded as the
//! walk refuses; a binding refuses in the same words with its content written in.

use crate::elaborate::judge;
use crate::memory::{BumpAllocator, BumpVec, resident};
#[cfg(test)]
use crate::scope::free_variables;
use crate::scope::{
    Answer, AskRole, Payload, Question, Restamp, ScanSite, Segment, ShapeError, Site, SiteAnswer,
    SiteLayout, Store, restamping,
};
use crate::type_lattice::{DeclaredType, KType, Parametric};

use super::{ChainLevel, Pass};

/// A refusal chain's question as the walk asks it: the scan builder, beside each arm's refusal.
pub(super) struct Refusals<'x, 'p, 'o> {
    scan: ScanSite<'x, 'p>,
    refusals: BumpVec<'x, ShapeError<'o>>,
}

impl<'x, 'p, 'o> Refusals<'x, 'p, 'o> {
    pub(super) fn new(
        segment: Segment,
        site: Site,
        layout: SiteLayout,
        scratch: BumpAllocator<'x>,
    ) -> Self {
        Refusals {
            scan: ScanSite::new(segment, site, layout, scratch),
            refusals: BumpVec::new_in(scratch),
        }
    }

    /// Push `question`, asked for the role `role` names with the arm of `refusal`, beside
    /// `rigid`, its door's answer: `refusal` where this ask decides the site refused.
    pub(super) fn refuses(
        &mut self,
        role: fn(u16) -> AskRole,
        question: Question<'p>,
        rigid: Option<Answer>,
        refusal: ShapeError<'o>,
    ) -> Result<(), ShapeError<'o>> {
        let arm = self.arm(refusal);
        self.refuses_in(role(arm), question, rigid)
    }

    /// Push `question`, asked for `role`, which names an arm already reserved, beside `rigid`:
    /// that arm's refusal where this ask decides the site refused.
    pub(super) fn refuses_in(
        &mut self,
        role: AskRole,
        question: Question<'p>,
        rigid: Option<Answer>,
    ) -> Result<(), ShapeError<'o>> {
        match self.scan.ask(role, question, rigid) {
            Some(SiteAnswer::Refused(at)) => Err(self.refusals[usize::from(at)]),
            _ => Ok(()),
        }
    }

    /// Push an ask that refuses in no arm of its own, beside its door's answer `rigid`: the
    /// decision, where it takes one.
    pub(super) fn ask(
        &mut self,
        role: AskRole,
        question: Question<'p>,
        rigid: Option<Answer>,
    ) -> Option<SiteAnswer> {
        self.scan.ask(role, question, rigid)
    }

    /// Reserve an arm refusing in `refusal`'s words, returning its index.
    pub(super) fn arm(&mut self, refusal: ShapeError<'o>) -> u16 {
        self.refusals.push(refusal);
        self.scan.arm()
    }

    /// Whether an ask has taken the decision, so a door the walk calls only where none has is
    /// not called.
    pub(super) fn decided(&self) -> bool {
        self.scan.decided()
    }

    /// The builder, to push asks a helper shared with another rule pushes.
    pub(super) fn scan(&mut self) -> &mut ScanSite<'x, 'p> {
        &mut self.scan
    }
}

impl<'p, 'o: 'p, 'x, 'graph: 'o + 'p, 'tier: 'o, 'pair, 'reg, S: Store<'o>>
    Pass<'p, 'o, 'x, 'graph, 'tier, 'pair, 'reg, S>
{
    /// Ask of each of `uppers` without a static type whether it is `Never`: where one is, a value
    /// never arrives, and the site runs nothing and refuses nothing.
    pub(super) fn scan_arrives(&self, scan: &mut ScanSite<'_, 'p>, uppers: &[Parametric]) {
        let never = DeclaredType::Type(Parametric::from(KType::NEVER));
        for upper in uppers {
            if judge::static_of(self.types, *upper).is_some() {
                continue;
            }
            let question = Question::Same {
                a: (*upper).into(),
                b: never,
            };
            let rigid = judge::rigid(self, self.types, self.scratch, &question);
            scan.ask(AskRole::Arrives, question, rigid);
        }
    }

    /// Count each check of `question` that only a binding of `FOR ALL` names decides
    /// ([`LoadCounts::decided_by_names`](super::LoadCounts)): the load settles every such check.
    #[cfg(test)]
    pub(super) fn tally_names(&self, question: &crate::scope::SiteQuestion<'o>) {
        for ask in question.asks {
            let checks = matches!(
                ask.role,
                AskRole::LaysOut
                    | AskRole::Check { .. }
                    | AskRole::Defined { .. }
                    | AskRole::Declared { .. }
                    | AskRole::Unsatisfiable { .. }
                    | AskRole::DeclaredModule { .. }
                    | AskRole::Verdict
            );
            let asked = &ask.posed.question;
            if !checks || judge::rigid(self, self.types, self.scratch, asked).is_some() {
                continue;
            }
            let (mut names, mut alone) = (0, true);
            asked.each_type(&mut |ty| {
                for variable in free_variables(self.types, self.scratch, ty) {
                    self.each_unknown_of(question.segment, variable, &mut |unknown| {
                        names += 1;
                        alone &= self.shapes.quantified(unknown);
                    });
                }
            });
            super::count(|counts| counts.decided_by_names += usize::from(alone && names > 0));
        }
    }

    /// Lay `chain`'s question where its decision read an ask with no rigid answer, its arms the
    /// refusals as worded.
    pub(super) fn lay_refusals(&mut self, chain: Refusals<'_, 'p, 'o>) {
        // A chain's asks each refuse as they are pushed, so its decision is no refusal.
        let _ = self.lay_scanned(chain);
    }

    /// [`lay_refusals`](Self::lay_refusals), taking the decision: its refusal, as worded, or the
    /// outcome it reaches.
    pub(super) fn lay_scanned(
        &mut self,
        chain: Refusals<'_, 'p, 'o>,
    ) -> Result<SiteAnswer, ShapeError<'o>> {
        let lay = self.lay;
        let Refusals { scan, refusals } = chain;
        let (decided, laid) = scan.finish(lay, |at| {
            Payload::Refusal(resident(lay, refusals[usize::from(at)]))
        });
        if let Some(question) = laid {
            #[cfg(test)]
            self.tally_names(&question);
            self.lay_question(question);
        }
        match decided {
            SiteAnswer::Refused(at) => Err(refusals[usize::from(at)]),
            decided => Ok(decided),
        }
    }

    /// Push the ask how a retype to `declared` re-stamps, beside `rigid`, onto `scan`, a restamp
    /// rule's question, and lay it where its decision read an ask with no rigid answer, its arms
    /// each class's re-stamp: the re-stamp the decision takes.
    pub(super) fn restamped(
        &mut self,
        mut scan: ScanSite<'_, 'p>,
        declared: Parametric,
        rigid: Option<Answer>,
    ) -> Option<Restamp> {
        let question = Question::Restamp { declared };
        for _ in 0..question.answer_count() {
            scan.arm();
        }
        scan.ask(AskRole::Restamp, question, rigid);
        let restamp = |arm| Restamp {
            how: restamping(arm),
            at: declared,
        };
        let (decided, laid) = scan.finish(self.lay, |arm| Payload::Restamp(restamp(arm)));
        if let Some(question) = laid {
            self.lay_question(question);
        }
        match decided {
            SiteAnswer::Arm(arm) => Some(restamp(arm)),
            _ => None,
        }
    }

    /// A refusal chain at `site` of the shape at `level`.
    pub(super) fn refusals(
        &self,
        level: ChainLevel,
        site: Site,
        layout: SiteLayout,
    ) -> Refusals<'p, 'p, 'o> {
        let segment = self.chain[level].shape().segment();
        Refusals::new(segment, site, layout, self.scratch)
    }
}
