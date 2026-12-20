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
fn reciprocal_noise_on_uncoupled_plates_does_not_create_a_card() {
    let ports = ["a".into(), "b".into()];
    for (a, b) in [(1e-28, -1e-28), (0.0, -1e-28), (-1e-110, -1e-110)] {
        let c = [vec![1e-15, a], vec![b, 1e-12]];
        let result = model(&ports, "ref", &c, &[0.0, 0.0]).unwrap();
        assert_eq!(result, cards("C0 a ref 1e-15\nC1 b ref 1e-12"));
    }

    // Significant for the smaller plate, even if negligible for the larger.
    let c = [vec![1e-15, -1e-25], vec![-1e-25, 1e-12]];
    let result = model(&ports, "ref", &c, &[0.0, 0.0]).unwrap();
    assert_eq!(result.cards.len(), 3);
}

#[test]
fn a_lossless_plate_can_drive_a_lossy_neighbour() {
    let result = model(
        &["a".into(), "b".into()],
        "ref",
        &[vec![3.0, -1.0], vec![-1.0, 3.0]],
        &[1.0, 9.0],
    )
    .unwrap();
    let resistor = &result.cards[0];
    assert_eq!(resistor.name, "R0");
    assert_eq!(circuit_cards::nets(resistor), ["b", "b.rc"]);
    let value = circuit_cards::value(resistor).unwrap();
    assert!((circuit_cards::number(value, 0).unwrap() - 9.0).abs() < 1e-12);
    assert_eq!(
        result.cards[1..],
        cards("C1 a ref 2.0\nC2 b.rc ref 2.0\nC3 b.rc a 1.0").cards
    );
}

#[test]
fn shunt_roundoff_cannot_resolve_a_floating_pair() {
    for mutual in [1.0 - 5e-13, 1.0 + 5e-13] {
        let c = [vec![1.0, -mutual], vec![-mutual, 1.0]];
        let err = model(&["a".into(), "b".into()], "ref", &c, &[2.0, 2.0]).unwrap_err();
        assert!(err.contains("independently"), "{err}");
    }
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
