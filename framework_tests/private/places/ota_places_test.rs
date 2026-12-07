// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds `dut_places::drawn` and `dut_places::attach` in Rust on the live
//! drawn cells of `//blocks/ota:ota_low_offset` (gf180mcuD and sky130A),
//! checking non-empty finger placement, the quad centroid invariant checked
//! by `blocks/ota/ota_gradient_test.py`, and agreement between `drawn` and
//! `attach` before layout.

use std::collections::BTreeMap;
use std::fs;

use buffa::Message;
use cell_tree::Tree;
use circuit_rust_proto::ledare::Package;
use dut_places::{Place, attach, drawn, places_proto};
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

#[test]
fn ota_low_offset_drawn_places_and_quad_centroids_coincide() {
    for &pdk_name in PDKS {
        let tree = read_tree(&format!("CELLS_{pdk_name}"));
        let package: Package = read_runfile(&format!("CIRCUIT_{pdk_name}"));
        let actual = drawn(&tree, &package).expect("dut_places::drawn");
        assert!(!actual.is_empty(), "{pdk_name}: expected fingers");

        // Same quad centroid invariant as blocks/ota/ota_gradient_test.py.
        let c = centroids(&actual);
        for (a, b) in [("M1", "M2"), ("M3", "M4")] {
            let (ax, ay) = c[a];
            let (bx, by) = c[b];
            assert!(
                (ax - bx).abs() + (ay - by).abs() <= 1.0,
                "{pdk_name} ({a}, {b}): centroids ({ax}, {ay}) vs ({bx}, {by})",
            );
        }
    }
}

#[test]
fn ota_low_offset_attach_before_layout_matches_drawn() {
    for &pdk_name in PDKS {
        let tree = read_tree(&format!("CELLS_{pdk_name}"));
        let package: Package = read_runfile(&format!("CIRCUIT_{pdk_name}"));
        let pdk: Pdk = read_runfile(&format!("PDK_{pdk_name}"));
        let facts: SimulatorFacts = read_runfile(&format!("FACTS_{pdk_name}"));

        let top = package
            .modules
            .iter()
            .find(|m| m.name == package.top)
            .expect("top module");
        let expected = drawn(&tree, &package).expect("dut_places::drawn");
        let attached = attach(top, &tree, &package, &pdk, &facts, &[], None, None)
            .expect("dut_places::attach");
        assert_eq!(
            attached.units, None,
            "{pdk_name}: expected no units before layout",
        );
        assert_eq!(
            attached.places, expected,
            "{pdk_name}: attach places differ from drawn places",
        );
        assert_eq!(
            places_proto(&attached.places).encode_to_vec(),
            places_proto(&expected).encode_to_vec(),
            "{pdk_name}: serialized ledare.sim.Places differs",
        );
    }
}
