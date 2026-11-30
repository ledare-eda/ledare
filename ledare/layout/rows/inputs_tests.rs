// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use circuit_rust_proto::ledare::{
    Device, Intent, MatchGroup, Mosfet, Netlist, PdkCapacitor, Polarity, Port, ResistanceCritical,
    SymmetryPair, intent,
};
use part_rust_proto::ledare::stick::Part;
use rows::declarations::{Capacitors, Taps, Transistors};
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
            _ => Vec::new(),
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
             C2, but a row of a capacitor has no axis, so it mirrors no pair; \
             capacitors('C2', name='c2', contacts='left'): the schematic pairs C2 with C1, but \
             a row of a capacitor has no axis, so it mirrors no pair"
                .to_string()
        ))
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
            "a.py:4: resistors('R1 | R2', name='loads', flipped=('R2',)): R1 and R2 are \
             mirror images, but R1's top is on vdd and R2's on outp, which isn't vdd's mirror \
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
            "a.py:4: resistors('R1 | R2', name='loads', turned={'R1': 90, 'R2': 90}): R1 and \
             R2 are mirror images, but R1's left end is on vdd and R2's on outp, which isn't \
             vdd's mirror image, vdd: turn R2 the other way (270 in turned), or R1"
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
