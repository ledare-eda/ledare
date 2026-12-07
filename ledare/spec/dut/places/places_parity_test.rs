// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds `dut_places` in Rust to `ledare/layout/places.py`, float for float
//! (exact IEEE-754 bits), wire byte for wire byte (`ledare.sim.Places` and
//! `ledare.sim.Units`), and word for word (exception class, message, and
//! `problems` list), across every case of `ledare/layout/places_test.py`,
//! additional edge cases, and the real drawn cells frozen in
//! `//ledare/layout/model:cells_files`.

use std::collections::{BTreeMap, HashSet};
use std::fs;

use buffa::Message;
use cell_tree::Tree;
use dut_places::{
    Attached, Error, Place, Polarity, Unit, attach, drawn, extracted, places_proto, units,
    units_proto,
};
use places_fixtures_rust_proto::ledare::dut::places_fixtures::{
    FixtureSuite, Outcome, PlaceResult, PointEntry, SizeEntry,
};

fn load_suite() -> FixtureSuite {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let rlocation = std::env::var("PLACES_FIXTURES").expect("PLACES_FIXTURES env");
    let path = runfiles::rlocation!(r, &rlocation).expect("locate suite");
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    FixtureSuite::decode_from_slice(&bytes).expect("decode FixtureSuite")
}

fn points_map(entries: &[PointEntry]) -> BTreeMap<String, (i64, i64)> {
    entries
        .iter()
        .map(|e| (e.device.clone(), (e.x_nm, e.y_nm)))
        .collect()
}

fn sizes_map(entries: &[SizeEntry]) -> BTreeMap<String, (i64, i64)> {
    entries
        .iter()
        .map(|e| (e.device.clone(), (e.width_nm, e.length_nm)))
        .collect()
}

fn decode_places(items: &[PlaceResult]) -> Vec<Place> {
    items
        .iter()
        .map(|p| Place {
            device: p.device.clone(),
            polarity: match p.polarity.as_str() {
                "pmos" => Polarity::Pmos,
                "nmos" => Polarity::Nmos,
                other => panic!("unexpected polarity {other:?}"),
            },
            x: p.x,
            y: p.y,
            instance: p.instance.clone(),
        })
        .collect()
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
    if expected.has_places_proto {
        let encoded = places_proto(actual).encode_to_vec();
        assert_eq!(
            encoded, expected.places_proto,
            "{case}: serialized ledare.sim.Places differs from Python"
        );
    }
}

fn assert_units_equal(case: &str, actual: &[Unit], expected: &Outcome) {
    assert_eq!(
        actual.len(),
        expected.units.len(),
        "{case}: units length mismatch"
    );
    for (idx, (a, e)) in actual.iter().zip(&expected.units).enumerate() {
        assert_eq!(a.instance, e.instance, "{case}[{idx}].instance");
        assert_eq!(a.device, e.device, "{case}[{idx}].device");
        assert_eq!(a.index, e.index, "{case}[{idx}].index");
        assert_eq!(a.cell, e.cell, "{case}[{idx}].cell");
    }
    if expected.has_units_proto {
        let encoded = units_proto(actual).encode_to_vec();
        assert_eq!(
            encoded, expected.units_proto,
            "{case}: serialized ledare.sim.Units differs from Python"
        );
    }
}

fn assert_error_equal(case: &str, err: &Error, expected: &Outcome) {
    assert_eq!(err.kind(), expected.error_kind, "{case}: error kind");
    assert_eq!(
        err.to_string(),
        expected.error_message,
        "{case}: error message"
    );
    if !expected.error_problems.is_empty() {
        assert_eq!(
            err.problems(),
            Some(expected.error_problems.as_slice()),
            "{case}: error problems"
        );
    } else {
        assert_eq!(err.problems(), None, "{case}: unexpected error problems");
    }
}

fn centroids(places: &[Place]) -> BTreeMap<String, (f64, f64)> {
    let mut by_device: BTreeMap<String, Vec<&Place>> = BTreeMap::new();
    for p in places {
        by_device.entry(p.device.clone()).or_default().push(p);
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
fn drawn_cases_match_python_bit_for_bit_and_word_for_word() {
    let suite = load_suite();
    assert!(!suite.drawn.is_empty());
    let mut seen: HashSet<&str> = HashSet::new();

    for case in &suite.drawn {
        seen.insert(case.name.as_str());
        let expected = case.expected.as_option().expect("expected outcome");
        let tree = Tree::read(case.library.clone()).unwrap_or_else(|e| {
            panic!("{}: Tree::read failed: {e}", case.name);
        });
        let package = case.package.as_option().expect("package");
        let result = drawn(&tree, package);
        if expected.error_kind.is_empty() {
            let actual =
                result.unwrap_or_else(|e| panic!("{}: expected Ok, got Err({e})", case.name));
            assert_places_equal(&case.name, &actual, expected);
        } else {
            let err = result.expect_err(&format!(
                "{}: expected Err({}), got Ok",
                case.name, expected.error_kind
            ));
            assert_error_equal(&case.name, &err, expected);
        }
    }

    // Verify DrawnTest's semantic invariants directly on plain & quad on both PDKs.
    for pdk in ["gf180mcuD", "sky130A"] {
        for picture in ["plain", "quad"] {
            let name = format!("drawn_{picture}_{pdk}");
            let case = suite
                .drawn
                .iter()
                .find(|c| c.name == name)
                .unwrap_or_else(|| panic!("missing case {name}"));
            let tree = Tree::read(case.library.clone()).unwrap();
            let found = drawn(&tree, case.package.as_option().unwrap()).unwrap();
            assert_eq!(found.len(), 12, "{name}");
            assert!(found.iter().all(|p| p.polarity == Polarity::Nmos), "{name}");
            assert!(found.iter().all(|p| p.instance.is_empty()), "{name}");
            let c = centroids(&found);
            assert!(
                (c["M1"].0 + c["M2"].0).abs() < 1e-9,
                "{name}: M1={:?} M2={:?}",
                c["M1"],
                c["M2"]
            );
            assert!(c["M0"].0.abs() < 1e-9, "{name}: M0={:?}", c["M0"]);
            if picture == "quad" {
                assert_eq!(c["M1"], c["M2"], "{name}");
            } else {
                assert!(c["M1"].0 < -1000.0, "{name}: {:?}", c["M1"]);
            }
        }
    }

    // Verify DummiesTest's drawn case has 12 places (4 dummies excluded).
    let dummy_case = suite
        .drawn
        .iter()
        .find(|c| c.name == "drawn_dummies_gf180mcuD")
        .expect("drawn_dummies_gf180mcuD");
    let dummy_tree = Tree::read(dummy_case.library.clone()).unwrap();
    let dummy_drawn = drawn(&dummy_tree, dummy_case.package.as_option().unwrap()).unwrap();
    assert_eq!(dummy_drawn.len(), 12);

    // Verify real drawn blocks from `//ledare/layout/model:cells_files` were covered and non-empty.
    for real_block in [
        "real_model_buffer_sky130A",
        "real_model_current_mirror_ratio1_sky130A",
        "real_model_mirror_bank_gf180mcuD",
        "real_model_strongarm_four_tracks_sky130A",
    ] {
        assert!(seen.contains(real_block), "missing real block {real_block}");
        let case = suite
            .drawn
            .iter()
            .find(|c| c.name == real_block)
            .expect(real_block);
        let expected = case.expected.as_option().unwrap();
        assert!(
            expected.error_kind.is_empty(),
            "{real_block} unexpectedly errored: {}",
            expected.error_message
        );
        assert!(
            !expected.places.is_empty(),
            "{real_block} unexpectedly had no places"
        );
    }
}

#[test]
fn extracted_cases_match_python_bit_for_bit_and_word_for_word() {
    let suite = load_suite();
    assert!(!suite.extracted.is_empty());

    let mut errors_checked = 0usize;
    for case in &suite.extracted {
        let expected = case.expected.as_option().expect("expected outcome");
        let tree = Tree::read(case.library.clone()).unwrap_or_else(|e| {
            panic!("{}: Tree::read failed: {e}", case.name);
        });
        let package = case.package.as_option().expect("package");
        let cards = case.cards.as_option().expect("cards");
        let points = points_map(&case.points);
        let result = extracted(cards, &tree, package, &points);
        if expected.error_kind.is_empty() {
            let actual =
                result.unwrap_or_else(|e| panic!("{}: expected Ok, got Err({e})", case.name));
            assert_places_equal(&case.name, &actual, expected);
        } else {
            errors_checked += 1;
            let err = result.expect_err(&format!(
                "{}: expected Err({}), got Ok",
                case.name, expected.error_kind
            ));
            assert_error_equal(&case.name, &err, expected);
        }
    }
    assert!(
        errors_checked >= 8,
        "expected at least 8 extracted refusal cases, checked {errors_checked}"
    );

    // Explicitly verify the empty-card-name hierarchical case emits a place
    // with an empty instance name, matching Python's `card.name[:1] in _EXTRACTED_PREFIXES`.
    let empty_name = suite
        .extracted
        .iter()
        .find(|c| c.name == "extracted_hierarchical_empty_card_name")
        .expect("extracted_hierarchical_empty_card_name");
    let tree = Tree::read(empty_name.library.clone()).unwrap();
    let points = points_map(&empty_name.points);
    let actual = extracted(
        empty_name.cards.as_option().unwrap(),
        &tree,
        empty_name.package.as_option().unwrap(),
        &points,
    )
    .unwrap();
    assert!(
        actual.iter().any(|p| p.instance.is_empty()),
        "expected a place with an empty instance name"
    );
}

#[test]
fn units_cases_match_python_word_for_word() {
    let suite = load_suite();
    assert!(!suite.units.is_empty());

    let mut errors_checked = 0usize;
    for case in &suite.units {
        let expected = case.expected.as_option().expect("expected outcome");
        let cards = case.cards.as_option().expect("cards");
        let package = case.package.as_option().expect("package");
        let pdk = case.pdk.as_option().expect("pdk");
        let facts = case.facts.as_option().expect("facts");
        let input_places = decode_places(&case.places);
        let sizes_holder = sizes_map(&case.sizes);
        let sizes = case.has_sizes.then_some(&sizes_holder);

        let result = units(
            cards,
            package,
            pdk,
            facts,
            &input_places,
            &case.estimated,
            sizes,
        );
        if expected.error_kind.is_empty() {
            let actual =
                result.unwrap_or_else(|e| panic!("{}: expected Ok, got Err({e})", case.name));
            assert_units_equal(&case.name, &actual, expected);
        } else {
            errors_checked += 1;
            let err = result.expect_err(&format!(
                "{}: expected Err({}), got Ok",
                case.name, expected.error_kind
            ));
            assert_error_equal(&case.name, &err, expected);
        }
    }
    assert!(
        errors_checked >= 20,
        "expected at least 20 units refusal cases, checked {errors_checked}"
    );

    // Explicitly verify key ported assertions from ParallelPassivesUnitsTest:
    // reversed netlist order keeps the same MOSFET units.
    let run_units = |name: &str| -> Vec<Unit> {
        let case = suite
            .units
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("missing units case {name}"));
        let sizes_holder = sizes_map(&case.sizes);
        units(
            case.cards.as_option().unwrap(),
            case.package.as_option().unwrap(),
            case.pdk.as_option().unwrap(),
            case.facts.as_option().unwrap(),
            &decode_places(&case.places),
            &case.estimated,
            case.has_sizes.then_some(&sizes_holder),
        )
        .unwrap()
    };
    let mut quad_units = run_units("units_quad_gf180mcuD");
    let mut quad_rev = run_units("units_quad_gf180mcuD_reversed");
    quad_units
        .sort_by(|a, b| (&a.device, a.index, &a.instance).cmp(&(&b.device, b.index, &b.instance)));
    quad_rev
        .sort_by(|a, b| (&a.device, a.index, &a.instance).cmp(&(&b.device, b.index, &b.instance)));
    assert_eq!(quad_units, quad_rev);

    // Child capacitor with joined ports: dealt by path ("A1/C" -> X0, "CD" -> X1),
    // emitted in `_devices` order ("CD" before "A1/C").
    let joined = run_units("units_child_cap_joined_ports_gf180mcuD");
    assert_eq!(
        joined
            .iter()
            .map(|u| (u.instance.as_str(), u.device.as_str(), u.index))
            .collect::<Vec<_>>(),
        vec![("X1", "CD", 0), ("X0", "A1/C", 0)]
    );

    // Multipliers 3 and 1 interleaved.
    for pdk in ["gf180mcuD", "sky130A"] {
        let dealt = run_units(&format!("units_multipliers_3_and_1_interleaved_{pdk}"));
        assert_eq!(
            dealt
                .iter()
                .map(|u| (u.instance.as_str(), u.device.as_str(), u.index))
                .collect::<Vec<_>>(),
            vec![
                ("X_c1_a", "C1", 0),
                ("X_c2", "C1", 1),
                ("X_c1_b", "C1", 2),
                ("X_c1_c", "C2", 0),
            ],
            "{pdk}"
        );
    }

    // Empty passive card name matches Python's `card.name[:1] in _EXTRACTED_PREFIXES`.
    let empty_cap = run_units("units_empty_passive_card_name_gf180mcuD");
    assert_eq!(
        empty_cap
            .iter()
            .map(|u| (u.instance.as_str(), u.device.as_str(), u.index))
            .collect::<Vec<_>>(),
        vec![("", "C1", 0)]
    );
}

#[test]
fn attach_cases_match_python_bit_for_bit_and_word_for_word() {
    let suite = load_suite();
    assert!(!suite.attach.is_empty());

    let mut ok_count = 0usize;
    let mut err_count = 0usize;
    for case in &suite.attach {
        let expected = case.expected.as_option().expect("expected outcome");
        let dut = case.dut.as_option().expect("dut");
        let tree = Tree::read(case.library.clone()).unwrap_or_else(|e| {
            panic!("{}: Tree::read failed: {e}", case.name);
        });
        let package = case.package.as_option().expect("package");
        let pdk = case.pdk.as_option().expect("pdk");
        let facts = case.facts.as_option().expect("facts");
        let points_holder = points_map(&case.points);
        let points = case.has_points.then_some(&points_holder);
        let sizes_holder = sizes_map(&case.sizes);
        let sizes = case.has_sizes.then_some(&sizes_holder);

        let result: Result<Attached, Error> = attach(
            dut,
            &tree,
            package,
            pdk,
            facts,
            &case.estimated,
            points,
            sizes,
        );
        if expected.error_kind.is_empty() {
            ok_count += 1;
            let actual =
                result.unwrap_or_else(|e| panic!("{}: expected Ok, got Err({e})", case.name));
            assert_places_equal(&case.name, &actual.places, expected);
            if expected.has_units {
                let u = actual
                    .units
                    .as_deref()
                    .unwrap_or_else(|| panic!("{}: expected Some(units)", case.name));
                assert_units_equal(&case.name, u, expected);
            } else {
                assert_eq!(actual.units, None, "{}: expected None units", case.name);
            }
        } else {
            err_count += 1;
            let err = result.expect_err(&format!(
                "{}: expected Err({}), got Ok",
                case.name, expected.error_kind
            ));
            assert_error_equal(&case.name, &err, expected);
        }
    }
    assert!(ok_count >= 2, "expected at least 2 passing attach cases");
    assert!(err_count >= 6, "expected at least 6 failing attach cases");
}
