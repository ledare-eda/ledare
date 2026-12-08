// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The U-shaped diffusion's check on cells drawn with the rows on both PDKs
//! and on rectangles drawn by hand (u_shaped_diffusion_fixtures.py), read as
//! the sign-off program reads them (`signoff_cells::Cells`), each finding
//! whole by gf180mcuD's SH.6, as the Python's were held to the program's: a
//! dummy switch narrower than the switches on both sides of it draws a U,
//! turned up and down, named by the dummy on its floor; a step between two
//! widths draws none; rectangles of a U named by their net, a ring none, a
//! ring's outline its U, its hole ignored; items in their order; the pieces
//! that the check holds; and the program's reports of the rows by each PDK's
//! answer, as the Python's report test read them. Their part that the check
//! writes is the golden test's
//! (testdata/u_shaped_diffusion_reports_golden.txtpb).

use geometry::Rect;
use pdk_rust_proto::ledare::Unchecked;
use report_rust_proto::ledare::SignoffFinding;
use signoff_fixtures::{cells, descriptor, own, report, signoff};
use signoff_rust_proto::ledare::{UShapedDiffusion, u_shaped_diffusion as answer};
use u_shaped_diffusion::{U, us};

const PACKAGE: &str = "ledare/signoff/u_shaped_diffusion";
const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];
const HAZARD: &str = "u_shaped_diffusion";

/// gf180mcuD's answer, by SH.6.
fn sh6() -> UShapedDiffusion {
    signoff(PACKAGE, "gf180mcuD")
        .u_shaped_diffusion
        .as_option()
        .cloned()
        .expect("SH.6")
}

/// The Us of the outline of `fixture`'s own COMP, its diffusion and taps.
fn us_of(fixture: &str) -> Vec<U> {
    let comp: Vec<Rect> = own(PACKAGE, fixture)
        .into_iter()
        .filter(|s| s.layer == "diff" || s.layer == "tap")
        .map(|s| s.rect)
        .collect();
    us(&comp)
}

/// `fixture`'s findings whole (`placed`).
fn found_whole(fixture: &str, hazard: &UShapedDiffusion) -> Vec<SignoffFinding> {
    cells(PACKAGE, fixture)
        .u_shaped_diffusion(hazard)
        .unwrap_or_else(|e| panic!("{fixture}: {e:?}"))
}

/// `fixture`'s findings but where they are, their point, devices and nets,
/// which `each_finding_is_at_its_first_us_floor` holds.
fn found(fixture: &str, hazard: &UShapedDiffusion) -> Vec<SignoffFinding> {
    found_whole(fixture, hazard)
        .into_iter()
        .map(|f| SignoffFinding {
            x_um: None,
            y_um: None,
            devices: Vec::new(),
            nets: Vec::new(),
            ..f
        })
        .collect()
}

/// Where each finding of `fixture` is: its point, in um, its devices and
/// its nets.
type Placed = ((Option<f64>, Option<f64>), Vec<String>, Vec<String>);
fn placed(fixture: &str) -> Vec<Placed> {
    found_whole(fixture, &sh6())
        .into_iter()
        .map(|f| ((f.x_um, f.y_um), f.devices, f.nets))
        .collect()
}

/// The middle of `u`'s floor, in um.
fn floor_middle(u: &U) -> (Option<f64>, Option<f64>) {
    let middle = |a: i64, b: i64| Some((a + b) as f64 / 2000.0);
    (middle(u.start.0, u.end.0), middle(u.start.1, u.end.1))
}

fn items(found: &[SignoffFinding]) -> Vec<(&str, f64)> {
    found.iter().map(|f| (f.item.as_str(), f.value)).collect()
}

/// The whole finding of SH.6 of `item`'s Us, each its mouth and its walls'
/// depths, in um, as the check words them.
fn finding(item: &str, us: &[(&str, &str, &str)]) -> SignoffFinding {
    let words: Vec<String> = us
        .iter()
        .map(|(mouth, a, b)| format!("a mouth {mouth} um wide between walls {a} and {b} um deep"))
        .collect();
    let described = match us.len() {
        1 => format!("a U of COMP with {}", words[0]),
        count => format!("{count} Us of COMP, with {}", words.join("; ")),
    };
    SignoffFinding {
        hazard: HAZARD.to_string(),
        item: item.to_string(),
        value: us.len() as f64,
        unit: "U".to_string(),
        source: sh6().source,
        guideline: true,
        context: format!(
            "{described}, {item}'s diffusion narrower than its neighbours' on both sides; SH.6 \
             advises against U-shaped COMP"
        ),
        ..Default::default()
    }
}

/// MD1 between M1 and M2, a "~" on each side: one U, its floor MD1's
/// diffusion, its mouth wider than the least gate, as wide as MD1's gate
/// and the regions either side of it, its walls half a micron, the widths'
/// difference.
#[test]
fn a_narrower_group_between_two_draws_a_u() {
    let rule = sh6();
    assert!(!rule.source.is_empty());
    for (pdk, mouth) in [("gf180mcuD", "0.5"), ("sky130A", "0.4")] {
        for way in ["up", "down"] {
            let fixture = format!("rows_u_{way}_{pdk}");
            let found_us = us_of(&fixture);
            assert_eq!(found_us.len(), 1, "{fixture}");
            assert_eq!(found_us[0].walls, (500, 500));
            let least = descriptor(PACKAGE, &fixture)
                .device_classes
                .iter()
                .find(|c| c.name == "core")
                .and_then(|c| c.nmos.as_option().map(|m| m.min_length_nm))
                .expect("the core class");
            assert!(found_us[0].mouth() > i128::from(least), "{fixture}");
            assert_eq!(
                found(&fixture, &rule),
                [finding("MD1", &[(mouth, "0.5", "0.5")])],
                "{fixture}"
            );
        }
    }
}

#[test]
fn a_step_between_two_widths_draws_none() {
    for pdk in PDKS {
        let fixture = format!("rows_step_{pdk}");
        assert_eq!(us_of(&fixture), Vec::new(), "{fixture}");
        assert_eq!(found(&fixture, &sh6()), Vec::new(), "{fixture}");
    }
}

/// A U of three rectangles on a net, its walls 600 and 200 nm deep, named
/// by the net, as no gate stands on its floor; the same closed into a ring,
/// none; an L, none.
#[test]
fn rectangles_drawn_by_hand() {
    let u = us_of("hand_u_gf180mcuD");
    assert_eq!(u.len(), 1);
    assert_eq!(u[0].walls, (600, 200));
    assert_eq!(u[0].mouth(), 1000);
    assert_eq!(
        found("hand_u_gf180mcuD", &sh6()),
        [finding("n", &[("1", "0.6", "0.2")])]
    );
    for fixture in ["hand_ring_gf180mcuD", "hand_letter_gf180mcuD"] {
        assert_eq!(us_of(fixture), Vec::new(), "{fixture}");
        assert_eq!(found(fixture, &sh6()), Vec::new(), "{fixture}");
    }
}

/// A ring of taps, its hole 1 um square, and on the outside of its top a
/// notch 1 um wide and 0.2 um deep: the U of the outline, the hole ignored
/// on its own.
#[test]
fn a_hole_hides_no_u_of_the_outline() {
    let u = us_of("hand_hole_gf180mcuD");
    assert_eq!(u.len(), 1);
    assert_eq!((u[0].mouth(), u[0].walls), (1000, (200, 200)));
    assert_eq!(
        found("hand_hole_gf180mcuD", &sh6()),
        [finding("n", &[("1", "0.2", "0.2")])]
    );
}

/// Two Us on one net, each named by it, are one finding of two Us, which
/// the sign-off test's decline pins (u_shaped_diffusion_verdicts_test.rs).
#[test]
fn us_on_one_net_are_one_finding() {
    let u = ("1", "0.2", "0.2");
    assert_eq!(found("hand_one_gf180mcuD", &sh6()), [finding("n", &[u])]);
    assert_eq!(found("hand_two_gf180mcuD", &sh6()), [finding("n", &[u, u])]);
    assert_eq!(items(&found("hand_two_gf180mcuD", &sh6())), [("n", 2.0)]);
}

/// Three Us of one count each, on nets drawn z, a and aa: their findings
/// come a, aa, z, as the Python ordered its items (commit 4eb6293ae).
#[test]
fn the_items_come_in_order() {
    let u = ("1", "0.2", "0.2");
    assert_eq!(
        found("hand_order_gf180mcuD", &sh6()),
        [finding("a", &[u]), finding("aa", &[u]), finding("z", &[u])]
    );
}

/// Each finding is at the middle of its first U's floor, the first by its
/// start, in the top cell's frame, and of the devices whose gates stand on
/// its floor, or, where none does, of the nets there, as its item names
/// them.
#[test]
fn each_finding_is_at_its_first_us_floor() {
    for pdk in PDKS {
        for way in ["up", "down"] {
            let fixture = format!("rows_u_{way}_{pdk}");
            if found_whole(&fixture, &sh6()).is_empty() {
                continue;
            }
            let u = &us_of(&fixture)[0];
            assert_eq!(
                placed(&fixture),
                [(floor_middle(u), vec!["MD1".to_owned()], Vec::new())],
                "{fixture}"
            );
        }
    }
    let u = &us_of("hand_u_gf180mcuD")[0];
    assert_eq!(
        placed("hand_u_gf180mcuD"),
        [(floor_middle(u), Vec::new(), vec!["n".to_owned()])]
    );
    let two = us_of("hand_two_gf180mcuD");
    assert_eq!(two.len(), 2);
    assert_eq!(
        placed("hand_two_gf180mcuD"),
        [(floor_middle(&two[0]), Vec::new(), vec!["n".to_owned()])]
    );
    let nets: Vec<Vec<String>> = placed("hand_order_gf180mcuD")
        .into_iter()
        .map(|(_, devices, nets)| {
            assert!(devices.is_empty());
            nets
        })
        .collect();
    assert_eq!(nets, [["a"], ["aa"], ["z"]].map(|n| vec![n[0].to_owned()]));
}

/// The pieces of the top's own COMP that the check holds, as the Python's
/// held them: a U, and a ring, each one piece; the rows, turned up or down,
/// two; the step, three.
#[test]
fn the_pieces_held() {
    for fixture in ["hand_u_gf180mcuD", "hand_ring_gf180mcuD"] {
        assert_eq!(cells(PACKAGE, fixture).u_shaped_held(), 1, "{fixture}");
    }
    for pdk in PDKS {
        for (rows, pieces) in [("rows_u_up", 2), ("rows_u_down", 2), ("rows_step", 3)] {
            let fixture = format!("{rows}_{pdk}");
            assert_eq!(
                cells(PACKAGE, &fixture).u_shaped_held(),
                pieces,
                "{fixture}"
            );
        }
    }
}

/// gf180mcuD answers it by SH.6, which the sign-off checks' action runs;
/// sky130A unchecked, which it lists without a finding; an unchecked answer
/// finds nothing.
#[test]
fn it_runs_by_the_pdks_answer() {
    for pdk in PDKS {
        let found = report(PACKAGE, &format!("rows_u_up_{pdk}"));
        let held: Vec<&str> = found
            .findings
            .iter()
            .filter(|f| f.hazard == HAZARD)
            .map(|f| f.item.as_str())
            .collect();
        let rule = signoff(PACKAGE, pdk)
            .u_shaped_diffusion
            .as_option()
            .cloned()
            .unwrap_or_default();
        if matches!(rule.answer, Some(answer::Answer::Limits(_))) {
            assert!(found.checked.iter().any(|h| h == HAZARD), "{pdk}");
            assert_eq!(held, ["MD1"], "{pdk}");
        } else {
            assert!(held.is_empty(), "{pdk}");
            assert!(found.unchecked.iter().any(|u| u.hazard == HAZARD), "{pdk}");
        }
    }
    assert!(matches!(sh6().answer, Some(answer::Answer::Limits(_))));
    let unchecked = UShapedDiffusion {
        answer: Some(answer::Answer::Unchecked(Box::new(Unchecked {
            reason: "a test's".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(found("rows_u_up_gf180mcuD", &unchecked), Vec::new());
}

/// Narrow 220 nm flared devices on gf180mcuD produce exact SH.6 U findings:
/// - 3-finger contacted `M1`: item `"M1"`, value = 3, `devices = ["M1"]`,
///   mouth = 0.5 um (`280 + 2 * 110 nm`), walls = 0.14 um (`360 - 220 nm`),
///   placed at the first finger's channel top.
/// - Adjacent narrow fingers joined by a bare uncontacted region (`M1 M2`):
///   one combined U with item `"M1/M2"`, value = 1, `devices = ["M1", "M2"]`.
/// - Generated row dummies (`dummies = 1`): exact item `"M1"` (value = 2,
///   `devices = ["M1"]`) plus `"dummy1"` (value = 2, `devices = []`,
///   `nets = []`).
#[test]
fn narrow_flared_devices_bare_joins_and_generated_dummies_report_exact_sh6_us() {
    let rule = sh6();

    // 1. Standalone 3-finger 220 nm contacted flared device.
    let dev_us = us_of("flared_device_gf180mcuD");
    assert_eq!(dev_us.len(), 3);
    for u in &dev_us {
        assert_eq!(u.mouth(), 500);
        assert_eq!(u.walls, (140, 140));
    }
    let u = ("0.5", "0.14", "0.14");
    assert_eq!(
        found("flared_device_gf180mcuD", &rule),
        [finding("M1", &[u, u, u])]
    );
    assert_eq!(
        placed("flared_device_gf180mcuD"),
        [(floor_middle(&dev_us[0]), vec!["M1".to_owned()], Vec::new())]
    );

    // 2. Two 220 nm fingers joined by a bare uncontacted region -> 1 combined U.
    let bare_us = us_of("flared_bare_gf180mcuD");
    assert_eq!(bare_us.len(), 1);
    assert_eq!(bare_us[0].walls, (140, 140));
    let bare_whole = found_whole("flared_bare_gf180mcuD", &rule);
    assert_eq!(bare_whole.len(), 1);
    assert_eq!(bare_whole[0].item, "M1/M2");
    assert_eq!(bare_whole[0].value, 1.0);
    assert_eq!(bare_whole[0].devices, ["M1", "M2"]);
    assert!(bare_whole[0].nets.is_empty());

    // 3. Narrow 220 nm 2-finger device with generated dummies (`dummies = 1`).
    let dummy_whole = found_whole("flared_dummies_gf180mcuD", &rule);
    let summary: Vec<(&str, f64, Vec<&str>, Vec<&str>)> = dummy_whole
        .iter()
        .map(|f| {
            (
                f.item.as_str(),
                f.value,
                f.devices.iter().map(String::as_str).collect(),
                f.nets.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("M1", 2.0, vec!["M1"], vec![]),
            ("dummy1", 2.0, vec![], vec![]),
        ]
    );
    assert_eq!(
        found("flared_dummies_gf180mcuD", &rule),
        [finding("M1", &[u, u]), finding("dummy1", &[u, u])]
    );
}
