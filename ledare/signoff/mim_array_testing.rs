// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The inputs that `mim_array_scaling_test` measures by `matching_report`
//! and `electromigration_report`, and that the matching check's own tests
//! (`matching_check_rust_test`) measure in process: the 1,024-unit
//! GF180MCU MIM array, the fingers, transistors and groups of the flat
//! benchmark, and the hierarchy of tested blocks under a parent of no
//! group (proposals/done/hierarchical_matching.md, step 4), built once here so
//! that the programs' benchmark and the in-process work counts measure
//! the same cells.

use buffa::MessageField;
use cell_rust_proto::ledare::{
    Cell as CellMessage, Geometry, Library, Pin as CellPin, Rect as CellRect, Shape as CellShape,
    cell::Body as CellBody,
};
use circuit_rust_proto::ledare::{
    Device, Intent, MatchGroup, Module, Netlist, Package, PdkCapacitor, Port, device, intent,
    match_group, module, port,
};
use readings_rust_proto::ledare::{
    PoolReadings,
    pool_readings::{
        Activity, Condition, Cycled, CycledDevice, CycledTerminal, Declared, Reading, Use,
        reading::Measured,
    },
};

const COLS: i64 = 16;
const ROWS: i64 = 64;
const PITCH: i64 = 12_000;
/// Each MIM unit's plate width, in nm.
pub const PLATE_W: i64 = 10_075;
const PLATE_H: i64 = 10_390;

fn cell_rect(x0: i64, y0: i64, x1: i64, y1: i64) -> CellRect {
    CellRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

pub fn cell_shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> CellShape {
    CellShape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: cell_rect(x0, y0, x1, y1).into(),
        ..Default::default()
    }
}

fn cell_pin(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> CellPin {
    CellPin {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: cell_rect(x0, y0, x1, y1).into(),
        ..Default::default()
    }
}

/// Builds the 16 × 64 (1,024-unit) GF180MCU MIM array layout (`Library`),
/// matching circuit (`Package` with 16 `m = 64` `cap_mim_2f0fF` devices and a
/// matched group requiring `EQUAL_WIRING`), and switching `PoolReadings`.
pub fn build_mim_array_fixture() -> (Library, Package, PoolReadings) {
    let mut shapes = Vec::with_capacity(170_000);
    let mut pins = Vec::with_capacity(17);

    // Shared `top` net: 64 horizontal `m5` row bars + `10,000 nm` left spine
    // and `10,000 × 10,000 nm` pin.
    let array_right = (COLS - 1) * PITCH + PLATE_W; // 190,075
    let array_top = (ROWS - 1) * PITCH + PLATE_H; // 766,390
    for row in 0..ROWS {
        let y0 = row * PITCH;
        shapes.push(cell_shape("m5", "top", 0, y0, array_right, y0 + PLATE_H));
    }
    shapes.push(cell_shape("m5", "top", -10_000, 0, 0, array_top));
    pins.push(cell_pin("m5", "top", -10_000, 0, 0, 10_000));

    // 16 bottom-plate column nets (`col0..col15`) on `m4` + `m3`, and 1,024
    // `capm` top plates with 156 `capm_via` cuts each.
    let mut col_names = Vec::with_capacity(COLS as usize);
    for col in 0..COLS {
        let col_net = format!("col{col}");
        let x0 = col * PITCH;
        // Vertical `m3` bus (`2,400 × 767,590 nm`) + `2,400 × 2,400 nm` pin.
        shapes.push(cell_shape(
            "m3",
            &col_net,
            x0 + 3_838,
            -1_200,
            x0 + 6_238,
            array_top,
        ));
        pins.push(cell_pin(
            "m3",
            &col_net,
            x0 + 3_838,
            -1_200,
            x0 + 6_238,
            1_200,
        ));

        for row in 0..ROWS {
            let y0 = row * PITCH;
            // Top plate (`capm`), marker (`cap_mk`), and bottom plate (`m4`).
            shapes.push(cell_shape(
                "capm",
                "top",
                x0,
                y0,
                x0 + PLATE_W,
                y0 + PLATE_H,
            ));
            shapes.push(cell_shape("cap_mk", "", x0, y0, x0 + PLATE_W, y0 + PLATE_H));
            shapes.push(cell_shape(
                "m4",
                &col_net,
                x0,
                y0,
                x0 + PLATE_W,
                y0 + PLATE_H,
            ));
            // `1,000 × 1,200 nm` escape tab on the bottom edge of the `m4` plate.
            shapes.push(cell_shape(
                "m4",
                &col_net,
                x0 + 4_538,
                y0 - 1_200,
                x0 + 5_538,
                y0,
            ));
            // Centered `2 × 2` `via3` array (`260 nm` size, `260 nm` space).
            for vx in 0..2i64 {
                for vy in 0..2i64 {
                    let cx0 = x0 + 4_648 + vx * 520;
                    let cy0 = y0 - 990 + vy * 520;
                    shapes.push(cell_shape("via3", &col_net, cx0, cy0, cx0 + 260, cy0 + 260));
                }
            }
            // Centered `12 × 13` `capm_via` array (`260 nm` size, `500 nm` space).
            for vx in 0..12i64 {
                for vy in 0..13i64 {
                    let cx0 = x0 + 728 + vx * 760;
                    let cy0 = y0 + 505 + vy * 760;
                    shapes.push(cell_shape(
                        "capm_via",
                        "top",
                        cx0,
                        cy0,
                        cx0 + 260,
                        cy0 + 260,
                    ));
                }
            }
        }
        col_names.push(col_net);
    }

    let library = Library {
        top: "mim1024".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "mim1024".to_string(),
            body: Some(CellBody::Geometry(Box::new(Geometry {
                shapes,
                pins,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut nets: Vec<String> = col_names.clone();
    nets.push("top".to_string());
    nets.sort();
    let ports: Vec<Port> = nets
        .iter()
        .map(|name| Port {
            name: name.clone(),
            direction: port::Direction::INOUT.into(),
            role: port::Role::SIGNAL.into(),
            ..Default::default()
        })
        .collect();
    let mut devices: Vec<Device> = (0..COLS as usize)
        .map(|col| Device {
            name: format!("C{col:02}"),
            kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                a: "top".to_string(),
                b: col_names[col].clone(),
                cell: "cap_mim_2f0fF".to_string(),
                device_class: "mim".to_string(),
                width_nm: PLATE_W,
                length_nm: PLATE_H,
                multiplier: ROWS as i32,
                ..Default::default()
            }))),
            ..Default::default()
        })
        .collect();
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    let members: Vec<String> = devices.iter().map(|d| d.name.clone()).collect();
    let package = Package {
        top: "mim1024".to_string(),
        modules: vec![Module {
            name: "mim1024".to_string(),
            kind: module::Kind::MANUFACTURABLE.into(),
            ports,
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets,
                devices,
                intents: vec![Intent {
                    kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                        members,
                        geometry: vec![
                            match_group::Geometry::UNIT_DEVICES.into(),
                            match_group::Geometry::PROXIMITY.into(),
                            match_group::Geometry::EQUAL_WIRING.into(),
                        ],
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    // 32-point switching activity period with balanced capacitor charging and
    // discharging current across all 16 column banks (1,024 units total).
    let steps = 32usize;
    let times: Vec<f64> = (0..=steps).map(|i| i as f64 * 1e-9).collect();
    let cycled_devices: Vec<CycledDevice> = (0..COLS as usize)
        .map(|col| {
            let angle_offset = (col as f64) * std::f64::consts::TAU / (COLS as f64);
            let amp = 2.0e-4; // 0.2 mA peak per 64-unit column bank
            let a_vals: Vec<f64> = (0..=steps)
                .map(|i| {
                    let theta = (i as f64) * std::f64::consts::TAU / (steps as f64);
                    amp * (theta + angle_offset).sin()
                })
                .collect();
            let b_vals: Vec<f64> = a_vals.iter().map(|v| -*v).collect();
            CycledDevice {
                name: format!("C{col:02}"),
                terminals: vec![
                    CycledTerminal {
                        name: "a".to_string(),
                        values: a_vals,
                        ..Default::default()
                    },
                    CycledTerminal {
                        name: "b".to_string(),
                        values: b_vals,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }
        })
        .collect();
    let cond_desc = "typical, passives typical, 125 °C, vdd 3.3 V".to_string();
    let readings = PoolReadings {
        kind: "electromigration".to_string(),
        spec: true,
        declared: MessageField::some(Declared {
            activities: vec![Activity {
                name: "switching".to_string(),
                ..Default::default()
            }],
            no_operating_point: Some("capacitive array has no DC path".to_string()),
            ..Default::default()
        }),
        r#use: MessageField::some(Use {
            temperature_c: 125.0,
            conditions: vec![Condition {
                corner: "typical".to_string(),
                passive_corner: "typical".to_string(),
                temperature_c: 125.0,
                supply_scale: 1.0,
                supply_class: "core".to_string(),
                vdd: 3.3,
                described: cond_desc.clone(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        read: true,
        currents: vec![Reading {
            state: "switching".to_string(),
            condition: cond_desc,
            measured: Some(Measured::Cycled(Box::new(Cycled {
                times,
                devices: cycled_devices,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    (library, package, readings)
}

/// The fingers of each member of the benchmarks' matched pairs.
pub const BENCH_FINGERS: i64 = 8;

/// One n-channel finger at (x, y): its source, channel and drain diffusion
/// side by side along x, its gate's poly across them, and a contact on its
/// source and on its drain.
pub fn bench_finger(shapes: &mut Vec<CellShape>, x: i64, y: i64, s: &str, g: &str, d: &str) {
    shapes.push(cell_shape("diff", s, x, y, x + 500, y + 1000));
    shapes.push(cell_shape("diff", "", x + 500, y, x + 780, y + 1000));
    shapes.push(cell_shape("diff", d, x + 780, y, x + 1280, y + 1000));
    shapes.push(cell_shape("poly", g, x + 500, y - 300, x + 780, y + 1300));
    shapes.push(cell_shape("contact", s, x + 140, y + 390, x + 360, y + 610));
    shapes.push(cell_shape(
        "contact",
        d,
        x + 920,
        y + 390,
        x + 1140,
        y + 610,
    ));
}

pub fn bench_mosfet(name: &str, s: &str, g: &str, d: &str, fingers: i32) -> Device {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: "vss".to_string(),
            device_class: "core".to_string(),
            polarity: Polarity::NMOS.into(),
            finger_width_nm: 1000,
            length_nm: 280,
            fingers,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

pub fn bench_group(members: Vec<String>, geometry: &[match_group::Geometry]) -> Intent {
    Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members,
            geometry: geometry.iter().map(|&g| g.into()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The hierarchical benchmark's children: the
/// 1,024-unit MIM array, a block of `HIER_LOGIC` unmatched transistors and
/// a block of `HIER_PAIRS` matched pairs, both with their sources on `vss`;
/// and the parent that places the three and declares no group of its own
/// (proposals/done/hierarchical_matching.md, step 4).
pub const HIER_LOGIC: i64 = 2_000;
pub const HIER_PAIRS: i64 = 4;
/// The rules that each pair's group falls short of by itself.
pub const INHERITED_PAIR_SHORTFALLS: [&str; 2] = ["common_centroid", "end_dummies"];
/// Where the parent places the pairs and the logic; the MIM array is at
/// the origin, from x = -10 µm to 190 µm and y = -1.2 µm to 766 µm.
const HIER_PAIRS_AT: (i64, i64) = (260_000, 0);
const HIER_LOGIC_AT: (i64, i64) = (260_000, 40_000);
/// The parent's `clk` wire on `m2`, 0.5 µm wide: clear, from x = -30 µm
/// to 215 µm at y = -40 µm, more than 20 µm below every child; or crossing,
/// from y = -30 µm up the MIM array to 800 µm, over the plates of its
/// column 7 (x = 84 µm to 94.075 µm), about 5 % of C07's plates' area
/// (the limit is 1 %), and clear of the other children.
const HIER_CLK_CLEAR_Y: i64 = -40_000;
const HIER_CLK_CROSSING_X: i64 = 85_000;

/// A row of n-channel fingers' sources joined on `m1` to `net`: each
/// source contact's stub down to a rail below the gates' poly, from
/// x = -1 µm to `x1`, at y = `y` - 0.8 µm to `y` - 0.5 µm. No metal touches
/// a drain or a gate, so each finger's other terminals stay on their own
/// nets.
fn source_rail(shapes: &mut Vec<CellShape>, xs: &[i64], y: i64, x1: i64, net: &str) {
    for &x in xs {
        shapes.push(cell_shape("m1", net, x + 100, y - 800, x + 400, y + 650));
    }
    shapes.push(cell_shape("m1", net, -1_000, y - 800, x1, y - 500));
}

/// A cell of rows of n-channel fingers whose sources' rails, at
/// y = k × `pitch` for each of `rows`, a spine on `m1` joins at x = -1 µm
/// to -0.6 µm, with `vss`'s pin at its foot.
fn vss_spine(shapes: &mut Vec<CellShape>, pins: &mut Vec<CellPin>, rows: i64, pitch: i64) {
    let top = (rows - 1) * pitch - 500;
    shapes.push(cell_shape("m1", "vss", -1_000, -800, -600, top));
    pins.push(cell_pin("m1", "vss", -1_000, -800, -600, -400));
}

fn signal_port(name: &str) -> Port {
    Port {
        name: name.to_string(),
        direction: port::Direction::INOUT.into(),
        role: port::Role::SIGNAL.into(),
        ..Default::default()
    }
}

/// One drawn cell, the library's top, and its module: a library and a
/// package of the cell alone, as the block's own layout action draws it.
fn drawn_block(cell: CellMessage, module: Module) -> (Library, Package) {
    let name = cell.name.clone();
    let library = Library {
        top: name.clone(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![cell],
        ..Default::default()
    };
    let package = Package {
        top: name,
        modules: vec![module],
        ..Default::default()
    };
    (library, package)
}

fn drawn_cell(name: &str, shapes: Vec<CellShape>, pins: Vec<CellPin>) -> CellMessage {
    CellMessage {
        name: name.to_string(),
        body: Some(CellBody::Geometry(Box::new(Geometry {
            shapes,
            pins,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn netlist_module(name: &str, ports: Vec<Port>, mut netlist: Netlist) -> Module {
    netlist.nets.sort();
    netlist.nets.dedup();
    netlist.devices.sort_by(|a, b| a.name.cmp(&b.name));
    Module {
        name: name.to_string(),
        kind: module::Kind::MANUFACTURABLE.into(),
        ports,
        body: Some(module::Body::Netlist(Box::new(netlist))),
        ..Default::default()
    }
}

/// The 1,024-unit MIM array as a block of its own, its group asking the
/// unrelated conductors too, which a parent's wire across it changes.
pub fn hier_mim_block() -> (Library, Package) {
    let (library, mut package, _) = build_mim_array_fixture();
    let Some(module::Body::Netlist(netlist)) = &mut package.modules[0].body else {
        panic!("the MIM array's module is a netlist");
    };
    let Some(intent::Kind::Match(group)) = &mut netlist.intents[0].kind else {
        panic!("the MIM array's intent is its group");
    };
    group
        .geometry
        .push(match_group::Geometry::NO_UNRELATED_CONDUCTORS.into());
    (library, package)
}

/// `HIER_LOGIC` single-finger n-channel transistors in rows of 100, each
/// its own gate and drain, their sources on `vss`, which is the block's
/// only port, and buses on `m2` over them: a converter's logic, of no
/// matched group.
pub fn hier_logic_block() -> (Library, Package) {
    let per_row: i64 = 100;
    let rows = (HIER_LOGIC + per_row - 1) / per_row;
    let x1 = per_row * 2_000;
    let mut shapes = Vec::new();
    let mut pins = Vec::new();
    let mut devices = Vec::new();
    let mut nets = vec!["vss".to_string()];
    for row in 0..rows {
        let y = row * 3_000;
        let count = per_row.min(HIER_LOGIC - row * per_row);
        let xs: Vec<i64> = (0..count).map(|k| k * 2_000).collect();
        for (k, &x) in xs.iter().enumerate() {
            let i = row * per_row + k as i64;
            let (gate, drain) = (format!("lg{i}"), format!("ld{i}"));
            bench_finger(&mut shapes, x, y, "vss", &gate, &drain);
            devices.push(bench_mosfet(&format!("D{i}"), "vss", &gate, &drain, 1));
            nets.extend([gate, drain]);
        }
        shapes.push(cell_shape("nplus", "", -300, y - 300, x1, y + 1300));
        source_rail(&mut shapes, &xs, y, x1, "vss");
    }
    vss_spine(&mut shapes, &mut pins, rows, 3_000);
    for k in 0..per_row / 4 {
        let x = k * 8_000 + 600;
        let bus = format!("bus{k}");
        shapes.push(cell_shape("m2", &bus, x, -300, x + 300, rows * 3_000));
        nets.push(bus);
    }
    let netlist = Netlist {
        nets,
        devices,
        ..Default::default()
    };
    let module = netlist_module("logic", vec![signal_port("vss")], netlist);
    drawn_block(drawn_cell("logic", shapes, pins), module)
}

/// `HIER_PAIRS` interdigitated pairs of `BENCH_FINGERS` fingers a member,
/// a row each, their sources on `vss`, each pair's gates and drains its
/// ports; each pair's group asks every geometric rule of the precise
/// preset's but the non-minimum size, the same wiring on `vss` with them.
pub fn hier_pairs_block() -> (Library, Package) {
    use match_group::Geometry as G;
    let rules = [
        G::UNIT_DEVICES,
        G::GATE_DIRECTION,
        G::PROXIMITY,
        G::SAME_WELL,
        G::SAME_CONTACT_POSITIONS,
        G::CURRENT_DIRECTION,
        G::INTERDIGITATION,
        G::END_DUMMIES,
        G::EQUAL_DIFFUSION_LENGTHS,
        G::EQUAL_METAL_COVERAGE,
        G::NO_MIM_ABOVE,
        G::COMMON_CENTROID,
        G::EQUAL_SECOND_MOMENTS,
        G::COMPACT_PLACEMENT,
        G::EQUAL_WELL_EDGES,
        G::NO_UNRELATED_CONDUCTORS,
        G::EQUAL_WIRING,
    ];
    let x1 = 2 * BENCH_FINGERS * 2_000;
    let mut shapes = Vec::new();
    let mut pins = Vec::new();
    let mut devices = Vec::new();
    let mut intents = Vec::new();
    let mut ports = vec!["vss".to_string()];
    for g in 0..HIER_PAIRS {
        let y = g * 4_000;
        let (ga, gb) = (format!("pa{g}"), format!("pb{g}"));
        let (da, db) = (format!("oa{g}"), format!("ob{g}"));
        let xs: Vec<i64> = (0..2 * BENCH_FINGERS).map(|k| k * 2_000).collect();
        for (k, &x) in xs.iter().enumerate() {
            let (gate, drain) = if k % 2 == 0 { (&ga, &da) } else { (&gb, &db) };
            bench_finger(&mut shapes, x, y, "vss", gate, drain);
        }
        shapes.push(cell_shape("nplus", "", -300, y - 300, x1, y + 1300));
        source_rail(&mut shapes, &xs, y, x1, "vss");
        let (a, b) = (format!("MA{g}"), format!("MB{g}"));
        let fingers = BENCH_FINGERS as i32;
        devices.push(bench_mosfet(&a, "vss", &ga, &da, fingers));
        devices.push(bench_mosfet(&b, "vss", &gb, &db, fingers));
        intents.push(bench_group(vec![a, b], &rules));
        ports.extend([ga, gb, da, db]);
    }
    vss_spine(&mut shapes, &mut pins, HIER_PAIRS, 4_000);
    ports.sort();
    let netlist = Netlist {
        nets: ports.clone(),
        devices,
        intents,
        ..Default::default()
    };
    let ports = ports.iter().map(|p| signal_port(p)).collect();
    let module = netlist_module("pairs", ports, netlist);
    drawn_block(drawn_cell("pairs", shapes, pins), module)
}

/// The parent of `children`'s blocks, `hier`, of no group of its own: the
/// MIM array at the origin as `XM`, its ports on nets of the parent's alone,
/// which draws none of them (`top` as `ctop`); the logic as `XL` and the
/// pairs as `XA`, sharing the parent's `vss`, which the parent joins in its
/// netlist and draws nothing of, so that no shape of the parent's is in a
/// child's box; and the parent's `clk` on `m2`, its port, clear of every
/// child or, `crossing`, up the MIM array over its column 7.
pub fn hier_parent(children: &[&(Library, Package)], crossing: bool) -> (Library, Package) {
    use cell_rust_proto::ledare::Placement;
    use circuit_rust_proto::ledare::{Connection, Instance};
    let (shapes, pins) = if crossing {
        let x = HIER_CLK_CROSSING_X;
        (
            vec![cell_shape("m2", "clk", x, -30_000, x + 500, 800_000)],
            vec![cell_pin("m2", "clk", x, -30_000, x + 500, -29_000)],
        )
    } else {
        let y = HIER_CLK_CLEAR_Y;
        (
            vec![cell_shape("m2", "clk", -30_000, y, 215_000, y + 500)],
            vec![cell_pin("m2", "clk", -30_000, y, -29_000, y + 500)],
        )
    };
    let placed = [
        ("XA", "pairs", HIER_PAIRS_AT),
        ("XL", "logic", HIER_LOGIC_AT),
        ("XM", "mim1024", (0, 0)),
    ];
    let placements = (placed.iter())
        .map(|&(name, cell, (x, y))| Placement {
            name: name.to_string(),
            cell: cell.to_string(),
            x,
            y,
            ..Default::default()
        })
        .collect();
    let mut cells = vec![CellMessage {
        name: "hier".to_string(),
        body: Some(CellBody::Geometry(Box::new(Geometry {
            shapes,
            pins,
            placements,
            ..Default::default()
        }))),
        ..Default::default()
    }];
    let mut modules = Vec::new();
    for (library, package) in children {
        cells.extend(library.cells.iter().cloned());
        modules.extend(package.modules.iter().cloned());
    }
    let ports_of = |name: &str| -> Vec<String> {
        let module = (modules.iter()).find(|m: &&Module| m.name == name);
        let module = module.unwrap_or_else(|| panic!("{name} is a child"));
        module.ports.iter().map(|p| p.name.clone()).collect()
    };
    let mut nets = vec!["clk".to_string()];
    let mut instances = Vec::new();
    for &(name, module, _) in &placed {
        let mut connections: Vec<Connection> = (ports_of(module).into_iter())
            .map(|port| {
                let net = if module == "mim1024" && port == "top" {
                    "ctop".to_string()
                } else {
                    port.clone()
                };
                Connection {
                    port,
                    net,
                    ..Default::default()
                }
            })
            .collect();
        connections.sort_by(|a, b| a.port.cmp(&b.port));
        nets.extend(connections.iter().map(|c| c.net.clone()));
        instances.push(Instance {
            name: name.to_string(),
            module: module.to_string(),
            connections,
            ..Default::default()
        });
    }
    let netlist = Netlist {
        nets,
        instances,
        ..Default::default()
    };
    modules.insert(0, netlist_module("hier", vec![signal_port("clk")], netlist));
    let library = Library {
        top: "hier".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells,
        ..Default::default()
    };
    let package = Package {
        top: "hier".to_string(),
        modules,
        ..Default::default()
    };
    (library, package)
}
