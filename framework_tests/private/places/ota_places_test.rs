// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds `dut_places::drawn` and `dut_places::attach` in Rust on the live
//! drawn cells of `//blocks/ota:ota_low_offset` (gf180mcuD and sky130A),
//! checking independent device/finger/polarity/instance/coordinate invariants
//! against the schematic and PDK, the quad centroid invariant checked by
//! `blocks/ota/ota_gradient_test.py`, and agreement between `drawn` and
//! `attach` before layout.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use buffa::Message;
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Package, Polarity as ProtoPolarity, device, module};
use dut_places::{Place, Polarity, attach, drawn};
use pdk_rust_proto::ledare::Pdk;
use simulator_facts_rust_proto::ledare::SimulatorFacts;

const PDKS: &[&str] = &["gf180mcuD", "sky130A"];

fn read_runfile<M: Message>(env_var: &str) -> M {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let rlocation = std::env::var(env_var).unwrap_or_else(|e| panic!("missing env {env_var}: {e}"));
    let path = runfiles::rlocation!(r, &rlocation).unwrap_or_else(|| panic!("locate {rlocation}"));
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    M::decode_from_slice(&bytes).unwrap_or_else(|e| panic!("decode {}: {e}", path.display()))
}

fn read_tree(env_var: &str) -> Tree {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let rlocation = std::env::var(env_var).unwrap_or_else(|e| panic!("missing env {env_var}: {e}"));
    let path = runfiles::rlocation!(r, &rlocation).unwrap_or_else(|| panic!("locate {rlocation}"));
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    Tree::read(bytes).expect("Tree::read")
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

/// Independent expectation derived directly from the schematic netlist:
/// each MOSFET's total drawn finger count (`fingers * max(multiplier, 1)`)
/// and polarity (`is_nmos`).
fn schematic_mosfets(package: &Package) -> BTreeMap<String, (usize, Polarity)> {
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .expect("top module");
    let Some(module::Body::Netlist(netlist)) = &top.body else {
        panic!("expected schematic netlist for {}", package.top);
    };
    let mut expected = BTreeMap::new();
    for dev in &netlist.devices {
        if let Some(device::Kind::Mosfet(m)) = &dev.kind {
            let fingers = usize::try_from(m.fingers.max(1)).expect("fingers");
            let mult = usize::try_from(m.multiplier.max(1)).expect("multiplier");
            let polarity = match m.polarity.as_known() {
                Some(ProtoPolarity::NMOS) => Polarity::Nmos,
                Some(ProtoPolarity::PMOS) => Polarity::Pmos,
                other => panic!("unexpected polarity {other:?} for {}", dev.name),
            };
            expected.insert(dev.name.clone(), (fingers * mult, polarity));
        }
    }
    expected
}

#[test]
fn ota_low_offset_drawn_places_match_schematic_and_quad_invariants() {
    for &pdk_name in PDKS {
        let tree = read_tree(&format!("CELLS_{pdk_name}"));
        let package: Package = read_runfile(&format!("CIRCUIT_{pdk_name}"));
        let pdk: Pdk = read_runfile(&format!("PDK_{pdk_name}"));
        let facts: SimulatorFacts = read_runfile(&format!("FACTS_{pdk_name}"));
        let expected = schematic_mosfets(&package);
        assert!(
            expected.contains_key("M1")
                && expected.contains_key("M2")
                && expected.contains_key("M3")
                && expected.contains_key("M4"),
            "{pdk_name}: expected M1..M4 in schematic",
        );

        let actual = drawn(&tree, &package, &pdk.layout).expect("dut_places::drawn");
        let total_expected: usize = expected.values().map(|(count, _)| *count).sum();
        assert_eq!(
            actual.len(),
            total_expected,
            "{pdk_name}: finger count mismatch against schematic",
        );

        // Verify per-device finger count, polarity, instance naming, and finite
        // distinct channel coordinates for every MOSFET finger.
        let mut by_device: BTreeMap<String, Vec<&Place>> = BTreeMap::new();
        let mut positions: BTreeSet<(i64, i64)> = BTreeSet::new();
        for p in &actual {
            assert!(
                p.instance.is_empty(),
                "{pdk_name}: drawn place for {} should have empty instance before layout, got {:?}",
                p.device,
                p.instance,
            );
            assert!(
                p.x.is_finite() && p.y.is_finite(),
                "{pdk_name}: non-finite coordinates ({}, {}) for {}",
                p.x,
                p.y,
                p.device,
            );
            let quantized = ((p.x * 2.0).round() as i64, (p.y * 2.0).round() as i64);
            assert!(
                positions.insert(quantized),
                "{pdk_name}: duplicate finger centre ({}, {})",
                p.x,
                p.y,
            );
            by_device.entry(p.device.clone()).or_default().push(p);
        }

        let actual_summary: BTreeMap<String, (usize, Polarity)> = by_device
            .iter()
            .map(|(dev, group)| {
                let first_polarity = group[0].polarity;
                assert!(
                    group.iter().all(|p| p.polarity == first_polarity),
                    "{pdk_name}: mixed polarity in {dev}",
                );
                (dev.clone(), (group.len(), first_polarity))
            })
            .collect();
        assert_eq!(
            actual_summary, expected,
            "{pdk_name}: placed devices, finger counts, or polarities differ from schematic",
        );

        // Each quad pair spans both sides of x = 0 with coinciding centroids
        // (same invariant as blocks/ota/ota_gradient_test.py).
        let c = centroids(&actual);
        for (a, b) in [("M1", "M2"), ("M3", "M4")] {
            let (ax, ay) = c[a];
            let (bx, by) = c[b];
            assert!(
                (ax - bx).abs() + (ay - by).abs() <= 1.0,
                "{pdk_name} ({a}, {b}): centroids ({ax}, {ay}) vs ({bx}, {by})",
            );
            for dev in [a, b] {
                let left = by_device[dev].iter().filter(|p| p.x < 0.0).count();
                let right = by_device[dev].iter().filter(|p| p.x > 0.0).count();
                assert!(
                    left > 0 && left == right,
                    "{pdk_name} {dev}: expected balanced quad fingers across x=0, got {left} left / {right} right",
                );
            }
        }

        // Before layout, `attach` produces no units and returns the same places.
        let top = package
            .modules
            .iter()
            .find(|m| m.name == package.top)
            .expect("top module");
        let attached = attach(top, &tree, &package, &pdk, &facts, &[], None, None)
            .expect("dut_places::attach");
        assert_eq!(
            attached.units, None,
            "{pdk_name}: expected no units before layout",
        );
        assert_eq!(
            attached.places, actual,
            "{pdk_name}: attach places differ from drawn places",
        );
    }
}
