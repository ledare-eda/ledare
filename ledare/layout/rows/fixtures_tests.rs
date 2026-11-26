//! What the rows' Rust tests share: each PDK's descriptor, which the build
//! compiled, its rules, rows made for a test, the schematics' MOSFETs and
//! the pictures of rows that the stages' tests draw (rows/testing.py's,
//! whose pictures and transistors these copy), the geometry that tests
//! compare drawn shapes with, Python's random numbers, as CPython draws
//! them, and the cells and modules that rows of cells place
//! (testdata/cells.txtpb, latch.txtpb, half.txtpb and cells_circuit.txtpb).
//!
//! `PyRandom`'s Mersenne Twister (`init_genrand`, `init_by_array`, `next`
//! and `random`) is derived from CPython 3.12's Modules/_randommodule.c,
//! whose MT19937 is Copyright (C) 1997 - 2002, Makoto Matsumoto and Takuji
//! Nishimura, All rights reserved, under the licence in
//! third_party/licenses/MT19937-LICENSE.txt; its seeding by a str's SHA-512
//! (`seed`, version 2), `randrange`, `randint`, `choice` and `below`
//! (`_randbelow_with_getrandbits`) from Lib/random.py, and its `bits` from
//! _randommodule.c's `getrandbits`, Copyright (c) 2001 Python Software
//! Foundation; All Rights Reserved; under the PSF License Agreement; as
//! third_party/licenses/README.md says.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::{Module, Mosfet, Package, Polarity};
use devices::mos;
use devices::{Rect, Shape};
use pdk_rust_proto::ledare::Pdk;
use tech::{LeastRows, Tech};

use crate::building;
use crate::checking::Devices;
use crate::declarations::{CellRow, Taps, Transistors, parse_row};
use crate::mirroring::mirror_map;
use crate::planning::{self, Given, Row};
use crate::text::{Value, set_order};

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

/// The bytes of a file of the test's runfiles, by the environment variable
/// that holds its rlocation path.
fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the file's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).expect("the file's bytes")
}

/// testdata/cells.txtpb's Library, of double and unit, its top double,
/// drawn on PDK `pdk`.
pub fn cells(pdk: &str) -> Library {
    let mut found = Library::decode_from_slice(&runfile("CELLS")).expect("the cells decode");
    found.pdk = pdk.to_string();
    found
}

/// The Library of testdata/cells.txtpb's cell `name` alone, which places
/// none, drawn on PDK `pdk`.
pub fn alone(pdk: &str, name: &str) -> Library {
    let mut found = cells(pdk);
    found.cells.retain(|c| c.name == name);
    found.top = name.to_string();
    found
}

/// unit's own Library, its cell of testdata/cells.txtpb's, drawn on PDK
/// `pdk`.
pub fn unit(pdk: &str) -> Library {
    alone(pdk, "unit")
}

/// The Library of testdata's `variable`'s file, drawn on PDK `pdk`.
fn library(variable: &str, pdk: &str) -> Library {
    let mut found = Library::decode_from_slice(&runfile(variable)).expect("the cells decode");
    found.pdk = pdk.to_string();
    found
}

/// testdata/latch.txtpb's Library, a cell with an axis of its own at its
/// x = 0, drawn on PDK `pdk`.
pub fn latch(pdk: &str) -> Library {
    library("LATCH", pdk)
}

/// testdata/half.txtpb's Library, one of the pair that a mirrored row
/// places, drawn on PDK `pdk`.
pub fn half(pdk: &str) -> Library {
    library("HALF", pdk)
}

/// testdata/subcell_chain.txtpb's Library, the cells of a subcell of
/// cells_circuit.txtpb's top that owns X1 and X2, drawn on PDK `pdk`.
pub fn subcell_chain(pdk: &str) -> Library {
    library("SUBCELL_CHAIN", pdk)
}

/// testdata/subcell_core.txtpb's Library, the cells of a subcell of
/// cells_circuit.txtpb's latch that owns its pair, with an axis of its own
/// at its x = 0, drawn on PDK `pdk`.
pub fn subcell_core(pdk: &str) -> Library {
    library("SUBCELL_CORE", pdk)
}

/// The fixtures' Libraries on `pdk`, by the module that each lays out:
/// double's, unit's, wide's, latch's and half's.
pub fn libraries(pdk: &str) -> BTreeMap<String, Library> {
    [
        cells(pdk),
        unit(pdk),
        alone(pdk, "wide"),
        latch(pdk),
        half(pdk),
    ]
    .into_iter()
    .map(|l| (l.top.clone(), l))
    .collect()
}

/// The Library of testdata/matched.txtpb's cells `names`, its top `top`,
/// drawn on PDK `pdk`: a block's cells as its own layout gives them, or a
/// subcell's.
pub fn matched(pdk: &str, top: &str, names: &[&str]) -> Library {
    let mut found = library("MATCHED", pdk);
    found.top = top.to_string();
    found.cells.retain(|c| names.contains(&c.name.as_str()));
    found
}

/// testdata/matched_circuit.txtpb's modules, pair, parallel, wrap and
/// host, by name.
pub fn matched_modules() -> BTreeMap<String, Module> {
    Package::decode_from_slice(&runfile("MATCHED_CIRCUIT"))
        .expect("the circuit decodes")
        .modules
        .into_iter()
        .map(|m| (m.name.clone(), m))
        .collect()
}

/// testdata/cells_circuit.txtpb's modules, double, top, unit and wide, and
/// dac, half and latch, by name.
pub fn cell_modules() -> BTreeMap<String, Module> {
    Package::decode_from_slice(&runfile("CELLS_CIRCUIT"))
        .expect("the circuit decodes")
        .modules
        .into_iter()
        .map(|m| (m.name.clone(), m))
        .collect()
}

/// A PDK's rules, by its name.
pub fn tech(name: &str) -> Tech {
    Tech::new(descriptor(name)).expect("the descriptor has layout rules")
}

/// A PDK's rules, by its name, changed by `change`.
pub fn varied(name: &str, change: impl FnOnce(&mut Pdk)) -> Tech {
    let mut pdk = descriptor(name);
    change(&mut pdk);
    Tech::new(pdk).expect("the descriptor has layout rules")
}

/// A PDK's rules with one figure of a layer's changed, as rows/testing.py's
/// `varied(name, {(layer, field): value})` changes it: `set` changes the
/// layer named `layer`.
pub fn with_layer(
    name: &str,
    layer: &str,
    set: impl Fn(&mut pdk_rust_proto::ledare::Layer),
) -> Tech {
    varied(name, |pdk| {
        let found = pdk
            .layout
            .get_or_insert_default()
            .layers
            .iter_mut()
            .find(|l| l.name == layer)
            .unwrap_or_else(|| panic!("{layer} is no layer of {name}"));
        set(found);
    })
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

// The schematics' MOSFETs.

/// The least length of the PDK's core MOSFETs, the larger of its NMOS's and
/// its PMOS's, as pdk.py's `device_class("core").min_length_nm` gives it.
pub fn min_length(pdk: &Pdk) -> i64 {
    let core = pdk
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("the PDK has core devices");
    core.nmos.min_length_nm.max(core.pmos.min_length_nm)
}

/// A core MOSFET of `pdk` as a schematic gets it, as pdk.py's
/// `device_class("core").nmos(w=w, l=l, fingers=fingers,
/// multiplier=multiplier)` (or `pmos`) makes it, `w` the total width, on
/// the nets `(d, g, s, b)`.
pub fn core(
    pdk: &Pdk,
    polarity: Polarity,
    (w, l, fingers, multiplier): (i64, i64, i32, i32),
    (d, g, s, b): (&str, &str, &str, &str),
) -> Mosfet {
    let class = pdk
        .device_classes
        .iter()
        .find(|c| c.name == "core")
        .expect("the PDK has core devices");
    let cell = match polarity {
        Polarity::PMOS => &class.pmos,
        _ => &class.nmos,
    };
    assert_eq!(
        w % i64::from(fingers),
        0,
        "{w} nm split into {fingers} fingers"
    );
    Mosfet {
        d: d.to_string(),
        g: g.to_string(),
        s: s.to_string(),
        b: b.to_string(),
        cell: cell.cell.clone(),
        device_class: "core".to_string(),
        polarity: polarity.into(),
        finger_width_nm: w / i64::from(fingers),
        length_nm: l,
        fingers,
        multiplier,
        ..Default::default()
    }
}

/// A core NMOS of `pdk`, as `core` makes one.
pub fn nfet(pdk: &Pdk, size: (i64, i64, i32, i32), nets: (&str, &str, &str, &str)) -> Mosfet {
    core(pdk, Polarity::NMOS, size, nets)
}

/// A core PMOS of `pdk`, as `core` makes one.
pub fn pfet(pdk: &Pdk, size: (i64, i64, i32, i32), nets: (&str, &str, &str, &str)) -> Mosfet {
    core(pdk, Polarity::PMOS, size, nets)
}

/// A core NMOS transistor outside any schematic, with `fingers` fingers
/// `width` nm wide: all that the stages before drawing need of one, as
/// rows/testing.py's `mosfet(s, d, width, g, b, fingers)` makes it.
pub fn mosfet(s: &str, d: &str, width: i64, g: &str, b: &str, fingers: i32) -> Mosfet {
    Mosfet {
        d: d.to_string(),
        g: g.to_string(),
        s: s.to_string(),
        b: b.to_string(),
        cell: "nfet".to_string(),
        device_class: "core".to_string(),
        polarity: Polarity::NMOS.into(),
        finger_width_nm: width,
        length_nm: 150,
        fingers,
        multiplier: 1,
        ..Default::default()
    }
}

/// MOSFETs by name.
pub fn devices(given: impl IntoIterator<Item = (&'static str, Mosfet)>) -> Devices {
    given
        .into_iter()
        .map(|(name, m)| (name.to_string(), m))
        .collect()
}

/// An inverter: MP's fingers twice as wide as MN's, of the least length
/// (testing.py's `inverter`).
pub fn inverter(pdk: &Pdk, fingers: i32) -> Devices {
    let l = min_length(pdk);
    let f = i64::from(fingers);
    devices([
        (
            "MP",
            pfet(pdk, (2000 * f, l, fingers, 1), ("y", "a", "vdd", "vdd")),
        ),
        (
            "MN",
            nfet(pdk, (1000 * f, l, fingers, 1), ("y", "a", "vss", "vss")),
        ),
    ])
}

pub const INVERTER: &str = "
    tap vdd
    MP
    MN
    tap vss
";

/// The inverter's well and substrate taps back to back between its
/// transistors, as in standard cells turned inside out.
pub const TAPS_BETWEEN: &str = "MP\ntap vdd\ntap vss\nMN";

/// A differential pair with its tail, of two fingers each (testing.py's
/// `pair`).
pub fn pair(pdk: &Pdk, w2: i64) -> Devices {
    let l = 2 * min_length(pdk);
    devices([
        ("M1", nfet(pdk, (2000, l, 2, 1), ("o1", "i1", "t", "vss"))),
        ("M2", nfet(pdk, (w2, l, 2, 1), ("o2", "i2", "t", "vss"))),
        (
            "M0",
            nfet(pdk, (2000, l, 2, 1), ("t", "bias", "vss", "vss")),
        ),
    ])
}

pub const PAIR: &str = "
    M1 | M2  # the pair
    M0 | M0  # the tail, split across the axis
    tap vss
";

/// The pair's nets' images.
pub fn pair_image() -> BTreeMap<String, String> {
    [("i1", "i2"), ("i2", "i1"), ("o1", "o2"), ("o2", "o1")]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// A current mirror: M2 is two of M1, and they share their gate
/// (testing.py's `mirror`).
pub fn mirror(pdk: &Pdk) -> Devices {
    let l = min_length(pdk);
    devices([
        (
            "M1",
            nfet(pdk, (1000, l, 1, 1), ("iin", "iin", "vss", "vss")),
        ),
        (
            "M2",
            nfet(pdk, (1000, l, 1, 2), ("iout", "iin", "vss", "vss")),
        ),
    ])
}

pub const MIRROR: &str = "
    M1 M2
    tap vss
";

/// A cross-coupled quad: M1 and M2 a differential pair, each on both sides
/// of the axis, and M3 and M4 their loads.
pub const QUAD: &str = "
    tap vdd
    M3 | M4
    M1 M2 | M1 M2
    M2 M1 | M2 M1
    M0 | M0
    tap vss
";

/// The transistors of `QUAD`: the pair's drains (o1, o2) and gates (i1,
/// i2) both cross the axis (testing.py's `quad`).
pub fn quad(pdk: &Pdk) -> Devices {
    let l = min_length(pdk);
    devices([
        (
            "M1",
            nfet(pdk, (2000, 2 * l, 2, 4), ("o1", "i1", "t", "vss")),
        ),
        (
            "M2",
            nfet(pdk, (2000, 2 * l, 2, 4), ("o2", "i2", "t", "vss")),
        ),
        ("M3", pfet(pdk, (1000, l, 1, 1), ("o1", "b", "vdd", "vdd"))),
        ("M4", pfet(pdk, (1000, l, 1, 1), ("o2", "b", "vdd", "vdd"))),
        (
            "M0",
            nfet(pdk, (2000, l, 2, 1), ("t", "bias", "vss", "vss")),
        ),
    ])
}

/// A five-transistor OTA: a differential pair (M1, M2), its tail (M5), and
/// a current-mirror load (M3, M4) whose diode is on one side, so that x,
/// the diode's node, and the output, out, have no image. If `cascoded`, a
/// telescopic OTA: cascodes (M6, M7) on gate c between the pair, whose
/// drains are then a and b, and the load (testing.py's `mirror_load`).
pub fn mirror_load(pdk: &Pdk, cascoded: bool) -> Devices {
    let l = 2 * min_length(pdk);
    let mut found = devices([
        ("M3", pfet(pdk, (2000, l, 1, 1), ("x", "x", "vdd", "vdd"))),
        ("M4", pfet(pdk, (2000, l, 1, 1), ("out", "x", "vdd", "vdd"))),
    ]);
    let pair: &[(&'static str, &str, &str, &str)] = if cascoded {
        &[
            ("M6", "x", "c", "a"),
            ("M7", "out", "c", "b"),
            ("M1", "a", "inp", "t"),
            ("M2", "b", "inn", "t"),
        ]
    } else {
        &[("M1", "x", "inp", "t"), ("M2", "out", "inn", "t")]
    };
    for &(name, d, g, s) in pair {
        found.insert(
            name.to_string(),
            nfet(pdk, (2000, l, 1, 1), (d, g, s, "vss")),
        );
    }
    found.insert(
        "M5".to_string(),
        nfet(pdk, (4000, l, 2, 1), ("t", "bias", "vss", "vss")),
    );
    found
}

pub const MIRROR_LOAD: &str = "
    tap vdd
    M3 | M4  # the load
    M1 | M2  # the pair
    M5 | M5  # the tail, split across the axis
    tap vss
";

pub const CASCODED_LOAD: &str = "
    tap vdd
    M3 | M4  # the load
    M6 | M7  # the cascodes
    M1 | M2  # the pair
    M5 | M5  # the tail, split across the axis
    tap vss
";

/// NMOS transistors of the least length on bulk vss, with fingers 1 um
/// wide, as layouts get them: (name, drain, gate, source, fingers) each
/// (testing.py's `nmos`).
pub fn nmos(pdk: &Pdk, transistors: &[(&str, &str, &str, &str, i32)]) -> Devices {
    let l = min_length(pdk);
    transistors
        .iter()
        .map(|&(name, d, g, s, fingers)| {
            (
                name.to_string(),
                nfet(
                    pdk,
                    (1000 * i64::from(fingers), l, fingers, 1),
                    (d, g, s, "vss"),
                ),
            )
        })
        .collect()
}

/// Two transistors on x mirrored to one on y and one on z in
/// `THREE_LOST`, so that x would mirror to both, and none of x, y and z
/// has an image.
pub fn three_lost(pdk: &Pdk) -> Devices {
    nmos(
        pdk,
        &[
            ("M1", "x", "a", "vss", 1),
            ("M2", "x", "c", "vss", 1),
            ("M3", "y", "e", "vss", 1),
            ("M4", "z", "b", "vss", 1),
        ],
    )
}

pub const THREE_LOST: &str = "
    M1 M2 | M3 M4
    tap vss
";

pub const LATCH_IN_A_ROW: &str = "M3 M1 | M2 M4\ntap vss";

/// A cross-coupled pair and its outputs, in one row.
pub fn latch_in_a_row(pdk: &Pdk) -> Devices {
    nmos(
        pdk,
        &[
            ("M1", "q", "qb", "vss", 1),
            ("M2", "qb", "q", "vss", 1),
            ("M3", "o1", "q", "vss", 1),
            ("M4", "o2", "qb", "vss", 1),
        ],
    )
}

/// Rows of both polarities between their taps.
pub const TURNED: &str = "
    tap vdd
    M1 M2
    M3 M4
    tap vss
";

/// The transistors of `TURNED`.
pub fn turned(pdk: &Pdk) -> Devices {
    let l = min_length(pdk);
    devices([
        ("M1", pfet(pdk, (1000, l, 1, 1), ("d", "b", "f", "vdd"))),
        ("M2", pfet(pdk, (1000, l, 1, 1), ("a", "b", "f", "vdd"))),
        ("M3", nfet(pdk, (2000, l, 2, 1), ("f", "a", "d", "vss"))),
        ("M4", nfet(pdk, (1000, l, 1, 1), ("d", "vss", "f", "vss"))),
    ])
}

/// Rows of NMOS of one and two fingers on many nets, above their tap.
pub const STUCK: &str = "
    M1 M2 M3 M4
    M5 M6 M7
    tap vss
";

/// The transistors of `STUCK`.
pub fn stuck(pdk: &Pdk) -> Devices {
    nmos(
        pdk,
        &[
            ("M1", "c", "b", "a", 1),
            ("M2", "b", "c", "a", 2),
            ("M3", "a", "b", "d", 1),
            ("M4", "b", "c", "d", 1),
            ("M5", "d", "b", "c", 2),
            ("M6", "c", "a", "b", 1),
            ("M7", "a", "c", "b", 2),
        ],
    )
}

/// The pictures above with their transistors, by name (testing.py's
/// `pictures`).
pub fn pictures(pdk: &Pdk) -> Vec<(&'static str, &'static str, Devices)> {
    vec![
        ("inverter", INVERTER, inverter(pdk, 1)),
        ("pair", PAIR, pair(pdk, 2000)),
        ("mirror", MIRROR, mirror(pdk)),
        ("quad", QUAD, quad(pdk)),
        ("mirror_load", MIRROR_LOAD, mirror_load(pdk, false)),
        ("cascoded_load", CASCODED_LOAD, mirror_load(pdk, true)),
        ("three_lost", THREE_LOST, three_lost(pdk)),
        ("turned", TURNED, turned(pdk)),
        ("stuck", STUCK, stuck(pdk)),
        ("taps_between", TAPS_BETWEEN, inverter(pdk, 2)),
        ("latch_in_a_row", LATCH_IN_A_ROW, latch_in_a_row(pdk)),
    ]
}

// Pictures of rows.

/// The rows of `picture`, from the top down, as `row` and `tap` declare
/// them: each named after its line ("line3"), with the line as its source
/// ("line 3"), and turned as `sd` says ("up" or "down"), or open (None),
/// as rows/testing.py's `rows_of` reads a picture: a line a row, device
/// names left to right with `|` for a mirrored row's axis, or `tap <net>`,
/// and `#` before a comment. A line that is no row is the error that
/// `rows_of` raises.
pub fn rows_of(picture: &str, sd: Option<&str>) -> Result<Vec<CellRow>, String> {
    let mut rows = Vec::new();
    for (k, line) in picture.lines().enumerate() {
        let number = k + 1;
        let text = line.split('#').next().unwrap_or("").trim();
        if text.is_empty() {
            continue;
        }
        let (name, source) = (format!("line{number}"), format!("line {number}"));
        let words: Vec<&str> = text.split_whitespace().collect();
        if words[0] == "tap" {
            if words.len() != 2 {
                return Err(format!("{source}: a tap row is `tap <net>`"));
            }
            let mut taps = Taps::on(words[1]);
            taps.name = name;
            taps.source = Some(source);
            rows.push(CellRow::Taps(taps));
            continue;
        }
        if words.iter().filter(|w| **w == "|").count() > 1 {
            return Err(format!("{source}: a row has at most one `|`"));
        }
        let pattern = parse_row(text).map_err(|w| w.to_string())?;
        rows.push(CellRow::Transistors(Transistors {
            name,
            left: pattern.left,
            right: pattern.right,
            marks: pattern.marks,
            sd: sd.map_or(Value::None, Value::from),
            dummies: Value::Int(0),
            butted: Value::Bool(false),
            source: Some(source),
        }));
    }
    if rows.is_empty() {
        return Err("the picture has no rows".to_string());
    }
    Ok(rows)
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

/// `rows_of(picture, sd)`, which the test knows is a picture of rows.
pub fn picture(text: &str, sd: Option<&str>) -> Vec<CellRow> {
    rows_of(text, sd).expect("a picture of rows")
}

/// Each name of `pairs` to its image.
pub fn images_of(pairs: Vec<(String, String)>) -> BTreeMap<String, String> {
    pairs.into_iter().collect()
}

/// `rows` planned as native placement plans them: each device's and net's
/// image of the rows (`mirror_map`), the devices of `matched` matched and
/// the groups of `current` turned for the same current direction; bottom
/// up, with each net's image.
pub fn plan_rows(
    rows: &[CellRow],
    devices: &Devices,
    matched: &[&str],
    current: &[Vec<String>],
) -> planning::Result<(Vec<Row>, BTreeMap<String, String>)> {
    let (device_image, net_image) = mirror_map(rows, devices).map_err(planning::Error::Rows)?;
    let device_image = images_of(device_image);
    let net_image = images_of(net_image);
    let matched: BTreeSet<String> = matched.iter().map(|m| m.to_string()).collect();
    let planned = planning::plan(
        rows,
        &Given {
            devices,
            net_image: &net_image,
            device_image: &device_image,
            matched: &matched,
            current,
            grounds: &BTreeSet::new(),
        },
    )?;
    Ok((planned, net_image))
}

/// The rows of `picture`, bottom up, planned as native placement plans
/// them, and each net's image (testing.py's `planned`).
pub fn planned(picture: &str, devices: &Devices) -> (Vec<Row>, BTreeMap<String, String>) {
    plan_rows(&self::picture(picture, None), devices, &[], &[]).expect("the picture plans")
}

/// `rows`, from the top down, planned bottom up as native placement plans
/// them, which the test knows plan.
pub fn plan(rows: &[CellRow], devices: &Devices) -> Vec<Row> {
    plan_rows(rows, devices, &[], &[]).expect("the rows plan").0
}

/// Each of the `planned` rows drawn in its own coordinates, as the
/// placement draws them upright with no net of single cuts
/// (`building::upright`): each transistor row's widths in the order of
/// Python's sets of them.
pub fn upright(tech: &Tech, planned: &[Row]) -> Vec<mos::Row> {
    let widths: Vec<building::Widths> = planned
        .iter()
        .filter_map(|r| match r {
            Row::Mos(r) => Some(building::Widths {
                groups: set_order(r.groups.iter().map(|g| g.width)),
                images: set_order(r.images.iter().map(|g| g.width)),
            }),
            Row::Tap(_) => None,
        })
        .collect();
    building::upright(tech, LeastRows::default(), planned, &[], &widths).expect("the rows draw")
}

/// The transistor rows of `rows`, which the test knows are planned.
pub fn mos_rows(rows: &[Row]) -> Vec<planning::MosRow> {
    rows.iter()
        .filter_map(|row| match row {
            Row::Mos(row) => Some(row.clone()),
            Row::Tap(_) => None,
        })
        .collect()
}

// Geometry that tests compare drawn shapes with.

/// `shape`'s mirror image under the axis, x = 0, on its net's image.
pub fn mirrored(shape: &Shape, image: &BTreeMap<String, String>) -> Shape {
    let r = shape.rect;
    let net = image.get(&shape.net).unwrap_or(&shape.net);
    Shape::new(&shape.layer, Rect::new(-r.x1, r.y0, -r.x0, r.y1), net)
}

/// The pairs of `shapes` on one layer and on different nets that are
/// nearer each other than `space`, or that touch if it is 0 (testing.py's
/// `closer`).
pub fn closer(shapes: &[Shape], space: i64) -> Vec<(Shape, Shape)> {
    let mut found = Vec::new();
    for (i, a) in shapes.iter().enumerate() {
        for b in &shapes[i + 1..] {
            let near = if space > 0 {
                a.rect
                    .squared_distance(&b.rect)
                    .is_some_and(|d| d < (space as u128) * (space as u128))
            } else {
                a.rect.touches(&b.rect)
            };
            if a.layer == b.layer
                && !a.net.is_empty()
                && !b.net.is_empty()
                && a.net != b.net
                && near
            {
                found.push((a.clone(), b.clone()));
            }
        }
    }
    found
}

/// The spans of x that each net's `shapes` cover along y, from the left
/// (testing.py's `along`).
pub fn along(shapes: &[Shape], y: i64) -> BTreeMap<String, Vec<(i64, i64)>> {
    let mut sorted: Vec<&Shape> = shapes.iter().collect();
    sorted.sort_by_key(|s| s.rect.x0);
    let mut spans: BTreeMap<String, Vec<(i64, i64)>> = BTreeMap::new();
    for s in sorted {
        let r = s.rect;
        if !(r.y0 < y && y < r.y1) {
            continue;
        }
        let net = spans.entry(s.net.clone()).or_default();
        match net.last_mut() {
            Some(last) if r.x0 <= last.1 => last.1 = last.1.max(r.x1),
            _ => net.push((r.x0, r.x1)),
        }
    }
    spans
}

#[test]
fn the_pictures_plan_on_each_pdk() {
    for name in PDKS {
        let pdk = descriptor(name);
        for (case, text, devices) in pictures(&pdk) {
            let (rows, _) = planned(text, &devices);
            assert_eq!(rows.len(), picture(text, None).len(), "{name}, {case}");
        }
    }
}

/// Python's `random.Random`, as CPython draws it: the Mersenne Twister,
/// seeded by a str as `random.seed(str)` seeds it (version 2), so that the
/// random pictures are rows/testing.py's and the random gaps a Python
/// test's.
pub struct PyRandom {
    state: [u32; 624],
    index: usize,
}

impl PyRandom {
    const N: usize = 624;

    /// Seeded as `random.Random(seed)`: by the int of `seed`'s UTF-8 bytes
    /// followed by their SHA-512, big-endian, its 32-bit words least
    /// significant first (`init_by_array`).
    pub fn new(seed: &str) -> PyRandom {
        use sha2::Digest;
        let mut bytes = seed.as_bytes().to_vec();
        bytes.extend(sha2::Sha512::digest(seed.as_bytes()));
        let mut key = Vec::new();
        let mut end = bytes.len();
        while end > 0 {
            let start = end.saturating_sub(4);
            key.push(
                bytes[start..end]
                    .iter()
                    .fold(0u32, |w, b| (w << 8) | u32::from(*b)),
            );
            end = start;
        }
        while key.len() > 1 && key.last() == Some(&0) {
            key.pop();
        }
        let mut random = PyRandom {
            state: [0; 624],
            index: Self::N,
        };
        random.init_by_array(&key);
        random
    }

    fn init_genrand(&mut self, seed: u32) {
        self.state[0] = seed;
        for i in 1..Self::N {
            let prev = self.state[i - 1];
            self.state[i] = 1812433253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(i as u32);
        }
        self.index = Self::N;
    }

    fn init_by_array(&mut self, key: &[u32]) {
        self.init_genrand(19650218);
        let (mut i, mut j) = (1usize, 0usize);
        for _ in 0..Self::N.max(key.len()) {
            let prev = self.state[i - 1];
            self.state[i] = (self.state[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1664525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= Self::N {
                self.state[0] = self.state[Self::N - 1];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
        }
        for _ in 0..Self::N - 1 {
            let prev = self.state[i - 1];
            self.state[i] = (self.state[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1566083941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= Self::N {
                self.state[0] = self.state[Self::N - 1];
                i = 1;
            }
        }
        self.state[0] = 0x8000_0000;
    }

    /// The next 32 random bits (`genrand_uint32`).
    fn next(&mut self) -> u32 {
        const M: usize = 397;
        if self.index >= Self::N {
            for k in 0..Self::N {
                let y =
                    (self.state[k] & 0x8000_0000) | (self.state[(k + 1) % Self::N] & 0x7fff_ffff);
                let mag = if y & 1 == 1 { 0x9908_b0df } else { 0 };
                self.state[k] = self.state[(k + M) % Self::N] ^ (y >> 1) ^ mag;
            }
            self.index = 0;
        }
        let mut y = self.state[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    /// `random()`: a float in [0, 1) of 53 random bits.
    pub fn random(&mut self) -> f64 {
        let a = f64::from(self.next() >> 5);
        let b = f64::from(self.next() >> 6);
        (a * 67108864.0 + b) * (1.0 / 9007199254740992.0)
    }

    /// `getrandbits(k)`, for k from 1 to 32.
    pub fn bits(&mut self, k: u32) -> u32 {
        self.next() >> (32 - k)
    }

    /// `_randbelow(n)`: below `n`, by drawing `n.bit_length()` bits again
    /// while they are at or past it.
    fn below(&mut self, n: u32) -> u32 {
        let k = 32 - n.leading_zeros();
        loop {
            let r = self.bits(k);
            if r < n {
                return r;
            }
        }
    }

    /// `randint(a, b)`.
    pub fn randint(&mut self, a: u32, b: u32) -> u32 {
        a + self.below(b - a + 1)
    }

    /// `randrange(start, stop, step)`, for a step above 0: one of start,
    /// start + step, ... below `stop`.
    pub fn randrange(&mut self, start: i64, stop: i64, step: i64) -> i64 {
        let n = (stop - start + step - 1) / step;
        start + step * i64::from(self.below(u32::try_from(n).expect("a range of 32 bits")))
    }

    /// `choice(items)`.
    pub fn choice<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as u32) as usize]
    }
}
