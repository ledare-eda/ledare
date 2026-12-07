// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds `dut_places::drawn` and `dut_places::attach` in Rust to
//! `ledare/layout/places.py` on the live drawn cells of
//! `//blocks/ota:ota_low_offset` (gf180mcuD and sky130A), checking exact
//! IEEE-754 float bits, serialized `ledare.sim.Places` bytes, and the quad
//! centroid invariant checked by `blocks/ota/ota_gradient_test.py`.

use std::collections::BTreeMap;
use std::fs;

use buffa::Message;
use cell_tree::Tree;
use dut_places::{Place, attach, drawn, places_proto};
use places_fixtures_rust_proto::ledare::dut::places_fixtures::{FixtureSuite, Outcome};

fn load_suite() -> FixtureSuite {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let rlocation = std::env::var("OTA_PLACES_FIXTURES").expect("OTA_PLACES_FIXTURES env");
    let path = runfiles::rlocation!(r, &rlocation).expect("locate suite");
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    FixtureSuite::decode_from_slice(&bytes).expect("decode FixtureSuite")
}

fn assert_places_equal(case: &str, actual: &[Place], expected: &Outcome) {
    assert_eq!(
        actual.len(),
        expected.places.len(),
        "{case}: places length mismatch"
    );
    for (idx, (a, e)) in actual.iter().zip(&expected.places).enumerate() {
        assert_eq!(a.device, e.device, "{case}[{idx}].device");
        assert_eq!(a.polarity.as_str(), e.polarity, "{case}[{idx}].polarity");
        assert_eq!(
            a.x.to_bits(),
            e.x.to_bits(),
            "{case}[{idx}].x: actual={} expected={}",
            a.x,
            e.x
        );
        assert_eq!(
            a.y.to_bits(),
            e.y.to_bits(),
            "{case}[{idx}].y: actual={} expected={}",
            a.y,
            e.y
        );
        assert_eq!(a.instance, e.instance, "{case}[{idx}].instance");
    }
    assert!(expected.has_places_proto, "{case}: missing places_proto");
    let encoded = places_proto(actual).encode_to_vec();
    assert_eq!(
        encoded, expected.places_proto,
        "{case}: serialized ledare.sim.Places differs from Python"
    );
}

fn centroids(places: &[Place]) -> BTreeMap<&str, (f64, f64)> {
    let mut by_device: BTreeMap<&str, Vec<&Place>> = BTreeMap::new();
    for p in places {
        by_device.entry(p.device.as_str()).or_default().push(p);
    }
    by_device
        .into_iter()
        .map(|(dev, group)| {
            let n = group.len() as f64;
            let cx = group.iter().map(|p| p.x).sum::<f64>() / n;
            let cy = group.iter().map(|p| p.y).sum::<f64>() / n;
            (dev, (cx, cy))
        })
        .collect()
}

#[test]
fn ota_low_offset_drawn_matches_python_and_quad_centroids_coincide() {
    let suite = load_suite();
    assert_eq!(suite.drawn.len(), 2, "expected gf180mcuD and sky130A");
    for case in &suite.drawn {
        let expected = case.expected.as_option().expect("expected outcome");
        assert!(
            expected.error_kind.is_empty(),
            "{}: unexpected error",
            case.name
        );
        let tree = Tree::read(case.library.clone()).expect("Tree::read");
        let package = case.package.as_option().expect("package");
        let actual = drawn(&tree, package).expect("dut_places::drawn");
        assert!(!actual.is_empty(), "{}: expected fingers", case.name);
        assert_places_equal(&case.name, &actual, expected);

        // Same quad centroid invariant as blocks/ota/ota_gradient_test.py.
        let c = centroids(&actual);
        for (a, b) in [("M1", "M2"), ("M3", "M4")] {
            let (ax, ay) = c[a];
            let (bx, by) = c[b];
            assert!(
                (ax - bx).abs() + (ay - by).abs() <= 1.0,
                "{} ({a}, {b}): centroids ({ax}, {ay}) vs ({bx}, {by})",
                case.name
            );
        }
    }
}

#[test]
fn ota_low_offset_attach_before_layout_matches_python() {
    let suite = load_suite();
    assert_eq!(suite.attach.len(), 2, "expected gf180mcuD and sky130A");
    for case in &suite.attach {
        let expected = case.expected.as_option().expect("expected outcome");
        assert!(
            expected.error_kind.is_empty(),
            "{}: unexpected error",
            case.name
        );
        let dut = case.dut.as_option().expect("dut");
        let tree = Tree::read(case.library.clone()).expect("Tree::read");
        let package = case.package.as_option().expect("package");
        let pdk = case.pdk.as_option().expect("pdk");
        let facts = case.facts.as_option().expect("facts");

        let attached =
            attach(dut, &tree, package, pdk, facts, &[], None, None).expect("dut_places::attach");
        assert_eq!(
            attached.units, None,
            "{}: expected no units before layout",
            case.name
        );
        assert_places_equal(&case.name, &attached.places, expected);
    }
}
