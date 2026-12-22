// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a frame is refused for before its rows are stacked: a wrong gap, a
//! row of cells in a guard ring, an instance in two rows, and a ring that
//! the PDK's n-well can't hold.

use std::collections::BTreeMap;

use tech::LeastRows;

use super::*;
use crate::checking::Devices;
use crate::declarations::{Instances, Taps, Transistors};
use crate::instances::Children;
use crate::native::fixtures::{cells_row, given, mos, placed, tap, tech};
use crate::native::place;
use crate::uncontacted;

#[test]
fn a_wrong_gap_is_refused_at_the_source_of_the_row_above_it() {
    // The declarations hold no place of a gap's own, so its refusal
    // stands after the source of the row above it, where the diagram
    // declares it, and names that row and the gap.
    let at = |line: u32, row: Native| match row {
        Native::Cell(CellRow::Taps(t)) => Native::Cell(CellRow::Taps(Taps {
            source: Some(format!("inv.stk:{line}")),
            ..t
        })),
        Native::Cell(CellRow::Transistors(t)) => Native::Cell(CellRow::Transistors(Transistors {
            source: Some(format!("inv.stk:{line}")),
            ..t
        })),
        other => other,
    };
    let rows = [at(3, tap("ground", "vss")), at(4, mos("nmos", "MN", "up"))];
    let found = given("gf180mcuD", |given| {
        place(given, &rows, &[StatedGap::Nm(-1)], None, &[], &[], &[], &[])
    });
    let Err(Failure::Error(Error::Rows(words))) = found else {
        panic!("{found:?}");
    };
    assert_eq!(
        words,
        format!(
            "inv.stk:3: place_rows gaps must be nonnegative integer nanometres, or at_least \
             them (auto, at_least(n)): the gap below {} is -1",
            rows[0].code()
        )
    );
}

fn ringed(name: &str, ring: &str, around: &str, net: &str) -> Native {
    Native::Cell(CellRow::Taps(Taps {
        name: name.to_string(),
        ring: ring.to_string(),
        around: around.to_string(),
        ..Taps::on(net)
    }))
}

#[test]
fn a_row_of_cells_stands_in_no_guard_ring_after_its_own_source() {
    let refusal = |rows: &[Native]| match placed("sky130A", rows) {
        Err(Failure::Error(Error::Rows(words))) => words,
        found => panic!("a row of cells in a ring is refused: {found:?}"),
    };
    let opening = "cells.stk:4: instances('X1', name='stages'): it stands in ring";
    // Between a ring's taps, below its transistors.
    let words = refusal(&[
        ringed("top", "guard", "", "vss"),
        mos("nmos", "MN", "up"),
        cells_row(&["X1"]),
        ringed("bottom", "guard", "", "vss"),
    ]);
    assert_eq!(
        words,
        format!(
            "{opening} 'guard', between its tap rows, and a ring surrounds rows of \
             transistors and taps alone: put it outside the ring"
        )
    );
    // Between an outer ring's top tap and its inner ring's, where the
    // rows of transistors and taps alone stand next to each other.
    let words = refusal(&[
        ringed("outer_top", "outer", "inner", "vdd"),
        cells_row(&["X1"]),
        ringed("inner_top", "inner", "", "vss"),
        mos("nmos", "MN", "up"),
        ringed("inner_bottom", "inner", "", "vss"),
        ringed("outer_bottom", "outer", "inner", "vdd"),
    ]);
    assert!(words.starts_with(&format!("{opening} 'outer'")), "{words}");
}

#[test]
fn an_instance_is_placed_once() {
    assert_eq!(
        placed(
            "sky130A",
            &[
                cells_row(&["X1", "X2"]),
                Native::Instances(Instances {
                    name: Value::from("again"),
                    ..match cells_row(&["X2"]) {
                        Native::Instances(i) => i,
                        _ => unreachable!(),
                    }
                }),
            ]
        ),
        Err(Failure::Error(Error::Rows(
            "place_rows places X2 in two rows of cells; an instance is placed once".to_string()
        )))
    );
}

/// On sky130A (whose deck forbids an n-well with a hole, `nwell.6`), a frame
/// with both a forbidden nested guard ring and a narrow transistor refuses
/// the forbidden ring rather than hiding it behind finger-width advice.
#[test]
fn forbidden_nested_guard_ring_precedes_narrow_finger_advice() {
    use circuit_rust_proto::ledare::{Mosfet, Polarity};

    use crate::checking::Grounds;
    use crate::declarations::Transistors;

    let sky = tech("sky130A");
    let make = |polarity: Polarity, bulk: &str, width_nm: i64| Mosfet {
        d: "out".into(),
        g: "in".into(),
        s: bulk.into(),
        b: bulk.into(),
        cell: if polarity == Polarity::NMOS {
            "sky130_fd_pr__nfet_01v8".into()
        } else {
            "sky130_fd_pr__pfet_01v8".into()
        },
        device_class: "core".into(),
        polarity: polarity.into(),
        finger_width_nm: width_nm,
        length_nm: 150,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    let devices: Devices = [
        ("MN1".into(), make(Polarity::NMOS, "vss", 200)),
        ("MP1".into(), make(Polarity::PMOS, "vdd", 420)),
    ]
    .into_iter()
    .collect();
    let grounds: Grounds = ["vss".to_string()].into_iter().collect();
    let empty_res = BTreeMap::new();
    let empty_cap = BTreeMap::new();
    let empty_dio = BTreeMap::new();
    let empty_inst = BTreeMap::new();
    let empty_cells = BTreeMap::new();
    let empty_mods = BTreeMap::new();
    let empty_sub = BTreeMap::new();
    let empty_units = BTreeMap::new();
    let empty_set = BTreeSet::new();
    let empty_untaken = BTreeMap::new();
    let empty_uncontacted = uncontacted::Circuit::default();
    let given = Given {
        tech: &sky,
        least: LeastRows::default(),
        devices: &devices,
        resistors: &empty_res,
        capacitors: &empty_cap,
        diodes: &empty_dio,
        grounds: &grounds,
        matched: &empty_set,
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &empty_untaken,
        uncontacted: &empty_uncontacted,
        rows: (0, 0),
        children: Children {
            instances: &empty_inst,
            cells: &empty_cells,
            differing: &empty_set,
            modules: &empty_mods,
            subcells: &empty_sub,
            child_interfaces: None,
        },
        fill_groups: &[],
        units: &empty_units,
        script: false,
    };
    let ring_tap = |name: &str, net: &str, ring: &str, around: &str| {
        Native::Cell(CellRow::Taps(Taps {
            name: name.into(),
            ring: ring.into(),
            around: around.into(),
            source: Some("ring.stk:5".into()),
            ..Taps::on(net)
        }))
    };
    let rows = vec![
        Native::Cell(CellRow::Taps(Taps {
            name: "ptap".into(),
            ..Taps::on("vdd")
        })),
        Native::Cell(CellRow::Transistors(Transistors {
            name: "pmos".into(),
            left: vec!["MP1".into()],
            right: None,
            marks: Vec::new(),
            sd: Value::from("up"),
            dummies: Value::Int(0),
            butted: Value::Bool(false),
            source: Some("ring.stk:3".into()),
        })),
        ring_tap("outer_top", "vdd", "outer", "inner"),
        ring_tap("inner_top", "vss", "inner", ""),
        Native::Cell(CellRow::Transistors(Transistors {
            name: "nmos".into(),
            left: vec!["MN1".into()],
            right: None,
            marks: Vec::new(),
            sd: Value::from("down"),
            dummies: Value::Int(0),
            butted: Value::Bool(false),
            source: Some("ring.stk:8".into()),
        })),
        ring_tap("inner_bot", "vss", "inner", ""),
        ring_tap("outer_bot", "vdd", "outer", "inner"),
    ];
    let err = place(&given, &rows, &[], None, &[], &[], &[], &[]).unwrap_err();
    let Failure::Error(Error::Rows(words)) = err else {
        panic!("expected nwell.6 nested guard-ring refusal, got {err:?}");
    };
    assert!(
        words.contains("n-well with a hole in it") && words.contains("nwell.6"),
        "unexpected error: {words}"
    );
}
