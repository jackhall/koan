//! The **stored site question**: a rule the walk decides at a site, laid whole in the record of
//! the unit that owns the site, so a binding decides it again with no walk
//! ([design/binding-graph.md](../../design/binding-graph.md)).
//!
//! A rule's decision is split four ways: its **asks**, the [`Question`]s it may ask, written over
//! names; a **decision function**, [`decide`], from the asks' answers to its outcome, a
//! [`SiteAnswer`] that holds no type; and one **payload** per outcome, what the outcome writes,
//! laid at the load over names. The walk decides at the load with each ask answered rigidly by its
//! door, and a binding decides with each ask answered under it, by the same function, so the two
//! cannot drift. The decision builds no type and reads no binding: every type an outcome needs is
//! its payload's, written over names and applied with the binding written in where it is read.
//! A refusal is a payload too, a [`ShapeError`] template over names a reader words with the
//! binding written in: [`SiteAnswer::Refused`] names its arm, chosen in the words the walk would
//! refuse in under that binding.
//!
//! A use's selection is also kept as a value, [`Selection`], beside the call's type and its
//! content tree's call: what each candidate does at the call ([`Selection::runs`]) is read from
//! the same decision under every answer an undecided ask may give, so the call's type and the
//! candidate a binding unfolds follow the selection the walk takes.
//!
//! A site whose question the walk does not lay, every ask answered rigidly, decides alike at
//! every binding: its readers keep the load's record.

mod build;
mod members;

pub use build::{Contributing, InstanceArms, ScanSite};

pub(in crate::scope) use members::member;
pub use members::{
    Asked, AskedCounter, ListPosition, MOST_KEPT, MatchArm, Member, Members, Minting,
};

use crate::memory::{BumpAllocator, BumpVec, Lays, collect};
use crate::type_lattice::{DeclaredType, KKind, KType, Parametric, PathClass, Verdict};
use crate::values::digest::DigestHasher;
use crate::values::{Chain, Restamping};

use super::keyed::KeyedEntry;
use super::question::{Answer, Posed, Question, Substitute, answer_fed, parametric};
use super::records::{Fixed, Restamp};
use super::rigid::{NoNames, rigid_answer};
use super::runs::{GuardKind, Run};
use super::shape::{Segment, ShapeError, Site, Target};
use super::tree::Tree;
use super::typed::{CandidateRoute, Contribution, Shaped, StaticInstance};

/// A rule decided at `site` of `segment`'s body, beside its asks and the payload of each outcome.
#[derive(Clone, Copy, Debug)]
pub struct SiteQuestion<'a> {
    pub segment: Segment,
    pub site: Site,
    /// The rule's layout: which rule it is, and where its fixed arms and placed asks sit.
    pub layout: SiteLayout,
    /// What the rule may ask, by index, each beside its door's rigid answer at the load and what
    /// it is asked for: [`decide`] asks an index only where the answers before it leave it
    /// needed.
    pub asks: &'a [SiteAsk<'a>],
    /// Each outcome's payload, by the index its [`SiteAnswer`] names.
    pub arms: &'a [Payload<'a>],
}

impl SiteQuestion<'_> {
    /// The rule the question decides.
    pub fn rule(&self) -> SiteRule {
        self.layout.rule()
    }

    /// Hand `each` every type the question names: its asks', and its payloads', over names.
    pub fn each_type(&self, each: &mut dyn FnMut(DeclaredType<Parametric>)) {
        for ask in self.asks {
            ask.posed.question.each_type(each);
        }
        for arm in self.arms {
            arm.each_type(each);
        }
    }
}

impl Payload<'_> {
    /// Hand `each` every type the payload names, over names.
    pub fn each_type(&self, each: &mut dyn FnMut(DeclaredType<Parametric>)) {
        use super::record_types::Named;
        match self {
            Payload::Candidate { candidate, passes } => {
                for point in candidate.points.into_iter().flatten() {
                    each(point.upper.into());
                }
                let passed = (passes.iter()).flat_map(|passes| passes.slots.iter());
                for (_, passing) in passed {
                    match passing {
                        Passing::Fixed(fixed) => fixed.each_type(&mut |kt: KType| each(kt.into())),
                        Passing::Type(ty) => each((*ty).into()),
                        Passing::Module(tree) => super::record_types::tree_types(tree, each),
                        Passing::Point(_) => {}
                    }
                }
            }
            Payload::Restamp(restamp) => restamp.each_named(each),
            Payload::Type(ty) => each(*ty),
            Payload::Contributions(contributions) => contributions.each_named(each),
            Payload::Instance(instance) => instance.each_named(each),
            Payload::Refusal(refusal) => refusal.each_named(each),
            Payload::Guard(_) => {}
        }
    }
}

impl KeyedEntry for SiteQuestion<'_> {
    type Key = (Segment, Site, SiteRule);

    fn key(&self) -> Self::Key {
        (self.segment, self.site, self.rule())
    }
}

/// An ask of a stored site question: the question and its rigid answer at the load, beside what
/// it is asked for.
#[derive(Clone, Copy, Debug)]
pub struct SiteAsk<'a> {
    pub posed: Posed<'a>,
    pub role: AskRole,
}

impl SiteAsk<'_> {
    /// This ask with its question laid again through `lay`.
    pub fn laid<'to>(&self, lay: impl Lays<'to>) -> SiteAsk<'to> {
        SiteAsk {
            posed: self.posed.laid(lay),
            role: self.role,
        }
    }
}

/// What an ask of a stored site question is asked for. A rule decided in order (a **scan rule**)
/// reads it, never the shape of the ask's question; a refusing ask names the arm it refuses in. A
/// rule whose decider reaches its asks by candidate and pair (an **index rule**: a selection, a
/// `MATCH`'s arms, a tail route) places its asks by its layout's fields instead.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AskRole {
    /// An ask an index rule's layout places, by the index it names.
    Placed,
    /// Whether an operand never arrives: yes, the site runs nothing.
    Arrives,
    /// The first half of an argument's open end, which a solve reads: whether its upper end is
    /// `Any`.
    OpenAny,
    /// Its second half: whether its ends are one type. With the first yes and this not, the
    /// argument is unknown, which leaves the selection or the solve to the call.
    OpenPoint,
    /// Whether a call by name's argument can name its callee's parameters: no refuses the call
    /// ([`Contributing::NEVER_CALLED`](super::Contributing::NEVER_CALLED)).
    LaysOut,
    /// A call by name's check of an instance slot: the answer `when` refuses, in `refusal`.
    Check { when: bool, refusal: u16 },
    /// Whether a rule's closed function answers: no refuses.
    Defined { refusal: u16 },
    /// Whether a path's module declares its type member: no refuses.
    Declared { refusal: u16 },
    /// Whether every value of a type satisfies another: *never* refuses.
    Unsatisfiable { refusal: u16 },
    /// Whether two guards of one arm set are one type: yes refuses.
    Repeats { refusal: u16 },
    /// A condition an instance under a function type rests on: no refuses.
    Rests { refusal: u16 },
    /// Which builtin overload a registration overlaps: the overload's refusal, by its position.
    Overlaps,
    /// Whether a value is opaque, its lower end at an erasing type: yes refuses.
    Opaque { refusal: u16 },
    /// The same question where opacity alone refuses nothing: yes words a later `Unsatisfiable`
    /// ask's refusal in `noted`, its refusal named through the read that made the value opaque.
    Noted { noted: u16 },
    /// Whether a declared type is a signature: no refuses.
    DeclaredModule { refusal: u16 },
    /// The kind above a value's upper end: whether it is a module's. Where the load leaves it
    /// undecided, the load reads `bound`, the kind above the end's bound.
    Kind { bound: KKind },
    /// The kind above a declared type, likewise.
    DeclaredKind { bound: KKind },
    /// Whether a value's ends are one type: for a hold's retype, after its `Kind`, an exact
    /// module, re-stamped as the run retypes it; for a view, with its fit no, refusing in
    /// `refusal`; for a member retype, the module read exactly, else nothing is re-stamped.
    Exact { refusal: Option<u16> },
    /// Whether a value's upper end fits a type: a hold settles where it does, and so does a view
    /// that reaches no other outcome.
    Fits,
    /// How a retype re-stamps: the arm by its class ([`restamp_arm`](super::restamp_arm)).
    Restamp,
    /// A candidate's verdict: a call by name's *never* refuses the call
    /// ([`Contributing::NEVER_CALLED`](super::Contributing::NEVER_CALLED)); a member read's
    /// re-stamps nothing.
    Verdict,
}

/// What a frame's instances answer a stored site question: the answer the instance a frame holds
/// gives the question of `rule` at `site` of `segment`, read through `handles`, the frame's handle
/// words. `None` where no instance the frame holds owns the question, which leaves the load's
/// record to the reader. A binding graph's instances implement it; `scope` names no graph.
pub trait SiteAnswers {
    fn answered(
        &self,
        segment: Segment,
        site: Site,
        rule: SiteRule,
        handles: Handles<'_>,
    ) -> Option<SiteAnswer>;
}

/// The handle words a frame answers a site question through: its own slab, at the offsets the
/// graph's layout fixes for the body owning its units, and the words each frame around the
/// callable it runs held when that callable was born, innermost first. A question an encloser's
/// node owns is answered through the encloser's words.
#[derive(Clone, Copy, Default)]
pub struct Handles<'a> {
    pub slab: &'a [std::cell::Cell<u64>],
    pub enclosers: &'a [EncloserWords<'a>],
}

/// The handle slab a frame of the owning body `body` held when a callable was born in it, as it
/// stood then.
#[derive(Clone, Copy, Debug)]
pub struct EncloserWords<'a> {
    pub body: Segment,
    pub words: &'a [u64],
}

/// What a frame's binding writes into a type a base record names: `ty`, read in the body
/// `segment`, with `binding` written in by the program's fact domain over the load's derived
/// names. Module substitution included: a path class's variable is read through the class recipes
/// the fold laid and the modules the binding binds. A binding graph's instances implement it;
/// `scope` names no graph.
pub trait Rebinds {
    fn rebound(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        segment: Segment,
        binding: super::facts::Binding<'_>,
        ty: DeclaredType<Parametric>,
    ) -> super::Closed;

    /// The module `binding` reads the path class `class` off, met in a type read in the body
    /// `segment`, where it gives the class no type.
    fn unread(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        segment: Segment,
        binding: super::facts::Binding<'_>,
        class: PathClass,
    ) -> Option<KType>;

    /// Whether `ty` names a derived name the load did not mint: a layer's, which only a layer's
    /// table closes.
    #[cfg(test)]
    fn foreign(&self, _types: &Chain<'_, '_, '_, '_>, _ty: DeclaredType<Parametric>) -> bool {
        false
    }
}

/// The rule a site question decides: one per discrete door a binding can decide otherwise than
/// the load. A rule no site lays is not listed: the build's design doc keeps what each stood for.
/// A body's class is no site question: the load's conservative class holds at every binding,
/// since only the base's folds decide caching.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum SiteRule {
    /// A keyworded use: each candidate's verdict, a builtin's needs and its instance slots, the
    /// ranking, and the points of the one selected; so what the call keeps, and at a tail call how
    /// each kept candidate routes its frame.
    Selection,
    /// An argument's contribution to a solve, exact or left to the call.
    Contribution,
    /// An instance wanted at a function type: whether one lies under it, on each question it rests
    /// on, and the instance.
    InstanceAtFunction,
    /// A member of a module the load cannot see read at an instance site: whether it has an
    /// instance there.
    MemberInstance,
    /// `ATTR`'s member retype.
    MemberRetype,
    /// A call by name's route from the tail of its frame's body; a keyworded use's routes with
    /// its selection.
    TailRoute,
    /// A call by name: whether its argument arrives, its layout and its verdict, and what each
    /// argument contributes to the callee's solve.
    ByName,
    /// An application over names.
    Application,
    /// A registration's overlap with a builtin.
    Overlap,
    /// A `:|` view's checks.
    View,
    /// A `:!` hold's or an annotated `LET`'s refusal and settlement.
    Hold,
    /// What a `:!` hold or an annotated `LET` re-stamps at.
    HoldRetype,
    /// `EVAL code -> T`.
    Eval,
    /// A splice or a spread.
    Splice,
    /// A construction's payload or a dict literal's key.
    Payload,
    /// Which arms of a `MATCH` run.
    ArmsRun,
    /// What an arm's `it` is re-stamped at.
    ArmRestamp,
    /// A read's refusal.
    ReadRefusal,
    /// A deferred callable body that can never be code.
    NeverCode,
    /// A repeated `MATCH … WITH` guard.
    RepeatedGuard,
    /// The return check.
    ReturnCheck,
}

impl SiteRule {
    /// Every rule, in declaration order.
    pub const ALL: [SiteRule; 21] = [
        SiteRule::Selection,
        SiteRule::Contribution,
        SiteRule::InstanceAtFunction,
        SiteRule::MemberInstance,
        SiteRule::MemberRetype,
        SiteRule::TailRoute,
        SiteRule::ByName,
        SiteRule::Application,
        SiteRule::Overlap,
        SiteRule::View,
        SiteRule::Hold,
        SiteRule::HoldRetype,
        SiteRule::Eval,
        SiteRule::Splice,
        SiteRule::Payload,
        SiteRule::ArmsRun,
        SiteRule::ArmRestamp,
        SiteRule::ReadRefusal,
        SiteRule::NeverCode,
        SiteRule::RepeatedGuard,
        SiteRule::ReturnCheck,
    ];
}

/// Each laid rule's layout: which rule a question decides, beside what an index rule places by
/// its layout's fields. A scan rule's fixed arms are associated constants of its own
/// ([`Contributing`], [`InstanceArms`]); its other arms are refusals its asks' roles name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SiteLayout {
    Selection(Selecting),
    ArmsRun(ArmsLayout),
    Contribution,
    ByName,
    InstanceAtFunction,
    TailRoute(Routing),
    MemberRetype,
    ArmRestamp,
    HoldRetype,
    Hold,
    View,
    Application,
    MemberInstance,
    Splice,
    Payload,
    Eval,
    NeverCode,
    ReadRefusal,
    ReturnCheck,
    Overlap,
    RepeatedGuard,
}

impl SiteLayout {
    /// The rule it lays.
    pub fn rule(self) -> SiteRule {
        match self {
            SiteLayout::Selection(_) => SiteRule::Selection,
            SiteLayout::ArmsRun(_) => SiteRule::ArmsRun,
            SiteLayout::Contribution => SiteRule::Contribution,
            SiteLayout::ByName => SiteRule::ByName,
            SiteLayout::InstanceAtFunction => SiteRule::InstanceAtFunction,
            SiteLayout::TailRoute(_) => SiteRule::TailRoute,
            SiteLayout::MemberRetype => SiteRule::MemberRetype,
            SiteLayout::ArmRestamp => SiteRule::ArmRestamp,
            SiteLayout::HoldRetype => SiteRule::HoldRetype,
            SiteLayout::Hold => SiteRule::Hold,
            SiteLayout::View => SiteRule::View,
            SiteLayout::Application => SiteRule::Application,
            SiteLayout::MemberInstance => SiteRule::MemberInstance,
            SiteLayout::Splice => SiteRule::Splice,
            SiteLayout::Payload => SiteRule::Payload,
            SiteLayout::Eval => SiteRule::Eval,
            SiteLayout::NeverCode => SiteRule::NeverCode,
            SiteLayout::ReadRefusal => SiteRule::ReadRefusal,
            SiteLayout::ReturnCheck => SiteRule::ReturnCheck,
            SiteLayout::Overlap => SiteRule::Overlap,
            SiteLayout::RepeatedGuard => SiteRule::RepeatedGuard,
        }
    }

    /// Whether a question of this layout is laid, where its decision under the rigid answers read
    /// an ask with none (`read_open`) and some ask has none (`any_open`): a contribution question
    /// wherever it is built, a call by name's where any ask has none, any other where the
    /// decision read one.
    pub fn lays(self, read_open: bool, any_open: bool) -> bool {
        match self {
            SiteLayout::Contribution => true,
            SiteLayout::ByName => any_open,
            _ => read_open,
        }
    }
}

/// A site question's outcome, holding no type: which payload it takes, or the discrete answer a
/// reader acts on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SiteAnswer {
    /// The payload at this index: a candidate, a `MATCH` arm, a member kind, a restamp's how.
    Arm(u16),
    /// The candidates a call still selects among, beside those that always admit and whether a
    /// table ranks them.
    Kept {
        kept: Members<Asked>,
        always: Members<Asked>,
        ranked: bool,
    },
    /// The arms of a `MATCH` a run still selects among, beside those that always admit and
    /// whether a table ranks them.
    ArmsKept {
        kept: Members<MatchArm>,
        always: Members<MatchArm>,
        ranked: bool,
    },
    Verdict(Verdict),
    Bool(bool),
    /// The refusal template at this index among the site's payloads.
    Refused(u16),
    /// No answer here: the reader leaves the outcome to the value at run.
    Undecided,
}

impl SiteAnswer {
    /// The arm the answer follows: an [`Arm`](SiteAnswer::Arm)'s, or a [`Bool`](SiteAnswer::Bool)'s
    /// as two arms, no first. `None` otherwise, so an undecided answer follows no arm.
    pub fn arm(self) -> Option<u16> {
        match self {
            SiteAnswer::Arm(arm) => Some(arm),
            SiteAnswer::Bool(holds) => Some(u16::from(holds)),
            SiteAnswer::Kept { .. }
            | SiteAnswer::ArmsKept { .. }
            | SiteAnswer::Verdict(_)
            | SiteAnswer::Refused(_)
            | SiteAnswer::Undecided => None,
        }
    }
}

/// What one outcome of a site question writes, laid at the load over names: a reader applies it
/// with its binding written in.
#[derive(Clone, Copy, Debug)]
pub enum Payload<'a> {
    /// A candidate a use may select, by where its asks sit, beside what its call passes where it
    /// calls a callable body of a closed registration: the mapping the binding graph's fold lays
    /// on the candidate's arm.
    Candidate {
        candidate: &'a Selectable<'a>,
        passes: Option<Passes<'a>>,
    },
    /// A `MATCH` arm's or a retype's restamp.
    Restamp(Restamp),
    /// A type the outcome hands back.
    Type(DeclaredType<Parametric>),
    /// What each argument of a use contributes to its solves, by position, as the walk records it.
    Contributions(&'a [Contribution<'a>]),
    /// An instance the load makes, at its solution over names.
    Instance(StaticInstance<'a>),
    /// A refusal template: its types over names, worded with the binding written in.
    Refusal(&'a ShapeError<'a>),
    /// An arm of a `MATCH`, by where its asks sit.
    Guard(GuardAsks),
}

/// The layout of a `MATCH`'s arms question ([`SiteRule::ArmsRun`]) over `count` arms.
/// Its asks run, in order: whether the scrutinee's upper end is `Never`, `arriving` of them, from
/// 0; each arm's, as its [`GuardAsks`] places them; and from `ranks`, whether the type of each of
/// the `ranked` arms that rank by their type lies under each other's ([`ArmsLayout::under`]).
///
/// Under `MATCH … WITH`, `opaque` places the ask whether the scrutinee's lower end is an erasing
/// type, an opaque value's, after the arriving asks, and `covered` the ask whether the scrutinee's
/// static type satisfies the union of what its arms admit, where it has no `_`.
///
/// Its arms are each arm's [`GuardAsks`] by its order from 0, then the refusals of a binding that
/// refuses the `MATCH`: `NoAdmittingArm`, then `AmbiguousArms` at each count of arms ranked alike
/// ([`ArmsLayout::ambiguous`]), then, with an `opaque` ask, the refusal of guards over an opaque
/// scrutinee ([`ArmsLayout::opaque_refusal`]). The question carries the layout itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ArmsLayout {
    pub count: u16,
    pub arriving: u16,
    pub opaque: Option<u16>,
    pub covered: Option<u16>,
    pub ranks: u16,
    pub ranked: u16,
}

impl ArmsLayout {
    /// The arm of the `MATCH` arm `at`.
    pub fn arm_of(&self, at: MatchArm) -> u16 {
        at.index()
    }

    /// The `MATCH` arm at the arm `arm`, where it is one.
    pub fn match_arm_of(&self, arm: u16) -> Option<MatchArm> {
        Members::below(usize::from(self.count)).get(arm)
    }

    /// How many arms the question has: each `MATCH` arm's, then each refusal's.
    pub fn arms(&self) -> u16 {
        2 * self.count + 2 + u16::from(self.opaque.is_some())
    }

    /// The refusal at the arm `arm`, where it is one.
    pub fn refusal(&self, arm: u16) -> Option<ArmsRefusal> {
        let ambiguous = self.ambiguous(0)..=self.ambiguous(u32::from(self.count));
        match arm {
            _ if arm == self.no_admitting() => Some(ArmsRefusal::NoAdmitting),
            _ if ambiguous.contains(&arm) => {
                Some(ArmsRefusal::Ambiguous(usize::from(arm - ambiguous.start())))
            }
            _ if self.opaque.is_some() && arm == self.opaque_refusal() => Some(ArmsRefusal::Opaque),
            _ => None,
        }
    }

    /// The arm of the refusal of guards over an opaque scrutinee.
    pub fn opaque_refusal(&self) -> u16 {
        2 * self.count + 2
    }

    /// The arm of the refusal of a `MATCH` no arm is left to.
    pub fn no_admitting(&self) -> u16 {
        self.count
    }

    /// The arm of the refusal of a `MATCH` whose `count` arms always admit, ranked alike.
    pub fn ambiguous(&self, count: u32) -> u16 {
        self.count + 1 + count as u16
    }

    /// The ask whether the type of the ranked arm `a` lies under that of `b`, `a` and `b` apart.
    pub fn under(&self, a: u16, b: u16) -> u16 {
        let b = b - u16::from(b > a);
        self.ranks + a * (self.ranked - 1) + b
    }

    /// How many asks the choice has, those of its pairs among them.
    pub fn asks(&self) -> usize {
        let ranked = usize::from(self.ranked);
        usize::from(self.ranks) + ranked * ranked.saturating_sub(1)
    }
}

/// One arm of a `MATCH` as its arms question reads it: its guard's kind and where its
/// asks sit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GuardAsks {
    pub guard: GuardKind,
    /// The ask whether the scrutinee can never satisfy what the guard admits by: `None` for `_`
    /// under `WITH`, which always admits, and for a guard the load cannot read, which may.
    pub never: Option<u16>,
    /// The ask whether the scrutinee's upper end fits what the guard admits by: `None` for a value
    /// guard, which never always admits.
    pub always: Option<u16>,
    /// Its index among the arms that rank by their type: a type guard the load reads.
    pub rank: Option<u16>,
}

/// The layout of a keyworded use's selection question ([`SiteRule::Selection`]). Its asks run, in
/// order: whether each argument the load cannot read closed is `Never`, from 0, `arriving` of them;
/// for each of the `open` arguments a solve reads, whether its upper end is `Any`, then whether
/// its ends are one type, so that it is unknown where the first holds and the second does not;
/// whether each argument the use may leave to the call is opaque ([`Opaques`]); each candidate's,
/// as its [`Selectable`] places them; from `agrees`, whether each member argument is declared at a
/// type and whether each pair of candidates wants it at one type, then whether each pair takes
/// each quantified function argument at one instance ([`Selecting::plain`],
/// [`Selecting::agree`]); and from `ranks`, whether each ranked candidate strictly outranks each
/// other at each of `classes` classes, by [`Selecting::outranks`].
///
/// Its arms are its candidates', by their position among those asked from 0, then the refusals of
/// a binding that refuses the use, each where the walk reserved it and the layout records it:
/// `NoAdmittingCandidate`, `NoInstanceAtCandidates`, `Ambiguous` at each count of candidates
/// ranked alike from two ([`Selecting::ambiguous`]), the load's own, `split`'s, each opaque
/// argument's ([`Opaques`]), and each candidate's, where its [`Selectable`] places them.
/// [`Selecting::refusal`] names what the refusal at an arm words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Selecting {
    /// How many candidates the use's list holds, those the load dropped among them.
    pub listed: u16,
    /// Whether the list is one function, which the text selects where the use never runs.
    pub single: bool,
    pub arriving: u16,
    pub open: u16,
    /// How many candidates have a shape a table ranks by.
    pub ranked: u16,
    pub classes: u16,
    pub ranks: u16,
    /// The arm of the first refusal, past the candidates'.
    pub refusals: u16,
    /// Where the load dropped a candidate over an instance argument's refusal, the arm of the
    /// refusal a use left with none words: the lone candidate's own, else
    /// `NoInstanceAtCandidates`.
    pub refused: Option<u16>,
    /// The first candidate the load dropped over a builtin's need: its position on the list,
    /// beside the arm of what its argument lacks, where the need was narrowed by a name.
    pub dropped: Option<(ListPosition, Option<u16>)>,
    /// How many instance arguments are members of a module the load cannot see, and how many
    /// quantified functions, each taken at its candidate's [`Selectable::wanted`]; beside where
    /// their asks start, by [`Selecting::plain`] and [`Selecting::agree`], and the arm of the
    /// refusal of a use whose candidates left want one at different types (`AmbiguousInstance`).
    pub members: u16,
    pub schemes: u16,
    pub agrees: u16,
    pub split: Option<u16>,
    /// Whether the text leaves the use to the call: a candidate the load cannot read, or an
    /// argument a solve reads that contributes the type it carries.
    pub left: bool,
    /// Whether a call or an entry may decide that a candidate takes the use: a name one of them
    /// gives its type ([`NameFacts::waits`](super::NameFacts::waits)), a module's type member,
    /// which an opaque view holds outside its bound, or a candidate the load cannot read. Otherwise some candidate takes the use whatever its names are bound to.
    pub waits: bool,
    /// The asks whether each argument some binding may find opaque is: where the text or an
    /// answer leaves the use to the call, which would judge an opaque argument by what it
    /// carries, the first refuses it, and a use none admits names the first's read.
    pub opaque: Option<Opaques>,
    /// The arms of the use's fixed refusals, as the walk reserves them: `NoAdmittingCandidate`,
    /// `NoInstanceAtCandidates`, and `Ambiguous` at each count from two, from the first to past
    /// the last.
    pub no_admitting: u16,
    pub no_instance_at: u16,
    pub ambiguous: (u16, u16),
    /// The arms of the candidates' own refusals, each check's and each lack's, from the first to
    /// past the last: the question's last arms.
    pub own: (u16, u16),
}

/// What the refusal at an arm of a selection past its candidates' words
/// ([`Selecting::refusal`]): a fixed refusal, `Ambiguous` at a count, the one the load dropped a
/// candidate over, an `AmbiguousInstance`, an opaque argument's by its index, `NoAdmitting`
/// naming an opaque argument's read by its index, or a candidate's own by its index among the
/// [`Selecting::own`] arms.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SelectionRefusal {
    NoAdmitting,
    NoAdmittingThrough(u16),
    NoInstanceAt,
    Ambiguous(usize),
    Refused,
    Lacks,
    Split,
    Opaque(u16),
    Own(u16),
}

/// What the refusal at an arm of a `MATCH`'s arms question words ([`ArmsLayout::refusal`]):
/// `NoAdmittingArm`, `AmbiguousArms` at a count, or guards over an opaque scrutinee.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArmsRefusal {
    NoAdmitting,
    Ambiguous(usize),
    Opaque,
}

/// The asks whether each evaluated argument of a use some binding may find opaque is so, in
/// argument order: `count` of them from the ask `ask`, each refusing a use left to the call in its
/// own arm, from `arm`, and naming the read that made it opaque in the refusal of a use none
/// admits, from `noted`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Opaques {
    pub ask: u16,
    pub arm: u16,
    pub noted: u16,
    pub count: u16,
}

impl Selecting {
    /// How many candidates the selection asks of.
    pub fn count(&self) -> usize {
        usize::from(self.refusals)
    }

    /// The arm of the candidate `at`.
    pub fn arm_of(&self, at: Asked) -> u16 {
        at.index()
    }

    /// The candidate at the arm `arm`, where it is one.
    pub fn candidate_of(&self, arm: u16) -> Option<Asked> {
        Members::below(self.count()).get(arm)
    }

    /// The arm of the refusal of a use no candidate admits where none was dropped over an
    /// instance argument or a need narrowed by a name.
    pub fn no_admitting(&self) -> u16 {
        self.no_admitting
    }

    /// The arm of the refusal of a use of several candidates, each dropped where none takes a
    /// quantified function argument.
    pub fn no_instance_at(&self) -> u16 {
        self.no_instance_at
    }

    /// The arm of the refusal of a use whose `count` candidates rank alike, from two.
    pub fn ambiguous(&self, count: u32) -> u16 {
        self.ambiguous.0 + (count as u16 - 2)
    }

    /// How many arms the question has: each candidate's, then each refusal's.
    pub fn arms(&self) -> u16 {
        self.own.1
    }

    /// The refusal at the arm `arm`, where it is one.
    pub fn refusal(&self, arm: u16) -> Option<SelectionRefusal> {
        let ambiguous = self.ambiguous.0..self.ambiguous.1;
        let opaque = (self.opaque).map_or(0..0, |opaque| opaque.arm..opaque.arm + opaque.count);
        let noted = (self.opaque).map_or(0..0, |opaque| opaque.noted..opaque.noted + opaque.count);
        Some(match arm {
            _ if arm == self.no_admitting => SelectionRefusal::NoAdmitting,
            _ if arm == self.no_instance_at => SelectionRefusal::NoInstanceAt,
            _ if ambiguous.contains(&arm) => {
                SelectionRefusal::Ambiguous(usize::from(arm - ambiguous.start) + 2)
            }
            _ if self.refused == Some(arm) => SelectionRefusal::Refused,
            _ if self.dropped.and_then(|(_, lacks)| lacks) == Some(arm) => SelectionRefusal::Lacks,
            _ if self.split == Some(arm) => SelectionRefusal::Split,
            _ if opaque.contains(&arm) => SelectionRefusal::Opaque(arm - opaque.start),
            _ if noted.contains(&arm) => SelectionRefusal::NoAdmittingThrough(arm - noted.start),
            _ if (self.own.0..self.own.1).contains(&arm) => SelectionRefusal::Own(arm - self.own.0),
            _ => return None,
        })
    }

    /// The ask whether the member argument `member` is declared at a type, not a scheme, among
    /// a selection of `count` candidates.
    pub fn plain(&self, member: u16, count: u16) -> u16 {
        self.agrees + member * (1 + count * count.saturating_sub(1) / 2)
    }

    /// The ask whether the candidates `a` and `b`, `a` before `b` among `count`, take the instance
    /// argument `argument` of [`Selectable::wanted`] at one type: a member's after its
    /// [`plain`](Self::plain) ask, a quantified function's past every member's, with none.
    pub fn agree(&self, argument: u16, count: u16, a: u16, b: u16) -> u16 {
        let pairs = count * count.saturating_sub(1) / 2;
        let from = match argument.checked_sub(self.members) {
            None => self.plain(argument, count) + 1,
            Some(scheme) => self.agrees + self.members * (1 + pairs) + scheme * pairs,
        };
        let before = a * (2 * count - a - 1) / 2;
        from + before + (b - a - 1)
    }

    /// The ask whether the ranked candidate `a` strictly outranks `b` at `class`, `a` and `b`
    /// apart.
    pub fn outranks(&self, class: u16, a: u16, b: u16) -> u16 {
        let len = self.ranked;
        let b = b - u16::from(b > a);
        self.ranks + (class * len + a) * (len - 1) + b
    }

    /// How many asks the selection has, those of its pairs among them.
    pub fn asks(&self) -> usize {
        let ranked = usize::from(self.ranked);
        usize::from(self.ranks) + usize::from(self.classes) * ranked * ranked.saturating_sub(1)
    }

    /// Which ask sits at `index`: the inverse of [`plain`](Self::plain), [`agree`](Self::agree)
    /// and [`outranks`](Self::outranks).
    fn placed(&self, index: u16) -> Placed {
        if index < self.agrees {
            return Placed::Stored(index);
        }
        if index >= self.ranks {
            let per = self.ranked * (self.ranked - 1);
            let at = index - self.ranks;
            let (a, b) = apart(at % per, self.ranked);
            let class = at / per;
            return Placed::Outranks { class, a, b };
        }
        let count = self.count() as u16;
        let pairs = count * count.saturating_sub(1) / 2;
        let at = index - self.agrees;
        let (argument, pair) = match at.checked_sub(self.members * (1 + pairs)) {
            Some(at) => (self.members + at / pairs, at % pairs),
            None => match (at / (1 + pairs), at % (1 + pairs)) {
                (member, 0) => return Placed::Stored(self.agrees + member),
                (member, at) => (member, at - 1),
            },
        };
        // The pairs of `a` and those before it, read from the last pair, fill a triangle.
        let row = ((8 * u32::from(pairs - 1 - pair) + 1).isqrt() - 1) / 2;
        let a = count - 2 - row as u16;
        let b = pair - a * (2 * count - a - 1) / 2 + a + 1;
        Placed::Agree { argument, a, b }
    }
}

/// Which ask of a selection an index names ([`Selecting::placed`]): one it stores, or a pair's,
/// built from the two it pairs.
enum Placed {
    Stored(u16),
    Agree { argument: u16, a: u16, b: u16 },
    Outranks { class: u16, a: u16, b: u16 },
}

/// The `at`th pair of members of a list of `len`, each before every other in turn.
fn apart(at: u16, len: u16) -> (u16, u16) {
    let (a, b) = (at / (len - 1), at % (len - 1));
    (a, b + u16::from(b >= a))
}

/// One candidate a use's selection may keep, as the load kept it: where its asks sit and what the
/// text fixes of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Selectable<'a> {
    /// Its position on the use's list.
    pub position: ListPosition,
    /// Whether it is one function; a spread is not.
    pub one: bool,
    pub builtin: bool,
    /// Its index among the ranked candidates, where it has a shape.
    pub rank: Option<u16>,
    /// The ask its verdict is; `None` for a candidate whose shape the load cannot read, which is
    /// *maybe*.
    pub verdict: Option<u16>,
    /// What each instance argument's slot asks of it, in the order the walk asks: no drops it.
    pub checks: &'a [InstanceCheck],
    /// Its builtin's needs, each slot's: one an argument may not satisfy drops it.
    pub needs: &'a [Need],
    /// What each need's argument may lack, where its [`Need`] places them.
    pub lacks: &'a [Lack],
    /// Where a surfaced key holds it, whether the key is exactly its head: a surfaced candidate is
    /// at most *maybe*, and *never* only where it is exact.
    pub surfaced: Option<bool>,
    /// Each variable of its group's point: `None` where some variable has none at every binding.
    pub points: Option<&'a [PointAsk]>,
    /// How it routes its frame, where the use is a callable body's tail call.
    pub route: Option<Routing>,
    /// Where it is a surfaced signature head in filled code, the ask whether the head is closed:
    /// a frame retypes its value to a closed head's return, so run alone, its return is exactly
    /// the head's.
    pub retyped: Option<u16>,
    /// What it takes each instance argument at, each member's ([`Selecting::members`]) in argument
    /// order, then each quantified function's ([`Selecting::schemes`]).
    pub wanted: &'a [WantedAt<'a>],
}

/// What a candidate takes one instance argument at ([`Selectable::wanted`]), written over names: a
/// member of a module the load cannot see, at the type it wants it at; or a quantified function, at
/// the instance its slot makes, its type beside its solution.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WantedAt<'a> {
    Member(Parametric),
    Instance {
        ktype: Parametric,
        solution: &'a [Parametric],
    },
}

impl WantedAt<'_> {
    /// The type it is taken at: the member's wanted type, or the instance's.
    pub fn ty(&self) -> Parametric {
        match *self {
            WantedAt::Member(ty) | WantedAt::Instance { ktype: ty, .. } => ty,
        }
    }

    /// This with its solution laid again through `lay`.
    pub fn laid<'to>(&self, lay: impl Lays<'to>) -> WantedAt<'to> {
        match *self {
            WantedAt::Member(ty) => WantedAt::Member(ty),
            WantedAt::Instance { ktype, solution } => WantedAt::Instance {
                ktype,
                solution: collect(lay, solution.iter().copied()),
            },
        }
    }
}

/// What a candidate's call passes its callee, written over names: the mapping a call gives the
/// names at its callee's entry, laid for every candidate a binding may select.
#[derive(Clone, Copy, Debug)]
pub struct Passes<'a> {
    /// The callee's body.
    pub callee: Segment,
    /// What it passes at each callee slot or capture it passes anything at, sorted.
    pub slots: &'a [(Target, Passing<'a>)],
}

/// What a call passes at one of its callee's slots or captures, written over names.
#[derive(Clone, Copy, Debug)]
pub enum Passing<'a> {
    /// A closed type, or a type name of the caller's own passed on bare.
    Fixed(Fixed),
    /// The candidate's point at its group's variable, by index: its upper end where its exact
    /// ask is yes, else nothing.
    Point(u16),
    /// A type value written over names.
    Type(Parametric),
    /// A module, or a record or a newtype holding one, by the content tree its callee's parameter
    /// binds: the argument's tree retyped to
    /// the parameter's closed declared type, or as it is at a parameter typed at a bare `FOR ALL`
    /// name, over load content or one leaf on a binder of a body on the call's lexical chain or a
    /// call's holder, which the walk follows.
    Module(&'a Tree<'a>),
}

impl Selectable<'_> {
    /// This candidate with its slices laid again through `lay`.
    pub fn laid<'to>(&self, lay: impl Lays<'to>) -> Selectable<'to> {
        Selectable {
            checks: collect(lay, self.checks.iter().copied()),
            wanted: collect(lay, self.wanted.iter().map(|wanted| wanted.laid(lay))),
            needs: collect(lay, self.needs.iter().copied()),
            lacks: collect(lay, self.lacks.iter().copied()),
            points: (self.points).map(|points| collect(lay, points.iter().copied())),
            ..*self
        }
    }

    /// The route the candidate takes where the decision keeps it, `solved` where it selects it or
    /// keeps it *always*: a scheme's return is read at its group's points, so it keeps the frame's
    /// contract only where the call is solved and every point is exact. `None` where the use is
    /// no tail call.
    pub fn routed(&self, solved: bool, asks: &mut dyn Asks) -> Option<CandidateRoute> {
        let routing = self.route?;
        let pointed = |asks: &mut dyn Asks| {
            let points = self.points.filter(|_| solved)?;
            for point in points {
                if asks.ask(point.exact) != Some(Answer::Bool(true)) {
                    return None;
                }
            }
            Some(())
        };
        let kept = match routing.keeps {
            Some((_, true)) if pointed(asks).is_none() => None,
            _ => routing.kept(asks),
        };
        Some(CandidateRoute {
            kept,
            hop: routing.hop,
        })
    }
}

/// How a candidate routes its frame from the use in the tail of the frame's callable body: the
/// asks whether its return keeps the frame's contract, and whether the call hops into the frame's
/// own body.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Routing {
    /// The asks whether the callee's return, a scheme's at its group's points, keeps the contract
    /// — `None` where the callee is no function, which keeps nothing — beside whether the callee
    /// is a scheme. `None` where the call decides: a builtin's, a surfaced key's, a spread's, one
    /// whose shape the load cannot read, or one into a frame whose contract is open.
    pub keeps: Option<(Option<KeepAsks>, bool)>,
    /// Where a call by name's callee is read off its head, the ask whether the head is exactly
    /// its type: the return is read only where it is, else the call decides.
    pub exact: Option<u16>,
    pub hop: bool,
}

/// The asks whether a callee's return keeps a frame's contract: it fits the contract, and a hop
/// drops no retype — the return is the contract itself (`same`, where the load reads the callee's
/// return exactly), or the contract re-stamps nothing (`restamps`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeepAsks {
    pub fits: u16,
    pub same: Option<u16>,
    pub restamps: u16,
}

/// A tail route's question as the walk makes it: each ask pushed beside its rigid answer, the
/// index [`Routing`] places it by returned.
pub struct RoutingAsks<'x, 'q> {
    asks: BumpVec<'x, Posed<'q>>,
}

impl<'x, 'q> RoutingAsks<'x, 'q> {
    pub fn new(scratch: BumpAllocator<'x>) -> Self {
        RoutingAsks {
            asks: BumpVec::new_in(scratch),
        }
    }

    /// Push `question` beside `rigid`, its door's answer at the load, returning its index.
    pub fn ask(&mut self, question: Question<'q>, rigid: Option<Answer>) -> u16 {
        self.asks.push(Posed { question, rigid });
        self.asks.len() as u16 - 1
    }

    /// Whether the callee's return keeps the contract over the rigid answers, `routing` placing
    /// the asks (`None` where the call decides), beside the question of the route at `site` of
    /// `segment` to lay where that reads an ask with no rigid answer: a rigid answer holds at
    /// every binding.
    pub fn finish<'a>(
        self,
        lay: impl Lays<'a>,
        (segment, site): (Segment, Site),
        routing: Routing,
    ) -> (Option<bool>, Option<SiteQuestion<'a>>) {
        let mut open = false;
        let kept = routing.kept(&mut AskedBy(|at: u16| {
            let rigid = self.asks[usize::from(at)].rigid;
            open |= rigid.is_none();
            rigid
        }));
        if !open {
            return (kept, None);
        }
        let question = SiteQuestion {
            segment,
            site,
            layout: SiteLayout::TailRoute(routing),
            asks: collect(
                lay,
                self.asks.iter().map(|posed| SiteAsk {
                    posed: posed.laid(lay),
                    role: AskRole::Placed,
                }),
            ),
            arms: &[],
        };
        (kept, Some(question))
    }
}

impl Routing {
    /// Whether the callee's return keeps the frame's contract, a scheme's points already read
    /// exact: `None` where the call decides.
    pub fn kept(&self, asks: &mut dyn Asks) -> Option<bool> {
        let (keep, _) = self.keeps?;
        if let Some(exact) = self.exact
            && asks.ask(exact) != Some(Answer::Bool(true))
        {
            return None;
        }
        let Some(keep) = keep else {
            return Some(false);
        };
        match asks.ask(keep.fits) {
            Some(Answer::Bool(true)) => {}
            Some(Answer::Bool(false)) => return Some(false),
            _ => return None,
        }
        let same = keep.same.map(|same| asks.ask(same));
        if same == Some(Some(Answer::Bool(true))) {
            return Some(true);
        }
        match (asks.ask(keep.restamps), same) {
            (Some(Answer::Restamps(Restamping::Keeps)), _) => Some(true),
            (Some(Answer::Restamps(_)), Some(Some(Answer::Bool(false)))) => Some(false),
            _ => None,
        }
    }
}

/// One slot's need of a builtin candidate: the ask whether its argument satisfies
/// it, or satisfies a narrower need where the gate's ask gives its answer; beside where its
/// candidate's [`Lack`]s for the slot sit, `[from, to)`, which a use the need leaves with no
/// candidate is refused by.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Need {
    pub satisfies: u16,
    pub narrowed: Option<(u16, Answer, u16)>,
    pub lacks: (u16, u16),
}

/// One name a need narrowed by the names a field read reads may find its argument lacking, in
/// the order written: the ask whether the argument names no field by it — `None` where it lacks
/// it at every binding — beside the arm of the refusal naming it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lack {
    pub ask: Option<u16>,
    pub refusal: u16,
}

/// One check an instance argument's slot makes of a candidate: the ask, whether an argument the
/// slot is solved from is `Any`, whether its interval is one type (`exact`; undecided, the
/// candidate is at most *maybe*) or whether an instance lies under the slot; beside the answer
/// that drops it, `when`, and the arm of the refusal a lone candidate so dropped is refused in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InstanceCheck {
    pub ask: u16,
    pub when: bool,
    pub exact: bool,
    pub refusal: u16,
}

/// One variable of a candidate's group: the ask whether its interval is one type, which is then its
/// point, `upper` written over names; else the slot whose carried argument points it, where one
/// does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PointAsk {
    pub exact: u16,
    pub upper: Parametric,
    pub carried: Option<u16>,
}

/// How a decision function has its asks answered: at the load, each ask's rigid answer by its
/// door; under a binding, each ask's answer with the binding written in.
pub trait Asks {
    /// The answer to the ask at `index` of the site question's: `None` where it is undecided, as
    /// a door at the load leaves a question no rigid answer holds.
    fn ask(&mut self, index: u16) -> Option<Answer>;
}

/// `question`'s outcome from the answers `asks` gives, each ask made only where the answers before
/// it leave it needed: the same answers in the same order give the same asks.
pub fn decide(question: &SiteQuestion<'_>, asks: &mut dyn Asks) -> SiteAnswer {
    match question.layout {
        SiteLayout::Selection(_) => selection(question, asks),
        SiteLayout::ArmsRun(_) => arms_chosen(question, asks),
        // Whether the callee's return keeps the frame's contract; undecided, the call decides.
        SiteLayout::TailRoute(routing) => match routing.kept(asks) {
            Some(kept) => SiteAnswer::Bool(kept),
            None => SiteAnswer::Undecided,
        },
        layout @ (SiteLayout::Contribution
        | SiteLayout::ByName
        | SiteLayout::Application
        | SiteLayout::MemberRetype
        | SiteLayout::ArmRestamp
        | SiteLayout::View
        | SiteLayout::Hold
        | SiteLayout::HoldRetype
        | SiteLayout::MemberInstance
        | SiteLayout::Splice
        | SiteLayout::Payload
        | SiteLayout::Eval
        | SiteLayout::NeverCode
        | SiteLayout::ReadRefusal
        | SiteLayout::ReturnCheck
        | SiteLayout::Overlap
        | SiteLayout::RepeatedGuard
        | SiteLayout::InstanceAtFunction) => build::scanned(layout, question.asks, asks),
    }
}

/// [`SiteRule::Selection`]'s outcome: [`selected`] over the candidates its arms hold.
fn selection(question: &SiteQuestion<'_>, asks: &mut dyn Asks) -> SiteAnswer {
    let SiteLayout::Selection(layout) = question.layout else {
        unreachable!("a selection question's layout is its selection's");
    };
    let candidate = |at: Asked| match question.arms[usize::from(layout.arm_of(at))] {
        Payload::Candidate { candidate, .. } => candidate,
        _ => unreachable!("a selection question's first arms are its candidates"),
    };
    selected(&layout, candidate, asks)
}

/// A use's selection decision over the candidates `candidate` gives, laid out by `layout`, which
/// the stored question and the walk both take: [`chosen`], with the one chosen selected only where
/// its points are exact, and an *always* one kept without exact points at most *maybe*.
fn selected<'c>(
    layout: &Selecting,
    candidate: impl Fn(Asked) -> &'c Selectable<'c> + Copy,
    asks: &mut dyn Asks,
) -> SiteAnswer {
    let count = layout.count();
    let (kept, mut always, ranked, chosen) = match chosen(layout, count, candidate, asks) {
        Chosen::Outcome(outcome) => return outcome,
        Chosen::Kept {
            kept,
            always,
            ranked,
            chosen,
        } => (kept, always, ranked, chosen),
    };
    let pointed = |asks: &mut dyn Asks, at: Asked| {
        (candidate(at).points).is_some_and(|points| {
            points.iter().all(|point| {
                point.carried.is_some() || asks.ask(point.exact) == Some(Answer::Bool(true))
            })
        })
    };
    if let Some(chosen) = chosen.filter(|chosen| pointed(asks, *chosen)) {
        return SiteAnswer::Arm(layout.arm_of(chosen));
    }
    for at in always.iter() {
        if !pointed(asks, at) {
            always.remove(at);
        }
    }
    SiteAnswer::Kept {
        kept,
        always: always.intersection(kept),
        ranked,
    }
}

/// [`SiteRule::ArmsRun`]'s outcome: [`armed`], its chosen arm by its order.
fn arms_chosen(question: &SiteQuestion<'_>, asks: &mut dyn Asks) -> SiteAnswer {
    let SiteLayout::ArmsRun(layout) = question.layout else {
        unreachable!("an arms question's layout is its arms'");
    };
    let guard = |at: MatchArm| match question.arms[usize::from(at.index())] {
        Payload::Guard(guard) => guard,
        _ => unreachable!("an arms question's first arms are its arms'"),
    };
    arms_answer(&layout, armed(&layout, guard, asks))
}

/// The answer [`armed`]'s choice `chosen` of a `MATCH` laid out by `layout` gives.
fn arms_answer(layout: &ArmsLayout, chosen: Chosen<MatchArm>) -> SiteAnswer {
    match chosen {
        Chosen::Outcome(outcome) => outcome,
        Chosen::Kept {
            chosen: Some(chosen),
            ..
        } => SiteAnswer::Arm(layout.arm_of(chosen)),
        Chosen::Kept {
            kept,
            always,
            ranked,
            chosen: None,
        } => SiteAnswer::ArmsKept {
            kept,
            always,
            ranked,
        },
    }
}

/// Which arms of a `MATCH` run where the answers leave some: those kept, those of them that
/// always admit, whether every pair ranks, and the one chosen, where one is.
#[derive(Clone, Copy, Debug)]
pub struct ArmsKept {
    pub kept: Members<MatchArm>,
    pub always: Members<MatchArm>,
    pub ranked: bool,
    pub chosen: Option<MatchArm>,
}

/// Which arms of a `MATCH` laid out by `layout` run, the walk's and a binding's alike: a
/// scrutinee that is `Never` takes none. Else each arm's verdict: *never* where the scrutinee can
/// never satisfy its guard, *always* where its upper end fits a guard that may always admit, or
/// the guard is `_` under `WITH`, and *maybe* otherwise. An arm an *always* guarded one outranks
/// never runs where every pair ranks, nor does `_` beside an *always* guarded one; a `MATCH` none
/// is left to is refused. Where every arm left always admits, the one they rank first is chosen,
/// and several ranked alike are refused.
fn armed(
    layout: &ArmsLayout,
    guard: impl Fn(MatchArm) -> GuardAsks,
    asks: &mut dyn Asks,
) -> Chosen<MatchArm> {
    let yes = |asks: &mut dyn Asks, at: u16| asks.ask(at) == Some(Answer::Bool(true));
    if (0..layout.arriving).any(|at| yes(asks, at)) {
        return Chosen::Outcome(SiteAnswer::Verdict(Verdict::Never));
    }
    if layout.opaque.is_some_and(|at| yes(asks, at)) {
        return Chosen::Outcome(SiteAnswer::Refused(layout.opaque_refusal()));
    }
    // A member of the scrutinee's static type no arm admits.
    if (layout.covered).is_some_and(|at| asks.ask(at) == Some(Answer::Never)) {
        return Chosen::Outcome(SiteAnswer::Refused(layout.no_admitting()));
    }
    let all = Members::<MatchArm>::below(usize::from(layout.count));
    let (mut never, mut always) = (Members::EMPTY, Members::EMPTY);
    for at in all.iter() {
        let each = guard(at);
        match (each.never, each.always) {
            (Some(ask), _) if asks.ask(ask) == Some(Answer::Never) => never.insert(at),
            (_, Some(ask)) if yes(asks, ask) => always.insert(at),
            (None, None) if each.guard == GuardKind::Default => always.insert(at),
            _ => {}
        }
    }
    // Which arms each strictly outranks: a value outranks every type, and a type another it lies
    // strictly under. Open where an ask leaves a pair unranked.
    let mut beats = [Members::<MatchArm>::EMPTY; MOST_KEPT];
    let mut closed = true;
    for a in all.iter() {
        for b in all.iter().filter(|b| *b != a) {
            let (x, y) = (guard(a), guard(b));
            let outranks = match (x.rank, y.rank) {
                (Some(ra), Some(rb)) => match asks.ask(layout.under(ra, rb)) {
                    Some(Answer::Bool(false)) => Some(false),
                    Some(Answer::Bool(true)) => match asks.ask(layout.under(rb, ra)) {
                        Some(Answer::Bool(under)) => Some(!under),
                        _ => None,
                    },
                    _ => None,
                },
                _ => Some(x.guard == GuardKind::Value && y.guard == GuardKind::Type),
            };
            match outranks {
                Some(true) => beats[usize::from(a.index())].insert(b),
                Some(false) => {}
                None => closed = false,
            }
        }
    }
    let guarded: Members<MatchArm> = (always.iter())
        .filter(|at| guard(*at).guard != GuardKind::Default)
        .collect();
    let mut kept = Members::EMPTY;
    for at in all.difference(never).iter() {
        let maybe = !always.contains(at);
        let default = guard(at).guard == GuardKind::Default;
        let outranked = guarded
            .iter()
            .any(|by| default || (maybe && closed && beats[usize::from(by.index())].contains(at)));
        if !outranked {
            kept.insert(at);
        }
    }
    if kept.is_empty() {
        return Chosen::Outcome(SiteAnswer::Refused(layout.no_admitting()));
    }
    let every = kept.difference(always).is_empty();
    let chosen = match kept.len() {
        1 => kept.single().filter(|_| every),
        _ if every && closed => {
            let beaten = (kept.iter()).fold(Members::EMPTY, |beaten, at| {
                beaten.union(beats[usize::from(at.index())])
            });
            let first = kept.difference(beaten);
            match first.single() {
                Some(first) => Some(first),
                None => {
                    let tied = first.len() as u32;
                    return Chosen::Outcome(SiteAnswer::Refused(layout.ambiguous(tied)));
                }
            }
        }
        _ => None,
    };
    Chosen::Kept {
        kept,
        always: always.intersection(kept),
        ranked: closed,
        chosen,
    }
}

/// What a use's selection chooses before any candidate's points are read, or which arms of a
/// `MATCH` run ([`armed`]): an outcome no candidate's points change, or the candidates or arms
/// kept beside the one every binding that agrees on the answers runs.
#[derive(Clone, Copy)]
enum Chosen<I> {
    /// `Never`, undecided or refused.
    Outcome(SiteAnswer),
    Kept {
        kept: Members<I>,
        always: Members<I>,
        ranked: bool,
        chosen: Option<I>,
    },
}

/// The selection over `count` candidates laid out by `layout`: an argument that is `Never` never
/// runs the use. Else each candidate's verdict ([`admits`]): a use none admits is refused in the
/// words the walk refuses it in; past that, a use the text or an answer leaves to the call — an
/// argument a solve reads that is `Any` — refuses its first opaque argument. A *maybe* one an
/// *always* one outranks at the first class never runs. Where every one left always admits, the
/// one the table ranks first is chosen, and several ranked alike are refused.
///
/// Candidates left that take an instance argument at different types are refused
/// (`AmbiguousInstance`) only where no answer the choice read is undecided, so the candidates left
/// are those every binding agreeing on the answers keeps.
fn chosen<'c>(
    layout: &Selecting,
    count: usize,
    candidate: impl Fn(Asked) -> &'c Selectable<'c> + Copy,
    asks: &mut dyn Asks,
) -> Chosen<Asked> {
    let mut watched = Watched { asks, open: false };
    let choice = kept_choice(layout, count, candidate, &mut watched);
    if let (
        Some(split),
        Chosen::Kept {
            kept, chosen: None, ..
        },
    ) = (layout.split, choice)
        && split_instance(layout, count as u16, kept, &mut watched)
        && !watched.open
    {
        return Chosen::Outcome(SiteAnswer::Refused(split));
    }
    choice
}

/// The arm of the refusal of a use no candidate admits: worded through the read of the first
/// argument `asks` find opaque, where one is ([`Opaques::noted`]).
fn none_admits(layout: &Selecting, asks: &mut dyn Asks) -> u16 {
    let opaque = layout.opaque.and_then(|opaque| {
        (0..opaque.count)
            .find(|at| asks.ask(opaque.ask + at) == Some(Answer::Bool(true)))
            .map(|at| opaque.noted + at)
    });
    opaque.unwrap_or(layout.no_admitting())
}

/// [`chosen`] before the candidates left are asked to agree on their instances.
fn kept_choice<'c>(
    layout: &Selecting,
    count: usize,
    candidate: impl Fn(Asked) -> &'c Selectable<'c> + Copy,
    asks: &mut dyn Asks,
) -> Chosen<Asked> {
    let yes = |asks: &mut dyn Asks, at: u16| asks.ask(at) == Some(Answer::Bool(true));
    let arriving = layout.arriving;
    if (0..arriving).any(|at| yes(asks, at)) {
        return Chosen::Outcome(SiteAnswer::Verdict(Verdict::Never));
    }
    let left = layout.left
        || (0..layout.open).any(|at| {
            let at = arriving + 2 * at;
            yes(asks, at) && !yes(asks, at + 1)
        });
    let all = Members::<Asked>::below(count);
    let (mut judged, mut always) = (Members::EMPTY, Members::EMPTY);
    let mut taken = layout.waits;
    // The last instance argument's refusal a candidate was dropped over, and the first need that
    // dropped one, by its position on the list, as the walk words a use left with none.
    let (mut refused, mut dropped) = (layout.refused, layout.dropped);
    for at in all.iter() {
        let admission = admits(candidate(at), left, asks);
        if let Some(refusal) = admission.refused {
            refused = Some(match layout.listed {
                1 => refusal,
                _ => layout.no_instance_at(),
            });
        }
        let position = candidate(at).position;
        if let Some(lacks) = admission.lacks
            && dropped.is_none_or(|(first, _)| position < first)
        {
            dropped = Some((position, lacks));
        }
        taken |= admission.takes;
        match admission.verdict {
            None | Some(Verdict::Never) => {}
            Some(verdict) => {
                judged.insert(at);
                if verdict == Verdict::Always {
                    always.insert(at);
                }
            }
        }
    }
    if judged.is_empty() || !taken {
        let lacks = dropped.and_then(|(_, lacks)| lacks);
        let refusal = refused.or(lacks);
        let refusal = refusal.unwrap_or_else(|| none_admits(layout, asks));
        return Chosen::Outcome(SiteAnswer::Refused(refusal));
    }
    // A use the text or an answer leaves to the call, past the candidates whose instance slot it
    // leaves unfixed: the call would judge an opaque argument by what it carries, so the first one
    // refuses the use.
    if let Some(opaque) = layout.opaque.filter(|_| left) {
        let first = (0..opaque.count).find(|at| yes(asks, opaque.ask + at));
        if let Some(at) = first {
            return Chosen::Outcome(SiteAnswer::Refused(opaque.arm + at));
        }
    }
    let outranks = |asks: &mut dyn Asks, class: u16, a: Asked, b: Asked| match (
        candidate(a).rank,
        candidate(b).rank,
    ) {
        (Some(a), Some(b)) => asks.ask(layout.outranks(class, a, b)),
        _ => None,
    };
    for maybe in judged.difference(always).iter() {
        if always
            .iter()
            .any(|by| outranks(asks, 0, by, maybe) == Some(Answer::Bool(true)))
        {
            judged.remove(maybe);
        }
    }
    let ranks = judged
        .iter()
        .all(|at| candidate(at).one && candidate(at).rank.is_some());
    let mut ranked = ranks && judged.len() > 1;
    'pairs: for class in (0..layout.classes).take_while(|_| ranked) {
        for (a, b) in judged
            .iter()
            .flat_map(|a| judged.iter().map(move |b| (a, b)))
        {
            if a != b && outranks(asks, class, a, b).is_none() {
                ranked = false;
                break 'pairs;
            }
        }
    }
    let mut chosen = None;
    if always == judged {
        chosen = match judged.single() {
            Some(only) => Some(only),
            None if ranked => {
                let mut survivors = judged;
                for class in 0..layout.classes {
                    if survivors.len() <= 1 {
                        break;
                    }
                    let mut beaten = Members::EMPTY;
                    for (a, b) in survivors
                        .iter()
                        .flat_map(|a| survivors.iter().map(move |b| (a, b)))
                    {
                        if a != b && outranks(asks, class, a, b) == Some(Answer::Bool(true)) {
                            beaten.insert(b);
                        }
                    }
                    survivors = survivors.difference(beaten);
                }
                let builtins = survivors.iter().find(|at| candidate(*at).builtin);
                match survivors.single() {
                    Some(only) => Some(only),
                    None => match builtins {
                        Some(builtin) => Some(builtin),
                        None => {
                            // Where every one left is outranked, none ranks first, and the use
                            // is refused as one none admits.
                            let refusal = match survivors.len() {
                                0 => none_admits(layout, asks),
                                tied => layout.ambiguous(tied as u32),
                            };
                            return Chosen::Outcome(SiteAnswer::Refused(refusal));
                        }
                    },
                }
            }
            None => None,
        };
    }
    Chosen::Kept {
        kept: judged,
        always,
        ranked,
        chosen,
    }
}

/// Whether the candidates `kept`, among `count`, take some instance argument at different types:
/// a member argument a binding finds quantified, or a quantified function. No instance is the one
/// every run of the use takes.
fn split_instance(
    layout: &Selecting,
    count: u16,
    kept: Members<Asked>,
    asks: &mut dyn Asks,
) -> bool {
    let no = |asks: &mut dyn Asks, at: u16| asks.ask(at) == Some(Answer::Bool(false));
    (0..layout.members + layout.schemes).any(|argument| {
        let mut pairs =
            (kept.iter()).flat_map(|a| kept.iter().filter(move |b| a < *b).map(move |b| (a, b)));
        let quantified = argument >= layout.members || no(asks, layout.plain(argument, count));
        kept.len() > 1
            && quantified
            && pairs.any(|(a, b)| no(asks, layout.agree(argument, count, a.index(), b.index())))
    })
}

/// The answers `asks` gives, noting whether any read is undecided.
struct Watched<'w> {
    asks: &'w mut dyn Asks,
    open: bool,
}

impl Asks for Watched<'_> {
    fn ask(&mut self, index: u16) -> Option<Answer> {
        let answer = self.asks.ask(index);
        self.open |= answer.is_none();
        answer
    }
}

/// What a candidate admits ([`admits`]): its verdict, `None` where an instance argument's check
/// drops it, beside the arm of the refusal a lone candidate so dropped is refused in; and, where
/// its builtin's need drops it, the arm of what the argument lacks, where the need was narrowed by
/// a name.
struct Admission {
    verdict: Option<Verdict>,
    /// Whether it takes the arguments' static types whole.
    takes: bool,
    refused: Option<u16>,
    lacks: Option<Option<u16>>,
}

/// `each`'s verdict: `None` where an instance argument's slot is no one type or no instance lies
/// under it, else its verdict, *never* where a need drops it, at most *maybe* where a surfaced key
/// or a slot left undecided holds it. One that takes only some of the types its arguments are held
/// at never runs, unless the use is `left` to the call: what an argument the load knows nothing of
/// carries decides there.
fn admits(each: &Selectable<'_>, left: bool, asks: &mut dyn Asks) -> Admission {
    let mut unfixed = false;
    for check in each.checks {
        match asks.ask(check.ask) {
            Some(Answer::Bool(answer)) if answer == check.when => {
                return Admission {
                    verdict: None,
                    takes: false,
                    refused: Some(check.refusal),
                    lacks: None,
                };
            }
            None if check.exact => unfixed = true,
            _ => {}
        }
    }
    let mut verdict = match each.verdict.and_then(|verdict| asks.ask(verdict)) {
        Some(Answer::Verdict(Verdict::Maybe)) if !left => Verdict::Never,
        Some(Answer::Verdict(verdict)) => verdict,
        _ => Verdict::Maybe,
    };
    let mut lacks = None;
    if verdict != Verdict::Never
        && let Some(need) = each.needs.iter().find(|need| drops(asks, need))
    {
        verdict = Verdict::Never;
        let (from, to) = need.lacks;
        let mut named = each.lacks[usize::from(from)..usize::from(to)].iter();
        lacks = Some(
            named
                .find(|lack| {
                    lack.ask
                        .is_none_or(|ask| asks.ask(ask) == Some(Answer::Bool(true)))
                })
                .map(|lack| lack.refusal),
        );
    }
    let takes = verdict == Verdict::Always;
    if let Some(exact) = each.surfaced {
        verdict = match verdict {
            Verdict::Never if exact => Verdict::Never,
            _ => Verdict::Maybe,
        };
    }
    if unfixed && verdict == Verdict::Always {
        verdict = Verdict::Maybe;
    }
    Admission {
        verdict: Some(verdict),
        takes,
        refused: None,
        lacks,
    }
}

/// What each candidate of a use, or each arm of a `MATCH`, does at its call ([`Run`]), read off
/// one pass over the decision ([`Selection::runs`], [`ArmChoice::runs`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Runs<I> {
    selected: Members<I>,
    may: Members<I>,
    /// Those a binding decides.
    open: Members<I>,
}

impl<I: Member> Runs<I> {
    /// What the member `at` does: `None` where a binding decides it.
    pub fn of(&self, at: I) -> Option<Run> {
        if self.open.contains(at) {
            return None;
        }
        Some(match (self.selected.contains(at), self.may.contains(at)) {
            (true, _) => Run::Selected,
            (_, true) => Run::May,
            _ => Run::Never,
        })
    }

    /// The member every binding selects.
    pub fn selected(&self) -> Option<I> {
        self.selected.difference(self.open).iter().next()
    }

    /// What each member does as `chosen` decides it: the one chosen is selected and the rest never
    /// run, else those kept may run. `None` where the use is refused or never runs.
    fn chosen(chosen: Chosen<I>) -> Option<Self> {
        let (selected, may) = match chosen {
            Chosen::Outcome(_) => return None,
            Chosen::Kept {
                chosen: Some(chosen),
                ..
            } => (Members::only(chosen), Members::EMPTY),
            Chosen::Kept { kept, .. } => (Members::EMPTY, kept),
        };
        Some(Runs {
            selected,
            may,
            open: Members::EMPTY,
        })
    }

    /// What each member does where one completion gives `one` and another `other`: what the two
    /// agree on, the rest left open.
    fn agreed(one: Self, other: Self) -> Self {
        let differ = |a: Members<I>, b: Members<I>| a.difference(b).union(b.difference(a));
        Runs {
            open: (one.open.union(other.open))
                .union(differ(one.selected, other.selected))
                .union(differ(one.may, other.may)),
            ..one
        }
    }
}

/// What each of `all` does as `decide` decides it, read under every answer an undecided ask of
/// `asks` may give, `question` the question at an index: what every such completion that returns a
/// value agrees on, and *never* where none does. A member two completions disagree on is left
/// open, as is every one where more completions than [`MOST_COMPLETIONS`] are read, or one reads
/// more undecided asks than [`MOST_OPEN`].
fn completed<'q, I: Member>(
    all: Members<I>,
    (asks, question): (&mut dyn Asks, &dyn Fn(u16) -> Question<'q>),
    decide: &mut dyn FnMut(&mut Completing<'q, '_>) -> Option<Runs<I>>,
) -> Runs<I> {
    let open = Runs {
        selected: Members::EMPTY,
        may: Members::EMPTY,
        open: all,
    };
    let mut trail = Trail::default();
    let mut agreed = None;
    for _ in 0..MOST_COMPLETIONS {
        let mut completing = Completing {
            asks: &mut *asks,
            question,
            trail: &mut trail,
            read: 0,
        };
        let runs = decide(&mut completing);
        if trail.over {
            return open;
        }
        agreed = match (agreed, runs) {
            (Some(agreed), Some(runs)) => Some(Runs::agreed(agreed, runs)),
            (agreed, runs) => agreed.or(runs),
        };
        if agreed.is_some_and(|agreed| all.difference(agreed.open).is_empty()) {
            return open;
        }
        if !trail.advance() {
            return agreed.unwrap_or(Runs {
                open: Members::EMPTY,
                ..open
            });
        }
    }
    open
}

/// A use's selection decision as a value: its asks, written over names, its layout and its
/// candidates, which the call's type and a content tree's call keep so a binding decides which
/// candidate runs ([`Selection::runs`]). The decision reads no point's upper end and no route.
///
/// An ask that pairs two candidates is not stored: the selection holds what each candidate is
/// paired by, and builds the question as it is read ([`ask`](Self::ask)), so closing, laying and
/// hashing it touch each candidate's types once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Selection<'a> {
    /// The asks that pair no candidates: those below [`Selecting::agrees`], then each member
    /// argument's [`Selecting::plain`].
    pub asks: &'a [Question<'a>],
    /// What each candidate takes each instance argument at ([`Selectable::wanted`]), argument by
    /// argument; empty where the candidates cannot split.
    pub taken: &'a [Parametric],
    /// The shape each ranked candidate ranks by; empty where no two rank.
    pub ranked: &'a [Shaped<'a>],
    pub layout: Selecting,
    pub candidates: &'a [Selectable<'a>],
}

impl<'a> Selection<'a> {
    /// The question at `index`.
    pub fn ask(&self, index: u16) -> Question<'a> {
        match self.layout.placed(index) {
            Placed::Stored(at) => self.asks[usize::from(at)],
            Placed::Agree { argument, a, b } => {
                paired();
                let taken = self.taken_at(argument);
                Question::Same {
                    a: taken[usize::from(a)].into(),
                    b: taken[usize::from(b)].into(),
                }
            }
            Placed::Outranks { class, a, b } => {
                paired();
                Question::Outranks {
                    a: self.ranked[usize::from(a)],
                    b: self.ranked[usize::from(b)],
                    class,
                }
            }
        }
    }

    /// What each candidate takes the instance argument `argument` at.
    fn taken_at(&self, argument: u16) -> &'a [Parametric] {
        let count = self.candidates.len();
        &self.taken[usize::from(argument) * count..][..count]
    }

    /// Hand `each` every type the asks name.
    pub fn each_type(&self, each: &mut dyn FnMut(DeclaredType<Parametric>)) {
        let each = &mut |ty| {
            read_types(1);
            each(ty);
        };
        let (asks, plain) = self.asks.split_at(usize::from(self.layout.agrees));
        asks.iter().for_each(|ask| ask.each_type(each));
        if !self.taken.is_empty() {
            for argument in 0..self.layout.members + self.layout.schemes {
                if let Some(plain) = plain.get(usize::from(argument)) {
                    plain.each_type(each);
                }
                (self.taken_at(argument).iter()).for_each(|ty| each((*ty).into()));
            }
        }
        self.ranked.iter().for_each(|shape| shape.each_type(each));
    }

    /// Its decision from the answers `asks` gives ([`selected`]): the walk takes it at the load,
    /// a binding from its stored question.
    pub fn decide(&self, asks: &mut dyn Asks) -> SiteAnswer {
        let candidates = self.candidates;
        selected(
            &self.layout,
            |at| &candidates[usize::from(at.index())],
            asks,
        )
    }

    /// What each candidate does at its call as [`chosen`] decides it, read under every answer an
    /// undecided ask may give ([`completed`]); a lone candidate kept, retyped to its surfaced
    /// head, is selected.
    pub fn runs(&self, asks: &mut dyn Asks) -> Runs<Asked> {
        let candidates = self.candidates;
        let candidate = |at: Asked| &candidates[usize::from(at.index())];
        let count = candidates.len();
        let question = &|index| self.ask(index);
        completed(Members::below(count), (asks, question), &mut |completing| {
            let runs = Runs::chosen(chosen(&self.layout, count, candidate, completing))?;
            let lone = (runs.may.single()).and_then(|at| Some((at, candidate(at).retyped?)));
            let Some((at, retyped)) = lone else {
                return Some(runs);
            };
            // No other candidate reads this ask, so left undecided it opens this one alone.
            let (selected, open) = match completing.settled(retyped) {
                Some(Answer::Bool(true)) => (Members::only(at), Members::EMPTY),
                Some(_) => return Some(runs),
                None => (Members::EMPTY, Members::only(at)),
            };
            Some(Runs {
                selected,
                may: Members::EMPTY,
                open,
            })
        })
    }

    /// [`runs`](Self::runs) with each ask answered rigidly: what each candidate does as every
    /// binding of the names the asks are written over agrees.
    pub fn rigid_runs(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
    ) -> Runs<Asked> {
        self.runs(&mut AskedBy(|index: u16| {
            rigid_answer(types, scratch, &NoNames, &self.ask(index))
        }))
    }

    /// Each of its candidates, by its position among those asked.
    pub fn asked(&self) -> impl Iterator<Item = (Asked, &'a Selectable<'a>)> {
        Members::below(self.candidates.len())
            .iter()
            .zip(self.candidates)
    }

    /// This selection with its slices laid again through `lay`.
    pub fn laid<'to>(&self, lay: impl Lays<'to>) -> Selection<'to> {
        Selection {
            asks: collect(lay, self.asks.iter().map(|ask| ask.laid(lay))),
            taken: collect(lay, self.taken.iter().copied()),
            ranked: collect(lay, self.ranked.iter().map(|shape| shape.laid(lay))),
            layout: self.layout,
            candidates: collect(lay, self.candidates.iter().map(|each| each.laid(lay))),
        }
    }

    /// This selection with every type its asks name mapped by `declared`, laid through `lay`.
    pub fn mapped<'x>(&self, lay: impl Lays<'x>, declared: &mut Substitute<'_>) -> Selection<'x> {
        let (asks, taken, ranked) = (self.asks, self.taken, self.ranked);
        let declared = &mut |ty| {
            read_types(1);
            declared(ty)
        };
        Selection {
            asks: lay.fill(asks.len(), |at| asks[at].mapped(lay, declared)),
            taken: lay.fill(taken.len(), |at| parametric(declared, taken[at])),
            ranked: lay.fill(ranked.len(), |at| ranked[at].mapped(lay, declared)),
            layout: self.layout,
            candidates: collect(lay, self.candidates.iter().map(|each| each.laid(lay))),
        }
    }

    /// Feed `hasher` the selection's content, alike across two lays: every field the decision
    /// reads, each ask it stores, then what its pairs are built from.
    pub fn fed(&self, hasher: &mut DigestHasher) {
        let Selecting {
            listed,
            single,
            arriving,
            open,
            ranked,
            classes,
            ranks,
            refusals,
            refused,
            dropped,
            members,
            schemes,
            agrees,
            split,
            left,
            waits,
            opaque,
            no_admitting,
            no_instance_at,
            ambiguous,
            own,
        } = self.layout;
        for count in [
            no_admitting,
            no_instance_at,
            ambiguous.0,
            ambiguous.1,
            own.0,
            own.1,
            listed,
            u16::from(single),
            arriving,
            open,
            ranked,
            classes,
            ranks,
            members,
            schemes,
            agrees,
        ] {
            hasher.count(usize::from(count));
        }
        let optional = |at: Option<u16>| at.map_or(0, |at| usize::from(at) + 1);
        hasher
            .count(usize::from(refusals))
            .count(optional(refused))
            .count(optional(dropped.map(|(position, _)| position.0)))
            .count(optional(dropped.and_then(|(_, lacks)| lacks)))
            .count(optional(split))
            .count(usize::from(left))
            .count(usize::from(waits))
            .count(optional(opaque.map(|opaque| opaque.ask)))
            .count(optional(opaque.map(|opaque| opaque.arm)))
            .count(optional(opaque.map(|opaque| opaque.noted)))
            .count(optional(opaque.map(|opaque| opaque.count)));
        hasher.count(self.candidates.len());
        for each in self.candidates {
            let bits = usize::from(each.one) | usize::from(each.builtin) << 1;
            hasher
                .count(usize::from(each.position.0))
                .count(bits)
                .count(optional(each.retyped))
                .count(optional(each.rank))
                .count(optional(each.verdict))
                .count(each.surfaced.map_or(0, |exact| 1 + usize::from(exact)));
            hasher.count(each.checks.len());
            for check in each.checks {
                hasher
                    .count(usize::from(check.ask))
                    .count(usize::from(check.when))
                    .count(usize::from(check.exact))
                    .count(usize::from(check.refusal));
            }
            hasher.count(each.needs.len());
            for need in each.needs {
                hasher
                    .count(usize::from(need.satisfies))
                    .count(usize::from(need.lacks.0))
                    .count(usize::from(need.lacks.1));
                match need.narrowed {
                    None => _ = hasher.count(0),
                    Some((gate, answer, narrowed)) => {
                        hasher.count(1).count(usize::from(gate));
                        answer_fed(hasher, answer);
                        hasher.count(usize::from(narrowed));
                    }
                }
            }
            hasher.count(each.lacks.len());
            for lack in each.lacks {
                hasher
                    .count(optional(lack.ask))
                    .count(usize::from(lack.refusal));
            }
            hasher.count(optional(each.points.map(|points| points.len() as u16)));
            for point in each.points.unwrap_or_default() {
                hasher
                    .count(usize::from(point.exact))
                    .count(optional(point.carried));
            }
        }
        hasher.count(self.asks.len());
        for ask in self.asks {
            ask.fed(hasher);
        }
        hasher.count(self.taken.len());
        for ty in self.taken {
            hasher.feed(ty.digest());
        }
        hasher.count(self.ranked.len());
        for shape in self.ranked {
            shape.places_fed(hasher);
            shape.each_type(&mut |ty| _ = hasher.feed(ty.digest()));
        }
    }
}

/// Which arms of a `MATCH` run, as a value: its asks, written over names, its layout and
/// its arms, which the `MATCH`'s type keeps so a binding decides what each arm does
/// ([`ArmChoice::runs`]). An ask that pairs two arms is built as it is read, as a
/// [`Selection`]'s is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ArmChoice<'a> {
    /// The asks that pair no arms: those below [`ArmsLayout::ranks`].
    pub asks: &'a [Question<'a>],
    /// The type each ranked arm ranks by; empty where no two rank.
    pub typed: &'a [Parametric],
    pub layout: ArmsLayout,
    pub guards: &'a [GuardAsks],
}

impl<'a> ArmChoice<'a> {
    /// The question at `index`.
    pub fn ask(&self, index: u16) -> Question<'a> {
        let Some(at) = index.checked_sub(self.layout.ranks) else {
            return self.asks[usize::from(index)];
        };
        paired();
        let (a, b) = apart(at, self.layout.ranked);
        Question::Under {
            a: self.typed[usize::from(a)],
            b: self.typed[usize::from(b)],
        }
    }

    /// Hand `each` every type the asks name.
    pub fn each_type(&self, each: &mut dyn FnMut(DeclaredType<Parametric>)) {
        let each = &mut |ty| {
            read_types(1);
            each(ty);
        };
        self.asks.iter().for_each(|ask| ask.each_type(each));
        self.typed.iter().for_each(|ty| each((*ty).into()));
    }

    /// Which arms run as [`armed`] decides it over the answers `asks` gives, beside the answer it
    /// gives the question: `Err` that answer where the `MATCH` is refused or never runs.
    pub fn kept(&self, asks: &mut dyn Asks) -> (SiteAnswer, Result<ArmsKept, ()>) {
        let guards = self.guards;
        let chosen = armed(&self.layout, |at| guards[usize::from(at.index())], asks);
        let kept = match chosen {
            Chosen::Outcome(_) => Err(()),
            Chosen::Kept {
                kept,
                always,
                ranked,
                chosen,
            } => Ok(ArmsKept {
                kept,
                always,
                ranked,
                chosen,
            }),
        };
        (arms_answer(&self.layout, chosen), kept)
    }

    /// What each arm does as [`armed`] decides it, read under every answer an undecided ask may
    /// give ([`completed`]).
    pub fn runs(&self, asks: &mut dyn Asks) -> Runs<MatchArm> {
        let guards = self.guards;
        let guard = |at: MatchArm| guards[usize::from(at.index())];
        let (all, question) = (Members::below(guards.len()), &|index| self.ask(index));
        completed(all, (asks, question), &mut |completing| {
            Runs::chosen(armed(&self.layout, guard, completing))
        })
    }

    /// [`runs`](Self::runs) with each ask answered rigidly: what each arm does as every binding of
    /// the names the asks are written over agrees.
    pub fn rigid_runs(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
    ) -> Runs<MatchArm> {
        self.runs(&mut AskedBy(|index: u16| {
            rigid_answer(types, scratch, &NoNames, &self.ask(index))
        }))
    }

    /// Each of its arms, by its position as written.
    pub fn arms(&self) -> impl Iterator<Item = MatchArm> + use<> {
        Members::below(self.guards.len()).iter()
    }

    /// This choice with its slices laid again through `lay`.
    pub fn laid<'to>(&self, lay: impl Lays<'to>) -> ArmChoice<'to> {
        ArmChoice {
            asks: collect(lay, self.asks.iter().map(|ask| ask.laid(lay))),
            typed: collect(lay, self.typed.iter().copied()),
            layout: self.layout,
            guards: collect(lay, self.guards.iter().copied()),
        }
    }

    /// This choice with every type its asks name mapped by `declared`, laid through `lay`.
    pub fn mapped<'x>(&self, lay: impl Lays<'x>, declared: &mut Substitute<'_>) -> ArmChoice<'x> {
        let (asks, typed) = (self.asks, self.typed);
        let declared = &mut |ty| {
            read_types(1);
            declared(ty)
        };
        ArmChoice {
            asks: lay.fill(asks.len(), |at| asks[at].mapped(lay, declared)),
            typed: lay.fill(typed.len(), |at| parametric(declared, typed[at])),
            layout: self.layout,
            guards: collect(lay, self.guards.iter().copied()),
        }
    }

    /// Feed `hasher` the choice's content, alike across two lays: its layout, each arm's asks,
    /// then each ask it stores and each type its pairs are built from.
    pub fn fed(&self, hasher: &mut DigestHasher) {
        let ArmsLayout {
            count,
            arriving,
            opaque,
            covered,
            ranks,
            ranked,
        } = self.layout;
        for count in [count, arriving, ranks, ranked] {
            hasher.count(usize::from(count));
        }
        let optional = |at: Option<u16>| at.map_or(0, |at| usize::from(at) + 1);
        hasher.count(optional(opaque)).count(optional(covered));
        for each in self.guards {
            hasher
                .count(each.guard as usize)
                .count(optional(each.never))
                .count(optional(each.always))
                .count(optional(each.rank));
        }
        hasher.count(self.asks.len());
        for ask in self.asks {
            ask.fed(hasher);
        }
        hasher.count(self.typed.len());
        for ty in self.typed {
            hasher.feed(ty.digest());
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How many types the walks over a selection's or an arm choice's asks read, and how many asks
    /// of a pair they built: what a test reads to see a use cost no more than its pairs.
    pub static PAIRING: std::cell::Cell<[usize; 2]> = const { std::cell::Cell::new([0; 2]) };
}

/// Count `types` types a walk over a selection's or an arm choice's asks reads, in a test build.
#[inline]
fn read_types(types: usize) {
    #[cfg(test)]
    PAIRING.with(|counts| counts.set([counts.get()[0] + types, counts.get()[1]]));
    #[cfg(not(test))]
    let _ = types;
}

/// Count an ask built from the pair it is of, in a test build.
#[inline]
fn paired() {
    #[cfg(test)]
    PAIRING.with(|counts| counts.set([counts.get()[0], counts.get()[1] + 1]));
}

/// Asks answered by a function of their index.
pub struct AskedBy<F>(pub F);

impl<F: FnMut(u16) -> Option<Answer>> Asks for AskedBy<F> {
    fn ask(&mut self, index: u16) -> Option<Answer> {
        (self.0)(index)
    }
}

/// The most completions of a selection's undecided asks [`Selection::runs`] reads.
const MOST_COMPLETIONS: usize = 64;

/// The most undecided asks one completion answers.
const MOST_OPEN: usize = 8;

/// Where an enumeration of a decision's undecided asks stands: the answer each undecided ask read
/// takes, by the order the decision reads them, beside how many answers it has. A decision reads
/// its asks in an order its answers fix, so advancing the deepest answer first visits each
/// completion once.
#[derive(Default)]
struct Trail {
    taken: [u8; MOST_OPEN],
    counts: [u8; MOST_OPEN],
    /// The ask each depth answered, so a second read of it in one completion answers alike.
    asked: [u16; MOST_OPEN],
    len: usize,
    /// Whether a completion read more undecided asks than the trail holds.
    over: bool,
}

impl Trail {
    /// Move to the next completion: `false` where every one was visited.
    fn advance(&mut self) -> bool {
        while let Some(last) = self.len.checked_sub(1) {
            if self.taken[last] + 1 < self.counts[last] {
                self.taken[last] += 1;
                return true;
            }
            self.len = last;
        }
        false
    }
}

/// Asks answered as given, each undecided one by the answer the trail takes for it.
struct Completing<'q, 'a> {
    asks: &'a mut dyn Asks,
    /// The question at an index.
    question: &'a dyn Fn(u16) -> Question<'q>,
    trail: &'a mut Trail,
    /// How many undecided asks this completion has read.
    read: usize,
}

impl Completing<'_, '_> {
    /// The answer to the ask at `index` where it is settled: as given, or as this completion
    /// takes it; `None` where the ask is undecided and this completion has not read it.
    fn settled(&mut self, index: u16) -> Option<Answer> {
        if let Some(answer) = self.asks.ask(index) {
            return Some(answer);
        }
        let depth = (0..self.read).find(|depth| self.trail.asked[*depth] == index)?;
        Some((self.question)(index).nth_answer(u32::from(self.trail.taken[depth])))
    }
}

impl Asks for Completing<'_, '_> {
    fn ask(&mut self, index: u16) -> Option<Answer> {
        if let Some(answer) = self.settled(index) {
            return Some(answer);
        }
        let trail = &mut *self.trail;
        let question = (self.question)(index);
        let depth = self.read;
        if depth == MOST_OPEN {
            trail.over = true;
            return None;
        }
        if depth == trail.len {
            trail.taken[depth] = 0;
            trail.counts[depth] = question.answer_count() as u8;
            trail.asked[depth] = index;
            trail.len += 1;
        }
        self.read += 1;
        Some(question.nth_answer(u32::from(trail.taken[depth])))
    }
}

/// Whether `need` drops its candidate: its argument may not satisfy it.
fn drops(asks: &mut dyn Asks, need: &Need) -> bool {
    let satisfies = match need.narrowed {
        Some((gate, answer, narrowed)) if asks.ask(gate) == Some(answer) => narrowed,
        _ => need.satisfies,
    };
    asks.ask(satisfies) == Some(Answer::Never)
}
