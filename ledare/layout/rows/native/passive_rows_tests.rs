// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A row of a diode among the rows (`diode_row`): the diode as
//! `passives::diode` draws it, its diffusion's middle on the axis, its
//! tap's rail the row's rail, on the terminal that the tap ties, its
//! other terminal a contact that holds a via's pad, drawn once, and the
//! refusals of a row of no diode of the schematic.

use devices::passives::Diode;
use pdk_rust_proto::ledare::{Pdk, diode_class};
use tech::LeastRows;

use super::*;
use crate::declarations::{CellRow, Taps, Transistors};
use crate::fixtures::{descriptor, inverter};
use crate::instances::Children;
use crate::native::fixtures::tech;
use crate::native::{Placement, place};
use crate::text::Value;

fn diodes(names: &[&str]) -> Native {
    Native::Diodes(Diodes {
        names: names.iter().map(|n| n.to_string()).collect(),
        name: Value::from("guard"),
        source: Some("diodes.stk:4".into()),
    })
}

/// The schematic's diodes: D1, an N+ diode 1 um square from vss, the
/// substrate, to g, and D2, a P+ diode 1 um square from g to w, the
/// n-well, of `pdk`'s classes.
fn schematic(pdk: &Pdk) -> BTreeMap<String, Diode> {
    let cell = |junction: diode_class::Junction| {
        pdk.diode_classes
            .iter()
            .find(|c| c.junction.as_known() == Some(junction))
            .map(|c| c.cell.clone())
            .expect("a class of the junction")
    };
    [
        (
            "D1",
            Diode {
                a: "vss".into(),
                c: "g".into(),
                cell: cell(diode_class::Junction::N_IN_SUBSTRATE),
                width: 1000,
                length: 1000,
            },
        ),
        (
            "D2",
            Diode {
                a: "g".into(),
                c: "w".into(),
                cell: cell(diode_class::Junction::P_IN_NWELL),
                width: 1000,
                length: 1000,
            },
        ),
    ]
    .into_iter()
    .map(|(n, d)| (n.to_string(), d))
    .collect()
}

/// `rows` placed on `pdk` as one frame, with the schematic's diodes and
/// an inverter's MOSFETs.
fn placed(pdk: &str, rows: &[Native]) -> Placing<Placement> {
    let tech = tech(pdk);
    let found = descriptor(pdk);
    let devices = inverter(&found, 1);
    let diodes = schematic(&found);
    let given = Given {
        tech: &tech,
        least: LeastRows::default(),
        devices: &devices,
        grounds: &["vss".to_string()].into(),
        resistors: &BTreeMap::new(),
        capacitors: &BTreeMap::new(),
        diodes: &diodes,
        children: Children {
            instances: &BTreeMap::new(),
            cells: &BTreeMap::new(),
            differing: &BTreeSet::new(),
            modules: &BTreeMap::new(),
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
        rows: (0xd10de, rows.len() as u64),
        fill_groups: &[],
        units: &BTreeMap::new(),
    };
    place(&given, rows, &[], None, &[], &[], &[], &[])
}

#[test]
fn a_row_of_a_diode_is_its_drawing_centred_its_tap_s_rail_the_row_s() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let tech = tech(pdk);
        for (device, inner, outer, body) in [("D1", "c", "a", "vss"), ("D2", "a", "c", "w")] {
            let found = placed(pdk, &[diodes(&[device])]).expect("placed");
            let [row] = found.rows.as_slice() else {
                panic!("one row: {:?}", found.rows);
            };
            // Drawn as `passives::diode` draws it, moved across alone.
            let diode = &schematic(&descriptor(pdk))[device];
            let drawn = passives::diode(&tech, LeastRows::default(), device, diode).expect("drawn");
            assert_eq!(found.shapes.len(), drawn.shapes.len(), "{pdk} {device}");
            let diffusion = found
                .shapes
                .iter()
                .find(|s| s.layer == "diff")
                .expect("its diffusion")
                .rect;
            assert!(
                (diffusion.x0 + diffusion.x1).abs() <= tech.grid(),
                "{pdk} {device}: {diffusion:?} isn't centred"
            );
            // Its tap's rail is the row's, on the terminal that the tap
            // ties, and its other terminal its one contact.
            let rail = row.rail.as_ref().expect("a rail");
            assert_eq!(rail.name, "guard.rail");
            assert_eq!(rail.kind, "rail");
            assert_eq!(rail.shape.net, body, "{pdk} {device}");
            let drawn_rail = drawn
                .terminals
                .iter()
                .find(|t| t.name == outer)
                .expect("the tap's terminal");
            assert_eq!(rail.shape.rect.height(), drawn_rail.shape.rect.height());
            let names: Vec<&str> = row.contacts.iter().map(|c| c.name.as_str()).collect();
            assert_eq!(names, [format!("guard.{device}.{inner}")], "{pdk}");
            let contact = &row.contacts[0];
            assert_eq!(contact.kind, "terminal");
            let net = if inner == "a" { &diode.a } else { &diode.c };
            assert_eq!(&contact.shape.net, net, "{pdk} {device}");
            // Its terminal holds a via's pad either way.
            let via = &tech.pdk().layout.cuts[tech.cut_between("m1", "m2").expect("via1")];
            let pad = via.size_nm + 2 * tech.enclosure("m1", &via.name).expect("m1's").ends;
            let r = contact.shape.rect;
            assert!(
                r.width() >= pad && r.height() >= pad,
                "{pdk} {device}: {r:?}"
            );
            assert!(contact.shape.rect.y0 > rail.shape.rect.y1);
            assert_eq!(found.diodes.entries, [(device.to_string(), 1)]);
            assert!(found.strips.entries.is_empty() && found.plates.entries.is_empty());
            assert_eq!(row.clearance, drawn.clearance);
        }
    }
}

#[test]
fn a_row_of_a_diode_stacks_among_rows_of_transistors_and_their_taps() {
    // An inverter's rows above and below the diode, which ends the PMOS
    // row's well: each row stacks clear of the diode's drawing.
    let mos = |name: &str, device: &str, sd: &str| {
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
    };
    let tap = |name: &str, net: &str| {
        Native::Cell(CellRow::Taps(Taps {
            name: name.to_string(),
            ..Taps::on(net)
        }))
    };
    for pdk in ["gf180mcuD", "sky130A"] {
        let rows = [
            tap("top", "vdd"),
            mos("pmos", "MP", "down"),
            diodes(&["D1"]),
            mos("nmos", "MN", "up"),
            tap("bottom", "vss"),
        ];
        let found = placed(pdk, &rows).expect("placed");
        let row = |name: &str| found.rows.iter().find(|r| r.name == name).expect(name);
        let guard = row("guard");
        for other in ["pmos", "nmos"] {
            let r = row(other);
            assert!(
                r.envelope.y1 + guard.clearance <= guard.envelope.y0
                    || guard.envelope.y1 + guard.clearance <= r.envelope.y0,
                "{pdk}: {other} {:?} stands within the diode's clearance of {:?}",
                r.envelope,
                guard.envelope
            );
        }
    }
}

#[test]
fn a_row_of_no_diode_of_the_schematic_is_refused_after_its_source() {
    let found = placed("sky130A", &[diodes(&["MN"])]);
    let Err(Failure::Error(Error::Rows(words))) = found else {
        panic!("{found:?}");
    };
    assert_eq!(
        words,
        "diodes.stk:4: diodes('MN', name='guard'): MN is no diode of the schematic"
    );
    let again = Native::Diodes(Diodes {
        names: vec!["D1".into()],
        name: Value::from("again"),
        source: None,
    });
    let found = placed("sky130A", &[diodes(&["D1"]), again]);
    let Err(Failure::Error(Error::Rows(words))) = found else {
        panic!("{found:?}");
    };
    assert!(words.contains("draws D1 in two passive rows"), "{words}");
}
