// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use circuit_rust_proto::ledare::{
    Device, Intent, MatchGroup, Mosfet, Netlist, PdkCapacitor, Polarity, Port, ResistanceCritical,
    SymmetryPair, intent,
};
use part_rust_proto::ledare::stick::Part;
use rows::declarations::{Capacitors, Instances, Taps, Transistors};
use rows::messages::row_message;
use rows::text::Value;
use statements::{NoMatchedEnclosures, Relaxation, SingleCuts};

fn mos(name: &str, [d, g, s, b]: [&str; 4]) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(Mosfet {
            d: d.to_string(),
            g: g.to_string(),
            s: s.to_string(),
            b: b.to_string(),
            cell: "nfet_03v3".to_string(),
            device_class: "core".to_string(),
            polarity: Polarity::NMOS.into(),
            finger_width_nm: 1000,
            length_nm: 500,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn res(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: "vss".to_string(),
            cell: "ppolyf_u_1k".to_string(),
            device_class: "poly_high".to_string(),
            width_nm: 1000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn cap(name: &str, a: &str, b: &str) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(PdkCapacitor {
            a: a.to_string(),
            b: b.to_string(),
            cell: "cap_mim_2f0fF".to_string(),
            device_class: "mim".to_string(),
            width_nm: 5000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn stated(kind: intent::Kind) -> Intent {
    Intent {
        kind: Some(kind),
        ..Default::default()
    }
}

fn sym(a: &str, b: &str) -> Intent {
    stated(
        SymmetryPair {
            a: a.to_string(),
            b: b.to_string(),
            ..Default::default()
        }
        .into(),
    )
}

fn group(members: &[&str], geometry: &[match_group::Geometry]) -> Intent {
    stated(
        MatchGroup {
            members: members.iter().map(|m| m.to_string()).collect(),
            geometry: geometry.iter().map(|g| (*g).into()).collect(),
            ..Default::default()
        }
        .into(),
    )
}

/// A module `cell` of `devices` and `intents`, whose ports are `ports`
/// and whose nets are those of its ports and its devices.
fn module(ports: &[&str], devices: Vec<Device>, intents: Vec<Intent>) -> Module {
    let mut nets: Vec<String> = ports.iter().map(|p| p.to_string()).collect();
    for device in &devices {
        let terminals: Vec<String> = match &device.kind {
            Some(device::Kind::Mosfet(m)) => {
                vec![m.d.clone(), m.g.clone(), m.s.clone(), m.b.clone()]
            }
            Some(device::Kind::PdkResistor(r)) => vec![r.a.clone(), r.b.clone(), r.body.clone()],
            Some(device::Kind::PdkCapacitor(c)) => vec![c.a.clone(), c.b.clone()],
            Some(
                device::Kind::PdkDiode(_)
                | device::Kind::IdealResistor(_)
                | device::Kind::IdealCapacitor(_)
                | device::Kind::IdealInductor(_)
                | device::Kind::VoltageSource(_)
                | device::Kind::CurrentSource(_)
                | device::Kind::Vcvs(_)
                | device::Kind::Vccs(_)
                | device::Kind::Switch(_),
            )
            | None => Vec::new(),
        };
        for net in terminals {
            if !nets.contains(&net) {
                nets.push(net);
            }
        }
    }
    Module {
        name: "cell".to_string(),
        ports: ports
            .iter()
            .map(|port| Port {
                name: port.to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(
            Netlist {
                nets,
                devices,
                intents,
                ..Default::default()
            }
            .into(),
        ),
        ..Default::default()
    }
}

/// A differential pair, M1 and M2, on its tail M0, loaded by R1 and R2,
/// with `intents`.
fn pair(intents: Vec<Intent>) -> Module {
    module(
        &["inp", "inn", "outp", "outn", "vb", "vdd", "vss"],
        vec![
            mos("M1", ["outn", "inp", "tail", "vss"]),
            mos("M2", ["outp", "inn", "tail", "vss"]),
            mos("M0", ["tail", "vb", "vss", "vss"]),
            res("R1", "vdd", "outn"),
            res("R2", "vdd", "outp"),
        ],
        intents,
    )
}

fn package(module: &Module) -> Package {
    Package {
        modules: vec![module.clone()],
        ..Default::default()
    }
}

fn names(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

/// A row of transistors, `left | right`, written at `source`.
fn row(name: &str, left: &str, right: Option<&str>, source: &str) -> Native {
    Native::Cell(CellRow::Transistors(Transistors {
        name: name.to_string(),
        left: names(left),
        right: right.map(names),
        marks: Vec::new(),
        sd: Value::from("up"),
        dummies: Value::Int(0),
        butted: Value::Bool(false),
        source: Some(source.to_string()),
    }))
}

fn tap(net: &str, source: &str) -> Native {
    Native::Cell(CellRow::Taps(Taps {
        name: net.to_string(),
        source: Some(source.to_string()),
        ..Taps::on(net)
    }))
}

fn resistors(left: &str, right: &str, flipped: &[&str], source: Option<&str>) -> Native {
    Native::Resistors(Resistors {
        left: names(left),
        right: Some(names(right)),
        name: Value::from("loads"),
        tap: Value::from("down"),
        flipped: Value::Tuple(flipped.iter().map(|f| Value::from(*f)).collect()),
        flipped_names: flipped.iter().map(|f| f.to_string()).collect(),
        turned: Vec::new(),
        source: source.map(str::to_string),
    })
}

/// The declarations of one frame of no name, `place_rows`', of `rows`.
fn declarations(rows: &[Native]) -> Declarations {
    Declarations {
        frames: vec![message::DeclaredFrame {
            rows: rows.iter().map(row_message).collect(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn checked(module: &Module, rows: &[Native]) -> Result<(), Failure> {
    check_pairs(&package(module), module, &declarations(rows))
}

fn least_spaces(layers: &[&str]) -> Stated {
    Stated::Relaxation(Relaxation {
        kind: Relaxed::LeastSpaces,
        nets: Vec::new(),
        layers: layers.iter().map(|l| l.to_string()).collect(),
        why: "w".to_string(),
        at: Vec::new(),
    })
}

#[test]
fn the_least_rows_are_every_layer_of_a_least_space_of_poly_or_diff() {
    let statements = [
        least_spaces(&["poly", "m1"]),
        least_spaces(&["m2"]),
        least_spaces(&["diff"]),
        Stated::Relaxation(Relaxation {
            kind: Relaxed::LeastWidths,
            nets: Vec::new(),
            layers: vec!["poly".to_string()],
            why: "w".to_string(),
            at: Vec::new(),
        }),
    ];
    assert_eq!(
        least_rows(&statements),
        BTreeSet::from(["diff".to_string(), "m1".to_string(), "poly".to_string()])
    );
    assert!(least_rows(&[]).is_empty());
}

fn declined(devices: &[&str]) -> Stated {
    Stated::NoMatchedEnclosures(NoMatchedEnclosures {
        devices: devices.iter().map(|d| d.to_string()).collect(),
        why: "w".to_string(),
    })
}

fn strings(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|i| i.to_string()).collect()
}

#[test]
fn the_matched_devices_are_the_groups_and_a_critical_nets_less_those_declined() {
    let cell = pair(vec![
        group(&["M1", "M2"], &[match_group::Geometry::UNIT_DEVICES]),
        stated(
            ResistanceCritical {
                net: "tail".to_string(),
                ..Default::default()
            }
            .into(),
        ),
    ]);
    // M0 carries the tail's current; M1 and M2 too, and are members.
    assert_eq!(matched(&cell, &[]), strings(&["M0", "M1", "M2"]));
    assert_eq!(matched(&cell, &[declined(&["M1"])]), strings(&["M0", "M2"]));
    // A statement of no devices declines every member, but not a
    // critical net's devices beside them.
    assert_eq!(
        matched(&cell, &[declined(&["M1"]), declined(&[])]),
        strings(&["M0"])
    );
}

#[test]
fn the_current_groups_ask_for_the_same_current_direction() {
    let cell = pair(vec![
        group(&["M2", "M1"], &[match_group::Geometry::CURRENT_DIRECTION]),
        group(&["R1", "R2"], &[match_group::Geometry::UNIT_DEVICES]),
    ]);
    assert_eq!(current(&cell), [strings(&["M1", "M2"])]);
}

#[test]
fn a_request_holds_its_inputs_each_sorted() {
    let cell = pair(vec![
        group(
            &["M2", "M1"],
            &[
                match_group::Geometry::CURRENT_DIRECTION,
                match_group::Geometry::UNIT_DEVICES,
            ],
        ),
        group(&["R2", "R1"], &[match_group::Geometry::CURRENT_DIRECTION]),
    ]);
    let rules = Pdk {
        name: "pdk".to_string(),
        ..Default::default()
    };
    let rows = declarations(&[row("pair", "M1", Some("M2"), "a.py:1")]);
    let statements = [
        least_spaces(&["poly", "m1"]),
        Stated::SingleCuts(SingleCuts {
            nets: vec!["vss".to_string(), "outp".to_string()],
            why: "w".to_string(),
            at: Vec::new(),
        }),
        Stated::SingleCuts(SingleCuts {
            nets: vec!["inp".to_string()],
            why: "w".to_string(),
            at: vec!["via".to_string()],
        }),
    ];
    let found = request(&rules, &rows, &cell, &statements);
    assert_eq!(found.rules.as_option(), Some(&rules));
    assert_eq!(found.declarations.as_option(), Some(&rows));
    assert_eq!(found.circuit.as_option(), Some(&cell));
    assert_eq!(found.least_rows, ["m1", "poly"]);
    assert_eq!(found.matched, ["M1", "M2", "R1", "R2"]);
    let current: Vec<Vec<String>> = found.current.iter().map(|m| m.members.clone()).collect();
    assert_eq!(current, [["M1", "M2"], ["R1", "R2"]]);
    // A net's single cuts whole, and not at its vias.
    assert_eq!(found.single, ["outp", "vss"]);
    assert!(found.rail_widths.is_empty());
    assert!(found.again.as_option().is_none());
}

#[test]
fn a_declared_pair_that_the_rows_mirror_passes() {
    let cell = pair(vec![sym("M1", "M2"), sym("R1", "R2")]);
    let rows = [
        row("pair", "M1", Some("M2"), "a.py:1"),
        row("tail", "M0", Some("M0"), "a.py:2"),
        tap("vss", "a.py:3"),
        resistors("R1", "R2", &[], Some("a.py:4")),
    ];
    assert_eq!(checked(&cell, &rows), Ok(()));
}

#[test]
fn rows_without_an_axis_are_not_checked() {
    let cell = pair(vec![]);
    let rows = [row("pair", "M1 M2", None, "a.py:1"), tap("vss", "a.py:2")];
    assert_eq!(checked(&cell, &rows), Ok(()));
}

#[test]
fn a_pair_on_the_axis_is_refused_after_its_rows_source() {
    let cell = pair(vec![sym("M1", "M2")]);
    let rows = [row("pair", "M1", Some("M1"), "a.py:1")];
    assert_eq!(
        checked(&cell, &rows),
        Err(Failure::Rows(
            "a.py:1: row(\"M1 | M1\", sd=\"up\", name=\"pair\"): M1 is on the axis, but the \
             schematic pairs it with M2"
                .to_string()
        ))
    );
}

#[test]
fn an_undeclared_symmetry_is_to_be_declared() {
    let cell = pair(vec![]);
    let rows = [
        row("pair", "M1", Some("M2"), "a.py:1"),
        row("tail", "M0", Some("M0"), "a.py:2"),
    ];
    assert_eq!(
        checked(&cell, &rows),
        Err(Failure::Rows(
            "the rows mirror (M1, M2), which with (R1, R2) is a symmetry of the circuit: \
             declare them as symmetric pairs in the schematic; add ParasiticSymmetry() to \
             require equal parasitics"
                .to_string()
        ))
    );
}

#[test]
fn a_mirrored_row_that_is_no_symmetry_is_to_be_declared_mirrored() {
    // A current mirror's load, its diode on one side: no symmetry.
    let cell = module(
        &["inp", "inn", "out", "vb", "vdd", "vss"],
        vec![
            mos("M1", ["x", "inp", "tail", "vss"]),
            mos("M2", ["out", "inn", "tail", "vss"]),
            mos("M3", ["x", "x", "vdd", "vdd"]),
            mos("M4", ["out", "x", "vdd", "vdd"]),
            mos("M0", ["tail", "vb", "vss", "vss"]),
        ],
        vec![],
    );
    let rows = [row("pair", "M1", Some("M2"), "a.py:1")];
    assert_eq!(
        checked(&cell, &rows),
        Err(Failure::Rows(
            "the rows mirror (M1, M2), which the schematic neither pairs nor mirrors, and \
             which are no symmetry of the circuit: declare them as mirrored pairs \
             (`Mirrored(...)` in `intents=`); add ParasiticSymmetry() to require equal \
             parasitics"
                .to_string()
        ))
    );
}

#[test]
fn a_paired_capacitor_in_its_row_is_refused_after_the_rows_source() {
    let cell = module(
        &["a", "b", "vss"],
        vec![cap("C1", "a", "vss"), cap("C2", "b", "vss")],
        vec![sym("C1", "C2")],
    );
    let capacitors = |name: &str, source: Option<&str>| {
        Native::Capacitors(Capacitors {
            names: vec![name.to_string()],
            name: Value::from(name.to_lowercase().as_str()),
            contacts: Value::from("left"),
            turned: Vec::new(),
            source: source.map(str::to_string),
        })
    };
    let rows = [capacitors("C1", Some("a.py:7")), capacitors("C2", None)];
    assert_eq!(
        checked(&cell, &rows),
        Err(Failure::Rows(
            "a.py:7: capacitors('C1', name='c1', contacts='left'): the schematic pairs C1 with \
             C2, but nothing makes their rows each other's images: a row of a capacitor has no \
             axis, so its frame must make its row the image of the row that draws C2 (in a \
             stick diagram, a mirror_y, or a half_turn without about, of the frame whose band \
             order pairs the two rows; in a script, `images` on `frame` or single-frame \
             `place_rows`); \
             capacitors('C2', name='c2', contacts='left'): the schematic pairs C2 with C1, but \
             nothing makes their rows each other's images: a row of a capacitor has no axis, so \
             its frame must make its row the image of the row that draws C1 (in a stick diagram, \
             a mirror_y, or a half_turn without about, of the frame whose band order pairs the \
             two rows; in a script, `images` on `frame` or single-frame `place_rows`)"
                .to_string()
        ))
    );
}

/// A differential pair, M1 and M2, on its tail M0, with a MIM capacitor on
/// each drain to vss, C1 on outn and C2 on outp, `c2` C2's plates' nets,
/// with `intents`.
fn capped(c2: (&str, &str), intents: Vec<Intent>) -> Module {
    module(
        &["inp", "inn", "outp", "outn", "vb", "vss"],
        vec![
            mos("M1", ["outn", "inp", "tail", "vss"]),
            mos("M2", ["outp", "inn", "tail", "vss"]),
            mos("M0", ["tail", "vb", "vss", "vss"]),
            cap("C1", "outn", "vss"),
            cap("C2", c2.0, c2.1),
        ],
        intents,
    )
}

/// A row of the capacitor `device`, written at `source`.
fn capacitor_row(device: &str, source: &str) -> Native {
    Native::Capacitors(Capacitors {
        names: vec![device.to_string()],
        name: Value::from(device.to_lowercase().as_str()),
        contacts: Value::from("right"),
        turned: Vec::new(),
        source: Some(source.to_string()),
    })
}

/// A row of capacitor units named `name` of `pattern` (with `|` for an
/// axis), written at `source`.
fn units_row(name: &str, pattern: &str, source: &str) -> Native {
    let (places, right) = match pattern.split_once('|') {
        Some((left, right)) => (names(left), Some(names(right))),
        None => (names(pattern), None),
    };
    Native::CapacitorUnits(rows::declarations::CapacitorUnits {
        places,
        right,
        name: Value::from(name),
        legs: Value::from("down"),
        turned: Vec::new(),
        source: Some(source.to_string()),
    })
}

/// A frame of a test: its rows and its row images, as `(a, b, across)`.
type Framed<'a> = (&'a [Native], &'a [(u32, u32, bool)]);

/// The declarations of `frames`: one frame of no name, `place_rows`', or
/// frames named f0, f1, and so on.
fn framed(frames: &[Framed<'_>]) -> Declarations {
    let several = frames.len() > 1;
    Declarations {
        frames: frames
            .iter()
            .enumerate()
            .map(|(k, (rows, images))| message::DeclaredFrame {
                name: if several {
                    format!("f{k}")
                } else {
                    String::new()
                },
                rows: rows.iter().map(row_message).collect(),
                images: images
                    .iter()
                    .map(|&(a, b, across)| message::RowImage {
                        a,
                        b,
                        across,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn checked_framed(module: &Module, frames: &[Framed<'_>]) -> Result<(), Failure> {
    check_pairs(&package(module), module, &framed(frames))
}

#[test]
fn two_rows_of_a_capacitor_that_a_statement_pairs_picture_the_pair() {
    let cell = capped(("outp", "vss"), vec![sym("M1", "M2"), sym("C1", "C2")]);
    let caps = [
        capacitor_row("C1", "a.stk:1"),
        tap("vss", "a.stk:2"),
        capacitor_row("C2", "a.stk:3"),
    ];
    // Under mirror_y, and under a half_turn.
    assert_eq!(checked_framed(&cell, &[(&caps, &[(0, 2, false)])]), Ok(()));
    assert_eq!(checked_framed(&cell, &[(&caps, &[(0, 2, true)])]), Ok(()));
}

#[test]
fn rows_of_transistors_without_an_axis_stay_unchecked_beside_a_pictured_pair() {
    // The schematic pairs M1 and M2, which rows without an axis draw: the
    // pair that the statement pictures switches no check of theirs on, in
    // the same frame and in another.
    let cell = capped(("outp", "vss"), vec![sym("M1", "M2"), sym("C1", "C2")]);
    let one = [
        capacitor_row("C1", "a.stk:1"),
        row("upper", "M1", None, "a.stk:2"),
        tap("vss", "a.stk:3"),
        row("lower", "M2", None, "a.stk:4"),
        capacitor_row("C2", "a.stk:5"),
    ];
    assert_eq!(checked_framed(&cell, &[(&one, &[(0, 4, false)])]), Ok(()));
    let caps = [
        capacitor_row("C1", "a.stk:1"),
        capacitor_row("C2", "a.stk:2"),
    ];
    let pair = [
        row("upper", "M1", None, "a.stk:3"),
        tap("vss", "a.stk:4"),
        row("lower", "M2 M0", None, "a.stk:5"),
    ];
    assert_eq!(
        checked_framed(&cell, &[(&caps, &[(0, 1, false)]), (&pair, &[])]),
        Ok(())
    );
    // A row with an axis of its own switches them on, as before.
    let axis = [
        row("upper", "M1", None, "a.stk:3"),
        row("tail", "M0", Some("M0"), "a.stk:4"),
        row("lower", "M2", None, "a.stk:5"),
    ];
    let Err(Failure::Rows(words)) =
        checked_framed(&cell, &[(&caps, &[(0, 1, false)]), (&axis, &[])])
    else {
        panic!("rows of transistors without an axis beside one with an axis pass");
    };
    assert!(words.contains("M1 is in no row with an axis"), "{words}");
}

#[test]
fn an_order_that_pairs_a_capacitors_row_with_another_row_pictures_nothing() {
    // row("M1"), rail, row("M2"), c1, c2 under a mirror_y without `within`
    // pairs M1's row with c2 and M2's with c1, which the declarations
    // don't write, so nothing makes C1 the image of C2.
    let cell = capped(("outp", "vss"), vec![sym("M1", "M2"), sym("C1", "C2")]);
    let rows = [
        row("upper", "M1", None, "a.stk:1"),
        tap("vss", "a.stk:2"),
        row("lower", "M2", None, "a.stk:3"),
        capacitor_row("C1", "a.stk:4"),
        capacitor_row("C2", "a.stk:5"),
    ];
    let Err(Failure::Rows(words)) = checked_framed(&cell, &[(&rows, &[])]) else {
        panic!("an unpictured pair of capacitors passes");
    };
    assert!(
        words.starts_with(
            "a.stk:4: capacitors('C1', name='c1', contacts='right'): the schematic pairs C1 with \
             C2, but nothing makes their rows each other's images: a row of a capacitor has no \
             axis, so its frame must make its row the image of the row that draws C2 (in a \
             stick diagram, a mirror_y, or a half_turn without about, of the frame whose band \
             order pairs the two rows; in a script, `images` on `frame` or single-frame \
             `place_rows`)"
        ),
        "{words}"
    );
    // A pair of rows of which one is no capacitor's pictures nothing
    // either; the placement refuses it.
    assert_eq!(
        checked_framed(&cell, &[(&rows, &[(0, 4, false), (1, 3, false)])]),
        checked_framed(&cell, &[(&rows, &[])])
    );
}

#[test]
fn a_capacitor_whose_row_is_its_own_image_is_on_the_axis() {
    let cell = capped(("outp", "vss"), vec![sym("C1", "C2")]);
    let rows = [
        capacitor_row("C1", "a.stk:1"),
        capacitor_row("C2", "a.stk:2"),
        capacitor_row("C3", "a.stk:3"),
    ];
    let Err(Failure::Rows(words)) = checked_framed(&cell, &[(&rows[..1], &[(0, 0, false)])]) else {
        panic!("a paired capacitor on the axis passes");
    };
    assert!(
        words.starts_with(
            "a.stk:1: capacitors('C1', name='c1', contacts='right'): C1 is on the axis, but the \
             schematic pairs it with C2"
        ),
        "{words}"
    );
}

#[test]
fn a_capacitor_pictured_as_another_than_the_schematics_image_is_refused() {
    let mut cell = capped(("outp", "vss"), vec![sym("C1", "C2")]);
    if let Some(module::Body::Netlist(netlist)) = cell.body.as_mut() {
        netlist.devices.push(cap("C3", "outp", "vss"));
    }
    let rows = [
        capacitor_row("C1", "a.stk:1"),
        capacitor_row("C3", "a.stk:2"),
        capacitor_row("C2", "a.stk:3"),
    ];
    let Err(Failure::Rows(words)) = checked_framed(&cell, &[(&rows, &[(0, 1, false)])]) else {
        panic!("a capacitor pictured as another's image passes");
    };
    assert!(
        words.starts_with(
            "a.stk:1: capacitors('C1', name='c1', contacts='right'): C1 is mirrored to C3, but \
             the schematic pairs it with C2"
        ),
        "{words}"
    );
}

#[test]
fn a_pictured_pair_that_the_schematic_doesnt_declare_is_to_be_declared() {
    let cell = capped(("outp", "vss"), vec![sym("M1", "M2")]);
    let rows = [
        capacitor_row("C1", "a.stk:1"),
        capacitor_row("C2", "a.stk:2"),
    ];
    assert_eq!(
        checked_framed(&cell, &[(&rows, &[(0, 1, false)])]),
        Err(Failure::Rows(
            "the rows mirror (C1, C2), which is a symmetry of the circuit: declare them as \
             symmetric pairs in the schematic; add ParasiticSymmetry() to require equal \
             parasitics; (C1, C2) are capacitors that a row's axis or its frame's images picture: \
             the advice to declare them doesn't check that each one's top plate would then be the \
             other's image, nor that the declarations would validate, which the rows' check and \
             the schematic's validation do once they are declared"
                .to_string()
        ))
    );
}

#[test]
fn a_pair_whose_symmetry_takes_one_top_plate_for_the_others_bottom_plate_is_refused() {
    // C2's top plate on vss and its bottom plate on outp: the symmetry
    // takes C1's top plate, on outn, for C2's bottom plate.
    let cell = capped(("vss", "outp"), vec![sym("M1", "M2"), sym("C1", "C2")]);
    let rows = [
        capacitor_row("C1", "a.stk:1"),
        capacitor_row("C2", "a.stk:2"),
    ];
    assert_eq!(
        checked_framed(&cell, &[(&rows, &[(0, 1, false)])]),
        Err(Failure::Rows(
            "a.stk:1: capacitors('C1', name='c1', contacts='right'): C1 and C2 are mirror \
             images, but C1's top plate, a, is on outn, whose mirror image is outp, and C2's on \
             vss: a capacitor's plates aren't interchangeable, so a pair is drawn as mirror \
             images only where the circuit takes one's top plate for the other's"
                .to_string()
        ))
    );
}

#[test]
fn a_capacitor_that_is_its_own_image_stands_between_nets_that_are_their_own_images() {
    // C3, the middle row's, from outn to outp, which the schematic's pairs
    // exchange: its own image only with its plates swapped.
    let with = |a: &str, b: &str| {
        let mut cell = capped(("outp", "vss"), vec![sym("M1", "M2"), sym("C1", "C2")]);
        if let Some(module::Body::Netlist(netlist)) = cell.body.as_mut() {
            netlist.devices.push(cap("C3", a, b));
            for net in [a, b] {
                if !netlist.nets.iter().any(|n| n == net) {
                    netlist.nets.push(net.to_string());
                }
            }
        }
        cell
    };
    let rows = [
        capacitor_row("C1", "a.stk:1"),
        capacitor_row("C3", "a.stk:2"),
        capacitor_row("C2", "a.stk:3"),
    ];
    let images: &[(u32, u32, bool)] = &[(0, 2, false), (1, 1, false)];
    assert_eq!(
        checked_framed(&with("outn", "outp"), &[(&rows, images)]),
        Err(Failure::Rows(
            "a.stk:2: capacitors('C3', name='c3', contacts='right'): C3 is its own image, but \
             its top plate, a, is on outn, whose mirror image is outp: a capacitor's plates \
             aren't interchangeable, so a capacitor that is its own image stands between nets \
             that are each their own mirror image"
                .to_string()
        ))
    );
    // Between two nets that are their own images, it is.
    assert_eq!(
        checked_framed(&with("tail", "vss"), &[(&rows, images)]),
        Ok(())
    );
}

#[test]
fn a_mirrored_pairs_plates_are_held_by_the_mirrored_pairs_nets() {
    // No symmetry of the circuit: M2's gate is vss. C1 and C2 declared
    // mirrored, C2 turned plate for plate: its top plate on vss, its bottom
    // plate on y. The map with the mirrored pairs takes vss as its own
    // image, which, seen from C2's side, isn't C1's top plate's net.
    let cell = module(
        &["inp", "x", "y", "vss"],
        vec![
            mos("M1", ["x", "inp", "vss", "vss"]),
            mos("M2", ["y", "vss", "vss", "vss"]),
            cap("C1", "x", "vss"),
            cap("C2", "vss", "y"),
        ],
        vec![stated(
            circuit_rust_proto::ledare::MirroredPair {
                a: "C1".to_string(),
                b: "C2".to_string(),
                ..Default::default()
            }
            .into(),
        )],
    );
    let rows = [
        capacitor_row("C1", "a.stk:1"),
        capacitor_row("C2", "a.stk:2"),
    ];
    let Err(Failure::Rows(words)) = checked_framed(&cell, &[(&rows, &[(0, 1, false)])]) else {
        panic!("a mirrored pair turned plate for plate passes");
    };
    assert!(
        words.starts_with(
            "a.stk:1: capacitors('C1', name='c1', contacts='right'): C1 and C2 are mirror \
             images, but C2's top plate, a, is on vss, whose mirror image is vss, and C1's on \
             x"
        ),
        "{words}"
    );
}

/// The pair's circuit with C2's plates `c2` and equal resistors R1 from
/// outn to outp and R2 from vss to q, declared mirrored, and C3 from outn
/// to outp where `middle`, with `intents` besides.
fn with_mirrored_resistors(c2: (&str, &str), middle: bool, intents: Vec<Intent>) -> Module {
    let mirrored = stated(
        circuit_rust_proto::ledare::MirroredPair {
            a: "R1".to_string(),
            b: "R2".to_string(),
            ..Default::default()
        }
        .into(),
    );
    let mut devices = vec![
        mos("M1", ["outn", "inp", "tail", "vss"]),
        mos("M2", ["outp", "inn", "tail", "vss"]),
        mos("M0", ["tail", "vb", "vss", "vss"]),
        cap("C1", "outn", "vss"),
        cap("C2", c2.0, c2.1),
        res("R1", "outn", "outp"),
        res("R2", "vss", "q"),
    ];
    if middle {
        devices.push(cap("C3", "outn", "outp"));
    }
    module(
        &["inp", "inn", "outp", "outn", "vb", "q", "vss"],
        devices,
        intents.into_iter().chain([mirrored]).collect(),
    )
}

#[test]
fn a_mirrored_pair_beside_hides_no_swapped_plates_of_a_symmetric_pair() {
    // The review's probe: the mirrored resistors leave the map with the
    // mirrored pairs without outn's and outp's images, where the symmetric
    // pairs' map still exchanges them; a pair declared symmetric is held
    // to that one, every net's image.
    let rows = [
        capacitor_row("C1", "a.stk:1"),
        capacitor_row("C2", "a.stk:2"),
    ];
    let swapped = with_mirrored_resistors(
        ("vss", "outp"),
        false,
        vec![sym("M1", "M2"), sym("C1", "C2")],
    );
    let Err(Failure::Rows(words)) = checked_framed(&swapped, &[(&rows, &[(0, 1, false)])]) else {
        panic!("a swapped pair beside mirrored resistors passes");
    };
    assert!(
        words.starts_with(
            "a.stk:1: capacitors('C1', name='c1', contacts='right'): C1 and C2 are mirror \
             images, but C1's top plate, a, is on outn, whose mirror image is outp, and C2's \
             on vss"
        ),
        "{words}"
    );
    // Its plates the right way round, it passes beside them.
    let right = with_mirrored_resistors(
        ("outp", "vss"),
        false,
        vec![sym("M1", "M2"), sym("C1", "C2")],
    );
    assert_eq!(checked_framed(&right, &[(&rows, &[(0, 1, false)])]), Ok(()));
}

#[test]
fn a_mirrored_pair_beside_hides_no_swapped_plates_of_a_capacitor_on_the_axis() {
    // C3, from outn to outp, its own image beside the mirrored resistors.
    let cell = with_mirrored_resistors(
        ("outp", "vss"),
        true,
        vec![sym("M1", "M2"), sym("C1", "C2")],
    );
    let rows = [
        capacitor_row("C1", "a.stk:1"),
        capacitor_row("C3", "a.stk:2"),
        capacitor_row("C2", "a.stk:3"),
    ];
    let Err(Failure::Rows(words)) =
        checked_framed(&cell, &[(&rows, &[(0, 2, false), (1, 1, false)])])
    else {
        panic!("a capacitor on the axis with swapped plates passes beside mirrored resistors");
    };
    assert!(
        words.starts_with(
            "a.stk:2: capacitors('C3', name='c3', contacts='right'): C3 is its own image, but \
             its top plate, a, is on outn, whose mirror image is outp"
        ),
        "{words}"
    );
}

/// A row of the evidence's table: which evidence, the map's image of the
/// plate's net, whether both capacitors stand on it, the image capacitor's
/// same plate's net, and what the evidence says.
type EvidenceCase<'a> = (Held, Option<&'a str>, bool, &'a str, Option<bool>);

/// A row of the plates' table: what it is, whether its family is the
/// symmetric one, C2's plates, C3's where it stands on the axis, and
/// whether it is refused.
type PlatesCase<'a> = (
    &'a str,
    bool,
    (&'a str, &'a str),
    Option<(&'a str, &'a str)>,
    bool,
);

#[test]
fn the_plates_evidence_is_the_map_then_a_shared_net() {
    // Every combination of evidence for one plate: (which evidence, the
    // map's image of the plate's net, whether both capacitors stand on it,
    // the image capacitor's same plate's net) and what it says.
    let map = |pairs: &[(&str, &str)]| -> Map {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    };
    let cases: [EvidenceCase<'_>; 10] = [
        // The symmetric map: every net has an image, which must match.
        (Held::Symmetric, Some("p"), false, "p", Some(true)),
        (Held::Symmetric, Some("p"), false, "q", Some(false)),
        (Held::Symmetric, None, false, "p", Some(false)),
        (Held::Symmetric, None, true, "n", Some(false)),
        // The map with the mirrored pairs: its image first, ...
        (Held::Mirrored, Some("p"), false, "p", Some(true)),
        (Held::Mirrored, Some("p"), false, "q", Some(false)),
        (Held::Mirrored, Some("p"), true, "p", Some(true)),
        // ... then a net that both stand on, its own image, ...
        (Held::Mirrored, None, true, "n", Some(true)),
        (Held::Mirrored, None, true, "q", Some(false)),
        // ... else nothing known.
        (Held::Mirrored, None, false, "q", None),
    ];
    for (held, image, shared, other, expected) in cases {
        let images = match image {
            Some(image) => map(&[("n", image)]),
            None => Map::new(),
        };
        let both: BTreeSet<&str> = if shared {
            BTreeSet::from(["n"])
        } else {
            BTreeSet::new()
        };
        assert_eq!(
            plate_evidence(held, &images, &both, "n", other),
            expected,
            "{held:?}, image {image:?}, shared {shared}, other {other}"
        );
    }
}

/// The circuits of the plates' table: a family of two NMOS and two MIM
/// capacitors on their drains, `C2`'s plates as given, with `C3` on the
/// axis from `middle` where given, its pairs `symmetric` (M1 and M2, and C1
/// and C2) or else C1 and C2 `Mirrored` in a diode-connected current
/// mirror, which is no symmetry; and `perturbed`, an unrelated `Mirrored`
/// pair of equal resistors that leaves nets without images in the map
/// with the mirrored pairs: across outn and outp in the symmetric family,
/// R1 from vss to q and R2 from r to q in the mirror.
fn plates_family(
    symmetric: bool,
    c2: (&str, &str),
    middle: Option<(&str, &str)>,
    perturbed: bool,
) -> Module {
    let mirrored = |a: &str, b: &str| {
        stated(
            circuit_rust_proto::ledare::MirroredPair {
                a: a.to_string(),
                b: b.to_string(),
                ..Default::default()
            }
            .into(),
        )
    };
    let (mut devices, mut intents, ports): (Vec<Device>, Vec<Intent>, &[&str]) = if symmetric {
        (
            vec![
                mos("M1", ["outn", "inp", "tail", "vss"]),
                mos("M2", ["outp", "inn", "tail", "vss"]),
                mos("M0", ["tail", "vb", "vss", "vss"]),
                cap("C1", "outn", "vss"),
                cap("C2", c2.0, c2.1),
            ],
            vec![sym("M1", "M2"), sym("C1", "C2")],
            &["inp", "inn", "outp", "outn", "vb", "q", "r", "vss"],
        )
    } else {
        (
            vec![
                mos("M1", ["x", "x", "vss", "vss"]),
                mos("M2", ["y", "x", "vss", "vss"]),
                cap("C1", "x", "vss"),
                cap("C2", c2.0, c2.1),
            ],
            vec![mirrored("C1", "C2")],
            &["x", "y", "q", "r", "vss"],
        )
    };
    if let Some((a, b)) = middle {
        devices.push(cap("C3", a, b));
    }
    if perturbed {
        if symmetric {
            devices.push(res("R1", "outn", "outp"));
            devices.push(res("R2", "vss", "q"));
        } else {
            devices.push(res("R1", "vss", "q"));
            devices.push(res("R2", "r", "q"));
        }
        intents.push(mirrored("R1", "R2"));
    }
    module(ports, devices, intents)
}

#[test]
fn the_plates_are_held_by_their_evidence_with_or_without_a_mirrored_pair_beside() {
    let pair = [
        capacitor_row("C1", "a.stk:1"),
        capacitor_row("C2", "a.stk:2"),
    ];
    let axis = [
        capacitor_row("C1", "a.stk:1"),
        capacitor_row("C3", "a.stk:2"),
        capacitor_row("C2", "a.stk:3"),
    ];
    let pair_images: &[(u32, u32, bool)] = &[(0, 1, false)];
    let axis_images: &[(u32, u32, bool)] = &[(0, 2, false), (1, 1, false)];
    // (what, symmetric family, C2's plates, C3's where it stands on the
    // axis, refused)
    let cases: [PlatesCase<'_>; 9] = [
        (
            "symmetric pair, the right way",
            true,
            ("outp", "vss"),
            None,
            false,
        ),
        ("symmetric pair, swapped", true, ("vss", "outp"), None, true),
        (
            "own image on two nets the pairs exchange",
            true,
            ("outp", "vss"),
            Some(("outn", "outp")),
            true,
        ),
        (
            "own image on two nets that are their own",
            true,
            ("outp", "vss"),
            Some(("tail", "vss")),
            false,
        ),
        (
            "mirrored pair, the map's images agree",
            false,
            ("y", "vss"),
            None,
            false,
        ),
        (
            "mirrored pair, the map's images disagree",
            false,
            ("vss", "y"),
            None,
            true,
        ),
        (
            "mirrored pair, nothing shared on one plate",
            false,
            ("y", "q"),
            None,
            false,
        ),
        // The mirror's transistors, their own images, leave x and y
        // without images in the map with the mirrored pairs: no evidence.
        (
            "own image in the mirror, on x and y, unknown",
            false,
            ("y", "vss"),
            Some(("x", "y")),
            false,
        ),
        (
            "own image in the mirror, on vss",
            false,
            ("y", "vss"),
            Some(("vss", "vss")),
            false,
        ),
    ];
    let units_pair = [units_row("caps", "C1 | C2", "a.stk:1")];
    let units_axis = [
        units_row("caps", "C1 | C2", "a.stk:1"),
        units_row("mid", "C3 | C3", "a.stk:2"),
    ];
    for (what, symmetric, c2, middle, refused) in cases {
        for perturbed in [false, true] {
            let cell = plates_family(symmetric, c2, middle, perturbed);
            let framed: &[Framed<'_>] = if middle.is_some() {
                &[(&axis, axis_images)]
            } else {
                &[(&pair, pair_images)]
            };
            let by_units: &[Native] = if middle.is_some() {
                &units_axis
            } else {
                &units_pair
            };
            for (how, found) in [
                ("statement", checked_framed(&cell, framed)),
                ("units axis", checked(&cell, by_units)),
            ] {
                match (&found, refused) {
                    (Err(Failure::Rows(words)), true) => assert!(
                        words.contains("plates aren't interchangeable"),
                        "{what}, {how}, perturbed {perturbed}: {words}"
                    ),
                    (Ok(()), false) => {}
                    _ => panic!("{what}, {how}, perturbed {perturbed}: {found:?}"),
                }
            }
        }
    }
    // The review's mirror: with the resistors beside, the map with the
    // mirrored pairs keeps q alone, and vss, which both capacitors stand
    // on, is on C1's bottom plate and C2's top plate.
    let cell = plates_family(false, ("vss", "y"), None, true);
    assert_eq!(
        checked_framed(&cell, &[(&pair, pair_images)]),
        Err(Failure::Rows(
            "a.stk:1: capacitors('C1', name='c1', contacts='right'): C1 and C2 are mirror \
             images, but C2's top plate, a, is on vss, which both stand on, so that it is its own \
             image, and C1's on x: a capacitor's plates aren't interchangeable, so a pair is \
             drawn as mirror images only where the circuit takes one's top plate for the \
             other's"
                .to_string()
        ))
    );
    assert_eq!(
        checked(&cell, &units_pair),
        Err(Failure::Rows(
            "a.stk:1: capacitor_units('C1 | C2', name='caps', legs='down'): C1 and C2 are mirror \
             images, but C2's top plate, a, is on vss, which both stand on, so that it is its own \
             image, and C1's on x: a capacitor's plates aren't interchangeable, so a pair is \
             drawn as mirror images only where the circuit takes one's top plate for the \
             other's"
                .to_string()
        ))
    );
}

#[test]
fn a_capacitor_on_the_axis_is_held_to_the_mirrored_pairs_images_too() {
    // No symmetric pair, so the symmetric pairs' map makes every net its
    // own image, which a capacitor from p to q on the axis passes. The
    // mirrored resistors exchange p and q, so under the map with the
    // mirrored pairs its top plate's net's image is its bottom plate's net:
    // its own image has its plates swapped, which the second of a
    // self-image's two checks refuses. R3, on m alone, keeps the resistors'
    // pair from being a symmetry of the circuit, which validation would
    // have declared symmetric and the check would skip.
    let circuit = |plates: (&str, &str)| {
        module(
            &["p", "q", "m", "n", "vss"],
            vec![
                res("R1", "p", "m"),
                res("R2", "q", "n"),
                res("R3", "m", "vss"),
                cap("C3", plates.0, plates.1),
            ],
            vec![stated(
                circuit_rust_proto::ledare::MirroredPair {
                    a: "R1".to_string(),
                    b: "R2".to_string(),
                    ..Default::default()
                }
                .into(),
            )],
        )
    };
    let rows = [capacitor_row("C3", "a.stk:1")];
    let images: &[(u32, u32, bool)] = &[(0, 0, false)];
    let units_mid = [units_row("mid", "C3 | C3", "a.stk:1")];
    for (how, found) in [
        (
            "statement",
            checked_framed(&circuit(("p", "q")), &[(&rows, images)]),
        ),
        ("units axis", checked(&circuit(("p", "q")), &units_mid)),
    ] {
        let Err(Failure::Rows(words)) = found else {
            panic!(
                "{how}: a capacitor on the axis, across two nets that the mirrored pairs exchange, passes"
            );
        };
        assert!(
            words.contains("plates aren't interchangeable"),
            "{how}: {words}"
        );
    }
    // On a net that the mirrored pairs leave its own image, it passes.
    assert_eq!(
        checked_framed(&circuit(("vss", "vss")), &[(&rows, images)]),
        Ok(())
    );
    assert_eq!(checked(&circuit(("vss", "vss")), &units_mid), Ok(()));
}

#[test]
fn the_advice_to_declare_a_pictured_pair_of_capacitors_promises_no_more_than_it_checks() {
    // Nothing declared: the advice names the pair to declare, and says
    // what it leaves to the check once they are declared, whether pictured
    // by a frame's row images or by a mirrored row of capacitor units.
    let cell = capped(("vss", "outp"), vec![sym("M1", "M2")]);
    let rows = [
        capacitor_row("C1", "a.stk:1"),
        capacitor_row("C2", "a.stk:2"),
    ];
    let by_units = [
        row("pair", "M1", Some("M2"), "a.py:1"),
        units_row("caps", "C1 | C2", "a.py:2"),
    ];
    for (how, found) in [
        (
            "statement",
            checked_framed(&cell, &[(&rows, &[(0, 1, false)])]),
        ),
        ("units axis", checked(&cell, &by_units)),
    ] {
        let Err(Failure::Rows(words)) = found else {
            panic!("{how}: an undeclared pictured pair passes");
        };
        assert!(
            words.contains("the rows mirror (C1, C2), which is a symmetry of the circuit"),
            "{how}: {words}"
        );
        assert!(
            words.ends_with(
                "(C1, C2) are capacitors that a row's axis or its frame's images picture: the \
                 advice to declare them doesn't check that each one's top plate would then be the \
                 other's image, nor that the declarations would validate, which the rows' check \
                 and the schematic's validation do once they are declared"
            ),
            "{how}: {words}"
        );
    }
}

#[test]
fn rows_of_capacitor_units_picture_their_places_images() {
    let mut cell = capped(("outp", "vss"), vec![sym("C1", "C2")]);
    if let Some(module::Body::Netlist(netlist)) = cell.body.as_mut() {
        netlist.devices.push(cap("CD", "vss", "vss"));
    }
    // Under mirror_y each place over the same place; under a half_turn
    // over the mirrored place; rows of as many places, centred alike, and
    // a dummy its own image.
    let upper = units_row("upper", "C1 CD C1", "a.py:1");
    let lower = units_row("lower", "C2 CD C2", "a.py:2");
    assert_eq!(
        checked_framed(
            &cell,
            &[(&[upper.clone(), lower.clone()], &[(0, 1, false)])]
        ),
        Ok(())
    );
    assert_eq!(
        checked_framed(&cell, &[(&[upper.clone(), lower.clone()], &[(0, 1, true)])]),
        Ok(())
    );
    let lower = units_row("lower", "C2 C2 CD", "a.py:2");
    assert_eq!(
        checked_framed(
            &cell,
            &[(&[upper.clone(), lower.clone()], &[(0, 1, false)])]
        ),
        Err(Failure::Rows(
            "a.py:1: capacitor_units('C1 CD C1', name='upper', legs='down'): C1 is mirrored to \
             C2 here and to CD here too: every unit of a capacitor has units of one capacitor \
             as its images, in every row that draws it; a.py:2: capacitor_units('C2 C2 CD', \
             name='lower', legs='down'): C2 is mirrored to C1 here and to CD here too: every \
             unit of a capacitor has units of one capacitor as its images, in every row that \
             draws it; a.py:1: capacitor_units('C1 CD C1', name='upper', legs='down'): CD is \
             mirrored to C2 here and to C1 in capacitor_units('C2 C2 CD', name='lower', \
             legs='down'): every unit of a capacitor has units of one capacitor as its images, \
             in every row that draws it"
                .to_string()
        ))
    );
    // A unit over an empty place, and a capacitor's units in a row that no
    // statement pairs.
    let gap = units_row("lower", "C2 - C2", "a.py:2");
    let Err(Failure::Rows(words)) =
        checked_framed(&cell, &[(&[upper.clone(), gap], &[(0, 1, false)])])
    else {
        panic!("a unit over an empty place passes");
    };
    assert!(
        words.contains("CD is mirrored to an empty place"),
        "{words}"
    );
    let third = units_row("third", "C1 CD C1", "a.py:3");
    let lower = units_row("lower", "C2 CD C2", "a.py:2");
    let Err(Failure::Rows(words)) =
        checked_framed(&cell, &[(&[upper, lower, third], &[(0, 1, false)])])
    else {
        panic!("a capacitor's units in an unpaired row pass");
    };
    assert!(
        words.contains(
            "C1 is mirrored to C2 here and to nothing, as that row has no axis and no symmetry \
             statement makes it another's image in capacitor_units('C1 CD C1', name='third'"
        ),
        "{words}"
    );
}

#[test]
fn a_mirrored_row_of_units_pictures_its_pairs_and_switches_transistors_on() {
    let mut cell = capped(("outp", "vss"), vec![sym("M1", "M2"), sym("C1", "C2")]);
    if let Some(module::Body::Netlist(netlist)) = cell.body.as_mut() {
        netlist.devices.push(cap("CD", "vss", "vss"));
        netlist.devices.push(cap("C3", "outn", "vss"));
    }
    // Single row with an axis, with dummies and a gap, and common centroid
    // across two axis rows.
    let single = units_row("caps", "CD C1 - | - C2 CD", "a.py:1");
    let mos = row("pair", "M1", Some("M2"), "a.py:2");
    assert_eq!(checked(&cell, &[mos.clone(), single]), Ok(()));
    let upper = units_row("upper", "C1 C2 | C1 C2", "a.py:1");
    let lower = units_row("lower", "C2 C1 | C2 C1", "a.py:2");
    assert_eq!(
        checked(&cell, &[mos.clone(), upper.clone(), lower.clone()]),
        Ok(())
    );
    // An axis row combined with a frame image statement that agrees passes;
    // one that disagrees (half_turn makes C1 its own image, while `|` pairs
    // C1 with C2) is refused naming both.
    assert_eq!(
        checked_framed(
            &cell,
            &[(
                &[mos.clone(), upper.clone(), lower.clone()],
                &[(1, 2, false)]
            )]
        ),
        Ok(())
    );
    let Err(Failure::Rows(words)) = checked_framed(
        &cell,
        &[(
            &[mos.clone(), upper.clone(), lower.clone()],
            &[(1, 2, true)],
        )],
    ) else {
        panic!("disagreeing axis and half_turn passed");
    };
    assert!(
        words.contains("C1 is mirrored to C1 here and to C2"),
        "{words}"
    );
    // A capacitor whose units mirror onto two capacitors is refused naming both.
    let split = units_row("caps", "C1 C1 | C2 C3", "a.py:1");
    let Err(Failure::Rows(words)) = checked(&cell, &[mos.clone(), split]) else {
        panic!("units mirroring onto two capacitors passed");
    };
    assert!(
        words.contains("C1 is mirrored to C2 here and to C3 here too"),
        "{words}"
    );
    // A row of units with `|` switches the transistor rows' check on,
    // unlike a statement's pair without `|`.
    let unmirrored_mos = row("pair", "M1 M2", None, "a.py:2");
    let Err(Failure::Rows(words)) = checked(
        &cell,
        &[
            unmirrored_mos.clone(),
            units_row("caps", "C1 | C2", "a.py:1"),
        ],
    ) else {
        panic!("unmirrored transistors with an axis unit row passed");
    };
    assert!(words.contains("M1 is in no row with an axis"), "{words}");
    // Contrast: two rows of units without `|` paired by a statement do NOT
    // switch the transistor rows' check on.
    assert_eq!(
        checked_framed(
            &cell,
            &[(
                &[
                    unmirrored_mos,
                    units_row("u", "C1", "a.py:1"),
                    units_row("l", "C2", "a.py:3"),
                ],
                &[(1, 2, false)],
            )]
        ),
        Ok(())
    );
    // A self-imaged capacitor whose plates swap under the circuit's
    // symmetry is refused.
    let mut swapped = capped(("outp", "vss"), vec![sym("M1", "M2"), sym("C1", "C2")]);
    if let Some(module::Body::Netlist(netlist)) = swapped.body.as_mut() {
        netlist.devices.push(cap("CS", "outp", "outn"));
    }
    let Err(Failure::Rows(words)) = checked(
        &swapped,
        &[
            mos,
            units_row("pair_caps", "C1 | C2", "a.py:1"),
            units_row("self_cap", "CS | CS", "a.py:3"),
        ],
    ) else {
        panic!("self-imaged capacitor with swapped plates passed");
    };
    assert!(
        words.contains(
            "CS is its own image, but its top plate, a, is on outp, whose mirror image is outn"
        ),
        "{words}"
    );
}

#[test]
fn resistors_turned_against_the_symmetry_are_refused_after_their_rows_source() {
    let cell = pair(vec![sym("M1", "M2"), sym("R1", "R2")]);
    let rows = [
        row("pair", "M1", Some("M2"), "a.py:1"),
        resistors("R1", "R2", &["R2"], Some("a.py:4")),
    ];
    assert_eq!(
        checked(&cell, &rows),
        Err(Failure::Rows(
            "a.py:4: resistors('R1 | R2', name='loads', tap='down', flipped=('R2',)): R1 and R2 \
             are mirror images, but R1's top is on vdd and R2's on outp, which isn't vdd's mirror \
             image, vdd: turn R2 over (leave it out of flipped), or R1"
                .to_string()
        ))
    );
}

/// A mirrored row of resistors `R1 | R2`, each turned a quarter by
/// `turned`.
fn across(turned: &[(&str, i64)]) -> Native {
    let Native::Resistors(row) = resistors("R1", "R2", &[], Some("a.py:4")) else {
        unreachable!()
    };
    Native::Resistors(Resistors {
        turned: turned.iter().map(|(n, a)| (n.to_string(), *a)).collect(),
        ..row
    })
}

#[test]
fn resistors_laid_across_face_their_images_left_end_to_right_end() {
    let cell = pair(vec![sym("M1", "M2"), sym("R1", "R2")]);
    // Turned the other way round, each's a, on vdd, at the row's outer
    // ends: mirror images.
    let rows = [
        row("pair", "M1", Some("M2"), "a.py:1"),
        across(&[("R1", 90), ("R2", 270)]),
    ];
    assert!(checked(&cell, &rows).is_ok());
    // Turned alike, R1's left end faces R2's right end, on outp.
    let rows = [
        row("pair", "M1", Some("M2"), "a.py:1"),
        across(&[("R1", 90), ("R2", 90)]),
    ];
    assert_eq!(
        checked(&cell, &rows),
        Err(Failure::Rows(
            "a.py:4: resistors('R1 | R2', name='loads', tap='down', turned={'R1': 90, 'R2': 90}): \
             R1 and R2 are mirror images, but R1's left end is on vdd and R2's on outp, which \
             isn't vdd's mirror image, vdd: turn R2 the other way (270 in turned), or R1"
                .to_string()
        ))
    );
}

#[test]
fn the_circuits_pairs_that_are_no_pairs_fail_as_the_symmetry_does() {
    let cell = pair(vec![sym("M1", "M1")]);
    let rows = [row("pair", "M1", Some("M2"), "a.py:1")];
    assert_eq!(
        checked(&cell, &rows),
        Err(Failure::Circuit(symmetry::Failure::Symmetry(
            "cell: M1 is paired with itself".to_string()
        )))
    );
}

#[test]
fn halves_of_different_lengths_are_a_rows_error() {
    let cell = pair(vec![]);
    let rows = [row("pair", "M1 M0", Some("M2"), "a.py:1")];
    let Err(Failure::Rows(words)) = checked(&cell, &rows) else {
        panic!("halves of different lengths pass");
    };
    assert!(words.starts_with("a.py:1: "), "{words}");
}

#[test]
fn the_modules_below_are_each_named_once_sorted() {
    // top places a and b; a places c, and b places a and c again; d is
    // placed nowhere, and e, which b names, is no module of the package.
    let placing = |name: &str, children: &[&str]| -> Module {
        let mut found = module(&[], Vec::new(), Vec::new());
        found.name = name.to_string();
        if let Some(module::Body::Netlist(netlist)) = found.body.as_mut() {
            netlist.instances = children
                .iter()
                .enumerate()
                .map(|(k, child)| circuit_rust_proto::ledare::Instance {
                    name: format!("X{k}"),
                    module: child.to_string(),
                    ..Default::default()
                })
                .collect();
        }
        found
    };
    let top = placing("top", &["b", "a"]);
    let package = Package {
        modules: vec![
            placing("a", &["c"]),
            placing("b", &["a", "c", "e"]),
            placing("c", &[]),
            placing("d", &[]),
            top.clone(),
        ],
        ..Default::default()
    };
    let found: Vec<String> = modules(&package, &top)
        .into_iter()
        .map(|m| m.name)
        .collect();
    assert_eq!(found, ["a", "b", "c"]);
    // A leaf places none.
    assert!(modules(&package, &placing("c", &[])).is_empty());
}

/// A layout, "cell", of ports topp, topn and vss, that places two
/// instances of a block "half", XP and XN, their tops on topp and topn,
/// with `intents`; and half's module, of ports top and vss.
fn halves(intents: Vec<Intent>) -> Package {
    let instance = |name: &str, top: &str| circuit_rust_proto::ledare::Instance {
        name: name.to_string(),
        module: "half".to_string(),
        connections: [("top", top), ("vss", "vss")]
            .into_iter()
            .map(|(port, net)| circuit_rust_proto::ledare::Connection {
                port: port.to_string(),
                net: net.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let mut cell = module(&["topp", "topn", "vss"], Vec::new(), intents);
    if let Some(module::Body::Netlist(netlist)) = cell.body.as_mut() {
        netlist.instances = vec![instance("XN", "topn"), instance("XP", "topp")];
    }
    let mut half = module(&["top", "vss"], Vec::new(), Vec::new());
    half.name = "half".to_string();
    Package {
        modules: vec![cell, half],
        ..Default::default()
    }
}

/// A row of cells of `left`, `right` its right half where it has an axis,
/// XP mirrored, written at a diagram's line 3.
fn instances(left: &str, right: Option<&str>) -> Native {
    Native::Instances(rows::declarations::Instances {
        left: names(left),
        right: right.map(names),
        name: Value::from("arrays"),
        mirrored: vec!["XP".to_string()],
        turned: Vec::new(),
        source: Some("dac.stk:3".to_string()),
    })
}

#[test]
fn paired_instances_stand_in_a_mirrored_row_each_the_other_s_image() {
    let package = halves(vec![sym("XP", "XN")]);
    let rows = [instances("XP", Some("XN"))];
    assert_eq!(
        check_pairs(&package, &package.modules[0], &declarations(&rows)),
        Ok(())
    );
    // In a row without an axis, refused, whatever the other rows.
    let rows = [instances("XP XN", None)];
    let Err(Failure::Rows(words)) =
        check_pairs(&package, &package.modules[0], &declarations(&rows))
    else {
        panic!("paired instances in a row without an axis pass");
    };
    assert_eq!(
        words,
        "dac.stk:3: instances('XP XN', name='arrays', mirrored=('XP',)): the schematic pairs \
         XN with XP, but XN is in no row with an axis; dac.stk:3: instances('XP XN', \
         name='arrays', mirrored=('XP',)): the schematic pairs XP with XN, but XP is in no row \
         with an axis"
    );
}

/// The subcell `core` of [`pair`], which owns M1 and M2, the pair, with an
/// axis where `axis`, its cells left out, as the check reads none.
fn core(axis: bool) -> message::Subcell {
    message::Subcell {
        part: MessageField::some(Part {
            name: "core".to_string(),
            devices: vec!["M1".to_string(), "M2".to_string()],
            ports: names("inn inp outn outp tail vss"),
            axis,
            left_to_right_devices: if axis {
                vec!["M1".to_string(), "M2".to_string()]
            } else {
                Vec::new()
            },
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn a_subcell_mirrors_the_pairs_that_it_owns_where_it_has_an_axis() {
    // The pair's M1 and M2 drawn by the subcell core, alone in a row of
    // cells: with an axis, which its own rows mirror them about, the check
    // takes them as mirrored, and the rest of the circuit, M0 drawn by the
    // layout's own row below, as itself; without one, refused, as a row of
    // them without an axis is, however its own rows' check went, which
    // checks no row of transistors without an axis.
    let module = pair(vec![sym("M1", "M2")]);
    let package = package(&module);
    let subcell = Native::Instances(rows::declarations::Instances {
        left: names("core"),
        right: None,
        name: Value::from("pair"),
        mirrored: Vec::new(),
        turned: Vec::new(),
        source: Some("cut.stk:3".to_string()),
    });
    let rows = [subcell, row("tail", "M0", None, "cut.stk:4")];
    let declared = declarations(&rows);
    assert_eq!(
        check_pairs_among(&package, &module, &declared, &[core(true)]),
        Ok(())
    );
    let Err(Failure::Rows(words)) = check_pairs_among(&package, &module, &declared, &[core(false)])
    else {
        panic!("a subcell without an axis that owns a pair passes");
    };
    assert_eq!(
        words,
        "cut.stk:3: instances('core', name='pair'): the schematic pairs M1 with M2, but M1 is in \
         the subcell core, which has no axis; cut.stk:3: instances('core', name='pair'): the \
         schematic pairs M2 with M1, but M2 is in the subcell core, which has no axis"
    );
    // Beside another cell, whose row's centring would move its axis off
    // the row's, refused, its axis whatever.
    let mixed = Native::Instances(rows::declarations::Instances {
        left: names("core X4"),
        right: None,
        name: Value::from("pair"),
        mirrored: Vec::new(),
        turned: Vec::new(),
        source: Some("cut.stk:3".to_string()),
    });
    let Err(Failure::Rows(words)) =
        check_pairs_among(&package, &module, &declarations(&[mixed]), &[core(true)])
    else {
        panic!("a subcell among other cells passes");
    };
    assert_eq!(
        words,
        format!(
            "cut.stk:3: instances('core X4', name='pair'): the subcell core {}",
            rows::instances::ALONE
        )
    );
}

#[test]
fn a_subcell_with_a_mirrored_row_of_capacitor_units_credits_its_pairs_to_its_parent() {
    // A subcell that draws a capacitor pair in a mirrored row of capacitor
    // units (`C1 | C2`) carries the vertical axis at x = 0 (`Part.axis`),
    // just as a subcell with a mirrored row of resistors does, so its
    // parent's pairs check credits (C1, C2) as mirrored; without an axis
    // (`axis: false`), the parent refuses the pair.
    let module = capped(("outp", "vss"), vec![sym("M1", "M2"), sym("C1", "C2")]);
    let package = package(&module);
    let subcell_part = |axis: bool| message::Subcell {
        part: MessageField::some(Part {
            name: "caps".to_string(),
            devices: vec!["C1".to_string(), "C2".to_string()],
            ports: names("outn outp vss"),
            axis,
            left_to_right_devices: if axis {
                vec!["C1".to_string(), "C2".to_string()]
            } else {
                Vec::new()
            },
            ..Default::default()
        }),
        ..Default::default()
    };
    let subcell = Native::Instances(rows::declarations::Instances {
        left: names("caps"),
        right: None,
        name: Value::from("cap_pair"),
        mirrored: Vec::new(),
        turned: Vec::new(),
        source: Some("cut.stk.star:3".to_string()),
    });
    let rows = [subcell, row("pair", "M1", Some("M2"), "cut.stk.star:4")];
    let declared = declarations(&rows);
    assert_eq!(
        check_pairs_among(&package, &module, &declared, &[subcell_part(true)]),
        Ok(())
    );
    let Err(Failure::Rows(words)) =
        check_pairs_among(&package, &module, &declared, &[subcell_part(false)])
    else {
        panic!("a subcell without an axis that owns a capacitor pair passes");
    };
    assert_eq!(
        words,
        "cut.stk.star:3: instances('caps', name='cap_pair'): the schematic pairs C1 with C2, but \
         C1 is in the subcell caps, which has no axis; cut.stk.star:3: instances('caps', \
         name='cap_pair'): the schematic pairs C2 with C1, but C2 is in the subcell caps, which \
         has no axis"
    );
}

/// The subcell `tile`, which draws two of C1's units and two of C2's, a
/// pair drawn in part, about its axis, picturing the pair where `pictured`.
fn tile(pictured: bool) -> message::Subcell {
    let units = |device: &str| message_part::Units {
        device: device.to_string(),
        count: 2,
        ..Default::default()
    };
    message::Subcell {
        part: MessageField::some(Part {
            name: "tile".to_string(),
            devices: vec!["C1".to_string(), "C2".to_string()],
            ports: names("outn outp vss"),
            axis: true,
            units: vec![units("C1"), units("C2")],
            pictured: if pictured {
                vec!["C1".to_string(), "C2".to_string()]
            } else {
                Vec::new()
            },
            left_to_right_devices: if pictured {
                vec!["C1".to_string(), "C2".to_string()]
            } else {
                Vec::new()
            },
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A row of cells of the subcell `tile` alone, written at line 3.
fn tile_row() -> Native {
    Native::Instances(rows::declarations::Instances {
        left: names("tile"),
        right: None,
        name: Value::from("tiles"),
        mirrored: Vec::new(),
        turned: Vec::new(),
        source: Some("cut.stk.star:3".to_string()),
    })
}

#[test]
fn a_subcell_that_draws_units_of_a_pair_is_credited_with_what_its_part_pictures() {
    let module = capped(("outp", "vss"), vec![sym("C1", "C2")]);
    let package = package(&module);
    let checked = |frames: &[Framed<'_>], pictured: bool| {
        check_pairs_among(&package, &module, &framed(frames), &[tile(pictured)])
    };
    // A tile whose part pictures the pair, alone or beside a mirrored row
    // of the pair's units about the same axis.
    assert_eq!(checked(&[(&[tile_row()], &[])], true), Ok(()));
    let mirrored = [tile_row(), units_row("own", "C1 | C2", "cut.stk.star:4")];
    assert_eq!(checked(&[(&mirrored, &[])], true), Ok(()));
    // One whose part doesn't: owning both members no longer answers.
    let Err(Failure::Rows(words)) = checked(&[(&[tile_row()], &[])], false) else {
        panic!("a tile that doesn't picture its pair passes");
    };
    assert_eq!(
        words,
        "cut.stk.star:3: instances('tile', name='tiles'): the schematic pairs C1 with C2, and \
         the subcell tile draws units of C1 but doesn't picture the pair about its axis, at its \
         x = 0: a subcell that draws units of a pair's member pictures the pair, each of its own \
         rows that draws units of either a mirrored row of units (`|`), and each subcell that it \
         places that draws units of either picturing it, alone in its row of cells and turned no \
         quarter"
    );
    // A row of the pair's units without an axis beside it, which the
    // tile's credit no longer answers for.
    let unmirrored = [tile_row(), units_row("own", "C1 C2", "cut.stk.star:4")];
    let Err(Failure::Rows(words)) = checked(&[(&unmirrored, &[])], true) else {
        panic!("a row without an axis beside a tile passes");
    };
    assert_eq!(
        words,
        "cut.stk.star:4: capacitor_units('C1 C2', name='own', legs='down'): C1 is in a row \
         without an axis, but the subcell tile pictures the pair C1 and C2 about its axis, at its \
         x = 0, on the row's: where a subcell draws units of a pair's member, every row that \
         draws units of either pictures the pair about that one axis, a mirrored row of units \
         (`|`), their units opposite each other"
    );
    // Rows that `images` pictures top to bottom beside it, each refused,
    // naming the tile.
    let stacked = [
        tile_row(),
        units_row("c1", "C1 C1", "cut.stk.star:4"),
        units_row("c2", "C2 C2", "cut.stk.star:5"),
    ];
    let Err(Failure::Rows(words)) = checked(&[(&stacked, &[(1, 2, false)])], true) else {
        panic!("rows pictured top to bottom beside a tile pass");
    };
    assert_eq!(
        words,
        "cut.stk.star:4: capacitor_units('C1 C1', name='c1', legs='down'): `images` pictures C1 \
         top to bottom, about an axis across its frame, but the subcell tile pictures the pair \
         C1 and C2 about its axis, at its x = 0, on the row's: where a subcell draws units of a \
         pair's member, every row that draws units of either pictures the pair about that one \
         axis, a mirrored row of units (`|`), their units opposite each other, and no statement \
         pairs its rows top to bottom; cut.stk.star:5: capacitor_units('C2 C2', name='c2', \
         legs='down'): `images` pictures C2 top to bottom, about an axis across its frame, but \
         the subcell tile pictures the pair C1 and C2 about its axis, at its x = 0, on the row's: \
         where a subcell draws units of a pair's member, every row that draws units of either \
         pictures the pair about that one axis, a mirrored row of units (`|`), their units \
         opposite each other, and no statement pairs its rows top to bottom"
    );
}

#[test]
fn instances_that_a_row_mirrors_and_the_schematic_doesn_t_pair_are_to_be_declared() {
    let package = halves(Vec::new());
    let rows = [instances("XP", Some("XN"))];
    let Err(Failure::Rows(words)) =
        check_pairs(&package, &package.modules[0], &declarations(&rows))
    else {
        panic!("a row that mirrors instances that the schematic doesn't pair passes");
    };
    assert!(
        words.starts_with("the rows mirror (XN, XP), which "),
        "{words}"
    );
}

/// `a` and `b` declared a mirrored pair, as pairs_test.py's
/// `Mirrored((a, b))` declares them.
fn mirrored(a: &str, b: &str) -> Intent {
    stated(
        circuit_rust_proto::ledare::MirroredPair {
            a: a.to_string(),
            b: b.to_string(),
            ..Default::default()
        }
        .into(),
    )
}

/// The pairs' parasitics matched, capacitance and resistance, as
/// pairs_test.py's `ParasiticSymmetry()` asks.
fn parasitics() -> Intent {
    stated(
        circuit_rust_proto::ledare::MirrorParasitics {
            capacitance: true,
            resistance: true,
            ..Default::default()
        }
        .into(),
    )
}

/// pairs_test.py's `_cascoded`: a differential pair M1, M2 on tail M0,
/// with cascodes M3, M4 and resistor loads R1, R2, and no symmetric pairs
/// declared; M1 and M2 a mirrored pair where `mirrored_pair`.
fn cascoded(mirrored_pair: bool) -> Module {
    module(
        &["inp", "inn", "bias", "x", "y", "vdd", "vss"],
        vec![
            mos("M0", ["t", "bias", "vss", "vss"]),
            mos("M1", ["a", "inp", "t", "vss"]),
            mos("M2", ["b", "inn", "t", "vss"]),
            mos("M3", ["x", "bias", "a", "vss"]),
            mos("M4", ["y", "bias", "b", "vss"]),
            res("R1", "vdd", "x"),
            res("R2", "vdd", "y"),
        ],
        if mirrored_pair {
            vec![mirrored("M1", "M2"), parasitics()]
        } else {
            Vec::new()
        },
    )
}

#[test]
fn a_mirrored_pair_that_is_a_symmetry_is_to_be_declared_symmetric() {
    // The old pairs_test.py's `test_a_mirrored_pair_that_is_a_symmetry`: a
    // pair declared mirrored, but which is a symmetry with the cascodes that
    // the rows mirror and the loads drawn elsewhere, must be declared
    // symmetric, so that validation checks it.
    let module = cascoded(true);
    let rows = [
        row("line1", "M3", Some("M4"), "pairs.stk:1"),
        row("line2", "M1", Some("M2"), "pairs.stk:2"),
        row("line3", "M0", Some("M0"), "pairs.stk:3"),
        tap("vss", "pairs.stk:4"),
    ];
    let Err(Failure::Rows(words)) = checked(&module, &rows) else {
        panic!("a mirrored pair that is a symmetry passes");
    };
    assert!(
        words.starts_with(
            "the rows mirror (M1, M2), (M3, M4), which with (R1, R2) is a symmetry of the \
             circuit: declare them as symmetric pairs in the schematic, not as mirrored ones"
        ),
        "{words}"
    );
}

#[test]
fn a_common_centroid_row_is_its_own_mirror_image() {
    // The old pairs_test.py's
    // `test_rows_without_an_axis_are_their_own_mirror_images`: the
    // cascodes' common centroid row isn't mirrored, so they are no pairs,
    // and neither, then, are M1 and M2 a symmetric pair: the rows mirror
    // them only to match them, which a mirrored pair declares.
    let rows = [
        row("line1", "M3 M4 M4 M3", None, "pairs.stk:1"),
        row("line2", "M1", Some("M2"), "pairs.stk:2"),
        row("line3", "M0", Some("M0"), "pairs.stk:3"),
        tap("vss", "pairs.stk:4"),
    ];
    assert_eq!(checked(&cascoded(true), &rows), Ok(()));
    let Err(Failure::Rows(words)) = checked(&cascoded(false), &rows) else {
        panic!("a pair that no symmetry holds and the schematic doesn't mirror passes");
    };
    assert!(
        words
            .starts_with("the rows mirror (M1, M2), which the schematic neither pairs nor mirrors"),
        "{words}"
    );
}

#[test]
fn a_subcell_beside_a_mirrored_tail_checks_its_pair_through_its_part() {
    // The old pairs_test.py's `test_a_subcells_pairs_are_checked_through_its_part`,
    // a populated `Subcell` as Python passed it: `_differential`'s pair M1,
    // M2, declared symmetric, on tail M0, drawn by the subcell core in a row
    // of cells, above M0's own mirrored row and the taps. With an axis, its
    // pair passes; without one, it is refused.
    let module = module(
        &["inp", "inn", "bias", "y", "vss", "x"],
        vec![
            mos("M0", ["t", "bias", "vss", "vss"]),
            mos("M1", ["x", "inp", "t", "vss"]),
            mos("M2", ["y", "inn", "t", "vss"]),
        ],
        vec![sym("M1", "M2"), parasitics()],
    );
    let package = package(&module);
    let core = |axis: bool| message::Subcell {
        part: MessageField::some(Part {
            name: "core".to_string(),
            devices: names("M1 M2"),
            ports: names("inn inp t vss x y"),
            axis,
            left_to_right_devices: if axis { names("M1 M2") } else { Vec::new() },
            ..Default::default()
        }),
        ..Default::default()
    };
    let rows = [
        Native::Instances(rows::declarations::Instances {
            left: names("core"),
            right: None,
            name: Value::from("pair"),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: Some("pairs.stk:1".to_string()),
        }),
        row("line2", "M0", Some("M0"), "pairs.stk:2"),
        tap("vss", "pairs.stk:3"),
    ];
    let declared = declarations(&rows);
    assert_eq!(
        check_pairs_among(&package, &module, &declared, &[core(true)]),
        Ok(())
    );
    let Err(Failure::Rows(words)) = check_pairs_among(&package, &module, &declared, &[core(false)])
    else {
        panic!("a subcell without an axis that owns a pair passes");
    };
    assert!(
        words.contains("M1 is in the subcell core, which has no axis"),
        "{words}"
    );
}

#[test]
fn a_paired_capacitor_in_unit_rows_without_an_axis_suggests_giving_its_row_an_axis() {
    let cell = capped(("outp", "vss"), vec![sym("M1", "M2"), sym("C1", "C2")]);
    let rows = [
        row("pair", "M1", Some("M2"), "a.stk.star:1"),
        units_row("caps", "C1 C2", "a.stk.star:2"),
    ];
    let Err(Failure::Rows(words)) = checked(&cell, &rows) else {
        panic!("paired capacitors in a unit row without an axis pass");
    };
    assert!(
        words.contains(
            "the schematic pairs C1 with C2, but C1 is in no row with an axis, and nothing makes \
             its row another's image: put C1 and C2 in one row with an axis (`|`), their units \
             opposite each other, or draw them in two different rows in one frame and pair those \
             rows with `images` on `frame` or single-frame `place_rows`"
        ),
        "{words}"
    );

    // Two different rows in the same frame of the block's own layout.
    let two_rows = [
        units_row("upper", "C1", "a.stk.star:1"),
        units_row("lower", "C2", "a.stk.star:2"),
    ];
    let Err(Failure::Rows(words)) = checked(&cell, &two_rows) else {
        panic!("paired capacitors in two unlinked unit rows pass");
    };
    assert!(
        words.contains(
            "the schematic pairs C1 with C2, but C1 is in no row with an axis, and nothing makes \
             its row another's image: put C1 and C2 in one row with an axis (`|`), their units \
             opposite each other, or have their frame make those two different rows each other's \
             images (`images` on `frame` or single-frame `place_rows`)"
        ),
        "{words}"
    );
}

#[test]
fn a_paired_capacitor_whose_partner_isnt_drawn_is_told_to_draw_it_first() {
    // C1 in a row of units without an axis, or in a row of a capacitor,
    // and C2, its schematic partner, in no row at all: the advice to pair
    // two rows fits no layout of one row, so it names the partner undrawn.
    let cell = capped(("outp", "vss"), vec![sym("M1", "M2"), sym("C1", "C2")]);
    let units = [
        row("pair", "M1", Some("M2"), "a.stk.star:1"),
        units_row("caps", "C1", "a.stk.star:2"),
    ];
    let Err(Failure::Rows(words)) = checked(&cell, &units) else {
        panic!("a paired capacitor whose partner isn't drawn passes");
    };
    assert!(
        words.contains(
            "the schematic pairs C1 with C2, but C2 isn't drawn in the layout: draw it first, in \
             this row with an axis (`|`), its units opposite C1's, or in a row of this frame \
             that the frame makes this row's image (`images` on `frame` or single-frame \
             `place_rows`)"
        ),
        "{words}"
    );
    assert!(!words.contains("two different rows"), "{words}");
    let capacitor = [
        row("pair", "M1", Some("M2"), "a.stk.star:1"),
        Native::Capacitors(Capacitors {
            names: vec!["C1".to_string()],
            name: Value::from("c1"),
            contacts: Value::from("left"),
            turned: Vec::new(),
            source: Some("a.stk.star:2".to_string()),
        }),
    ];
    let Err(Failure::Rows(words)) = checked(&cell, &capacitor) else {
        panic!("a paired capacitor row whose partner isn't drawn passes");
    };
    assert!(
        words.contains(
            "the schematic pairs C1 with C2, but C2 isn't drawn in the layout, and a row of a \
             capacitor has no axis: draw C2 first, in a row of this frame that the frame makes \
             this row's image (in a stick diagram, a mirror_y, or a half_turn without about, of \
             the frame whose band order pairs the two rows; in a script, `images` on `frame` or \
             single-frame `place_rows`)"
        ),
        "{words}"
    );
    assert!(!words.contains("the row that draws C2"), "{words}");
}

#[test]
fn missing_pair_hints_qualify_split_frames_and_subcells() {
    let cell = capped(("outp", "vss"), vec![sym("M1", "M2"), sym("C1", "C2")]);

    // Split across two frames (units): don't suggest `images` without moving into one frame.
    let f1_u = [units_row("upper", "C1", "a.stk.star:1")];
    let f2_u = [units_row("lower", "C2", "a.stk.star:2")];
    let Err(Failure::Rows(words)) = checked_framed(&cell, &[(&f1_u, &[]), (&f2_u, &[])]) else {
        panic!("split-frame capacitor units pass");
    };
    assert!(
        words.contains(
            "the schematic pairs C1 with C2, but C1 and C2 stand in different frames: put C1 and \
             C2 in one row with an axis (`|`), their units opposite each other, or put their rows \
             in one frame and pair those two different rows with `images` on `frame` or \
             single-frame `place_rows`"
        ),
        "{words}"
    );

    // Split across two frames (`capacitors`): require one frame.
    let f1_c = [capacitor_row("C1", "a.stk:1")];
    let f2_c = [capacitor_row("C2", "a.stk:2")];
    let Err(Failure::Rows(words)) = checked_framed(&cell, &[(&f1_c, &[]), (&f2_c, &[])]) else {
        panic!("split-frame capacitors pass");
    };
    assert!(
        words.contains(
            "the schematic pairs C1 with C2, but C1 and C2 stand in different frames: a row of a \
             capacitor has no axis, and row images pair two different rows within one frame"
        ),
        "{words}"
    );

    // Inside a subcell (units): offer `|` or single-frame top-to-bottom pairing, never `frame`.
    let sub_rows = [
        row("pair", "M1", Some("M2"), "a.stk.star:1"),
        units_row("upper", "C1", "a.stk.star:2"),
        units_row("lower", "C2", "a.stk.star:3"),
    ];
    let Err(Failure::Rows(words)) =
        check_pairs_for(&package(&cell), &cell, &declarations(&sub_rows), &[], true)
    else {
        panic!("unpaired capacitor units in a subcell pass");
    };
    assert!(
        words.contains(
            "pair their two rows top to bottom in this subcell's one frame (a whole-frame \
             mirror_y in a diagram, or `top_to_bottom()` before single-frame `place_rows(..., \
             images = ...)` in a script)"
        ),
        "{words}"
    );
    assert!(
        !words.contains("`images` on `frame`"),
        "subcell message must not offer `images` on `frame`: {words}"
    );

    // Inside a subcell (`capacitors`): offer single-frame top-to-bottom pairing.
    let sub_caps = [
        row("pair", "M1", Some("M2"), "a.stk:1"),
        capacitor_row("C1", "a.stk:2"),
        capacitor_row("C2", "a.stk:3"),
    ];
    let Err(Failure::Rows(words)) =
        check_pairs_for(&package(&cell), &cell, &declarations(&sub_caps), &[], true)
    else {
        panic!("unpaired capacitors in a subcell pass");
    };
    assert!(
        words.contains(
            "pair the two rows top to bottom in this subcell's one frame (in a stick diagram, a \
             whole-frame mirror_y without within; in a script, `top_to_bottom()` before \
             single-frame `place_rows(..., images = ...)`)"
        ),
        "{words}"
    );
}

/// An unaxed row of resistors `left` with `tap`, `flipped`, `turned`, at `source`.
fn resistor_row(
    name: &str,
    left: &str,
    tap: &str,
    flipped: &[&str],
    turned: &[(&str, i64)],
    source: &str,
) -> Native {
    Native::Resistors(Resistors {
        left: names(left),
        right: None,
        name: Value::from(name),
        tap: Value::from(tap),
        flipped: Value::Tuple(flipped.iter().map(|f| Value::from(*f)).collect()),
        flipped_names: flipped.iter().map(|f| f.to_string()).collect(),
        turned: turned.iter().map(|(n, a)| (n.to_string(), *a)).collect(),
        source: Some(source.to_string()),
    })
}

#[test]
fn two_resistor_rows_paired_top_to_bottom_picture_and_check_turns() {
    let cell = pair(vec![sym("M1", "M2"), sym("R1", "R2")]);
    // Upright under mirror_y: R1 unturned (top=vdd, bottom=outn) pairs with
    // R2 flipped (top=outp, bottom=vdd).
    let ok_my = [
        resistor_row("top", "R1", "down", &[], &[], "r.stk:1"),
        tap("vss", "r.stk:2"),
        resistor_row("bot", "R2", "up", &["R2"], &[], "r.stk:3"),
    ];
    assert_eq!(checked_framed(&cell, &[(&ok_my, &[(0, 2, false)])]), Ok(()));

    // Transistor rows without an axis stay unchecked beside a top-to-bottom
    // resistor image (`axis == false`), and `frames_mirroring_pairs` does not
    // treat the top-to-bottom resistor frame as left-to-right mirrored.
    let with_mos = [
        row("m1", "M1", None, "r.stk:1"),
        resistor_row("top", "R1", "down", &[], &[], "r.stk:2"),
        resistor_row("bot", "R2", "up", &["R2"], &[], "r.stk:3"),
        row("m2", "M2", None, "r.stk:4"),
    ];
    assert_eq!(
        checked_framed(&cell, &[(&with_mos, &[(1, 2, false)])]),
        Ok(())
    );
    let mirror_frames =
        frames_mirroring_pairs(&cell, &framed(&[(&with_mos, &[(1, 2, false)])]), &[])
            .expect("frames_mirroring_pairs");
    assert!(mirror_frames.is_empty(), "{mirror_frames:?}");

    // Upright under mirror_y with R2 NOT flipped: R1's top (vdd) faces R2's
    // bottom (outp), refused with a hint to flip R2.
    let bad_my = [
        resistor_row("top", "R1", "down", &[], &[], "r.stk:1"),
        resistor_row("bot", "R2", "up", &[], &[], "r.stk:2"),
    ];
    let Err(Failure::Rows(words)) = checked_framed(&cell, &[(&bad_my, &[(0, 1, false)])]) else {
        panic!("unflipped lower resistor under mirror_y passes");
    };
    assert!(
        words.contains("R1's top is on vdd and R2's bottom on outp")
            && words.contains("turn R2 over (name it in flipped), or R1"),
        "{words}"
    );

    // Horizontal under mirror_y: 90 paired with 90 keeps left->left (vdd->vdd).
    let q_my_ok = [
        resistor_row("top", "R1", "down", &[], &[("R1", 90)], "r.stk:1"),
        resistor_row("bot", "R2", "up", &[], &[("R2", 90)], "r.stk:2"),
    ];
    assert_eq!(
        checked_framed(&cell, &[(&q_my_ok, &[(0, 1, false)])]),
        Ok(())
    );
    // Horizontal under mirror_y: 90 paired with 270 mismatches left end.
    let q_my_bad = [
        resistor_row("top", "R1", "down", &[], &[("R1", 90)], "r.stk:1"),
        resistor_row("bot", "R2", "up", &[], &[("R2", 270)], "r.stk:2"),
    ];
    let Err(Failure::Rows(words)) = checked_framed(&cell, &[(&q_my_bad, &[(0, 1, false)])]) else {
        panic!("90/270 under mirror_y passes");
    };
    assert!(
        words.contains("R1's left end is on vdd and R2's left end on outp")
            && words.contains("turn R2 the other way (90 in turned), or R1"),
        "{words}"
    );

    // Horizontal under half_turn: 90 paired with 270 maps left->right.
    assert_eq!(
        checked_framed(&cell, &[(&q_my_bad, &[(0, 1, true)])]),
        Ok(())
    );
    // Horizontal under half_turn: 90 paired with 90 mismatches left->right.
    let Err(Failure::Rows(words)) = checked_framed(&cell, &[(&q_my_ok, &[(0, 1, true)])]) else {
        panic!("90/90 under half_turn passes");
    };
    assert!(
        words.contains("R1's left end is on vdd and R2's right end on outp")
            && words.contains("turn R2 the other way (270 in turned), or R1"),
        "{words}"
    );

    // Quarter-turn parity mismatch: one turned a quarter, the other upright.
    let mismatch_q = [
        resistor_row("top", "R1", "down", &[], &[("R1", 90)], "r.stk:1"),
        resistor_row("bot", "R2", "up", &["R2"], &[], "r.stk:2"),
    ];
    let Err(Failure::Rows(words)) = checked_framed(&cell, &[(&mismatch_q, &[(0, 1, false)])])
    else {
        panic!("quarter-turned paired with upright passes");
    };
    assert!(
        words.contains("turns R1 a quarter, but not R2, its mirror image"),
        "{words}"
    );

    // Multi-resistor rows under half_turn reverse order across x:
    // upper [R1, R3] pairs R1<->R4 and R3<->R2 in lower [R2, R4].
    let four = module(
        &["vdd", "vss", "a", "b", "c", "d"],
        vec![
            res("R1", "vdd", "a"),
            res("R2", "vdd", "c"),
            res("R3", "vdd", "d"),
            res("R4", "vdd", "b"),
        ],
        vec![sym("R1", "R4"), sym("R3", "R2")],
    );
    let ht_rows = [
        resistor_row("top", "R1 R3", "down", &[], &[], "r.stk:1"),
        resistor_row("bot", "R2 R4", "up", &["R2", "R4"], &[], "r.stk:2"),
    ];
    assert_eq!(
        checked_framed(&four, &[(&ht_rows, &[(0, 1, true)])]),
        Ok(())
    );
}

#[test]
fn top_to_bottom_resistor_image_refusals_and_hints() {
    let cell = pair(vec![sym("M1", "M2"), sym("R1", "R2")]);

    // Self-image resistor row is refused.
    let single = [resistor_row("only", "R1", "down", &[], &[], "r.stk:1")];
    let Err(Failure::Rows(words)) = checked_framed(&cell, &[(&single, &[(0, 0, false)])]) else {
        panic!("self-image resistor row passes");
    };
    assert!(
        words.contains("is its own image under its frame's symmetry statement"),
        "{words}"
    );

    // Axed (`|`) resistor row paired top to bottom is refused.
    let axed = [
        resistors("R1", "R2", &[], Some("r.stk:1")),
        resistor_row("bot", "R3 R4", "up", &[], &[], "r.stk:2"),
    ];
    let Err(Failure::Rows(words)) = checked_framed(&cell, &[(&axed, &[(0, 1, false)])]) else {
        panic!("axed resistor row paired top to bottom passes");
    };
    assert!(
        words.contains("has an axis (`|`) and is also paired top to bottom"),
        "{words}"
    );

    // Mismatched body nets on mirrored resistor pair are refused.
    let res_body = |name: &str, a: &str, b: &str, body: &str| Device {
        name: name.to_string(),
        kind: Some(device::Kind::from(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: body.to_string(),
            cell: "ppolyf_u_1k".to_string(),
            device_class: "poly_high".to_string(),
            width_nm: 1000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    };
    let bad_body_cell = module(
        &["inp", "inn", "vdd", "vss", "outp", "outn"],
        vec![
            mos("M1", ["outn", "inp", "vss", "vss"]),
            mos("M2", ["outp", "inn", "vss", "vss"]),
            res_body("R1", "vdd", "outn", "outn"),
            res_body("R2", "vdd", "outp", "vss"),
        ],
        vec![mirrored("M1", "M2"), mirrored("R1", "R2")],
    );
    let body_rows = [
        row("pair", "M1", Some("M2"), "r.stk:1"),
        resistor_row("top", "R1", "down", &[], &[], "r.stk:2"),
        resistor_row("bot", "R2", "up", &["R2"], &[], "r.stk:3"),
    ];
    let Err(Failure::Rows(words)) =
        checked_framed(&bad_body_cell, &[(&body_rows, &[(1, 2, false)])])
    else {
        panic!("mismatched resistor body nets pass");
    };
    assert!(
        words.contains("R1's body is on outn and R2's on vss"),
        "{words}"
    );

    // Subcell missing-pair hint names `|` and single-frame top-to-bottom pairing, never `frame`.
    let sub_rows = [
        resistor_row("top", "R1", "down", &[], &[], "r.stk:1"),
        resistor_row("bot", "R2", "up", &["R2"], &[], "r.stk:2"),
    ];
    let Err(Failure::Rows(words)) =
        check_pairs_for(&package(&cell), &cell, &declarations(&sub_rows), &[], true)
    else {
        panic!("unpaired resistors in subcell pass");
    };
    assert!(
        words.contains(
            "pair their two rows with opposite `tap` sides top to bottom in this subcell's one \
             frame"
        ),
        "{words}"
    );
    assert!(!words.contains("`images` on `frame`"), "{words}");
}

#[test]
fn top_to_bottom_subcell_credits_pairs_without_axis_and_skips_left_right_fill() {
    // 1. A `mirror_y`-only subcell (`top_to_bottom = true`, `axis = false`)
    //    gets NO pair credit from `top_to_bottom` alone: owning (M1, M2) with
    //    empty `top_to_bottom_devices` is refused, telling the author what the
    //    subcell must state.
    let cell = module(
        &["inp", "inn", "outp", "outn", "vb", "vss"],
        vec![
            mos("M1", ["outn", "inp", "tail", "vss"]),
            mos("M2", ["outp", "inn", "tail", "vss"]),
            mos("M3", ["outn", "vb", "vss", "vss"]),
            mos("M4", ["outp", "vb", "vss", "vss"]),
        ],
        vec![sym("M1", "M2"), sym("M3", "M4")],
    );
    let unverified_part = Part {
        name: "stage".to_string(),
        devices: vec!["M1".to_string(), "M2".to_string()],
        axis: false,
        top_to_bottom: true,
        top_to_bottom_devices: Vec::new(),
        ..Default::default()
    };
    let left_rows = [Native::Instances(Instances {
        name: Value::from("s"),
        left: names("stage"),
        right: None,
        mirrored: Vec::new(),
        turned: Vec::new(),
        source: Some("cut.stk:1".to_string()),
    })];
    let right_rows = [
        row("u", "M3", None, "cut.stk:2"),
        row("l", "M4", None, "cut.stk:3"),
    ];
    let decls = message::Declarations {
        frames: vec![
            message::DeclaredFrame {
                name: "left".to_string(),
                rows: left_rows.iter().map(row_message).collect(),
                ..Default::default()
            },
            message::DeclaredFrame {
                name: "right".to_string(),
                rows: right_rows.iter().map(row_message).collect(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let err = check_pairs_for(
        &package(&cell),
        &cell,
        &decls,
        &[message::Subcell {
            part: MessageField::some(unverified_part),
            ..Default::default()
        }],
        false,
    )
    .expect_err("top_to_bottom flag alone must not credit unverified pairs");
    let words = format!("{err}");
    assert!(
        words.contains(
            "M1 and M2 are in the subcell stage, whose `top_to_bottom` mirrors its fill without \
             picturing M1 and M2 as images"
        ),
        "{words}"
    );

    // 2. When `top_to_bottom_devices` carries the verified pair `["M1", "M2"]`,
    //    the placer credits (M1, M2) without switching on the parent's `|`
    //    check for unmirrored transistor rows (M3, M4), and
    //    `frames_mirroring_pairs` does not mirror its frame left to right —
    //    even for a wrapper with `top_to_bottom = false` carrying verified
    //    credits from its callee.
    for t2b in [true, false] {
        let stage_part = Part {
            name: "stage".to_string(),
            devices: vec!["M1".to_string(), "M2".to_string()],
            axis: false,
            top_to_bottom: t2b,
            top_to_bottom_devices: vec!["M1".to_string(), "M2".to_string()],
            ..Default::default()
        };
        let subcells = vec![message::Subcell {
            part: MessageField::some(stage_part),
            ..Default::default()
        }];
        check_pairs_for(&package(&cell), &cell, &decls, &subcells, false)
            .expect("verified top_to_bottom_devices credits its pair without triggering | check");
        let mirrored = frames_mirroring_pairs(&cell, &decls, &subcells).expect("frames check");
        assert!(
            mirrored.is_empty(),
            "top-to-bottom subcell must not trigger left-to-right fill: {mirrored:?}"
        );
    }

    // 3. A subcell combining an unpaired vertical axis (`M0 | M0`, `axis = true`)
    //    with a top-to-bottom passive pair (`C1`, `C2` in `top_to_bottom_devices`)
    //    credits (C1, C2) without switching on `|` or triggering left-to-right fill.
    let cap_cell = capped(("outp", "vss"), vec![sym("M1", "M2"), sym("C1", "C2")]);
    let mixed_part = Part {
        name: "mixed".to_string(),
        devices: vec!["M0".to_string(), "C1".to_string(), "C2".to_string()],
        axis: true,
        top_to_bottom: true,
        top_to_bottom_devices: vec!["C1".to_string(), "C2".to_string()],
        ..Default::default()
    };
    let mixed_subcells = vec![message::Subcell {
        part: MessageField::some(mixed_part),
        ..Default::default()
    }];
    let mixed_left = [Native::Instances(Instances {
        name: Value::from("s"),
        left: names("mixed"),
        right: None,
        mirrored: Vec::new(),
        turned: Vec::new(),
        source: Some("cut.stk:1".to_string()),
    })];
    let mixed_right = [
        row("u", "M1", None, "cut.stk:2"),
        row("l", "M2", None, "cut.stk:3"),
    ];
    let mixed_decls = message::Declarations {
        frames: vec![
            message::DeclaredFrame {
                name: "left".to_string(),
                rows: mixed_left.iter().map(row_message).collect(),
                ..Default::default()
            },
            message::DeclaredFrame {
                name: "right".to_string(),
                rows: mixed_right.iter().map(row_message).collect(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    check_pairs_for(
        &package(&cap_cell),
        &cap_cell,
        &mixed_decls,
        &mixed_subcells,
        false,
    )
    .expect("M0 | M0 + top-to-bottom (C1, C2) subcell does not trigger | check");
    let mirrored_mixed =
        frames_mirroring_pairs(&cap_cell, &mixed_decls, &mixed_subcells).expect("frames check");
    assert!(
        mirrored_mixed.is_empty(),
        "M0 | M0 + top-to-bottom passive pair must not trigger left-to-right fill: {mirrored_mixed:?}"
    );

    // 4. When the same subcell ALSO owns a vertical pair `(M1, M2)` in
    //    `left_to_right_devices`, `frames_mirroring_pairs` mirrors its frame.
    let both_part = Part {
        name: "both".to_string(),
        devices: vec![
            "M0".to_string(),
            "M1".to_string(),
            "M2".to_string(),
            "C1".to_string(),
            "C2".to_string(),
        ],
        axis: true,
        top_to_bottom: true,
        left_to_right_devices: vec!["M1".to_string(), "M2".to_string()],
        top_to_bottom_devices: vec!["C1".to_string(), "C2".to_string()],
        ..Default::default()
    };
    let both_subcells = vec![message::Subcell {
        part: MessageField::some(both_part),
        ..Default::default()
    }];
    let both_decls = message::Declarations {
        frames: vec![message::DeclaredFrame {
            name: "left".to_string(),
            rows: vec![row_message(&Native::Instances(Instances {
                name: Value::from("s"),
                left: names("both"),
                right: None,
                mirrored: Vec::new(),
                turned: Vec::new(),
                source: Some("cut.stk:1".to_string()),
            }))],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mirrored_both =
        frames_mirroring_pairs(&cap_cell, &both_decls, &both_subcells).expect("frames check");
    assert_eq!(mirrored_both, BTreeSet::from(["left".to_string()]));

    // 5. Borrowed vertical axis (`axis = true` from e.g. `M0 | M0`, with empty
    //    `left_to_right_devices` and empty `top_to_bottom_devices`) NEVER
    //    credits unmirrored `(M1, M2)` and NEVER triggers left-to-right fill.
    let borrowed_part = Part {
        name: "core".to_string(),
        devices: vec!["M0".to_string(), "M1".to_string(), "M2".to_string()],
        axis: true,
        ..Default::default()
    };
    let borrowed_subcells = vec![message::Subcell {
        part: MessageField::some(borrowed_part),
        ..Default::default()
    }];
    let borrowed_decls = message::Declarations {
        frames: vec![message::DeclaredFrame {
            name: "left".to_string(),
            rows: vec![row_message(&Native::Instances(Instances {
                name: Value::from("stage"),
                left: names("core"),
                right: None,
                mirrored: Vec::new(),
                turned: Vec::new(),
                source: Some("cut.stk.star:1".to_string()),
            }))],
            ..Default::default()
        }],
        ..Default::default()
    };
    let Err(Failure::Rows(words)) = check_pairs_for(
        &package(&cell),
        &cell,
        &borrowed_decls,
        &borrowed_subcells,
        false,
    ) else {
        panic!("borrowed vertical axis without left_to_right_devices must be refused");
    };
    assert!(
        words.contains("whose vertical axis (`|`) does not mirror M1 and M2 as images"),
        "{words}"
    );
    let mirrored_borrowed =
        frames_mirroring_pairs(&cell, &borrowed_decls, &borrowed_subcells).expect("frames check");
    assert!(
        mirrored_borrowed.is_empty(),
        "borrowed vertical axis must not trigger left-to-right fill: {mirrored_borrowed:?}"
    );

    // 4. A subcell whose pair `(C1, C2)` is mirrored BOTH ways (e.g. `C1 | C2`
    //    over `C2 | C1` with `images` and `top_to_bottom()`) records `(C1, C2)`
    //    in both `left_to_right_devices` and `top_to_bottom_devices`: its parent
    //    frame keeps left-to-right fill (`frames_mirroring_pairs`) AND switches
    //    on the parent's `|` check for unmirrored transistor rows (`M1`, `M2`).
    let dual_axis_part = Part {
        name: "caps".to_string(),
        devices: vec!["C1".to_string(), "C2".to_string()],
        axis: true,
        top_to_bottom: true,
        top_to_bottom_devices: vec!["C1".to_string(), "C2".to_string()],
        left_to_right_devices: vec!["C1".to_string(), "C2".to_string()],
        ..Default::default()
    };
    let dual_subcells = vec![message::Subcell {
        part: MessageField::some(dual_axis_part),
        ..Default::default()
    }];
    let dual_decls = message::Declarations {
        frames: vec![
            message::DeclaredFrame {
                name: "left".to_string(),
                rows: vec![row_message(&Native::Instances(Instances {
                    name: Value::from("stage"),
                    left: names("caps"),
                    right: None,
                    mirrored: Vec::new(),
                    turned: Vec::new(),
                    source: Some("cut.stk.star:1".to_string()),
                }))],
                ..Default::default()
            },
            message::DeclaredFrame {
                name: "right".to_string(),
                rows: vec![
                    row_message(&row("u", "M1", None, "cut.stk.star:2")),
                    row_message(&row("l", "M2", None, "cut.stk.star:3")),
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mirrored_dual =
        frames_mirroring_pairs(&cap_cell, &dual_decls, &dual_subcells).expect("frames check");
    assert_eq!(mirrored_dual, BTreeSet::from(["left".to_string()]));
    let dual_err = check_pairs_for(
        &package(&cap_cell),
        &cap_cell,
        &dual_decls,
        &dual_subcells,
        false,
    )
    .expect_err("dual-axis subcell switches on parent | check for unmirrored M1/M2");
    assert!(
        format!("{dual_err}").contains("M1 is in no row with an axis"),
        "{dual_err}"
    );
}

#[test]
fn local_instance_pairs_keep_vertical_axis_and_local_mos_images_credit_after_axis() {
    // Finding 4 probe 1: schematic child-block instance pairs keep their
    // vertical `|` row-axis rule (not credited top to bottom without `|`).
    let instances_cell = module(&["a", "b"], Vec::new(), vec![sym("X1", "X2")]);
    let inst_row = |name: &str| {
        Native::Instances(Instances {
            name: Value::from(name),
            left: names(name),
            right: None,
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: Some("sub.stk:1".to_string()),
        })
    };
    let local_insts = message::Declarations {
        frames: vec![message::DeclaredFrame {
            rows: vec![row_message(&inst_row("X1")), row_message(&inst_row("X2"))],
            ..Default::default()
        }],
        ..Default::default()
    };
    let inst_err = check_pairs_for(
        &package(&instances_cell),
        &instances_cell,
        &local_insts,
        &[],
        true,
    )
    .expect_err("local paired instance rows without `|` must be refused");
    assert!(
        format!("{inst_err}").contains("X1 is in no row with an axis"),
        "{inst_err}"
    );

    // Finding 4 probe 2: a subcell with a local top-to-bottom transistor pair
    // `(M1, M2)` alongside a local left-to-right pair `(M3 | M4)` passes once
    // `DeclaredFrame.images` carries the verified `mirror_y` transistor row pair
    // (and is still refused without `DeclaredFrame.images`).
    let two_pairs = module(
        &["inp", "inn", "outp", "outn", "vb", "vss"],
        vec![
            mos("M1", ["outn", "inp", "tail", "vss"]),
            mos("M2", ["outp", "inn", "tail", "vss"]),
            mos("M3", ["outn", "vb", "vss", "vss"]),
            mos("M4", ["outp", "vb", "vss", "vss"]),
        ],
        vec![sym("M1", "M2"), sym("M3", "M4")],
    );
    let mos_sd = |name: &str, left: &str, right: Option<&str>, sd: &str| {
        Native::Cell(CellRow::Transistors(Transistors {
            name: name.to_string(),
            left: names(left),
            right: right.map(names),
            marks: Vec::new(),
            sd: Value::from(sd),
            dummies: Value::Int(0),
            butted: Value::Bool(false),
            source: Some("sub.stk:1".to_string()),
        }))
    };
    let mixed_rows = [
        mos_sd("upper", "M1", None, "up"),
        mos_sd("mid", "M3", Some("M4"), "up"),
        mos_sd("lower", "M2", None, "down"),
    ];
    let without_images = message::Declarations {
        frames: vec![message::DeclaredFrame {
            rows: mixed_rows.iter().map(row_message).collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let no_img_err = check_pairs_for(&package(&two_pairs), &two_pairs, &without_images, &[], true)
        .expect_err("without DeclaredFrame.images, local M1/M2 is refused when M3 | M4 sets axis");
    assert!(
        format!("{no_img_err}").contains("M1 is in no row with an axis"),
        "{no_img_err}"
    );

    let with_images = message::Declarations {
        frames: vec![message::DeclaredFrame {
            rows: mixed_rows.iter().map(row_message).collect(),
            images: vec![message::RowImage {
                a: 0,
                b: 2,
                across: false,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    check_pairs_for(&package(&two_pairs), &two_pairs, &with_images, &[], true)
        .expect("verified transistor DeclaredFrame.images satisfies local M1/M2 beside M3 | M4");

    // And when alone (no `|`), transistor `DeclaredFrame.images` does NOT switch
    // on `axis` for unmirrored transistor rows (`M3`, `M4`) or trigger
    // left-to-right fill in `frames_mirroring_pairs`.
    let alone_rows = [
        mos_sd("upper", "M1", None, "up"),
        mos_sd("u2", "M3", None, "up"),
        mos_sd("l2", "M4", None, "down"),
        mos_sd("lower", "M2", None, "down"),
    ];
    let alone_with_images = message::Declarations {
        frames: vec![message::DeclaredFrame {
            name: "only".to_string(),
            rows: alone_rows.iter().map(row_message).collect(),
            images: vec![message::RowImage {
                a: 0,
                b: 3,
                across: false,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    check_pairs_for(
        &package(&two_pairs),
        &two_pairs,
        &alone_with_images,
        &[],
        true,
    )
    .expect("transistor DeclaredFrame.images alone must not turn on `|` check for M3/M4");
    assert!(
        frames_mirroring_pairs(&two_pairs, &alone_with_images, &[])
            .expect("frames check")
            .is_empty(),
        "transistor DeclaredFrame.images alone must not mirror frame left to right"
    );
}
