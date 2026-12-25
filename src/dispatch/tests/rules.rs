//! The type rules: the law every native's [rule](super::super::rules) obeys, checked for every
//! builtin over drawn argument intervals and drawn names; and what `FROM`'s and `ATTR`'s
//! rules make the load type and refuse, and the run carry.
//!
//! A lower end the load computes is a type some value carries, or `Never`: never a union and never
//! `Any`. The draws keep to such lower ends. `ATTR`'s need turns on whether its argument's lower
//! end is a record, which is monotone only over them.

use proptest::prelude::*;
use proptest::test_runner::{Config as ProptestConfig, TestCaseError, TestRunner};

use crate::elaborate::judge;
use crate::memory::Bump;
use crate::program::Program;
use crate::scope::BuiltinIndex;
use crate::symbols::BinderSymbol;
use crate::type_lattice::{
    Interval, KType, Parametric, SchemaDraft, TypeNode, display_name, is_subtype_of, shape_return,
    shape_slots,
};
use crate::values::{Types, held_opaque, record_type};

use super::super::builtins::Native;
use super::super::rules::{Given, typed};
use super::ascription::{WHICH, ends};
use super::generate::{Desc, NAMES, RETYPED_ONLY, chain};
use super::run;
use super::statics::{body, loaded};
use crate::values::tests::reading;

/// One slot as drawn: pinned at most its declared type in both intervals, or a chain `J.lower ≤
/// I.lower ≤ I.upper ≤ J.upper`, a lower end the load never computes read as `Never`; and the
/// names it holds. Drawn as modules, each record the chain holds is a module's signature over
/// the record's fields, which orders as the records do only where their fields' names agree.
#[derive(Clone, Debug)]
struct Slot {
    pinned: bool,
    chain: [Desc; 4],
    modules: bool,
    names: Vec<u8>,
}

fn slot() -> impl Strategy<Value = Slot> {
    (
        prop_oneof![2 => Just(false), 1 => Just(true)],
        chain(),
        prop_oneof![3 => Just(false), 1 => Just(true)],
        prop_oneof![
            2 => prop::collection::vec(0..2u8, 1..2),
            1 => prop::collection::vec(0..3u8, 1..4),
        ],
    )
        .prop_map(|(pinned, chain, modules, names)| Slot {
            pinned,
            chain,
            modules,
            names,
        })
}

/// What the test interns into.
struct World<'x, 'graph> {
    program: &'x Program<'graph>,
    types: &'x Types<'x, 'x>,
    scratch: &'x Bump,
}

impl World<'_, '_> {
    fn name(&self, index: u8) -> BinderSymbol {
        BinderSymbol::declared(NAMES[index as usize], self.program.symbols()).expect("a name")
    }

    /// `desc` interned, where the slot it is drawn for declares `declared`.
    fn intern(&self, desc: &Desc, declared: KType) -> KType {
        let intern = |desc| self.intern(desc, declared);
        match desc {
            Desc::Never => KType::NEVER,
            Desc::Number => KType::NUMBER,
            Desc::Str => KType::STR,
            Desc::Null => KType::NULL,
            Desc::Any => KType::ANY,
            Desc::Declared => declared,
            Desc::Variable(_) => unreachable!("the rules law draws no variable"),
            Desc::List(element) => self.types.list(intern(element)),
            Desc::Record(fields) => {
                let mut distinct: Vec<(BinderSymbol, KType)> = Vec::new();
                for (index, field) in fields {
                    let name = self.name(*index);
                    if !distinct.iter().any(|(named, _)| *named == name) {
                        distinct.push((name, intern(field)));
                    }
                }
                record_type(self.types, self.scratch, distinct.into_iter())
            }
            Desc::Union(a, b) => self.types.union_of(self.scratch, &[intern(a), intern(b)]),
            Desc::Dict(_)
            | Desc::Boxed
            | Desc::Wrapped(_)
            | Desc::Optional(_)
            | Desc::Maybe
            | Desc::MaybeSome => {
                unreachable!("{RETYPED_ONLY}")
            }
        }
    }

    /// `desc` interned as [`intern`](Self::intern) does, each record at its top — itself, or a
    /// union's member — a module's signature over the record's fields, or `Never` where the record
    /// is.
    fn module(&self, desc: &Desc, declared: KType) -> KType {
        match desc {
            // A record no value can hold is `Never`, and so is its module.
            Desc::Record(_) if self.intern(desc, declared) == KType::NEVER => KType::NEVER,
            Desc::Record(fields) => {
                let mut draft = SchemaDraft::new(self.scratch);
                // A name drawn twice keeps its first field, as a record's does.
                for (index, field) in fields.iter().rev() {
                    let BinderSymbol::Value(name) = self.name(*index) else {
                        unreachable!("a drawn name is a value name")
                    };
                    draft.insert_value_slot(name, self.intern(field, declared));
                }
                self.types.signature(self.scratch, draft)
            }
            Desc::Union(a, b) => self.types.union_of(
                self.scratch,
                &[self.module(a, declared), self.module(b, declared)],
            ),
            desc => self.intern(desc, declared),
        }
    }

    /// The order over two ends. Every draw is concrete, and a rule over concrete intervals answers
    /// concrete ones.
    fn below(&self, a: Parametric, b: Parametric) -> bool {
        let concrete = |end| {
            self.types
                .concrete(end)
                .expect("a rule over concrete intervals answers concrete ends")
        };
        is_subtype_of(self.types, self.scratch, concrete(a), concrete(b))
    }

    /// Whether `x` lies within `y`: its upper end `Never`, or both ends inside `y`'s, the upper
    /// alone where `y` holds an opaque value ([`held_opaque`]), as the run's check reads it.
    fn within(&self, x: Interval, y: Interval) -> bool {
        let opaque = held_opaque(self.types, self.scratch, y);
        x.upper == KType::NEVER.into()
            || ((opaque || self.below(y.lower, x.lower)) && self.below(x.upper, y.upper))
    }

    /// `lower` where the load can compute it as a lower end — no union and not `Any` — else
    /// `Never`.
    fn carried(&self, lower: KType) -> KType {
        match self.types.node(lower) {
            TypeNode::Union { .. } | TypeNode::Any => KType::NEVER,
            _ => lower,
        }
    }

    fn render(&self, interval: Interval) -> String {
        let (types, symbols) = (self.types, self.program.symbols());
        format!(
            "[{}, {}]",
            display_name(interval.lower, types, symbols),
            display_name(interval.upper, types, symbols)
        )
    }
}

/// One slot's interned intervals `I` within `J`, and what it holds.
struct Drawn<'x> {
    inner: Interval,
    outer: Interval,
    names: &'x [BinderSymbol],
    /// Whether the chain was drawn as modules.
    modules: bool,
}

impl<'x> Drawn<'x> {
    /// What the slot gives a rule at `typed`: the names it holds where `named`, and none where not.
    fn given(&self, typed: Interval, named: bool) -> Given<'x> {
        Given {
            typed,
            names: named.then_some(self.names),
        }
    }
}

#[test]
fn every_rule_obeys_the_law() {
    loaded("LET n = 1", |program| {
        let builtins = program.builtins();
        for index in 0..builtins.len() {
            let value = builtins.get(BuiltinIndex(index as u32));
            let Some(builtin) = value.as_callable().and_then(|member| member.builtin()) else {
                continue;
            };
            let (native, declared) = (Native::of(builtin.id()), builtin.ktype());
            let config = ProptestConfig {
                cases: crate::tests::case_share(1, 2),
                // A chain drawn as modules may not order, and is rejected: the budget grows with
                // the cases, so a deep sweep is not aborted by the share it rejects.
                max_global_rejects: crate::tests::case_share(1, 2),
                ..ProptestConfig::default()
            };
            let bump = Bump::new();
            let slots = prop::collection::vec(
                slot(),
                shape_slots(declared, &reading(program.tiers(), &bump)).count(),
            );
            TestRunner::new(config)
                .run(&slots, |slots| law(program, native, declared, &slots))
                .unwrap_or_else(|failure| panic!("{native:?}: {failure}"));
        }
    });
}

/// The law over the builtin `native` of the shape `declared`, its slots drawn as `slots`.
fn law(
    program: &Program<'_>,
    native: Native,
    declared: KType,
    slots: &[Slot],
) -> Result<(), TestCaseError> {
    let (scratch, tier) = (Bump::new(), Bump::new());
    let types = reading(program.tiers(), &tier);
    let world = World {
        program,
        types: &types,
        scratch: &scratch,
    };
    let declared_slots: Vec<KType> = shape_slots(declared, world.types).collect();
    let drawn = draw(&world, slots, &declared_slots);
    // Signatures are ordered by their pins, never by their members, so a chain drawn as modules
    // may not order as its records do: the law holds over draws with `I` within `J`. Every other
    // chain orders by construction.
    for slot in &drawn {
        let within = world.within(slot.inner, slot.outer);
        match slot.modules {
            true => prop_assume!(within),
            false => prop_assert!(within, "a drawn chain orders: I lies within J"),
        }
    }
    let over = |pick: &dyn Fn(usize, &Drawn<'_>) -> Interval, named| {
        let given: Vec<Given<'_>> = (drawn.iter().enumerate())
            .map(|(index, slot)| slot.given(pick(index, slot), named))
            .collect();
        let typed = typed(
            &judge::NoMarks,
            native,
            declared,
            &given,
            world.types,
            &scratch,
        );
        // A read of a member a module's type may lack is refused beside the rule, by the walk.
        let lacks = matches!(native, Native::ModuleMember)
            && matches!(given[1].names, Some([name]) if judge::may_lack(
                &judge::NoMarks, world.types, &scratch, given[0].typed, *name));
        // A call a need drops is refused, so it has no static type to hold anything within.
        (typed.dropped.is_none() && !lacks).then_some(typed.read)
    };

    // What the load admits over `J` it admits over every `I` within, at a type within.
    let lies_within = |inner: Option<Interval>, outer: Option<Interval>, what: &str| {
        let Some(outer) = outer else {
            return Ok(());
        };
        let inner = inner.ok_or_else(|| TestCaseError::fail(format!("only {what} is admitted")))?;
        prop_assert!(
            world.within(inner, outer),
            "{} lies outside {} over {what}",
            world.render(inner),
            world.render(outer)
        );
        Ok(())
    };
    for named in [true, false] {
        let inner = over(&|_, slot| slot.inner, named);
        // An argument the load knows nothing of is its binding's to judge.
        let unknown = (drawn.iter()).any(|slot| slot.outer.upper == KType::ANY.into());
        if inner.is_some() || !unknown {
            lies_within(inner, over(&|_, slot| slot.outer, named), "J")?;
        }
    }
    // Names a slot holds may need a field no record there has, which drops the call.
    if let inner @ Some(_) = over(&|_, slot| slot.inner, true) {
        lies_within(inner, over(&|_, slot| slot.inner, false), "no names")?;
    }

    let ret = shape_return(declared, world.types).expect("a builtin is a shape");
    if let Some(returns) = over(&|index, _| Interval::within(declared_slots[index]), true) {
        prop_assert!(
            world.below(returns.upper, ret.into()),
            "{} over its declared slots lies above its declared {}",
            world.render(returns),
            display_name(ret, world.types, program.symbols())
        );
    }
    Ok(())
}

/// Each slot's intervals `I` within `J` and what it holds, interned where the slots declare
/// `declared`.
fn draw<'x>(world: &World<'x, '_>, slots: &[Slot], declared: &[KType]) -> Vec<Drawn<'x>> {
    let mut drawn = Vec::new();
    for (slot, declared) in slots.iter().zip(declared) {
        let names = &*world
            .scratch
            .alloc_slice_fill_iter(slot.names.iter().map(|index| world.name(*index)));
        let (inner, outer) = if slot.pinned {
            (Interval::within(*declared), Interval::within(*declared))
        } else {
            let [lowest, lower, upper, uppest] =
                (slot.chain.each_ref()).map(|each| match slot.modules {
                    true => world.module(each, *declared),
                    false => world.intern(each, *declared),
                });
            // Read as `Never`, `I`'s lower end takes `J`'s along, which must lie under it.
            let (lowest, lower) = match world.carried(lower) {
                lower if lower == KType::NEVER => (KType::NEVER, KType::NEVER),
                lower => (world.carried(lowest), lower),
            };
            (
                Interval { lower, upper }.into(),
                Interval {
                    lower: lowest,
                    upper: uppest,
                }
                .into(),
            )
        };
        drawn.push(Drawn {
            inner,
            outer,
            names,
            modules: !slot.pinned && slot.modules,
        });
    }
    drawn
}

/// A record exactly `{x :(Number | Str), y :Str}` whose `x` carries a number.
const RETYPED: &str = "LET r = ({x = 1, y = \"a\"} :! :{x :(Number | Str), y :Str})\n";

/// The `KIND` overloads a projection of `RETYPED` dispatches through.
const KIND: &str = "EXPR #(KIND p :{x :Number}) -> Str = #(\"number\")\n\
                    EXPR #(KIND p :{x :(Number | Str)}) -> Str = #(\"number or str\")\n";

#[test]
fn a_projection_carries_its_record_s_carried_type() {
    let source = format!("{RETYPED}{KIND}LET p = (#[x] FROM r)\n");
    loaded(&source, |program| {
        let exact = ":{x :(Number | Str)}".to_string();
        assert_eq!(ends(program, program.shape(), "p"), (exact.clone(), exact));
    });
    assert_eq!(
        run(&format!("{source}PRINT (KIND p)")),
        "number or str",
        "the built record is retyped, though its `x` carries a number"
    );
}

#[test]
fn a_projection_over_names_the_load_cannot_read_is_retyped_at_run() {
    let source = format!("{RETYPED}LET names = #[x]\nLET p = (names FROM r)\n");
    loaded(&source, |program| {
        assert_eq!(
            ends(program, program.shape(), "p"),
            ("Never".to_string(), ":{}".to_string())
        );
    });
    // The static type names no field, so the run's is read through a `MATCH`.
    let kind = "#{:(:{x :Number}): \"number\", :(:{x :(Number | Str)}): \"number or str\", _: \"neither\"}";
    assert_eq!(
        run(&format!("{source}PRINT (MATCH p WITH {kind})")),
        "number or str"
    );
}

#[test]
fn a_projection_naming_a_field_no_record_holds_refuses_the_load() {
    assert_eq!(
        run("EXPR #(GET r :{a :Number}) -> Number = #(#[b] FROM r)"),
        "load: <test>:1:41: :{a :Number} has no field b"
    );
}

#[test]
fn a_field_of_an_exact_record_is_its_type_there() {
    let source = format!("{WHICH}LET r = ({{a = [1]}} :! :{{a :(LIST OF Any)}})\nLET v = r.a\n");
    loaded(&source, |program| {
        let exact = ":(LIST OF Any)".to_string();
        assert_eq!(ends(program, program.shape(), "v"), (exact.clone(), exact));
    });
    assert_eq!(
        run(&format!(
            "{source}EXPR FOR ALL #[Elt] #(HIDE x :Elt) -> Elt = #(x)\n\
             PRINT (WHICH r.a)\n\
             PRINT (WHICH (ATTR (HIDE r) a))"
        )),
        "any\nany",
        "the field's value is retyped, whether or not the load knows the record"
    );
}

#[test]
fn a_union_field_is_at_most_its_type() {
    let source = "LET r = ({a = 1} :! :{a :(Number | Str)})\n\
                  LET v = r.a\n\
                  LET read = FN EXPR #(READ s :(:{x :Number} | :{x :Str})) -> :(Number | Str) = #(\n  \
                  LET x = s.x\n  \
                  x\n\
                  )\n";
    loaded(source, |program| {
        let at_most = ("Never".to_string(), ":(Number | Str)".to_string());
        assert_eq!(
            ends(program, program.shape(), "v"),
            at_most,
            "a union keeps its variant"
        );
        let read = body(program, program.shape(), "read");
        assert_eq!(
            ends(program, read, "x"),
            at_most,
            "read over each record's field"
        );
    });
}

#[test]
fn a_field_no_record_holds_refuses_the_load() {
    assert_eq!(
        run("EXPR #(GET r :{a :Number}) -> Number = #(r.b)"),
        "load: <test>:1:41: :{a :Number} has no field b"
    );
}

/// A field read through a tagged value is typed as over the record its layers peel to, as the run
/// reads it: a newtype's, a newtype's over another, a variant's payload and a family variant's
/// with its arguments substituted.
#[test]
fn a_field_read_through_a_newtype_is_typed_as_over_its_record() {
    let exact = |ty: &str| (ty.to_string(), ty.to_string());
    let source = "NEWTYPE Pt = :{x :Number, y :(Number | Str)}\n\
                  NEWTYPE Boxed = Pt\n\
                  UNION Sh = #{Circle: :{r :Number}, Dot: Null}\n\
                  UNION (Elem -> Cell) = #{Full: :{v :Elem}, Empty: Null}\n\
                  LET p = (Pt {x = 1, y = 2})\n\
                  LET b = (Boxed p)\n\
                  LET c = (Sh.Circle {r = 2})\n\
                  LET f = (Cell.Full {v = 1})\n\
                  LET px = p.x\n\
                  LET py = p.y\n\
                  LET bx = b.x\n\
                  LET cr = c.r\n\
                  LET fv = f.v\n";
    loaded(source, |program| {
        let shape = program.shape();
        assert_eq!(ends(program, shape, "px"), exact("Number"));
        assert_eq!(
            ends(program, shape, "py"),
            ("Never".to_string(), ":(Number | Str)".to_string()),
            "a union field keeps its variant, as over a record"
        );
        assert_eq!(ends(program, shape, "bx"), exact("Number"), "two layers");
        assert_eq!(ends(program, shape, "cr"), exact("Number"), "a variant");
        assert_eq!(ends(program, shape, "fv"), exact("Number"), "a family");
    });
}

#[test]
fn a_field_no_newtype_s_record_holds_refuses_the_load() {
    assert_eq!(
        run("NEWTYPE Point = :{x :Number, y :Number}\n\
             NEWTYPE Boxed = Point\n\
             LET b = (Boxed (Point {x = 1, y = 2}))\n\
             PRINT \"start\"\n\
             PRINT b.z"),
        "load: <test>:5:7: Boxed has no field z"
    );
    assert_eq!(
        run("UNION Sh = #{Circle: :{r :Number}, Dot: Null}\n\
             LET c = (Sh.Circle {r = 2})\n\
             PRINT \"start\"\n\
             PRINT c.q"),
        "load: <test>:4:7: Circle has no field q"
    );
}

/// A `FOR ALL` name bounded by a newtype reads the fields of the newtype's record: every binding
/// carries the newtype.
#[test]
fn a_field_read_through_a_newtype_bound_is_licensed() {
    assert_eq!(
        run("NEWTYPE Box = :{c :Number}\n\
             EXPR FOR ALL #{Elt: Box} #(GET x :Elt) -> Number = #(x.c)\n\
             PRINT (GET (Box {c = 1}))"),
        "1"
    );
}
