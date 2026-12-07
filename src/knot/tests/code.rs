//! A quote's code as a knot member: born through the quote door or tied into its binder's knot,
//! compared as a bisimulation that follows its bound names, printed as written, and filled by
//! `USING`.

use std::ptr;

use crate::symbols::BinderSymbol;
use crate::type_lattice::display_name;
use crate::values::tests::parts;
use crate::values::{Binding, Chain, Knotted as _, Link, Value};

use super::super::{Knotted, using};
use super::{Fixture, bound, pin, with_fixture};
use crate::scope::UsingRefused;

/// The quote bound under `name`.
fn code<'graph, 'cell>(
    fixture: &Fixture<'_, 'graph>,
    activation: &crate::knot::KActivation<'graph, 'cell>,
    name: &str,
) -> Knotted<'graph, 'cell> {
    bound(fixture, activation, name)
        .as_code()
        .unwrap_or_else(|| panic!("`{name}` is bound to code"))
}

fn rendered(
    fixture: &Fixture<'_, '_>,
    types: &Chain<'_, '_, '_, '_>,
    member: Knotted<'_, '_>,
) -> String {
    let mut out = String::new();
    Value::Knotted(member)
        .render(&mut out, types, fixture.symbols, fixture.scratch())
        .unwrap();
    out
}

#[test]
fn a_quote_binds_its_dollar_names_where_it_is_written_and_prints_its_marks() {
    with_fixture(|fixture| {
        let lines = fixture.parse("LET k = 7\nLET q = #($k PLUS hole PLUS \\it)");
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &[]);
            let q = code(fixture, activation, "q");
            let node = q.code().expect("a quote's node");
            assert_eq!(q.member().knot().len(), 1, "a quote is a one-node knot");
            assert!(matches!(
                node.bound(),
                [Binding { name, link: Link::Value(Value::Number(7.0)), .. }] if *name == fixture.name("k")
            ));
            assert_eq!(
                display_name(q.ktype(), types, fixture.symbols).to_string(),
                ":(Expression NEEDING #[it])"
            );
            assert_eq!(
                rendered(fixture, types, q),
                "$k PLUS hole PLUS \\it",
                "code prints each mark as written, and never a binding"
            );
        });
    });
}

#[test]
fn code_compares_by_its_text_and_the_values_its_names_bind() {
    with_fixture(|fixture| {
        let scratch = fixture.scratch();
        let [one, again, two, hole] = [
            "LET a = 1\nLET q = #($a MINUS 1)",
            "LET a = 1\nLET q = #($a MINUS 1)",
            "LET a = 2\nLET q = #($a MINUS 1)",
            "LET a = 1\nLET q = #(a MINUS 1)",
        ]
        .map(|source| fixture.parse(source));
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let writer = context.writer();
            let [one, again, two, hole] = [&one, &again, &two, &hole].map(|lines| {
                Value::Knotted(code(fixture, fixture.run(writer, types, lines, &[]), "q"))
            });
            assert_eq!(one.equals(&again, types, scratch), Ok(true));
            assert_eq!(
                one.equals(&two, types, scratch),
                Ok(false),
                "the same text whose `$` name binds another value"
            );
            assert_eq!(
                one.equals(&hole, types, scratch),
                Ok(false),
                "a bound name is not a hole"
            );
        });
    });
}

#[test]
fn a_quote_reading_its_own_binder_is_a_one_node_knot() {
    with_fixture(|fixture| {
        let lines = fixture.parse("LET echo = #(PRINT $echo)");
        let scratch = fixture.scratch();
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &[]);
            let echo = code(fixture, activation, "echo");
            assert_eq!(echo.member().knot().len(), 1);
            let [
                Binding {
                    link: Link::Edge(edge),
                    ..
                },
            ] = echo.code().expect("a quote's node").bound()
            else {
                panic!("`$echo` is an edge into its own knot");
            };
            assert!(ptr::eq(echo.sibling(*edge).node(), echo.node()));
            assert_eq!(
                Value::Knotted(echo).equals(&Value::Knotted(echo), types, scratch),
                Ok(true)
            );
            assert_eq!(rendered(fixture, types, echo), "PRINT $echo");
        });
    });
}

#[test]
fn using_fills_the_holes_a_record_names_and_ignores_the_rest() {
    with_fixture(|fixture| {
        let lines = fixture.parse(
            "LET q = #(x PLUS y)\n\
             LET first = {x = 1, z = 3}\n\
             LET second = {x = 5, y = 2}\n\
             LET other = {x = 9}",
        );
        let scratch = fixture.scratch();
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let writer = context.writer();
            let activation = fixture.run(writer, types, &lines, &[]);
            let q = code(fixture, activation, "q");
            let record = |name| bound(fixture, activation, name);
            // A filled hole's binding is in the code's run, at the fills' own scope.
            let filled_by = |member: Knotted<'_, '_>| -> Vec<_> {
                member
                    .code()
                    .expect("a quote's node")
                    .bound()
                    .iter()
                    .map(|binding| match binding.link {
                        Link::Value(Value::Number(number)) => (binding.name, number),
                        _ => panic!("a filled binding is a number word"),
                    })
                    .collect()
            };
            let x = fixture.name("x");

            let filled = using(
                writer,
                &fixture.code(),
                &fixture.facts(),
                q,
                record("first"),
                types,
                scratch,
            )
            .expect("the fill agrees");
            assert_eq!(filled_by(filled), [(x, 1.0)], "`z` names no hole");
            assert!(filled_by(q).is_empty(), "the source code is unchanged");
            assert_eq!(filled.ktype(), q.ktype());
            assert_eq!(
                rendered(fixture, types, filled),
                "x PLUS y",
                "a filled mark prints bare"
            );

            let equal = |left: Knotted<'_, '_>, right: Knotted<'_, '_>| {
                Value::Knotted(left).equals(&Value::Knotted(right), types, scratch)
            };
            let twice = using(
                writer,
                &fixture.code(),
                &fixture.facts(),
                q,
                record("first"),
                types,
                scratch,
            )
            .expect("the fill agrees");
            assert_eq!(equal(filled, twice), Ok(true));
            let nine = using(
                writer,
                &fixture.code(),
                &fixture.facts(),
                q,
                record("other"),
                types,
                scratch,
            )
            .expect("the fill agrees");
            assert_eq!(equal(filled, nine), Ok(false));
            assert_eq!(equal(filled, q), Ok(false), "a filled hole is a binding");
        });
    });
}

#[test]
fn using_reads_a_module_by_member_name_and_keeps_refused_code_unchanged() {
    with_fixture(|fixture| {
        let lines = fixture.parse(
            "MODULE m = (LET x = 4)\n\
             LET q = #(x PLUS 1)\n\
             LET bad = #((LET x = 1) (LET x = 2) (PRINT x))",
        );
        let scratch = fixture.scratch();
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let writer = context.writer();
            let activation = fixture.run(writer, types, &lines, &[]);
            let m = bound(fixture, activation, "m");
            let q = using(
                writer,
                &fixture.code(),
                &fixture.facts(),
                code(fixture, activation, "q"),
                m,
                types,
                scratch,
            )
            .expect("the fill agrees");
            assert!(matches!(
                q.code().expect("a quote's node").bound(),
                [Binding {
                    link: Link::Value(Value::Number(4.0)),
                    ..
                }]
            ));
            let bad = code(fixture, activation, "bad");
            assert!(
                (bad.code().expect("a quote's node"))
                    .shape(&fixture.code())
                    .refusal()
                    .is_some()
            );
            let kept = using(
                writer,
                &fixture.code(),
                &fixture.facts(),
                bad,
                m,
                types,
                scratch,
            )
            .expect("the fill agrees");
            assert!(
                ptr::eq(kept.node(), bad.node()),
                "a refused code's holes are unknown"
            );
        });
    });
}

#[test]
fn using_fills_a_keyworded_hole_with_a_module_s_registrations_at_its_key() {
    with_fixture(|fixture| {
        let lines = fixture.parse(
            "MODULE m = ((EXPR #(GREET x :Str) -> Str = #(x)) (EXPR #(WAVE x :Str) -> Str = #(x)))\n\
             MODULE none = (LET y = 1)\n\
             LET q = #(GREET \"bob\")",
        );
        let scratch = fixture.scratch();
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let writer = context.writer();
            let activation = fixture.run(writer, types, &lines, &[]);
            let q = code(fixture, activation, "q");
            let m = bound(fixture, activation, "m");
            let greet = BinderSymbol::Key(fixture.symbols.key("GREET _").expect("a key"));
            let filled = using(
                writer,
                &fixture.code(),
                &fixture.facts(),
                q,
                m,
                types,
                scratch,
            )
            .expect("the fill agrees");
            let [
                Binding {
                    name,
                    link: Link::Value(Value::List(list)),
                    ..
                },
            ] = filled.code().expect("a quote's node").bound()
            else {
                panic!("one hole filled with a list");
            };
            assert_eq!(*name, greet);
            assert_eq!(list.len(), 1, "the module's one registration at the key");
            let registered = parts(Value::List(list), types, scratch)[0]
                .as_callable()
                .and_then(Knotted::function)
                .and_then(|function| function.registered_shape())
                .expect("a registration's function");
            assert_eq!(
                display_name(registered, types, fixture.symbols).to_string(),
                ":(EXPR #(GREET _ :Str) -> Str)"
            );
            let none = bound(fixture, activation, "none");
            let open = using(
                writer,
                &fixture.code(),
                &fixture.facts(),
                q,
                none,
                types,
                scratch,
            )
            .expect("nothing to disagree with");
            assert!(
                ptr::eq(open.node(), q.node()),
                "a module with no registration at the key leaves the hole open"
            );
        });
    });
}

#[test]
fn using_refuses_registrations_ranked_other_than_the_code_s_own() {
    with_fixture(|fixture| {
        let lines = fixture.parse(
            "MODULE m = ((EXPR #(MOVE 2 TO 1)) (EXPR #(MOVE x :Number TO y :Number) -> Number = #(x)))\n\
             LET q = #((EXPR #(MOVE x :Str TO y :Str) -> Str = #(x)) (MOVE \"a\" TO \"b\"))",
        );
        let scratch = fixture.scratch();
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let writer = context.writer();
            let activation = fixture.run(writer, types, &lines, &[]);
            let q = code(fixture, activation, "q");
            let m = bound(fixture, activation, "m");
            assert_eq!(
                using(
                    writer,
                    &fixture.code(),
                    &fixture.facts(),
                    q,
                    m,
                    types,
                    scratch
                ),
                Err(UsingRefused::Ranking {
                    key: fixture.symbols.key("MOVE _ TO _").expect("a key")
                })
            );
        });
    });
}

/// The `nth` part or node of `node`, at any depth, written as `text`, counted in written order.
fn written_at(
    node: &crate::parse::KExpression<'_>,
    text: &str,
    nth: &mut usize,
) -> Option<crate::parse::SourceRef> {
    use crate::parse::ExpressionPart;
    let file = node.source.file;
    for part in node.parts {
        if let Some(span) = part.span {
            let at = crate::parse::SourceRef { span, file };
            if at.text() == text {
                match *nth {
                    0 => return Some(at),
                    _ => *nth -= 1,
                }
            }
        }
        let inner = match &part.value {
            ExpressionPart::Expression(inner) | ExpressionPart::QuotedExpression(inner) => inner,
            _ => continue,
        };
        if let Some(at) = written_at(inner, text, nth) {
            return Some(at);
        }
    }
    None
}

/// A refusal's text is found in the code value as a code read addresses it: a part, a run of parts
/// the load rebuilt as one node, the part holding it where a read stops, a group, and the whole
/// root past the code.
#[test]
fn a_refusals_text_is_found_where_a_code_read_reaches_it() {
    // Each quote, the text a refusal lies at, and where a code read reaches it.
    type Case = (&'static str, &'static str, (&'static [u32], usize, usize));
    let cases: [Case; 6] = [
        (
            "#((PRINT \"inside\") (PRINT (4 + missing)))",
            "missing",
            (&[1, 1], 2, 3),
        ),
        ("#((PRINT (1 + 2 + missing)))", "missing", (&[0, 1], 4, 5)),
        ("#((PRINT [1, missing]))", "[1, missing]", (&[0], 1, 2)),
        (
            "#((LET f = (FN :{} -> Number = #(missing))) (PRINT (f {})))",
            "missing",
            (&[0, 3], 5, 6),
        ),
        (
            "#((PRINT \"inside\") (LET x = 1) (LET x = 2))",
            "(LET x = 1)",
            (&[], 1, 2),
        ),
        ("#((PRINT 1) (PRINT 2))", "", (&[], 0, 2)),
    ];
    for (quote, text, (path, from, to)) in cases {
        with_fixture(|fixture| {
            let lines = fixture.parse(&format!("LET q = {quote}"));
            fixture.in_cell(pin, |context| {
                let types = &fixture.tiers.of(context);
                let activation = fixture.run(context.writer(), types, &lines, &[]);
                let q = code(fixture, activation, "q");
                let body = q
                    .code()
                    .and_then(|node| node.flat())
                    .expect("flat code")
                    .body();
                // Past the code: a span no part holds.
                let at = written_at(body, text, &mut 0).unwrap_or_else(|| {
                    let mut nowhere = body.source;
                    (nowhere.span.start, nowhere.span.end) = (0, 0);
                    nowhere
                });
                let span = crate::knot::code_span(q, at, 0, fixture.scratch());
                assert_eq!((span.path, span.from, span.to), (path, from, to), "{quote}");
            });
        });
    }
}

/// A run of parts the load rebuilds as one node — `1 + 2` of `1 + 2 + missing` — is found by its
/// ends.
#[test]
fn a_rebuilt_runs_text_is_found_as_its_parts() {
    with_fixture(|fixture| {
        let lines = fixture.parse("LET q = #((PRINT (1 + 2 + missing)))");
        fixture.in_cell(pin, |context| {
            let types = &fixture.tiers.of(context);
            let activation = fixture.run(context.writer(), types, &lines, &[]);
            let q = code(fixture, activation, "q");
            let body = q
                .code()
                .and_then(|node| node.flat())
                .expect("flat code")
                .body();
            let one = written_at(body, "1", &mut 0).expect("`1` is written");
            let two = written_at(body, "2", &mut 0).expect("`2` is written");
            let mut at = one;
            at.span.end = two.span.end;
            let span = crate::knot::code_span(q, at, 0, fixture.scratch());
            assert_eq!((span.path, span.from, span.to), (&[0, 1][..], 0, 3));
        });
    });
}
