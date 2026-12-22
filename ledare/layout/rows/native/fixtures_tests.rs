// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What native/'s tests share: rows of cells, taps and transistors made for
//! a test, what the placement is given of the rows of cells' fixtures
//! (`crate::fixtures`), the rows and the frames placed with it, and the
//! geometry of cells that a test changes.

use std::sync::atomic::{AtomicU64, Ordering};

use pdk_rust_proto::ledare::Pdk;

use super::*;
use crate::declarations::{Taps, Transistors};
use crate::fixtures::{cell_modules, descriptor, inverter, libraries, varied};

pub(super) fn tech(name: &str) -> Tech {
    varied(name, |_| {})
}

/// Each placement's own digest, so that none lends another its
/// measures.
pub(super) static PLACED: AtomicU64 = AtomicU64::new(0);

pub(super) fn cells_row(names: &[&str]) -> Native {
    Native::Instances(Instances {
        left: names.iter().map(|n| n.to_string()).collect(),
        right: None,
        name: Value::from("stages"),
        mirrored: Vec::new(),
        turned: Vec::new(),
        source: Some("cells.stk:4".into()),
    })
}

pub(super) fn tap(name: &str, net: &str) -> Native {
    Native::Cell(CellRow::Taps(Taps {
        name: name.to_string(),
        ..Taps::on(net)
    }))
}

pub(super) fn mos(name: &str, device: &str, sd: &str) -> Native {
    Native::Cell(CellRow::Transistors(Transistors {
        name: name.to_string(),
        left: vec![device.to_string()],
        right: None,
        marks: Vec::new(),
        sd: Value::from(sd),
        dummies: Value::Int(0),
        butted: Value::Bool(false),
        source: None,
    }))
}

/// `place` called with what the placement is given on `pdk`: the
/// fixtures' cells and modules, top's instances, and an inverter's
/// MOSFETs, MP and MN.
pub(super) fn given<T>(pdk: &str, place: impl FnOnce(&Given<'_>) -> T) -> T {
    given_changed(pdk, "top", |_| {}, place)
}

/// `place` called as [`given`] calls it, but with `module`'s instances.
pub(super) fn given_in<T>(pdk: &str, module: &str, place: impl FnOnce(&Given<'_>) -> T) -> T {
    given_changed(pdk, module, |_| {}, place)
}

/// [`given_in`]'s, the fixtures' cells changed by `change`.
pub(super) fn given_changed<T>(
    pdk: &str,
    module: &str,
    change: impl FnOnce(&mut BTreeMap<String, cell_rust_proto::ledare::Library>),
    place: impl FnOnce(&Given<'_>) -> T,
) -> T {
    given_varied(pdk, |_| {}, module, change, place)
}

/// [`given_changed`]'s, the PDK's descriptor changed by `vary`.
pub(super) fn given_varied<T>(
    pdk: &str,
    vary: impl FnOnce(&mut Pdk),
    module: &str,
    change: impl FnOnce(&mut BTreeMap<String, cell_rust_proto::ledare::Library>),
    place: impl FnOnce(&Given<'_>) -> T,
) -> T {
    let tech = varied(pdk, vary);
    let modules = cell_modules();
    let instances: BTreeMap<String, circuit_rust_proto::ledare::Instance> =
        match &modules[module].body {
            Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) => netlist
                .instances
                .iter()
                .map(|i| (i.name.clone(), i.clone()))
                .collect(),
            _ => panic!("{module} has a netlist"),
        };
    let mut libraries = libraries(pdk);
    change(&mut libraries);
    let devices = inverter(&descriptor(pdk), 1);
    let given = Given {
        tech: &tech,
        least: LeastRows::default(),
        devices: &devices,
        grounds: &["vss".to_string()].into(),
        resistors: &BTreeMap::new(),
        capacitors: &BTreeMap::new(),
        diodes: &BTreeMap::new(),
        children: Children {
            instances: &instances,
            cells: &libraries,
            differing: &BTreeSet::new(),
            modules: &modules,
            subcells: &BTreeMap::new(),
            child_interfaces: None,
        },
        matched: &BTreeSet::new(),
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &BTreeMap::new(),
        uncontacted: &crate::uncontacted::Circuit::default(),
        script: false,
        rows: (0xce11, PLACED.fetch_add(1, Ordering::Relaxed)),
        fill_groups: &[],
        units: &BTreeMap::new(),
    };
    place(&given)
}

/// `rows` placed on `pdk` as one frame ([`given`]).
pub(super) fn placed(pdk: &str, rows: &[Native]) -> Placing<Placement> {
    given(pdk, |given| {
        super::place(given, rows, &[], None, &[], &[], &[], &[])
    })
}

/// A frame of `rows` named `name`, of no gaps or images stated.
pub(super) fn frame(name: &str, rows: Vec<Native>) -> Option<Frame> {
    Some(Frame {
        name: name.to_string(),
        rows,
        gaps: Vec::new(),
        images: Vec::new(),
    })
}

/// `frames` placed side by side on `pdk`, aligned at their tops, with
/// `meets`, of `module`'s instances.
pub(super) fn beside(
    pdk: &str,
    module: &str,
    frames: &[Option<Frame>],
    meets: &[Meet],
) -> Placing<Placement> {
    beside_lined(pdk, module, frames, meets, &[])
}

/// `frames` placed side by side as [`beside`] places them, with
/// `line_ups` too.
pub(super) fn beside_lined(
    pdk: &str,
    module: &str,
    frames: &[Option<Frame>],
    meets: &[Meet],
    line_ups: &[LineUp],
) -> Placing<Placement> {
    given_in(pdk, module, |given| {
        place_frames(
            given,
            frames,
            &[],
            &Value::from("top"),
            &[],
            None,
            None,
            meets,
            line_ups,
        )
    })
}

/// The geometry of `libraries`' cell `name`, its Library's first.
pub(super) fn geometry_of<'a>(
    libraries: &'a mut BTreeMap<String, cell_rust_proto::ledare::Library>,
    name: &str,
) -> &'a mut cell_rust_proto::ledare::Geometry {
    let library = libraries.get_mut(name).expect("its cells");
    let Some(cell_rust_proto::ledare::cell::Body::Geometry(geometry)) =
        library.cells[0].body.as_mut()
    else {
        panic!("{name}'s geometry");
    };
    geometry
}

/// An m3 shape of `net` from (x0, y0) to (x1, y1).
pub(super) fn m3(net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> cell_rust_proto::ledare::Shape {
    cell_rust_proto::ledare::Shape {
        layer: "m3".to_string(),
        net: net.to_string(),
        rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A rectangle from (x0, y0) to (x1, y1) of cell.proto's.
pub(super) fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> cell_rust_proto::ledare::Rect {
    cell_rust_proto::ledare::Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}
