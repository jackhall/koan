//! The one way to make a scan rule's question ([`ScanSite`]), and the decision such a question
//! takes ([`scanned`]).
//!
//! A scan rule decides by reading its asks in the order the walk asks them, each once, stopping
//! at the first that decides: what each ask is asked for is its [`AskRole`], never its question's
//! shape. The walk pushes each ask beside the answer of the door it calls there, and the same
//! fold [`decide`](super::decide) runs over a laid question's asks decides as they arrive, so the
//! outcome the walk takes and the one a binding takes come from one function. A refusing ask
//! names the arm of its refusal, reserved with [`ScanSite::arm`] before the ask is pushed.

use crate::memory::{BumpAllocator, BumpVec, Lays, collect};

use crate::type_lattice::{KKind, Verdict};

use super::super::question::{Answer, Posed, Question, restamp_arm};
use super::super::shape::{Segment, Site};
use super::{AskRole, Asks, Payload, SiteAnswer, SiteAsk, SiteLayout, SiteQuestion};

/// The fixed arms of a contribution question and a call by name's.
pub struct Contributing;

impl Contributing {
    /// The contributions as laid.
    pub const CONTRIBUTIONS: u16 = 0;
    /// The type of a call that never runs: an argument never arrives.
    pub const NEVER: u16 = 1;
    /// A call by name's `CallNeverSatisfied`.
    pub const NEVER_CALLED: u16 = 2;
}

/// The fixed arm of an instance wanted at a function type.
pub struct InstanceArms;

impl InstanceArms {
    /// The instance the load makes.
    pub const INSTANCE: u16 = 0;
}

/// The state a scan rule's decision keeps between its asks.
#[derive(Default)]
struct Scan {
    /// Whether a `Kind` ask found a module's kind.
    module: bool,
    /// A `Fits` ask's answer.
    fits: Option<Answer>,
    /// An `OpenAny` ask's yes, awaiting its `OpenPoint` ask.
    upper_any: bool,
    /// Whether an argument a solve reads is unknown.
    open: bool,
    /// A `Noted` ask's arm, where it found the value opaque.
    noted: Option<u16>,
}

impl Scan {
    /// The decision `answer` to an ask asked for `role` takes, where it takes one. A hold's retype
    /// refuses nothing: where its hold refuses, it re-stamps nothing.
    fn step(
        &mut self,
        layout: SiteLayout,
        role: AskRole,
        answer: Option<Answer>,
    ) -> Option<SiteAnswer> {
        let decided = self.read(layout, role, answer);
        match (layout, decided) {
            (SiteLayout::HoldRetype, Some(SiteAnswer::Refused(_))) => Some(SiteAnswer::Undecided),
            _ => decided,
        }
    }

    fn read(
        &mut self,
        layout: SiteLayout,
        role: AskRole,
        answer: Option<Answer>,
    ) -> Option<SiteAnswer> {
        let yes = answer == Some(Answer::Bool(true));
        let no = answer == Some(Answer::Bool(false));
        let refused = |holds: bool, refusal: u16| holds.then_some(SiteAnswer::Refused(refusal));
        // A kind no signature's settles a view nothing; a hold's retype reads it for a module.
        let kind = |scan: &mut Self, bound| {
            let kind = match answer {
                Some(Answer::Kind(kind)) => kind,
                _ => bound,
            };
            scan.module = kind == KKind::Signature;
            (layout == SiteLayout::View && !scan.module).then_some(SiteAnswer::Bool(false))
        };
        match role {
            // An operand that never arrives runs nothing, so refuses nothing after it, and a
            // hold or view of it settles nothing.
            AskRole::Arrives => yes.then_some(match layout {
                SiteLayout::Hold | SiteLayout::View => SiteAnswer::Bool(false),
                SiteLayout::Contribution | SiteLayout::ByName => {
                    SiteAnswer::Arm(Contributing::NEVER)
                }
                _ => SiteAnswer::Undecided,
            }),
            // An undecided upper end is no `Any`; an undecided point with one is no point.
            AskRole::OpenAny => {
                self.upper_any = yes;
                None
            }
            AskRole::OpenPoint => {
                self.open |= std::mem::take(&mut self.upper_any) && !yes;
                None
            }
            AskRole::LaysOut => refused(no, Contributing::NEVER_CALLED),
            AskRole::Check { when, refusal } => {
                refused(answer == Some(Answer::Bool(when)), refusal)
            }
            AskRole::Defined { refusal }
            | AskRole::Declared { refusal }
            | AskRole::Rests { refusal }
            | AskRole::DeclaredModule { refusal } => refused(no, refusal),
            AskRole::Repeats { refusal } => refused(yes, refusal),
            AskRole::Unsatisfiable { refusal } => {
                refused(answer == Some(Answer::Never), self.noted.unwrap_or(refusal))
            }
            AskRole::Opaque { refusal } => refused(yes, refusal),
            AskRole::Noted { noted } => {
                self.noted = yes.then_some(noted);
                None
            }
            AskRole::Overlaps => match answer {
                Some(Answer::Overlaps(Some(at))) => Some(SiteAnswer::Refused(at)),
                _ => None,
            },
            AskRole::Kind { bound } | AskRole::DeclaredKind { bound } => kind(self, bound),
            AskRole::Exact { refusal } => match layout {
                SiteLayout::HoldRetype => (yes && self.module).then_some(SiteAnswer::Undecided),
                SiteLayout::MemberRetype => (!yes).then_some(SiteAnswer::Undecided),
                _ => refusal.and_then(|refusal| {
                    refused(yes && self.fits == Some(Answer::Bool(false)), refusal)
                }),
            },
            AskRole::Fits => {
                self.fits = answer;
                (layout == SiteLayout::Hold).then_some(SiteAnswer::Bool(yes))
            }
            AskRole::Restamp => Some(match answer {
                Some(Answer::Restamps(how)) => SiteAnswer::Arm(restamp_arm(how)),
                _ => SiteAnswer::Undecided,
            }),
            // A call by name has its callee take everything its argument may hold.
            AskRole::Verdict => match (layout, answer) {
                (SiteLayout::ByName, Some(Answer::Verdict(Verdict::Never | Verdict::Maybe))) => {
                    Some(SiteAnswer::Refused(Contributing::NEVER_CALLED))
                }
                (SiteLayout::ByName, _) => None,
                _ => (answer == Some(Answer::Verdict(Verdict::Never)))
                    .then_some(SiteAnswer::Undecided),
            },
            AskRole::Placed => {
                unreachable!("{layout:?} reads no ask asked for {role:?}")
            }
        }
    }

    /// The decision where no ask took one.
    fn end(&self, layout: SiteLayout) -> SiteAnswer {
        match layout {
            SiteLayout::InstanceAtFunction => SiteAnswer::Arm(InstanceArms::INSTANCE),
            SiteLayout::View => SiteAnswer::Bool(self.fits == Some(Answer::Bool(true))),
            // An unknown argument a solve reads leaves the selection or the solve to the call.
            SiteLayout::Contribution | SiteLayout::ByName => match self.open {
                true => SiteAnswer::Undecided,
                false => SiteAnswer::Arm(Contributing::CONTRIBUTIONS),
            },
            _ => SiteAnswer::Undecided,
        }
    }
}

/// A scan rule's decision over a laid question's `laid` asks, each answered by `asks` only where
/// the answers before it leave it needed.
pub(super) fn scanned(layout: SiteLayout, laid: &[SiteAsk<'_>], asks: &mut dyn Asks) -> SiteAnswer {
    let mut scan = Scan::default();
    for (index, ask) in (0..).zip(laid) {
        if let Some(decided) = scan.step(layout, ask.role, asks.ask(index)) {
            return decided;
        }
    }
    scan.end(layout)
}

/// A scan rule's question as the walk makes it: arms reserved and asks pushed in the walk's order,
/// each ask beside its rigid answer at the load, the rule's decision folded as they arrive.
pub struct ScanSite<'x, 'q> {
    segment: Segment,
    site: Site,
    layout: SiteLayout,
    asks: BumpVec<'x, SiteAsk<'q>>,
    arms: u16,
    scan: Scan,
    /// The decision, once an ask took one.
    decided: Option<SiteAnswer>,
    /// Whether the decision read an ask with no rigid answer, and whether any ask has none.
    read_open: bool,
    any_open: bool,
}

impl<'x, 'q> ScanSite<'x, 'q> {
    pub fn new(
        segment: Segment,
        site: Site,
        layout: SiteLayout,
        scratch: BumpAllocator<'x>,
    ) -> Self {
        ScanSite {
            segment,
            site,
            layout,
            asks: BumpVec::new_in(scratch),
            arms: 0,
            scan: Scan::default(),
            decided: None,
            read_open: false,
            any_open: false,
        }
    }

    /// Reserve the next arm, returning its index: its payload is supplied at
    /// [`finish`](Self::finish).
    pub fn arm(&mut self) -> u16 {
        self.arms += 1;
        self.arms - 1
    }

    /// Whether no ask is pushed.
    pub fn is_empty(&self) -> bool {
        self.asks.is_empty()
    }

    /// Whether an ask has taken the decision: asks pushed past it are laid, never read.
    pub fn decided(&self) -> bool {
        self.decided.is_some()
    }

    /// The decision an ask has taken, where one has.
    pub fn decision(&self) -> Option<SiteAnswer> {
        self.decided
    }

    /// Push the ask `question`, asked for `role`, beside `rigid`, its door's answer at the load:
    /// the decision, where this ask takes it. An ask past the decision is laid, never read.
    pub fn ask(
        &mut self,
        role: AskRole,
        question: Question<'q>,
        rigid: Option<Answer>,
    ) -> Option<SiteAnswer> {
        self.asks.push(SiteAsk {
            posed: Posed { question, rigid },
            role,
        });
        self.any_open |= rigid.is_none();
        if self.decided.is_some() {
            return None;
        }
        self.read_open |= rigid.is_none();
        self.decided = self.scan.step(self.layout, role, rigid);
        self.decided
    }

    /// The decision over the rigid answers, beside the question to lay where the rule lays one:
    /// each arm's payload is `arms` of its index, laid only then.
    pub fn finish<'a>(
        self,
        lay: impl Lays<'a>,
        mut arms: impl FnMut(u16) -> Payload<'a>,
    ) -> (SiteAnswer, Option<SiteQuestion<'a>>) {
        let decided = self.decided.unwrap_or_else(|| self.scan.end(self.layout));
        if !self.layout.lays(self.read_open, self.any_open) {
            return (decided, None);
        }
        let question = SiteQuestion {
            segment: self.segment,
            site: self.site,
            layout: self.layout,
            asks: collect(lay, self.asks.iter().map(|ask| ask.laid(lay))),
            arms: lay.fill(usize::from(self.arms), |at| arms(at as u16)),
        };
        (decided, Some(question))
    }
}
