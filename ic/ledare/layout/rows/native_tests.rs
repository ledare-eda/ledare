//! What the Python tests, which test the assembly through rows/native.py,
//! don't reach: a tap row's rail on a matched group's net, which
//! native_test once called by its private name, a reach's words and rows
//! where two tap rows hold a row alike (their hold is taps_tests.rs's), and
//! the integer square root that a step's space reads.

use super::*;
use crate::fixtures::varied;

fn tech(name: &str) -> Tech {
    varied(name, |_| {})
}

#[test]
fn a_matched_net_s_rail_grows_only_as_far_as_its_first_vias_need() {
    // On gf180mcuD a tap's rail on a matched group's net holds as many rows
    // of a first via1's cuts at the figure as of another's: the least,
    // 0.38 um, grows to 0.50 um for one, a stated 0.9 um to 1.02 um for
    // two, and 1.1 um, which holds two already, stays; others stay as
    // stated, and sky130A, which holds no figure, never grows them.
    let gf = tech("gf180mcuD");
    for (stated, matched, drawn) in [
        (0, true, 500),
        (900, true, 1020),
        (1100, true, 1100),
        (0, false, 0),
        (900, false, 900),
    ] {
        assert_eq!(
            rail_width(&gf, stated, matched, 380),
            Ok(drawn),
            "{stated} {matched}"
        );
    }
    assert_eq!(rail_width(&tech("sky130A"), 0, true, 320), Ok(0));
}

#[test]
fn equally_near_tap_rows_hold_a_row_by_the_lower_whatever_its_name() {
    // The lower tap row, "z", which names would order after the upper,
    // "a", holds the row: its reach is from "z".
    let hold = Hold {
        row: 1,
        lower: 0,
        upper: 1,
        slack: 1234,
        taps: vec![0],
        limit: 6000,
    };
    let names: Vec<String> = ["z", "row", "a"].iter().map(|n| n.to_string()).collect();
    let found = reaches_of(&tech("sky130A"), &[hold], &[0, 2000, 4000], &names);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].lower.as_str(), found[0].upper.as_str()),
        ("z", "row")
    );
    assert_eq!(found[0].most, 2000 + 1234);
    assert_eq!(
        found[0].reason,
        "row row within sky130A's latch-up distance, 6 um, of tap row z: z and row at most \
         1.234 um further apart than at their least"
    );
}

#[test]
fn a_ceiling_square_root_is_exact() {
    for square in [0, 1, 2, 3, 4, 5, 15, 16, 17, 99, 100, 101] {
        let root = ceil_sqrt(square);
        assert!(root * root >= square && (root == 0 || (root - 1) * (root - 1) < square));
    }
    let big = i128::from(i64::MAX) * i128::from(i64::MAX);
    assert_eq!(ceil_sqrt(big), i128::from(i64::MAX));
    assert_eq!(ceil_sqrt(big + 1), i128::from(i64::MAX) + 1);
}
