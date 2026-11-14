//! What the rows' Rust tests share: each PDK's descriptor, which the build
//! compiled, its rules, and rows made for a test; schematics' MOSFETs as
//! layouts get them, and the rows of a picture, declared and planned, as
//! rows/testing.py gives them to the Python tests.

use std::collections::{BTreeMap, BTreeSet};

use buffa::Message;
use circuit_rust_proto::ledare::{Mosfet, Polarity};
use devices::mos;
use devices::{Rect, Shape};
use pdk_rust_proto::ledare::Pdk;
use tech::{LeastRows, Tech};

use crate::checking::Devices;
use crate::declarations::{CellRow, Taps, Transistors, parse_row};
use crate::text::{Value, set_order};
use crate::{building, mirroring, planning};

/// The PDKs that the tests draw on, as rows/testing.py's `PDKS`.
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// A PDK's descriptor, by its name.
pub fn descriptor(name: &str) -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

/// A PDK's rules, by its name, changed by `change`.
pub fn varied(name: &str, change: impl FnOnce(&mut Pdk)) -> Tech {
    let mut pdk = descriptor(name);
    change(&mut pdk);
    Tech::new(pdk).expect("the descriptor has layout rules")
}

/// A PDK's rules, by its name, as its descriptor gives them.
pub fn tech(name: &str) -> Tech {
    varied(name, |_| {})
}

pub fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

/// A row of `kind` made for a test: its diffusion at `active`, and
/// `shapes`; its extent as far as they reach.
pub fn row(kind: &str, active: Rect, shapes: Vec<Shape>) -> mos::Row {
    let bottom = shapes.iter().map(|s| s.rect.y0).fold(active.y0, i64::min);
    let top = shapes.iter().map(|s| s.rect.y1).fold(active.y1, i64::max);
    mos::Row {
        shapes,
        terminals: Vec::new(),
        bottom,
        top,
        active,
        kind: kind.to_string(),
        net: String::new(),
        rail: None,
        contact_rows: 1,
        fingers: Vec::new(),
        dummies: Vec::new(),
        end: 0,
        butts: Vec::new(),
    }
}

/// A MOSFET of the PDK's "core" class, NMOS where `nmos`, else PMOS, on
/// nets `[d, g, s, b]`, `w` wide in all and `l` long, of `fingers`, as
/// pdk.py's `DeviceClass.nmos` and `pmos` make it and a layout gets it.
pub fn mosfet(pdk: &Pdk, nmos: bool, nets: [&str; 4], w: i64, l: i64, fingers: i32) -> Mosfet {
    let class = core(pdk);
    let (cell, polarity) = if nmos {
        (&class.nmos.cell, Polarity::NMOS)
    } else {
        (&class.pmos.cell, Polarity::PMOS)
    };
    let [d, g, s, b] = nets;
    Mosfet {
        d: d.to_string(),
        g: g.to_string(),
        s: s.to_string(),
        b: b.to_string(),
        cell: cell.clone(),
        device_class: "core".to_string(),
        polarity: polarity.into(),
        finger_width_nm: w / i64::from(fingers),
        length_nm: l,
        fingers,
        multiplier: 1,
        ..Default::default()
    }
}

fn core(pdk: &Pdk) -> &pdk_rust_proto::ledare::DeviceClass {
    pdk.device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("the PDK's core devices")
}

/// The least length of the PDK's core MOSFETs, NMOS or PMOS (pdk.py's
/// `DeviceClass.min_length_nm`).
pub fn least_length(pdk: &Pdk) -> i64 {
    let class = core(pdk);
    class.nmos.min_length_nm.max(class.pmos.min_length_nm)
}

/// An inverter: MP's fingers twice as wide as MN's, of the least length
/// (testing.py's `inverter`).
pub fn inverter(pdk: &Pdk, fingers: i32) -> Devices {
    let l = least_length(pdk);
    let w = 1000 * i64::from(fingers);
    BTreeMap::from([
        (
            "MP".to_string(),
            mosfet(pdk, false, ["y", "a", "vdd", "vdd"], 2 * w, l, fingers),
        ),
        (
            "MN".to_string(),
            mosfet(pdk, true, ["y", "a", "vss", "vss"], w, l, fingers),
        ),
    ])
}

/// A five-transistor OTA, or with `cascoded` a telescopic one, as
/// testing.py's `mirror_load` makes it.
pub fn mirror_load(pdk: &Pdk, cascoded: bool) -> Devices {
    let l = 2 * least_length(pdk);
    let mut found = Devices::new();
    for (name, d, g) in [("M3", "x", "x"), ("M4", "out", "x")] {
        found.insert(
            name.to_string(),
            mosfet(pdk, false, [d, g, "vdd", "vdd"], 2000, l, 1),
        );
    }
    let pair: &[(&str, &str, &str, &str)] = if cascoded {
        &[
            ("M6", "x", "c", "a"),
            ("M7", "out", "c", "b"),
            ("M1", "a", "inp", "t"),
            ("M2", "b", "inn", "t"),
        ]
    } else {
        &[("M1", "x", "inp", "t"), ("M2", "out", "inn", "t")]
    };
    for (name, d, g, s) in pair {
        found.insert(
            name.to_string(),
            mosfet(pdk, true, [d, g, s, "vss"], 2000, l, 1),
        );
    }
    found.insert(
        "M5".to_string(),
        mosfet(pdk, true, ["t", "bias", "vss", "vss"], 4000, l, 2),
    );
    found
}

/// A row of transistors `names`, as `row(names, name=name, sd=sd)`
/// declares it, from nowhere.
pub fn transistors(names: &str, name: &str, sd: Value) -> CellRow {
    let pattern = parse_row(names).expect("a row string");
    CellRow::Transistors(Transistors {
        name: name.to_string(),
        left: pattern.left,
        right: pattern.right,
        marks: pattern.marks,
        sd,
        dummies: Value::Int(0),
        butted: Value::Bool(false),
        source: None,
    })
}

/// A row of taps on `net`, as `tap(net, name=name)` declares it, from
/// nowhere.
pub fn taps(net: &str, name: &str) -> CellRow {
    CellRow::Taps(Taps {
        name: name.to_string(),
        ..Taps::on(net)
    })
}

/// "up" or "down", as a row states which way its sources and drains face.
pub fn sd(way: &str) -> Value {
    Value::Str(way.to_string())
}

/// The rows of `picture`, from the top down, as testing.py's `rows_of`
/// reads them: each named after its line ("line3"), with the line as its
/// source ("line 3"), and turned as `sd` says.
pub fn rows_of(picture: &str, sd: Value) -> Vec<CellRow> {
    let mut rows = Vec::new();
    for (number, text) in picture.lines().enumerate() {
        let text = text.split('#').next().unwrap_or_default().trim();
        if text.is_empty() {
            continue;
        }
        let (name, source) = (
            format!("line{}", number + 1),
            format!("line {}", number + 1),
        );
        let words: Vec<&str> = text.split_whitespace().collect();
        let mut row = if words[0] == "tap" {
            assert_eq!(words.len(), 2, "{source}: a tap row is `tap <net>`");
            taps(words[1], &name)
        } else {
            transistors(text, &name, sd.clone())
        };
        match &mut row {
            CellRow::Taps(t) => t.source = Some(source),
            CellRow::Transistors(t) => t.source = Some(source),
        }
        rows.push(row);
    }
    assert!(!rows.is_empty(), "the picture has no rows");
    rows
}

/// `rows`, from the top down, planned bottom up as native placement plans
/// them (testing.py's `planned`).
pub fn plan(rows: &[CellRow], devices: &Devices) -> Vec<planning::Row> {
    let (device_image, net_image) = mirroring::mirror_map(rows, devices).expect("images");
    let given = planning::Given {
        devices,
        net_image: &net_image.into_iter().collect(),
        device_image: &device_image.into_iter().collect(),
        matched: &BTreeSet::new(),
        current: &[],
    };
    planning::plan(rows, &given).expect("the rows plan")
}

/// The rows of `picture`, open, planned bottom up as native placement plans
/// them.
pub fn planned(picture: &str, devices: &Devices) -> Vec<planning::Row> {
    plan(&rows_of(picture, Value::None), devices)
}

/// Each of the `planned` rows drawn in its own coordinates, as building.py's
/// `upright` draws them with no net of single cuts: each transistor row's
/// widths in the order of Python's sets of them.
pub fn upright(tech: &Tech, planned: &[planning::Row]) -> Vec<mos::Row> {
    let widths: Vec<building::Widths> = planned
        .iter()
        .filter_map(|r| match r {
            planning::Row::Mos(r) => Some(building::Widths {
                groups: set_order(r.groups.iter().map(|g| g.width)),
                images: set_order(r.images.iter().map(|g| g.width)),
            }),
            planning::Row::Tap(_) => None,
        })
        .collect();
    building::upright(tech, LeastRows::default(), planned, &[], &widths).expect("the rows draw")
}
