//! **Module substitution**: what a binding makes a path class's variable, and what a path reads
//! off a module's content tree ([module design](../../../design/modules.md#comparing-two-paths)).
//!
//! A class's paths read through a module binder: where the binding binds that binder, the path is
//! read off the module it carries ([`path_binding`]), as a walk resolving the path under the
//! binding reads it; a view's own class is the carrier the view the binding substitutes hides its
//! label behind; otherwise the class is the one its paths fall in with the binding written into
//! their application and tree ([`Resolved::class_of`]), filed beside its recipe.
//!
//! Each is closed over the class's recipe and what [`ClassFacts`] hands it: the binding's carried
//! types, the tree it substitutes for an open tree, a body's laid signature and declared types. The
//! load's walk is one caller, resolving a path at its first read too ([`Classes::resolved_off`]).

use crate::elaborate::judge::{self, Derives};
use crate::elaborate::{SignatureMember, member_module, path_binding, signature_member};
use crate::knot::module::view::Exposure;
use crate::memory::{BumpAllocator, BumpVec};
use crate::scope::{
    BinderPart, Closed, Identity, Leaf, PathEntry, Resolution, Resolved, Segment, Shapes, Slot,
    Static, StaticType, Tree, Unknown,
};
use crate::symbols::{BinderSymbol, TypeSymbol, ValueSymbol};
use crate::type_lattice::{
    DeclaredType, KType, MeetMember, Parametric, PathClass, TypeNode, meet_member,
};
use crate::values::Chain;

/// A path of a class beside its resolution: what the class reads. Any of the class's paths says
/// alike, since its content names the class.
#[derive(Clone, Copy)]
pub struct ClassOf<'o> {
    pub entry: PathEntry<'o>,
    pub resolution: Resolution<'o>,
}

/// Why a binding gives a class no type.
#[derive(Clone, Copy, Default)]
pub struct Unread {
    /// The signature the module the binding gives declares no such member in, where it reads one.
    pub lacks: Option<Parametric>,
    /// The module the class was read off that gives it no type: it has no such member, or not one
    /// type for it.
    pub off: Option<KType>,
    /// The class its paths fall in with the binding written in, where that is another.
    pub renamed: Option<PathClass>,
}

/// What module substitution reads past a class's recipe: laid facts, and the binding's content.
pub trait ClassFacts<'p, 'o>: Derives {
    /// Hand `each` every path of `class` a binding may read it at, beside what it is read off.
    fn class_paths(&self, class: PathClass, each: &mut dyn FnMut(BinderPart<'o>, PathEntry<'o>));

    /// The recipe of `class`: one of its paths beside its resolution.
    fn class_of(&self, class: PathClass) -> Option<ClassOf<'o>>;

    /// The type the binding gives `unknown`: a type name's type, a module binder's carried type.
    fn carried(&self, unknown: Unknown) -> Option<KType>;

    /// The type carried by the module the binding gives a binder whose content tree is
    /// `identity`'s, where that names one module at every run: whichever such binder it binds.
    fn carried_holding(&self, identity: Identity) -> Option<KType>;

    /// `ty`, written over the names of `segment`'s chain, with the binding written in.
    fn rebind(&self, segment: Segment, ty: DeclaredType<Parametric>) -> Closed;

    /// Hand `each` every type the module of the class `class`, whose recipe is `of`, was written to
    /// be pinned at at its label.
    fn written_pins(&self, class: PathClass, of: &ClassOf<'o>, each: &mut dyn FnMut(Parametric));

    /// What the load fixed for the declaration at `slot` of the body `body`.
    fn declared(&self, body: Segment, slot: Slot) -> StaticType<'o>;

    /// The signature every run of the `MODULE` or `GROUP` body `body` ties, where it is known
    /// exactly.
    fn signature(&self, body: Segment) -> Option<KType>;

    /// The tree the binding substitutes for the open tree of `identity`, where it substituted one.
    fn substituted(&self, identity: Identity) -> Option<Tree<'o>>;

    /// What the closed view of `identity` binds, where it is known.
    fn viewed(&self, identity: Identity) -> Option<Option<Exposure<'o, 'p>>>;

    /// File `of` as the recipe of the class `renamed`, which the binding renamed a class to.
    fn file_class(&self, renamed: PathClass, of: ClassOf<'o>);
}

/// One reading's context: the lattice's chain, the scratch, the program's shapes, and the facts
/// it reads.
pub struct Classes<'f, 'p, 'x, 'g, 'tier, 'pair, 'reg, F> {
    pub types: &'x Chain<'tier, 'pair, 'reg, 'x>,
    pub scratch: BumpAllocator<'p>,
    pub shapes: &'g Shapes<'g>,
    pub facts: &'f F,
}

impl<'p, 'o: 'p, 'x, 'g, 'tier: 'o, 'pair, 'reg, F: ClassFacts<'p, 'o>>
    Classes<'_, 'p, 'x, 'g, 'tier, 'pair, 'reg, F>
{
    /// What `entry` reads off its root's content tree `tree`, through its application closed
    /// (`through`, `None` where it is not): a root holding the signature `held` exactly, exact at
    /// `exact`, or a view showing `view`. The type it is at every run; else `Err` beside the
    /// signature every run finds no such member in. Module substitution runs it again over what a
    /// binding makes the root ([`class_outcome`](Self::class_outcome)).
    pub fn resolved_off(
        &self,
        entry: PathEntry<'o>,
        through: Option<Option<KType>>,
        (held, exact, view): (Option<KType>, Option<Parametric>, Option<KType>),
        tree: Tree<'o>,
    ) -> Result<Resolved, Option<Parametric>> {
        let (types, scratch) = (self.types, self.scratch);
        let closed = through.and_then(|through| {
            let read = |held: KType, chain: &[ValueSymbol]| {
                // A meet leaving a part open bounds the module, whose own type a run reads.
                let inner = member_module(types, scratch, held, chain);
                let bounds = inner.is_some_and(|inner| self.leaves_open(inner));
                (!bounds)
                    .then(|| path_binding(types, scratch, held, chain, entry.label, through))
                    .flatten()
            };
            held.and_then(|held| read(held, entry.chain))
                .or_else(|| view.and_then(|view| read(view, &[])))
                // A closed tree past the chain shows the module every run reads it off.
                .or_else(|| {
                    let shown = tree.closed().then(|| self.shown(tree)).flatten();
                    shown.and_then(|shown| read(shown, &[]))
                })
        });
        // A module retyped to a closed signature, as a frame's return retypes it, holds each
        // member that signature fixes: the run's restamp target only pins more of it.
        let retyped = || match (tree, entry.through) {
            (Tree::Retyped { carried, .. }, None) => judge::static_of(types, carried)
                .filter(|carried| self.fixes(*carried, entry.label))
                .and_then(|carried| path_binding(types, scratch, carried, &[], entry.label, None)),
            _ => None,
        };
        // A label the application pins is that pin, which *fits* solves it to at every run.
        let pinned =
            through
                .flatten()
                .and_then(|through| match judge::closed_type_node(types, through) {
                    TypeNode::SignatureApply { pins, .. } => {
                        pins.get(BinderSymbol::Type(entry.label).symbol())
                    }
                    _ => None,
                });
        // A type member a body binds closed, read as the module's own.
        let bound = || match (tree, entry.through) {
            (Tree::Body { body, .. }, None) => {
                let shape = self.shapes.shape_at(body);
                let (slot, _) = shape.slot(BinderSymbol::Type(entry.label))?;
                match self.facts.declared(body, slot) {
                    Static::Closed(held) if shape.declarations(slot).is_some() => Some(held),
                    _ => None,
                }
            }
            _ => None,
        };
        // A root exact at an application pinning the label reads that pin, closed or a path's
        // class: at every run the root carries that application, so the path binds what the pin
        // does.
        let read_pin = exact.and_then(|exact| self.read_pin(exact, entry.chain, entry.label));
        match (read_pin, pinned.or(closed).or_else(bound).or_else(retyped)) {
            (Some(resolved), _) => Ok(resolved),
            (None, Some(closed)) => Ok(Resolved::Closed(closed)),
            // A root whose signature, after the chain, declares no such member reads none at any
            // run, through a known application or over names: the module the chain reaches is
            // what a run finding no such member names. One that declares it, which the load
            // cannot close — a member a nested view hides — is read by class. A root exact at a
            // variable — the type a `:Module` binder carries, a view's name — is what a run
            // finding no such member names.
            (None, None) => Err(match held {
                Some(held) => through.and_then(|_| {
                    self.declaring_none(Parametric::from(held), entry.chain, entry.label)
                }),
                // A body's type members are its text's, whatever its members carry: one binding
                // no such type member declares none at any run, over `Module`.
                None if let (Tree::Body { body, .. }, None) = (tree, entry.through)
                    && (self.shapes.shape_at(body))
                        .slot(BinderSymbol::Type(entry.label))
                        .is_none() =>
                {
                    Some(KType::EMPTY_SIGNATURE.into())
                }
                None => exact.filter(|exact| {
                    judge::node_unless_variable(types, *exact).is_none()
                        || self
                            .declaring_none(*exact, entry.chain, entry.label)
                            .is_some()
                }),
            }),
        }
    }

    /// Whether every module retyped to the signature `to` has the one member `label` it gives: not
    /// where `to` is a meet some part of which leaves `label` open, which the module's own fit
    /// pins, maybe apart from the others.
    fn fixes(&self, to: KType, label: TypeSymbol) -> bool {
        let to = Parametric::from(to);
        match meet_member(self.types, self.scratch, to, label, &mut |a, b| a == b) {
            None | Some(MeetMember::Absent) => true,
            Some(MeetMember::Declared { guaranteed, .. }) => guaranteed,
            Some(MeetMember::Varies { .. } | MeetMember::Disagrees) => false,
        }
    }

    /// The signature a module of `exact`, a root's exact static type, holds after the value
    /// members `chain`, where it declares no type member `label` at any binding: a signature
    /// declares its members whatever its pins are.
    fn declaring_none(
        &self,
        exact: Parametric,
        chain: &[ValueSymbol],
        label: TypeSymbol,
    ) -> Option<Parametric> {
        let (types, scratch) = (self.types, self.scratch);
        let signature = |held: Parametric| {
            matches!(
                judge::node_unless_variable(types, held),
                Some(
                    TypeNode::Signature { .. }
                        | TypeNode::SignatureApply { .. }
                        | TypeNode::SignatureMeet { .. }
                )
            )
        };
        let mut held = exact;
        for step in chain {
            if !signature(held) {
                return None;
            }
            match signature_member(self.facts, types, scratch, held, BinderSymbol::Value(*step)) {
                Some(SignatureMember {
                    declared: DeclaredType::Type(inner),
                    unpinned: None,
                }) => held = inner,
                _ => return None,
            }
        }
        // A meet some part of which declares the member gives it no one type where the parts pin
        // it apart.
        let none = match meet_member(types, scratch, held, label, &mut |a, b| a == b) {
            Some(member) => member == MeetMember::Absent,
            None => {
                signature(held) && {
                    let label = BinderSymbol::Type(label);
                    signature_member(self.facts, types, scratch, held, label).is_none()
                }
            }
        };
        none.then_some(held)
    }

    /// The pin of `label` in the application `exact`, a root's exact static type, holds after the
    /// value members `chain`: a closed pin, or a path variable's class. `None` for any other pin,
    /// and where `exact` holds no application pinning `label` there.
    fn read_pin(
        &self,
        exact: Parametric,
        chain: &[ValueSymbol],
        label: TypeSymbol,
    ) -> Option<Resolved> {
        let (types, scratch) = (self.types, self.scratch);
        let held =
            crate::elaborate::declared_through(self.facts, types, scratch, exact, chain, label)?;
        let TypeNode::SignatureApply { pins, .. } = judge::node_unless_variable(types, held)?
        else {
            return None;
        };
        let pin = pins.get(BinderSymbol::Type(label).symbol())?;
        if let Some(class) = judge::path_class(types, pin) {
            return Some(Resolved::Class(class));
        }
        // A pin over names is that type at every run, which a binding closes.
        Some(match judge::static_of(types, pin) {
            Some(closed) => Resolved::Closed(closed),
            None => Resolved::Over(pin),
        })
    }

    /// What the binding makes the variable of `class`, named by a record of `segment`'s: where the
    /// class's paths read through a module binder the binding binds, the path read off the module
    /// it carries, as a walk resolving the path under that binding reads it
    /// (`resolve_entry`) — module substitution; a view's own class, the
    /// carrier the view the binding substitutes hides its label behind. An error where the walk
    /// holds no path of the class, or the binding gives it no type, beside the class the paths fall
    /// in with the binding written into their application and tree, where it differs
    /// ([`Resolved::class_of`]).
    ///
    /// [`Unread`] says why the binding gives no type: what a stored [`Question::Declared`] refuses
    /// at, and what words the fault of a run reading the class.
    ///
    /// [`Question::Declared`]: crate::scope::Question::Declared
    pub fn class_outcome(&self, segment: Segment, class: PathClass) -> Result<Resolved, Unread> {
        let (resolved, module) = self.class_read(segment, class)?;
        if let Resolved::Closed(read) = resolved
            && !self.at_written_pins(segment, class, read)
        {
            let off = module.map(|module| self.retyped(segment, class, module));
            return Err(Unread {
                off,
                ..Unread::default()
            });
        }
        Ok(resolved)
    }

    /// The type `module`, which `class` is read off, is at under the retype its recipe reads it
    /// through, where that is closed: what its own fit pins there beside what is written.
    fn retyped(&self, segment: Segment, class: PathClass, module: KType) -> KType {
        let to = match self.facts.class_of(class).map(|of| of.resolution.tree) {
            Some(Tree::Retyped { carried, .. }) => self.closed(segment, carried),
            _ => None,
        };
        let pinned = |to| crate::values::pinned_at_fit(self.types, self.scratch, module, to);
        to.and_then(pinned).unwrap_or(module)
    }

    /// `ty`, written over the names of `segment`'s chain, closed by the binding.
    fn closed(&self, segment: Segment, ty: Parametric) -> Option<KType> {
        match self.facts.rebind(segment, ty.into()) {
            Closed::Same => judge::static_of(self.types, ty),
            Closed::Type(DeclaredType::Type(closed)) => Some(closed),
            _ => None,
        }
    }

    /// Whether `read`, what the binding makes `class`, is each type the class's module was written
    /// to be pinned at at the label: a module may fit a meet's parts at no one type.
    fn at_written_pins(&self, segment: Segment, class: PathClass, read: KType) -> bool {
        let Some(of) = self.facts.class_of(class) else {
            return true;
        };
        let mut alike = true;
        (self.facts).written_pins(class, &of, &mut |pin| {
            alike &= (self.closed(segment, pin)).is_none_or(|closed| closed == read);
        });
        // What the module's header is written at, closed: a type leaving a parameter open is no
        // module's own fit, which pins each.
        let tree = of.resolution.tree;
        let declared = match tree {
            Tree::Retyped { carried, .. } => self.closed(segment, carried),
            _ => None,
        };
        let declared =
            declared.filter(|to| !of.entry.reads_part(self.types) && self.leaves_open(*to));
        if let Some(TypeNode::SignatureMeet { members }) =
            declared.map(|to| judge::closed_type_node(self.types, to))
        {
            let label = BinderSymbol::Type(of.entry.label).symbol();
            alike &= (members.iter()).all(|part| match judge::closed_type_node(self.types, part) {
                TypeNode::SignatureApply { pins, .. } => {
                    pins.get(label).is_none_or(|pin| pin == read)
                }
                _ => true,
            });
        }
        alike
    }

    /// [`class_outcome`](Self::class_outcome), whatever the roots were written to pin, beside the
    /// module the class is read off.
    fn class_read(
        &self,
        segment: Segment,
        class: PathClass,
    ) -> Result<(Resolved, Option<KType>), Unread> {
        let Some(of) = self.facts.class_of(class) else {
            return Err(Unread::default());
        };
        let mut unread = Unread::default();
        // A root the binding binds is exactly the module it carries, whatever its tree's leaves
        // read, so each path of the class is read off that, as a fresh load with the root declared
        // reads it; else any binder holding the class's tree is the module at the chain's end. All
        // are one type in a run, so the first that gives it stands.
        let mut read = BumpVec::new_in(self.scratch);
        self.facts.class_paths(class, &mut |root, entry| {
            let carried = self.facts.carried(root.of.unknown());
            read.extend(carried.map(|carried| (carried, entry)));
            // The part the chain reads, where the root's type leaves what that holds open.
            let part = (!root.chain.is_empty())
                .then(|| self.facts.carried_holding(root.tree().identity()))
                .flatten();
            let at_part = PathEntry {
                chain: &[],
                ..entry
            };
            read.extend(part.map(|carried| (carried, at_part)));
        });
        let holder = (self.facts).carried_holding(of.resolution.tree.identity());
        let at_end = PathEntry {
            chain: &[],
            ..of.entry
        };
        read.extend(holder.map(|carried| (carried, at_end)));
        for (carried, entry) in read {
            let closed = match entry.through {
                None => Some(None),
                Some(through) => self.closed(segment, through).map(Some),
            };
            let module = member_module(self.types, self.scratch, carried, entry.chain);
            match self.resolved_off(
                entry,
                closed,
                (Some(carried), None, None),
                of.resolution.tree,
            ) {
                Ok(resolved) => return Ok((resolved, module)),
                Err(missing) => {
                    unread.lacks = unread.lacks.or(missing);
                    unread.off = unread.off.or(closed.and(module));
                }
            }
        }
        // A body's own member, written over names the binding closes, whatever else the body leaves
        // open.
        let own = self.shapes.own_member(
            (&of.entry, &of.resolution),
            segment,
            (self.types, self.scratch),
            |body, slot| self.facts.declared(body, slot),
        );
        if let Some(own) = own
            && let Closed::Type(DeclaredType::Type(closed)) = self.facts.rebind(segment, own.into())
        {
            let module = self.shown(of.resolution.tree);
            return Ok((Resolved::Closed(closed), module));
        }
        let tree = of.resolution.tree;
        let substituted = self.facts.substituted(tree.identity());
        // The application the paths are read through, the binding written in.
        let (through, closed) = match of.entry.through {
            None => (None, Some(None)),
            Some(through) => match self.facts.rebind(segment, through.into()) {
                Closed::Same => (
                    Some(through),
                    judge::static_of(self.types, through).map(Some),
                ),
                Closed::Type(DeclaredType::Type(closed)) => {
                    (Some(closed.into()), Some(Some(closed)))
                }
                Closed::Partial(DeclaredType::Type(partial)) => (Some(partial), None),
                _ => return Err(unread),
            },
        };
        match tree {
            // A view's own class: the carrier the view the binding substitutes hides its label
            // behind.
            Tree::View { .. } if of.entry.chain.is_empty() => {
                if let Some(substituted) = substituted
                    && let Some(viewed) = self.facts.viewed(substituted.identity())
                    && let Some(built) = viewed.and_then(|viewed| viewed.built)
                    && let Some(carrier) =
                        crate::type_lattice::member(built.to.bindings, of.entry.label)
                {
                    return judge::static_of(self.types, carrier)
                        .map(|carrier| (Resolved::Closed(carrier), Some(built.view)))
                        .ok_or(unread);
                }
            }
            _ => {}
        }
        // The root as the binding shows it: the recipe's tree, read before substitution through
        // the types its leaves carry and its retypes' targets ([`shown`](Self::shown)); then the
        // substituted tree, by the signature it shows closed.
        let leaf = self.shown(tree).map(|held| (held, None, &[][..], tree));
        let applied = substituted.and_then(|tree| {
            let held = self.shown(tree)?;
            Some((held, Some(held.into()), &[][..], tree))
        });
        for (held, exact, chain, tree) in leaf.into_iter().chain(applied) {
            let entry = PathEntry { chain, ..of.entry };
            match self.resolved_off(entry, closed, (Some(held), exact, None), tree) {
                Ok(resolved) => return Ok((resolved, Some(held))),
                Err(missing) => {
                    unread.lacks = unread.lacks.or(missing);
                    unread.off = unread.off.or(closed.and(Some(held)));
                }
            }
        }
        // A module the binding gives that declares no such member renames no class.
        if (unread.lacks).is_some_and(|owner| judge::static_of(self.types, owner).is_some()) {
            return Err(unread);
        }
        // The class the paths fall in, the binding written into their application and tree.
        let tree = substituted.unwrap_or(tree);
        let Some(renamed) = Resolved::class_of(of.entry.label, through, tree.identity()) else {
            return Err(unread);
        };
        if renamed == class {
            return Err(unread);
        }
        let entry = PathEntry {
            through,
            name: PathEntry::minted(of.entry.root, of.entry.chain, of.entry.label, through),
            ..of.entry
        };
        let resolution = Resolution {
            tree,
            resolved: Resolved::Class(renamed),
        };
        self.facts
            .file_class(renamed, ClassOf { entry, resolution });
        Err(Unread {
            renamed: Some(renamed),
            ..unread
        })
    }

    /// Whether `to` is a meet with a part leaving a head parameter unpinned. A path read through
    /// the meet itself is that parameter's bound, where the module a run holds may carry less: a
    /// signature or an application so read gives no type.
    fn leaves_open(&self, to: KType) -> bool {
        match judge::closed_type_node(self.types, to) {
            TypeNode::SignatureMeet { members } => {
                (members.iter()).any(|part| super::trees::leaves_unpinned(self.types, part.into()))
            }
            _ => false,
        }
    }

    /// The signature `tree`, a module's content tree, shows at every run, where it fixes one: a
    /// retype's carried type, a frame's module by the signature recorded beside its digest, a
    /// body's own, which the load types whatever its captures hold, and a view's own, where the
    /// load built it.
    pub fn shown(&self, tree: Tree<'o>) -> Option<KType> {
        // A view the load built shows its own signature; a view's nested module member is its
        // own view, retyped to the type its slot declares, which pins no more than that view does.
        let viewed = |view: Tree<'o>| {
            let viewed = self.facts.viewed(view.identity())??;
            viewed.built.map(|built| built.view)
        };
        match tree {
            Tree::View { .. } => viewed(tree),
            Tree::Retyped {
                carried, source, ..
            } => match source {
                Tree::View { .. } => viewed(*source),
                _ => None,
            }
            .or_else(|| {
                // A retype shows its restamp target over what its source shows, where that pins
                // every head parameter, as each module's type does.
                let to = judge::static_of(self.types, carried)?;
                let pinned = |own: &KType| {
                    !self.leaves_open(*own)
                        && !super::trees::leaves_unpinned(self.types, (*own).into())
                };
                let Some(own) = self.shown(*source).filter(pinned) else {
                    return (!self.leaves_open(to)).then_some(to);
                };
                Some(
                    match crate::values::retype_target(self.types, self.scratch, own.into(), to) {
                        DeclaredType::Type(target) => target,
                        DeclaredType::Scheme(_) => to,
                    },
                )
            }),
            Tree::Digest(_, Some(bare)) => bare.signature,
            Tree::Body { body, .. } => self.facts.signature(body),
            // A leaf's module, by the type its binder carries under the binding, read through the
            // leaf's chain.
            Tree::Leaf(Leaf::Bound {
                binder,
                chain,
                within: None,
                ..
            })
            | Tree::Leaf(Leaf::Call {
                holder: Some(binder),
                chain,
                ..
            }) => crate::elaborate::member_module(
                self.types,
                self.scratch,
                self.facts.carried(binder.unknown())?,
                chain,
            ),
            _ => None,
        }
    }
}
