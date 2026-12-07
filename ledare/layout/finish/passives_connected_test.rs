// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The passive devices' drawings connected as their nets say: the cases of
//! `ledare/layout/devices/passives_test.py` that held each drawing to
//! `connectivity.check`, ported to the crates (F-1b). Each draws the same
//! devices with the crate `devices`' `passives`, on each PDK the Python's
//! case drew them on, and finds no problem in the drawing's shapes through
//! the crate `connectivity`'s `check`, which the drawing program's finishing
//! runs. A test of finish/, since devices/, above it, can't depend on it.
//! The Python cases' other assertions stay in passives_test.py, as
//! `passives` stays.

use buffa::Message;
use devices::passives::{self, Capacitor, Diode, Drawing, Resistor};
use pdk_rust_proto::ledare::Pdk;
use tech::{LeastRows, Tech};

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

fn tech(name: &str) -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("the descriptor's rlocation path");
    let file =
        (runfiles.rlocation(&path)).unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor");
    Tech::new(Pdk::decode_from_slice(&bytes).expect("a descriptor"))
        .expect("the descriptor has layout rules")
}

/// What `connectivity::check` finds wrong with `drawing`'s shapes, with no
/// exports, as passives_test.py called `connectivity.check(drawing.shapes,
/// tech)`: each problem's kind and words.
fn problems(tech: &Tech, drawing: &Drawing) -> Vec<(&'static str, String)> {
    let shapes: Vec<spacing::Shape<'_>> = (drawing.shapes.iter())
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    (connectivity::check(&shapes, tech, &[])
        .expect("an answer")
        .into_iter())
    .map(|p| (p.kind, p.message))
    .collect()
}

/// passives_test.py's `_resistor`: a poly_high resistor `length` nm long, as
/// wide as its class fixes or at the least, of nets `a` and `b`, its body
/// on vss.
fn poly_high(tech: &Tech, length: i64, a: &str, b: &str, multiplier: i64) -> Resistor {
    let class = (tech.pdk().resistor_classes.iter())
        .find(|c| c.name == "poly_high")
        .expect("a poly_high class");
    let width = if class.fixed_width_nm != 0 {
        class.fixed_width_nm
    } else {
        class.min_width_nm
    };
    Resistor {
        a: a.into(),
        b: b.into(),
        body: "vss".into(),
        cell: class.cell.clone(),
        width,
        length,
        multiplier,
    }
}

/// passives_test.py's `_capacitor`: a mim capacitor `width` by `length` nm,
/// of nets top and bottom.
fn mim(tech: &Tech, width: i64, length: i64, multiplier: i64) -> Capacitor {
    let class = (tech.pdk().capacitor_classes.iter())
        .find(|c| c.name == "mim")
        .expect("a mim class");
    Capacitor {
        a: "top".into(),
        b: "bottom".into(),
        cell: class.cell.clone(),
        width,
        length,
        multiplier,
    }
}

/// `passives.resistors(tech, devices, flipped=flipped, tap="down")`, on a
/// `Tech` of no rows at their least, as passives_test.py's was.
fn resistors(tech: &Tech, devices: &[(String, Resistor)], flipped: &[&str]) -> Drawing {
    let flipped: Vec<String> = flipped.iter().map(|f| f.to_string()).collect();
    passives::resistors(
        tech,
        LeastRows::default(),
        devices,
        &flipped,
        &[],
        &[],
        "down",
    )
    .expect("a drawing")
}

#[test]
fn a_resistors_strip_heads_terminals_and_tap_connect() {
    // passives_test.py's ResistorsTest.test_strip_heads_terminals_and_tap.
    for pdk in PDKS {
        let tech = tech(pdk);
        let drawing = resistors(
            &tech,
            &[("R".into(), poly_high(&tech, 5000, "a", "b", 1))],
            &[],
        );
        assert_eq!(problems(&tech, &drawing), [], "{pdk}");
        let up = passives::resistors(
            &tech,
            LeastRows::default(),
            &[("R".into(), poly_high(&tech, 5000, "a", "b", 1))],
            &[],
            &[],
            &[],
            "up",
        )
        .expect("a drawing");
        assert_eq!(problems(&tech, &up), [], "{pdk} tap=up");
    }
}

#[test]
fn a_row_of_resistors_merged_and_flipped_connects() {
    // passives_test.py's ResistorsTest.test_row_merges_markers_and_flips.
    for pdk in PDKS {
        let tech = tech(pdk);
        let devices: Vec<(String, Resistor)> = (0..3)
            .map(|k| {
                (
                    format!("R{k}"),
                    poly_high(&tech, 5000, &format!("a{k}"), &format!("b{k}"), 1),
                )
            })
            .collect();
        let drawing = resistors(&tech, &devices, &["R1"]);
        assert_eq!(problems(&tech, &drawing), [], "{pdk}");
    }
}

#[test]
fn a_resistors_multiplier_strips_are_joined_and_connect() {
    // passives_test.py's ResistorsTest.test_multiplier_strips_are_joined.
    for pdk in PDKS {
        let tech = tech(pdk);
        let drawing = resistors(
            &tech,
            &[("R".into(), poly_high(&tech, 5000, "a", "b", 2))],
            &[],
        );
        assert_eq!(problems(&tech, &drawing), [], "{pdk}");
    }
}

#[test]
fn a_capacitors_plate_and_terminals_connect() {
    // passives_test.py's CapacitorTest.test_plate_and_terminals.
    for pdk in PDKS {
        let tech = tech(pdk);
        let drawing = passives::capacitor(&tech, "C", &mim(&tech, 10_000, 8_000, 1), "right")
            .expect("a drawing");
        assert_eq!(problems(&tech, &drawing), [], "{pdk}");
    }
}

#[test]
fn a_multiplier_on_a_shared_bottom_plate_connects() {
    // passives_test.py's CapacitorTest.test_multiplier_shares_the_bottom_plate.
    for pdk in PDKS {
        let tech = tech(pdk);
        let drawing = passives::capacitor(&tech, "C", &mim(&tech, 5_000, 5_000, 2), "right")
            .expect("a drawing");
        assert_eq!(problems(&tech, &drawing), [], "{pdk}");
    }
}

#[test]
fn a_unit_on_a_bottom_plate_of_its_own_connects() {
    // passives_test.py's CapacitorTest.test_unit_on_a_bottom_plate_of_its_own.
    for pdk in PDKS {
        let tech = tech(pdk);
        let drawing =
            passives::capacitor_unit(&tech, "C", &mim(&tech, 6_000, 5_000, 4)).expect("a drawing");
        assert_eq!(problems(&tech, &drawing), [], "{pdk}");
    }
}

#[test]
fn each_top_plate_marked_along_its_length_connects() {
    // passives_test.py's CapacitorTest.test_each_top_plate_marks_its_length:
    // on each PDK whose first capacitor's rules have a length marker, which
    // gf180mcuD's do, a multiplier of 3 with its contacts on the right and on
    // the left, and as a unit.
    let mut marked = Vec::new();
    for pdk in PDKS {
        let tech = tech(pdk);
        if tech.pdk().layout.capacitors[0]
            .length_marker
            .as_option()
            .is_none()
        {
            continue;
        }
        let device = mim(&tech, 10_000, 8_000, 3);
        for (kind, drawing) in [
            ("right", passives::capacitor(&tech, "C", &device, "right")),
            ("left", passives::capacitor(&tech, "C", &device, "left")),
            ("unit", passives::capacitor_unit(&tech, "C", &device)),
        ] {
            let drawing = drawing.expect("a drawing");
            assert_eq!(problems(&tech, &drawing), [], "{pdk} {kind}");
        }
        marked.push(pdk);
    }
    assert!(marked.contains(&"gf180mcuD"), "{marked:?}");
}

#[test]
fn every_diode_class_connects() {
    // passives_test.py's DiodeTest.test_diffusion_marker_tap_and_terminals:
    // each diode class of each PDK, 2000 by 1000 nm, of anode an and cathode
    // ca.
    for pdk in PDKS {
        let tech = tech(pdk);
        for class in &tech.pdk().diode_classes {
            let device = Diode {
                a: "an".into(),
                c: "ca".into(),
                cell: class.cell.clone(),
                width: 2000,
                length: 1000,
            };
            let drawing =
                passives::diode(&tech, LeastRows::default(), "D", &device).expect("a drawing");
            assert_eq!(problems(&tech, &drawing), [], "{pdk} {}", class.name);
        }
    }
}
