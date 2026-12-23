// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Reusable Rust harness for the Stick expansion lowering cases ported from
//! `ledare/layout/stick/expansion/lowered_test.py`
//! (`proposals/done/layout_in_rust.md`, step 17, MRs E2–E5).
//!
//! Each fixture is expanded by `stick_declarations` and `stick_expand` on the
//! test block (`block`), its inputs loaded by production `draw_arguments::parse`
//! and `draw_inputs::read`, its rows placed by `rows_placing::placement` and
//! `draw_rows::placed`, its lowering driven through production
//! `draw_lowering::lowered`, each request that it sends the program held to
//! its message's encoding (lowering_cases' `wire_checked`), and
//! `draw_lowering::applied::applied`; the E-phases' parity gates held the
//! requests that production sent byte-for-byte to the base Python
//! recordings at their merges.

pub mod construction_qualification;
pub mod expansion_e2;
pub mod expansion_e3;
pub mod expansion_e4;
pub mod expansion_e5;
pub mod max_centre_distance_joins;
pub mod reaching;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{
    Cell, Geometry, Library, Pin, Placement, Rect as RectMessage, Shape, cell,
};
use circuit_rust_proto::ledare::{Package, Port, port};
use declarations_rust_proto::ledare::procedural::{
    DeclaredIntent, DeclaredPort, Group as DeclaredGroup, Net, Pair, declared_intent,
};
use draw_inputs::Inputs;
use draw_lowering::Said;
use draw_rows::{Drawing, Object};
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::{Rect, Transform};
use graph_rust_proto::ledare::routing as graph;
use lowering_cases::wire_checked;
use lowering_rust_proto::ledare::lowering;
use pdk_classes::{MosfetSize, Pdk};
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use placed_rust_proto::ledare::rows as placed_rows;
use placement_rust_proto::ledare::rows::Placed;
use procedural_finish::netlist::{Connected, Netlist};
use rows_cases::declared::{ground, input, output};
use rows_cases::descriptor;
use statements::{SingleCuts, Stated};

pub const EXPANSION_MESSAGE: &str = "ledare.stick_expansion_test.ExpansionTestParameters";
pub const EXPANSION_PDKS: &str = "gf180mcuD,sky130A";
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// Fixtures whose rows of cells place `cells_block`'s children
/// (`lowered_test.py::_CELLS`).
pub const CELLS_FIXTURES: &[&str] = &[
    "open_cells",
    "open_strap_rail",
    "strap_rail_last",
    "cells_flush",
    "cells_flush_unordered",
    "cells_half_turn_unordered",
    "cells_flush_both",
    "cells_flush_both_open",
    "cells_flush_pair",
    "cells_flush_wide",
    "cells_layers",
    "cells_lowered",
    "cells_through",
    "cells_upright",
    "cells_upright_between",
    "cells_upright_blocked",
    "cells_reserved",
    "cells_over_terminal",
    "cells_outside_ends",
    "cells_unordered_open",
    "cells_unordered_beside",
    "cells_unordered_across",
    "cells_mixed_layers",
    "cells_order_pin",
    "cells_max_centre_distance_pin",
    "cells_max_centre_distance_pin_tight",
    "cells_order_pin_shared",
    "cells_order_pin_shared_chain",
    "cells_order_pin_shared_reversed",
    "cells_order_pin_via",
    "cells_twin_columns",
    "cells_twin_columns_turned",
    "cells_twin_mixed",
    "cells_pin_terminal",
    "cells_pin_wide",
    "cells_pin_wide_gap",
    "cells_rail_pin_columns",
];

pub fn is_cells_fixture(fixture: &str) -> bool {
    CELLS_FIXTURES.contains(&fixture)
}

/// A runfile resolved via the environment variable `var` (`$(rlocationpath ...)`).
pub fn runfile(var: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let rlocation = std::env::var(var).unwrap_or_else(|_| panic!("env var {var} unset"));
    runfiles
        .rlocation(&rlocation)
        .unwrap_or_else(|| panic!("{rlocation} not in runfiles"))
}

/// Path to `fixtures/<name>.stk` in `//ledare/layout/stick/expansion:lowered_fixtures`.
pub fn fixture_path(name: &str) -> PathBuf {
    let anchor = runfile("EXPANSION_FIXTURE_ANCHOR");
    let path = anchor
        .parent()
        .expect("fixture anchor parent")
        .join(format!("{name}.stk"));
    assert!(path.exists(), "fixture not found: {}", path.display());
    path
}

/// Path to `testdata/<name>.stk` in `//ledare/layout/stick/expansion:lowered_fixtures`.
pub fn testdata_path(name: &str) -> PathBuf {
    let anchor = runfile("EXPANSION_FIXTURE_ANCHOR");
    let path = anchor
        .parent()
        .expect("fixture anchor parent")
        .parent()
        .expect("expansion package dir")
        .join("testdata")
        .join(format!("{name}.stk"));
    assert!(path.exists(), "testdata not found: {}", path.display());
    path
}

/// Temporary working directory cleaned up on drop.
pub struct WorkDir(pub PathBuf);

impl WorkDir {
    pub fn new(tag: &str) -> WorkDir {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let call = CALLS.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!(
            "expansion_cases.{tag}.{}.{call}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("work directory");
        WorkDir(dir)
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Extra mirrored pairs declared for specific fixtures (`lowered_test.py::_PAIRS`).
pub fn pairs_of(fixture: &str) -> &'static [(&'static str, &'static str)] {
    match fixture {
        "gates_facing_mirrored" => &[("MA", "MB"), ("MC", "MD")],
        "frames_mirrored" => &[("MA", "MB")],
        "open_groups" | "open_parts" => &[("MA", "MD"), ("MB", "MC")],
        "passive_mirror" => &[("R1", "R2")],
        _ => &[],
    }
}

fn bias(name: &str) -> DeclaredPort {
    DeclaredPort {
        port: MessageField::some(Port {
            name: name.into(),
            direction: port::Direction::INPUT.into(),
            role: port::Role::BIAS.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn supply(name: &str) -> DeclaredPort {
    DeclaredPort {
        port: MessageField::some(Port {
            name: name.into(),
            direction: port::Direction::INOUT.into(),
            role: port::Role::SUPPLY.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn mirrored_intent(a: &str, b: &str) -> DeclaredIntent {
    DeclaredIntent {
        intent: Some(declared_intent::Intent::Mirrored(Box::new(Pair {
            a: a.into(),
            b: b.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn symmetric_intent(a: &str, b: &str) -> DeclaredIntent {
    DeclaredIntent {
        intent: Some(declared_intent::Intent::Symmetric(Box::new(Pair {
            a: a.into(),
            b: b.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn conn_map(pairs: &[(&str, &str)]) -> BTreeMap<String, Connected> {
    pairs
        .iter()
        .map(|&(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect()
}

fn mos_pins(d: &str, g: &str, s: &str, b: &str) -> BTreeMap<String, Connected> {
    [("d", d), ("g", g), ("s", s), ("b", b)]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect()
}

fn res_pins(a: &str, b: &str, body: &str) -> BTreeMap<String, Connected> {
    [("a", a), ("b", b), ("body", body)]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect()
}

fn cap_pins(a: &str, b: &str) -> BTreeMap<String, Connected> {
    [("a", a), ("b", b)]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect()
}

/// The test block of `lowered_test.py::block`: M0, M9, M1, M2, M3, M4,
/// MA..MD, R1, R2, C1, with `Mirrored(("M1", "M2"))` when `mirrored` and any
/// extra `pairs`.
pub fn block(desc: PdkDescriptor, mirrored: bool, pairs: &[(&str, &str)]) -> Package {
    block_grouped(desc, mirrored, pairs, &[])
}

/// [`block`], with each of `groups` a matched group of the same well.
pub fn block_grouped(
    desc: PdkDescriptor,
    mirrored: bool,
    pairs: &[(&str, &str)],
    groups: &[&[&str]],
) -> Package {
    let classes = Pdk::new(desc).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let nmos = core
        .nmos(MosfetSize {
            width_nm: 2000.into(),
            length_nm: 500,
            fingers: 2,
            multiplier: 1,
        })
        .expect("nmos 2um/500nm f=2");
    let pmos = core
        .pmos(MosfetSize {
            width_nm: 2000.into(),
            length_nm: 500,
            fingers: 2,
            multiplier: 1,
        })
        .expect("pmos 2um/500nm f=2");
    let m9 = core
        .nmos(MosfetSize {
            width_nm: 1000.into(),
            length_nm: 500,
            fingers: 1,
            multiplier: 1,
        })
        .expect("nmos 1um/500nm f=1");
    let unit = classes
        .resistor_class("poly_high")
        .expect("poly_high")
        .resistor(2000, None, 1)
        .expect("resistor 2um");
    let cap = classes
        .capacitor_class("mim")
        .expect("mim")
        .capacitor(5000, 5000, 1)
        .expect("cap 5um x 5um");

    let mut netlist = Netlist::default();
    netlist
        .place_device("M0", nmos.clone(), &mos_pins("tail", "bias", "vss", "vss"))
        .expect("M0");
    netlist
        .place_device("M9", m9, &mos_pins("tail", "bias", "vss", "vss"))
        .expect("M9");
    netlist
        .place_device("M1", nmos.clone(), &mos_pins("outn", "inp", "tail", "vss"))
        .expect("M1");
    netlist
        .place_device("M2", nmos.clone(), &mos_pins("outp", "inn", "tail", "vss"))
        .expect("M2");
    netlist
        .place_device("M3", pmos.clone(), &mos_pins("outn", "outn", "vdd", "vdd"))
        .expect("M3");
    netlist
        .place_device("M4", pmos, &mos_pins("outp", "outn", "vdd", "vdd"))
        .expect("M4");
    for (name, drain) in [
        ("MA", "outp"),
        ("MB", "outn"),
        ("MC", "outp"),
        ("MD", "outn"),
    ] {
        netlist
            .place_device(name, nmos.clone(), &mos_pins(drain, "bias", "vss", "vss"))
            .expect(name);
    }
    netlist
        .place_device("R1", unit.clone(), &res_pins("outp", "mid", "vss"))
        .expect("R1");
    netlist
        .place_device("R2", unit, &res_pins("mid", "vss", "vss"))
        .expect("R2");
    netlist
        .place_device("C1", cap, &cap_pins("outp", "vss"))
        .expect("C1");

    if mirrored {
        let expanded =
            procedural_finish::intents::expand(&mirrored_intent("M1", "M2")).expect("M1+M2");
        netlist.add_intents(&expanded);
    }
    for &(a, b) in pairs {
        let expanded = procedural_finish::intents::expand(&mirrored_intent(a, b)).expect("pair");
        netlist.add_intents(&expanded);
    }
    for members in groups {
        let group = DeclaredIntent {
            intent: Some(declared_intent::Intent::Group(Box::new(DeclaredGroup {
                kind: "same_well".into(),
                members: members.iter().map(|m| (*m).to_string()).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let expanded = procedural_finish::intents::expand(&group).expect("group");
        netlist.add_intents(&expanded);
    }
    netlist
        .build(
            "stick_lowered",
            &[
                input("inp"),
                input("inn"),
                bias("bias"),
                output("outp"),
                output("outn"),
                output("mid"),
                supply("vdd"),
                ground("vss"),
            ],
        )
        .expect("stick_lowered")
}

/// A block of three NMOS, MG0, MG1 and MG2, whose gates are the net "g",
/// and two more, MH0 and MH1, whose gates are "h", each beside a device of its
/// own, its spacer, in `spacers`, each a name and a gate length in nm,
/// whose lengths place two rows' gate straps of one net at different places
/// across where a diagram writes each spacer before its gate's device in a
/// row; "g" and "h" stated resistance-critical where `critical`, their
/// devices then diode-connected, so that the rows enclose their cuts as a
/// matched device's, whose pads the lowering holds and the descriptor's
/// least pad doesn't give.
pub fn gates_block(desc: PdkDescriptor, spacers: &[(&str, i64)], critical: bool) -> Package {
    let marks = if critical {
        Marks::Critical(&["MG0", "MG1", "MG2", "MH0", "MH1"])
    } else {
        Marks::None
    };
    gates_block_marked(desc, spacers, &marks)
}

/// Which of `gates_block_marked`'s devices the rows enclose as a matched
/// device's, and by what intent.
pub enum Marks<'a> {
    /// None of them: every device's drain is on "tail".
    None,
    /// Those named, each diode-connected on its gate's net, which is
    /// stated resistance-critical; the others' drains on "tail", so that
    /// they carry no resistance-critical net.
    Critical(&'a [&'a str]),
    /// Each list a matched group of the same well, whose members the
    /// rows enclose as a matched device's but those that a
    /// `no_matched_enclosures` statement names; every drain on "tail".
    Groups(&'a [&'a [&'a str]]),
}

/// `gates_block`'s devices, marked as `marks` says.
pub fn gates_block_marked(desc: PdkDescriptor, spacers: &[(&str, i64)], marks: &Marks) -> Package {
    let classes = Pdk::new(desc).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let nmos = |length_nm: i64| {
        core.nmos(MosfetSize {
            width_nm: 1000.into(),
            length_nm,
            fingers: 1,
            multiplier: 1,
        })
        .expect("nmos 1um")
    };
    let critical: &[&str] = match marks {
        Marks::Critical(devices) => devices,
        Marks::None | Marks::Groups(_) => &[],
    };
    let mut netlist = Netlist::default();
    for (gate, devices) in [("g", &["MG0", "MG1", "MG2"][..]), ("h", &["MH0", "MH1"])] {
        // A resistance-critical net carries a source or drain: its marked
        // devices are diode-connected there.
        for &name in devices {
            let drain = if critical.contains(&name) {
                gate
            } else {
                "tail"
            };
            netlist
                .place_device(name, nmos(500), &mos_pins(drain, gate, "vss", "vss"))
                .expect(name);
        }
        if devices.iter().any(|d| critical.contains(d)) {
            let critical = DeclaredIntent {
                intent: Some(declared_intent::Intent::ResistanceCritical(Box::new(Net {
                    net: gate.into(),
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let expanded = procedural_finish::intents::expand(&critical).expect(gate);
            netlist.add_intents(&expanded);
        }
    }
    if let Marks::Groups(groups) = marks {
        for members in *groups {
            let group = DeclaredIntent {
                intent: Some(declared_intent::Intent::Group(Box::new(DeclaredGroup {
                    kind: "same_well".into(),
                    members: members.iter().map(|m| (*m).to_string()).collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let expanded = procedural_finish::intents::expand(&group).expect("group");
            netlist.add_intents(&expanded);
        }
    }
    for &(name, length) in spacers {
        netlist
            .place_device(name, nmos(length), &mos_pins("tail", "bias", "vss", "vss"))
            .expect(name);
    }
    netlist
        .build(
            "stick_gates",
            &[
                input("g"),
                input("h"),
                bias("bias"),
                output("tail"),
                ground("vss"),
            ],
        )
        .expect("stick_gates")
}

/// A block of two NMOS, MD0 and MD1, whose drains are the net "d", each
/// beside a device of its own, its spacer, in `spacers`, each a name and a
/// gate length in nm, whose drains are "x": the spacers' lengths place two
/// rows' contacts of "d" at different places across where a diagram writes
/// each spacer before its drain's device in a row, as `gates_block` places
/// two rows' gate straps. A third, MD2, of MD0's size, whose drain is "x",
/// which a group may take with one of the two, so that one row's alone is
/// marked. Every gate is "bias" and every source "vss". Each of `groups` a
/// matched group of the same well, whose members the rows enclose as a
/// matched device's (`Contact.matched`).
pub fn contacts_block(desc: PdkDescriptor, spacers: &[(&str, i64)], groups: &[&[&str]]) -> Package {
    let classes = Pdk::new(desc).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let nmos = |length_nm: i64| {
        core.nmos(MosfetSize {
            width_nm: 1000.into(),
            length_nm,
            fingers: 1,
            multiplier: 1,
        })
        .expect("nmos 1um")
    };
    let mut netlist = Netlist::default();
    for (name, drain) in [("MD0", "d"), ("MD1", "d"), ("MD2", "x")] {
        netlist
            .place_device(name, nmos(500), &mos_pins(drain, "bias", "vss", "vss"))
            .expect(name);
    }
    for &(name, length) in spacers {
        netlist
            .place_device(name, nmos(length), &mos_pins("x", "bias", "vss", "vss"))
            .expect(name);
    }
    for members in groups {
        let group = DeclaredIntent {
            intent: Some(declared_intent::Intent::Group(Box::new(DeclaredGroup {
                kind: "same_well".into(),
                members: members.iter().map(|m| (*m).to_string()).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let expanded = procedural_finish::intents::expand(&group).expect("group");
        netlist.add_intents(&expanded);
    }
    netlist
        .build(
            "stick_contacts",
            &[bias("bias"), output("d"), output("x"), ground("vss")],
        )
        .expect("stick_contacts")
}

/// The cells block of `lowered_test.py::cells_block` and its children's module
/// names keyed by their short names in `fixtures/library.txtpb`.
pub fn cells_block(
    desc: PdkDescriptor,
    only: Option<&[&str]>,
) -> (Package, HashMap<String, String>) {
    let classes = Pdk::new(desc).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let nmos = core
        .nmos(MosfetSize {
            width_nm: 1000.into(),
            length_nm: 500,
            fingers: 1,
            multiplier: 1,
        })
        .expect("nmos 1um/500nm");
    let pmos = core
        .pmos(MosfetSize {
            width_nm: 2000.into(),
            length_nm: 500,
            fingers: 1,
            multiplier: 1,
        })
        .expect("pmos 2um/500nm");

    let mut blocks: HashMap<&'static str, Package> = HashMap::new();
    {
        let mut stage = Netlist::default();
        stage
            .place_device("MP", pmos, &mos_pins("y", "a", "vdd", "vdd"))
            .expect("MP");
        stage
            .place_device("MN", nmos.clone(), &mos_pins("y", "a", "vss", "vss"))
            .expect("MN");
        blocks.insert(
            "stage",
            stage
                .build(
                    "stage",
                    &[input("a"), output("y"), supply("vdd"), ground("vss")],
                )
                .expect("stage"),
        );
    }
    for (name, port) in [
        ("plug", ground("vss")),
        ("bar", ground("vss")),
        ("tab", ground("vss")),
        ("big", output("p")),
    ] {
        let mut one = Netlist::default();
        let net = port.port.name.clone();
        one.place_device("MN", nmos.clone(), &mos_pins(&net, &net, &net, &net))
            .expect(name);
        blocks.insert(name, one.build(name, &[port]).expect(name));
    }
    {
        let mut twin = Netlist::default();
        twin.place_device("MN", nmos.clone(), &mos_pins("p", "l", "q", "r"))
            .expect("twin");
        blocks.insert(
            "twin",
            twin.build("twin", &[input("l"), input("r"), output("p"), output("q")])
                .expect("twin"),
        );
    }
    {
        let mut turn = Netlist::default();
        turn.place_device("MN", nmos.clone(), &mos_pins("u", "w", "u", "u"))
            .expect("turn");
        blocks.insert(
            "turn",
            turn.build("turn", &[input("u"), output("w")])
                .expect("turn"),
        );
    }
    {
        let mut tie = Netlist::default();
        tie.place_device("MN", nmos.clone(), &mos_pins("c", "c", "c", "c"))
            .expect("tie");
        blocks.insert("tie", tie.build("tie", &[input("c")]).expect("tie"));
    }
    {
        let mut plank = Netlist::default();
        plank
            .place_device("MN", nmos.clone(), &mos_pins("p", "p", "p", "p"))
            .expect("plank");
        blocks.insert("plank", plank.build("plank", &[input("p")]).expect("plank"));
    }
    {
        let mut strip = Netlist::default();
        strip
            .place_device("MN", nmos, &mos_pins("s", "h", "o", "d"))
            .expect("strip");
        blocks.insert(
            "strip",
            strip
                .build("strip", &[input("d"), input("h"), input("o"), input("s")])
                .expect("strip"),
        );
    }

    type InstanceSpec = (
        &'static str,
        &'static str,
        &'static [(&'static str, &'static str)],
    );
    let instances: &[InstanceSpec] = &[
        (
            "X1",
            "stage",
            &[("a", "bias"), ("y", "mid"), ("vdd", "vdd"), ("vss", "vss")],
        ),
        (
            "X2",
            "stage",
            &[("a", "mid"), ("y", "tail"), ("vdd", "vdd"), ("vss", "vss")],
        ),
        ("X3", "plug", &[("vss", "vss")]),
        ("X4", "bar", &[("vss", "vss")]),
        ("X5", "big", &[("p", "bias")]),
        ("X6", "tab", &[("vss", "vss")]),
        (
            "X7",
            "twin",
            &[("l", "outp"), ("r", "outn"), ("p", "inp"), ("q", "inn")],
        ),
        ("XK", "plank", &[("p", "bias")]),
        (
            "XS",
            "strip",
            &[("d", "tail"), ("h", "mid"), ("o", "bias"), ("s", "vss")],
        ),
        (
            "XU",
            "strip",
            &[("d", "tail"), ("h", "mid"), ("o", "bias"), ("s", "vss")],
        ),
        (
            "XV",
            "strip",
            &[("d", "tail"), ("h", "mid"), ("o", "bias"), ("s", "vss")],
        ),
        (
            "XW",
            "strip",
            &[("d", "tail"), ("h", "mid"), ("o", "bias"), ("s", "vss")],
        ),
    ];

    let mut netlist = Netlist::default();
    let mut placed: BTreeSet<&str> = BTreeSet::new();
    let mut used: BTreeSet<&str> = BTreeSet::new();
    for &(name, child, nets) in instances {
        if let Some(allowed) = only
            && !allowed.contains(&name)
        {
            continue;
        }
        netlist
            .place_instance(name, &blocks[child], &conn_map(nets))
            .expect(name);
        placed.insert(name);
        for &(_, net) in nets {
            used.insert(net);
        }
    }
    if placed.contains("XS") && placed.contains("XU") {
        let expanded =
            procedural_finish::intents::expand(&symmetric_intent("XS", "XU")).expect("XS+XU");
        netlist.add_intents(&expanded);
    }
    let all_ports = [
        bias("bias"),
        input("inp"),
        input("inn"),
        output("outp"),
        output("outn"),
        output("mid"),
        output("tail"),
        supply("vdd"),
        ground("vss"),
    ];
    let ports: Vec<DeclaredPort> = all_ports
        .into_iter()
        .filter(|p| used.contains(p.port.name.as_str()))
        .collect();
    let parent = netlist
        .build("stick_lowered_cells", &ports)
        .expect("stick_lowered_cells");
    let modules = blocks
        .into_iter()
        .map(|(k, b)| (k.to_string(), b.top))
        .collect();
    (parent, modules)
}

/// Encoded single-cell `Library` for each child cell in `fixtures/library.binpb`,
/// renamed to its module digest from `modules` on `pdk_name`
/// (`lowered_test.py::children`).
pub fn child_libraries(
    modules: &HashMap<String, String>,
    pdk_name: &str,
) -> Vec<(String, Vec<u8>)> {
    let bytes = std::fs::read(runfile("EXPANSION_LIBRARY")).expect("fixture library");
    let library = Library::decode_from_slice(&bytes).expect("decode fixture library");
    library
        .cells
        .into_iter()
        .map(|mut cell| {
            let short = cell.name.clone();
            let module = modules
                .get(&short)
                .unwrap_or_else(|| panic!("no module digest for fixture cell {short}"));
            cell.name.clone_from(module);
            let alone = Library {
                pdk: pdk_name.to_string(),
                top: module.clone(),
                cells: vec![cell],
                ..Default::default()
            };
            (
                format!("fixtures/library.txtpb's {short}"),
                alone.encode_to_vec(),
            )
        })
        .collect()
}

fn write_variant(work: &Path, pdk_name: &str, desc: &PdkDescriptor, package: &Package) -> String {
    let params_file = work.join("parameters.binpb");
    let params_text_file = work.join("parameters.txtpb");
    let circuit_file = work.join("circuit.binpb");
    let images_file = work.join("images.binpb");
    let pdk_file = work.join("pdk.binpb");
    std::fs::write(&params_file, b"").expect("write parameters");
    std::fs::write(
        &params_text_file,
        format!(
            "# proto-file: ledare/layout/stick/expansion/expansion_test.proto\n\
             # proto-message: {EXPANSION_MESSAGE}\n"
        ),
    )
    .expect("write parameters.txtpb");
    std::fs::write(&circuit_file, package.encode_to_vec()).expect("write circuit");
    // lowered_test.py passes empty net images (`b""`).
    std::fs::write(&images_file, b"").expect("write images");
    std::fs::write(&pdk_file, desc.encode_to_vec()).expect("write pdk");
    format!(
        "--variant=fixture:{pdk_name}:{}:{}:{}:{}",
        params_file.display(),
        circuit_file.display(),
        images_file.display(),
        pdk_file.display(),
    )
}

fn read_inputs(
    work: &Path,
    pdk_name: &str,
    diagram_path: &Path,
    decl_path: &Path,
    stmt_path: &Path,
    children: &[(String, Vec<u8>)],
    subcells: Option<(&Path, &Path)>,
) -> Inputs {
    let mut argv: Vec<OsString> = vec![
        "draw".into(),
        "--block=fixture".into(),
        "--variant=fixture".into(),
        format!("--pdk={pdk_name}").into(),
        format!(
            "--descriptors={}",
            runfile("EXPANSION_DESCRIPTORS").display()
        )
        .into(),
        format!("--pdks={EXPANSION_PDKS}").into(),
        format!(
            "--parameters-text={}",
            work.join("parameters.txtpb").display()
        )
        .into(),
        format!("--parameters={}", work.join("parameters.binpb").display()).into(),
        format!("--circuit-in={}", work.join("circuit.binpb").display()).into(),
        format!("--pdk-descriptor={}", work.join("pdk.binpb").display()).into(),
        format!("--diagram={}", diagram_path.display()).into(),
        format!("--pdk-descriptors={}", runfile("PDK_DESCRIPTORS").display()).into(),
        format!("--images={}", work.join("images.binpb").display()).into(),
        format!("--declarations={}", decl_path.display()).into(),
        format!("--statements={}", stmt_path.display()).into(),
        format!("--rows={}", work.join("rows.binpb").display()).into(),
        format!("--expanded={}", work.join("expanded.binpb").display()).into(),
        format!("--gds={}", work.join("out.gds").display()).into(),
        format!("--cells={}", work.join("out.cells.binpb").display()).into(),
        format!("--drawing={}", work.join("out.drawing.binpb").display()).into(),
        format!(
            "--drawn-circuit={}",
            work.join("out.drawn_circuit.binpb").display()
        )
        .into(),
        format!("--circuit={}", work.join("out.circuit.binpb").display()).into(),
    ];
    for (k, (target, bytes)) in children.iter().enumerate() {
        let path = work.join(format!("child_{k}.cells.binpb"));
        std::fs::write(&path, bytes).expect("write child cells");
        argv.push(format!("--child-cells={target}|{}", path.display()).into());
    }
    if let Some((parts_dir, cells_dir)) = subcells {
        argv.push(format!("--subcells={}", parts_dir.display()).into());
        argv.push(format!("--subcell-cells={}", cells_dir.display()).into());
    }
    let arguments = draw_arguments::parse(&argv)
        .unwrap_or_else(|r| panic!("draw_arguments::parse failed: {}", r.words()));
    draw_inputs::read(&arguments)
        .unwrap_or_else(|f| panic!("draw_inputs::read failed: {}", f.said()))
}

fn run_stick_declarations(
    diagram: &Path,
    variant_flag: &str,
    decl_out: &Path,
    stmt_out: &Path,
    subcells: Option<(usize, &Path, &Path)>,
) {
    let mut args = vec![
        format!("--diagram={}", diagram.display()),
        format!(
            "--descriptors={}",
            runfile("EXPANSION_DESCRIPTORS").display()
        ),
        format!("--message={EXPANSION_MESSAGE}"),
        format!("--pdks={EXPANSION_PDKS}"),
        format!("--pdk-descriptors={}", runfile("PDK_DESCRIPTORS").display()),
        variant_flag.to_string(),
        format!("--output={}", decl_out.display()),
        format!("--statements={}", stmt_out.display()),
        "--allow-unpinned-ports".to_string(),
    ];
    if let Some((depth, subcells_dir, source_dir)) = subcells {
        args.push(format!("--subcell-depth={depth}"));
        args.push(format!("--subcells={}", subcells_dir.display()));
        args.push(format!("--source={}", source_dir.display()));
    }
    let ran = Command::new(runfile("STICK_DECLARATIONS"))
        .args(&args)
        .output()
        .expect("stick_declarations runs");
    assert!(
        ran.status.success(),
        "stick_declarations failed on {}:\n{}\n{}",
        diagram.display(),
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr),
    );
}

pub fn run_stick_expand_raw(
    diagram: &Path,
    variant_flag: &str,
    rows_path: &Path,
    expanded_out: &Path,
    subcells_parts: Option<&Path>,
) -> Output {
    let mut args = vec![
        format!("--diagram={}", diagram.display()),
        format!(
            "--descriptors={}",
            runfile("EXPANSION_DESCRIPTORS").display()
        ),
        format!("--message={EXPANSION_MESSAGE}"),
        format!("--pdks={EXPANSION_PDKS}"),
        format!("--pdk-descriptors={}", runfile("PDK_DESCRIPTORS").display()),
        variant_flag.to_string(),
        format!("--rows={}", rows_path.display()),
        format!("--output={}", expanded_out.display()),
        "--allow-unpinned-ports".to_string(),
    ];
    if let Some(parts) = subcells_parts {
        args.push(format!("--subcells={}", parts.display()));
    }
    Command::new(runfile("STICK_EXPAND"))
        .args(&args)
        .output()
        .expect("stick_expand runs")
}

pub fn run_stick_expand(
    diagram: &Path,
    variant_flag: &str,
    rows_path: &Path,
    expanded_out: &Path,
    subcells_parts: Option<&Path>,
) -> Expanded {
    let ran = run_stick_expand_raw(
        diagram,
        variant_flag,
        rows_path,
        expanded_out,
        subcells_parts,
    );
    assert!(
        ran.status.success(),
        "stick_expand failed on {}:\n{}\n{}",
        diagram.display(),
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr),
    );
    Expanded::decode_from_slice(&std::fs::read(expanded_out).expect("expanded.binpb"))
        .expect("Expanded decode")
}

/// Copies `level_1/<def>/part.binpb` from `subcells_dir` to `parts_dir`,
/// matching `diagram.py::called_parts`.
fn copy_called_parts(subcells_dir: &Path, parts_dir: &Path) {
    std::fs::create_dir_all(parts_dir).expect("parts dir");
    let level = subcells_dir.join("level_1");
    if !level.is_dir() {
        return;
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&level)
        .expect("read level_1")
        .map(|e| e.expect("level_1 entry").path())
        .collect();
    entries.sort();
    for at in entries {
        let name = at.file_name().expect("subcell dir name");
        let dst = parts_dir.join("level_1").join(name);
        std::fs::create_dir_all(&dst).expect("part dir");
        std::fs::copy(at.join("part.binpb"), dst.join("part.binpb")).expect("copy part.binpb");
    }
}

/// Single derived source file written into `source_dir` by `stick_declarations`,
/// matching `diagram.py::derived_source`.
fn derived_source(source_dir: &Path) -> PathBuf {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(source_dir)
        .expect("read source dir")
        .map(|e| e.expect("source entry").path())
        .collect();
    entries.sort();
    assert_eq!(
        entries.len(),
        1,
        "{}: expected 1 derived source file, found {}",
        source_dir.display(),
        entries.len()
    );
    entries.pop().expect("single derived source")
}

/// Hand-drawn subcell `Library` (`lowered_test.py::_subcell_cells`): each
/// instance of `placed` at its transform, its child's cell among the library's
/// cells, its pins passed through on the block's nets, marked `subcell = true`,
/// and drawing `own` shapes of its own.
fn subcell_cells(
    package: &Package,
    kids: &[(String, Vec<u8>)],
    name: &str,
    placed: &[(&str, Transform)],
    pdk_name: &str,
    own: &[Shape],
) -> Library {
    let top_name = format!("{}/{name}", package.top);
    let mut top_geom = Geometry {
        subcell: true,
        shapes: own.to_vec(),
        ..Default::default()
    };
    let by_module: HashMap<String, Library> = kids
        .iter()
        .map(|(_, bytes)| {
            let lib = Library::decode_from_slice(bytes).expect("decode child library");
            (lib.top.clone(), lib)
        })
        .collect();
    let top_module = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .expect("top module");
    let instances: HashMap<&str, &circuit_rust_proto::ledare::Instance> =
        draw_finishing::instances(top_module)
            .iter()
            .map(|i| (i.name.as_str(), i))
            .collect();
    let mut extra_cells: Vec<Cell> = Vec::new();
    let mut copied: BTreeSet<String> = BTreeSet::new();
    for &(instance_name, t) in placed {
        let inst = instances[instance_name];
        let module = &inst.module;
        let child = &by_module[module];
        if copied.insert(module.clone()) {
            extra_cells.extend(child.cells.iter().cloned());
        }
        top_geom.placements.push(Placement {
            name: instance_name.into(),
            cell: module.clone(),
            x: t.x,
            y: t.y,
            rotation: t.rotation,
            mirror: t.mirror,
            ..Default::default()
        });
        let nets: HashMap<&str, &str> = inst
            .connections
            .iter()
            .map(|c| (c.port.as_str(), c.net.as_str()))
            .collect();
        let matching: Vec<&Cell> = child.cells.iter().filter(|c| &c.name == module).collect();
        let [child_cell] = matching.as_slice() else {
            panic!("expected 1 cell {module}, got {}", matching.len());
        };
        let Some(cell::Body::Geometry(child_geom)) = &child_cell.body else {
            panic!("child cell {module} has no geometry");
        };
        for pin in &child_geom.pins {
            let moved = t.rect(&cell_tree::rect(pin.rect.as_option()));
            top_geom.pins.push(Pin {
                net: nets[pin.net.as_str()].into(),
                layer: pin.layer.clone(),
                rect: MessageField::some(RectMessage {
                    x0: moved.x0,
                    y0: moved.y0,
                    x1: moved.x1,
                    y1: moved.y1,
                    ..Default::default()
                }),
                ..Default::default()
            });
        }
    }
    let mut cells = Vec::with_capacity(1 + extra_cells.len());
    cells.push(Cell {
        name: top_name.clone(),
        body: Some(cell::Body::Geometry(Box::new(top_geom))),
        ..Default::default()
    });
    cells.extend(extra_cells);
    Library {
        pdk: pdk_name.into(),
        top: top_name,
        cells,
        ..Default::default()
    }
}

/// Parameters for a `SubcellReservedTest` lowering case.
pub struct SubcellSpec<'a> {
    pub tag: &'a str,
    pub text: &'a str,
    pub pdk_name: &'a str,
    pub only: &'a [&'a str],
    pub cells: &'a [(&'a str, &'a [(&'a str, Transform)])],
    pub depth: usize,
    pub shapes: &'a [Shape],
}

/// Placed rows and drawing before expansion (`lowered_test.py::LoweredTest.placed`).
pub struct PlacedFixture {
    pub drawing: Drawing,
    pub inputs: Inputs,
    pub rows: Placed,
    pub work: WorkDir,
    pub variant_flag: String,
    pub diagram_path: PathBuf,
    pub rows_path: PathBuf,
}

impl PlacedFixture {
    /// Expands declarations and places `fixture` on `pdk_name`, mirroring
    /// `lowered_test.py::LoweredTest.placed`.
    pub fn place(fixture: &str, pdk_name: &str, mirrored: bool) -> PlacedFixture {
        let desc = descriptor(pdk_name);
        let (package, children) = if is_cells_fixture(fixture) {
            let (parent, modules) = cells_block(desc.clone(), None);
            let kids = child_libraries(&modules, pdk_name);
            (parent, kids)
        } else {
            (block(desc.clone(), mirrored, pairs_of(fixture)), Vec::new())
        };
        Self::place_with(
            fixture,
            pdk_name,
            &desc,
            &package,
            children,
            fixture_path(fixture),
        )
    }

    /// Expands declarations and places the diagram at `diagram_path` of
    /// `package`, with `children`'s cells, on `pdk_name`, whose descriptor
    /// `desc` is, as [`PlacedFixture::place`] places a fixture of the
    /// fixtures' block: for a diagram of a block of its own.
    pub fn place_with(
        fixture: &str,
        pdk_name: &str,
        desc: &PdkDescriptor,
        package: &Package,
        children: Vec<(String, Vec<u8>)>,
        diagram_path: PathBuf,
    ) -> PlacedFixture {
        Self::place_stated(
            fixture,
            pdk_name,
            desc,
            package,
            children,
            diagram_path,
            &[],
        )
    }

    /// [`PlacedFixture::place_with`], with `stated` stated after the
    /// diagram's statements, as the framework states a block's parameters'
    /// statements (`no_matched_enclosures`) before the rows are placed.
    pub fn place_stated(
        fixture: &str,
        pdk_name: &str,
        desc: &PdkDescriptor,
        package: &Package,
        children: Vec<(String, Vec<u8>)>,
        diagram_path: PathBuf,
        stated: &[Stated],
    ) -> PlacedFixture {
        let work = WorkDir::new(fixture);
        let variant_flag = write_variant(&work.0, pdk_name, desc, package);

        let decl_path = work.0.join("declarations.binpb");
        let stmt_path = work.0.join("statements.binpb");
        run_stick_declarations(&diagram_path, &variant_flag, &decl_path, &stmt_path, None);
        Self::placed_in(
            fixture,
            pdk_name,
            work,
            variant_flag,
            diagram_path,
            &children,
            stated,
        )
    }

    /// This fixture's diagram placed again in the process, of `package`,
    /// in a working directory of its own named after `fixture`: its
    /// declarations, which the diagram alone gives, read again from this
    /// fixture's, its inputs read and its rows placed and drawn as
    /// [`PlacedFixture::place_stated`] places them, running no program.
    pub fn again(&self, fixture: &str, package: &Package) -> PlacedFixture {
        let work = WorkDir::new(fixture);
        let pdk_name = self.inputs.tech.pdk().name.clone();
        let desc = self.inputs.tech.pdk().clone();
        let variant_flag = write_variant(&work.0, &pdk_name, &desc, package);
        for file in ["declarations.binpb", "statements.binpb"] {
            std::fs::copy(self.work.0.join(file), work.0.join(file)).expect("the declarations");
        }
        let children: Vec<(String, Vec<u8>)> = Vec::new();
        Self::placed_in(
            fixture,
            &pdk_name,
            work,
            variant_flag,
            self.diagram_path.clone(),
            &children,
            &[],
        )
    }

    /// The rows of the diagram at `diagram_path`, whose declarations and
    /// variant `work` holds, placed and drawn.
    fn placed_in(
        fixture: &str,
        pdk_name: &str,
        work: WorkDir,
        variant_flag: String,
        diagram_path: PathBuf,
        children: &[(String, Vec<u8>)],
        stated: &[Stated],
    ) -> PlacedFixture {
        let decl_path = work.0.join("declarations.binpb");
        let stmt_path = work.0.join("statements.binpb");
        let mut inputs = read_inputs(
            &work.0,
            pdk_name,
            &diagram_path,
            &decl_path,
            &stmt_path,
            children,
            None,
        );
        inputs
            .statements
            .statements
            .extend(stated.iter().map(statements::to_message));
        let child_libs: Vec<Library> = inputs
            .children
            .iter()
            .filter_map(|c| c.library().cloned())
            .collect();
        let carried = rows_placing::Carried {
            modules: !child_libs.is_empty(),
            cells: child_libs,
            subcells: Vec::new(),
            ..Default::default()
        };
        let found = rows_placing::placement(
            &rows_placing::Inputs {
                block: "fixture",
                parameters: &inputs.parameters,
                package: &inputs.package,
                tech: &inputs.tech,
                declarations: &inputs.declarations,
                statements: &inputs.statements,
                part: None,
                form: rows_placing::Form::Diagram,
            },
            carried,
        )
        .unwrap_or_else(|failed| {
            panic!("rows_placing failed for {fixture} ({pdk_name}): {failed:?}")
        });

        let rows_bytes = found
            .placed
            .rows
            .as_option()
            .map(Message::encode_to_vec)
            .unwrap_or_default();
        let rows_path = work.0.join("rows.binpb");
        std::fs::write(&rows_path, &rows_bytes).expect("write rows");

        let drawing = draw_rows::placed("fixture", rows_path.as_os_str(), &mut inputs)
            .unwrap_or_else(|failure| {
                panic!("draw_rows::placed failed for {fixture}: {failure:?}")
            });
        let rows = draw_lowering::placed_of(&drawing).expect("placed_of");
        PlacedFixture {
            drawing,
            inputs,
            rows,
            work,
            variant_flag,
            diagram_path,
            rows_path,
        }
    }

    /// Runs `stick_expand` on this placed fixture, returning the raw process output.
    pub fn expand_raw(&self) -> Output {
        run_stick_expand_raw(
            &self.diagram_path,
            &self.variant_flag,
            &self.rows_path,
            &self.work.0.join("expanded.binpb"),
            None,
        )
    }

    /// Runs `stick_expand` on this placed fixture, asserting success.
    pub fn expand(&self) -> Expanded {
        run_stick_expand(
            &self.diagram_path,
            &self.variant_flag,
            &self.rows_path,
            &self.work.0.join("expanded.binpb"),
            None,
        )
    }
}

/// Failure of a lowering in `lower`: the `draw_lowering::Refusal` (both its
/// `draw_inputs::Failure` variant and any structured `LoweringRefusal`) and
/// the `Expanded` message it failed on.
pub struct LoweringFailed {
    pub refusal: draw_lowering::Refusal,
    pub expanded: Expanded,
    pub rows: Placed,
}

/// A lowered fixture matching `lowered_test.py::LoweredTest.lowered`: its
/// applied `Drawing`, `Inputs`, `Expanded`, checked `Graph`, final `Drawn`,
/// and placed `Rows` (after widening if `Decision` occurred).
pub struct LoweredFixture {
    pub drawing: Drawing,
    pub inputs: Inputs,
    pub expanded: Expanded,
    pub graph: graph::Graph,
    pub drawn: lowering::Drawn,
    pub rows: Placed,
}

impl LoweredFixture {
    /// Lowers and applies an explicit `Expanded` message on `placed` through
    /// production `draw_lowering::lowered`. When `require_shapes` is true,
    /// asserts that at least one routed shape was drawn.
    pub fn lower_expanded(
        placed: PlacedFixture,
        diagram_name: &str,
        expanded: Expanded,
        require_shapes: bool,
    ) -> Result<LoweredFixture, Box<LoweringFailed>> {
        Self::lowered_by(placed, diagram_name, expanded, require_shapes, true)
    }

    /// [`LoweredFixture::lower_expanded`] with the lowering's program run as
    /// the runfiles give it, its requests unrecorded: for a caller that
    /// lowers so many placements (the construction qualification's) that
    /// `wire_checked`'s stand-in, a script written afresh for each
    /// lowering, costs more than the lowering, as a fresh executable's
    /// first run does on macOS. The other cases hold the requests to their
    /// encoding.
    pub fn lower_expanded_unrecorded(
        placed: PlacedFixture,
        diagram_name: &str,
        expanded: Expanded,
        require_shapes: bool,
    ) -> Result<LoweredFixture, Box<LoweringFailed>> {
        Self::lowered_by(placed, diagram_name, expanded, require_shapes, false)
    }

    /// `expanded` lowered on `placed` and applied, its requests held to
    /// their encoding (`wire_checked`) where `checked`.
    fn lowered_by(
        mut placed: PlacedFixture,
        diagram_name: &str,
        expanded: Expanded,
        require_shapes: bool,
        checked: bool,
    ) -> Result<LoweredFixture, Box<LoweringFailed>> {
        let said = Said {
            block: "fixture",
            name: diagram_name,
            path: placed.diagram_path.as_os_str(),
            script: false,
        };
        let mut lower =
            || draw_lowering::lowered(&mut placed.drawing, &placed.inputs, &expanded, &said, &[]);
        let outcome = if checked {
            wire_checked(lower)
        } else {
            lower()
        };

        match outcome {
            Ok(lowered) => {
                if require_shapes {
                    assert!(
                        !lowered.drawn.shapes.is_empty(),
                        "{diagram_name}: no routed shapes"
                    );
                }
                draw_lowering::applied::applied(
                    &mut placed.drawing,
                    &placed.inputs,
                    &lowered.result,
                    lowered.moved,
                    &lowered.choices,
                )
                .unwrap_or_else(|r| {
                    panic!("applied failed for {diagram_name}: {}", r.failure.said())
                });
                let rows =
                    draw_lowering::placed_of(&placed.drawing).expect("placed_of after apply");
                let graph = expanded.graph.as_option().cloned().unwrap_or_default();
                Ok(LoweredFixture {
                    drawing: placed.drawing,
                    inputs: placed.inputs,
                    expanded,
                    graph,
                    drawn: lowered.drawn,
                    rows,
                })
            }
            Err(refusal) => Err(Box::new(LoweringFailed {
                refusal,
                expanded,
                rows: placed.rows,
            })),
        }
    }

    /// Expands, places, lowers and applies `fixture` on `pdk_name` through
    /// production `draw_lowering::lowered`, mirroring
    /// `lowered_test.py::LoweredTest.lowered`.
    pub fn lower(
        fixture: &str,
        pdk_name: &str,
        mirrored: bool,
    ) -> Result<LoweredFixture, Box<LoweringFailed>> {
        let placed = PlacedFixture::place(fixture, pdk_name, mirrored);
        let expanded = placed.expand();
        let diagram_name = format!("{fixture}.stk");
        Self::lower_expanded(placed, &diagram_name, expanded, true)
    }

    /// Like `lower`, but allows the lowering to draw zero routed shapes (e.g.
    /// `strap_pin_mim` on `gf180mcuD`, whose lone terminal is its own pin).
    pub fn lower_allowing_empty(
        fixture: &str,
        pdk_name: &str,
        mirrored: bool,
    ) -> Result<LoweredFixture, Box<LoweringFailed>> {
        let placed = PlacedFixture::place(fixture, pdk_name, mirrored);
        let expanded = placed.expand();
        let diagram_name = format!("{fixture}.stk");
        Self::lower_expanded(placed, &diagram_name, expanded, false)
    }

    /// Places and lowers a diagram with hand-drawn subcells
    /// (`lowered_test.py::SubcellReservedTest.lowered`).
    pub fn lower_subcell(spec: &SubcellSpec<'_>) -> Result<LoweredFixture, Box<LoweringFailed>> {
        let desc = descriptor(spec.pdk_name);
        let (package, modules) = cells_block(desc.clone(), Some(spec.only));
        let kids = child_libraries(&modules, spec.pdk_name);

        let work = WorkDir::new(spec.tag);
        let block_diagram = work.0.join("block.stk");
        std::fs::write(&block_diagram, spec.text).expect("write block.stk");
        let variant_flag = write_variant(&work.0, spec.pdk_name, &desc, &package);

        let subcells_dir = work.0.join("subcells");
        let parts_dir = work.0.join("parts");
        let source_dir = work.0.join("source");
        let decl_path = work.0.join("declarations.binpb");
        let stmt_path = work.0.join("statements.binpb");
        run_stick_declarations(
            &block_diagram,
            &variant_flag,
            &decl_path,
            &stmt_path,
            Some((spec.depth, &subcells_dir, &source_dir)),
        );
        copy_called_parts(&subcells_dir, &parts_dir);

        // Build each subcell's `Library` directly from `spec.cells` (matching
        // `lowered_test.py::SubcellReservedTest`'s boundary: for the depth-two
        // case `wrap`, `wrap`'s cell already places `X5`, so placement and
        // finishing of `held` inside `wrap` are not exercised here).
        let subcell_cells_dir = work.0.join("subcell_cells");
        for &(subcell_name, placed_list) in spec.cells {
            let lib = subcell_cells(
                &package,
                &kids,
                subcell_name,
                placed_list,
                spec.pdk_name,
                spec.shapes,
            );
            let dir = subcell_cells_dir.join(subcell_name);
            std::fs::create_dir_all(&dir).expect("subcell cells dir");
            std::fs::write(dir.join("cells.binpb"), lib.encode_to_vec())
                .expect("write subcell cells.binpb");
        }

        let derived = derived_source(&source_dir);
        let mut inputs = read_inputs(
            &work.0,
            spec.pdk_name,
            &derived,
            &decl_path,
            &stmt_path,
            &kids,
            Some((&parts_dir, &subcell_cells_dir)),
        );
        let child_libs: Vec<Library> = inputs
            .children
            .iter()
            .filter_map(|c| c.library().cloned())
            .collect();
        let carried = rows_placing::Carried {
            modules: !child_libs.is_empty(),
            cells: child_libs,
            subcells: inputs.subcells.clone(),
            ..Default::default()
        };
        let found = rows_placing::placement(
            &rows_placing::Inputs {
                block: "fixture",
                parameters: &inputs.parameters,
                package: &inputs.package,
                tech: &inputs.tech,
                declarations: &inputs.declarations,
                statements: &inputs.statements,
                part: None,
                form: rows_placing::Form::Diagram,
            },
            carried,
        )
        .unwrap_or_else(|failed| {
            panic!(
                "rows_placing failed for subcell {} ({}): {failed:?}",
                spec.tag, spec.pdk_name
            )
        });
        let rows_bytes = found
            .placed
            .rows
            .as_option()
            .map(Message::encode_to_vec)
            .unwrap_or_default();
        let rows_path = work.0.join("rows.binpb");
        std::fs::write(&rows_path, &rows_bytes).expect("write rows");

        let drawing = draw_rows::placed("fixture", rows_path.as_os_str(), &mut inputs)
            .unwrap_or_else(|failure| {
                panic!("draw_rows::placed failed for {}: {failure:?}", spec.tag)
            });
        let rows = draw_lowering::placed_of(&drawing).expect("placed_of");
        let expanded = run_stick_expand(
            &derived,
            &variant_flag,
            &rows_path,
            &work.0.join("expanded.binpb"),
            Some(&parts_dir),
        );
        let diagram_name = derived
            .file_name()
            .expect("derived source name")
            .to_string_lossy()
            .into_owned();
        let placed = PlacedFixture {
            drawing,
            inputs,
            rows,
            work,
            variant_flag,
            diagram_path: derived,
            rows_path,
        };
        Self::lower_expanded(placed, &diagram_name, expanded, false)
    }

    /// Statements of the expansion (`lowered_test.py::LoweredTest.statements`).
    pub fn statements(&self) -> Vec<Stated> {
        self.expanded
            .statements
            .iter()
            .map(|m| statements::from_message(m).expect("valid expanded statement"))
            .collect()
    }

    /// Statements that the rows draw by (`lowered_test.py::LoweredTest.drawn_by`).
    pub fn drawn_by(&self) -> Vec<Stated> {
        self.inputs
            .statements
            .statements
            .iter()
            .map(|m| statements::from_message(m).expect("valid drawn_by statement"))
            .collect()
    }

    /// `SingleCuts` statements currently stated on `drawing` (`layout.single_cuts()`).
    pub fn drawing_single_cuts(&self) -> Vec<SingleCuts> {
        self.drawing
            .statements
            .records()
            .iter()
            .filter_map(|r| match &r.object {
                Object::Stated(Stated::SingleCuts(sc)) => Some(sc.clone()),
                _ => None,
            })
            .collect()
    }

    /// The gaps between `self.rows`'s rows, top to bottom, between their envelopes.
    pub fn gaps(&self) -> Vec<i64> {
        gaps_of(&self.rows)
    }

    /// MA's and MB's channel centroids across y, rounded to the nearest half-nm
    /// (returned as integer half-nm, matching Python's `round(2 * moment / area)`).
    pub fn centroids_half_nm(&self) -> BTreeSet<i64> {
        centroids_half_nm_of(&self.rows)
    }

    /// Map from node name to `(x, y)` coordinates (`lowered_test.py::points`).
    pub fn points(&self) -> HashMap<&str, (i64, i64)> {
        self.drawn
            .points
            .iter()
            .map(|p| (p.name.as_str(), (p.x, p.y)))
            .collect()
    }

    /// Map from object name to placed `Object` (`objects_of(self.rows)`).
    pub fn objects(&self) -> HashMap<&str, &placed_rows::Object> {
        self.rows
            .rows
            .as_option()
            .map(|r| r.objects.iter().map(|o| (o.name.as_str(), o)).collect())
            .unwrap_or_default()
    }

    /// Bounding box of the cell — its shapes, pins, and any placed child or
    /// subcell cells (`Cell.bbox`), via production `draw_finishing::cells::bounds`.
    pub fn bbox(&self) -> Rect {
        let top = &self.inputs.package.top;
        let mut cells = vec![draw_finishing::cell_message(top, &self.drawing.cell)];
        let mut seen: BTreeSet<String> = [top.clone()].into_iter().collect();
        for child in self.inputs.children.iter() {
            if let Some(lib) = child.library() {
                for cell in &lib.cells {
                    if seen.insert(cell.name.clone()) {
                        cells.push(cell.clone());
                    }
                }
            }
        }
        for subcell in &self.inputs.subcells {
            if let Some(lib) = subcell.cells.as_option() {
                for cell in &lib.cells {
                    if seen.insert(cell.name.clone()) {
                        cells.push(cell.clone());
                    }
                }
            }
        }
        let library = cell_rust_proto::ledare::Library {
            top: top.clone(),
            pdk: self.inputs.tech.pdk().name.clone(),
            cells,
            ..Default::default()
        };
        let tree = cell_tree::Tree::read(library.encode_to_vec()).expect("cell tree");
        draw_finishing::cells::bounds(&tree, 0)
            .expect("cell bounds")
            .expect("non-empty cell bbox")
    }

    /// Bounding box of the placed rows' shapes (`NativeRows.bbox`), before
    /// routing.
    pub fn rows_bbox(&self) -> Rect {
        let shapes = self
            .rows
            .rows
            .as_option()
            .map(|r| r.shapes.as_slice())
            .unwrap_or_default();
        Rect::bounding(shapes.iter().map(|s| cell_tree::rect(s.rect.as_option())))
            .expect("non-empty rows bbox")
    }

    /// Cell pins as `(net, Rect)` for `pinning::unreached`.
    pub fn pin_rects(&self) -> Vec<(&str, Rect)> {
        self.drawing
            .cell
            .pins
            .iter()
            .map(|p| (p.net.as_str(), cell_tree::rect(p.rect.as_option())))
            .collect()
    }

    /// Map from placed row pin name to its `Shape` (`self.rows.pins`).
    pub fn row_pins(&self) -> HashMap<&str, &cell_rust_proto::ledare::Shape> {
        self.rows
            .rows
            .as_option()
            .map(|r| {
                r.pins
                    .iter()
                    .filter_map(|p| Some((p.name.as_str(), p.shape.as_option()?)))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Rectangle of the placed row pin named `name` (`self.rows.pins[name].rect`).
    pub fn pin_rect(&self, name: &str) -> Rect {
        let pins = self.row_pins();
        let shape = pins
            .get(name)
            .unwrap_or_else(|| panic!("placed row pin {name:?} missing"));
        cell_tree::rect(shape.rect.as_option())
    }

    /// First drawn shape's `Rect` for `(owner, layer)` (`lowered_test.py::LoweredTest.box`).
    pub fn shape_box(&self, owner: &str, layer: &str) -> Rect {
        self.drawn
            .shapes
            .iter()
            .find_map(|o| {
                let s = o.shape.as_option()?;
                (o.owner == owner && s.layer == layer).then(|| cell_tree::rect(s.rect.as_option()))
            })
            .unwrap_or_else(|| panic!("{owner} draws nothing on {layer}"))
    }

    /// Production `draw_finishing::over_reserved` over `self.drawing` assembled
    /// with its placed child blocks and subcells, matching
    /// fill_exclusion.py's `over_reserved` of `layout._assembled()`.
    pub fn over_reserved(&mut self) -> Vec<String> {
        draw_finishing::over_reserved(&mut self.drawing, &mut self.inputs)
            .unwrap_or_else(|f| panic!("draw_finishing::over_reserved: {}", f.said()))
    }
}

/// Renders the unlocated lowering failure text from a structured
/// `draw_lowering::LoweringRefusal` via production `failure_words::text`.
pub fn unlocated_words(refusal: &draw_lowering::LoweringRefusal) -> String {
    let failure = refusal
        .failure
        .as_ref()
        .expect("structured lowering failure");
    let result = lowering::Result {
        result: Some(lowering_cases::Given::Failure(Box::new(failure.clone()))),
        limits: refusal
            .limits
            .as_ref()
            .map_or_else(MessageField::none, |l| MessageField::some(l.clone())),
        ..Default::default()
    };
    failure_words::text(&lowering_cases::failure(&result))
}
/// The gaps between `placed`'s rows, top to bottom, between their envelopes
/// (`lowered_test.py::LoweredTest.gaps`).
pub fn gaps_of(placed: &Placed) -> Vec<i64> {
    let rows = placed
        .rows
        .as_option()
        .map(|r| r.rows.as_slice())
        .unwrap_or_default();
    rows.windows(2)
        .map(|pair| {
            let upper = cell_tree::rect(pair[0].envelope.as_option());
            let lower = cell_tree::rect(pair[1].envelope.as_option());
            upper.y0 - lower.y1
        })
        .collect()
}

/// MA's and MB's channel centroids across y, in half-nm integer units
/// (`round(2 * moment / area)` in `lowered_test.py::LoweredTest.centroids`).
pub fn centroids_half_nm_of(placed: &Placed) -> BTreeSet<i64> {
    let rows = placed.rows.as_option().expect("placed rows");
    let polys: Vec<Rect> = rows
        .shapes
        .iter()
        .filter(|s| s.layer == "poly")
        .map(|s| cell_tree::rect(s.rect.as_option()))
        .collect();
    let diffs: Vec<Rect> = rows
        .shapes
        .iter()
        .filter(|s| s.layer == "diff")
        .map(|s| cell_tree::rect(s.rect.as_option()))
        .collect();
    let mut moments: BTreeMap<&str, (i128, i128)> = BTreeMap::new();
    for row in &rows.rows {
        let member = match row.name.as_str() {
            "a" | "d" => "MA",
            "b" | "c" => "MB",
            _ => continue,
        };
        let envelope = cell_tree::rect(row.envelope.as_option());
        for p in &polys {
            for d in &diffs {
                let x0 = p.x0.max(d.x0);
                let y0 = p.y0.max(d.y0);
                let x1 = p.x1.min(d.x1);
                let y1 = p.y1.min(d.y1);
                if x0 >= x1 || y0 >= y1 || !(envelope.y0 <= y0 && y0 < envelope.y1) {
                    continue;
                }
                let area = i128::from(x1 - x0) * i128::from(y1 - y0);
                let entry = moments.entry(member).or_insert((0, 0));
                entry.0 += area;
                entry.1 += area * i128::from(y0 + y1);
            }
        }
    }
    let keys: BTreeSet<&str> = moments.keys().copied().collect();
    assert_eq!(keys, BTreeSet::from(["MA", "MB"]));
    moments
        .values()
        .map(|&(area, twice_moment)| (twice_moment as f64 / area as f64).round_ties_even() as i64)
        .collect()
}
