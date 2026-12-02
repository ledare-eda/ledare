// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! stored.rs's tests: what ngspice stores of a transient read from a later
//! time, and where it stores it whole.

use crate::stored::{Stored, keeps_storing, stored};

/// `stored` in a session whose startup file sets nothing that it reads.
fn plain(step_s: f64, stop_s: f64, max_step_s: Option<f64>, read_from_s: f64) -> Stored {
    stored(
        step_s,
        stop_s,
        max_step_s,
        Some(read_from_s),
        &["set ngbehavior=hsa".to_string()],
    )
}

/// What ngspice stores of a transient stored whole, stating `max_step_s`.
fn whole(max_step_s: Option<f64>) -> Stored {
    Stored {
        from_s: None,
        max_step_s,
    }
}

/// A transient read from a later time is stored from two of its greatest
/// steps before it, stating its greatest step: the step where it states
/// none and ngspice's default is the step.
#[test]
fn a_transient_is_stored_from_two_greatest_steps_before_its_reading() {
    assert_eq!(
        plain(1e-12, 20e-9, Some(5e-12), 10e-9),
        Stored {
            from_s: Some(10e-9 - 10e-12),
            max_step_s: Some(5e-12),
        }
    );
    assert_eq!(
        plain(10e-12, 20e-9, None, 10e-9),
        Stored {
            from_s: Some(10e-9 - 20e-12),
            max_step_s: Some(10e-12),
        }
    );
    // Just inside the range in which ngspice reads the numbers closely.
    assert!(plain(1e-249, 1e-240, None, 5e-241).from_s.is_some());
}

/// A transient is stored whole, its greatest step as it states it, where
/// it is read whole; where ngspice's default greatest step is a fiftieth of
/// it, or the step within rounding of that; where the margin reaches 0 or
/// is within ngspice's rounding of the time from which it is read; where
/// its stated greatest step isn't above 0; where its time from which it
/// stores would be within ngspice's rounding of its stop; and where a
/// number is one that ngspice reads far from what is written.
#[test]
fn a_transient_is_stored_whole_where_its_reading_isnt_sure() {
    let startup = ["set ngbehavior=hsa".to_string()];
    assert_eq!(
        stored(1e-12, 20e-9, Some(5e-12), None, &startup),
        whole(Some(5e-12))
    );
    assert_eq!(plain(1e-9, 20e-9, None, 10e-9), whole(None));
    assert_eq!(plain(0.4e-9, 20e-9, None, 10e-9), whole(None));
    assert_eq!(plain(1e-12, 20e-9, Some(5e-9), 10e-9), whole(Some(5e-9)));
    assert_eq!(plain(1e-12, 20e-9, Some(5e-12), 10e-12), whole(Some(5e-12)));
    assert_eq!(plain(1e-12, 20e-9, Some(5e-12), 0.0), whole(Some(5e-12)));
    assert_eq!(plain(1e-12, 20e-9, Some(1e-30), 10e-9), whole(Some(1e-30)));
    assert_eq!(plain(1e-12, 20e-9, Some(0.0), 10e-9), whole(Some(0.0)));
    assert_eq!(
        plain(1e-12, 20e-9, Some(-1e-12), 10e-9),
        whole(Some(-1e-12))
    );
    // A greatest step so small beside the stop that the time from which it
    // stores reads as the stop.
    assert_eq!(
        plain(1e-30, 1e-9, Some(1e-25), 9.999999999999999e-10),
        whole(Some(1e-25))
    );
    // A greatest step that ngspice reads as 0, and a step that it reads
    // above its reading of a fiftieth of the stop, near the ends of a
    // double's range; and a stop beyond it.
    assert_eq!(
        plain(
            1e-307,
            1e-305,
            Some(5.34874671009054e-310),
            9.001069749342018e-306
        ),
        whole(Some(5.34874671009054e-310))
    );
    assert_eq!(
        plain(9.999999979123458e-302, 5e-300, None, 2.5e-300),
        whole(None)
    );
    assert_eq!(plain(1e-12, 1e260, Some(5e-12), 1e259), whole(Some(5e-12)));
}

/// A transient is stored from before its reading under startup lines that
/// set `ngbehavior` alone, as the pinned PDKs' do, and whole under any other
/// line: one that sets a variable that changes what ngspice stores of it,
/// in any spelling by which ngspice reads its name, and one that Ledare
/// doesn't read.
#[test]
fn a_startup_line_but_ngbehavior_stores_it_whole() {
    for line in ["set ngbehavior=hsa", "set ngbehavior=kipsa2"] {
        assert!(keeps_storing(line), "{line}");
    }
    assert!(
        stored(10e-12, 20e-9, None, Some(10e-9), &[])
            .from_s
            .is_some()
    );
    for line in [
        "set interp",
        "set int\\erp",
        "set nostepsizelimit",
        "set nostep\\sizelimit",
        "SET NoStepSizeLimit",
        "set autostop",
        "set ngbehavior=hsa; set autostop",
        "set ngbehavior=hsa ",
        "set ngbehavior=",
        "set  ngbehavior=hsa",
        "SET NGBEHAVIOR=HSA",
        "set ngbehavior = hsa",
        "source other.spiceinit",
    ] {
        assert!(!keeps_storing(line), "{line}");
        let spiceinit = ["set ngbehavior=hsa".to_string(), line.to_string()];
        assert_eq!(
            stored(1e-12, 20e-9, Some(5e-12), Some(10e-9), &spiceinit),
            whole(Some(5e-12)),
            "{line}"
        );
        assert_eq!(
            stored(10e-12, 20e-9, None, Some(10e-9), &spiceinit),
            whole(None),
            "{line}"
        );
    }
}
