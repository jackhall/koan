//! A body's sites ([`Sites`](crate::scope::Sites)): every part and node of its own has one,
//! numbered in program order, and resolves back to it; what a nested body holds is that body's.

use crate::parse::ExpressionPart;
use crate::scope::{BodyShape, Located, ShapeKind, Shapes, Site, each_part};

use super::with_shapes;

/// A program nesting callables, a block, a quote, an arm set and every container literal, with the
/// operator runs the rewrite chains, one of them hoisting an operand into a block.
const NESTED: &str = "LET f = (FN :{x :Number} -> Number = #(\n  \
                      LET g = (FN :{y :Number} -> Number = #(1 < (y) <= 3))\n  \
                      LET q = #(x + 1)\n  \
                      LET r = {a = [x 2], b = {\"k\": (g 1)}}\n  \
                      MATCH r WITH #{_: #(it)}\n))\n\
                      LET z = 2\n1 < (z) <= 3";

/// A program nesting each kind of body and writing no operator run, so no body is rewritten and
/// every part it writes is a part some body holds.
const UNCHAINED: &str = "LET f = (FN :{x :Number} -> Number = #(\n  \
                         LET q = #(LET deep = #(x))\n  \
                         MATCH x WITH #{Number: #(it), _: #([1 {a = x}])}\n))\n\
                         MODULE m = ((LET v = 1) (LET w = #(v)))\n\
                         LET code = #(LET inner = 1)\n\
                         LET spliced = #(PRINT 1 $..code)\n\
                         USING m SCOPE (PRINT v)";

/// The address of each node and part `shape`'s statements write, nested bodies' included, in
/// written order: a node before its parts.
fn written(shape: &BodyShape<'_>) -> Vec<usize> {
    let mut out = Vec::new();
    for statement in shape.body() {
        out.push(statement.parts.as_ptr().addr());
        each_part(statement, |part| {
            out.push(std::ptr::from_ref(part).addr());
            if let ExpressionPart::Expression(node)
            | ExpressionPart::SigiledTypeExpr(node)
            | ExpressionPart::RecordType(node)
            | ExpressionPart::QuotedExpression(node)
            | ExpressionPart::MarkedUse(_, node) = part
            {
                out.push(node.parts.as_ptr().addr());
            }
        });
    }
    out
}

/// How many of the bodies of `shapes` number what sits at `address`.
fn holders(shapes: &Shapes<'_>, address: usize) -> usize {
    (shapes.bodies().iter())
        .filter(|shape| shape.sites().find_at_address(address).is_some())
        .count()
}

#[test]
fn every_site_resolves_back_to_the_part_or_node_it_names() {
    with_shapes(NESTED, |shapes, _, _, _| {
        for shape in shapes.bodies() {
            let sites = shape.sites();
            for site in sites.all() {
                match sites.located(site) {
                    Located::Part(part) => assert_eq!(shape.site(part), site),
                    Located::Node(node) => assert_eq!(shape.site_of_node(node), site),
                }
            }
            for statement in shape.body() {
                assert!(
                    sites.find_node(statement).is_some(),
                    "a statement is its body's"
                );
            }
        }
    });
}

/// The address of each wrapper around the statements of a nested body `shape` writes as several,
/// each in parentheses: the node holding them and each pair of parentheses, which are no
/// statement's.
fn wrappers(shape: &BodyShape<'_>) -> Vec<usize> {
    let mut out = Vec::new();
    for statement in shape.body() {
        each_part(statement, |part| {
            if let ExpressionPart::Expression(node) | ExpressionPart::QuotedExpression(node) = part
                && node.is_statement_block()
            {
                out.push(node.parts.as_ptr().addr());
                out.extend((node.parts.iter()).map(|part| std::ptr::from_ref(&part.value).addr()));
            }
        });
    }
    out
}

/// A body's sites number its own parts and no nested body's.
#[test]
fn every_part_and_node_written_has_a_site_in_exactly_one_body() {
    with_shapes(UNCHAINED, |shapes, _, _, _| {
        let root = (shapes.bodies().iter())
            .find(|shape| shape.kind() == ShapeKind::Program)
            .expect("the program has a body");
        let (written, wrappers) = (written(root), wrappers(root));
        assert!(written.len() > 50);
        for address in written {
            match wrappers.contains(&address) {
                true => assert!(holders(shapes, address) <= 1),
                false => assert_eq!(holders(shapes, address), 1),
            }
        }
    });
    with_shapes(NESTED, |shapes, _, _, _| {
        for shape in shapes.bodies() {
            for address in written(shape) {
                assert!(holders(shapes, address) <= 1);
            }
        }
    });
}

/// Each body numbers its own parts alone, so a program's sites grow linearly in how deeply its
/// bodies nest, whatever nests them.
#[test]
fn sites_grow_linearly_in_how_deeply_bodies_nest() {
    type Nest = fn(String) -> String;
    let nests: [(&str, Nest); 6] = [
        ("functions", |body| {
            format!("(LET f = (FN :{{x :Number}} -> Any = #({body})))")
        }),
        ("quotes", |body| format!("(LET q = #({body}))")),
        ("arms", |body| {
            format!("(MATCH 1 WITH #{{Number: #({body}), _: #(2)}})")
        }),
        ("modules", |body| format!("(MODULE m = {body})")),
        ("surfacing blocks", |body| format!("(USING k SCOPE {body})")),
        ("chained comparisons", |body| format!("(1 < {body} < 3)")),
    ];
    for (what, nest) in nests {
        let [at8, at16, at24] = [8, 16, 24].map(|depth| {
            let innermost = match what {
                "modules" => "(LET v = 1)".to_string(),
                _ => "(PRINT 1)".to_string(),
            };
            let nested = (0..depth).fold(innermost, |body, _| nest(body));
            let source = format!("MODULE k = (LET v = 1)\n{nested}");
            with_shapes(&source, |shapes, _, _, _| {
                (shapes.bodies().iter())
                    .map(|shape| shape.sites().count())
                    .sum::<usize>()
            })
        });
        assert_eq!(
            at24 - at16,
            at16 - at8,
            "{what}: {at8}, {at16} and {at24} sites at 8, 16 and 24 deep"
        );
    }
}

#[test]
fn two_builds_of_one_text_give_every_part_the_same_site() {
    let numbered = || {
        with_shapes(NESTED, |shapes, _, _, _| {
            (shapes.bodies().iter())
                .map(|shape| {
                    (written(shape).into_iter())
                        .map(|address| shape.sites().find_at_address(address))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
    };
    let (first, second) = (numbered(), numbered());
    assert!(
        first
            .iter()
            .any(|sites| sites.iter().flatten().count() > 10)
    );
    assert_eq!(first, second);
    for sites in &first {
        let own: Vec<Site> = sites.iter().flatten().copied().collect();
        assert!(own.is_sorted(), "sites follow written order");
    }
}

/// A site indexes its own shape's table alone: read against a body with fewer sites, it names
/// nothing there.
#[test]
#[should_panic]
fn a_site_of_one_shape_is_never_read_against_another() {
    with_shapes(NESTED, |shapes, _, _, _| {
        let bodies = shapes.bodies();
        let most = (bodies.iter())
            .max_by_key(|shape| shape.sites().count())
            .expect("the program has bodies");
        let fewest = (bodies.iter())
            .min_by_key(|shape| shape.sites().count())
            .expect("the program has bodies");
        assert!(fewest.sites().count() < most.sites().count());
        let site = most.sites().all().last().expect("the body holds a part");
        fewest.sites().located(site);
    });
}

#[test]
fn every_site_names_the_statement_that_holds_it() {
    with_shapes(NESTED, |shapes, _, _, _| {
        for shape in shapes.bodies() {
            let sites = shape.sites();
            for (index, statement) in shape.body().iter().enumerate() {
                let head = shape.site_of_node(statement);
                assert_eq!(sites.statement_of(head), index);
                each_part(statement, |part| {
                    if let Some(site) = sites.find(part) {
                        assert_eq!(sites.statement_of(site), index);
                    }
                });
                for node in shape.own_nodes(index) {
                    assert_eq!(sites.statement_of(shape.site_of_node(node)), index);
                }
            }
        }
    });
}
