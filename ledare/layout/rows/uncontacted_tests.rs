// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows' rule of which shared regions a row draws without a contact,
//! case by case on each PDK's descriptor (proposals/uncontacted_stacks.md,
//! "Which regions"): the series nodes of a module, rules 1 to 3, a port, a
//! gate, a bulk, a passive's end, a diode's, an instance's pin, a device of
//! two fingers or a multiplier of two, and a MOSFET's own other terminal;
//! and the joins of a planned row, rules 4 to 7, no mark, `/`, `~` at one
//! width and at two, `.`, a dummy group, a mirrored row's images and its
//! axis, the PDK's widest region without a contact, a chain of three and a
//! descriptor without the figure; the regions as the placed rows carry them,
//! and the refusals' words.

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::{
    Connection, Device, Instance, Module, Mosfet, Netlist, PdkCapacitor, PdkDiode, PdkResistor,
    Port, device, module,
};
use devices::mos::{self, Group};

use super::*;
use crate::fixtures::{PDKS, tech, varied};
use crate::planning::MosRow;

/// A MOSFET of one finger, from `s` to `d`, gated by `g`, on the bulk vss.
fn mosfet(d: &str, g: &str, s: &str) -> Mosfet {
    Mosfet {
        d: d.to_string(),
        g: g.to_string(),
        s: s.to_string(),
        b: "vss".to_string(),
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    }
}

fn device(name: &str, kind: device::Kind) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(kind),
        ..Default::default()
    }
}

fn transistor(name: &str, mosfet: Mosfet) -> Device {
    device(name, device::Kind::Mosfet(Box::new(mosfet)))
}

/// A module of `devices`, its ports `ports`, its instances `instances`.
fn module(ports: &[&str], devices: Vec<Device>, instances: Vec<Instance>) -> Module {
    Module {
        name: "block".to_string(),
        ports: ports
            .iter()
            .map(|p| Port {
                name: p.to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices,
            instances,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The series pair: MNA from vss to x, gated by a, MNB from x to y, gated
/// by b, and `more` beside them.
fn series(ports: &[&str], more: Vec<Device>) -> Module {
    let mut devices = vec![
        transistor("MNA", mosfet("x", "a", "vss")),
        transistor("MNB", mosfet("y", "b", "x")),
    ];
    devices.extend(more);
    module(ports, devices, Vec::new())
}

fn pairs(found: &BTreeMap<String, [String; 2]>) -> Vec<(String, [String; 2])> {
    found.iter().map(|(n, p)| (n.clone(), p.clone())).collect()
}

fn pair(net: &str, a: &str, b: &str) -> (String, [String; 2]) {
    (net.to_string(), [a.to_string(), b.to_string()])
}

#[test]
fn a_net_of_two_sources_or_drains_and_nothing_else_is_a_series_node() {
    let found = series_nodes(&series(&["y", "a", "b", "vss"], Vec::new()));
    assert_eq!(pairs(&found), vec![pair("x", "MNA", "MNB")]);
}

#[test]
fn a_port_is_no_series_node() {
    let found = series_nodes(&series(&["x", "y", "a", "b", "vss"], Vec::new()));
    assert_eq!(pairs(&found), Vec::new());
}

#[test]
fn a_third_terminal_makes_no_series_node() {
    let ports = ["y", "a", "b", "vss"];
    let third: Vec<(&str, Device)> = vec![
        ("a gate", transistor("MG", mosfet("vss", "x", "vss"))),
        (
            "a bulk",
            transistor(
                "MW",
                Mosfet {
                    b: "x".to_string(),
                    ..mosfet("vss", "a", "vss")
                },
            ),
        ),
        (
            "a resistor's end",
            device(
                "R1",
                device::Kind::PdkResistor(Box::new(PdkResistor {
                    a: "x".to_string(),
                    b: "y".to_string(),
                    body: "vss".to_string(),
                    ..Default::default()
                })),
            ),
        ),
        (
            "a capacitor's end",
            device(
                "C1",
                device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                    a: "x".to_string(),
                    b: "vss".to_string(),
                    ..Default::default()
                })),
            ),
        ),
        (
            "a diode's",
            device(
                "D1",
                device::Kind::PdkDiode(Box::new(PdkDiode {
                    a: "vss".to_string(),
                    c: "x".to_string(),
                    ..Default::default()
                })),
            ),
        ),
        ("a third source", transistor("MC", mosfet("y", "a", "x"))),
    ];
    for (what, more) in third {
        assert_eq!(
            pairs(&series_nodes(&series(&ports, vec![more]))),
            Vec::new(),
            "{what}"
        );
    }
    // An instance's pin.
    let instance = Instance {
        name: "X1".to_string(),
        module: "child".to_string(),
        connections: vec![Connection {
            port: "p".to_string(),
            net: "x".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut with_instance = series(&ports, Vec::new());
    if let Some(module::Body::Netlist(netlist)) = &mut with_instance.body {
        netlist.instances.push(instance);
    }
    assert_eq!(pairs(&series_nodes(&with_instance)), Vec::new());
}

#[test]
fn a_device_of_more_than_one_gate_makes_no_series_node() {
    let ports = ["y", "a", "b", "vss"];
    for (fingers, multiplier) in [(2, 1), (1, 2)] {
        let devices = vec![
            transistor(
                "MNA",
                Mosfet {
                    fingers,
                    multiplier,
                    ..mosfet("x", "a", "vss")
                },
            ),
            transistor("MNB", mosfet("y", "b", "x")),
        ];
        let found = series_nodes(&module(&ports, devices, Vec::new()));
        assert_eq!(pairs(&found), Vec::new(), "{fingers} x {multiplier}");
    }
}

#[test]
fn a_mosfet_whose_source_and_drain_are_one_net_makes_no_series_node() {
    // Two terminals on x, but of one MOSFET: no two groups face on it.
    let devices = vec![transistor("MS", mosfet("x", "a", "x"))];
    let found = series_nodes(&module(&["a", "vss"], devices, Vec::new()));
    assert_eq!(pairs(&found), Vec::new());
}

/// A group of one finger of `device`, from `s` to `d`, gated by `g`,
/// `width` nm wide.
fn group(device: &str, (s, d, g): (&str, &str, &str), width: i64) -> Group {
    Group {
        device: device.to_string(),
        d: d.to_string(),
        g: g.to_string(),
        s: s.to_string(),
        b: "vss".to_string(),
        polarity: mos::NMOS,
        width,
        length: 500,
        fingers: 1,
        ..Group::default()
    }
}

fn plan(groups: Vec<Group>, marks: &[&str]) -> MosRow {
    MosRow {
        source: None,
        groups,
        symmetric: false,
        images: Vec::new(),
        up: true,
        dummies: 0,
        butted: false,
        marks: marks.iter().map(|m| m.to_string()).collect(),
        uncontacted: Vec::new(),
    }
}

/// The series pair's nodes: x, of MNA and MNB.
fn pair_nodes() -> BTreeMap<String, [String; 2]> {
    series_nodes(&series(&["y", "a", "b", "vss"], Vec::new()))
}

fn pair_row(width_a: i64, width_b: i64, marks: &[&str]) -> MosRow {
    plan(
        vec![
            group("MNA", ("vss", "x", "a"), width_a),
            group("MNB", ("x", "y", "b"), width_b),
        ],
        marks,
    )
}

#[test]
fn a_series_pair_s_region_is_drawn_without_a_contact_unless_a_mark_keeps_it() {
    for name in PDKS {
        let tech = tech(name);
        let nodes = pair_nodes();
        let joins = |row: &MosRow| joins(&tech, row, &nodes).unwrap();
        assert_eq!(
            joins(&pair_row(1000, 1000, &[])),
            vec![0],
            "{name}: no mark"
        );
        assert_eq!(joins(&pair_row(1000, 1000, &["~"])), vec![0], "{name}: ~");
        assert_eq!(
            joins(&pair_row(1000, 1000, &["."])),
            Vec::<usize>::new(),
            "{name}: ."
        );
        assert_eq!(
            joins(&pair_row(1000, 1000, &["/"])),
            Vec::<usize>::new(),
            "{name}: /"
        );
        // At two widths: no shared region without a mark, and a step with
        // one, which keeps its contact.
        assert_eq!(
            joins(&pair_row(1000, 2000, &[])),
            Vec::<usize>::new(),
            "{name}"
        );
        assert_eq!(
            joins(&pair_row(1000, 2000, &["~"])),
            Vec::<usize>::new(),
            "{name}"
        );
        assert_eq!(
            joins(&pair_row(1000, 2000, &["."])),
            Vec::<usize>::new(),
            "{name}"
        );
        // Turned so that its facing ends aren't on x: nothing shared there.
        let mut turned = pair_row(1000, 1000, &[]);
        turned.groups[1] = turned.groups[1].flip();
        assert_eq!(joins(&turned), Vec::<usize>::new(), "{name}: turned");
    }
}

#[test]
fn a_dummy_group_keeps_the_region_that_it_shares() {
    for name in PDKS {
        let tech = tech(name);
        let mut row = pair_row(1000, 1000, &[]);
        row.groups[1].dummy = true;
        assert_eq!(
            joins(&tech, &row, &pair_nodes()).unwrap(),
            Vec::<usize>::new()
        );
    }
}

#[test]
fn a_chain_of_three_s_regions_are_judged_each_on_its_own() {
    let devices = vec![
        transistor("MNA", mosfet("x", "a", "vss")),
        transistor("MNB", mosfet("z", "b", "x")),
        transistor("MNC", mosfet("y", "c", "z")),
    ];
    let nodes = series_nodes(&module(&["y", "a", "b", "c", "vss"], devices, Vec::new()));
    let chain = |marks: &[&str]| {
        plan(
            vec![
                group("MNA", ("vss", "x", "a"), 1000),
                group("MNB", ("x", "z", "b"), 1000),
                group("MNC", ("z", "y", "c"), 1000),
            ],
            marks,
        )
    };
    for name in PDKS {
        let tech = tech(name);
        assert_eq!(joins(&tech, &chain(&[]), &nodes).unwrap(), vec![0, 1]);
        assert_eq!(joins(&tech, &chain(&[".", ""]), &nodes).unwrap(), vec![1]);
        assert_eq!(joins(&tech, &chain(&["", "."]), &nodes).unwrap(), vec![0]);
    }
}

/// Two stacks mirrored about their shared tail: MIL from tail to xl gated
/// by inp and MCL from xl to outl gated by casc, MIR and MCR their images
/// through xr, as uncontacted_mirrored.stk's row `MCL MIL | MIR MCR`; with
/// `more` beside them.
fn mirrored_module(more: Vec<Device>) -> Module {
    let mut devices = vec![
        transistor("MIL", mosfet("xl", "inp", "tail")),
        transistor("MCL", mosfet("outl", "casc", "xl")),
        transistor("MIR", mosfet("xr", "inn", "tail")),
        transistor("MCR", mosfet("outr", "casc", "xr")),
    ];
    devices.extend(more);
    module(
        &["outl", "outr", "inp", "inn", "casc", "vss"],
        devices,
        Vec::new(),
    )
}

fn mirrored_row() -> MosRow {
    // Each half's groups left to right before mirroring: MCL then MIL,
    // their images MCR then MIR, each turned as its twin.
    let mut row = plan(
        vec![
            group("MCL", ("xl", "outl", "casc"), 1000).flip(),
            group("MIL", ("tail", "xl", "inp"), 1000).flip(),
        ],
        &[],
    );
    row.symmetric = true;
    row.images = vec![
        group("MCR", ("xr", "outr", "casc"), 1000).flip(),
        group("MIR", ("tail", "xr", "inn"), 1000).flip(),
    ];
    row
}

#[test]
fn a_mirrored_row_s_region_and_its_image_qualify_together() {
    for name in PDKS {
        let tech = tech(name);
        let row = mirrored_row();
        assert_eq!(row.groups[0].last().unwrap(), "xl");
        assert_eq!(row.images[0].last().unwrap(), "xr");
        assert_eq!(
            joins(&tech, &row, &series_nodes(&mirrored_module(Vec::new()))).unwrap(),
            vec![0]
        );
        // A gate on xl alone: only the region qualifies, so both keep
        // their contacts, and nothing is refused (rule 6).
        let gate = transistor("MG", mosfet("vss", "xl", "vss"));
        let nodes = series_nodes(&mirrored_module(vec![gate]));
        assert_eq!(nodes.keys().collect::<Vec<_>>(), vec!["tail", "xr"]);
        assert_eq!(
            joins(&tech, &row, &nodes).unwrap(),
            Vec::<usize>::new(),
            "{name}"
        );
    }
}

#[test]
fn a_region_at_a_mirrored_row_s_axis_keeps_its_contact() {
    // tail, on MIL's and MIR's sources alone, is a series node, but it
    // stands at the axis, between a group and its own image, which no join
    // of a half's is.
    for name in PDKS {
        let tech = tech(name);
        let nodes = series_nodes(&mirrored_module(Vec::new()));
        assert!(nodes.contains_key("tail"));
        let row = mirrored_row();
        assert_eq!(row.groups[1].last().unwrap(), "tail");
        assert_eq!(joins(&tech, &row, &nodes).unwrap(), vec![0]);
        assert_eq!(
            regions(&MosRow {
                uncontacted: vec![0],
                ..row
            })
            .iter()
            .map(|r| r.net.as_str())
            .collect::<Vec<_>>(),
            vec!["xl", "xr"]
        );
    }
}

#[test]
fn a_region_wider_than_the_pdk_publishes_keeps_its_contact() {
    // sky130A's licon.12, 5.7 um; gf180mcuD publishes none.
    let nodes = pair_nodes();
    let sky = tech("sky130A");
    assert_eq!(sky.pdk().source_drain.widest_uncontacted_nm, 5700);
    assert_eq!(
        joins(&sky, &pair_row(5700, 5700, &[]), &nodes).unwrap(),
        vec![0]
    );
    assert_eq!(
        joins(&sky, &pair_row(5705, 5705, &[]), &nodes).unwrap(),
        Vec::<usize>::new()
    );
    let gf = tech("gf180mcuD");
    assert_eq!(gf.pdk().source_drain.widest_uncontacted_nm, 0);
    assert_eq!(
        joins(&gf, &pair_row(20000, 20000, &[]), &nodes).unwrap(),
        vec![0]
    );
}

#[test]
fn a_descriptor_without_the_figure_draws_every_region_contacted() {
    for name in PDKS {
        let without = varied(name, |pdk| {
            if let Some(figures) = pdk.source_drain.as_option_mut() {
                figures.uncontacted_nm = 0;
            }
        });
        let found = joins(&without, &pair_row(1000, 1000, &[]), &pair_nodes()).unwrap();
        assert_eq!(found, Vec::<usize>::new(), "{name}");
    }
}

#[test]
fn the_regions_name_their_transistors_as_the_row_s_string_does() {
    let row = MosRow {
        uncontacted: vec![0],
        ..mirrored_row()
    };
    let found = regions(&row);
    let words: Vec<(&str, &str, &str, &str)> = found
        .iter()
        .map(|r| {
            (
                r.net.as_str(),
                r.left.as_str(),
                r.right.as_str(),
                r.image.as_str(),
            )
        })
        .collect();
    assert_eq!(
        words,
        vec![("xl", "MCL", "MIL", "xr"), ("xr", "MIR", "MCR", "xl")]
    );
}

fn placed_row(name: &str, row: &MosRow) -> view::Row {
    view::Row {
        name: name.to_string(),
        uncontacted: regions(row)
            .into_iter()
            .map(|r| view::Uncontacted {
                net: r.net,
                left: r.left,
                right: r.right,
                image: r.image,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_join_on_the_net_of_a_region_without_a_contact_is_refused_with_the_way_out() {
    let pair = MosRow {
        uncontacted: vec![0],
        ..pair_row(1000, 1000, &[])
    };
    let rows = vec![
        view::Row {
            name: "pmos".to_string(),
            ..Default::default()
        },
        placed_row("nmos", &pair),
    ];
    let expected = "x is drawn without a contact, between MNA and MNB in the row `nmos`, as \
                    nothing but those two transistors joins it, so the wire finds no contact of \
                    it to join: drop the wire, or write \".\" between MNA and MNB in the row's \
                    string to keep its contact";
    assert_eq!(
        refusal(&rows, "nmos", "x", "the wire").as_deref(),
        Some(expected)
    );
    // Named on another row, its region is still the one that it names.
    assert_eq!(
        refusal(&rows, "pmos", "x", "the wire").as_deref(),
        Some(expected)
    );
    assert_eq!(refusal(&rows, "nmos", "y", "the wire"), None);
    // A mirrored row's region with its image, at the mirrored place.
    let mirrored = vec![placed_row(
        "nmos",
        &MosRow {
            uncontacted: vec![0],
            ..mirrored_row()
        },
    )];
    assert_eq!(
        refusal(&mirrored, "nmos", "xr", "this join").as_deref(),
        Some(
            "xr is drawn without a contact, between MIR and MCR in the row `nmos`, as nothing \
             but those two transistors joins it, so this join finds no contact of it to join: \
             drop this join, or write \".\" between MIR and MCR in the row's string to keep its \
             contact, and its image, xl, at the mirrored place, between MCL and MIL"
        )
    );
}

#[test]
fn a_row_whose_regions_move_its_gates_says_where_a_mark_keeps_them() {
    let chain = plan(
        vec![
            group("MNA", ("vss", "x", "a"), 1000),
            group("MNB", ("x", "z", "b"), 1000),
            group("MNC", ("z", "y", "c"), 1000),
        ],
        &[],
    );
    let one = placed_row(
        "nmos",
        &MosRow {
            uncontacted: vec![0],
            ..chain.clone()
        },
    );
    assert_eq!(
        gates_moved(&one).as_deref(),
        Some(
            "the row `nmos` draws a region without a contact, between MNA and MNB, of x, which \
             stands its gates nearer: write \".\" there, on it, to draw the row with its contacts \
             and its gates where they were"
        )
    );
    let two = placed_row(
        "nmos",
        &MosRow {
            uncontacted: vec![0, 1],
            ..chain.clone()
        },
    );
    assert_eq!(
        gates_moved(&two).as_deref(),
        Some(
            "the row `nmos` draws regions without a contact, between MNA and MNB, of x; between \
             MNB and MNC, of z, which stand its gates nearer: write \".\" there, on each, to draw \
             the row with its contacts and its gates where they were"
        )
    );
    assert_eq!(gates_moved(&placed_row("nmos", &chain)), None);
}
