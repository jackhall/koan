//! The shape table's numbering: a body's nested bodies take the segments before its own, which a
//! frontier's cut reads ([`Segment`](crate::scope::Segment)). And the call sites the text lists per
//! callable, which bodies lie in a quote's code, and which capture each closure slot holds.

use crate::scope::{Builtins, CaptureSlot, ClosureCapture, Coordinate, ShapeKind, Shapes, Target};
use crate::symbols::BinderSymbol;

use super::{builtins, located, value_name, with_fixture, with_shapes};

/// Along every chain segments fall from the root inward, and `Shapes::encloses` agrees with a walk
/// up the parents for every pair.
#[test]
fn a_body_s_segment_exceeds_every_body_it_encloses() {
    let source = "LET f = (FN :{x :Number} -> :(FN :{y :Number} -> Number) = #(\n  \
                  LET g = (FN :{y :Number} -> Number = #(1 < (y) <= 3))\n  \
                  LET q = #(x + 1)\n  g\n))\n\
                  LET z = 2\n1 < (z) <= 3";
    with_shapes(source, |shapes, _, _, _| {
        let bodies = shapes.bodies();
        for kind in [ShapeKind::Callable, ShapeKind::Block, ShapeKind::Code] {
            assert!(
                bodies.iter().any(|body| body.kind() == kind),
                "the program shapes a {kind:?}"
            );
        }
        let walked = |outer, mut inner| loop {
            if inner == outer {
                return true;
            }
            match shapes.parent(inner) {
                Some((parent, _)) => inner = parent,
                None => return false,
            }
        };
        for body in bodies {
            if let Some((parent, _)) = shapes.parent(body.segment()) {
                assert!(
                    parent > body.segment(),
                    "{parent:?} encloses {:?}",
                    body.segment()
                );
            }
            for other in bodies {
                let (outer, inner) = (body.segment(), other.segment());
                assert_eq!(shapes.encloses(outer, inner), walked(outer, inner));
            }
        }
    });
}

/// Every call site of a callable a binder births, by callee: a keyworded use, a tail call, a call
/// by name, a `$` use in a quote's code, and an `EVAL`'s offer of a name and of a key. Only the
/// quote's code, and the callable nested in it, are in code.
#[test]
fn the_text_lists_every_call_site_of_a_callable_and_marks_a_quote_s_code() {
    let source = "EXPR #(STEP x :Number) -> Number = #(x)\n\
                  LET f = (FN :{x :Number} -> Number = #(STEP x))\n\
                  LET g = (FN :{y :Number} -> Number = #((LET a = (f {x = y})) (a)))\n\
                  LET q = #(PRINT $(STEP 1) (FN :{z :Number} -> Number = #(z)))\n\
                  LET run = (FN :{body :(Expression NEEDING #[f (STEP _)])} -> Number = \
                  #(EVAL body -> Number))\n\
                  STEP 2";
    with_shapes(source, |shapes, _, _, _| {
        let bodies = shapes.bodies();
        // Each callee's sites, as the kind of the shape holding each beside whether it offers.
        let mut called: Vec<Vec<(ShapeKind, bool)>> = bodies
            .iter()
            .map(|body| {
                let mut sites: Vec<_> = (shapes.calls_into(body.segment()).iter())
                    .map(|call| (shapes.shape_at(call.at).kind(), call.offered))
                    .collect();
                sites.sort_by_key(|(kind, offered)| (format!("{kind:?}"), *offered));
                sites
            })
            .filter(|sites| !sites.is_empty())
            .collect();
        called.sort_by_key(Vec::len);
        assert_eq!(
            called,
            [
                // `f`: called by name in `g`, offered by `run`'s `EVAL`.
                vec![(ShapeKind::Callable, false), (ShapeKind::Callable, true)],
                // `STEP`: a tail call in `f`, offered by `run`, a `$` use in `q`'s code, at the top.
                vec![
                    (ShapeKind::Callable, false),
                    (ShapeKind::Callable, true),
                    (ShapeKind::Code, false),
                    (ShapeKind::Program, false),
                ],
            ]
        );
        for body in bodies {
            let nested_in_code = shapes
                .parent(body.segment())
                .is_some_and(|(parent, _)| shapes.shape_at(parent).kind() == ShapeKind::Code);
            assert_eq!(
                shapes.in_code(body.segment()),
                body.kind() == ShapeKind::Code || nested_in_code,
                "{:?} {:?}",
                body.kind(),
                body.segment()
            );
        }
        assert!(
            bodies
                .iter()
                .any(|body| shapes.in_code(body.segment()) && body.kind() == ShapeKind::Callable)
        );
    });
}

/// An unbound capture is located where its code first reads it in writing: a hole read in the
/// code, one read in a callable nested in it, and a keyworded hole spread by its use.
#[test]
fn the_first_read_of_a_hole_is_its_written_one() {
    let cases = [
        (
            "LET q = #((PRINT \"inside\") (PRINT (4 + missing)))",
            "missing",
            "missing",
        ),
        (
            "LET q = #((LET f = (FN :{} -> Number = #(missing))) (PRINT (f {})))",
            "missing",
            "missing",
        ),
        ("LET q = #((PRINT (FROB 1)))", "FROB _", "(FROB 1)"),
    ];
    for (source, name, read) in cases {
        with_fixture(|fixture| {
            let symbols = fixture.symbols;
            let name = match symbols.key(name) {
                Some(key) if name.contains('_') => BinderSymbol::Key(key),
                _ => BinderSymbol::Value(value_name(name, symbols)),
            };
            let lines = fixture.parse(source);
            fixture.in_cell(|writer, _| {
                let table: &Builtins = builtins(fixture, writer);
                let shapes = Shapes::of_program(
                    fixture.program,
                    &lines,
                    table,
                    fixture.types,
                    symbols,
                    fixture.scratch(),
                )
                .unwrap_or_else(|error| panic!("`{source}` shapes: {error:?}"));
                let code = (shapes.bodies().iter())
                    .find(|body| body.kind() == ShapeKind::Code)
                    .expect("the quote shapes its code");
                let at = (code.captures().iter())
                    .position(|capture| capture.name == name)
                    .unwrap_or_else(|| panic!("`{source}` captures it"));
                let first = shapes
                    .first_read(code.segment(), CaptureSlot(at as u32))
                    .expect("the code reads it");
                assert_eq!(located(first), read, "{source}");
            });
        });
    }
}

/// A closure's slots hold the builder's captures, then the type captures its layout lists, then the
/// binders its folds add: each slot's place leads back to it, and a type capture's is the slot the
/// body reads its name at.
#[test]
fn a_closure_slot_and_its_place_lead_to_each_other() {
    let source = "LET base = 1\n\
                  LET outer = (FN FOR ALL #[Elem] :{x :Elem} -> :(FN :{y :Elem} -> Number) = #(\n  \
                  LET held = (base + 1)\n  \
                  FN :{y :Elem} -> Number = #(held + 1)\n))";
    with_shapes(source, |shapes, _, _, _| {
        let mut both = false;
        for body in shapes.bodies() {
            let segment = body.segment();
            let (builders, layout) = (body.captures().len(), shapes.layout(segment));
            both |= builders > 0 && !layout.is_empty();
            let expected = (0..builders)
                .map(ClosureCapture::Builder)
                .chain((0..layout.len()).map(ClosureCapture::Type))
                .chain((0..2).map(ClosureCapture::Binder));
            for (at, place) in expected.enumerate() {
                let slot = CaptureSlot(at as u32);
                assert_eq!(shapes.capture_place(segment, slot), place);
                assert_eq!(shapes.capture_at(segment, place), slot);
            }
            for (index, (level, _)) in layout.iter().enumerate() {
                let target =
                    Target::Capture(shapes.capture_at(segment, ClosureCapture::Type(index)));
                assert_eq!(
                    shapes.coordinate_of(segment, *level),
                    Some(Coordinate::Activation { hops: 0, target })
                );
            }
        }
        assert!(both, "a body captures both a value and a type name");
    });
}
