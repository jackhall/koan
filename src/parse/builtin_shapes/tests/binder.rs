//! What a parsed statement caches off the form table: the entry it matched, the binder plan its
//! extractors filled, the declared-name position and the lazy stamp.

use proptest::prelude::*;

use crate::memory::{ProgramBrand, program_storage};
use crate::parse::builtin_shapes::binder::{
    BinderFacts, SlotLabel, identifier_part_binder_name, needed_key, needing, quantifier_entries,
    slot_label, type_decl_binder_name,
};
use crate::parse::builtin_shapes::{
    BUILTIN_SHAPES, BuiltinShape, BuiltinShapeId, ShapeElement, builtin_shape_for, render_key,
};
use crate::parse::{ExpressionPart, KExpression, KeyElement, parse};
use crate::source::Spanned;
use crate::symbols::{BinderSymbol, Symbol, SymbolInterner};

/// Every form the table gives binder facts, with those facts beside it.
fn binder_forms() -> impl Iterator<Item = (&'static BuiltinShape, BinderFacts)> {
    BUILTIN_SHAPES
        .iter()
        .filter_map(|form| form.binder.map(|binder| (form, binder)))
}

/// Every form that installs anything declares at least one channel, and a `names` entry carries the
/// bind kind the placeholder is tagged with. Pins that the binder facts' two channels are the only
/// routes into an install.
///
/// The silent entries are the SIG **declaration** forms — `VAL` and the three bodyless operator
/// heads, each recording into the decl scope's own collectors rather than into a binding map — plus
/// the two lambdas and both `EVAL`s, which have neither a name nor a head to key a bucket on and are
/// listed only for their type slot. Anything else appearing here means a binder builtin lost its
/// extractor.
#[test]
fn binder_channels_cover_every_installing_form() {
    let silent: Vec<Vec<String>> = binder_forms()
        .filter(|(_, binder)| binder.installs_nothing())
        .map(|(form, _)| render_key(form.elements))
        .collect();
    assert_eq!(
        silent,
        vec![
            vec!["VAL", "_", "_"],
            vec!["FN", "_", "->", "_", "=", "_"],
            vec!["FN", "FOR", "ALL", "_", "_", "->", "_", "=", "_"],
            vec!["OP", "_", "OVER", "_"],
            vec!["OP", "_", "OVER", "_", "->", "_"],
            vec!["UNARY", "OP", "_", "OVER", "_", "->", "_"],
            vec!["EVAL", "_", "->", "_"],
            vec!["EVAL", "_", "->", "_", "EXCEPT", "_"],
        ],
    );
}

// ---------- the parse-time plan ----------

/// What a declaration's own spine installs, as the surface promises it.
#[derive(Clone, Copy, Debug)]
enum Expectation {
    /// The spine declares nothing at all, so it caches no plan.
    NoPlan,
    /// The spine registers bucket keys and declares no name of its own.
    BucketsOnly,
    /// The spine declares the statement's fresh name plus exactly this many bucket keys.
    Named(usize),
}

/// Declaration surfaces spelled the way a program spells them, so the bucket channel a bare form
/// key cannot exercise is exercised here. `{n}` is the declared name, `{p}` a parameter name and
/// `{o}` an operator glyph, each filled fresh per case.
const DECLARATIONS: &[(&str, Expectation)] = &[
    ("LET {n} = 1", Expectation::Named(0)),
    // A statement's plan is its own spine: what a slot's child would install is not part of it, so
    // the namespace a block introduces is legible from its statement keys alone.
    ("LET {n} = (LET {p} = 3)", Expectation::Named(0)),
    (
        "LET {n} = (EXPR #(KAPOW {p} :Number) -> Number = #({p}))",
        Expectation::Named(0),
    ),
    // Each combined form fills both channels: the LET value name and the bucket key(s) the
    // declaration's body registers. `LET … = UNARY OP …` is the two-bucket maximum.
    (
        "LET {n} = FN EXPR #(KAPOW {p} :Number) -> Number = #({p})",
        Expectation::Named(1),
    ),
    (
        "LET {n} = OP #({o}) OVER Number = #(left + right)",
        Expectation::Named(1),
    ),
    (
        "LET {n} = OP #({o}) OVER Number -> Bool = #(left < right)",
        Expectation::Named(1),
    ),
    (
        "LET {n} = UNARY OP #({o}) OVER Number -> :(LIST OF Number) = (operands)",
        Expectation::Named(2),
    ),
    (
        "EXPR #(KAPOW {p} :Number) -> Number = #({p})",
        Expectation::BucketsOnly,
    ),
    (
        "OP #({o}) OVER Number = #(left + right)",
        Expectation::BucketsOnly,
    ),
    (
        "UNARY OP #({o}) OVER Number -> Number = #(0 - operands)",
        Expectation::BucketsOnly,
    ),
    // A `VAL` declaration records into the decl scope's collector, and the anonymous `FN :{…}`
    // signature names no bucket, so neither caches a plan.
    ("VAL {n} :Number", Expectation::NoPlan),
    ("FN :{{p} :Number} -> Number = #({p})", Expectation::NoPlan),
];

/// The operator glyphs a generated declaration draws from — each keyword-class and unclaimed by the
/// seeded root, so a case registers rather than shadowing.
const GLYPHS: &[&str] = &["⊕", "⊗", "≺", "⊸", "⊛"];

/// The lone top-level statement `source` parses to, with its cache filled.
/// A keyword part for a hand-built AST, classified and minted with nothing recorded.
fn kw_part<'a>(text: &str) -> ExpressionPart<'a> {
    ExpressionPart::Keyword(
        crate::symbols::KeywordSymbol::of(text).expect("a test fixture keyword is keyword-class"),
    )
}

/// [`kw_part`]'s value-channel twin: an identifier part for a hand-built AST.
fn identifier_part<'a>(text: &str) -> ExpressionPart<'a> {
    ExpressionPart::Identifier(
        crate::symbols::ValueSymbol::classify(text)
            .expect("a test fixture identifier is a value token"),
    )
}

fn parse_one<'a>(brand: ProgramBrand<'a>, source: &str) -> KExpression<'a> {
    parse(brand, &SymbolInterner::new(), source)
        .expect("the rendered form parses")
        .into_iter()
        .next()
        .expect("one statement")
}

/// A form key spelled out: keywords verbatim, each slot filled with `filler`.
fn render_form(form: &BuiltinShape, fillers: &[String]) -> String {
    let mut slot = 0;
    let mut out = Vec::new();
    for element in form.elements {
        match element {
            ShapeElement::Keyword(name) => out.push(name.text().to_string()),
            ShapeElement::Slot { .. } => {
                out.push(fillers[slot % fillers.len()].clone());
                slot += 1;
            }
        }
    }
    out.join(" ")
}

/// The bare name token at `index`, if the position holds one.
fn name_token_at(statement: &KExpression<'_>, index: usize) -> Option<Symbol> {
    match statement.parts.get(index)?.value {
        ExpressionPart::Identifier(name) => Some(name.symbol()),
        ExpressionPart::Type(name) => Some(name.symbol()),
        _ => None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: crate::tests::case_share(1, 4),
        ..ProptestConfig::default()
    })]

    /// A parsed builtin form caches the table entry its key matches, and every fact the node
    /// answers off that entry is the entry's: the declared-name position is the form's
    /// `name_slot`, and where the extractors did find a name the token at that position **is**
    /// that name. A written single-`Expression` paren wrapper is not itself a binder — the
    /// submission path reads through it to the child.
    ///
    /// A key the table does not spell caches nothing at all: no entry, no plan and no name
    /// position.
    #[test]
    fn a_parsed_form_caches_its_entry_and_a_user_key_caches_nothing(
        value_fillers in prop::collection::vec("[a-z]{2,4}", 1..4),
        type_fillers in prop::collection::vec("[A-Z][a-z]{1,3}", 1..4),
        stranger in prop::collection::vec("[a-z]{2,4}", 1..4),
        stranger_keyword in "[A-Z]{5,7}",
    ) {
        let program = program_storage();
        let brand = program.brand();

        for (form, fillers) in BUILTIN_SHAPES
            .iter()
            .flat_map(|form| [(form, &value_fillers), (form, &type_fillers)])
        {
            let source = render_form(form, fillers);
            let statement = parse_one(brand, &source);
            let cached = statement
                .cache()
                .builtin_shape()
                .unwrap_or_else(|| panic!("{source}: a spelled form key matches its entry"));
            prop_assert!(
                std::ptr::eq(cached, form),
                "{} parses to the entry {:?}",
                source,
                render_key(cached.elements),
            );

            prop_assert_eq!(
                statement.binder_name_slot(),
                form.binder.and_then(|binder| binder.name_slot),
            );
            if let Some(name) = statement.binder_plan().and_then(|plan| plan.name) {
                let at = statement
                    .binder_name_slot()
                    .expect("a plan carrying a name comes from a form with a name slot");
                prop_assert_eq!(name_token_at(&statement, at), Some(name.symbol()), "{}", source);
            }

            // The redundant wrapper carries the child's plan through, with no aggregation.
            let wrapped = KExpression::build(
                brand.writer(),
                &[Spanned::bare(ExpressionPart::Expression(
                    brand.nested_node(statement.parts, statement.source),
                ))],
                statement.source,
            );
            prop_assert!(wrapped.binder_plan().is_none());
            let ExpressionPart::Expression(child) = wrapped.parts[0].value else {
                panic!("built a single-Expression wrapper");
            };
            prop_assert_eq!(
                child.binder_plan().and_then(|plan| plan.name),
                statement.binder_plan().and_then(|plan| plan.name),
            );
        }

        // A run the table does not spell: a long fresh keyword followed by fresh identifiers.
        let mut run = vec![kw_part(&stranger_keyword)];
        run.extend(
            stranger
                .iter()
                .map(|name| identifier_part(name)),
        );
        let user = KExpression::build_from_iter(
            brand.writer(),
            run.into_iter().map(Spanned::bare),
            crate::tests::source(),
        );
        prop_assume!(builtin_shape_for(user.stored_key().iter().copied()).is_none());
        prop_assert!(user.cache().builtin_shape().is_none());
        prop_assert!(user.binder_plan().is_none());
        prop_assert!(user.binder_name_slot().is_none());
    }

    /// A declaration's parse-time plan is its own spine and nothing else: the name channel carries
    /// what the statement itself declares, the bucket channel the keys its declaration body
    /// registers, and a form that installs through neither caches no plan at all.
    #[test]
    fn a_declarations_plan_is_its_own_spine(
        name in "[a-z]{2,4}",
        parameter in "[a-z]{2,4}",
        glyph in 0..GLYPHS.len(),
    ) {
        let program = program_storage();
        let brand = program.brand();

        for &(template, expectation) in DECLARATIONS {
        let source = template
            .replace("{n}", &name)
            .replace("{p}", &parameter)
            .replace("{o}", GLYPHS[glyph]);

        let statement = parse_one(brand, &source);
        let plan = statement.binder_plan();

        match expectation {
            Expectation::NoPlan => prop_assert!(plan.is_none(), "{}", source),
            Expectation::BucketsOnly => {
                let plan = plan.unwrap_or_else(|| panic!("{source}: a declaration is a binder"));
                prop_assert!(plan.name.is_none(), "{}", source);
                prop_assert!(plan.buckets.is_some_and(|keys| keys.count() > 0), "{}", source);
                prop_assert_eq!(statement.binder_name_slot(), None, "{}", source);
            }
            Expectation::Named(buckets) => {
                let plan = plan.unwrap_or_else(|| panic!("{source}: a declaration is a binder"));
                prop_assert_eq!(
                    plan.name.map(|declared| declared.symbol()),
                    Some(Symbol::of(&name)),
                    "{}",
                    source,
                );
                prop_assert_eq!(plan.buckets.map_or(0, |keys| keys.count()), buckets, "{}", source);
            }
        }
        }
    }
}

/// The declared names of a `FOR ALL` group, each with whether it writes a bound.
fn entries(group: &ExpressionPart<'_>) -> Vec<(Symbol, bool)> {
    quantifier_entries(group)
        .map(|entry| {
            let name = entry.name.expect("a well-formed entry");
            (name.symbol(), entry.bound.is_some())
        })
        .collect()
}

/// A bounded `TYPE` declarator names what its declarator names, and a `FOR ALL` group is a list of
/// name quotes or a dict of name quotes to bound quotes, in a value or a type expression alike.
#[test]
fn a_bound_is_read_off_its_declarator() {
    let program = program_storage();
    let brand = program.brand();
    let declared =
        |source: &str| type_decl_binder_name(&parse_one(brand, source)).map(|name| name.symbol());
    assert_eq!(declared("TYPE (Elt UNDER Value)"), Some(Symbol::of("Elt")));
    assert_eq!(
        declared("TYPE ((Elem -> Wrap) UNDER Value)"),
        Some(Symbol::of("Wrap"))
    );
    assert_eq!(declared("TYPE (Elem -> Wrap)"), Some(Symbol::of("Wrap")));
    // A head is parameters, `->`, then the name: no other connector, and none missing.
    assert_eq!(declared("TYPE (Elem AS Wrap)"), None);
    assert_eq!(declared("TYPE (Elem Wrap)"), None);

    let group = |source: &str| entries(&parse_one(brand, source).parts[3].value);
    let (elt, key) = (Symbol::of("Elt"), Symbol::of("Key"));
    assert_eq!(
        group("FN FOR ALL #{Elt: Value, Key: Any} :{a :Elt b :Key} -> Elt = #(a)"),
        vec![(elt, true), (key, true)]
    );
    assert_eq!(
        group("FN FOR ALL #[Elt Key] :{a :Elt b :Key} -> Elt = #(a)"),
        vec![(elt, false), (key, false)]
    );
    let typed = parse_one(
        brand,
        "LET t = :(FN FOR ALL #{Elt: Value} :{a :Elt} -> Elt)",
    );
    let ExpressionPart::SigiledTypeExpr(node) = typed.parts[3].value else {
        panic!("a sigiled type expression");
    };
    assert_eq!(entries(&node.parts[3].value), vec![(elt, true)]);
}

// ---------- rankings ----------

/// A bucket declaration is an `EXPR` of one head quote, whatever its slots write — integers, `_`,
/// or both — and it installs nothing.
#[test]
fn a_bucket_declaration_is_its_own_shape() {
    let program = program_storage();
    for source in [
        "EXPR #(MOVE 2 TO 1)",
        "EXPR #(MOVE _ TO 1)",
        "EXPR #(MOVE _)",
    ] {
        let statement = parse_one(program.brand(), source);
        let shape = statement.cache().builtin_shape().expect("a builtin shape");
        assert_eq!(shape.id, BuiltinShapeId::BucketDeclaration, "{source}");
        assert!(statement.binder_plan().is_none(), "{source}");
    }
}

/// A name followed by a type before `=` is the annotated binder, which binds only a value name.
#[test]
fn an_annotated_let_is_its_own_shape() {
    let program = program_storage();
    let annotated = |source: &str| {
        let statement = parse_one(program.brand(), source);
        let shape = statement.cache().builtin_shape().expect("a builtin shape");
        assert_eq!(shape.id, BuiltinShapeId::LetAnnotated, "{source}");
        identifier_part_binder_name(&statement)
    };
    assert!(annotated("LET inc :(FN :{x :Number} -> Number) = f").is_some());
    assert!(annotated("LET n :Number = 1").is_some());
    assert!(annotated("LET Tee :Type = Number").is_none());
}

/// A rank in a slot's name position labels a slot, so a definition head writing one keys the
/// bucket its unranked twin keys; the shape builder refuses it there.
#[test]
fn a_ranked_head_keys_as_its_unranked_twin() {
    let program = program_storage();
    let key = |source: &str| {
        let statement = parse_one(program.brand(), source);
        let plan = statement.binder_plan().expect("a definition is a binder");
        plan.buckets.expect("a definition registers").first.to_vec()
    };
    let ranked = key("EXPR #(MOVE 2 :Number TO 1 :Number) -> Number = #(1)");
    assert_eq!(
        ranked,
        key("EXPR #(MOVE a :Number TO b :Number) -> Number = #(1)")
    );
    assert_eq!(
        ranked,
        key("EXPR #(MOVE _ :Number TO 1 :Number) -> Number = #(1)")
    );
}

/// A slot's label is a name, `_`, or a whole number that fits a rank; anything else labels no slot.
#[test]
fn a_slot_label_is_a_name_a_wildcard_or_a_rank() {
    let program = program_storage();
    let statement = parse_one(program.brand(), "f x _ 2 20 2.5 -1 MOVE 'a'");
    let labels: Vec<_> = statement
        .parts
        .iter()
        .map(|part| slot_label(&part.value))
        .collect();
    let x = crate::symbols::ValueSymbol::classify("x").expect("a value token");
    let f = crate::symbols::ValueSymbol::classify("f").expect("a value token");
    assert_eq!(
        labels,
        [
            Some(SlotLabel::Named(BinderSymbol::Value(f))),
            Some(SlotLabel::Named(BinderSymbol::Value(x))),
            Some(SlotLabel::Wildcard),
            Some(SlotLabel::Ranked(2)),
            Some(SlotLabel::Ranked(20)),
            None,
            None,
            None,
            None,
        ]
    );
}

/// A `NEEDING` list names a bucket key by a group of keywords and `_`: its key is the run a call
/// spelling it computes, and the parse records its spelling for a type that names it.
#[test]
fn a_needed_key_is_the_run_it_spells() {
    let program = program_storage();
    let symbols = SymbolInterner::new();
    let source = "LET f = FN (run :(Block NEEDING #[y (LOG _) (_ SEND _ TO _) (_) (LOG x)])) -> Number = #(1)";
    let statements = parse(program.brand(), &symbols, source).expect("the source parses");
    let needing = find_needing(&statements[0]).expect("the source writes a NEEDING list");
    let log = crate::symbols::KeywordSymbol::of("LOG").expect("a keyword token");
    let send = crate::symbols::KeywordSymbol::of("SEND").expect("a keyword token");
    let to = crate::symbols::KeywordSymbol::of("TO").expect("a keyword token");
    let keys: Vec<Option<Vec<KeyElement>>> = needing
        .iter()
        .map(|quote| needed_key(quote.part()).map(Iterator::collect))
        .collect();
    use KeyElement::{Keyword, Slot};
    assert_eq!(
        keys,
        [
            None,
            Some(vec![Keyword(log), Slot]),
            Some(vec![Slot, Keyword(send), Slot, Keyword(to), Slot]),
            None,
            None,
        ]
    );
    let log_key = KeyElement::key([Keyword(log), Slot]);
    assert_eq!(symbols.render(log_key.symbol()), "LOG _");
    let send_key = KeyElement::key([Slot, Keyword(send), Slot, Keyword(to), Slot]);
    assert_eq!(symbols.render(send_key.symbol()), "_ SEND _ TO _");
}

/// The quotes of the first `<kind> NEEDING #[…]` run nested anywhere in `node`.
fn find_needing<'a>(node: &KExpression<'a>) -> Option<&'a [crate::parse::ListItem<'a>]> {
    if let Some((_, quotes)) = needing(node) {
        return Some(quotes);
    }
    node.parts.iter().find_map(|part| match part.value {
        ExpressionPart::Expression(child)
        | ExpressionPart::SigiledTypeExpr(child)
        | ExpressionPart::RecordType(child)
        | ExpressionPart::QuotedExpression(child) => find_needing(child),
        _ => None,
    })
}
