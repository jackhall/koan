//! The narrowing law: the load's narrowing of a keyworded use, and its refusal of one, stand for
//! what selection over the use's full candidate list does at the call. Each drawn
//! [`Dispatched`](super::generate::Dispatched) program is run as loaded and again under
//! [`unnarrowed`], which leaves every use whole and refuses none. A frame's instance refuses as
//! the load does under its binding.

use proptest::prelude::*;

use super::super::walk::unnarrowed;
use super::generate::dispatched;
use super::run;

proptest! {
    #![proptest_config(ProptestConfig {
        cases: crate::tests::case_share(1, 4),
        ..ProptestConfig::default()
    })]

    /// Static narrowing is transparent: a call over a narrowed candidate list runs what selection
    /// over the full list would, and a use the load, or a frame's binding, refuses faults at every
    /// call within its arguments' static types. Over a union the static type decides, whichever
    /// member the value carries: a candidate taking some members alone is dropped, so the two may
    /// run different candidates, and the narrowed call never faults; candidates taking every member
    /// may tie, which the load refuses, as may those the static type drops, at the call unnarrowed.
    #[test]
    fn static_narrowing_is_transparent(program in dispatched()) {
        let rendered = program.render();
        let narrowed = run(&rendered.source);
        let whole = unnarrowed(|| run(&rendered.source));
        let framed = narrowed.starts_with(&format!("error: {}: ", rendered.use_at));
        if !narrowed.starts_with("load: ") && !framed {
            let faults = |ran: &str| ran.starts_with("error: ");
            // The full list may tie among candidates the static type drops.
            let selects = !faults(&whole) || whole.contains("ambiguous call of");
            prop_assert!(
                narrowed == whole || rendered.over_union && !faults(&narrowed) && selects,
                "narrowed ran {}, whole {}, in\n{}",
                narrowed,
                whole,
                rendered.source
            );
        } else {
            prop_assert!(
                framed || narrowed.starts_with(&format!("load: {}: ", rendered.use_at)),
                "refused away from the use: {}\nin\n{}",
                narrowed,
                rendered.source
            );
            let message = whole.split("\n  in ").next().unwrap_or_default();
            let faults = whole.starts_with("error: ") && !message.contains('\n');
            // The candidates taking the whole union may tie where one taking a member alone, which
            // the static type drops, ranks first at the value carried.
            let tied = rendered.over_union && narrowed.contains("ambiguous call of");
            prop_assert!(
                faults || tied,
                "{} unnarrowed ran {:?}\nin\n{}",
                narrowed,
                whole,
                rendered.source
            );
        }
    }
    /// The door law over drawn overloads: no rigid fact or point the load left reaches the run's
    /// door.
    #[test]
    fn the_door_never_yields_rigid_at_the_run(program in dispatched()) {
        crate::scope::RIGID_AT_RUN.with(|count| count.set(0));
        let rendered = program.render();
        let _ = run(&rendered.source);
        prop_assert_eq!(
            crate::scope::RIGID_AT_RUN.with(std::cell::Cell::get),
            0,
            "in\n{}",
            rendered.source
        );
    }
}
