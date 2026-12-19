//! The build module's tests: the folds, the load's store, and the import boundary; and the counts
//! of the units each walk types and of the walks of each quote's code, which the dispatch suite
//! reads.

use std::cell::RefCell;

use crate::scope::{Segment, ShapeKind, Shapes};

mod boundary;
mod folds;
mod load;

thread_local! {
    /// How many units the walks on this thread typed, by the address of the shapes each walked: a
    /// composition walks shapes of its own, so a program's count is its own load's alone.
    static TYPED: RefCell<Vec<(usize, u64)>> = const { RefCell::new(Vec::new()) };

    /// How many times the walks on this thread walked each quote's code, by the address of its
    /// shapes and its segment.
    static CODE: RefCell<Vec<((usize, Segment), u64)>> = const { RefCell::new(Vec::new()) };
}

/// Starts the count of a walk over the shapes at `shapes` afresh: a later load may lay its shapes
/// where a dropped one's were.
pub(super) fn walking(shapes: usize) {
    TYPED.with(|typed| typed.borrow_mut().retain(|(at, _)| *at != shapes));
    CODE.with(|code| code.borrow_mut().retain(|((at, _), _)| *at != shapes));
}

/// Counts a walk of the units of the quote's code `code` of `shapes`.
pub(crate) fn walked_code(shapes: &Shapes<'_>, code: Segment) {
    let at = (std::ptr::from_ref(shapes) as usize, code);
    CODE.with(|walked| {
        let mut walked = walked.borrow_mut();
        match walked.iter_mut().find(|(walked, _)| *walked == at) {
            Some((_, count)) => *count += 1,
            None => walked.push((at, 1)),
        }
    });
}

/// Counts a unit a walk over the shapes at `shapes` typed.
pub(super) fn typed(shapes: usize) {
    TYPED.with(|typed| {
        let mut typed = typed.borrow_mut();
        match typed.iter_mut().find(|(at, _)| *at == shapes) {
            Some((_, count)) => *count += 1,
            None => typed.push((shapes, 1)),
        }
    });
}

/// Asserts that a walk walked each quote's code of `shapes` once, and no code of any composition
/// this thread built twice. Code the builder refused has no units to walk.
pub(crate) fn assert_code_walked_once(shapes: &Shapes<'_>) {
    let at = std::ptr::from_ref(shapes) as usize;
    CODE.with(|walked| {
        let walked = walked.borrow();
        for shape in shapes.bodies() {
            if shape.kind() != ShapeKind::Code || shape.refusal().is_some() {
                continue;
            }
            let code = (at, shape.segment());
            let count =
                (walked.iter()).find_map(|(walked, count)| (*walked == code).then_some(count));
            assert_eq!(
                count,
                Some(&1),
                "walks of a quote's code {:?}",
                shape.segment()
            );
        }
        let again: Vec<_> = walked.iter().filter(|(_, count)| *count > 1).collect();
        assert!(
            again.is_empty(),
            "a quote's code is walked again: {again:?}"
        );
    });
}

/// How many units the walks on this thread have typed of `shapes`.
pub(crate) fn typed_over(shapes: &Shapes<'_>) -> u64 {
    let at = std::ptr::from_ref(shapes) as usize;
    TYPED.with(|typed| {
        (typed.borrow().iter())
            .find(|(shapes, _)| *shapes == at)
            .map_or(0, |(_, count)| *count)
    })
}

/// How many units the walks on this thread have typed, of any shapes.
pub(crate) fn typed_in_all() -> u64 {
    TYPED.with(|typed| typed.borrow().iter().map(|(_, count)| count).sum())
}
