// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::model;
use circuit_cards_testing::cards;

#[test]
fn two_plates_share_the_driving_point_loss() {
    // A mutual of 1, plus shunts of 1 and 3. Driving a dissipates in
    // both branches, so its effective resistance is 2 + 8/4 = 4 ohms.
    let result = model(
        &["a".into(), "b".into()],
        "ref",
        &[vec![2.0, -1.0], vec![-1.0, 4.0]],
        &[4.0, 8.125],
    )
    .unwrap();
    assert_eq!(
        result,
        cards("R0 a a.rc 2.0\nR1 b b.rc 8.0\nC2 a.rc ref 1.0\nC3 b.rc ref 3.0\nC4 b.rc a.rc 1.0")
    );
}

#[test]
fn no_loss_needs_no_internal_node() {
    let result = model(&["a".into()], "ref", &[vec![1e-12]], &[0.0]).unwrap();
    assert_eq!(result, cards("C0 a ref 1e-12"));
}

#[test]
fn refuses_a_non_unique_split_and_negative_series_resistance() {
    let ports = ["a".into(), "b".into()];
    assert!(
        model(
            &ports,
            "ref",
            &[vec![1.0, -1.0], vec![-1.0, 1.0]],
            &[2.0, 2.0]
        )
        .unwrap_err()
        .contains("independently")
    );
    assert!(
        model(
            &ports,
            "ref",
            &[vec![2.0, -1.0], vec![-1.0, 2.0]],
            &[1.0, 8.0]
        )
        .unwrap_err()
        .contains("cannot realize")
    );
}

#[test]
fn invalid_measurements_and_names_are_rejected() {
    let ports = ["a".into(), "b".into()];
    let c = [vec![2.0, -1.0], vec![-1.0, 4.0]];
    let r = [4.0, 8.125];
    for wrong in [
        [vec![2.0], vec![-1.0, 4.0]],
        [vec![2.0, -1.0], vec![-1.1, 4.0]],
        [vec![2.0, 1.0], vec![1.0, 4.0]],
        [vec![2.0, -3.0], vec![-3.0, 4.0]],
        [vec![f64::NAN, -1.0], vec![-1.0, 4.0]],
    ] {
        assert!(model(&ports, "ref", &wrong, &r).is_err());
    }
    assert!(model(&ports, "A", &c, &r).is_err());
    assert!(model(&ports, "b.RC", &c, &r).is_err());
    assert!(model(&ports, "ref", &c, &[2.0, f64::INFINITY]).is_err());
    assert!(model(&ports, "ref", &c, &[]).is_err());
    assert!(model(&["a".into()], "ref", &[vec![1.0]], &[1e-4]).is_err());
}
