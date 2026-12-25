//! What each candidate of a use does, read off one pass over its decision
//! ([`Selection::runs`]), where the pass leaves every candidate open and where one alone.

use crate::type_lattice::{KType, Verdict};

use super::super::{
    Answer, AskedBy, ListPosition, Question, Run, Selectable, Selecting, Selection,
};

/// A selection of `count` candidates whose first asks are whether each of `arriving` arguments
/// arrives, then each candidate's verdict, then whether the first's surfaced head is closed, or
/// the ask at `retyped` where given.
struct Use {
    arriving: u16,
    count: u16,
    retyped: Option<u16>,
}

impl Use {
    /// What each candidate does where `answers` settles the asks past the arrivals' and leaves
    /// each arrival open.
    fn runs(&self, answers: &[Option<Verdict>]) -> Vec<Option<Run>> {
        let Use {
            arriving, count, ..
        } = *self;
        let never = KType::NEVER.into();
        let arrives = Question::Same { a: never, b: never };
        let verdict = Question::Verdict {
            shape: never.into(),
            arguments: &[],
            solved: 0,
        };
        let closed = Question::Closed { ty: never };
        let asks: Vec<Question<'_>> = (0..arriving)
            .map(|_| arrives)
            .chain((0..count).map(|_| verdict))
            .chain([closed])
            .collect();
        let candidates: Vec<Selectable<'_>> = (0..count)
            .map(|at| Selectable {
                position: ListPosition(at),
                one: true,
                builtin: false,
                rank: None,
                verdict: Some(arriving + at),
                checks: &[],
                needs: &[],
                lacks: &[],
                // A surfaced candidate is at most *maybe*, however its verdict answers.
                surfaced: (at == 0).then_some(true),
                points: None,
                route: None,
                retyped: (at == 0).then(|| self.retyped.unwrap_or(arriving + count)),
                wanted: &[],
            })
            .collect();
        let end = arriving + count + 1;
        let selection = Selection {
            asks: &asks,
            taken: &[],
            ranked: &[],
            layout: Selecting {
                listed: count,
                single: false,
                arriving,
                open: 0,
                ranked: 0,
                classes: 0,
                ranks: end,
                refusals: count,
                refused: None,
                dropped: None,
                members: 0,
                schemes: 0,
                agrees: end,
                split: None,
                left: false,
                waits: true,
                opaque: None,
                no_admitting: count,
                no_instance_at: count + 1,
                ambiguous: (count + 2, 2 * count + 1),
                own: (2 * count + 1, 2 * count + 1),
            },
            candidates: &candidates,
        };
        let mut settled = AskedBy(|index: u16| {
            let at = index.checked_sub(arriving)?;
            answers.get(usize::from(at))?.map(Answer::Verdict)
        });
        let runs = selection.runs(&mut settled);
        selection.asked().map(|(at, _)| runs.of(at)).collect()
    }
}

/// The head of a candidate kept alone is asked of it alone: left open beside as many open asks as
/// one completion answers, it leaves that candidate to a binding and no other.
#[test]
fn an_open_head_leaves_its_own_candidate_open_past_the_asks_a_completion_answers() {
    let alone = [Some(Verdict::Always), Some(Verdict::Never)];
    let runs = |arriving, retyped| {
        Use {
            arriving,
            count: 2,
            retyped,
        }
        .runs(&alone)
    };
    assert_eq!(runs(8, None), [None, Some(Run::Never)]);
    // One more open ask is past what a completion answers, which leaves every candidate open.
    assert_eq!(runs(9, None), [None, None]);
    // An ask the completion answered already settles the head: every argument arrives, so its
    // answer is no.
    assert_eq!(runs(8, Some(0)), [Some(Run::May), Some(Run::Never)]);
}

/// Three open verdicts of three answers each make 27 completions, which agree on the two
/// candidates always kept; a fourth makes 81, past what the pass reads.
#[test]
fn more_completions_than_the_pass_reads_leave_every_candidate_open() {
    let runs = |open: u16| {
        let mut answers = vec![Some(Verdict::Always), Some(Verdict::Always)];
        answers.extend((0..open).map(|_| None));
        Use {
            arriving: 0,
            count: 2 + open,
            retyped: None,
        }
        .runs(&answers)
    };
    let kept = [Some(Run::May), Some(Run::May)];
    assert_eq!(runs(3), [&kept[..], &[None; 3]].concat());
    assert_eq!(runs(4), [None; 6]);
}
