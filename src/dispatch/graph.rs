//! Koan's **fact domain** over the binding graph: what a name is bound to, how a question is asked
//! of names bound to content, how a term over names is applied to a binding, and how a term
//! mentions the names it is over ([the binding graph](../../design/binding-graph.md),
//! [the crate's contract](../../bindgraph/README.md#the-domains-contract)).
//!
//! A name of the graph is one of the variables the types a question or a term names are written
//! over ([`NameVariable`]): a site name's lexical level, or a derived name (an answered name, or a
//! module binder's carried name). A module binder's **content name** is no variable: a question
//! reads it only through a view's carrier or a tree's identity over the binder.
//!
//! [`Content`] is what a binding gives a name: a type, the type a module carries, or a module's
//! digest beside its bare signature and sealing. A type may still be written over a caller's
//! names left open, each a [`DerivedTerm::Open`] named by its address, never by a lexical level:
//! two bodies number their names alike, so a level would relate a caller's open name to a
//! callee's own. An answered name no answer gives content is its [`DerivedTerm::Rigid`]. Each
//! carries the two closed bounds the name is known to lie between.
//!
//! - [`ask`] writes each content into the question's positions and asks the closed door, or the
//!   rigid answer where a position stays open. Each position whose content holds an open variable
//!   or a rigid is freshened apart from every other position, so no judgement relates two. A path
//!   class's variable it reads through module substitution over the class recipes the fold laid
//!   and the contents the binding gives the names a recipe reads, its content tree substituted
//!   under the binding ([`Modules`]).
//! - [`apply`] writes a binding into a term, each name it leaves open written as its open
//!   variable, and refuses where a derived name's rule cannot compute over the content. A module
//!   a call passes by its content tree is applied through tree application, as a frame binds the
//!   callee's parameter; a leaf a binding gives a carried type alone passes that type retyped.
//! - [`union`] is the crate's union of contents, and [`unknown`] what a term writes for a name
//!   known by its bounds alone.
//! - [`GraphDomain`] is the crate's domain over a base's [`GraphFacts`]: each of the above over
//!   the names the fold laid ([the fold](crate::build::lay)), which also classes each name a term
//!   mentions as the crate's growth check reads it.
//!
//! Every function here is closed over its inputs and types no statement; the walk is not reached.
//! So are [tree application](self::trees) and [module substitution](self::classes), over the laid facts and
//! a binding's content their traits hand them: the walk is one caller of each.

pub(super) mod classes;
mod modules;
#[cfg(test)]
mod tests;
pub(super) mod trees;

use std::cell::Cell;
use std::hash::{Hash, Hasher};

use bindgraph::{
    Answers, Binding, Bound, Bounds, Domain, Doors, EdgeId, End, Known, NameId, NodeId, QuestionId,
    Read, Resting,
};

use self::classes::Classes;
pub use self::modules::Modules;
use self::modules::Substituting;

use crate::build::lay::{
    AskId, ClosedKey, GraphAnswers, GraphFacts, GraphKept, GraphTerm, Instances, NameKind,
    NameVariable, TermId, TreeReading,
};
use crate::memory::{BumpAllocator, BumpVec, DigestTable, collect, resident};
use crate::scope::{
    Answer, Bare, Binds, CloseLaying, Closed, Closer, Decision, DerivedName, DerivedTerm, Identity,
    LoadFacts, NameAddress, Payload, Question, Resolved, Segment, ShapeError, ShapeKind,
    SiteAnswer, SiteRule, Spellings, Unknown, answer, free_variables, rebound, rigid_answer,
    spelled_point,
};
use crate::symbols::SymbolInterner;
use crate::type_lattice::{
    DeclaredType, DerivedId, Interval, KType, Parametric, PathClass, Side, Variable, is_subtype_of,
    meet, read_through,
};
use crate::values::digest::{DigestHasher, Tag};
use crate::values::{Chain, ContentDigest};

/// What a binding gives one name of the graph.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Content<'c> {
    /// A type: closed, or written over a caller's names left open, each its open variable.
    Type(DeclaredType<Parametric>),
    /// The type a module binder's module carries: its carried name's content.
    Carried(KType),
    /// A module binder's content name's: its module's value digest, beside its bare signature and
    /// sealing.
    Module {
        digest: ContentDigest,
        bare: Bare<'c>,
    },
}

impl Content<'_> {
    /// The closed type it is, or the one its module carries.
    fn carries(self, types: &Chain<'_, '_, '_, '_>) -> Option<KType> {
        match self {
            Content::Carried(carried) => Some(carried),
            Content::Type(DeclaredType::Type(ty)) => types.concrete(ty),
            Content::Type(DeclaredType::Scheme(_)) | Content::Module { .. } => None,
        }
    }
}

impl Content<'_> {
    /// The content's digest: a type's handle digest, a carried type's, or a module's value digest
    /// folded with its bare signature's and sealing's handles. Never a region handle, which dies
    /// and is reused.
    pub fn digest(&self) -> u128 {
        let mut hasher = DigestHasher::new(Tag::Content);
        match *self {
            Content::Type(ty) => {
                hasher.count(0).feed(ty.digest());
            }
            Content::Carried(carried) => {
                hasher.count(1).feed(DeclaredType::Type(carried).digest());
            }
            Content::Module { digest, bare } => {
                hasher.count(2).digest(digest);
                hasher.feed(bare.signature.map(|ty| DeclaredType::Type(ty).digest()));
                if let Some(sealing) = bare.sealing {
                    let signature = DeclaredType::Type(sealing.underlying_signature).digest();
                    hasher.count(1).feed(signature).digest(sealing.underlying);
                    // A record's carriers are a function of `to`.
                    let record = sealing.record;
                    for ty in [record.application, record.from, record.to] {
                        hasher.feed(DeclaredType::Type(ty).digest());
                    }
                }
            }
        }
        hasher.finished().bits()
    }
}

impl Hash for Content<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u128(self.digest());
    }
}

/// One name a question or a term is over: the variable it is in their types, `None` for a module
/// binder's content name, its address and declared bounds, and its content, `None` where it is open
/// at those bounds. A name known by other bounds holds the variable [`unknown`] writes for it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Named<'c> {
    pub variable: Option<NameVariable>,
    pub address: NameAddress,
    pub lower: KType,
    pub upper: KType,
    pub content: Option<Content<'c>>,
}

/// The derived names the domain reads, and where it lays the names it mints: `names` finds a
/// name's term by its id, and a minted name is named through `spellings` and handed to `laid`.
#[derive(Clone, Copy)]
pub struct Naming<'n> {
    pub names: &'n dyn Fn(DerivedId) -> Option<DerivedName<'n>>,
    pub spellings: Spellings<'n>,
    pub laid: &'n dyn Fn(DerivedName<'_>),
}

impl Naming<'_> {
    /// The derived name of `term`: the one `names` holds, else named and laid.
    fn named(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        term: DerivedTerm<'_>,
    ) -> Parametric {
        if let Some(held) = (self.names)(term.id()) {
            return held.ty;
        }
        let name = self.spellings.named((types, scratch), term);
        (self.laid)(name);
        name.ty
    }

    /// Whether the derived name `id` is a rigid or an open variable.
    fn unknown(&self, id: DerivedId) -> bool {
        (self.names)(id).is_some_and(|name| {
            matches!(
                name.term,
                DerivedTerm::Rigid { .. } | DerivedTerm::Open { .. }
            )
        })
    }
}

/// A binding written in by name variable: each beside the type written for it, beside every name
/// the binding gives content, which module substitution reads. What it makes each path class and
/// each derived name it meets is kept in `kept`, so a closing under it works each out once, however
/// often a type shares it or a substitution re-enters it; a domain's asks under one binding share
/// one ([`Bindings`]).
struct Writes<'w, 'n, 'g> {
    written: &'w [(NameVariable, Parametric)],
    named: &'w [Named<'g>],
    modules: Option<Modules<'w, 'g>>,
    naming: Naming<'n>,
    kept: &'w Kept<'w>,
}

/// What one binding makes each path class and each derived name, and how it decides each use's
/// selection and each `MATCH`'s arms, laid in a scratch as it is worked out: what a [`Writes`]
/// reads before working one out.
struct Kept<'k> {
    scratch: BumpAllocator<'k>,
    classes: DigestTable<'k, (PathClass, Option<Resolved>)>,
    derived: DigestTable<'k, (DerivedId, Option<Parametric>)>,
    decisions: DigestTable<'k, (ContentDigest, Decision)>,
    /// What each open tree the binding's names hold carries, by its identity, once a class asks.
    holding: Cell<Option<&'k [(Identity, KType)]>>,
}

impl<'k> Kept<'k> {
    fn new(scratch: BumpAllocator<'k>) -> Self {
        Kept {
            scratch,
            classes: DigestTable::new(scratch),
            derived: DigestTable::new(scratch),
            decisions: DigestTable::new(scratch),
            holding: Cell::new(None),
        }
    }

    /// `holding`, listed by `list` where no class asked before.
    fn holding<'x>(
        &self,
        list: impl FnOnce() -> BumpVec<'x, (Identity, KType)>,
    ) -> &'k [(Identity, KType)] {
        self.holding.get().unwrap_or_else(|| {
            let listed = collect(self.scratch, list().into_iter());
            self.holding.set(Some(listed));
            listed
        })
    }
}

/// The value `table` keeps for `key`, homed at `word`.
fn kept_at<K: Copy + Eq, V: Copy>(table: &DigestTable<'_, (K, V)>, word: u64, key: K) -> Option<V> {
    table
        .find(word, |(held, _)| *held == key)
        .map(|(_, value)| *value)
}

/// Keeps `value` for `key` in `table`, homed at `word`, unless a re-entry kept one first.
fn keep_at<'k, K: Copy + Eq, V: Copy>(
    (table, scratch): (&DigestTable<'k, (K, V)>, BumpAllocator<'k>),
    word: u64,
    key: K,
    value: V,
) {
    if kept_at(table, word, key).is_none() {
        table.insert_at(scratch, word, resident(scratch, (key, value)));
    }
}

/// The bindings one domain's asks are asked under, each beside what it keeps: two asks
/// whose names hold the same contents, read in the same body, share their answers. What an ask
/// writes for its names is a function of the names, in one domain, so it is no part of the key.
/// Laid in the domain's scratch, they die with it.
pub struct Bindings<'d> {
    scratch: BumpAllocator<'d>,
    held: DigestTable<'d, (BindingKey<'d>, Kept<'d>)>,
}

/// An ask's binding: the body it is read in, since a class reads it, and its names.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct BindingKey<'k> {
    segment: Segment,
    named: &'k [Named<'k>],
}

impl<'d> Bindings<'d> {
    pub fn new(scratch: BumpAllocator<'d>) -> Self {
        Bindings {
            scratch,
            held: DigestTable::new(scratch),
        }
    }

    /// What the binding `named` holds, read in the body `segment`, keeps: found, or laid empty.
    fn under(&self, segment: Segment, named: &'d [Named<'d>]) -> &'d Kept<'d> {
        use std::hash::BuildHasher;
        let key = BindingKey { segment, named };
        let word =
            std::hash::BuildHasherDefault::<std::hash::DefaultHasher>::default().hash_one(key);
        if let Some((_, kept)) = self.held.find(word, |(held, _)| *held == key) {
            return kept;
        }
        #[cfg(test)]
        BINDINGS_LAID.with(|count| count.set(count.get() + 1));
        let entry = resident(self.scratch, (key, Kept::new(self.scratch)));
        self.held.insert_at(self.scratch, word, entry);
        &entry.1
    }
}

impl<'w, 'n, 'g> Writes<'w, 'n, 'g> {
    /// The binding `written` and `named` hold, keeping its answers in `kept`.
    fn new(
        (written, named): (&'w [(NameVariable, Parametric)], &'w [Named<'g>]),
        modules: Option<Modules<'w, 'g>>,
        naming: Naming<'n>,
        kept: &'w Kept<'w>,
    ) -> Self {
        Writes {
            written,
            named,
            modules,
            naming,
            kept,
        }
    }
}

impl Writes<'_, '_, '_> {
    fn find(&self, variable: NameVariable) -> Option<Parametric> {
        (self.written.iter()).find_map(|(held, ty)| (*held == variable).then_some(*ty))
    }

    /// The type the binding gives `unknown`: a type name's closed type, or the type a module
    /// binder's module carries.
    fn given(&self, types: &Chain<'_, '_, '_, '_>, unknown: Unknown) -> Option<KType> {
        let address = NameAddress::Site(unknown);
        (self.named.iter())
            .filter(|named| named.address == address)
            .find_map(|named| named.content?.carries(types))
    }
}

impl Binds for Writes<'_, '_, '_> {
    fn level(&self, types: &Chain<'_, '_, '_, '_>, level: usize) -> Option<KType> {
        types.concrete(self.find(NameVariable::Level(level))?)
    }

    fn term(&self, id: DerivedId) -> Option<DerivedTerm<'_>> {
        (self.naming.names)(id).map(|name| name.term)
    }

    /// Module substitution over the laid recipes and the binding ([`Classes::class_bound`]).
    fn class(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        class: PathClass,
    ) -> Option<Resolved> {
        let modules = self.modules?;
        let kept = self.kept;
        if let Some(resolved) = kept_at(&kept.classes, class.0[0], class) {
            return resolved;
        }
        #[cfg(test)]
        CLASSES_FRESH.with(|count| count.set(count.get() + 1));
        let facts = Substituting {
            writes: self,
            modules,
            types,
            scratch,
            recipe: Cell::new(None),
            applied: Cell::new(None),
        };
        let classes = Classes {
            types,
            scratch,
            shapes: modules.load.shapes(),
            facts: &facts,
        };
        let resolved = classes.class_bound(modules.segment, class);
        keep_at((&kept.classes, kept.scratch), class.0[0], class, resolved);
        resolved
    }

    fn bound_kept(&self, id: DerivedId) -> Option<Option<Parametric>> {
        kept_at(&self.kept.derived, id.0[0], id)
    }

    fn keep_bound(&self, id: DerivedId, bound: Option<Parametric>) {
        #[cfg(test)]
        DERIVED_FRESH.with(|count| count.set(count.get() + 1));
        let kept = self.kept;
        keep_at((&kept.derived, kept.scratch), id.0[0], id, bound);
    }

    fn rigid(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        question: &Question<'_>,
    ) -> Option<Answer> {
        let Some(key) = Decision::key(question) else {
            return rigid_answer(types, scratch, &|_| None, question);
        };
        let (kept, word) = (self.kept, key.bits() as u64);
        let decision = kept_at(&kept.decisions, word, key).or_else(|| {
            let decision = Decision::of(types, scratch, question)?;
            keep_at((&kept.decisions, kept.scratch), word, key, decision);
            Some(decision)
        })?;
        decision.answer(question)
    }

    fn carried(&self, binder: Unknown) -> Option<KType> {
        let address = NameAddress::Site(binder);
        (self.named.iter())
            .filter(|named| named.address == address)
            .find_map(|named| match named.content? {
                Content::Carried(carried) => Some(carried),
                _ => None,
            })
    }

    fn name(
        &self,
        types: &Chain<'_, '_, '_, '_>,
        scratch: BumpAllocator<'_>,
        term: DerivedTerm<'_>,
    ) -> Option<Parametric> {
        Some(self.naming.named(types, scratch, term))
    }

    fn written(&self, _: &Chain<'_, '_, '_, '_>, variable: Variable) -> Option<Parametric> {
        self.find(NameVariable::of(variable)?)
    }
}

/// The type `content` writes for a name, where it writes one: a module's content writes none.
fn content_type(content: Content<'_>) -> Option<Parametric> {
    match content {
        Content::Type(DeclaredType::Type(ty)) => Some(ty),
        Content::Carried(carried) => Some(carried.into()),
        // A scheme names no variable a read through intervals writes, and a module's content
        // is read through its views alone.
        Content::Type(DeclaredType::Scheme(_)) | Content::Module { .. } => None,
    }
}

/// `ty` with every rigid and open variable it holds freshened to the open variable of the ask's
/// `position`, so no judgement relates it to another position's.
fn freshened(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    naming: Naming<'_>,
    ty: Parametric,
    position: usize,
) -> Parametric {
    if types.concrete(ty).is_some() {
        return ty;
    }
    read_through(types, scratch, ty, Side::Above, &mut |variable| {
        let Variable::Derived { term, .. } = variable else {
            return None;
        };
        if !naming.unknown(term) {
            return None;
        }
        let name = NameAddress::Asked {
            position: position as u16,
            of: term,
        };
        let Interval { lower, upper } = variable.interval();
        let open = DerivedTerm::Open { name, lower, upper };
        Some(Interval::point(naming.named(types, scratch, open)))
    })
}

/// **Asks** `question`, written over `names`, of the content each holds: each content written into
/// the question's positions, each position whose content holds a rigid or an open variable
/// freshened apart, then the doors' own rigid answer ([`rigid_answer`]): the closed door where
/// every type is closed, else the answer every binding gives. `None` is **undecided**: the
/// question's rigid answer is none.
pub fn ask<'g>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    naming: Naming<'_>,
    modules: Option<Modules<'_, 'g>>,
    question: &Question<'_>,
    names: &[Named<'g>],
) -> Option<Answer> {
    let kept = &Kept::new(scratch);
    asked_under(types, naming, modules, question, (names, kept))
}

/// [`ask`], keeping what the binding makes each class and derived name in `kept`, which a domain
/// shares among its asks under one binding ([`Bindings`]).
fn asked_under<'w, 'g>(
    types: &Chain<'_, '_, '_, '_>,
    naming: Naming<'_>,
    modules: Option<Modules<'w, 'g>>,
    question: &Question<'_>,
    (names, kept): (&'w [Named<'g>], &'w Kept<'w>),
) -> Option<Answer> {
    let scratch = kept.scratch;
    let mut written = BumpVec::with_capacity_in(names.len(), scratch);
    for (position, named) in names.iter().enumerate() {
        let (Some(variable), Some(content)) = (named.variable, named.content) else {
            continue;
        };
        if let Some(ty) = content_type(content) {
            written.push((variable, freshened(types, scratch, naming, ty, position)));
        }
    }
    let writes = Writes::new((written.leak(), names), modules, naming, kept);
    // A path's type member is declared where module substitution resolves it, and missing where
    // the module the binding gives declares none.
    if let Question::Declared { path, .. } = question
        && let crate::type_lattice::TypeNode::Path { class, .. } = types.node(*path)
        && let Some(modules) = modules
    {
        let facts = Substituting {
            writes: &writes,
            modules,
            types,
            scratch,
            recipe: Cell::new(None),
            applied: Cell::new(None),
        };
        let classes = Classes {
            types,
            scratch,
            shapes: modules.load.shapes(),
            facts: &facts,
        };
        return match classes.class_outcome(modules.segment, class) {
            Ok(_) => Some(Answer::Bool(true)),
            Err(Some(owner)) if types.concrete(owner).is_some() => Some(Answer::Bool(false)),
            Err(_) => None,
        };
    }
    let (asked, _) = question.substituted(types, scratch, &writes);
    if let Question::Runs { .. } | Question::Arms { .. } = asked {
        return writes.rigid(types, scratch, &asked);
    }
    let terms = |id| (naming.names)(id).map(|name| name.term);
    rigid_answer(types, scratch, &terms, &asked).or_else(|| match asked {
        // A verdict holds an answer, *maybe*, that stands for every binding of the names left
        // open.
        Question::Verdict { .. } => answer(types, scratch, &asked),
        _ => None,
    })
}

/// `term`, written over `names`, under the binding they hold: each name's content written in, each
/// name left open written as its open variable, and each derived name the term reads handed its
/// term again. `None` where a derived name's rule computes nothing over the content, so the term
/// still reads a name the binding binds.
pub fn apply<'g>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    naming: Naming<'_>,
    term: DeclaredType<Parametric>,
    names: &[Named<'g>],
) -> Option<DeclaredType<Parametric>> {
    let mut written = BumpVec::with_capacity_in(names.len(), scratch);
    for named in names {
        let Some(variable) = named.variable else {
            continue;
        };
        let ty = match named.content {
            Some(content) => content_type(content),
            None => {
                let open = DerivedTerm::Open {
                    name: named.address,
                    lower: named.lower,
                    upper: named.upper,
                };
                Some(naming.named(types, scratch, open))
            }
        };
        if let Some(ty) = ty {
            written.push((variable, ty));
        }
    }
    let kept = &Kept::new(scratch);
    let writes = Writes::new((&written, names), None, naming, kept);
    let applied = match rebound(types, scratch, term, &writes) {
        crate::scope::Closed::Same => term,
        crate::scope::Closed::Type(closed) => closed.into(),
        crate::scope::Closed::Partial(partial) => partial,
    };
    let bound: BumpVec<'_, NameVariable> = {
        let mut bound = BumpVec::with_capacity_in(written.len(), scratch);
        bound.extend(written.iter().map(|(variable, _)| *variable));
        bound
    };
    (!reads_any(types, scratch, naming, applied, &bound)).then_some(applied)
}

/// Whether `ty` reads any of `names`, itself or through a derived name's term.
fn reads_any(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    naming: Naming<'_>,
    ty: DeclaredType<Parametric>,
    names: &[NameVariable],
) -> bool {
    (free_variables(types, scratch, ty).iter()).any(|variable| {
        if NameVariable::of(*variable).is_some_and(|name| names.contains(&name)) {
            return true;
        }
        let Variable::Derived { term, .. } = *variable else {
            return false;
        };
        (naming.names)(term).is_some_and(|name| {
            let mut reads = false;
            name.term.each_type(&mut |operand| {
                reads = reads || reads_any(types, scratch, naming, operand, names);
            });
            reads
        })
    })
}

/// The **union** of `contents`: the lattice union of their types. The union of none is `Never`,
/// which a union drops, so the empty union is no alternative by canonical shape. A module's
/// content is never an alternative, since no union term mentions a content name: a union of one
/// module's content is that content.
pub fn union<'c>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    contents: &[Content<'c>],
) -> Content<'c> {
    if let [only @ Content::Module { .. }] = contents {
        return *only;
    }
    let mut members = BumpVec::with_capacity_in(contents.len(), scratch);
    for content in contents {
        match content_type(*content) {
            Some(ty) => members.push(ty),
            None => panic!("a union is of types: {content:?}"),
        }
    }
    Content::Type(DeclaredType::Type(types.union_of(scratch, &members)))
}

/// What a term writes for the name at `address` where it is known only to lie between the closed
/// `lower` and `upper`: a variable related to no other, a site name's open variable or an answered
/// name's rigid.
pub fn unknown<'c>(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    naming: Naming<'_>,
    name: NameAddress,
    (lower, upper): (KType, KType),
) -> Content<'c> {
    let term = match name {
        NameAddress::Site(_) => DerivedTerm::Open { name, lower, upper },
        NameAddress::Answered(_) | NameAddress::Asked { .. } => {
            DerivedTerm::Rigid { name, lower, upper }
        }
    };
    Content::Type(DeclaredType::Type(naming.named(types, scratch, term)))
}

/// The derived names a [`Naming`] mints while one `instance` call asks and applies, kept so a name
/// minted once is found again: a rigid or an open variable is freshened apart only where it is
/// known for one.
pub struct Minted<'x> {
    names: Cell<BumpVec<'x, DerivedName<'x>>>,
    scratch: BumpAllocator<'x>,
}

impl<'x> Minted<'x> {
    pub fn new(scratch: BumpAllocator<'x>) -> Self {
        Minted {
            names: Cell::new(BumpVec::new_in(scratch)),
            scratch,
        }
    }

    /// The minted name `id`.
    pub fn get(&self, id: DerivedId) -> Option<DerivedName<'x>> {
        let names = self.names.replace(BumpVec::new_in(self.scratch));
        let found = names.iter().find(|name| name.id == id).copied();
        self.names.set(names);
        found
    }

    /// Keeps `name`, laid in the scratch, unless it is kept already.
    pub fn keep(&self, name: DerivedName<'_>) {
        if self.get(name.id).is_none() {
            let mut names = self.names.replace(BumpVec::new_in(self.scratch));
            names.push(name.laid(self.scratch));
            self.names.set(names);
        }
    }
}

/// Koan's **domain** over one base's graph, for one `instance` call or the load's: the names its
/// fold laid, asked and applied through the load's chain and the names `naming` finds and mints.
/// Its asks work out each derived name and path class once per binding they are asked under.
pub struct GraphDomain<'d, 'g, 'tier, 'pair, 'reg, 'door> {
    pub facts: &'d GraphFacts<'g>,
    pub load: &'d LoadFacts<'g>,
    pub types: &'d Chain<'tier, 'pair, 'reg, 'door>,
    pub scratch: BumpAllocator<'d>,
    pub naming: Naming<'d>,
    /// Where the load notes each name an ask reads, beside the body it is asked in: what words a
    /// refusal under the binding of the instance answering it. `None` at a frame's instance.
    pub noted: Option<&'d Noted<'d>>,
    /// What each binding its asks are asked under keeps.
    pub kept: &'d Bindings<'d>,
}

/// The names the asks of the question being answered read, each beside the body it is asked in,
/// laid in the scratch as a list, the latest first.
pub struct Noted<'d> {
    scratch: BumpAllocator<'d>,
    latest: Cell<Option<&'d Note<'d>>>,
}

/// One noted name, the body its ask is asked in, and the name noted before it.
#[derive(Clone, Copy)]
struct Note<'d> {
    segment: Segment,
    named: Named<'d>,
    before: Option<&'d Note<'d>>,
}

impl<'d> Noted<'d> {
    fn new(scratch: BumpAllocator<'d>) -> Self {
        Noted {
            scratch,
            latest: Cell::new(None),
        }
    }

    /// Notes `names`, read by an ask in the body `segment`.
    fn note(&self, segment: Segment, names: &[Named<'d>]) {
        for named in names {
            let before = self.latest.get();
            let note = Note {
                segment,
                named: *named,
                before,
            };
            self.latest.set(Some(resident(self.scratch, note)));
        }
    }

    /// The names noted since the last take, the latest first, the notes left empty.
    fn taken(&self) -> impl Iterator<Item = (Segment, Named<'d>)> + 'd {
        let mut at = self.latest.take();
        std::iter::from_fn(move || {
            let note = at?;
            at = note.before;
            Some((note.segment, note.named))
        })
    }
}

impl<'d, 'g> GraphDomain<'d, 'g, '_, '_, '_, '_> {
    /// Each type `named` hands its visitor minted in the chain from the load's terms where the chain
    /// lacks it: a composition's graph names types its own walk interned, which a frame under it
    /// mints as it reads them. The program's load carries no terms, and every type it names rests
    /// in the frozen load.
    fn minting(&self, named: impl FnOnce(&mut dyn FnMut(DeclaredType<Parametric>))) {
        self.load.minting(self.types, named);
    }

    /// Hands `each` the types `name` is declared to lie between.
    fn bounds(&self, name: NameId, each: &mut dyn FnMut(DeclaredType<Parametric>)) {
        let held = self.facts.name(name);
        each(held.lower.into());
        each(held.upper.into());
    }

    /// The closed types a variable of a name between `bounds` lies between. A module's content and
    /// a scheme are no type, so each end one sits at is the widest.
    fn ends(&self, bounds: Bounds<Content<'d>>) -> (KType, KType) {
        let lower = bounds.lower.carries(self.types).unwrap_or(KType::NEVER);
        let upper = bounds.upper.carries(self.types).unwrap_or(KType::ANY);
        (lower, upper)
    }

    /// `ty` as a content.
    fn typed(&self, ty: KType) -> Content<'d> {
        Content::Type(DeclaredType::Type(ty.into()))
    }

    /// What a term writes for a name known as `known`: its content, or, between bounds, the
    /// variable of the unknown it is. `None` where no content fits it, and for a module binder's
    /// name left open, since only a type name is a variable.
    fn written(&self, known: Known<Content<'d>>) -> Option<Content<'d>> {
        match known {
            Known::Content(content) => Some(content),
            Known::Nothing => None,
            Known::Between { name, bounds } => {
                let held = self.facts.name(name);
                let site = matches!(held.address, NameAddress::Site(_));
                (!site || held.kind == NameKind::Type).then(|| self.rigid(name, bounds.ends(self)))
            }
        }
    }

    /// The name `name` of the graph, the variable `variable` in what reads it, known as `known`. A
    /// site name known between bounds that read to its declared closed ends is open.
    pub(super) fn named(
        &self,
        name: NameId,
        variable: Option<NameVariable>,
        known: Option<Known<Content<'d>>>,
    ) -> Named<'d> {
        let held = self.facts.name(name);
        // Its bounds read at their ends: a bound over an open name reads that name's own ends.
        let open = |known: &Known<Content<'d>>| match *known {
            Known::Between { name: at, bounds } => {
                at == name && self.ends(bounds.ends(self)) == (held.lower, held.upper)
            }
            _ => false,
        };
        let site = matches!(held.address, NameAddress::Site(_));
        Named {
            variable,
            address: held.address,
            lower: held.lower,
            upper: held.upper,
            content: known
                .filter(|known| !(site && open(known)))
                .and_then(|known| self.written(known)),
        }
    }

    /// `ty`, written over `variables`, with `binding` written in.
    fn applied(
        &self,
        ty: DeclaredType<Parametric>,
        variables: &[(NameId, NameVariable)],
        binding: &Binding<Self>,
    ) -> Option<DeclaredType<Parametric>> {
        let mut names = BumpVec::with_capacity_in(variables.len(), self.scratch);
        for (name, variable) in variables {
            names.push(self.named(*name, Some(*variable), binding.get(*name)));
        }
        apply(self.types, self.scratch, self.naming, ty, &names)
    }
}

impl<'d, 'g> Domain for GraphDomain<'d, 'g, '_, '_, '_, '_> {
    type Facts = GraphFacts<'g>;
    type Content = Content<'d>;

    fn ask(&self, question: AskId, read: &[Read<Content<'d>>]) -> Option<Answer> {
        let known = |at: usize| Known::from(read[at]);
        let asked = self.facts.ask(question);
        self.minting(|each| {
            asked.question.each_type(each);
            (asked.names.iter()).for_each(|name| self.bounds(*name, each));
        });
        let mut names = BumpVec::with_capacity_in(asked.names.len(), self.scratch);
        for (at, variable) in asked.variables {
            let at = usize::from(*at);
            names.push(self.named(asked.names[at], Some(*variable), Some(known(at))));
        }
        // A name a class's recipe reads is in no variable.
        for (at, name) in asked.names.iter().enumerate() {
            if !(asked.variables.iter()).any(|(held, _)| usize::from(*held) == at) {
                names.push(self.named(*name, None, Some(known(at))));
            }
        }
        if let Some(noted) = self.noted {
            noted.note(asked.segment, &names);
        }
        let modules = Modules {
            facts: self.facts,
            load: self.load,
            segment: asked.segment,
        };
        let names = names.leak();
        let kept = self.kept.under(asked.segment, names);
        asked_under(
            self.types,
            self.naming,
            Some(modules),
            &asked.question,
            (names, kept),
        )
    }

    fn apply(&self, term: TermId, binding: &Binding<Self>) -> Option<Bounds<Content<'d>>> {
        self.minting(|each| match *self.facts.term(term) {
            GraphTerm::Name(name) => self.bounds(name, each),
            GraphTerm::Type { ty, variables, .. } => {
                each(ty);
                (variables.iter()).for_each(|(name, _)| self.bounds(*name, each));
            }
            GraphTerm::Carried {
                typed, variables, ..
            } => {
                each(typed.lower.into());
                each(typed.upper.into());
                (variables.iter()).for_each(|(name, _)| self.bounds(*name, each));
            }
            GraphTerm::Tree {
                tree,
                declared,
                binders,
                ..
            } => {
                crate::scope::tree_types(tree, each);
                if let Some(declared) = declared {
                    each(declared.into());
                }
                (binders.iter()).for_each(|name| self.bounds(*name, each));
            }
        });
        let applied = match *self.facts.term(term) {
            GraphTerm::Name(name) => self.written(binding.get(name)?),
            // Where the ends close to one type, it is the content a frame binds; where they are one
            // type over open names, that type; else the binding fixes nothing.
            GraphTerm::Carried {
                typed, variables, ..
            } => {
                let lower = self.applied(typed.lower.into(), variables, binding)?;
                let upper = self.applied(typed.upper.into(), variables, binding)?;
                let closed = |end| match end {
                    DeclaredType::Type(ty) => self.types.concrete(ty),
                    DeclaredType::Scheme(_) => None,
                };
                // Ends not spelled as one fix nothing (widens).
                match (closed(lower), closed(upper)) {
                    (Some(lower), Some(upper)) => {
                        spelled_point(Interval { lower, upper }).map(Content::Carried)
                    }
                    _ => spelled_point(Interval { lower, upper }).map(Content::Type),
                }
            }
            GraphTerm::Tree {
                tree,
                segment,
                site,
                declared,
                binders,
                reading,
            } => {
                let mut named = BumpVec::with_capacity_in(binders.len(), self.scratch);
                for name in binders {
                    named.push(self.named(*name, None, binding.get(*name)));
                }
                let modules = Modules {
                    facts: self.facts,
                    load: self.load,
                    segment,
                };
                let passed = passed(
                    (self.types, self.scratch, self.naming),
                    modules,
                    (tree, site),
                    declared,
                    &named,
                );
                match reading {
                    TreeReading::Carried => passed.carried.map(Content::Carried),
                    TreeReading::Type => passed
                        .carried
                        .map(|carried| Content::Type(DeclaredType::Type(carried.into()))),
                    TreeReading::Content => {
                        (passed.content).map(|(digest, bare)| Content::Module { digest, bare })
                    }
                }
            }
            GraphTerm::Type { ty, variables, .. } => {
                self.applied(ty, variables, binding).map(Content::Type)
            }
        };
        applied.map(Bounds::point)
    }

    // A module's content or a scheme beside anything else joins at `Any`.
    fn union(&self, alternatives: &[Content<'d>]) -> Content<'d> {
        let typed = |content: &Content<'d>| content_type(*content).is_some();
        match alternatives {
            [only] => *only,
            _ if alternatives.iter().all(typed) => union(self.types, self.scratch, alternatives),
            _ => self.typed(KType::ANY),
        }
    }

    fn meet(&self, left: Content<'d>, right: Content<'d>) -> Content<'d> {
        match (left.carries(self.types), right.carries(self.types)) {
            (Some(left), Some(right)) => self.typed(meet(self.types, self.scratch, left, right)),
            _ if self.under(left, right) => left,
            _ if self.under(right, left) => right,
            _ => self.typed(KType::NEVER),
        }
    }

    // A module's content or a scheme lies under itself and `Any`, and over itself and `Never`.
    fn under(&self, lower: Content<'d>, upper: Content<'d>) -> bool {
        match (lower.carries(self.types), upper.carries(self.types)) {
            (Some(lower), Some(upper)) => is_subtype_of(self.types, self.scratch, lower, upper),
            (Some(lower), None) => lower == KType::NEVER,
            (None, Some(upper)) => upper == KType::ANY,
            (None, None) => lower.digest() == upper.digest(),
        }
    }

    // A scheme over an open name is read at no end of its own: its ends are the widest.
    fn end(&self, content: Content<'d>, end: End) -> Content<'d> {
        let Content::Type(ty) = content else {
            return content;
        };
        if self.types.concrete_declared(ty).is_some() {
            return content;
        }
        let (side, widest) = match end {
            End::Lower => (Side::Below, KType::NEVER),
            End::Upper => (Side::Above, KType::ANY),
        };
        let read = match ty {
            DeclaredType::Type(ty) => {
                read_through(self.types, self.scratch, ty, side, &mut |variable| {
                    let ends = variable.interval();
                    Some(Interval {
                        lower: ends.lower.into(),
                        upper: ends.upper.into(),
                    })
                })
            }
            DeclaredType::Scheme(_) => widest.into(),
        };
        Content::Type(DeclaredType::Type(read))
    }

    fn rigid(&self, name: NameId, bounds: Bounds<Content<'d>>) -> Content<'d> {
        let bounds = self.ends(bounds);
        let address = self.facts.name(name).address;
        unknown(self.types, self.scratch, self.naming, address, bounds)
    }

    fn digest(&self, content: Content<'d>) -> u128 {
        content.digest()
    }

    fn lasts(&self, content: Content<'d>) -> bool {
        lasts(self.types, self.load, content)
    }

    // A holder's name arrives with the content of its own kind that a run binds there: a closed
    // type, a carried signature, or a module. A rigid, or a union of several modules, is a type
    // standing for what the run binds, and arrives at no module-kind name.
    fn arrives(&self, name: NameId, content: Content<'d>) -> bool {
        match (self.facts.name(name).kind, content) {
            (NameKind::Type, Content::Type(DeclaredType::Type(ty))) => {
                self.types.concrete(ty).is_some()
            }
            (NameKind::Carried, Content::Carried(_))
            | (NameKind::Content, Content::Module { .. }) => true,
            _ => false,
        }
    }
}

/// What the module a call passes by its content tree `tree`, written at `site` of the body
/// `modules` reads, gives its callee's carried and content names, where `named` gives the tree's
/// binders their contents. Where the binding closes the tree, tree application gives what a frame
/// binds the callee's parameter to: the type it carries, and its bare member's digest beside its
/// bare signature and sealing. Where it does not, a leaf read through no member whose binding
/// gives a carried type alone — a holder's — passes that type,
/// retyped as the run retypes it, and no content. Where the carried type does not fit `declared`,
/// the callee's parameter's, the run refuses before the call, and nothing passes; at a parameter
/// typed at a bare `FOR ALL` name, `None`, only a module's carried type passes, since the frame
/// binds no module names over any other.
fn passed<'g>(
    (types, scratch, naming): (&'g Chain<'_, '_, '_, 'g>, BumpAllocator<'g>, Naming<'_>),
    modules: Modules<'_, 'g>,
    (tree, site): (&'g crate::scope::Tree<'g>, crate::scope::Site),
    declared: Option<KType>,
    named: &[Named<'g>],
) -> Passed<'g> {
    let kept = &Kept::new(scratch);
    let writes = Writes::new((&[], named), Some(modules), naming, kept);
    let (held, module) = match modules.passed(types, scratch, &writes, *tree, site) {
        Some(operand) => (operand.held, operand.digest.zip(operand.bare)),
        None => {
            let leaf = (named.iter()).find_map(|named| match named.content {
                Some(Content::Carried(carried)) => Some(carried),
                _ => None,
            });
            (
                leaf.and_then(|leaf| carried_through(types, scratch, *tree, leaf)),
                None,
            )
        }
    };
    let fits = |held: KType| match declared {
        Some(declared) => crate::elaborate::judge::fits(
            &crate::elaborate::judge::NoMarks,
            types,
            scratch,
            held,
            declared,
        ),
        None => held.kind_of(types) == crate::type_lattice::KKind::Signature,
    };
    match held {
        Some(held) if fits(held) => Passed {
            carried: Some(held),
            content: module,
        },
        _ => Passed {
            carried: None,
            content: None,
        },
    }
}

/// What a module a call passes gives its callee's names ([`passed`]): its carried name the type
/// the module carries, and its content name the module's digest beside its bare signature and
/// sealing, each where the binding gives it.
struct Passed<'c> {
    carried: Option<KType>,
    content: Option<(ContentDigest, Bare<'c>)>,
}

/// The type a value carrying `leaf`, the type its binding gives the one leaf of `tree`, carries once
/// retyped through each retype over the leaf, inside out, as tree application retypes a closed
/// tree. `None` where the leaf is read through a member, or the tree is no such chain of retypes:
/// a record value, a variant or an arm's `it` among them.
fn carried_through(
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    tree: crate::scope::Tree<'_>,
    leaf: KType,
) -> Option<KType> {
    use crate::scope::{Leaf, Tree};
    match tree {
        Tree::Retyped {
            carried, source, ..
        } => {
            let own = carried_through(types, scratch, *source, leaf)?;
            let to = types.concrete(carried)?;
            let restamps = crate::values::retypes_by_header(types, to)
                || crate::values::retypes_data(types, to);
            match restamps {
                true => crate::values::retype_target(types, scratch, own.into(), to).as_type(),
                false => Some(own),
            }
        }
        Tree::Leaf(Leaf::Bound { chain: [], .. } | Leaf::Call { chain: [], .. }) => Some(leaf),
        _ => None,
    }
}

/// Whether `content` lasts as long as the load: a type where it rests in the frozen load, and a
/// module's content where its tree is one the load computed.
fn lasts(types: &Chain<'_, '_, '_, '_>, load: &LoadFacts<'_>, content: Content<'_>) -> bool {
    match content {
        Content::Type(ty) => types.in_root(ty),
        Content::Carried(carried) => types.in_root(DeclaredType::Type(carried)),
        Content::Module { digest, .. } => load.tree_of(digest).is_some(),
    }
}

/// The answer function, noting each instance's refusal beside the call that entered that instance
/// and the names its asks read: of the refusals it answers as its own, the one a load walking its
/// text meets first ([`GraphFacts::refusal_order`]). Of the instances that refuse, the load reports
/// the first in the order a walk of the calls meets them ([`chosen`](Self::chosen)). A question in a
/// quote's code refuses nothing here: the `EVAL` running the code reports it, as its frame's
/// instance answers it.
struct Refusing<'f, 'g, 'd> {
    answers: GraphAnswers<'f, 'g>,
    shapes: &'g crate::scope::Shapes<'g>,
    noted: &'f Noted<'d>,
    /// Each evaluation the instance call enters, by its index: the call that entered it and the
    /// evaluation that made that call.
    entries: BumpVec<'d, Option<(EdgeId, u32)>>,
    /// Each refusing evaluation's refusal, by its index.
    refused: BumpVec<'d, (u32, Refused<'d>)>,
    /// The first refusal answered as no evaluation's own: a borrowed question's, or a replay's.
    unowned: Option<Refused<'d>>,
}

/// A refused question, the arm of its template, the call that entered the instance answering it,
/// and the names its asks read there.
struct Refused<'d> {
    question: QuestionId,
    arm: u16,
    entered: Option<EdgeId>,
    names: Option<&'d Note<'d>>,
}

impl<'d> Refusing<'_, '_, 'd> {
    /// The refusal the load reports: of the evaluations that refuse, the first in a walk of the
    /// calls from the instance asked for, which meets an instance before the instances it calls
    /// and a caller's calls in the order its walk meets them ([`GraphFacts::call_order`]); else
    /// the first refusal no evaluation answers as its own.
    fn chosen(&self, scratch: BumpAllocator<'d>) -> Option<&Refused<'d>> {
        let facts = self.answers.facts;
        // The calls from the instance asked for down to `at`, outermost first.
        let path = |mut at: u32| {
            let mut path = BumpVec::new_in(scratch);
            while let Some(Some((call, from))) = self.entries.get(at as usize) {
                path.push(facts.call_order(*call));
                at = *from;
            }
            path.reverse();
            path
        };
        let paths = (self.refused.iter()).map(|(at, refused)| (path(*at), refused));
        let first = paths.min_by(|(a, _), (b, _)| a.as_slice().cmp(b.as_slice()));
        first.map(|(_, refused)| refused).or(self.unowned.as_ref())
    }
}

impl<'g> Answers<GraphFacts<'g>> for Refusing<'_, 'g, '_> {
    fn answer(
        &mut self,
        question: QuestionId,
        doors: &mut Doors<'_, GraphFacts<'g>>,
    ) -> SiteAnswer {
        self.noted.latest.set(None);
        let answered = self.answers.answer(question, doors);
        let facts = self.answers.facts;
        // Code refuses where it is run, but for the result a traced `EVAL` declares it returns.
        let in_code = || {
            (facts.sites.iter()).any(|((segment, _, rule), id)| {
                *id == question
                    && self.shapes.in_code(*segment)
                    && !(*rule == SiteRule::ReturnCheck
                        && self.shapes.shape_at(*segment).kind() == ShapeKind::Code)
            })
        };
        if let SiteAnswer::Refused(arm) = answered
            && !in_code()
        {
            let refusal = Refused {
                question,
                arm,
                entered: doors.entered(),
                names: self.noted.latest.take(),
            };
            let order = |refused: &Refused<'_>| {
                facts.refusal_order(self.shapes, refused.question, refused.arm)
            };
            match doors.own_evaluation() {
                Some(own) => match self.refused.iter_mut().find(|(at, _)| *at == own) {
                    Some((_, held)) if order(&refusal) < order(held) => *held = refusal,
                    Some(_) => {}
                    None => self.refused.push((own, refusal)),
                },
                None => {
                    self.unowned.get_or_insert(refusal);
                }
            }
        }
        answered
    }

    fn entering(&mut self, evaluation: u32, by: Option<(EdgeId, u32)>) {
        debug_assert_eq!(
            evaluation as usize,
            self.entries.len(),
            "evaluations enter in order"
        );
        self.entries.push(by);
    }
}

/// A closer writing in what the names a refused question's asks read are bound to: the load's
/// wording of a refusal under the binding of the instance answering it, as a frame's binding words
/// it at the run. A type the chain does not resolve is left as it is.
struct Wording<'w, 'n, 'g, 'c, 'tier, 'pair, 'reg, 'door, 'x> {
    types: &'c Chain<'tier, 'pair, 'reg, 'door>,
    scratch: BumpAllocator<'x>,
    writes: &'c Writes<'w, 'n, 'g>,
}

impl Closer for Wording<'_, '_, '_, '_, '_, '_, '_, '_, '_> {
    fn close(&mut self, ty: DeclaredType<Parametric>) -> Closed {
        if !self.types.resolves(ty) {
            return Closed::Same;
        }
        rebound(self.types, self.scratch, ty, self.writes)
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

impl<'x> crate::scope::Laying<'x> for Wording<'_, '_, '_, '_, '_, '_, '_, '_, 'x> {
    type Lay = BumpAllocator<'x>;

    fn lay(&self) -> BumpAllocator<'x> {
        self.scratch
    }
}

/// `refusal`, a refused question's template, worded under `names`, what its asks read: each type
/// name's content written into its variable, and each module binder's read through the class
/// recipes the fold laid in the body they are asked in.
fn worded<'x>(
    (types, scratch, naming): (&Chain<'_, '_, '_, '_>, BumpAllocator<'x>, Naming<'_>),
    (facts, load): (&GraphFacts<'_>, &LoadFacts<'_>),
    names: &Noted<'_>,
    refusal: &'x ShapeError<'x>,
) -> &'x ShapeError<'x> {
    let mut segment = None;
    let mut named = BumpVec::new_in(scratch);
    for (asked, each) in names.taken() {
        segment = Some(asked);
        named.push(each);
    }
    let Some(segment) = segment else {
        return refusal;
    };
    let mut written = BumpVec::with_capacity_in(named.len(), scratch);
    written.extend(
        (named.iter()).filter_map(|named| Some((named.variable?, content_type(named.content?)?))),
    );
    let modules = Modules {
        facts,
        load,
        segment,
    };
    let kept = &Kept::new(scratch);
    let writes = Writes::new((&written, &named), Some(modules), naming, kept);
    refusal.closed_laying(&mut Wording {
        types,
        scratch,
        writes: &writes,
    })
}

/// The derived name `name` of `load`, each type it and its term read minted in `types` from the
/// load's terms where the chain lacks it: a composition's names read types its own walk interned.
fn minted_in<'a>(
    types: &Chain<'_, '_, '_, '_>,
    load: &LoadFacts<'_>,
    name: DerivedName<'a>,
) -> DerivedName<'a> {
    load.minting(types, |each| name.each_type(each));
    name
}

/// Makes the instance of `node` of `instances`' graph under the binding `bound` gives its names,
/// read off a frame's slots, and writes its handle into `into`: found filed among `instances`, or
/// made. The first question the node owns that the instance refuses, by its arm. A type name
/// takes a bound type; a module binder's carried name the type its module carries, and its
/// content name the module's digest beside its bare signature and sealing.
pub(super) fn instance<'graph>(
    instances: &Instances<'graph>,
    node: NodeId,
    bound: &[(NameId, crate::scope::Bound<'_>)],
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    into: &mut [u64],
) -> Option<(QuestionId, u16)> {
    let (facts, load) = (instances.binding.facts, instances.load);
    let minted = Minted::new(scratch);
    let names = |id| {
        load.derived_name(id)
            .map(|name| minted_in(types, load, name))
            .or_else(|| minted.get(id))
    };
    let keep = |name: DerivedName<'_>| minted.keep(name);
    let naming = Naming {
        names: &names,
        spellings: instances.spellings,
        laid: &keep,
    };
    let kept = &Bindings::new(scratch);
    let domain = GraphDomain {
        facts,
        load,
        types,
        scratch,
        naming,
        noted: None,
        kept,
    };
    let mut binding = Binding::new();
    for (name, held) in bound.iter().copied() {
        let content = match (facts.name(name).kind, held) {
            (NameKind::Type, crate::scope::Bound::Type(ty)) => {
                Content::Type(DeclaredType::Type(Parametric::from(ty)))
            }
            (
                NameKind::Carried,
                crate::scope::Bound::Module { carried, .. } | crate::scope::Bound::Carried(carried),
            ) => Content::Carried(carried),
            // A module seen through a header is its bare member's content.
            (NameKind::Content, crate::scope::Bound::Module { tree, .. }) => {
                let bare = match *tree {
                    crate::scope::Tree::Retyped { source, .. } => source,
                    _ => tree,
                };
                match *bare {
                    crate::scope::Tree::Digest(digest, Some(bare)) => Content::Module {
                        digest,
                        bare: *bare,
                    },
                    _ => continue,
                }
            }
            _ => continue,
        };
        binding.bind(name, content);
    }
    instances.instance(node, &binding, &domain, into)
}

/// What `binding` writes, read in the body `segment`, handed to `with`: each type name's closed
/// type at its level, and each module binder's carried type and module, which module substitution
/// and tree application read through the class recipes the fold laid. A derived name is the
/// load's; a name a rule mints over the binding is kept in `scratch`.
fn with_writes<'graph: 'g, 'g, R>(
    instances: &Instances<'graph>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    segment: crate::scope::Segment,
    binding: crate::scope::Binding<'g>,
    with: impl FnOnce(&Writes<'_, '_, 'g>) -> R,
) -> R {
    let load = instances.load;
    let shapes = load.shapes();
    let minted = Minted::new(scratch);
    let found = |id| {
        load.derived_name(id)
            .map(|name| minted_in(types, load, name))
            .or_else(|| minted.get(id))
    };
    let keep = |name: DerivedName<'_>| minted.keep(name);
    let naming = Naming {
        names: &found,
        spellings: instances.spellings,
        laid: &keep,
    };
    let mut named = BumpVec::with_capacity_in(binding.entries().len(), scratch);
    let mut written = BumpVec::with_capacity_in(binding.entries().len(), scratch);
    for (unknown, bound) in binding.entries().iter().copied() {
        let address = NameAddress::Site(unknown);
        let name = |variable, content| Named {
            variable,
            address,
            lower: KType::NEVER,
            upper: KType::ANY,
            content: Some(content),
        };
        match bound {
            crate::scope::Bound::Type(closed) => {
                let level = shapes.level(unknown.segment, unknown.at);
                let variable = level.map(|level| NameVariable::Level(level.node_level()));
                named.push(name(
                    variable,
                    Content::Type(DeclaredType::Type(closed.into())),
                ));
                if let Some(variable) = variable {
                    written.push((variable, Parametric::from(closed)));
                }
            }
            crate::scope::Bound::Carried(carried) => {
                named.push(name(None, Content::Carried(carried)));
            }
            crate::scope::Bound::Module { carried, tree } => {
                named.push(name(None, Content::Carried(carried)));
                // A module seen through a header is its bare member's content.
                let bare = match *tree {
                    crate::scope::Tree::Retyped { source, .. } => source,
                    _ => tree,
                };
                if let crate::scope::Tree::Digest(digest, Some(bare)) = *bare {
                    named.push(name(
                        None,
                        Content::Module {
                            digest,
                            bare: *bare,
                        },
                    ));
                }
            }
        }
    }
    let modules = Modules {
        facts: instances.binding.facts,
        load,
        segment,
    };
    let kept = &Kept::new(scratch);
    with(&Writes::new(
        (&written, &named),
        Some(modules),
        naming,
        kept,
    ))
}

/// `ty`, a type a base record names, read in the body `segment`, with `binding` written in
/// ([`with_writes`]). What it closes to is kept where it lasts as long as the load.
pub(super) fn rebound_under(
    instances: &Instances<'_>,
    types: &Chain<'_, '_, '_, '_>,
    scratch: BumpAllocator<'_>,
    segment: crate::scope::Segment,
    binding: crate::scope::Binding<'_>,
    ty: DeclaredType<Parametric>,
) -> crate::scope::Closed {
    with_writes(instances, types, scratch, segment, binding, |writes| {
        let load = instances.load;
        let named = writes.named;
        // What the binding closes a type to is a function of the body, the type and what the
        // binding binds: where all three last, it is kept, as a view is, for a later frame to read
        // back.
        let lasting = types.in_root(ty)
            && (named.iter()).all(|named| {
                named
                    .content
                    .is_none_or(|content| lasts(types, load, content))
            });
        let mut entries = BumpVec::with_capacity_in(binding.entries().len(), scratch);
        let keyed = lasting
            && binding.entries().iter().all(|(unknown, bound)| {
                let key = match *bound {
                    crate::scope::Bound::Type(closed) | crate::scope::Bound::Carried(closed) => {
                        Some((*unknown, closed, None))
                    }
                    crate::scope::Bound::Module { carried, tree } => tree
                        .digest()
                        .map(|digest| (*unknown, carried, Some(digest))),
                };
                key.map(|key| entries.push(key)).is_some()
            });
        let key = keyed.then(|| ClosedKey {
            segment,
            ty,
            binding: &entries,
        });
        if let Some(closed) = key.and_then(|key| instances.kept_closed(key)) {
            return closed;
        }
        let closed = rebound(types, scratch, ty, writes);
        #[cfg(test)]
        CLOSED_FRESH.with(|count| count.set(count.get() + 1));
        let kept = match closed {
            crate::scope::Closed::Type(ty) => types.in_root(ty),
            crate::scope::Closed::Partial(ty) => types.in_root(ty),
            crate::scope::Closed::Same => true,
        };
        if let Some(key) = key.filter(|_| kept) {
            instances.keep_closed(key, closed);
        }
        closed
    })
}

/// The content tree of the binder at `slot` of the body `segment` under `binding`: the load's,
/// with the binding written in by tree application ([`Modules::content_under`]). The suite's
/// oracle; a frame reads the load's tree.
#[cfg(test)]
pub(super) fn content_under<'g: 'x, 'x, 'tier: 'x>(
    instances: &Instances<'g>,
    types: &'x Chain<'tier, '_, '_, 'x>,
    scratch: BumpAllocator<'x>,
    segment: crate::scope::Segment,
    binding: crate::scope::Binding<'x>,
    slot: crate::scope::Slot,
) -> Option<crate::scope::Tree<'x>> {
    with_writes(instances, types, scratch, segment, binding, |writes| {
        (writes.modules?).content_under(writes, types, scratch, slot)
    })
}

/// The tree of the view the `:|` at `site` of the body `segment` builds under `binding`, read
/// alike ([`Modules::view_tree_under`]).
#[cfg(test)]
pub(super) fn view_tree_under<'g: 'x, 'x, 'tier: 'x>(
    instances: &Instances<'g>,
    types: &'x Chain<'tier, '_, '_, 'x>,
    scratch: BumpAllocator<'x>,
    segment: crate::scope::Segment,
    binding: crate::scope::Binding<'x>,
    site: crate::scope::Site,
) -> Option<crate::scope::Tree<'x>> {
    with_writes(instances, types, scratch, segment, binding, |writes| {
        (writes.modules?).view_tree_under(writes, types, scratch, site)
    })
}

#[cfg(test)]
thread_local! {
    /// How many types a frame's binding closed afresh, finding none kept: what a test reads to see
    /// a binding close a type once. Tests reset it.
    pub(crate) static CLOSED_FRESH: Cell<usize> = const { Cell::new(0) };
    /// How many path classes a binding resolved afresh, finding none it kept ([`Writes`]).
    pub(crate) static CLASSES_FRESH: Cell<usize> = const { Cell::new(0) };
    /// How many derived names a binding worked out afresh, finding none it kept ([`Writes`]).
    pub(crate) static DERIVED_FRESH: Cell<usize> = const { Cell::new(0) };
    /// How many bindings a domain's asks were asked under ([`Bindings`]).
    pub(crate) static BINDINGS_LAID: Cell<usize> = const { Cell::new(0) };
}

/// Makes the root's instance of `bound`'x graph, binding nothing, and with it every instance it
/// reaches: the instances the load makes. The refusal the first refusing one makes ([`Refusing`]),
/// by its question and its template worded under the binding of that instance, beside the call
/// that entered it.
pub(super) fn made<'graph, 'x>(
    bound: &mut Bound<'_, '_, 'graph, GraphFacts<'graph>>,
    resting: &Resting<'graph, GraphKept>,
    facts: &'graph GraphFacts<'graph>,
    load: &'graph LoadFacts<'graph>,
    types: &Chain<'graph, 'graph, 'graph, '_>,
    scratch: BumpAllocator<'x>,
    symbols: &SymbolInterner,
) -> Option<(QuestionId, &'x ShapeError<'x>, Option<EdgeId>)>
where
    'graph: 'x,
{
    let graph = bound.graph();
    let minted = Minted::new(scratch);
    let names = |id| load.derived_name(id).or_else(|| minted.get(id));
    let keep = |name: DerivedName<'_>| minted.keep(name);
    let naming = Naming {
        names: &names,
        spellings: Spellings::new(symbols),
        laid: &keep,
    };
    let noted = &Noted::new(scratch);
    let kept = &Bindings::new(scratch);
    let domain = GraphDomain {
        facts,
        load,
        types,
        scratch,
        naming,
        noted: Some(noted),
        kept,
    };
    let mut answers = Refusing {
        answers: GraphAnswers { facts },
        shapes: load.shapes(),
        noted,
        entries: BumpVec::new_in(scratch),
        refused: BumpVec::new_in(scratch),
        unowned: None,
    };
    let root = graph.root();
    let mut words = BumpVec::new_in(scratch);
    words.extend((0..graph.node(root).handle_width()).map(|_| 0u64));
    bound.instance(
        resting,
        root,
        &Binding::new(),
        &domain,
        &mut answers,
        &mut words,
    );
    let refused = answers.chosen(scratch)?;
    let stored = facts.question(refused.question).stored();
    let Some(Payload::Refusal(template)) =
        stored.map(|stored| stored.arms[usize::from(refused.arm)])
    else {
        panic!("a refused answer names its refusal's template");
    };
    noted.latest.set(refused.names);
    let refusal = worded((types, scratch, naming), (facts, load), noted, template);
    Some((refused.question, refusal, refused.entered))
}
