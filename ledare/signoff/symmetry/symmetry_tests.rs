// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The capacitances held to what parasitics.py gives of the same inputs, of
//! the readings' cards; and what the comparison reads of an extraction and
//! its cells (`Evidence`). The cards' parts, the names and `number` are the
//! crate `net_names`'s, tested there (ledare/circuit/net_names_tests.rs).

use std::collections::{BTreeSet, HashSet};

use buffa::{Message as _, MessageField};
use cell_rust_proto::ledare::{
    Cell, Geometry, Library, PassiveUnit, Placement, Rect as ProtoRect, cell,
};
use circuit_rust_proto::ledare::Package;
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction::{Card, Device, Point, Size, card};
use pdk_rust_proto::ledare::Pdk;
use symmetry_readings_rust_proto::ledare::symmetry_readings::{
    Card as Message, Item, Netlist, item,
};

use crate::cards::cards;
use crate::parasitics::capacitances;
use crate::{Evidence, Raised};

fn netlist(lines: &[&str]) -> Netlist {
    Netlist {
        body: lines
            .iter()
            .map(|line| Item {
                item: Some(item::Item::Card(Box::new(Message {
                    words: line.split(' ').map(String::from).collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn set(nets: &[&str]) -> HashSet<String> {
    nets.iter().map(|n| n.to_string()).collect()
}

#[test]
fn the_capacitances_are_parasitics_py_s() {
    let read = netlist(&[
        "C1 a b 1f",
        "C2 b.n3 a 2f",
        "C3 a a.n1 0.5f",
        "C4 a 0 1e-1p",
        "Cx a b",
    ]);
    let found = capacitances(&cards(&read)[..4], &set(&["a", "b"])).unwrap();
    let pair = |nets: &[&str]| {
        nets.iter()
            .map(|n| n.to_string())
            .collect::<BTreeSet<String>>()
    };
    assert_eq!(
        found,
        vec![
            (pair(&["a", "b"]), (1.0 + 2.0) * 1e-15),
            (pair(&["a"]), 0.5 * 1e-15),
            (pair(&["0", "a"]), 100.0 * 1e-15),
        ]
    );
    // A pair's femtofarads summed in the cards' order, as parasitics.py
    // sums them: 1e16 + 1 rounds to 1e16, twice, where 1 + 1 + 1e16 is
    // 1e16 + 2.
    let ordered = netlist(&["C1 a b 1e+16f", "C2 a b 1f", "C3 a b 1f"]);
    let summed = capacitances(&cards(&ordered), &set(&["a", "b"])).unwrap();
    assert_eq!(summed[0].1.to_bits(), 0x4024000000000000);
    // A capacitor of one node, as Python's `a, b = card.nodes` refused it.
    assert_eq!(
        capacitances(&cards(&read)[4..], &set(&[])).unwrap_err(),
        Raised::new(
            "ValueError",
            "not enough values to unpack (expected 2, got 1)"
        )
    );
}

/// A cell `name` that records `units`, each a device and its plate's
/// corners, and places `placements`, each an instance, its cell and its
/// offset.
pub(crate) fn drawn_cell(
    name: &str,
    units: &[(&str, i64, i64)],
    placements: &[(&str, &str, i64)],
) -> Cell {
    Cell {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            passives: (units.iter())
                .map(|&(device, x, y)| PassiveUnit {
                    device: device.to_string(),
                    rect: MessageField::some(ProtoRect {
                        x0: x,
                        y0: y,
                        x1: x + 5000,
                        y1: y + 5000,
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .collect(),
            placements: (placements.iter())
                .map(|&(instance, of, x)| Placement {
                    name: instance.to_string(),
                    cell: of.to_string(),
                    x,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The bytes of a library of `cells`, its top `top`, drawn on `pdk`.
pub(crate) fn library(top: &str, pdk: &str, cells: Vec<Cell>) -> Vec<u8> {
    Library {
        top: top.to_string(),
        pdk: pdk.to_string(),
        cells,
        ..Default::default()
    }
    .encode_to_vec()
}

/// An extraction of two sized cards, XC1 given two points and XC2 one.
fn extracted() -> Extraction {
    let sized = |name: &str, width_nm: i64| Card {
        name: name.to_string(),
        element: Some(card::Element::Device(Box::new(Device {
            cell: "cap_mim".to_string(),
            nets: vec!["top".to_string(), "b".to_string()],
            size: MessageField::some(Size {
                width_nm,
                length_nm: 5000,
                ..Default::default()
            }),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let point = |device: &str, x_nm: i64| Point {
        device: device.to_string(),
        x_nm,
        y_nm: 0,
        ..Default::default()
    };
    Extraction {
        cards: vec![sized("XC1", 4000), sized("XC2", 5000), sized("XC1", 5000)],
        passives: vec![point("XC1", 0), point("XC2", 6000), point("XC1", 12000)],
        ..Default::default()
    }
}

fn top_package() -> Package {
    Package {
        top: "top".to_string(),
        ..Default::default()
    }
}

fn gf180() -> Pdk {
    Pdk {
        name: "gf180mcuD".to_string(),
        ..Default::default()
    }
}

#[test]
fn the_evidence_of_no_extraction_is_empty() {
    let found = Evidence::of(None, None, &top_package(), &gf180()).unwrap();
    assert!(found.sizes().is_empty());
    assert!(found.points("XC1").is_empty());
    assert!(found.drawn().is_none());
    let cells = library("top", "gf180mcuD", vec![drawn_cell("top", &[], &[])]);
    assert_eq!(
        Evidence::of(None, Some(&cells), &top_package(), &gf180()).unwrap_err(),
        Raised::new(
            "ValueError",
            "the layout's cells are given without the extraction whose points they hold"
        )
    );
}

#[test]
fn the_evidence_keeps_every_point_of_a_card_and_its_last_size() {
    let found = Evidence::of(Some(&extracted()), None, &top_package(), &gf180()).unwrap();
    assert_eq!(found.points("XC1"), &[(0, 0), (12000, 0)]);
    assert_eq!(found.points("XC2"), &[(6000, 0)]);
    assert!(found.points("XC3").is_empty());
    // A name given twice keeps its last size, as the comparison read it.
    assert_eq!(found.sizes().get("XC1"), Some(&(5000, 5000)));
    assert!(found.drawn().is_none());
}

#[test]
fn the_evidence_of_cells_walks_their_units_and_records() {
    let cells = library(
        "top",
        "gf180mcuD",
        vec![
            drawn_cell(
                "top",
                &[("C1", 0, 0)],
                &[("X1", "unit", 6000), ("X2", "bare", 0)],
            ),
            drawn_cell("unit", &[("C2", 0, 0), ("C2", 6000, 0)], &[]),
            drawn_cell("bare", &[], &[]),
        ],
    );
    let found = Evidence::of(Some(&extracted()), Some(&cells), &top_package(), &gf180()).unwrap();
    let drawn = found.drawn().expect("the cells' units");
    let units: Vec<(&str, i64)> = (drawn.units().iter())
        .map(|unit| (unit.placed.device.as_str(), unit.placed.rect.x0))
        .collect();
    assert_eq!(units, vec![("C1", 0), ("X1/C2", 6000), ("X1/C2", 12000)]);
    let recorded: Vec<(&str, bool)> = (drawn.placements().iter())
        .map(|placement| (&*placement.path, placement.recorded))
        .collect();
    assert_eq!(recorded, vec![("", true), ("X1", true), ("X2", false)]);
    // The sizes and the points are the extraction's, whatever the cells.
    let alone = Evidence::of(Some(&extracted()), None, &top_package(), &gf180()).unwrap();
    assert_eq!(found.sizes(), alone.sizes());
    assert_eq!(found.points("XC1"), alone.points("XC1"));
}

#[test]
fn cells_of_another_block_or_pdk_or_unread_are_refused() {
    let refused = |cells: &[u8]| {
        Evidence::of(Some(&extracted()), Some(cells), &top_package(), &gf180()).unwrap_err()
    };
    let value = |words: &str| Raised::new("ValueError", words);
    assert_eq!(
        refused(&library(
            "other",
            "gf180mcuD",
            vec![drawn_cell("other", &[], &[])]
        )),
        value("the layout's cells: they are of other, not of the circuit's top module, top")
    );
    assert_eq!(
        refused(&library(
            "top",
            "sky130A",
            vec![drawn_cell("top", &[], &[])]
        )),
        value("the layout's cells: they are drawn on sky130A, not on gf180mcuD")
    );
    assert_eq!(
        refused(b"\xff\xff"),
        value("the layout's cells: Error parsing message with type 'ledare.Library'")
    );
    assert_eq!(
        refused(&library("top", "gf180mcuD", Vec::new())),
        value("the layout's cells: the library has no cell top")
    );
    assert_eq!(
        refused(&library(
            "top",
            "gf180mcuD",
            vec![
                drawn_cell("top", &[], &[("X1", "unit", i64::MAX)]),
                drawn_cell("unit", &[("C1", 0, 0)], &[]),
            ],
        )),
        value("the layout's cells: a coordinate past the 64 bits that a Rect or a Transform holds")
    );
}
