//! The tap contacts' regions, their names, their findings' words and the
//! ranking, on drawings and fingers made up for them. tap_contacts_test
//! holds the rest, through the binding, on cells that the layout draws.

use signoff_rust_proto::ledare::TapContactArea;

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

/// A finger, its region the well that holds its channel among `wells()`'s,
/// as the cell's `Distances.region` reads it, or the substrate.
fn finger(path: &str, device: &str, channel: Rect) -> Finger {
    Finger {
        path: path.to_owned(),
        device: device.to_owned(),
        channel,
        region: region(&channel),
    }
}

fn region(r: &Rect) -> Option<usize> {
    let (x, y) = ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
    wells()
        .iter()
        .position(|w| w.x0 <= x && x <= w.x1 && w.y0 <= y && y <= w.y1)
}

fn hazard(fraction: f64) -> TapContacts {
    TapContacts {
        answer: Some(Answer::Limits(Box::new(TapContactArea {
            at_least_fraction: fraction,
            ..Default::default()
        }))),
        source: "manual".to_owned(),
        guideline: true,
        ..Default::default()
    }
}

/// Two n-wells side by side, apart, each with a tap's contact, and a
/// substrate contact; M1's fingers in both wells, M2's in the first, M3's
/// outside them.
fn wells() -> Vec<Rect> {
    vec![rect(0, 0, 10_000, 10_000), rect(20_000, 0, 30_000, 10_000)]
}

fn drawing() -> Vec<(Rect, Option<usize>)> {
    [
        rect(1000, 1000, 1200, 1200),
        rect(21_000, 1000, 21_200, 1200),
        rect(40_000, 1000, 40_200, 1200),
    ]
    .into_iter()
    .map(|c| (c, region(&c)))
    .collect()
}

fn fingers() -> Vec<Finger> {
    vec![
        finger("", "M2", rect(2000, 2000, 3000, 2500)),
        finger("", "M1", rect(4000, 2000, 5000, 2500)),
        finger("", "M1", rect(22_000, 3000, 23_000, 3500)),
        finger("X1", "M3", rect(42_000, 2000, 43_000, 2500)),
    ]
}

#[test]
fn every_region_by_its_first_device() {
    let found = findings(
        &fingers(),
        &drawing(),
        &hazard(0.03),
        true,
        &signoff_items::Ascii,
    )
    .unwrap();
    let items: Vec<&str> = found.iter().map(|f| f.item.as_str()).collect();
    // The first well holds two channels against one contact, the second
    // and the substrate one each: worst first, then by item.
    assert_eq!(
        items,
        [
            "n-well of M1 (1 of 2)",
            "n-well of M1 (2 of 2)",
            "substrate"
        ]
    );
    let first = &found[0];
    assert_eq!(
        first.context,
        "1 contact of 0.04 um^2 on its taps, against 1 um^2 of channels"
    );
    assert!((first.value - 4.0).abs() < 1e-9);
    assert!((first.limit - 3.0).abs() < 1e-12);
    assert!((first.ratio - 0.75).abs() < 1e-9);
    assert_eq!((first.x_um, first.y_um), (Some(3.5), Some(2.25)));
    assert!(first.at_least && first.guideline);
    assert_eq!((found[2].x_um, found[2].y_um), (None, None));
}

/// Of devices alike in the natural order, "M1" and "M01", the first by
/// name, where the Python took a set's first.
#[test]
fn of_first_devices_alike_the_first_by_name() {
    let one = vec![
        finger("", "M1", rect(2000, 2000, 3000, 2500)),
        finger("", "M01", rect(4000, 2000, 5000, 2500)),
    ];
    let found = findings(&one, &drawing(), &hazard(0.03), true, &signoff_items::Ascii).unwrap();
    assert_eq!(found[0].item, "n-well of M01");
}

#[test]
fn those_that_fall_short_or_the_nearest() {
    // At 10 %, every region falls short; at 3 %, none does, and the
    // nearest alone is reported.
    let found = findings(
        &fingers(),
        &drawing(),
        &hazard(0.1),
        false,
        &signoff_items::Ascii,
    )
    .unwrap();
    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|f| f.ratio >= 1.0));
    let found = findings(
        &fingers(),
        &drawing(),
        &hazard(0.03),
        false,
        &signoff_items::Ascii,
    )
    .unwrap();
    let items: Vec<&str> = found.iter().map(|f| f.item.as_str()).collect();
    assert_eq!(items, ["n-well of M1 (1 of 2)"]);
    assert!(found[0].ratio < 1.0);
    assert_eq!(
        findings(
            &fingers(),
            &drawing(),
            &TapContacts::default(),
            false,
            &signoff_items::Ascii
        )
        .unwrap(),
        vec![]
    );
    assert_eq!(
        findings(&[], &drawing(), &hazard(0.03), false, &signoff_items::Ascii).unwrap(),
        vec![]
    );
}

/// Python's limit of an int's digits, 4300.
struct Limited;

impl Digits for Limited {
    fn decimal(&self, _: char) -> Option<u8> {
        None
    }

    fn digit(&self, _: char) -> bool {
        false
    }

    fn max_digits(&self) -> usize {
        4300
    }
}

/// A device's name with a run of digits longer than Python reads as an
/// int: the digits, where the Python's order of names raised a
/// `ValueError`.
#[test]
fn a_run_of_digits_past_pythons_limit() {
    let long = format!("M{}", "1".repeat(4301));
    let one = [finger("", &long, rect(2000, 2000, 3000, 2500))];
    assert_eq!(
        findings(&one, &drawing(), &hazard(0.03), true, &Limited),
        Err(NotAnInt("1".repeat(4301)))
    );
    assert_eq!(
        findings(&one, &drawing(), &hazard(0.03), true, &signoff_items::Ascii).map(|f| f.len()),
        Ok(1)
    );
}

/// A region with channels and no tap: its ratio infinite, its contacts
/// none.
#[test]
fn a_region_without_a_tap() {
    let found = findings(
        &fingers()[..1],
        &[],
        &hazard(0.03),
        false,
        &signoff_items::Ascii,
    )
    .unwrap();
    assert_eq!(found[0].ratio, f64::INFINITY);
    assert_eq!(
        found[0].context,
        "0 contacts of 0 um^2 on its taps, against 0.5 um^2 of channels"
    );
}

/// A channel of 2^63 nm^2 against a contact of 1, whose area past 64 bits
/// is held exact, its ratio Python's of its ints; and three channels of
/// (2^64 - 1)^2 nm^2 each, whose sum is past 128.
#[test]
fn areas_past_64_and_128_bits() {
    let contact = [(rect(0, 0, 1, 1), None)];
    let wide = [Finger {
        path: String::new(),
        device: "M1".to_owned(),
        channel: rect(i64::MIN, 0, 0, 1),
        region: None,
    }];
    let found = findings(&wide, &contact, &hazard(0.03), true, &signoff_items::Ascii).unwrap();
    assert_eq!(found[0].ratio, 2.767_011_611_056_432_6e17);
    let huge: Vec<Finger> = (0..3)
        .map(|_| Finger {
            path: String::new(),
            device: "M1".to_owned(),
            channel: rect(i64::MIN, i64::MIN, i64::MAX, i64::MAX),
            region: None,
        })
        .collect();
    let found = findings(&huge, &contact, &hazard(0.03), true, &signoff_items::Ascii).unwrap();
    assert_eq!(found[0].value, 9.795_786_256_852_395e-38);
    assert!(
        found[0]
            .context
            .ends_with("against 1.021e+33 um^2 of channels"),
        "{}",
        found[0].context
    );
}

/// Python's int division and float of an int, correctly rounded.
#[test]
fn python_s_int_arithmetic() {
    let two = BigUint::from(2u8);
    let n = two.pow(190) + 1u8;
    let d = BigUint::from(3u8).pow(100);
    assert_eq!(divided(&n, &d), 3_044_904_697.468_693_3);
    let n = two.pow(129) + two.pow(76) + 1u8;
    assert_eq!(to_f64(&n), 6.805_647_338_418_771e38);
    assert_eq!(divided(&BigUint::from(1u8), &BigUint::from(3u8)), 1.0 / 3.0);
}
