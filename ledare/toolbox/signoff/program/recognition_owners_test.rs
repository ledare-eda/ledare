// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Run sign-off on a malformed sibling with and without a nearby matching
//! group. Tap distance checks transistor fingers on both PDKs. SKY130 also
//! checks poly_high resistors when evaluating routing over resistors.

use buffa::Message;
use cell_rust_proto::ledare::{
    Cell, Geometry, Library, Placement, Rect as CellRect, Shape, cell as cell_body,
};
use circuit_rust_proto::ledare::{
    Device, Instance, Intent, MatchGroup, Module, Mosfet, Netlist, Package, PdkResistor, Polarity,
    device, intent, match_group, module,
};
use pdk_rust_proto::ledare::Pdk;
use report_rust_proto::ledare::SignoffReport;
use signoff_program::{Files, Raised, measure};
use signoff_rust_proto::ledare::routing_over_resistors::Answer as RoutingAnswer;
use signoff_tool_rust_proto::ledare::SignoffToolConfig;

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// The bytes of the file that `<pdk>_<key>`, upper case, names in the
/// test's runfiles.
fn runfile(pdk: &str, key: &str) -> Vec<u8> {
    let files = runfiles::Runfiles::create().expect("the test's runfiles");
    let var = format!("{}_{key}", pdk.to_uppercase());
    let path = std::env::var(&var).unwrap_or_else(|e| panic!("{var}: {e}"));
    let file = (files.rlocation(&path)).unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
}

fn shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: buffa::MessageField::some(CellRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// An NMOS channel 1 um wide and 280 nm long, its lower left at (x, 0),
/// its gate of `g`, its source of `s` and its drain of `d`.
fn channel(x: i64, g: &str, s: &str, d: &str) -> Vec<Shape> {
    vec![
        shape("diff", s, x - 500, 0, x, 1000),
        shape("diff", "", x, 0, x + 280, 1000),
        shape("diff", d, x + 280, 0, x + 780, 1000),
        shape("poly", g, x, -300, x + 280, 1300),
        shape("nplus", "", x - 600, -100, x + 880, 1100),
    ]
}

/// A core NMOS of `pdk`'s, 1 um wide and 280 nm long.
fn nmos(pdk: &Pdk, name: &str, g: &str, s: &str, d: &str) -> Device {
    let core = (pdk.device_classes.iter())
        .find(|c| c.name == "core")
        .unwrap_or_else(|| panic!("{} has no core class", pdk.name));
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "vss".to_string(),
            cell: core.nmos.cell.clone(),
            device_class: "core".to_string(),
            polarity: Polarity::NMOS.into(),
            finger_width_nm: 1000,
            length_nm: 280,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn cell(name: &str, shapes: Vec<Shape>, placements: Vec<Placement>) -> Cell {
    Cell {
        name: name.to_string(),
        body: Some(cell_body::Body::Geometry(Box::new(Geometry {
            shapes,
            placements,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn netlist(name: &str, devices: Vec<Device>, instances: Vec<Instance>) -> Module {
    Module {
        name: name.to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices,
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// How a block is malformed: a drawn channel whose gate is no MOSFET's of
/// its module, or a resistor of `class` that it doesn't draw.
#[derive(Clone, Copy, Debug)]
enum Malformed<'a> {
    Finger,
    Passive { class: &'a str },
}

/// The malformed block `bad`, its cell and module.
fn bad(pdk: &Pdk, malformed: Malformed<'_>) -> (Cell, Module) {
    match malformed {
        Malformed::Finger => (
            cell("bad", channel(500, "g9", "s", "d"), Vec::new()),
            netlist("bad", vec![nmos(pdk, "MB", "g", "s", "d")], Vec::new()),
        ),
        Malformed::Passive { class } => {
            let of = (pdk.resistor_classes.iter())
                .find(|c| c.name == class)
                .unwrap_or_else(|| panic!("{} has no resistor class {class}", pdk.name));
            let resistor = Device {
                name: "RB".to_string(),
                kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                    a: "a".to_string(),
                    b: "b".to_string(),
                    body: "vss".to_string(),
                    device_class: of.name.clone(),
                    cell: of.cell.clone(),
                    width_nm: of.min_width_nm.max(of.fixed_width_nm),
                    length_nm: 4 * of.min_length_nm,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            };
            (
                cell("bad", Vec::new(), Vec::new()),
                netlist("bad", vec![resistor], Vec::new()),
            )
        }
    }
}

/// A parent `top` that places `bad` as X2, 100 um from the origin, and,
/// where `pair`, a well-formed pair of transistors that a group matches,
/// as X1 at the origin.
fn parent(pdk: &Pdk, malformed: Malformed<'_>, pair: bool) -> (Library, Package) {
    let (bad_cell, bad_module) = bad(pdk, malformed);
    let mut cells = vec![bad_cell];
    let mut modules = vec![bad_module];
    let at = |name: &str, cell: &str, x: i64| Placement {
        name: name.to_string(),
        cell: cell.to_string(),
        x,
        ..Default::default()
    };
    let of = |name: &str, module: &str| Instance {
        name: name.to_string(),
        module: module.to_string(),
        ..Default::default()
    };
    let mut placements = vec![at("X2", "bad", 100_000)];
    let mut instances = vec![of("X2", "bad")];
    if pair {
        let mut shapes = channel(500, "g0", "s", "d0");
        shapes.extend(channel(3_500, "g1", "s", "d1"));
        cells.push(cell("pair", shapes, Vec::new()));
        let mut module = netlist(
            "pair",
            vec![
                nmos(pdk, "M0", "g0", "s", "d0"),
                nmos(pdk, "M1", "g1", "s", "d1"),
            ],
            Vec::new(),
        );
        if let Some(module::Body::Netlist(netlist)) = &mut module.body {
            netlist.intents = vec![Intent {
                kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                    members: vec!["M0".to_string(), "M1".to_string()],
                    geometry: vec![
                        match_group::Geometry::UNIT_DEVICES.into(),
                        match_group::Geometry::PROXIMITY.into(),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }];
        }
        modules.push(module);
        placements.push(at("X1", "pair", 0));
        instances.push(of("X1", "pair"));
    }
    cells.push(cell("top", Vec::new(), placements));
    modules.push(netlist("top", Vec::new(), instances));
    let library = Library {
        cells,
        top: "top".to_string(),
        pdk: pdk.name.clone(),
        ..Default::default()
    };
    let package = Package {
        modules,
        top: "top".to_string(),
        ..Default::default()
    };
    (library, package)
}

/// The sign-off program's report of `malformed` placed far in a parent,
/// with and without a matched pair beside it, on `pdk`'s own sign-off
/// tool's configuration, the same in both.
fn reported(pdk_name: &str, malformed: Malformed<'_>) -> SignoffReport {
    let descriptor = runfile(pdk_name, "DESCRIPTOR");
    let pdk = Pdk::decode_from_slice(&descriptor).expect("the descriptor");
    let config = runfile(pdk_name, "CONFIG");
    let bins = runfile(pdk_name, "BINS");
    let reports = [false, true].map(|pair| {
        let (library, package) = parent(&pdk, malformed, pair);
        let (library, package) = (library.encode_to_vec(), package.encode_to_vec());
        let read = |bytes: &Vec<u8>| -> Result<Vec<u8>, Raised> { Ok(bytes.clone()) };
        let files = Files {
            cells: &|| read(&library),
            circuit: &|| read(&package),
            descriptor: &|| read(&descriptor),
            config: &|| read(&config),
            bins: &|_| read(&bins),
        };
        measure(&files).unwrap_or_else(|e| panic!("{pdk_name} {malformed:?} pair={pair}: {e:?}"))
    });
    let errors = |r: &SignoffReport| -> Vec<(String, String)> {
        (r.errors.iter())
            .map(|e| (e.hazard.clone(), e.reason.clone()))
            .collect()
    };
    assert_eq!(
        errors(&reports[0]),
        errors(&reports[1]),
        "{pdk_name} {malformed:?}: a matched pair beside the block changes the errors"
    );
    reports[0].clone()
}

/// The schematic calls for a transistor finger that the layout omits.
#[test]
fn tap_distance_reports_missing_fingers_in_distant_blocks() {
    for pdk in PDKS {
        let found = reported(pdk, Malformed::Finger);
        let tap = (found.errors.iter())
            .find(|e| e.hazard == "tap_distance")
            .unwrap_or_else(|| panic!("{pdk}: no tap distance error in {:?}", found.errors));
        assert!(
            tap.reason
                .contains("X2 (bad): MB has 1 finger in the schematic but 0"),
            "{pdk}: {}",
            tap.reason
        );
        assert!(!found.checked.iter().any(|h| h == "tap_distance"), "{pdk}");
    }
}

/// A resistor of a block placed far from everything else that the block
/// doesn't draw is the routing over resistors' error where the PDK's own
/// configuration checks that hazard of the resistor's class, sky130A's
/// `poly_high`, with or without a matched group in the parent: its
/// recognition reads every cell's passives.
#[test]
fn a_far_block_s_undrawn_resistor_is_the_routing_over_resistors_error() {
    let pdk = "sky130A";
    let config = SignoffToolConfig::decode_from_slice(&runfile(pdk, "CONFIG")).expect("config");
    let Some(RoutingAnswer::Limits(limits)) = &config.routing_over_resistors.answer else {
        panic!("{pdk} doesn't check the routing over resistors");
    };
    assert!(limits.classes.iter().any(|class| class == "poly_high"));
    for class in &limits.classes {
        let found = reported(
            pdk,
            Malformed::Passive {
                class: class.as_str(),
            },
        );
        let routing = (found.errors.iter())
            .find(|e| e.hazard == "routing_over_resistors")
            .unwrap_or_else(|| panic!("{class}: no routing error in {:?}", found.errors));
        assert!(
            routing
                .reason
                .contains("X2 (bad): RB has 1 unit in the schematic but 0"),
            "{class}: {}",
            routing.reason
        );
    }
}
