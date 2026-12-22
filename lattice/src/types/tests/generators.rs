//! The bespoke strategy the laws run over: type trees interned into a live chain as they are
//! built, so every generated value is a real handle rather than a description of one.
//!
//! The alphabets are tiny on purpose — three binder names, three Type names, two keywords, two
//! value names — because the interesting collisions are structural, and a wide alphabet makes two
//! generated types share a shape only by accident.
//!
//! The chain's tiers and every scratch buffer live in the bump tier — storage outside the graph —
//! so a test owns a bare arena. A strategy is `'static`, so the chain it interns into reads its
//! arena as `'static`; the arena is freed when the last chain over it drops ([`WorldTypes`]), so a
//! test process holds only the worlds of the laws still running. Everything transient — a generated value's
//! scratch buffers, a sealed group's window — lives in a fresh arena dropped as soon as the value
//! is built ([`with_scratch`]), so generation keeps nothing but interned content.
//!
//! Generation runs over raw [`Handle`]s, as the lattice itself does, and each public strategy hands
//! its draw out at the narrowest type it guarantees: a [`KType`] where the draw is concrete, a
//! [`Parametric`] for a variable, a [`Scheme`] for a binder, and a [`DeclaredType`] where it may be
//! either.
//!
//! A law draws its precondition by construction rather than filtering for it, since a case that
//! passes without exercising the law is invisible to proptest. A [`Vocabulary`] says what a draw
//! may hold — variables, and whether a shape or function is drawn under a group of its own — and
//! the paired strategies build what independent draws line up only by accident: two shapes over
//! one key ([`arb_shape_pair`]), arguments a candidate admits ([`arb_admitted_pair`]), a shape
//! below another ([`arb_shape_below`]), an ordered pair or chain by [`Widening`]s ([`arb_chain`]),
//! and a scheme with its own instance ([`arb_own_instance`]). What still misses a precondition is a
//! `prop_assume!` the laws' reject budget counts.

use std::collections::HashMap;
use std::ops::Deref;
use std::ptr::NonNull;
use std::rc::Rc;

use proptest::prelude::*;

use crate::symbols::{BinderSymbol, KeywordSymbol, SymbolInterner, TypeSymbol, ValueSymbol};
use bumpstorage::{Bump, BumpAllocator, LaysRuns};

use super::raw::RawRegistry;
use super::raw::walk::visit;
use super::raw::{lattice, substitute};
use crate::types::SEED;
use crate::types::chain::TypeChain;
use crate::types::handle::{DeclaredType, Handle, KType, Parametric, Scheme, TypeHandle, wrap};
use crate::types::kind::KKind;
use crate::types::node::{
    Binding as GroupBinding, ContentKey, DerivedId, Group, PathClass, PieceStep, SpellingPiece,
    Step, TypeNode,
};
use crate::types::operators::{FoldDirection, ReductionMode};
use crate::types::ranking;
use crate::types::schema::{SchemaDraft, SigOrigin};
use crate::types::shape::shape_slots;
use crate::types::shape::{DeferredReturnSurface, DispatchTokenElement, RawRank, dense_classes};
use crate::types::tiers::{Agent, Branch, BumpHalf, Frozen, Habitat, Own, RootBuilder};
use crate::types::typed::{instantiate_quantified, is_subtype_of, join, meet};
use crate::types::walk::Variance;
use crate::types::walk::unary::Visit;
use crate::types::window::{RecursiveGroupWindow, RelativeSchema};

use super::RawSchemes;

/// The arena a world's chains live in, read as `'static` so a strategy can hold them, and freed
/// when the last [`WorldTypes`] over it drops.
///
/// Sound because every reference into the bump is reached through a chain over it, or through a
/// [`World`], which holds one, and a law keeps what it reads only in its own body, while the
/// thread's world outlives it. A generated value is a handle, a digest, and points into nothing.
struct Arena(NonNull<Bump>);

impl Arena {
    fn new() -> Rc<Arena> {
        Rc::new(Arena(NonNull::from(Box::leak(Box::new(Bump::new())))))
    }

    /// The bump, read as `'static`.
    fn bump(&self) -> BumpAllocator<'static> {
        // SAFETY: the bump is live until `drop` below, and no reference into it outlives every
        // chain over it (the type's comment).
        unsafe { self.0.as_ref() }
    }
}

impl Drop for Arena {
    fn drop(&mut self) {
        // SAFETY: the pointer is the `Box` that `Arena::new` leaked, and the last chain reading the
        // bump dropped before this arena, its last holder.
        drop(unsafe { Box::from_raw(self.0.as_ptr()) });
    }
}

/// A world's chain beside the arena it lives in. The chain is declared first, so it drops before
/// the arena, which goes once no other chain holds it.
pub struct WorldTypes {
    chain: TypeChain<'static, WorldHalf>,
    _arena: Rc<Arena>,
}

impl Deref for WorldTypes {
    type Target = TypeChain<'static, WorldHalf>;

    fn deref(&self) -> &Self::Target {
        &self.chain
    }
}

/// The arena's shape under Miri: chains laid over it and interning into it, the builder's and the
/// branch's, dropped before the arena frees the bump.
#[test]
fn an_arena_outlives_every_chain_over_it() {
    let owner = Arena::new();
    let arena = owner.bump();
    let builder = RootBuilder::over(arena, &SEED);
    let seeding = WorldTypes {
        chain: TypeChain::building(WorldHalf::Building(builder)),
        _arena: owner.clone(),
    };
    with_scratch(|scratch| seeding.union_of(scratch, &[KType::NUMBER, KType::STR]));
    let frozen = builder.freeze();
    drop(seeding);
    let types = Rc::new(WorldTypes {
        chain: TypeChain::new(
            frozen,
            Agent::in_region(arena),
            WorldHalf::Branch(BumpHalf::new(arena)),
        ),
        _arena: owner,
    });
    let held = types.clone();
    with_scratch(|scratch| types.union_of(scratch, &[KType::NUMBER, KType::NULL]));
    drop(types);
    with_scratch(|scratch| held.union_of(scratch, &[KType::STR, KType::NULL]));
}

/// Run `build` over a fresh scratch arena, dropped as soon as it returns.
pub fn with_scratch<R>(build: impl FnOnce(BumpAllocator<'_>) -> R) -> R {
    build(&Bump::new())
}

/// The half a [`World`]'s chain writes: the root builder while the world seeds its load, then a
/// branch over the frozen load and an agent tier.
#[derive(Clone, Copy)]
pub enum WorldHalf {
    Building(&'static RootBuilder<'static>),
    Branch(BumpHalf<'static>),
}

impl LaysRuns<'static> for WorldHalf {
    fn lay<T>(self, len: usize, fill: impl FnMut(usize) -> T) -> &'static [T] {
        match self {
            WorldHalf::Building(builder) => builder.lay(len, fill),
            WorldHalf::Branch(half) => half.lay(len, fill),
        }
    }

    fn text(self, text: &str) -> &'static str {
        match self {
            WorldHalf::Building(builder) => builder.text(text),
            WorldHalf::Branch(half) => half.text(text),
        }
    }
}

impl Habitat<'static> for WorldHalf {
    fn own(self) -> Option<Own<'static>> {
        match self {
            WorldHalf::Building(builder) => builder.own(),
            WorldHalf::Branch(half) => half.own(),
        }
    }

    fn own_or_lay(self) -> Own<'static> {
        match self {
            WorldHalf::Building(builder) => builder.own_or_lay(),
            WorldHalf::Branch(half) => half.own_or_lay(),
        }
    }
}

impl World {
    /// The branch the world's chain writes, once anything has landed in it.
    pub fn branch(&self) -> Option<&'static Branch<'static>> {
        match self.types.half() {
            WorldHalf::Building(_) => None,
            WorldHalf::Branch(half) => half.branch(),
        }
    }
}

/// [`World::grounds`], interned in `types`.
fn grounds_in(types: &TypeChain<'static, WorldHalf>) -> Vec<KType> {
    vec![
        KType::NUMBER,
        KType::STR,
        KType::ANY,
        KType::ANY_VALUE,
        KType::ANY_CODE,
        KType::of_kind(KKind::AnyType),
        KType::LIST_OF_ANY,
        KType::of_kind(KKind::ProperType),
        // A bound spanning two members, which the order, a union's canonical form, the meet and
        // the unifier each read whole.
        with_scratch(|scratch| types.union_of(scratch, &[KType::NUMBER, KType::STR])),
    ]
}

/// How many generated types a world's root is seeded with before its laws draw.
const SEEDED: usize = 256;

/// One chain, one interner and the alphabets, shared by every strategy in a `proptest!` block.
///
/// The chain is a branch over a root seeded with types drawn from the generators themselves, so a
/// law's types span two tiers: what repeats the seed's content resolves in the root, and what is
/// new lands in the branch over it.
#[derive(Clone)]
pub struct World {
    pub types: Rc<WorldTypes>,
    /// The frozen load under `types`, seeded from the generators.
    pub frozen: &'static Frozen<'static>,
    pub symbols: Rc<SymbolInterner>,
    pub binders: Rc<Vec<BinderSymbol>>,
    pub type_names: Rc<Vec<TypeSymbol>>,
    pub keywords: Rc<Vec<KeywordSymbol>>,
    pub values: Rc<Vec<ValueSymbol>>,
    /// [`World::grounds`], interned once in `types` rather than at every draw that reads them.
    grounds: Rc<Vec<KType>>,
}

impl World {
    pub fn new() -> World {
        let symbols = Rc::new(SymbolInterner::new());
        let declare_binder =
            |text: &str| BinderSymbol::declared(text, &symbols).expect("a bindable token");
        let declare_type = |text: &str| TypeSymbol::declared(text, &symbols).expect("a Type token");
        let declare_keyword =
            |text: &str| KeywordSymbol::declared(text, &symbols).expect("a keyword token");
        let declare_value =
            |text: &str| ValueSymbol::declared(text, &symbols).expect("a value token");
        let owner = Arena::new();
        let arena = owner.bump();
        let builder = RootBuilder::over(arena, &SEED);
        let types = Rc::new(WorldTypes {
            chain: TypeChain::building(WorldHalf::Building(builder)),
            _arena: owner.clone(),
        });
        let seeding = World {
            grounds: Rc::new(grounds_in(&types)),
            types,
            // Read by no seeding draw; the frozen load replaces it below.
            frozen: &SEED,
            binders: Rc::new(vec![
                declare_binder("x"),
                declare_binder("y"),
                declare_binder("z"),
            ]),
            type_names: Rc::new(vec![
                declare_type("Elt"),
                declare_type("Item"),
                declare_type("Wrap"),
            ]),
            keywords: Rc::new(vec![declare_keyword("PURE"), declare_keyword("WRAP")]),
            values: Rc::new(vec![declare_value("a"), declare_value("b")]),
            symbols,
        };
        let mut runner = proptest::test_runner::TestRunner::deterministic();
        let pool = arb_any(seeding.clone(), 3);
        for _ in 0..SEEDED {
            pool.new_tree(&mut runner)
                .expect("a generated type")
                .current();
        }
        drop(pool);
        let frozen = builder.freeze();
        let types = Rc::new(WorldTypes {
            chain: TypeChain::new(
                frozen,
                Agent::in_region(arena),
                WorldHalf::Branch(BumpHalf::new(arena)),
            ),
            _arena: owner,
        });
        World {
            grounds: Rc::new(grounds_in(&types)),
            types,
            frozen,
            ..seeding
        }
    }

    /// Types with no free variable in them — what a rigid variable's bound is drawn from, so
    /// nothing above a bound is itself rigid.
    pub fn grounds(&self) -> Vec<KType> {
        self.grounds.as_ref().clone()
    }

    /// The bound a piece's base takes for `kind`, beside each step a piece of it may read and the
    /// bound that step reads off it: a list's element (0), a record's fields (1), a dict's key and
    /// value (2), and a signature's head parameter, which its slot reads, under a module that fits
    /// the signature (3) or under the signature itself (4), whose own member is no type; and the
    /// parameter two signatures share, read through their meet under the meet itself, open (5) or
    /// with one part pinning it (6).
    fn piece_base(&self, kind: u8) -> (KType, Vec<(PieceStep, KType)>) {
        let types = &self.types;
        match kind % PIECE_KINDS {
            0 => (
                KType::LIST_OF_ANY,
                vec![(PieceStep::Step(Step::Element), KType::ANY)],
            ),
            1 => {
                let (x, y) = (self.binders[0], self.binders[1]);
                let fields = [(x, KType::NUMBER), (y, KType::ANY)];
                let record = with_scratch(|scratch| types.record(scratch, &fields));
                (
                    record,
                    vec![
                        (PieceStep::Step(Step::Field(x)), KType::NUMBER),
                        (PieceStep::Step(Step::Field(y)), KType::ANY),
                    ],
                )
            }
            2 => (
                types.dict(KType::STR, KType::ANY),
                vec![
                    (PieceStep::Step(Step::Key), KType::STR),
                    (PieceStep::Step(Step::Value), KType::ANY),
                ],
            ),
            kind @ (5 | 6) => {
                let meets = self.meets();
                let through = if kind == 5 { meets.open } else { meets.mixed };
                let step = PieceStep::Member {
                    through,
                    label: self.type_names[0],
                };
                (through, vec![(step, KType::ANY)])
            }
            kind => {
                let (signature, module) = self.signature_and_module();
                let through = PieceStep::Member {
                    through: signature,
                    label: self.type_names[0],
                };
                let bound = if kind == 3 { module } else { signature };
                (bound, vec![(through, KType::ANY)])
            }
        }
    }

    /// The signature `SIG FOR ALL Elt. #[(VAL a :Elt)]` and a module that fits it at `Number`:
    /// `#[(Elt = Number) (VAL a :Number)]`.
    fn signature_and_module(&self) -> (KType, KType) {
        let (label, types) = (self.type_names[0], &self.types);
        let signature = with_scratch(|scratch| {
            let parameter = types.head_parameter(label, KType::ANY);
            let mut draft = SchemaDraft::new(scratch);
            draft.origin = SigOrigin::Declared;
            draft.insert_parameter(label, parameter);
            draft.insert_value_slot(self.values[0], parameter);
            types.signature(scratch, draft)
        });
        let module = with_scratch(|scratch| {
            let mut draft = SchemaDraft::new(scratch);
            draft.origin = SigOrigin::Declared;
            draft.insert_manifest(label, KType::NUMBER);
            draft.insert_value_slot(self.values[0], KType::NUMBER);
            types.signature(scratch, draft)
        });
        (signature, module)
    }

    /// [`signature_and_module`](Self::signature_and_module)'s signature beside a second over the
    /// same head parameter, `SIG FOR ALL Elt. #[(VAL b :Elt)]`, and what a member piece through
    /// their meet reads.
    pub fn meets(&self) -> Meets {
        let (label, types) = (self.type_names[0], &self.types);
        let (first, first_only) = self.signature_and_module();
        let second = with_scratch(|scratch| {
            let parameter = types.head_parameter(label, KType::ANY);
            let mut draft = SchemaDraft::new(scratch);
            draft.origin = SigOrigin::Declared;
            draft.insert_parameter(label, parameter);
            draft.insert_value_slot(self.values[1], parameter);
            types.signature(scratch, draft)
        });
        let at = |signature: KType, pin: KType| {
            with_scratch(|scratch| {
                types.signature_apply::<KType>(
                    scratch,
                    signature,
                    &[(BinderSymbol::Type(label), pin)],
                )
            })
        };
        let meet = |parts: &[KType]| with_scratch(|scratch| types.signature_meet(scratch, parts));
        let module = |a: KType, b: KType| {
            with_scratch(|scratch| {
                let mut draft = SchemaDraft::new(scratch);
                draft.origin = SigOrigin::Declared;
                draft.insert_value_slot(self.values[0], a);
                draft.insert_value_slot(self.values[1], b);
                types.signature(scratch, draft)
            })
        };
        let either = with_scratch(|scratch| types.union_of(scratch, &[KType::NUMBER, KType::STR]));
        // `#[(VAL b :(FN :{x :Elt} -> ret))]`: `Elt` read contravariantly, or both ways where
        // `ret` is `Elt` too.
        let taking = |both: bool| {
            with_scratch(|scratch| {
                let parameter = types.head_parameter(label, KType::ANY);
                let ret = if both { parameter } else { KType::NULL.into() };
                let taken = types.function_type(scratch, &[(self.binders[0], parameter)], ret);
                let mut draft = SchemaDraft::new(scratch);
                draft.origin = SigOrigin::Declared;
                draft.insert_parameter(label, parameter);
                draft.insert_value_slot(self.values[1], taken);
                types.signature(scratch, draft)
            })
        };
        let (sink, cell) = (taking(false), taking(true));
        let eats = with_scratch(|scratch| {
            types.function_type::<KType>(scratch, &[(self.binders[0], KType::NUMBER)], KType::NULL)
        });
        // `SIG FOR ALL #{Elt: Number} #[(VAL a :slot)]`, `slot` the parameter or `Str`.
        let under_number = |reads: bool| {
            with_scratch(|scratch| {
                let parameter = types.head_parameter(label, KType::NUMBER);
                let slot = if reads { parameter } else { KType::STR.into() };
                let mut draft = SchemaDraft::new(scratch);
                draft.origin = SigOrigin::Declared;
                draft.insert_parameter(label, parameter);
                draft.insert_value_slot(self.values[0], slot);
                types.signature(scratch, draft)
            })
        };
        // `SIG FOR ALL Inner. #[(LET Elt = Inner) (VAL slot :Inner)]`.
        let boxing = |slot: ValueSymbol| {
            with_scratch(|scratch| {
                let inner = types.head_parameter(self.type_names[1], KType::ANY);
                let mut draft = SchemaDraft::new(scratch);
                draft.origin = SigOrigin::Declared;
                draft.insert_parameter(self.type_names[1], inner);
                draft.insert_manifest(label, inner);
                draft.insert_value_slot(slot, inner);
                types.signature(scratch, draft)
            })
        };
        let (boxed, boxed_a) = (boxing(self.values[1]), boxing(self.values[0]));
        let fixed = with_scratch(|scratch| {
            let mut draft = SchemaDraft::new(scratch);
            draft.origin = SigOrigin::Declared;
            draft.insert_manifest(label, KType::NUMBER);
            draft.insert_value_slot(self.values[1], KType::NUMBER);
            types.signature(scratch, draft)
        });
        // A module whose own `Elt` is `own`, beside its `a` and `b`.
        let owning = |own: KType, a: KType, b: KType| {
            with_scratch(|scratch| {
                let mut draft = SchemaDraft::new(scratch);
                draft.origin = SigOrigin::Declared;
                draft.insert_manifest(label, own);
                draft.insert_value_slot(self.values[0], a);
                draft.insert_value_slot(self.values[1], b);
                types.signature(scratch, draft)
            })
        };
        Meets {
            parts: [first, second],
            open: meet(&[first, second]),
            mixed: meet(&[at(first, KType::NUMBER), second]),
            wide: meet(&[at(first, either), at(second, either)]),
            agree: module(KType::NUMBER, KType::NUMBER),
            differ: module(KType::NUMBER, KType::STR),
            first_only,
            sink,
            cell,
            contra: meet(&[first, sink]),
            eats_apart: module(KType::STR, eats),
            bounded: under_number(true),
            unread: under_number(false),
            boxed: meet(&[at(first, KType::NUMBER), boxed]),
            fixed_pin: meet(&[at(first, KType::NUMBER), fixed]),
            fixed_apart: meet(&[at(first, KType::STR), fixed]),
            settled: meet(&[fixed, boxed]),
            own: meet(&[boxed, boxed_a]),
            own_number: owning(KType::NUMBER, KType::NUMBER, KType::NUMBER),
            own_str: owning(KType::STR, KType::NUMBER, KType::STR),
            own_apart: owning(KType::NUMBER, KType::STR, KType::NUMBER),
            split: meet(&[at(first, KType::NUMBER), at(second, KType::STR)]),
        }
    }

    /// What a quantifier is bound to: the argument pool, plus a list and a function alone — a
    /// ground, a composite or `Never`, and a lexical variable over a union among them has a member
    /// for its lower end.
    fn binding_pool(&self) -> Vec<KType> {
        let mut pool = self.argument_pool();
        pool.push(self.types.list(KType::NUMBER));
        pool.push(self.concrete(function_of(self, KType::NUMBER.raw())));
        pool
    }

    /// The `pick`th binding-pool type within `bound`, counting round, `Never` left out where
    /// `inhabited`: `Never` lies within every bound and a ground bound within itself, so one does
    /// either way.
    fn binding_within(
        &self,
        scratch: BumpAllocator<'_>,
        bound: KType,
        pick: usize,
        inhabited: bool,
    ) -> KType {
        let within: Vec<KType> = self
            .binding_pool()
            .into_iter()
            .filter(|kt| !(inhabited && *kt == KType::NEVER))
            .filter(|kt| is_subtype_of(&self.types, scratch, *kt, bound))
            .collect();
        within[pick % within.len()]
    }

    /// `binding` within `bound`, for the `index`th variable of a group: its type, or where `lexical`
    /// the lexical variable over that type — an inhabited one, since a variable over `Never` would
    /// be its point — or, where `widened`, the one from that type up to `Any`, above `bound`, which
    /// a binding at its lower end fits. The drawn name is shifted by `index`, so a group's lexical
    /// bindings are named apart: a scope binds a name once at a level.
    fn bind_within(
        &self,
        scratch: BumpAllocator<'_>,
        bound: KType,
        index: usize,
        binding: &Binding,
        (lexical, widened): (bool, bool),
    ) -> Handle {
        let within = self.binding_within(scratch, bound, binding.within, lexical);
        if !lexical {
            return within.raw();
        }
        let name = self.type_names[(binding.name + index) % self.type_names.len()];
        match widened {
            true => {
                // A lower end lies strictly under its bound.
                let lower = if within == KType::ANY {
                    KType::NEVER
                } else {
                    within
                };
                lexical_between(self, scratch, (binding.level, name), lower, KType::ANY).raw()
            }
            false => lexical_over(self, scratch, binding.level, name, within, binding.lower).raw(),
        }
    }

    /// The index of the ground spanning two members among [`grounds`](World::grounds).
    fn spanning_ground(&self) -> usize {
        self.grounds()
            .iter()
            .position(|kt| matches!(self.types.node(*kt), TypeNode::Union { .. }))
            .expect("one ground is a union")
    }

    /// The grounds plus a few composites: what an argument is drawn from, and what a widening
    /// unions in.
    fn argument_pool(&self) -> Vec<KType> {
        let mut pool = self.grounds();
        pool.push(KType::BOOL);
        pool.push(KType::NEVER);
        pool.push(with_scratch(|scratch| {
            self.types.union_of(scratch, &[KType::NUMBER, KType::STR])
        }));
        // Unions whose members pour into one planted variable, through a list or a parameter.
        let lists = [self.types.list(KType::NUMBER), self.types.list(KType::STR)];
        pool.push(with_scratch(|scratch| self.types.union_of(scratch, &lists)));
        let functions = [
            self.concrete(function_of(self, KType::NUMBER.raw())),
            self.concrete(function_of(self, KType::STR.raw())),
        ];
        pool.push(with_scratch(|scratch| {
            self.types.union_of(scratch, &functions)
        }));
        // What lies within each bound a piece's base takes ([`piece_base`](Self::piece_base)): a
        // record with its fields, a dict, and a module that fits its signature, beside the
        // signature itself.
        let (x, y) = (self.binders[0], self.binders[1]);
        let fields = [(x, KType::NUMBER), (y, KType::STR)];
        pool.push(with_scratch(|scratch| self.types.record(scratch, &fields)));
        pool.push(self.types.dict(KType::STR, KType::NUMBER));
        let (signature, module) = self.signature_and_module();
        pool.extend([module, signature]);
        // And within the meets a piece's base takes: modules whose parts agree and differ on the
        // parameter they share, and a meet pinning both parts at a union.
        let meets = self.meets();
        pool.extend([
            meets.agree,
            meets.differ,
            meets.wide,
            meets.open,
            meets.mixed,
        ]);
        pool
    }

    /// What a widening unions in: the argument pool, less `Never`, which widens nothing, and `Any`,
    /// which is the top step.
    fn widening_pool(&self) -> Vec<KType> {
        self.argument_pool()
            .into_iter()
            .filter(|kt| *kt != KType::NEVER && *kt != KType::ANY)
            .collect()
    }

    /// A raw draw as what it is declared as: a scheme, or a type that may hold a variable.
    pub fn declared(&self, raw: Handle) -> DeclaredType<Parametric> {
        self.types.declared(raw)
    }

    /// A raw draw from a concrete strategy as the [`KType`] it is.
    fn concrete(&self, raw: Handle) -> KType {
        self.types
            .concrete(wrap(raw))
            .expect("a concrete strategy draws a concrete type")
    }
}

impl Default for World {
    fn default() -> Self {
        World::new()
    }
}

/// What a draw may contain beyond the atoms and composites.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Vocabulary {
    /// Rigid variables outside sealed content: lexical variables and whatever an enclosing shape's
    /// group or signature's head hands down.
    pub variables: bool,
    /// Whether a shape or function may (or must) be drawn under a quantifier group of its own.
    pub groups: Groups,
}

/// Whether a shape or function is drawn as a scheme's body, under a quantifier group of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Groups {
    Never,
    Maybe,
    /// The outermost shape or function binds one; what lies under it may.
    Always,
    /// The outermost shape or function binds one; nothing under it does.
    Outer,
}

impl Vocabulary {
    /// No variable and no binder: a concrete type.
    pub const CONCRETE: Vocabulary = Vocabulary {
        variables: false,
        groups: Groups::Never,
    };
    /// Everything.
    pub const ANY: Vocabulary = Vocabulary {
        variables: true,
        groups: Groups::Maybe,
    };
    /// Variables but no binder anywhere: a type, never a scheme.
    pub const CLOSED: Vocabulary = Vocabulary {
        variables: true,
        groups: Groups::Never,
    };

    /// What the positions under the outermost shape or function draw: `Always` and `Outer` bind the
    /// outermost group only.
    fn nested(self) -> Vocabulary {
        let groups = match self.groups {
            Groups::Always => Groups::Maybe,
            Groups::Outer => Groups::Never,
            groups => groups,
        };
        Vocabulary { groups, ..self }
    }

    /// The group sizes a binder over `positions` plantable positions may draw: each variable takes
    /// two of them, so a group has up to `positions / 2`.
    fn group_sizes(self, positions: usize) -> std::ops::Range<usize> {
        let most = positions / 2;
        match self.groups {
            Groups::Never => 0..1,
            Groups::Maybe => 0..most + 1,
            Groups::Always | Groups::Outer => {
                assert!(
                    most >= 1,
                    "a binder that must bind a group has two positions"
                );
                1..most + 1
            }
        }
    }
}

/// A type tree of at most `depth` composite levels, interned as it is built: any type, parametric
/// ones and schemes included.
pub fn arb_any(world: World, depth: u32) -> BoxedStrategy<DeclaredType<Parametric>> {
    arb_raw(world.clone(), depth)
        .prop_map(move |raw| world.declared(raw))
        .boxed()
}

/// [`arb_any`] under `vocabulary`, which may not demand a group: a mixed draw has no one outermost
/// binder to demand it of.
pub fn arb_any_with(
    world: World,
    depth: u32,
    vocabulary: Vocabulary,
) -> BoxedStrategy<DeclaredType<Parametric>> {
    let none = || Rc::new(Vec::new());
    arb_type_in(world.clone(), depth, none(), none(), vocabulary)
        .prop_map(move |raw| world.declared(raw))
        .boxed()
}

/// [`arb_any`]'s draw, raw.
fn arb_raw(world: World, depth: u32) -> BoxedStrategy<Handle> {
    arb_type_in(
        world,
        depth,
        Rc::new(Vec::new()),
        Rc::new(Vec::new()),
        Vocabulary::ANY,
    )
}

/// A **concrete** type tree: no free `Quantified`, lexical variable, head parameter or quantified
/// binder outside sealed content. Opaque carriers, signatures, sealed families and their
/// applications are drawn as [`arb_any`] draws them.
pub fn arb_concrete(world: World, depth: u32) -> BoxedStrategy<KType> {
    arb_type_in(
        world.clone(),
        depth,
        Rc::new(Vec::new()),
        Rc::new(Vec::new()),
        Vocabulary::CONCRETE,
    )
    .prop_map(move |raw| world.concrete(raw))
    .boxed()
}

/// [`arb_any`] with the rigid variables in scope: `bound` are an enclosing shape's quantifiers,
/// which do not cross into a nested shape's own binder, and `members` are an enclosing signature's
/// head parameters, which do. `vocabulary` says what may occur outside sealed content; a group it
/// demands belongs to a shape or function drawn directly, not to this mixed draw.
fn arb_type_in(
    world: World,
    depth: u32,
    bound: Rc<Vec<Handle>>,
    members: Rc<Vec<Handle>>,
    vocabulary: Vocabulary,
) -> BoxedStrategy<Handle> {
    debug_assert!(matches!(vocabulary.groups, Groups::Never | Groups::Maybe));
    let leaf = arb_leaf(world.clone(), bound.clone(), members.clone(), vocabulary);
    if depth == 0 {
        return leaf;
    }
    // One subtree strategy, shared by every arm that recurses: a strategy is immutable, so the
    // arms draw exactly what copies of their own would, and the tree is built once per level
    // rather than once per arm — which, compounded over the depth, dominated each draw.
    let child = arb_type_in(
        world.clone(),
        depth - 1,
        bound.clone(),
        members.clone(),
        vocabulary,
    );
    let inner = || child.clone();
    let (list_world, dict_world) = (world.clone(), world.clone());
    let (record_world, function_world) = (world.clone(), world.clone());
    let (union_world, apply_world) = (world.clone(), world.clone());
    let (shape_world, sig_world, group_world) = (world.clone(), world.clone(), world.clone());
    let (family_world, applied_world) = (world.clone(), world.clone());
    let (shape_members, function_members) = (members.clone(), members.clone());
    // A constructor is a concrete type, so an application draws one.
    let constructor = arb_type_in(
        world.clone(),
        depth - 1,
        bound.clone(),
        members.clone(),
        Vocabulary::CONCRETE,
    );
    let family = arb_family(family_world, depth);
    let pin = arb_pin(world.clone(), bound.clone(), members.clone(), vocabulary);
    prop_oneof![
        6 => leaf,
        2 => inner().prop_map(move |element| list_world.types.list(element)),
        2 => (inner(), inner())
            .prop_map(move |(key, value)| dict_world.types.dict(key, value)),
        2 => arb_fields(record_world.clone(), inner()).prop_map(move |fields| {
            with_scratch(|scratch| record_world.types.record(scratch, &fields))
        }),
        2 => arb_function(function_world, depth, function_members, vocabulary),
        2 => prop::collection::vec(inner(), 1..4).prop_map(move |members| {
            with_scratch(|scratch| union_world.types.union_of(scratch, &members))
        }),
        1 => (constructor, arb_fields(apply_world.clone(), inner())).prop_map(
            move |(constructor, arguments)| {
                let constructor = apply_world.concrete(constructor);
                with_scratch(|scratch| {
                    apply_world
                        .types
                        .constructor_apply(scratch, constructor, &arguments)
                })
            }
        ),
        3 => arb_shape(shape_world, depth, shape_members, vocabulary),
        2 => arb_signature_type_in(sig_world, depth, pin),
        1 => arb_sealed_member(group_world, depth).prop_map(KType::raw),
        1 => family.clone().prop_map(KType::raw),
        1 => (family, inner()).prop_map(move |(family, argument)| {
            let parameter = BinderSymbol::Type(applied_world.type_names[0]);
            with_scratch(|scratch| {
                applied_world
                    .types
                    .constructor_apply(scratch, family, &[(parameter, argument)])
            })
        }),
    ]
    .boxed()
}

/// The atoms, plus whatever rigid variables are in scope.
///
/// A free abstract leaf is minted **generative** — an opaque ascription's per-application mint —
/// so it is never mistaken for one of an enclosing signature's own members. A schema's members
/// reach a slot only by being handed down through `members`, which is the invariant projection
/// guarantees: a nonce-free abstract sourced at the canonical binder *is* a declared member.
fn arb_leaf(
    world: World,
    bound: Rc<Vec<Handle>>,
    members: Rc<Vec<Handle>>,
    vocabulary: Vocabulary,
) -> BoxedStrategy<Handle> {
    let atoms = prop_oneof![
        Just(KType::NUMBER.raw()),
        Just(KType::STR.raw()),
        Just(KType::BOOL.raw()),
        Just(Handle::ANY),
        Just(Handle::ANY_VALUE),
        Just(Handle::ANY_CODE),
        Just(Handle::NEVER),
        Just(Handle::IDENTIFIER),
        Just(Handle::SYMBOL),
        Just(Handle::TYPE_NAME_TOKEN),
        Just(Handle::EXPRESSION),
        Just(Handle::LITERAL),
        Just(Handle::BLOCK),
        Just(Handle::DECLARATION),
        Just(Handle::BINDER),
        Just(Handle::NAME),
        Just(Handle::KEYWORD),
        Just(KType::of_kind(KKind::ProperType).raw()),
        Just(KType::of_kind(KKind::AnyType).raw()),
        Just(KType::of_kind(KKind::NewType).raw()),
    ];
    let deferred = {
        let names = world.type_names.clone();
        let types = world.types.clone();
        (0..names.len())
            .prop_map(move |index| {
                types
                    .deferred_return(DeferredReturnSurface::Type(names[index]))
                    .raw()
            })
            .boxed()
    };
    let opaque = arb_opaque(world.clone()).prop_map(KType::raw);
    let lexical = prop_oneof![
        3 => arb_lexical(world.clone()).prop_map(|variable| variable.raw()),
        2 => arb_projection(world.clone()).prop_map(|variable| variable.raw()),
        1 => arb_path_variable(world.clone()).prop_map(|variable| variable.raw()),
    ];
    // A code kind needing names: a kind from three levels of the code tree, needing one to three
    // names of the binder alphabet.
    let needing_world = world.clone();
    let needing = (
        prop::sample::select(&[KType::BLOCK, KType::EXPRESSION, KType::BINDER][..]),
        prop::sample::subsequence(world.binders.as_ref().clone(), 1..=3),
    )
        .prop_map(move |(kind, names)| {
            with_scratch(|scratch| {
                needing_world
                    .types
                    .code_needing(scratch, kind, &names)
                    .raw()
            })
        });
    // An unbuilt code kind, over every kind of the code tree, `Code` (which is `Code` itself)
    // included.
    let unbuilt_world = world.clone();
    let unbuilt = prop::sample::select(
        &[
            KType::ANY_CODE,
            KType::BLOCK,
            KType::EXPRESSION,
            KType::DECLARATION,
            KType::BINDER,
            KType::LITERAL,
            KType::SYMBOL,
            KType::NAME,
            KType::IDENTIFIER,
        ][..],
    )
    .prop_map(move |kind| unbuilt_world.types.code_unbuilt(kind).raw());
    let needing = prop_oneof![2 => needing, 1 => unbuilt];
    if !vocabulary.variables {
        return prop_oneof![8 => atoms, 1 => deferred, 3 => opaque, 3 => needing].boxed();
    }
    let mut rigid: Vec<Handle> = bound.as_ref().clone();
    rigid.extend(members.iter().copied());
    if rigid.is_empty() {
        return prop_oneof![8 => atoms, 1 => deferred, 3 => opaque, 2 => lexical, 3 => needing]
            .boxed();
    }
    let in_scope = (0..rigid.len()).prop_map(move |index| rigid[index]);
    prop_oneof![
        6 => atoms,
        1 => deferred,
        2 => opaque,
        2 => lexical,
        3 => needing,
        4 => in_scope
    ]
    .boxed()
}

/// A head parameter, named from the type alphabet over a ground bound, beside a type that may read
/// it anywhere a signature's member type may.
pub fn arb_over_head_parameter(world: World, depth: u32) -> BoxedStrategy<(TypeSymbol, Handle)> {
    (0..world.type_names.len(), 0..world.grounds().len())
        .prop_flat_map(move |(name, bound)| {
            let name = world.type_names[name];
            let parameter = world.types.head_parameter(name, world.grounds()[bound]);
            let members = Rc::new(vec![parameter.raw()]);
            arb_type_in(
                world.clone(),
                depth,
                Rc::new(Vec::new()),
                members,
                Vocabulary::ANY,
            )
            .prop_map(move |kt| (name, kt))
        })
        .boxed()
}

/// An opaque carrier, named from the type alphabet, meeting a ground bound.
pub fn arb_opaque(world: World) -> BoxedStrategy<KType> {
    (0..world.type_names.len(), 0..world.grounds().len())
        .prop_map(move |(name, bound)| {
            let bound = world.grounds()[bound];
            world
                .types
                .carrier(world.type_names[name], bound, OPAQUE_KEY)
        })
        .boxed()
}

/// A lexical variable at one of two levels or a derived name, which every relation treats as one,
/// named from the type alphabet, over a ground bound — weighted toward the `Number | Str` ground,
/// where it may sit above a lower end of one member.
pub fn arb_lexical(world: World) -> BoxedStrategy<Parametric> {
    let grounds = world.grounds().len();
    let bound = prop_oneof![2 => Just(world.spanning_ground()), 1 => 0..grounds];
    (0..RIGID_LEVELS, 0..world.type_names.len(), bound, 0..3u8)
        .prop_map(move |(level, name, bound, lower)| {
            let (name, bound) = (world.type_names[name], world.grounds()[bound]);
            with_scratch(|scratch| lexical_over(&world, scratch, level, name, bound, lower))
        })
        .boxed()
}

/// A projection of a lexical variable at a step its bound guarantees. The bound is a list, a dict
/// or a record of one to three fields, each child a ground or one such composite over grounds, or a
/// union of two of one kind, two records sharing a field: a union draws a lower end, and two members
/// whose pieces meet reduce the projection to that point. A quarter of the time the piece is read
/// once more, where it guarantees a step of its own.
pub fn arb_projection(world: World) -> BoxedStrategy<Parametric> {
    let grounds = world.grounds().len();
    let ground_world = world.clone();
    let ground = (0..grounds)
        .prop_map(move |index| ground_world.grounds()[index])
        .boxed();
    let names = prop::sample::subsequence(world.binders.as_ref().clone(), 1..=3);
    let composite = |world: World, child: BoxedStrategy<KType>| {
        (0..3u8, child.clone(), child, names.clone())
            .prop_map(move |(kind, a, b, names)| composite_over(&world, kind, a, b, &names))
            .boxed()
    };
    let child = prop_oneof![2 => ground.clone(), 1 => composite(world.clone(), ground)].boxed();
    let union_world = world.clone();
    let union = (
        0..3u8,
        (child.clone(), child.clone(), child.clone(), child.clone()),
        names.clone(),
        any::<bool>(),
    )
        .prop_map(move |(kind, (a, b, c, d), names, same)| {
            let first = composite_over(&union_world, kind, a, b, &names);
            let second =
                composite_over(&union_world, kind, if same { a } else { c }, d, &names[..1]);
            with_scratch(|scratch| union_world.types.union_of(scratch, &[first, second]))
        });
    let bound = prop_oneof![2 => composite(world.clone(), child), 1 => union];
    (
        bound,
        0..RIGID_LEVELS,
        0..world.type_names.len(),
        0..3u8,
        (any::<u8>(), any::<u8>()),
        prop::bool::weighted(0.25),
    )
        .prop_map(move |(bound, level, name, lower, (first, second), again)| {
            with_scratch(|scratch| {
                let name = world.type_names[name];
                let base = lexical_over(&world, scratch, level, name, bound, lower);
                let piece = project_at(&world, scratch, base, first).unwrap_or(base);
                match again {
                    true => project_at(&world, scratch, piece, second).unwrap_or(piece),
                    false => piece,
                }
            })
        })
        .boxed()
}

/// A list of `a` (`kind` 0), a dict from `b` to `a` (1), or a record over `names`, its first field
/// `a` and the rest `b` (2).
fn composite_over(world: &World, kind: u8, a: KType, b: KType, names: &[BinderSymbol]) -> KType {
    let types = &world.types;
    match kind {
        0 => types.list(a),
        1 => types.dict(b, a),
        _ => {
            let fields: Vec<_> = names
                .iter()
                .enumerate()
                .map(|(at, name)| (*name, if at == 0 { a } else { b }))
                .collect();
            with_scratch(|scratch| types.record(scratch, &fields))
        }
    }
}

/// The `pick`th piece of `base` its bound guarantees, counting round, or `None` where it
/// guarantees none.
fn project_at(
    world: &World,
    scratch: BumpAllocator<'_>,
    base: Parametric,
    pick: u8,
) -> Option<Parametric> {
    let steps = [Step::Element, Step::Key, Step::Value]
        .into_iter()
        .chain(world.binders.iter().map(|name| Step::Field(*name)));
    let pieces: Vec<_> = steps
        .filter_map(|step| world.types.projection(scratch, base, step))
        .collect();
    (!pieces.is_empty()).then(|| pieces[usize::from(pick) % pieces.len()])
}

/// A path class's variable: one of two classes, named from the type alphabet, over a ground
/// bound.
pub fn arb_path_variable(world: World) -> BoxedStrategy<Parametric> {
    let grounds = world.grounds().len();
    (0..2u64, 0..world.type_names.len(), 0..grounds)
        .prop_map(move |(class, name, bound)| {
            let (name, bound) = (world.type_names[name], world.grounds()[bound]);
            world
                .types
                .path_variable(PathClass([class, 0]), name, bound)
        })
        .boxed()
}

/// The levels [`lexical_over`] reads: two lexical levels, then a derived name.
const RIGID_LEVELS: usize = 3;

/// The lexical variable at `level` named `name` over `bound`, or a derived name for the last of
/// [`RIGID_LEVELS`], above a lower end of one member — the first for `lower` 1, the second for 2 —
/// where `bound` is a union.
fn lexical_over(
    world: &World,
    scratch: BumpAllocator<'_>,
    level: usize,
    name: TypeSymbol,
    bound: KType,
    lower: u8,
) -> Parametric {
    let types = &world.types;
    let lower = match (types.node(bound), lower) {
        (TypeNode::Union { members }, 1 | 2) => members
            .get(usize::from(lower) - 1)
            .expect("a union has two members"),
        _ => KType::NEVER,
    };
    lexical_between(world, scratch, (level, name), lower, bound)
}

/// The lexical variable at `level` named `name` between `lower` and `bound`, or at the last rigid
/// level the derived name standing for one.
fn lexical_between(
    world: &World,
    scratch: BumpAllocator<'_>,
    (level, name): (usize, TypeSymbol),
    lower: KType,
    bound: KType,
) -> Parametric {
    let types = &world.types;
    match level + 1 == RIGID_LEVELS {
        // Each name its own spelling, over its lower end.
        true => {
            let name = format!("({} OVER ", world.symbols.render(name.symbol()));
            let spelling = [
                SpellingPiece::Text(&name),
                SpellingPiece::Operand(lower.into()),
                SpellingPiece::Text(")"),
            ];
            types.derived(scratch, DerivedId([7, 0]), &spelling, lower, bound)
        }
        false => types.lexical_between(scratch, level, name, lower, bound),
    }
}

/// One quantifier's binding, drawn before its bound is known: a binding-pool type within the
/// bound, or the lexical variable over that type at a level and name, with a lower end where the
/// type is a union. Which of the two is the drawing strategy's to say.
#[derive(Clone, Debug)]
pub struct Binding {
    within: usize,
    level: usize,
    name: usize,
    lower: u8,
}

/// A [`Binding`] over the world's alphabets.
fn arb_binding(world: &World) -> impl Strategy<Value = Binding> + use<> {
    (
        0..world.binding_pool().len(),
        0..2usize,
        0..world.type_names.len(),
        0..3u8,
    )
        .prop_map(|(within, level, name, lower)| Binding {
            within,
            level,
            name,
            lower,
        })
}

/// Whether a scheme is reachable from `kt`.
fn holds_binder<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    kt: Handle,
) -> bool {
    visit(types, scratch, kt, &mut |_, node, _| {
        if node.binds_quantifiers() {
            Visit::Stop
        } else {
            Visit::Descend
        }
    })
}

/// The declaring scope a generated opaque mint is sourced at — any id that is not the canonical
/// binder, since the canonical binder is reserved for a signature's own members.
const OPAQUE_KEY: ContentKey = ContentKey(1);

/// Zero to three named fields over `value`, keyed from the binder alphabet, each name once: a
/// later draw for a name replaces an earlier one in place, the record a parser that rejects
/// duplicate fields would have kept.
fn arb_fields(
    world: World,
    value: BoxedStrategy<Handle>,
) -> impl Strategy<Value = Vec<(BinderSymbol, Handle)>> + use<> {
    prop::collection::vec((0..world.binders.len(), value), 0..3).prop_map(move |drawn| {
        let mut fields: Vec<(BinderSymbol, Handle)> = Vec::new();
        for (name, kt) in drawn {
            let name = world.binders[name];
            match fields.iter_mut().find(|(held, _)| *held == name) {
                Some(field) => field.1 = kt,
                None => fields.push((name, kt)),
            }
        }
        fields
    })
}

/// A bucket key: a run of keywords from the keyword alphabet, `positions` long.
fn arb_key(
    world: World,
    positions: std::ops::Range<usize>,
) -> impl Strategy<Value = Vec<KeywordSymbol>> + use<> {
    prop::collection::vec(0..world.keywords.len(), positions)
        .prop_map(move |picks| picks.into_iter().map(|k| world.keywords[k]).collect())
}

/// An expression shape over a key of one to four keywords — see [`arb_shape_over`].
fn arb_shape(
    world: World,
    depth: u32,
    members: Rc<Vec<Handle>>,
    vocabulary: Vocabulary,
) -> BoxedStrategy<Handle> {
    arb_key(world.clone(), 1..5)
        .prop_flat_map(move |key| {
            arb_shape_over(world.clone(), key, depth, members.clone(), vocabulary)
        })
        .boxed()
}

/// An expression shape over `key`, the body of a scheme over a quantifier group of its own where
/// `vocabulary` allows or demands one. Every variable is minted under a variable-free bound.
///
/// Each variable is planted at **two** positions on purpose — two slots, or a slot and the return,
/// so a one-slot shape binds a group too — so the laws about quantified shapes run over variables
/// that relate two positions, which a group sprinkled at random would rarely give; the group has
/// at most `(key.len() + 1) / 2` variables, so no planting overwrites another. Each slot is ranked
/// `_` or by a small integer, so written order and rankings with ties both occur. Each occurrence
/// takes a [`planted`] form, both one form half the time, so a union argument can pour its members
/// into one variable through a list or a function's parameter, and a function's parameter can cap
/// what a bare occurrence pours in.
fn arb_shape_over(
    world: World,
    key: Vec<KeywordSymbol>,
    depth: u32,
    members: Rc<Vec<Handle>>,
    vocabulary: Vocabulary,
) -> BoxedStrategy<Handle> {
    let grounds = world.grounds();
    let positions = key.len();
    // The return is the last plantable position, as in `arb_function`.
    prop::collection::vec(0..grounds.len(), vocabulary.group_sizes(positions + 1))
        .prop_flat_map(move |bounds| arb_group_plan(bounds, positions))
        .prop_flat_map(move |plan| {
            let world = world.clone();
            let key = key.clone();
            let (bounds, binding) = group_plan(&world, &plan);
            let vars: Rc<Vec<Handle>> = Rc::new(
                bounds
                    .iter()
                    .enumerate()
                    .map(|(index, bound)| world.types.quantified(index, *bound).raw())
                    .collect(),
            );
            let names: Vec<TypeSymbol> = world.type_names[..bounds.len()].to_vec();
            let position = || {
                arb_type_in(
                    world.clone(),
                    depth.saturating_sub(1),
                    vars.clone(),
                    members.clone(),
                    vocabulary.nested(),
                )
            };
            (
                prop::collection::vec(position(), positions + 1),
                prop::collection::vec(prop::option::of(0..3u32), positions),
                arb_plantings(positions + 1, vars.len()),
            )
                .prop_map(move |(mut slots, ranks, plantings)| {
                    for (variable, (pair, forms)) in vars.iter().zip(&plantings) {
                        for (position, form) in pair.iter().zip(forms) {
                            slots[*position] = planted(&world, *variable, *form);
                        }
                    }
                    let ret = slots.pop().expect("the return is the last position");
                    let run: Vec<DispatchTokenElement> = key
                        .iter()
                        .zip(slots)
                        .flat_map(|(keyword, slot)| {
                            [
                                DispatchTokenElement::Keyword(*keyword),
                                DispatchTokenElement::Slot(slot),
                            ]
                        })
                        .collect();
                    let ranks: Vec<RawRank> = ranks
                        .into_iter()
                        .map(|rank| rank.map_or(RawRank::Unnumbered, RawRank::Numbered))
                        .collect();
                    with_scratch(|scratch| {
                        let classes = dense_classes(scratch, &ranks);
                        world
                            .types
                            .shape_scheme_binding_raw(
                                scratch, &names, &bounds, &binding, &run, classes, ret,
                            )
                            .0
                    })
                })
        })
        .boxed()
}

/// Where a binder's `variables` are planted among its `positions`: two distinct positions each,
/// no position shared between two variables, and a [`planted`] form at each position. The second
/// position repeats the first's form half the time, so two bare or two wrapped occurrences stay
/// as frequent as a bare one beside a function's parameter.
fn arb_plantings(
    positions: usize,
    variables: usize,
) -> impl Strategy<Value = Vec<([usize; 2], [u8; 2])>> {
    debug_assert!(positions >= 2 * variables, "two positions per variable");
    // Every form [`planted`] knows but a record's field.
    let forms = prop::sample::select(&[0u8, 1, 2, 3, 5, 6, 7, 8, 9][..]);
    (
        prop::sample::subsequence((0..positions).collect::<Vec<usize>>(), 2 * variables)
            .prop_shuffle(),
        prop::collection::vec((forms.clone(), prop::option::of(forms)), variables),
    )
        .prop_map(|(picked, forms)| {
            picked
                .chunks(2)
                .map(|pair| [pair[0], pair[1]])
                .zip(forms)
                .map(|(pair, (first, second))| (pair, [first, second.unwrap_or(first)]))
                .collect()
        })
}

/// A group's draw before its bounds and bindings are settled ([`group_plan`]): each variable's
/// ground, the slot binding it if any, and its piece draw — a base pick, which makes it a piece
/// where it lands on another variable, the kind of bound that base takes, and which of that kind's
/// steps it reads.
/// How many bounds a piece's base takes ([`World::piece_base`]).
const PIECE_KINDS: u8 = 7;

/// Two signatures over one head parameter `Elt`, and the types a member piece through their meet
/// is read over ([`World::meets`]).
pub struct Meets {
    /// `SIG FOR ALL Elt. #[(VAL a :Elt)]` and `#[(VAL b :Elt)]`.
    pub parts: [KType; 2],
    /// Their meet, `Elt` open in both.
    pub open: KType,
    /// Their meet with the first part pinning `Elt` at `Number`.
    pub mixed: KType,
    /// Their meet with both parts pinning `Elt` at `Number | Str`.
    pub wide: KType,
    /// A module whose `a` and `b` are both `Number`.
    pub agree: KType,
    /// A module whose `a` is `Number` and `b` is `Str`.
    pub differ: KType,
    /// A module that fits the first part alone.
    pub first_only: KType,
    /// `SIG FOR ALL Elt. #[(VAL b :(FN :{x :Elt} -> Null))]`, reading `Elt` contravariantly.
    pub sink: KType,
    /// `SIG FOR ALL Elt. #[(VAL b :(FN :{x :Elt} -> Elt))]`, reading `Elt` both ways.
    pub cell: KType,
    /// The meet of the first part and `sink`, `Elt` open in both.
    pub contra: KType,
    /// A module whose `a` is `Str` and `b` takes a `Number`: it fits the first part at `Str` and
    /// up, `sink` at `Number` and down, so each part of `contra` and no one type.
    pub eats_apart: KType,
    /// `SIG FOR ALL #{Elt: Number} #[(VAL a :Elt)]`: `Elt` read covariantly under a bound.
    pub bounded: KType,
    /// `SIG FOR ALL #{Elt: Number} #[(VAL a :Str)]`: `Elt` bounded, and read by no member.
    pub unread: KType,
    /// The first part pinning `Elt` at `Number`, met with `SIG FOR ALL Inner. #[(LET Elt = Inner)
    /// (VAL b :Inner)]`, whose manifest `Elt` reads a parameter it leaves open.
    pub boxed: KType,
    /// The first part pinning `Elt` at `Number`, met with `SIG #[(LET Elt = Number) (VAL b
    /// :Number)]`, a manifest `Elt` closed under its pins.
    pub fixed_pin: KType,
    /// The same with the first part pinning `Elt` at `Str`: the parts fix it apart.
    pub fixed_apart: KType,
    /// The closed manifest part met with the open one of `boxed`: the closed one fixes `Elt` for
    /// both.
    pub settled: KType,
    /// The open manifest part of `boxed` met with `SIG FOR ALL Inner. #[(LET Elt = Inner) (VAL a
    /// :Inner)]`: each a module's own `Elt`, so one for both.
    pub own: KType,
    /// A module whose own `Elt` is `Number`, as are its `a` and `b`.
    pub own_number: KType,
    /// A module whose own `Elt` is `Str`, its `a` a `Number` and its `b` a `Str`.
    pub own_str: KType,
    /// A module whose own `Elt` is `Number`, its `a` a `Str` and its `b` a `Number`: it fits each
    /// part of `fixed_apart`.
    pub own_apart: KType,
    /// The first part pinning `Elt` at `Number` and the second at `Str`: `differ` fits it.
    pub split: KType,
}

#[derive(Clone, Debug)]
struct GroupDraw {
    grounds: Vec<usize>,
    named: Vec<Option<u16>>,
    pieces: Vec<(Option<usize>, u8, u8)>,
}

/// A [`GroupDraw`] over a group whose variables take `grounds`, among `slots` slots.
fn arb_group_plan(grounds: Vec<usize>, slots: usize) -> impl Strategy<Value = GroupDraw> {
    let variables = grounds.len();
    (
        arb_binding_slots(slots, variables),
        prop::collection::vec(
            (
                prop::option::weighted(0.7, 0..8usize),
                0..PIECE_KINDS,
                0..2u8,
            ),
            variables,
        ),
    )
        .prop_map(move |(named, pieces)| GroupDraw {
            grounds: grounds.clone(),
            named,
            pieces,
        })
}

/// A [`GroupDraw`]'s bounds and bindings, in declaration order. A variable no slot binds becomes a
/// piece of the other variable its pick lands on where that one is no piece and the variable is no base
/// itself; the base then takes the bound of its kind ([`World::piece_base`]), and each piece of it
/// one of that kind's steps, at the bound that step reads off it.
fn group_plan(world: &World, draw: &GroupDraw) -> (Vec<KType>, Vec<GroupBinding>) {
    let arity = draw.grounds.len();
    let mut bounds: Vec<KType> = draw.grounds.iter().map(|at| world.grounds()[*at]).collect();
    let mut binding: Vec<GroupBinding> = (draw.named.iter())
        .map(|named| named.map_or(GroupBinding::Solved, GroupBinding::Names))
        .collect();
    let mut base = vec![false; arity];
    for variable in 0..arity {
        let (pick, _, which) = draw.pieces[variable];
        // Another variable of the group.
        let Some(of) = pick
            .filter(|_| arity > 1)
            .map(|pick| (variable + 1 + pick % (arity - 1)) % arity)
        else {
            continue;
        };
        let is_piece = |at: usize| matches!(binding[at], GroupBinding::Piece { .. });
        if of == variable
            || binding[variable] != GroupBinding::Solved
            || is_piece(of)
            || base[variable]
        {
            continue;
        }
        let (bound, steps) = world.piece_base(draw.pieces[of].1);
        let (step, piece_bound) = steps[usize::from(which) % steps.len()];
        base[of] = true;
        bounds[of] = bound;
        bounds[variable] = piece_bound;
        binding[variable] = GroupBinding::Piece {
            of: u16::try_from(of).expect("a small group"),
            step,
        };
    }
    (bounds, binding)
}

/// Which of a group's `variables` a slot binds, among `slots` slots (a function's parameters in
/// symbol-sorted key order): each variable at most one slot, no slot binding two.
fn arb_binding_slots(slots: usize, variables: usize) -> impl Strategy<Value = Vec<Option<u16>>> {
    let most = variables.min(slots);
    prop::sample::subsequence((0..slots).collect::<Vec<usize>>(), 0..=most)
        .prop_map(move |picked| {
            let mut binding: Vec<Option<u16>> = picked
                .into_iter()
                .map(|slot| Some(u16::try_from(slot).expect("few slots")))
                .collect();
            binding.resize(variables, None);
            binding
        })
        .prop_shuffle()
}

/// A function type of one to three parameters, the body of a scheme over a quantifier group of its
/// own where `vocabulary` allows or demands one. Every variable is minted under a variable-free
/// bound.
///
/// A variable is planted at **two** positions — two parameters, or a parameter and the return —
/// for the reason [`arb_shape_over`] plants one at two, so the group has at most
/// `(arity + 1) / 2` variables. Each occurrence takes a [`planted`] form, as there.
fn arb_function(
    world: World,
    depth: u32,
    members: Rc<Vec<Handle>>,
    vocabulary: Vocabulary,
) -> BoxedStrategy<Handle> {
    let grounds = world.grounds().len();
    // The return is the last plantable position, so even a one-parameter function gives a variable
    // two places to occur.
    (1..=world.binders.len())
        .prop_flat_map(move |arity| {
            (
                Just(arity),
                prop::collection::vec(0..grounds, vocabulary.group_sizes(arity + 1)),
            )
        })
        .prop_flat_map(|(arity, bounds)| (Just(arity), arb_group_plan(bounds, arity)))
        .prop_flat_map(move |(arity, plan)| {
            let world = world.clone();
            let (bounds, binding) = group_plan(&world, &plan);
            let vars: Rc<Vec<Handle>> = Rc::new(
                bounds
                    .iter()
                    .enumerate()
                    .map(|(index, bound)| world.types.quantified(index, *bound).raw())
                    .collect(),
            );
            let names: Vec<TypeSymbol> = world.type_names[..bounds.len()].to_vec();
            let position = arb_type_in(
                world.clone(),
                depth.saturating_sub(1),
                vars.clone(),
                members.clone(),
                vocabulary.nested(),
            );
            (
                prop::collection::vec(position, arity + 1),
                arb_plantings(arity + 1, vars.len()),
            )
                .prop_map(move |(mut positions, plantings)| {
                    for (variable, (pair, forms)) in vars.iter().zip(&plantings) {
                        for (position, form) in pair.iter().zip(forms) {
                            positions[*position] = planted(&world, *variable, *form);
                        }
                    }
                    let ret = positions.pop().expect("the return is the last position");
                    let params: Vec<(BinderSymbol, Handle)> =
                        world.binders.iter().copied().zip(positions).collect();
                    with_scratch(|scratch| {
                        world
                            .types
                            .function_scheme_binding_raw(
                                scratch, &names, &bounds, &binding, &params, ret,
                            )
                            .0
                    })
                })
        })
        .boxed()
}

/// A planted variable in one of ten forms: itself (`form` 0), a list's element (1), a function's
/// parameter (2), which reaches the variable from above, an application's pin (3), a record's field
/// (4), the pin both parts of [`World::meets`]'s meet share (5), which a module fits at every
/// type at which it fits each part, the pin of one of its signatures whose members read the
/// parameter only contravariantly (6), covariantly under a bound (7) or nowhere, under a bound (8),
/// or a function's parameter in a union beside `Number` (9), which an argument that takes the
/// `Number` member leaves unreached, so a later class solves the variable.
/// A pin under a bound may lie outside it: no module fits there.
fn planted(world: &World, variable: Handle, form: u8) -> Handle {
    let pin = [(BinderSymbol::Type(world.type_names[0]), variable)];
    let pinning = |signature: KType| {
        with_scratch(|scratch| {
            world
                .types
                .signature_apply::<Handle>(scratch, signature, &pin)
        })
    };
    match form {
        0 => variable,
        1 => world.types.list(variable),
        2 => function_of(world, variable),
        3 => pinned_at(world, variable),
        5 => with_scratch(|scratch| {
            let parts = (world.meets().parts)
                .map(|part| world.types.signature_apply::<Handle>(scratch, part, &pin));
            world.types.signature_meet(scratch, &parts)
        }),
        6 => pinning(world.meets().sink),
        7 => pinning(world.meets().bounded),
        8 => pinning(world.meets().unread),
        9 => with_scratch(|scratch| {
            let member = function_of(world, variable);
            world
                .types
                .union_of::<Handle>(scratch, &[KType::NUMBER.raw(), member])
        }),
        _ => with_scratch(|scratch| world.types.record(scratch, &[(world.binders[0], variable)])),
    }
}

/// A declared signature over one head parameter, its one value slot holding the parameter bare, as
/// a list's element or as a function's parameter; the parameter's name; and a signature type
/// offered against it: the signature pinning the parameter at a ground, a module whose slot holds a
/// ground where the parameter was — which fits where the ground lies under the parameter's bound —
/// or an unrelated draw.
pub fn arb_pinnable(world: World) -> BoxedStrategy<(KType, TypeSymbol, KType)> {
    let grounds = world.grounds().len();
    let drawn = arb_signature_type(world.clone(), 2);
    (0..grounds, 0..3u8, 0..grounds, 0..3u8, drawn)
        .prop_map(move |(bound, form, ground, offer, drawn)| {
            let (types, name) = (&world.types, world.type_names[0]);
            let (bound, ground) = (world.grounds()[bound], world.grounds()[ground]);
            let parameter = types.head_parameter(name, bound);
            with_scratch(|scratch| {
                let mut draft = SchemaDraft::new(scratch);
                draft.origin = SigOrigin::Declared;
                draft.insert_parameter(name, parameter);
                let slot = planted(&world, parameter.raw(), form);
                draft.insert_value_slot(world.values[0], world.declared(slot));
                let signature = types.signature(scratch, draft);
                let offered = match offer {
                    0 => types.signature_apply(
                        scratch,
                        signature,
                        &[(BinderSymbol::Type(name), ground)],
                    ),
                    1 => {
                        let mut draft = SchemaDraft::new(scratch);
                        let slot = planted(&world, ground.raw(), form);
                        draft.insert_value_slot(world.values[0], world.declared(slot));
                        types.signature(scratch, draft)
                    }
                    _ => drawn,
                };
                (signature, name, offered)
            })
        })
        .boxed()
}

/// `SIG FOR ALL #{Name: Any} (v :Name) WITH {Name = pin}`, over the first names of the alphabets.
fn pinned_at(world: &World, pin: Handle) -> Handle {
    with_scratch(|scratch| {
        let name = world.type_names[0];
        let parameter = world.types.head_parameter(name, KType::ANY);
        let mut draft = SchemaDraft::new(scratch);
        draft.origin = SigOrigin::Declared;
        draft.insert_parameter(name, parameter);
        draft.insert_value_slot(world.values[0], parameter);
        let signature = world.types.signature(scratch, draft);
        world.types.signature_apply::<Handle>(
            scratch,
            signature,
            &[(BinderSymbol::Type(name), pin)],
        )
    })
}

/// `FN :{x :parameter} -> Null`.
fn function_of(world: &World, parameter: Handle) -> Handle {
    with_scratch(|scratch| {
        world
            .types
            .function_type(scratch, &[(world.binders[0], parameter)], KType::NULL.raw())
    })
}

/// A signature type: a signature, an application of one pinning some of its head parameters at
/// ground types, or the meet of two applications.
pub fn arb_signature_type(world: World, depth: u32) -> BoxedStrategy<KType> {
    let pin = arb_pin(
        world.clone(),
        Rc::new(Vec::new()),
        Rc::new(Vec::new()),
        Vocabulary::CONCRETE,
    );
    arb_signature_type_in(world.clone(), depth, pin)
        .prop_map(move |raw| world.concrete(raw))
        .boxed()
}

/// [`arb_signature_type`], each pin drawn by `pin`.
fn arb_signature_type_in(
    world: World,
    depth: u32,
    pin: BoxedStrategy<Handle>,
) -> BoxedStrategy<Handle> {
    let meet_world = world.clone();
    let application = arb_application(world.clone(), depth, pin);
    prop_oneof![
        2 => arb_signature(world, depth).prop_map(KType::raw),
        2 => application.clone(),
        1 => (application.clone(), application).prop_map(
            move |(a, b)| with_scratch(|scratch| meet_world.types.signature_meet(scratch, &[a, b]))
        ),
    ]
    .boxed()
}

/// What an application pins a head parameter at: a ground type, or under `vocabulary` with
/// variables also a variable — a lexical one, a path's, or one in scope — or a list of one, which
/// the order compares by handle as it does any pin.
fn arb_pin(
    world: World,
    bound: Rc<Vec<Handle>>,
    members: Rc<Vec<Handle>>,
    vocabulary: Vocabulary,
) -> BoxedStrategy<Handle> {
    let grounds = world.grounds();
    let ground = (0..grounds.len()).prop_map(move |pick| grounds[pick].raw());
    if !vocabulary.variables {
        return ground.boxed();
    }
    let mut rigid: Vec<Handle> = bound.as_ref().clone();
    rigid.extend(members.iter().copied());
    let lexical = arb_lexical(world.clone()).prop_map(|variable| variable.raw());
    let path = arb_path_variable(world.clone()).prop_map(|variable| variable.raw());
    let variable = if rigid.is_empty() {
        prop_oneof![2 => lexical, 1 => path].boxed()
    } else {
        let in_scope = (0..rigid.len()).prop_map(move |index| rigid[index]);
        prop_oneof![2 => lexical, 1 => path, 2 => in_scope].boxed()
    };
    let listed = variable
        .clone()
        .prop_map(move |variable| world.types.list(variable));
    prop_oneof![2 => ground, 2 => variable, 1 => listed].boxed()
}

/// A drawn signature with each of its head parameters pinned at what `pin` draws or left open —
/// the signature itself where it pins none.
fn arb_application(world: World, depth: u32, pin: BoxedStrategy<Handle>) -> BoxedStrategy<Handle> {
    let picks = prop::collection::vec(prop::option::of(pin), 2);
    (arb_signature(world.clone(), depth), picks)
        .prop_map(move |(signature, picks)| {
            let TypeNode::Signature { schema, .. } = world.types.node(signature) else {
                unreachable!("a drawn signature is one");
            };
            let pins: Vec<(BinderSymbol, Handle)> = schema
                .parameters
                .iter()
                .zip(picks)
                .filter_map(|((name, _), pick)| pick.map(|pick| (BinderSymbol::Type(*name), pick)))
                .collect();
            with_scratch(|scratch| {
                world
                    .types
                    .signature_apply::<Handle>(scratch, signature, &pins)
            })
        })
        .boxed()
}

/// An interface with a handful of members of each kind: a declared signature over head parameters
/// with ground bounds, or a module's schema, which has none.
///
/// The parameters are chosen first and their handles handed down to every member type, so a slot
/// that names `Elt` names the very handle the schema binds it to — which is what the elaborator
/// produces and what the relations assume.
pub fn arb_signature(world: World, depth: u32) -> BoxedStrategy<KType> {
    let grounds = world.grounds();
    let outer = world.clone();
    (
        prop::collection::vec((0..world.type_names.len(), 0..grounds.len()), 0..2),
        any::<bool>(),
    )
        .prop_flat_map(move |(declared, module)| {
            let world = outer.clone();
            let mut parameters: Vec<(TypeSymbol, Parametric)> = Vec::new();
            for (name, bound) in declared {
                let name = world.type_names[name];
                if parameters.iter().all(|(held, _)| *held != name) {
                    let parameter = world.types.head_parameter(name, world.grounds()[bound]);
                    parameters.push((name, parameter));
                }
            }
            let origin = if module && parameters.is_empty() {
                SigOrigin::Module
            } else {
                SigOrigin::Declared
            };
            let members: Rc<Vec<Handle>> =
                Rc::new(parameters.iter().map(|(_, kt)| kt.raw()).collect());
            let none = Rc::new(Vec::new());
            let manifest = arb_type_in(
                world.clone(),
                depth - 1,
                none.clone(),
                members.clone(),
                Vocabulary::CLOSED,
            );
            let slot = arb_type_in(
                world.clone(),
                depth - 1,
                none.clone(),
                members.clone(),
                Vocabulary::ANY,
            );
            let keyworded = arb_shape(
                world.clone(),
                depth.clamp(1, 2),
                members.clone(),
                Vocabulary::ANY,
            );
            (
                prop::collection::vec((0..world.type_names.len(), manifest), 0..2),
                prop::collection::vec((0..world.values.len(), slot), 0..2),
                prop::collection::vec(keyworded, 0..2),
                prop::collection::vec((0..world.keywords.len(), 0..3usize), 0..2),
            )
                .prop_map(move |(manifests, slots, keyworded, operators)| {
                    with_scratch(|scratch| {
                        let mut draft = SchemaDraft::new(scratch);
                        for (name, kt) in manifests {
                            let name = world.type_names[name];
                            let kt = world
                                .declared(kt)
                                .as_type()
                                .expect("a closed draw is a type");
                            if parameters.iter().all(|(held, _)| *held != name) {
                                draft.insert_manifest(name, kt);
                            }
                        }
                        for (name, kt) in slots {
                            draft.insert_value_slot(world.values[name], world.declared(kt));
                        }
                        draft.origin = origin;
                        for (name, parameter) in &parameters {
                            draft.insert_parameter(*name, *parameter);
                        }
                        for shape in keyworded {
                            draft.push_keyworded(world.declared(shape));
                        }
                        let mut claimed: HashMap<KeywordSymbol, ReductionMode> = HashMap::new();
                        for (keyword, mode) in operators {
                            let keyword = world.keywords[keyword];
                            let mode = match mode {
                                0 => ReductionMode::FoldLeft,
                                1 => ReductionMode::FoldRight,
                                _ => ReductionMode::Pairwise {
                                    combiner: world.keywords[0],
                                    direction: FoldDirection::Left,
                                },
                            };
                            // A channel never has two records over one operator, which the
                            // generator has to respect: the invariant is the schema's, not the
                            // relation's.
                            if claimed.insert(keyword, mode).is_none() {
                                draft.push_operator_group(&[keyword], mode);
                            }
                        }
                        world.types.signature(scratch, draft)
                    })
                })
        })
        .boxed()
}

/// Where a recursive member's reference to its successor sits in its relative representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// The sibling itself.
    Bare,
    /// The value slot of a declared signature: `#[(VAL a :<sibling>)]`.
    InSignature,
    /// The same slot of a declared signature over one head parameter `Elt`, which a second slot
    /// reads, applied with `Elt` pinned at `Number`.
    InApplication,
    /// The bound of a declared signature's head parameter `Elt`, which its slot reads:
    /// `SIG FOR ALL #{Elt: <sibling>} = #[(VAL a :Elt)]`. A walk reaches the sibling through the
    /// variable's bound.
    InBound,
    /// A declared signature's slot at a function scheme whose one `FOR ALL` name is bounded by a
    /// signature holding the sibling in its slot:
    /// `#[(VAL a :(FN FOR ALL #{Elt: #[(VAL a :<sibling>)]} :{x :Elt} -> Number))]`. A rebuild
    /// reaches the sibling through the scheme's group bound.
    InSchemeBound,
}

impl Placement {
    /// Every placement.
    pub const ALL: [Placement; 5] = [
        Placement::Bare,
        Placement::InSignature,
        Placement::InApplication,
        Placement::InBound,
        Placement::InSchemeBound,
    ];
}

/// Any [`Placement`].
pub fn arb_placement() -> impl Strategy<Value = Placement> {
    prop::sample::select(&Placement::ALL[..])
}

/// `sibling` held at `placement` — the relative type a member names its successor by. A signature
/// over a sibling is what a `SIG` a member names and that names the group back elaborates to.
pub fn placed<'ty>(
    types: &TypeChain<'ty, impl Habitat<'ty>>,
    scratch: BumpAllocator<'_>,
    world: &World,
    sibling: KType,
    placement: Placement,
) -> KType {
    let declared = |slot: Parametric, parameter: Option<(TypeSymbol, Parametric)>| {
        let mut draft = SchemaDraft::new(scratch);
        draft.origin = SigOrigin::Declared;
        draft.insert_value_slot(world.values[0], slot);
        if let Some((name, parameter)) = parameter {
            draft.insert_parameter(name, parameter);
            draft.insert_value_slot(world.values[1], parameter);
        }
        types.signature(scratch, draft)
    };
    match placement {
        Placement::Bare => sibling,
        Placement::InSignature => declared(sibling.into(), None),
        Placement::InApplication => {
            let name = world.type_names[0];
            let parameter = types.head_parameter(name, KType::NUMBER);
            let signature = declared(sibling.into(), Some((name, parameter)));
            types.signature_apply(
                scratch,
                signature,
                &[(BinderSymbol::Type(name), KType::NUMBER)],
            )
        }
        Placement::InBound => {
            let name = world.type_names[0];
            let parameter = types.head_parameter(name, sibling);
            declared(parameter, Some((name, parameter)))
        }
        Placement::InSchemeBound => {
            let bound = declared(sibling.into(), None);
            let elt = types.quantified(0, bound);
            let scheme = types
                .function_scheme(
                    scratch,
                    &[world.type_names[0]],
                    &[bound],
                    &[],
                    &[(world.binders[0], elt)],
                    KType::NUMBER.into(),
                )
                .expect("a group the door admits");
            let mut draft = SchemaDraft::new(scratch);
            draft.origin = SigOrigin::Declared;
            draft.insert_value_slot(world.values[0], scheme.handle);
            types.signature(scratch, draft)
        }
    }
}

/// One member of a freshly sealed recursive group, whose relative schemas may hold unions over
/// sibling references, bare or inside a signature — the shapes the seal's canonicalization claim is
/// about. The window is hosted in the value's own scratch region, which it does not outlive.
pub fn arb_sealed_member(world: World, depth: u32) -> BoxedStrategy<KType> {
    let repr = arb_concrete(world.clone(), depth.saturating_sub(1));
    (
        1..4usize,
        prop::collection::vec((repr, prop::option::of(arb_placement())), 1..4),
    )
        .prop_map(move |(count, reprs)| {
            let count = count.min(reprs.len()).max(1);
            let names: Vec<TypeSymbol> = world.type_names[..count.min(3)].to_vec();
            let announced: Vec<(TypeSymbol, KKind)> =
                names.iter().map(|name| (*name, KKind::NewType)).collect();
            with_scratch(|scratch| {
                let window = RecursiveGroupWindow::new(scratch, &announced);
                for index in 0..names.len() {
                    let (repr, placement) = reprs[index];
                    let body = match placement {
                        Some(placement) => {
                            let sibling = window.sibling(
                                names[(index + 1) % names.len()],
                                KKind::NewType,
                                &world.types,
                            );
                            let held = placed(&world.types, scratch, &world, sibling, placement);
                            world.types.union_of(scratch, &[repr, held])
                        }
                        None => repr,
                    };
                    window.fill_member(index, RelativeSchema::NewType(body), &world.types, scratch);
                }
                window
                    .sealed()
                    .and_then(|sealed| sealed.member(0))
                    .expect("the window seals on its last fill")
            })
        })
        .boxed()
}

/// A freshly sealed one-parameter family, whose representation is a generated type unioned with
/// its parameter's quantifier, so the parameter occurs. The quantifier sits at a covariant
/// position only, as a declared family's must.
fn arb_family(world: World, depth: u32) -> BoxedStrategy<KType> {
    arb_raw(world.clone(), depth.saturating_sub(1))
        .prop_map(move |repr| {
            let (parameter, name) = (world.type_names[0], world.type_names[2]);
            with_scratch(|scratch| {
                let quantifier = world.types.quantified(0, KType::ANY).raw();
                let body = world.types.union_of(scratch, &[repr, quantifier]);
                let body = world
                    .declared(body)
                    .as_type()
                    .expect("a union with a quantifier binds no group");
                let window = RecursiveGroupWindow::new(scratch, &[(name, KKind::TypeConstructor)]);
                let schema =
                    RelativeSchema::constructor(scratch, scratch, Some(body), &[parameter]);
                window
                    .fill_member(0, schema, &world.types, scratch)
                    .and_then(|sealed| sealed.member(0))
                    .expect("a singleton window seals on its fill")
            })
        })
        .boxed()
}

/// A generated expression shape, for the laws whose subject is a shape and which a draw from the
/// whole vocabulary would leave mostly vacuous.
pub fn arb_shape_type(world: World, depth: u32) -> BoxedStrategy<DeclaredType<Parametric>> {
    arb_shape(world.clone(), depth, Rc::new(Vec::new()), Vocabulary::ANY)
        .prop_map(move |raw| world.declared(raw))
        .boxed()
}

/// Two shapes over one bucket key — what every law that ranks or admits one shape against another
/// needs, and which two independent draws share only by accident.
pub fn arb_shape_pair(
    world: World,
    depth: u32,
    vocabulary: Vocabulary,
) -> BoxedStrategy<(DeclaredType<Parametric>, DeclaredType<Parametric>)> {
    let shapes = world.clone();
    arb_key(world.clone(), 1..5)
        .prop_flat_map(move |key| {
            let shape = || {
                let none = Rc::new(Vec::new());
                arb_shape_over(shapes.clone(), key.clone(), depth, none, vocabulary)
            };
            (shape(), shape())
        })
        .prop_map(move |(a, b)| (world.declared(a), world.declared(b)))
        .boxed()
}

/// A candidate shape drawn under `candidate` and arguments it admits: three times in four from
/// [`arb_admitted_pair`], and otherwise a shape over its key binding no group, drawn on its own.
/// Two independent draws admit one another only by accident.
pub fn arb_argument_pair(
    world: World,
    depth: u32,
    candidate: Vocabulary,
) -> BoxedStrategy<(DeclaredType<Parametric>, DeclaredType<Parametric>)> {
    let shapes = world.clone();
    let unrelated = arb_key(world.clone(), 1..5)
        .prop_flat_map(move |key| {
            let none = || Rc::new(Vec::new());
            (
                arb_shape_over(shapes.clone(), key.clone(), depth, none(), candidate),
                arb_shape_over(shapes.clone(), key, depth, none(), Vocabulary::CONCRETE),
            )
        })
        .prop_map({
            let world = world.clone();
            move |(a, b)| (world.declared(a), world.declared(b))
        });
    prop_oneof![
        3 => arb_admitted_pair(world.clone(), depth, candidate),
        1 => admitted_pair_with(world, depth, candidate, true),
        1 => unrelated,
    ]
    .boxed()
}

/// A candidate shape drawn under `candidate` and a shape over its key and ranking, binding no
/// group, whose slots it admits by construction: the candidate's own slots at bindings within its
/// group's bounds — each slot at a binding-pool type or, where `candidate` has variables and the
/// slot's coin says so, at the lexical variable over that type, so one slot sits at the type
/// another holds the variable over — each kept or met with a pool type, though one whose meet is
/// `Never` stays unmet. A slot whose instance holds a binder takes `Never`, which every slot
/// admits. The return is a concrete draw's over the key.
pub fn arb_admitted_pair(
    world: World,
    depth: u32,
    candidate: Vocabulary,
) -> BoxedStrategy<(DeclaredType<Parametric>, DeclaredType<Parametric>)> {
    admitted_pair_with(world, depth, candidate, false)
}

/// [`arb_admitted_pair`], each lexical variable over `Any` where `widened`: above its slot
/// variable's bound, so a solve over it rests on whether the binding fits that bound.
pub fn admitted_pair_with(
    world: World,
    depth: u32,
    candidate: Vocabulary,
    widened: bool,
) -> BoxedStrategy<(DeclaredType<Parametric>, DeclaredType<Parametric>)> {
    let pool = world.argument_pool();
    let (shapes, pools) = (world.clone(), pool.len());
    let bindings = world.clone();
    arb_key(world.clone(), 1..5)
        .prop_flat_map(move |key| {
            let positions = key.len();
            let none = || Rc::new(Vec::new());
            (
                arb_shape_over(shapes.clone(), key.clone(), depth, none(), candidate),
                arb_shape_over(shapes.clone(), key, depth, none(), Vocabulary::CONCRETE),
                // One binding per name: more than any group binds, and zipped with the bounds.
                prop::collection::vec(arb_binding(&bindings), bindings.type_names.len()),
                prop::collection::vec(any::<bool>(), positions),
                prop::collection::vec(prop::option::of(0..pools), positions),
            )
        })
        .prop_map(move |(a, concrete, picks, lexicals, narrowings)| {
            let types = &world.types;
            let (
                TypeNode::ExpressionShape { classes, .. },
                TypeNode::ExpressionShape { elements, ret, .. },
            ) = (
                types.node(types.split(a).1),
                types.node(types.split(concrete).1),
            )
            else {
                unreachable!("a drawn shape is one");
            };
            let b = with_scratch(|scratch| {
                // A piece variable is bound to the piece of its base's binding, where it has one,
                // so a shape holding a piece admits by construction too.
                let bind = |lexical: bool| -> Vec<Handle> {
                    let group = types.split(a).0;
                    let mut bound: Vec<Handle> = (group.bounds.iter().zip(&picks).enumerate())
                        .map(|(index, (bound, pick))| {
                            world.bind_within(scratch, *bound, index, pick, (lexical, widened))
                        })
                        .collect();
                    for variable in 0..bound.len() {
                        if let Some((of, step)) = group.piece_of(variable) {
                            let base = types.enter(bound[of]);
                            let piece = ranking::piece(types, scratch, Group::EMPTY, base, step);
                            if let Some(piece) = piece {
                                bound[variable] = piece.handle();
                            }
                        }
                    }
                    bound
                };
                let (plain, variables) = (bind(false), bind(candidate.variables));
                let mut own = shape_slots(a, types).zip(&narrowings).zip(&lexicals);
                let run: Vec<DispatchTokenElement> = elements
                    .iter()
                    .map(|element| match element {
                        DispatchTokenElement::Slot(_) => {
                            let ((slot, narrowing), lexical) =
                                own.next().expect("one key, one arity");
                            let bindings = if *lexical { &variables } else { &plain };
                            let instance =
                                substitute::substitute_quantified(types, scratch, slot, bindings);
                            DispatchTokenElement::Slot(if holds_binder(types, scratch, instance) {
                                Handle::NEVER
                            } else {
                                narrowing
                                    .map(|index| {
                                        let other = pool[index].raw();
                                        lattice::meet_through_variables(
                                            types, scratch, instance, other,
                                        )
                                    })
                                    .filter(|met| *met != Handle::NEVER)
                                    .unwrap_or(instance)
                            })
                        }
                        keyword => keyword,
                    })
                    .collect();
                types.shape_type(&run, classes.copied_into(scratch), ret)
            });
            (world.declared(a), world.declared(b))
        })
        .boxed()
}

/// A monomorphic shape `b` and a shape `a` below it, over one key and one ranking: each of `b`'s
/// slots kept or widened, since a slot is contravariant, and its return kept or met with a pool
/// type.
pub fn arb_shape_below(
    world: World,
    depth: u32,
) -> BoxedStrategy<(DeclaredType<Parametric>, DeclaredType<Parametric>)> {
    let pool = world.widening_pool();
    let (shapes, pools) = (world.clone(), pool.len());
    arb_key(world.clone(), 1..5)
        .prop_flat_map(move |key| {
            let positions = key.len();
            let none = Rc::new(Vec::new());
            (
                arb_shape_over(shapes.clone(), key, depth, none, Vocabulary::CONCRETE),
                prop::collection::vec(prop::option::of(arb_widening(pools, 1)), positions),
                prop::option::of(0..pools),
            )
        })
        .prop_map(move |(b, widenings, narrowing)| {
            let TypeNode::ExpressionShape {
                elements,
                classes,
                ret,
            } = world.types.node(world.types.split(b).1)
            else {
                unreachable!("a drawn shape is one");
            };
            let a = with_scratch(|scratch| {
                let mut widenings = widenings.iter();
                let run: Vec<DispatchTokenElement> = elements
                    .iter()
                    .map(|element| match element {
                        DispatchTokenElement::Slot(slot) => {
                            DispatchTokenElement::Slot(match widenings.next() {
                                Some(Some(widening)) => {
                                    widen(&world, scratch, &pool, slot, widening)
                                }
                                _ => slot,
                            })
                        }
                        keyword => keyword,
                    })
                    .collect();
                let ret = match narrowing {
                    Some(index) => meet(&world.types, scratch, world.concrete(ret), pool[index]),
                    None => world.concrete(ret),
                };
                world
                    .types
                    .shape_type(&run, classes.copied_into(scratch), ret.raw())
            });
            (world.declared(a), world.declared(b))
        })
        .boxed()
}

/// A generated function type, for the laws whose subject is a function and which a draw from the
/// whole vocabulary would leave mostly vacuous.
pub fn arb_function_type(world: World, depth: u32) -> BoxedStrategy<DeclaredType<Parametric>> {
    arb_function(world.clone(), depth, Rc::new(Vec::new()), Vocabulary::ANY)
        .prop_map(move |raw| world.declared(raw))
        .boxed()
}

/// A function scheme drawn under `scheme` and a function type it may be wanted at, drawn under
/// `wanted`: an unrelated function type, or — three times as often — the scheme's own instance at
/// bindings within its bounds, as it is or widened, under which an instance always lies. An
/// unrelated draw alone almost never meets its scheme.
///
/// `scheme` binds its group at the outermost function, so it is `Always` or `Outer`; the unrelated
/// type binds none. Where `wanted` has variables an own instance binds each variable to a lexical
/// variable over a ground within its bound — above a lower end of one member where that ground
/// spans two — and to the ground otherwise.
pub fn arb_wanted_instance(
    world: World,
    depth: u32,
    scheme: Vocabulary,
    wanted: Vocabulary,
) -> BoxedStrategy<(Scheme, Parametric)> {
    let unrelated = arb_function(
        world.clone(),
        depth,
        Rc::new(Vec::new()),
        Vocabulary {
            groups: Groups::Never,
            ..wanted
        },
    )
    .prop_map({
        let world = world.clone();
        move |raw| {
            world
                .declared(raw)
                .as_type()
                .expect("a function without a group is a type")
        }
    });
    prop_oneof![
        3 => arb_own_instance(world.clone(), depth, scheme, wanted),
        1 => (arb_scheme(world, depth, scheme), unrelated),
    ]
    .boxed()
}

/// [`arb_wanted_instance`]'s own instances alone: a scheme and its instance at bindings within its
/// bounds — half the time widened by a [`Widening`] that keeps it a function type, so the instance
/// lies strictly under the wanted type and the solve has an interval to choose from — so an
/// instance always lies under the wanted type.
pub fn arb_own_instance(
    world: World,
    depth: u32,
    scheme: Vocabulary,
    wanted: Vocabulary,
) -> BoxedStrategy<(Scheme, Parametric)> {
    let pool = world.widening_pool();
    // One binding per name: more than any group binds, and zipped with the bounds.
    let bindings = prop::collection::vec(arb_binding(&world), world.type_names.len());
    let widening = prop::option::of(arb_function_widening(pool.len(), 2));
    (arb_scheme(world.clone(), depth, scheme), bindings, widening)
        .prop_map(move |(scheme, picks, widening)| {
            with_scratch(|scratch| {
                let types = &world.types;
                let bindings: Vec<Handle> = scheme
                    .group(types)
                    .bounds
                    .iter()
                    .zip(&picks)
                    .enumerate()
                    .map(|(index, (bound, pick))| {
                        world.bind_within(scratch, *bound, index, pick, (wanted.variables, false))
                    })
                    .collect();
                let instance = instantiate_quantified(types, scratch, scheme, &bindings).raw();
                let wanted = match &widening {
                    Some(widening) => widen(&world, scratch, &pool, instance, widening),
                    None => instance,
                };
                // A function of full arity has no parameter to gain, so its step of width is a
                // union: an instance is wanted at a function type.
                let wanted = match types.node(wanted) {
                    TypeNode::KFunction { .. } => wanted,
                    _ => instance,
                };
                let wanted = world
                    .declared(wanted)
                    .as_type()
                    .expect("a function binding no group is a type");
                (scheme, wanted)
            })
        })
        .boxed()
}

/// A function scheme drawn under `vocabulary`, which binds its group at the outermost function.
fn arb_scheme(world: World, depth: u32, vocabulary: Vocabulary) -> BoxedStrategy<Scheme> {
    assert!(matches!(vocabulary.groups, Groups::Always | Groups::Outer));
    arb_function(world.clone(), depth, Rc::new(Vec::new()), vocabulary)
        .prop_map(move |raw| {
            world
                .declared(raw)
                .as_scheme()
                .expect("a function with a group is a scheme")
        })
        .boxed()
}

/// A tuple of argument types for a shape of `arity` positions, drawn from the ground alphabet plus a
/// couple of composites — what the admission laws feed a candidate.
pub fn arb_arguments(world: World, arity: usize) -> impl Strategy<Value = Vec<KType>> + use<> {
    let pool = world.argument_pool();
    prop::collection::vec(0..pool.len(), arity)
        .prop_map(move |picks| picks.into_iter().map(|index| pool[index]).collect())
}

/// One step up the order, read down it at a contravariant child ([`Way`]): to the top, beside a
/// pool type, a step of width, or the same step at one child.
#[derive(Clone, Debug)]
pub enum Widening {
    /// `Any` upward, `Never` downward.
    Top,
    /// The union with a pool type upward, the meet with one downward.
    UnionWith(usize),
    /// Upward, a record drops a field, a function gains a parameter, a signature application
    /// drops a pin, a meet of applications keeps one member and an application of a family steps
    /// to the family; downward, a record gains a field and a function drops a parameter. Where the
    /// node has no such step, [`Widening::UnionWith`].
    Width(usize),
    /// The same step at one child, read the other way at a contravariant one: a function's
    /// parameter or a monomorphic shape's slot.
    Inside(usize, Box<Widening>),
}

/// Which way a [`Widening`] is read: up the order, or down it under a contravariant child.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    Up,
    Down,
}

impl Way {
    /// The way a child of `variance` reads a step taken this way.
    fn through(self, variance: Variance) -> Way {
        match (self, variance) {
            (way, Variance::Co) => way,
            (Way::Up, Variance::Contra) => Way::Down,
            (Way::Down, Variance::Contra) => Way::Up,
        }
    }
}

/// A [`Widening`] over a pool of `pool` types, reaching at most `depth` children down. The top is
/// rare: a chain that reaches it early says nothing past it.
fn arb_widening(pool: usize, depth: u32) -> BoxedStrategy<Widening> {
    let leaf = prop_oneof![
        1 => Just(Widening::Top),
        5 => (0..pool).prop_map(Widening::UnionWith),
        2 => (0..pool).prop_map(Widening::Width),
    ];
    if depth == 0 {
        return leaf.boxed();
    }
    let inside = (0..4usize, arb_widening(pool, depth - 1))
        .prop_map(|(index, inner)| Widening::Inside(index, Box::new(inner)));
    prop_oneof![7 => leaf, 6 => inside].boxed()
}

/// A [`Widening`] that keeps a function type one: a step inside it, or one of width.
fn arb_function_widening(pool: usize, depth: u32) -> BoxedStrategy<Widening> {
    prop_oneof![
        3 => (0..4usize, arb_widening(pool, depth))
            .prop_map(|(index, inner)| Widening::Inside(index, Box::new(inner))),
        1 => (0..pool).prop_map(Widening::Width),
    ]
    .boxed()
}

/// `kt` widened by `widening` over `pool`: above `kt` whatever its node.
fn widen(
    world: &World,
    scratch: BumpAllocator<'_>,
    pool: &[KType],
    kt: Handle,
    widening: &Widening,
) -> Handle {
    step(world, scratch, pool, kt, widening, Way::Up)
}

/// `kt` stepped by `widening` the way `way` reads it: above `kt` upward, below it downward.
fn step(
    world: &World,
    scratch: BumpAllocator<'_>,
    pool: &[KType],
    kt: Handle,
    widening: &Widening,
    way: Way,
) -> Handle {
    let types = &world.types;
    let beside = |index: usize| {
        let other = pool[index % pool.len()].raw();
        match way {
            Way::Up => types.union_of(scratch, &[kt, other]),
            Way::Down => lattice::meet_through_variables(types, scratch, kt, other),
        }
    };
    let (index, inner) = match widening {
        Widening::Top => {
            return match way {
                Way::Up => Handle::ANY,
                Way::Down => Handle::NEVER,
            };
        }
        Widening::UnionWith(index) => return beside(*index),
        Widening::Width(index) => {
            return step_width(world, scratch, pool, kt, *index, way)
                .unwrap_or_else(|| beside(*index));
        }
        Widening::Inside(index, inner) => (*index, inner),
    };
    let at = |child: Handle, variance: Variance| {
        step(world, scratch, pool, child, inner, way.through(variance))
    };
    match types.node(kt) {
        TypeNode::List { element } => types.list(at(element, Variance::Co)),
        TypeNode::Dict { key, value } if index % 2 == 0 => types.dict(key, at(value, Variance::Co)),
        TypeNode::Dict { key, value } => types.dict(at(key, Variance::Co), value),
        TypeNode::Record { fields } if !fields.is_empty() => {
            let mut fields = fields.iter().collect::<Vec<_>>();
            let chosen = index % fields.len();
            fields[chosen].1 = at(fields[chosen].1, Variance::Co);
            types.record(scratch, &fields)
        }
        TypeNode::Union { members } => {
            let mut members = members.iter().collect::<Vec<_>>();
            let chosen = index % members.len();
            members[chosen] = at(members[chosen], Variance::Co);
            types.union_of(scratch, &members)
        }
        TypeNode::ConstructorApply {
            constructor,
            arguments,
        } if !arguments.is_empty() => {
            let mut arguments = arguments.iter().collect::<Vec<_>>();
            let chosen = index % arguments.len();
            arguments[chosen].1 = at(arguments[chosen].1, Variance::Co);
            types.constructor_apply(scratch, world.concrete(constructor), &arguments)
        }
        // A parameter is contravariant and the return, the last position, covariant.
        TypeNode::KFunction { params, ret } => {
            let mut params = params.iter().collect::<Vec<_>>();
            let chosen = index % (params.len() + 1);
            if chosen == params.len() {
                return types.function_type(scratch, &params, at(ret, Variance::Co));
            }
            params[chosen].1 = at(params[chosen].1, Variance::Contra);
            types.function_type(scratch, &params, ret)
        }
        // A monomorphic shape's slot is contravariant and its return, the last position, covariant.
        TypeNode::ExpressionShape {
            elements,
            classes,
            ret,
        } => {
            let slots = elements
                .iter()
                .filter(|element| matches!(element, DispatchTokenElement::Slot(_)))
                .count();
            let chosen = index % (slots + 1);
            let ranking = classes.copied_into(scratch);
            if chosen == slots {
                let ret = at(ret, Variance::Co);
                let run: Vec<DispatchTokenElement> = elements.iter().collect();
                return types.shape_type(&run, ranking, ret);
            }
            let mut seen = 0;
            let run: Vec<DispatchTokenElement> = elements
                .iter()
                .map(|element| match element {
                    DispatchTokenElement::Slot(slot) => {
                        let slot = if seen == chosen {
                            at(slot, Variance::Contra)
                        } else {
                            slot
                        };
                        seen += 1;
                        DispatchTokenElement::Slot(slot)
                    }
                    keyword => keyword,
                })
                .collect();
            types.shape_type(&run, ranking, ret)
        }
        _ => beside(index),
    }
}

/// [`Widening::Width`] at `kt`, or `None` where its node has no step of width the way `way` reads
/// it. A name a record or function gains is the first of the binder alphabet, from `index`, it
/// lacks; a function drops a parameter only when it keeps one.
fn step_width(
    world: &World,
    scratch: BumpAllocator<'_>,
    pool: &[KType],
    kt: Handle,
    index: usize,
    way: Way,
) -> Option<Handle> {
    let types = &world.types;
    let other = pool[index % pool.len()].raw();
    let gain = |held: &[(BinderSymbol, Handle)]| -> Option<Vec<(BinderSymbol, Handle)>> {
        let binders = &world.binders;
        let name = (0..binders.len())
            .map(|offset| binders[(index + offset) % binders.len()])
            .find(|name| held.iter().all(|(taken, _)| taken != name))?;
        let mut fields = held.to_vec();
        fields.push((name, other));
        Some(fields)
    };
    let drop = |held: &[(BinderSymbol, Handle)]| -> Vec<(BinderSymbol, Handle)> {
        let mut fields = held.to_vec();
        fields.remove(index % fields.len());
        fields
    };
    Some(match (types.node(kt), way) {
        (TypeNode::Record { fields }, Way::Up) if !fields.is_empty() => {
            types.record(scratch, &drop(&fields.iter().collect::<Vec<_>>()))
        }
        (TypeNode::Record { fields }, Way::Down) => {
            types.record(scratch, &gain(&fields.iter().collect::<Vec<_>>())?)
        }
        (TypeNode::KFunction { params, ret }, Way::Up) => {
            types.function_type(scratch, &gain(&params.iter().collect::<Vec<_>>())?, ret)
        }
        (TypeNode::KFunction { params, ret }, Way::Down) if params.len() >= 2 => {
            types.function_type(scratch, &drop(&params.iter().collect::<Vec<_>>()), ret)
        }
        (TypeNode::SignatureApply { signature, pins }, Way::Up) => {
            types.signature_apply(scratch, signature, &drop(&pins.iter().collect::<Vec<_>>()))
        }
        (TypeNode::SignatureMeet { members }, Way::Up) => {
            members.get(index % members.len()).expect("a member")
        }
        (TypeNode::ConstructorApply { constructor, .. }, Way::Up)
            if matches!(
                types.node(constructor),
                TypeNode::SetMember { .. } | TypeNode::Sibling(_)
            ) =>
        {
            constructor
        }
        _ => return None,
    })
}

/// The key of the carrier [`under_with`] mints: no drawn carrier shares it.
const FRESH_KEY: ContentKey = ContentKey(u128::MAX);

/// A type lying under `b` and holding a fresh carrier, built where one move reaches one: `Any` to
/// the carrier; `Value` to a list of it; a record gains a field at it; a bare family is applied at
/// it; a signature, or an application of one, pins an unpinned head parameter at it; a function's
/// or shape's first parameter or slot not typed `Any` widens to a union with it; and otherwise a
/// list, dict, union, family application, or function or shape return is rebuilt over a child the
/// move reaches, a union's only where no other member absorbs it. `None` where no move does — the
/// porosity law's targeted draw.
pub fn under_with(world: &World, scratch: BumpAllocator<'_>, b: Handle) -> Option<Handle> {
    let types = &world.types;
    let name = world.type_names[0];
    let carrier = || types.carrier(name, KType::ANY, FRESH_KEY).raw();
    let widened = |slot: Handle| types.union_of(scratch, &[slot, carrier()]);
    let pin_one = |signature: Handle, pins: Vec<(BinderSymbol, Handle)>| -> Option<Handle> {
        let TypeNode::Signature { schema, .. } = types.node(signature) else {
            unreachable!("an application applies a signature");
        };
        let open = schema
            .parameters
            .iter()
            .map(|(name, _)| BinderSymbol::Type(*name))
            .find(|name| pins.iter().all(|(pinned, _)| pinned != name))?;
        let mut pins = pins;
        pins.push((open, carrier()));
        Some(types.signature_apply(scratch, world.concrete(signature), &pins))
    };
    Some(match types.node(b) {
        TypeNode::Any => carrier(),
        TypeNode::AnyValue => types.list(carrier()),
        TypeNode::Record { fields } => {
            let mut fields = fields.iter().collect::<Vec<_>>();
            let gained = world
                .binders
                .iter()
                .copied()
                .find(|name| fields.iter().all(|(taken, _)| taken != name))?;
            fields.push((gained, carrier()));
            types.record(scratch, &fields)
        }
        TypeNode::SetMember {
            kind: KKind::TypeConstructor,
            ..
        } => types.constructor_apply(
            scratch,
            world.concrete(b),
            &[(BinderSymbol::Type(name), carrier())],
        ),
        TypeNode::Signature { schema, .. } if schema.origin == SigOrigin::Declared => {
            pin_one(b, Vec::new())?
        }
        TypeNode::SignatureApply { signature, pins } => {
            pin_one(signature.raw(), pins.iter().collect())?
        }
        TypeNode::SignatureMeet { members } => {
            let mut members = members.iter().collect::<Vec<_>>();
            let (chosen, under) = members
                .iter()
                .enumerate()
                .find_map(|(at, member)| Some((at, under_with(world, scratch, *member)?)))?;
            members[chosen] = under;
            types.signature_meet(scratch, &members)
        }
        TypeNode::KFunction { params, ret } => {
            let mut params = params.iter().collect::<Vec<_>>();
            match params.iter().position(|(_, kt)| *kt != Handle::ANY) {
                Some(at) => params[at].1 = widened(params[at].1),
                None => {
                    return Some(types.function_type(
                        scratch,
                        &params,
                        under_with(world, scratch, ret)?,
                    ));
                }
            }
            types.function_type(scratch, &params, ret)
        }
        TypeNode::ExpressionShape {
            elements,
            classes,
            ret,
        } => {
            let ranking = classes.copied_into(scratch);
            let mut widen = elements.iter().any(
                |element| matches!(element, DispatchTokenElement::Slot(slot) if slot != Handle::ANY),
            );
            let ret = if widen {
                ret
            } else {
                under_with(world, scratch, ret)?
            };
            let run: Vec<DispatchTokenElement> = elements
                .iter()
                .map(|element| match element {
                    DispatchTokenElement::Slot(slot) if widen && slot != Handle::ANY => {
                        widen = false;
                        DispatchTokenElement::Slot(widened(slot))
                    }
                    other => other,
                })
                .collect();
            types.shape_type(&run, ranking, ret)
        }
        TypeNode::List { element } => types.list(under_with(world, scratch, element)?),
        TypeNode::Dict { key, value } => match under_with(world, scratch, value) {
            Some(value) => types.dict(key, value),
            None => types.dict(under_with(world, scratch, key)?, value),
        },
        TypeNode::Union { members } => {
            let members = members.iter().collect::<Vec<_>>();
            // A member's move another member absorbs loses its carrier: try the next.
            (0..members.len()).find_map(|at| {
                let mut moved = members.clone();
                moved[at] = under_with(world, scratch, members[at])?;
                let union = types.union_of(scratch, &moved);
                types.contains_carrier(union).then_some(union)
            })?
        }
        TypeNode::ConstructorApply {
            constructor,
            arguments,
        } => {
            let mut arguments = arguments.iter().collect::<Vec<_>>();
            let (chosen, under) = arguments
                .iter()
                .enumerate()
                .find_map(|(at, (_, kt))| Some((at, under_with(world, scratch, *kt)?)))?;
            arguments[chosen].1 = under;
            types.constructor_apply(scratch, world.concrete(constructor), &arguments)
        }
        _ => return None,
    })
}

/// `a ≤ b` by construction: `b` is `a` restated — a union of one member, or its node re-interned —
/// or `a` widened.
pub fn arb_ordered_pair(world: World, depth: u32) -> BoxedStrategy<(KType, KType)> {
    let pool = world.widening_pool();
    (
        arb_concrete(world.clone(), depth),
        prop::option::weighted(0.8, arb_widening(pool.len(), 2)),
        any::<bool>(),
    )
        .prop_map(move |(a, widening, union)| {
            let b = with_scratch(|scratch| match widening {
                Some(widening) => widen(&world, scratch, &pool, a.raw(), &widening),
                None if union => world.types.union_of(scratch, &[a.raw()]),
                None => world
                    .types
                    .intern(scratch, world.types.enter(a.raw()).view())
                    .handle(),
            });
            (a, world.concrete(b))
        })
        .boxed()
}

/// `a ≤ b ≤ c` by construction, each step a widening.
pub fn arb_chain(world: World, depth: u32) -> BoxedStrategy<(KType, KType, KType)> {
    let pool = world.widening_pool();
    (
        arb_concrete(world.clone(), depth),
        arb_widening(pool.len(), 2),
        arb_widening(pool.len(), 2),
    )
        .prop_map(move |(a, first, second)| {
            with_scratch(|scratch| {
                let b = widen(&world, scratch, &pool, a.raw(), &first);
                let c = widen(&world, scratch, &pool, b, &second);
                (a, world.concrete(b), world.concrete(c))
            })
        })
        .boxed()
}

/// A *fits* chain over an order chain `a ≤ b ≤ c`: the order chain itself; one whose bottom is a
/// lexical variable bounded by `a`, which fits `b` through its bound; or one whose middle is a
/// lexical variable between `a` and `b`, which `a` fits through its lower end and which fits `c`
/// through its bound. A type holding an opaque carrier bounds no variable, and a pair converged or
/// resting on `Never` encloses none with a lower end, so such a chain is drawn as the order's.
pub fn arb_fits_chain(
    world: World,
    depth: u32,
) -> BoxedStrategy<(
    DeclaredType<Parametric>,
    DeclaredType<Parametric>,
    DeclaredType<Parametric>,
)> {
    (arb_chain(world.clone(), depth), 0..3u8)
        .prop_map(move |((a, b, c), route)| {
            let types = &world.types;
            let name = world.type_names[0];
            let bounds = |kt: KType| !types.holds_carrier(kt);
            let (a, b) = match route {
                1 if bounds(a) => (types.lexical(0, name, a).raw(), b.raw()),
                2 if a != KType::NEVER && a != b && bounds(a) && bounds(b) => (
                    a.raw(),
                    with_scratch(|scratch| types.lexical_between(scratch, 0, name, a, b)).raw(),
                ),
                _ => (a.raw(), b.raw()),
            };
            (
                world.declared(a),
                world.declared(b),
                world.declared(c.raw()),
            )
        })
        .boxed()
}

/// A *fits* chain of signatures through a bounded head parameter, which [`arb_fits_chain`] never
/// draws: an opaque view's signature, its slot at a carrier recorded under one ground; a signature
/// over a head parameter bounded by that ground, its slot at the parameter; and a signature over a
/// parameter bounded by another ground, its slot at that parameter, or one whose slot is that
/// ground, or one over a parameter bounded by that ground as the slots hold it, its slot the bare
/// parameter. Each slot holds its carrier, parameter or ground at one [`planted`] position — bare,
/// a list's element, a function's parameter or a record's field — so the last kind checks a head's
/// bound at both variances. Not every step fits: a bound decides which modules fit and reveals
/// nothing, so a bounded parameter fits no ground.
pub fn arb_bounded_head_chain(world: World) -> BoxedStrategy<(KType, KType, KType)> {
    let grounds = world.grounds().len();
    let forms = prop::sample::select(&[0u8, 1, 2, 4][..]);
    (0..grounds, 0..grounds, 0..3u8, forms)
        .prop_map(move |(bound, target, last, form)| {
            let types = &world.types;
            let (name, slot) = (world.type_names[0], world.values[0]);
            let (bound, target) = (world.grounds()[bound], world.grounds()[target]);
            let at = |kt: Handle| planted(&world, kt, form);
            with_scratch(|scratch| {
                let signature = |parameter: Option<Parametric>, read: Handle| {
                    let mut draft = SchemaDraft::new(scratch);
                    if let Some(parameter) = parameter {
                        draft.insert_parameter(name, parameter);
                    }
                    draft.origin = SigOrigin::Declared;
                    draft.insert_value_slot(slot, world.declared(read));
                    draft
                };
                let carrier = types.carrier(name, bound, OPAQUE_KEY);
                let mut view = signature(None, at(carrier.raw()));
                view.insert_manifest(name, carrier);
                view.origin = SigOrigin::Module;
                let view = types.signature(scratch, view);
                let over = |bound| {
                    let parameter = types.head_parameter(name, bound);
                    types.signature(scratch, signature(Some(parameter), at(parameter.raw())))
                };
                let last = match last {
                    0 => over(target),
                    1 => types.signature(scratch, signature(None, at(target.raw()))),
                    _ => {
                        let parameter =
                            types.head_parameter(name, world.concrete(at(target.raw())));
                        types.signature(scratch, signature(Some(parameter), parameter.raw()))
                    }
                };
                (view, over(bound), last)
            })
        })
        .boxed()
}

/// A chain `a ≤ b ≤ c` through an instance, which [`arb_any`]'s draws almost never line up: `a` is
/// a binder over one variable at two positions, `b` its instance at the least instance `c`'s two
/// positions give that variable, and `c` puts two ground types at those positions.
///
/// The binder is a function, or a shape with both slots in one class or in written order. A
/// position is the variable itself — two ground types join into it — or `FN :{x :_} -> Null` over
/// it, where they meet; or one of each, where the bare position's ground pours in from below, the
/// wrapped one holds its join with the other ground as a cap, and the instance is the bare one's
/// ground. In written order, `b` and `c` put a rigid variable at both positions instead. An
/// optional filler position holds one generated type in all three. `c` may narrow one position to
/// `Never`, which lies under every parameter type, so every instance still fits it.
pub fn arb_instance_chain(
    world: World,
) -> BoxedStrategy<(
    DeclaredType<Parametric>,
    DeclaredType<Parametric>,
    DeclaredType<Parametric>,
)> {
    let pool = {
        let mut pool = world.grounds();
        pool.push(KType::BOOL);
        pool.push(world.types.list(KType::NUMBER));
        pool.push(world.types.list(KType::STR));
        pool
    };
    let filler = prop::option::of(arb_raw(world.clone(), 1));
    let wrapped = prop::sample::select(vec![
        [false, false],
        [true, true],
        [false, true],
        [true, false],
    ]);
    let narrowed = prop::option::of(0..2usize);
    let order = (any::<bool>(), any::<bool>());
    (
        order,
        0..pool.len(),
        0..pool.len(),
        wrapped,
        filler,
        narrowed,
    )
        .prop_map(
            move |((shape, written), g1, g2, wrapped, filler, narrowed)| {
                let (g1, g2) = (pool[g1], pool[g2]);
                let position = |kt, wrap: bool| if wrap { function_of(&world, kt) } else { kt };
                let variable = world.types.quantified(0, KType::ANY).raw();
                // The two grounds and the least instance the binder has at them.
                let ([g1, g2], instance) = with_scratch(|scratch| match wrapped {
                    [false, false] => ([g1, g2], join(&world.types, scratch, g1, g2)),
                    [true, true] => ([g1, g2], meet(&world.types, scratch, g1, g2)),
                    [false, true] => ([g1, join(&world.types, scratch, g1, g2)], g1),
                    [true, false] => ([join(&world.types, scratch, g1, g2), g2], g2),
                });
                let (mut g1, mut g2, mut instance) = (g1.raw(), g2.raw(), instance.raw());
                // In written order an earlier class fixes the variable to the interval a call's
                // types reach, so the binder's instance is a rigid variable, read as one unknown.
                if shape && written {
                    let rigid = world
                        .types
                        .lexical(0, world.type_names[1], KType::ANY)
                        .raw();
                    (g1, g2, instance) = (rigid, rigid, rigid);
                }
                let build = |quantifiers: &[TypeSymbol], first: Handle, second: Handle| {
                    with_scratch(|scratch| {
                        if shape {
                            let (pure, wrap) = (world.keywords[0], world.keywords[1]);
                            let mut run = vec![
                                DispatchTokenElement::Keyword(pure),
                                DispatchTokenElement::Slot(first),
                                DispatchTokenElement::Keyword(wrap),
                                DispatchTokenElement::Slot(second),
                            ];
                            if let Some(filler) = filler {
                                run.push(DispatchTokenElement::Keyword(pure));
                                run.push(DispatchTokenElement::Slot(filler));
                            }
                            let slots = run.len() / 2;
                            let rank = match written {
                                true => RawRank::Unnumbered,
                                false => RawRank::Numbered(1),
                            };
                            let ranks = vec![rank; slots];
                            let classes = dense_classes(scratch, &ranks);
                            world
                                .types
                                .shape_scheme_raw(
                                    scratch,
                                    quantifiers,
                                    &[KType::ANY][..quantifiers.len()],
                                    &run,
                                    classes,
                                    KType::NULL.raw(),
                                )
                                .0
                        } else {
                            let mut params =
                                vec![(world.binders[1], first), (world.binders[2], second)];
                            if let Some(filler) = filler {
                                params.push((world.binders[0], filler));
                            }
                            world
                                .types
                                .function_scheme_raw(
                                    scratch,
                                    quantifiers,
                                    &[KType::ANY][..quantifiers.len()],
                                    &params,
                                    KType::NULL.raw(),
                                )
                                .0
                        }
                    })
                };
                let a = build(
                    &world.type_names[..1],
                    position(variable, wrapped[0]),
                    position(variable, wrapped[1]),
                );
                let b = build(
                    &[],
                    position(instance, wrapped[0]),
                    position(instance, wrapped[1]),
                );
                let at = |index: usize, kt| match narrowed == Some(index) {
                    true => KType::NEVER.raw(),
                    false => position(kt, wrapped[index]),
                };
                let c = build(&[], at(0, g1), at(1, g2));
                (world.declared(a), world.declared(b), world.declared(c))
            },
        )
        .boxed()
}

/// Make `kt`, built in `world`, resolve in `there` — a fresh chain over the world's frozen root —
/// with every union it holds that `there` lays laid with its members in reverse order. A union's
/// node stores its members in the order of first interning while its digest ignores that order, so
/// interning each union reversed before adopting `kt` gives `there` the same handles over the
/// other order. A union the root holds keeps its order in both. Children come first: a union's
/// descendants follow it in a pre-order visit, so the reversed visit lays them before it.
pub fn adopted_with_unions_reversed<'r>(
    world: &World,
    there: &TypeChain<'r, BumpHalf<'r>>,
    scratch: BumpAllocator<'_>,
    kt: Handle,
) {
    let mut unions: Vec<Handle> = Vec::new();
    visit(&world.types, scratch, kt, &mut |at, node, _| {
        if matches!(node, TypeNode::Union { .. }) {
            unions.push(at);
        }
        Visit::Descend
    });
    for union in unions.into_iter().rev() {
        let TypeNode::Union { members } = world.types.enter(union).view() else {
            unreachable!("a union")
        };
        let mut reversed: Vec<Parametric> = Vec::new();
        for member in members.iter().rev() {
            there.adopt(world.branch(), wrap::<Parametric>(member.handle()));
            reversed.push(wrap(member.handle()));
        }
        let laid = there.union_of(scratch, &reversed);
        debug_assert_eq!(
            laid.raw(),
            union,
            "a union's digest ignores its member order"
        );
    }
    there.adopt(world.branch(), wrap::<Parametric>(kt));
}

/// A *fits* chain `a`, `b`, `c` of written-order expression shapes through a slot of `b` no value
/// inhabits: `meet({x :Ground1}, {x :Ground2})` for two disjoint grounds, which is `{x :Never}`,
/// held bare, as a list's element or as a dict's value. Every other slot of `b` is a ground. Each
/// slot of `a` is `b`'s or `a`'s own variable; each slot of `c` is `b`'s or lies under it — `Never`
/// or `{x :Never, y :Number}` held alike where `b`'s is uninhabited, or a variable of `c`'s own
/// bounded by `b`'s slot, uninhabited or not. Every shape returns `Any`.
pub fn arb_uninhabited_slot_chain(
    world: World,
) -> BoxedStrategy<(
    DeclaredType<Parametric>,
    DeclaredType<Parametric>,
    DeclaredType<Parametric>,
)> {
    const DISJOINT: [(KType, KType); 3] = [
        (KType::NUMBER, KType::STR),
        (KType::NUMBER, KType::BOOL),
        (KType::STR, KType::NULL),
    ];
    let grounds = [KType::NUMBER, KType::STR, KType::BOOL, KType::NULL];
    (
        0..DISJOINT.len(),
        0..3u8,
        prop::collection::vec(0..grounds.len(), 1..3),
        0..3usize,
        prop::collection::vec(any::<bool>(), 3),
        prop::collection::vec(0..4u8, 3),
    )
        .prop_map(move |(pair, placement, others, at, from_a, from_c)| {
            let types = &world.types;
            with_scratch(|scratch| {
                let (x, y) = (world.binders[0], world.binders[1]);
                let (one, two) = DISJOINT[pair];
                let place = |kt: KType| match placement {
                    0 => kt,
                    1 => types.list(kt),
                    _ => types.dict(KType::STR, kt),
                };
                let field = |name, kt: KType| types.record(scratch, &[(name, kt)]);
                let uninhabited = meet(types, scratch, field(x, one), field(x, two));
                let mut slots: Vec<KType> = others.iter().map(|index| grounds[*index]).collect();
                let at = at % (slots.len() + 1);
                slots.insert(at, place(uninhabited));
                let wider = types.quantified(0, KType::ANY);
                let a_slots: Vec<Handle> = (slots.iter().zip(&from_a))
                    .map(|(slot, own)| if *own { slot.raw() } else { wider.raw() })
                    .collect();
                let mut c_bounds = Vec::new();
                let c_slots: Vec<Handle> = (slots.iter().enumerate().zip(&from_c))
                    .map(|((index, slot), pick)| match (index == at, pick) {
                        (_, 0) => slot.raw(),
                        (true, 1) => place(KType::NEVER).raw(),
                        (true, 2) => {
                            place(types.record(scratch, &[(x, KType::NEVER), (y, KType::NUMBER)]))
                                .raw()
                        }
                        (_, _) => {
                            c_bounds.push(*slot);
                            types.quantified(c_bounds.len() - 1, *slot).raw()
                        }
                    })
                    .collect();
                let shape = |slots: &[Handle], group: &[TypeSymbol], bounds: &[KType]| {
                    let mut elements = vec![DispatchTokenElement::Keyword(world.keywords[0])];
                    elements.extend(slots.iter().map(|slot| DispatchTokenElement::Slot(*slot)));
                    let (shape, _) = types.shape_scheme_raw(
                        scratch,
                        group,
                        bounds,
                        &elements,
                        &[],
                        KType::ANY.raw(),
                    );
                    world.declared(shape)
                };
                let slot_handles: Vec<Handle> = slots.iter().map(|slot| slot.raw()).collect();
                let a_group = if a_slots.contains(&wider.raw()) { 1 } else { 0 };
                (
                    shape(
                        &a_slots,
                        &world.type_names[..a_group],
                        &[KType::ANY][..a_group],
                    ),
                    shape(&slot_handles, &[], &[]),
                    shape(&c_slots, &world.type_names[..c_bounds.len()], &c_bounds),
                )
            })
        })
        .boxed()
}

/// A *fits* chain `a`, `b`, `c` of written-order expression shapes whose middle is a scheme: `a`'s
/// slots are grounds, among them `{x :Number}`; each slot of `b` is `a`'s or a variable of `b`'s
/// own bounded by it, so `a` fits `b`; `c` holds `a`'s slots but one, `{x :Number} & {x :Str}`,
/// which is `{x :Never}`. `b` fits `c` only where that slot fits `b`'s, read with its variable free
/// within its bound: where `a`'s slot there is `{x :Number}`. Every shape returns `Any`.
pub fn arb_uninhabited_slot_under_a_scheme(
    world: World,
) -> BoxedStrategy<(
    DeclaredType<Parametric>,
    DeclaredType<Parametric>,
    DeclaredType<Parametric>,
)> {
    (
        prop::collection::vec(0..5usize, 1..4),
        prop::collection::vec(any::<bool>(), 3),
        0..3usize,
    )
        .prop_map(move |(picks, own, at)| {
            let types = &world.types;
            with_scratch(|scratch| {
                let x = world.binders[0];
                let field = |kt: KType| types.record(scratch, &[(x, kt)]);
                let grounds = [
                    KType::NUMBER,
                    KType::STR,
                    KType::BOOL,
                    KType::NULL,
                    field(KType::NUMBER),
                ];
                let slots: Vec<KType> = picks.iter().map(|pick| grounds[*pick]).collect();
                let at = at % slots.len();
                let mut b_bounds = Vec::new();
                let b_slots: Vec<Handle> = (slots.iter().zip(&own))
                    .map(|(slot, own)| {
                        if *own {
                            b_bounds.push(*slot);
                            types.quantified(b_bounds.len() - 1, *slot).raw()
                        } else {
                            slot.raw()
                        }
                    })
                    .collect();
                let uninhabited = meet(types, scratch, field(KType::NUMBER), field(KType::STR));
                let c_slots: Vec<Handle> = (slots.iter().enumerate())
                    .map(|(index, slot)| {
                        if index == at {
                            uninhabited.raw()
                        } else {
                            slot.raw()
                        }
                    })
                    .collect();
                let shape = |slots: &[Handle], group: &[TypeSymbol], bounds: &[KType]| {
                    let mut elements = vec![DispatchTokenElement::Keyword(world.keywords[0])];
                    elements.extend(slots.iter().map(|slot| DispatchTokenElement::Slot(*slot)));
                    let (shape, _) = types.shape_scheme_raw(
                        scratch,
                        group,
                        bounds,
                        &elements,
                        &[],
                        KType::ANY.raw(),
                    );
                    world.declared(shape)
                };
                let a_slots: Vec<Handle> = slots.iter().map(|slot| slot.raw()).collect();
                (
                    shape(&a_slots, &[], &[]),
                    shape(&b_slots, &world.type_names[..b_bounds.len()], &b_bounds),
                    shape(&c_slots, &[], &[]),
                )
            })
        })
        .boxed()
}
