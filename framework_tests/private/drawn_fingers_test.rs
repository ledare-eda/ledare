// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each cell's record of the channels that its rows draw (cell.proto's
//! `Geometry.fingers`) holds them all and nothing else, and a row draws
//! each channel exactly as wide as its device's finger and as long as its
//! gate, in whole nanometres (decisions/layout_library.md, "A cell records
//! each finger that its rows draw, ..."): in every block's layout and in
//! Ledare's fixtures of subcells mirrored, turned and flattened, of
//! procedural layouts and of flared and butted rows, as their layout
//! actions drew them. In each cell of each:
//!
//! - each channel, a `diff` shape of no net, has exactly one entry at its
//!   rectangle, and every entry is a channel's;
//! - each entry is a finger of its device: the poly that crosses it, either
//!   way, is on the device's gate net, the diffusion on its other two sides
//!   is on its source's and drain's, and it is the device's
//!   `finger_width_nm` across the gate by its `length_nm` along it. A named
//!   entry's device is the MOSFET of that name in the cell's module, a
//!   dummy's, of the empty name, one of the cell's dummies;
//! - in a block's cell, each MOSFET of its module has its fingers times its
//!   multiplier entries, and the dummies theirs between them.
//!
//! And at coordinates written here, where a row's or a subcell's mirror or
//! turn puts them, the record names the devices that stand there. So a
//! record that swaps two devices fails by their nets, and here where they
//! are alike there too.
//!
//! Its arguments are the rlocation paths of the layouts' cells files,
//! `<layout>_<pdk>_cells.binpb`, and of their schematics' circuits,
//! `<layout>_<pdk>_circuit.binpb`, each layout's two.

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

use buffa::Message;
use cell_rust_proto::ledare::{Geometry, Library, Rect, cell};
use circuit_rust_proto::ledare::{Mosfet, Package, device, module};

/// A rectangle as (x0, y0, x1, y1), in nm.
type Corners = (i64, i64, i64, i64);

fn corners(rect: Option<&Rect>) -> Corners {
    let r = rect.cloned().unwrap_or_default();
    (r.x0, r.y0, r.x1, r.y1)
}

/// The MOSFETs of `module`'s netlist in `package`, by name.
fn mosfets<'p>(package: &'p Package, module: &str) -> BTreeMap<&'p str, &'p Mosfet> {
    let Some(found) = package.modules.iter().find(|m| m.name == module) else {
        return BTreeMap::new();
    };
    let Some(module::Body::Netlist(netlist)) = &found.body else {
        return BTreeMap::new();
    };
    netlist
        .devices
        .iter()
        .filter_map(|d| match &d.kind {
            Some(device::Kind::Mosfet(m)) => Some((d.name.as_str(), &**m)),
            _ => None,
        })
        .collect()
}

/// Whether `channel` of `geometry` is a finger of `m`: a poly shape of its
/// gate's net crosses it, vertical or horizontal, the diffusion that touches
/// it on the other two sides is of its source's and its drain's nets, either
/// way round, and it is the finger's width across the gate by the length
/// along it; or why not.
fn finger_of(geometry: &Geometry, channel: Corners, m: &Mosfet) -> Result<(), String> {
    let (x0, y0, x1, y1) = channel;
    let of_layer = |layer: &'static str| {
        (geometry.shapes.iter())
            .filter(move |s| s.layer == layer && !s.net.is_empty())
            .map(|s| (corners(s.rect.as_option()), s.net.as_str()))
    };
    // The gate's net, and whether it is vertical: its length along x.
    let Some((gate, vertical)) = of_layer("poly").find_map(|((px0, py0, px1, py1), net)| {
        if px0 == x0 && px1 == x1 && py0 <= y0 && py1 >= y1 {
            Some((net, true))
        } else if py0 == y0 && py1 == y1 && px0 <= x0 && px1 >= x1 {
            Some((net, false))
        } else {
            None
        }
    }) else {
        return Err("no gate crosses it".to_string());
    };
    if gate != m.g {
        return Err(format!("its gate is on {gate}, its device's on {}", m.g));
    }
    // The nets of the diffusion that touches it before and after it along
    // its length, over a stretch of its edge.
    let mut ends = [BTreeSet::new(), BTreeSet::new()];
    for ((rx0, ry0, rx1, ry1), net) in of_layer("diff") {
        let (across, before, after) = if vertical {
            (
                ry1.min(y1) > ry0.max(y0),
                rx0 < x0 && rx1 >= x0,
                rx0 <= x1 && rx1 > x1,
            )
        } else {
            (
                rx1.min(x1) > rx0.max(x0),
                ry0 < y0 && ry1 >= y0,
                ry0 <= y1 && ry1 > y1,
            )
        };
        for (end, touches) in ends.iter_mut().zip([before, after]) {
            if across && touches {
                end.insert(net);
            }
        }
    }
    let [before, after] = ends.map(Vec::from_iter);
    let (s, d) = (m.s.as_str(), m.d.as_str());
    if !((before == [s] && after == [d]) || (before == [d] && after == [s])) {
        return Err(format!(
            "it is between {before:?} and {after:?}, its device between {s} and {d}"
        ));
    }
    let (length, width) = if vertical {
        (x1 - x0, y1 - y0)
    } else {
        (y1 - y0, x1 - x0)
    };
    if (width, length) != (m.finger_width_nm, m.length_nm) {
        return Err(format!(
            "{width} nm across its gate by {length} nm along it, where its device's finger is {} \
             by {}",
            m.finger_width_nm, m.length_nm
        ));
    }
    Ok(())
}

/// What is wrong with the record of `geometry`, cell `name` of a layout
/// whose circuit is `package`: each a line.
fn problems(package: &Package, name: &str, geometry: &Geometry) -> Vec<String> {
    let mut found = Vec::new();
    let devices = mosfets(package, name);
    let mut channels: BTreeMap<Corners, usize> = BTreeMap::new();
    for shape in &geometry.shapes {
        if shape.layer == "diff" && shape.net.is_empty() {
            *channels.entry(corners(shape.rect.as_option())).or_default() += 1;
        }
    }
    let mut recorded: BTreeMap<Corners, Vec<&str>> = BTreeMap::new();
    for entry in &geometry.fingers {
        recorded
            .entry(corners(entry.rect.as_option()))
            .or_default()
            .push(&entry.device);
    }
    for (rect, count) in &channels {
        match recorded.get(rect).map(Vec::len) {
            Some(1) if *count == 1 => {}
            n => found.push(format!(
                "{name}: the channel at {rect:?}, drawn {count} times, has {} entries",
                n.unwrap_or(0)
            )),
        }
    }
    for (rect, of) in &recorded {
        if !channels.contains_key(rect) {
            found.push(format!(
                "{name}: an entry of {of:?} at {rect:?} is no channel's"
            ));
        }
    }
    let mut counts: BTreeMap<&str, i64> = BTreeMap::new();
    for entry in &geometry.fingers {
        let rect = corners(entry.rect.as_option());
        *counts.entry(&entry.device).or_default() += 1;
        let fits = if entry.device.is_empty() {
            let mut why = Vec::new();
            let fitting = (geometry.dummies.iter()).any(|d| match &d.kind {
                Some(device::Kind::Mosfet(m)) => finger_of(geometry, rect, m)
                    .map_err(|not| why.push(format!("{}: {not}", d.name)))
                    .is_ok(),
                _ => false,
            });
            if fitting {
                Ok(())
            } else {
                Err(format!(
                    "it is none of the cell's dummies: {}",
                    why.join("; ")
                ))
            }
        } else {
            match devices.get(entry.device.as_str()) {
                Some(m) => finger_of(geometry, rect, m),
                None => Err(format!("{} is no MOSFET of {name}", entry.device)),
            }
        };
        if let Err(why) = fits {
            found.push(format!(
                "{name}: the channel of {:?} at {rect:?}: {why}",
                entry.device
            ));
        }
    }
    // A subcell's cell draws a part of its block's devices, which its
    // placer's cell holds to them.
    if geometry.subcell {
        return found;
    }
    let mut wanted: BTreeMap<&str, i64> = devices
        .iter()
        .map(|(n, m)| (*n, i64::from(m.fingers) * i64::from(m.multiplier)))
        .collect();
    let dummies: i64 = (geometry.dummies.iter())
        .filter_map(|d| match &d.kind {
            Some(device::Kind::Mosfet(m)) => Some(i64::from(m.fingers) * i64::from(m.multiplier)),
            _ => None,
        })
        .sum();
    if dummies > 0 {
        wanted.insert("", dummies);
    }
    for (device, &want) in &wanted {
        let have = counts.get(device).copied().unwrap_or(0);
        if have != want {
            found.push(format!(
                "{name}: {device:?} has {have} recorded channels, where it has {want} fingers"
            ));
        }
    }
    for (device, &have) in &counts {
        if !wanted.contains_key(device) {
            found.push(format!(
                "{name}: {device:?} has {have} recorded channels, but no fingers"
            ));
        }
    }
    found
}

/// The entries that the record must hold at coordinates written here, of
/// the layout whose cells file's rlocation path ends in its key: each a
/// device, the drawing that drew its channel there (`Shape.scope`), and the
/// channel in the top cell, in nm. A channel of a subcell turned a quarter
/// is long in x, as its gate lies along x; one of a mirrored subcell or
/// row stands where its mirror puts it.
type Written = Vec<(&'static str, Vec<(&'static str, &'static str, Corners)>)>;

fn written() -> Written {
    vec![
        // `ringed` turned 90, two fingers of M1; `first` turned 270, M2;
        // `second` upright, M3.
        (
            "ledare/tests/subcell_test/cut_turned_sky130A_cells.binpb",
            vec![
                ("M1", "ringed", (-10, 6230, 410, 6380)),
                ("M1", "ringed", (-10, 6660, 410, 6810)),
                ("M2", "first", (-540, 3965, 300, 4115)),
                ("M3", "second", (-390, 590, -240, 1430)),
            ],
        ),
        // Three alike slices, the middle one mirrored left to right, each
        // a unit of its own transistor flattened through its slice: M1's
        // fingers stand where the mirror puts them, offset from M0's and
        // M2's above and below.
        (
            "ledare/tests/script_layout_test/sliced_sky130A_cells.binpb",
            vec![
                ("M0", "slice(0)/unit(0)", (-855, 7795, -705, 9055)),
                ("M0", "slice(0)/unit(0)", (435, 7795, 585, 9055)),
                ("M1", "slice(1)/unit(1)", (-580, 4475, -430, 5735)),
                ("M1", "slice(1)/unit(1)", (710, 4475, 860, 5735)),
                ("M2", "slice(2)/unit(2)", (-855, 1155, -705, 2415)),
                ("M2", "slice(2)/unit(2)", (435, 1155, 585, 2415)),
            ],
        ),
        // The row `M1 | M2`, two alike halves, in a subcell that its placer
        // mirrors left to right: M1, drawn left of the axis, stands right.
        (
            "ledare/tests/script_layout_test/drawn_nested_kw_gf180mcuD_cells.binpb",
            vec![
                ("M1", "outer/pair(side=left)", (260, 1625, 540, 2505)),
                ("M1", "outer/pair(side=left)", (2660, 1625, 2940, 2505)),
                ("M2", "outer/pair(side=left)", (-540, 1625, -260, 2505)),
                ("M2", "outer/pair(side=left)", (-2940, 1625, -2660, 2505)),
            ],
        ),
    ]
}

fn main() -> ExitCode {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let read = |rlocation: &str| -> Result<Vec<u8>, String> {
        let path = runfiles
            .rlocation(rlocation)
            .ok_or_else(|| format!("{rlocation} is not in the runfiles"))?;
        std::fs::read(&path).map_err(|e| format!("{rlocation}: {e}"))
    };
    let given: Vec<String> = std::env::args()
        .skip(1)
        .filter(|path| path.ends_with("_cells.binpb"))
        .collect();
    if given.is_empty() {
        eprintln!("usage: drawn_fingers_test <cells rlocation>...");
        return ExitCode::FAILURE;
    }
    let mut failed: Vec<String> = Vec::new();
    let mut cells = 0;
    let mut entries = 0;
    let mut matched = 0;
    for rlocation in &given {
        let Some(stem) = rlocation.strip_suffix("_cells.binpb") else {
            failed.push(format!("{rlocation}: no cells file"));
            continue;
        };
        let circuit = format!("{stem}_circuit.binpb");
        let (library, package) = match (read(rlocation), read(&circuit)) {
            (Ok(l), Ok(c)) => (
                Library::decode_from_slice(&l).expect("the cells"),
                Package::decode_from_slice(&c).expect("the circuit"),
            ),
            (Err(e), _) | (_, Err(e)) => {
                failed.push(e);
                continue;
            }
        };
        for c in &library.cells {
            if let Some(cell::Body::Geometry(geometry)) = &c.body {
                cells += 1;
                entries += geometry.fingers.len();
                failed.extend(
                    problems(&package, &c.name, geometry)
                        .into_iter()
                        .map(|p| format!("{stem}: {p}")),
                );
            }
        }
        for (key, wanted) in written() {
            if !rlocation.ends_with(key) {
                continue;
            }
            let Some(top) = library.cells.iter().find(|c| c.name == library.top) else {
                failed.push(format!("{stem}: no top cell"));
                continue;
            };
            let Some(cell::Body::Geometry(geometry)) = &top.body else {
                failed.push(format!("{stem}: its top cell draws nothing"));
                continue;
            };
            matched += 1;
            for (device, scope, rect) in wanted {
                let at: Vec<&str> = (geometry.fingers.iter())
                    .filter(|e| corners(e.rect.as_option()) == rect)
                    .map(|e| e.device.as_str())
                    .collect();
                let drawn: Vec<&str> = (geometry.shapes.iter())
                    .filter(|s| s.layer == "diff" && s.net.is_empty())
                    .filter(|s| corners(s.rect.as_option()) == rect)
                    .map(|s| s.scope.as_str())
                    .collect();
                if at != [device] || drawn != [scope] {
                    failed.push(format!(
                        "{stem}: the channel at {rect:?}, drawn by {drawn:?}, is recorded as \
                         {at:?}, where {scope} draws {device}"
                    ));
                }
            }
        }
    }
    if matched != written().len() {
        failed.push(format!(
            "{matched} of the {} layouts with coordinates written here are given",
            written().len()
        ));
    }
    if !failed.is_empty() {
        for line in &failed {
            eprintln!("{line}");
        }
        return ExitCode::FAILURE;
    }
    println!(
        "{} layouts, {cells} cells, {entries} channels recorded as drawn",
        given.len()
    );
    ExitCode::SUCCESS
}
