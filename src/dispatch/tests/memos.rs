//! The **cold law**: a unit typed with every memo of the walk cleared has the frontier it has with
//! them warm ([the store](../../build/README.md#properties)). A memo's hit stands for the work its
//! miss did, so a frontier that tells the two apart waits on what an earlier read happened to fill:
//! it depends on the order units read in, which nothing else of a record does.
//!
//! Each program is loaded twice, warm and [`cold`], and each unit record's and closing record's
//! frontier compared, flattened. The questions a record posed are not: a hit poses none of its
//! miss's, which stay in the record of the unit the miss ran in.
//!
//! A cold load still reads two kinds of entry, each state its reader cannot work out again: a
//! provisional tree, which its first read freezes, and what a search or module substitution reads of
//! a view or a retyped module's members ([`held`](super::super::memo::Memo::held)).
//!
//! Three suite programs are outside the law (`tests::held`,
//! `a_view_over_a_part_held_in_place_reads_as_its_let_spelling`): a part held in place reads as a
//! leaf on its holder or as an unnamed one by which reader fills its tree first, which is a value a
//! memo keeps, not what it gathers ([walk-state-owners](../../../roadmap/module-tracing/walk-state-owners.md)).

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;

use super::super::Koan;
use super::super::memo::{MemoName, cold};
use super::generate::resumable;
use super::{counted, output};
use crate::build::assert_code_walked_once;
use crate::program::CellSubstrate;
use crate::scope::{Flattened, Mark, UnitId, UnitIndex};
use crate::values::BuildBudget;

mod corpus;

/// Each record's frontier by what it is a record of, or the load's refusal.
type Frontiers = Result<BTreeMap<String, BTreeSet<String>>, String>;

/// Each unit record's and closing record's frontier a load of `source` writes, flattened and
/// settled, or the load's refusal.
fn frontiers(source: &str) -> Frontiers {
    let mut substrate =
        CellSubstrate::load::<Koan>(source, "<test>", 8, BuildBudget::default(), output())
            .map_err(|error| error.to_string())?;
    Ok(substrate.with(|running| {
        let program = running.program();
        let bump = crate::memory::Bump::new();
        let mut flat = Flattened::new(&bump);
        let mut marks = |frontier| {
            (flat.of(frontier).iter())
                .map(|noted| match noted.mark {
                    Mark::Named => format!("{:?} named", noted.unknown),
                    Mark::Open(open) => format!("{:?} open {:?}", noted.unknown, open.kind),
                })
                .collect()
        };
        let mut held = BTreeMap::new();
        for shape in program.shapes().bodies() {
            let segment = shape.segment();
            let units = std::iter::once(UnitIndex::ENTRY)
                .chain((0..shape.units().len()).map(UnitIndex::of_run));
            for unit in units {
                let id = UnitId { segment, unit };
                if let Some((_, frontier)) = program.facts().unit(id) {
                    held.insert(format!("{:?} {id:?}", shape.kind()), marks(frontier));
                }
            }
            if let Some((_, frontier)) = program.facts().closing(segment) {
                let closing = format!("{:?} closing {segment:?}", shape.kind());
                held.insert(closing, marks(frontier));
            }
        }
        held
    }))
}

/// How the warm and the cold load of `source` tell apart: the refusals, or per record what only
/// each holds. Empty where the law holds.
fn apart(source: &str) -> Vec<String> {
    let (warm, cold) = (frontiers(source), cold(|| frontiers(source)));
    let (warm, cold) = match (warm, cold) {
        (Ok(warm), Ok(cold)) => (warm, cold),
        (Err(warm), Err(cold)) if warm == cold => return Vec::new(),
        (warm, cold) => {
            return vec![format!(
                "refused {:?} warm, {:?} cold",
                warm.err(),
                cold.err()
            )];
        }
    };
    let records: BTreeSet<_> = warm.keys().chain(cold.keys()).collect();
    (records.into_iter())
        .filter_map(|record| {
            let (warm, cold) = match (warm.get(record), cold.get(record)) {
                (Some(warm), Some(cold)) => (warm, cold),
                (Some(_), None) => return Some(format!("{record}: laid warm alone")),
                (None, _) => return Some(format!("{record}: laid cold alone")),
            };
            (warm != cold).then(|| {
                let (only_warm, only_cold): (Vec<_>, Vec<_>) = (
                    warm.difference(cold).collect(),
                    cold.difference(warm).collect(),
                );
                format!("{record}: only warm {only_warm:?}, only cold {only_cold:?}")
            })
        })
        .collect()
}

/// Run `law` on the stack the interpreter loads a program on, which the tutorial's and the
/// fixtures' deepest programs need.
fn on_the_load_s_stack(law: impl FnOnce() + Send + 'static) {
    let ran = std::thread::Builder::new()
        .stack_size(crate::program::STACK_BYTES)
        .spawn(law)
        .expect("a thread starts")
        .join();
    if let Err(panic) = ran {
        std::panic::resume_unwind(panic);
    }
}

/// The fixed corpus: the tutorial's snippets, the caching fixtures, and the [`corpus`].
fn fixed() -> Vec<(String, String)> {
    let mut programs = super::classes::tutorial_snippets();
    programs.extend(super::caching::fixtures());
    programs.extend(corpus::programs());
    programs
}

#[test]
fn a_unit_typed_cold_has_its_warm_frontier() {
    on_the_load_s_stack(|| {
        for (name, source) in fixed() {
            let apart = apart(&source);
            assert!(apart.is_empty(), "{name}: {apart:#?} in\n{source}");
        }
    });
}

/// A quote's code is walked once, where its quote is written: no `EVAL` the load traces to it walks
/// it again. [`run`](super::run) asserts the same of each program a suite runs, the quotes' and the
/// compositions' among them.
#[test]
fn each_quote_s_code_of_the_corpus_is_walked_once() {
    on_the_load_s_stack(|| {
        for (_, source) in fixed() {
            let loaded =
                CellSubstrate::load::<Koan>(&source, "<test>", 8, BuildBudget::default(), output());
            if let Ok(mut substrate) = loaded {
                substrate.with(|running| assert_code_walked_once(running.program().shapes()));
            }
        }
    });
}

/// Each program of the corpus loads, so the law compares its records and not a refusal.
#[test]
fn every_program_of_the_corpus_loads() {
    for (name, source) in corpus::programs() {
        assert!(
            frontiers(&source).is_ok(),
            "{name}: {:?}",
            frontiers(&source).err()
        );
    }
}

/// The law bites only where a memo is read from a unit other than the one that filled it: the
/// fixed corpus reads every table so.
#[test]
fn the_corpus_reads_every_memo_across_units() {
    on_the_load_s_stack(|| {
        let ((), counts) = counted(|| {
            for (_, source) in fixed() {
                let _ = frontiers(&source);
            }
        });
        let unread: Vec<_> = (MemoName::ALL.into_iter())
            // A part is peeked only while its own statement's unit runs.
            .filter(|name| *name != MemoName::Peeks)
            .filter(|name| counts.hits_across_units[*name as usize] == 0)
            .collect();
        assert!(unread.is_empty(), "read from one unit alone: {unread:?}");
    });
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(crate::tests::case_share(1, 4)))]

    #[test]
    fn a_generated_unit_typed_cold_has_its_warm_frontier(case in resumable()) {
        let source = case.render();
        let apart = apart(&source);
        prop_assert!(apart.is_empty(), "{:#?} in\n{}", apart, source);
    }
}
