// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `Layout.state`'s check of statements against the layout, as layout.py's
//! `_state_problem` gave it: each of its refusals in its words, in its
//! order, of a differential pair on sky130A whose rows are placed or not,
//! with the statements stated before and those of the call as typed
//! records (`Typed`); and `cleared_rows`, which `uncleared_rows` calls, each of its
//! refusals.

use buffa::{EnumValue, Message};
use circuit_rust_proto::ledare::{
    Device, Intent, MatchGroup, Mosfet, Netlist, PdkCapacitor, PdkResistor, Polarity, Port,
    SymmetryPair, device, match_group, port,
};
use pdk_rust_proto::ledare::Pdk;

use super::*;
use crate::{
    Alike, Axis, Coverage, CutChoices, Mode, Ordered, Relation, Shielded, Spaced, TwoCuts,
};

fn v(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// The sky130A descriptor, which the build compiled.
fn descriptor() -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("SKY130A").expect("an rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    Pdk::decode_from_slice(&std::fs::read(file).expect("the file's bytes")).expect("decodes")
}

fn sky130() -> Tech {
    Tech::new(descriptor()).expect("rules")
}

fn mos(name: &str, [d, g, s, b]: [&str; 4]) -> Device {
    Device {
        name: name.into(),
        kind: Some(device::Kind::from(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: b.into(),
            cell: "nfet_01v8".into(),
            device_class: "core".into(),
            polarity: Polarity::NMOS.into(),
            finger_width_nm: 1000,
            length_nm: 150,
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn matched(members: &[&str], geometry: &[match_group::Geometry]) -> Intent {
    Intent {
        kind: Some(intent::Kind::from(MatchGroup {
            members: v(members),
            geometry: geometry.iter().map(|g| EnumValue::from(*g)).collect(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn symmetric(a: &str, b: &str) -> Intent {
    Intent {
        kind: Some(intent::Kind::from(SymmetryPair {
            a: a.into(),
            b: b.into(),
            ..Default::default()
        })),
        ..Default::default()
    }
}

/// The tests' block, `blk`: a differential pair M1 and M2 on its tail M0,
/// a symmetric pair whose nets i1 and i2, and o1 and o2, are each other's
/// mirror images, M1 and M2 a matched group that asks for no unrelated
/// conductors, and a resistor R1 and a capacitor C1 on the axis; its
/// supply vdd and its ground vss, and its signals.
fn block(intents: Vec<Intent>) -> Package {
    let port = |name: &str, role: port::Role| Port {
        name: name.into(),
        role: role.into(),
        ..Default::default()
    };
    let resistor = Device {
        name: "R1".into(),
        kind: Some(device::Kind::from(PdkResistor {
            a: "vdd".into(),
            b: "bias".into(),
            body: "vss".into(),
            cell: "res_xhigh_po".into(),
            device_class: "poly_high".into(),
            width_nm: 1000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    };
    let capacitor = Device {
        name: "C1".into(),
        kind: Some(device::Kind::from(PdkCapacitor {
            a: "t".into(),
            b: "vss".into(),
            cell: "cap_mim_m3_1".into(),
            device_class: "mim".into(),
            width_nm: 5000,
            length_nm: 5000,
            multiplier: 1,
            ..Default::default()
        })),
        ..Default::default()
    };
    let module = Module {
        name: "blk".into(),
        ports: vec![
            port("i1", port::Role::SIGNAL),
            port("i2", port::Role::SIGNAL),
            port("o1", port::Role::SIGNAL),
            port("o2", port::Role::SIGNAL),
            port("bias", port::Role::BIAS),
            port("vdd", port::Role::SUPPLY),
            port("vss", port::Role::GROUND),
        ],
        body: Some(
            Netlist {
                nets: v(&["i1", "i2", "o1", "o2", "bias", "vdd", "vss", "t"]),
                devices: vec![
                    mos("M0", ["t", "bias", "vss", "vss"]),
                    mos("M1", ["o1", "i1", "t", "vss"]),
                    mos("M2", ["o2", "i2", "t", "vss"]),
                    resistor,
                    capacitor,
                ],
                intents,
                ..Default::default()
            }
            .into(),
        ),
        ..Default::default()
    };
    Package {
        modules: vec![module],
        top: "blk".into(),
        ..Default::default()
    }
}

/// The block's intents: M1 and M2 symmetric and matched, asking for no
/// unrelated conductors and the same metal.
fn intents() -> Vec<Intent> {
    vec![
        symmetric("M1", "M2"),
        matched(
            &["M1", "M2"],
            &[
                match_group::Geometry::NO_UNRELATED_CONDUCTORS,
                match_group::Geometry::EQUAL_METAL_COVERAGE,
            ],
        ),
    ]
}

fn row(name: &str, frame: &str, kind: RowKind) -> Row {
    Row {
        name: name.into(),
        frame: frame.into(),
        kind,
    }
}

/// The block's rows, from the top down, of one frame: a tap row, two rows
/// of transistors, a tap row, two rows of resistors and two of a
/// capacitor.
fn rows() -> Vec<Row> {
    vec![
        row("vdd", "", RowKind::Taps),
        row("pmos", "", RowKind::Transistors),
        row("nmos", "", RowKind::Transistors),
        row("vss", "", RowKind::Taps),
        row("loads", "", RowKind::Resistors),
        row("legs", "", RowKind::Resistors),
        row("cc", "", RowKind::Capacitors),
        row("cd", "", RowKind::Capacitors),
    ]
}

/// A layout of `package`'s block on `tech` to check statements against:
/// its rows `rows`, nothing drawn but them, and no lowering drawn.
fn layout<'a>(package: &'a Package, tech: &'a Tech, rows: Option<&'a [Row]>) -> Layout<'a> {
    Layout {
        package,
        module: &package.modules[0],
        tech,
        frozen: false,
        rows,
        bare: rows.is_none(),
        lowerings: 0,
        cut: false,
    }
}

/// Why `statements` can't be stated of `layout` with `before`; "" if
/// they can.
fn problem(layout: &Layout<'_>, before: &[Stated], statements: &[Stated]) -> String {
    let all: Vec<Stated> = before.iter().chain(statements).cloned().collect();
    state_problem(layout, &Typed(&all), before.len())
        .expect("no failure")
        .unwrap_or_default()
}

fn shield(net: &str, by: &str) -> Stated {
    Stated::Shielded(Shielded {
        net: net.into(),
        by: by.into(),
    })
}

fn cleared(rows: &[&str]) -> Stated {
    Stated::Cleared(Cleared { rows: v(rows) })
}

fn alike(gaps: &[(&str, &str)]) -> Stated {
    Stated::Alike(Alike {
        gaps: (gaps.iter())
            .map(|(u, l)| (u.to_string(), l.to_string()))
            .collect(),
        why: "w".into(),
    })
}

fn spacing(a: &[&str], b: &[&str]) -> Stated {
    Stated::Spaced(Spaced {
        a: v(a),
        b: v(b),
        times: 3,
    })
}

fn width(nets: &[&str], nm: i64, layers: &[&str]) -> Stated {
    Stated::Widened(Widened {
        nets: v(nets),
        nm,
        layers: v(layers),
    })
}

fn single(nets: &[&str], at: &[&str]) -> Stated {
    Stated::SingleCuts(SingleCuts {
        nets: v(nets),
        why: "w".into(),
        at: v(at),
    })
}

fn two(at: &[&str], along: Axis) -> Stated {
    Stated::TwoCuts(TwoCuts { at: v(at), along })
}

fn mode(mode: Mode) -> Stated {
    Stated::CutChoices(CutChoices { mode })
}

fn side(via: &str, other: &str, layer: &str, shape: Option<i64>) -> Stated {
    Stated::Sided(Sided {
        via: via.into(),
        other: other.into(),
        relation: Relation::LeftOf,
        layer: layer.into(),
        shape,
    })
}

fn declined(devices: &[&str], why: &str) -> Stated {
    Stated::NoMatchedEnclosures(NoMatchedEnclosures {
        devices: v(devices),
        why: why.into(),
    })
}

fn allowed(members: &[&str]) -> Stated {
    Stated::AllowUnrelatedConductors(AllowUnrelatedConductors {
        members: v(members),
        why: "w".into(),
    })
}

fn relaxed(kind: Relaxed, nets: &[&str], layers: &[&str], why: &str) -> Stated {
    Stated::Relaxation(Relaxation {
        kind,
        nets: v(nets),
        layers: v(layers),
        why: why.into(),
        at: Vec::new(),
    })
}

/// A `no_end_pads` of `nets` on `layers` at the routing's vias `at`.
fn no_end_pads_at(nets: &[&str], layers: &[&str], at: &[&str], why: &str) -> Stated {
    Stated::Relaxation(Relaxation {
        kind: Relaxed::NoEndPads,
        nets: v(nets),
        layers: v(layers),
        why: why.into(),
        at: v(at),
    })
}

#[test]
fn a_finished_cell_takes_no_statement() {
    let (package, tech) = (block(intents()), sky130());
    let placed = rows();
    let mut finished = layout(&package, &tech, Some(&placed));
    finished.frozen = true;
    assert_eq!(
        problem(&finished, &[], &[shield("o1", "vss")]),
        "blk is finished and can't change"
    );
}

#[test]
fn techniques_are_stated_after_the_rows_and_the_rows_figures_before() {
    let (package, tech) = (block(intents()), sky130());
    let unplaced = layout(&package, &tech, None);
    // A technique of the routing on the rows, before them.
    for statement in [
        shield("o1", "vss"),
        cleared(&["pmos"]),
        alike(&[("vdd", "pmos"), ("nmos", "vss")]),
        spacing(&["o1"], &["o2"]),
        width(&["o1"], 400, &[]),
        Stated::SameMetal(SameMetal {
            members: v(&["M1", "M2"]),
            coverage: Coverage::Nothing,
        }),
    ] {
        assert_eq!(
            problem(&unplaced, &[], &[single(&["o1"], &[]), statement]),
            "blk: state techniques after place_rows"
        );
    }
    // What the rows and the lowering read, before them.
    for statement in [
        single(&["bias"], &[]),
        two(&["v1"], Axis::X),
        mode(Mode::Heuristic),
        declined(&[], "w"),
        allowed(&["M1", "M2"]),
        Stated::Ordered(Ordered {
            first: "p".into(),
            second: "q".into(),
            relation: Relation::Below,
            layers: vec![],
        }),
        side("v1", "w1", "m1", None),
        relaxed(Relaxed::LeastSpaces, &[], &["diff"], "w"),
    ] {
        assert_eq!(problem(&unplaced, &[], &[statement]), "");
    }
    // Matched devices' least enclosures, and the rows' least figures,
    // before anything is drawn.
    let placed = rows();
    let drawn = layout(&package, &tech, Some(&placed));
    let mut not_bare = layout(&package, &tech, None);
    not_bare.bare = false;
    let enclosures = declined(&[], "w");
    for at in [drawn, not_bare] {
        assert_eq!(
            problem(&at, &[], &[single(&["o1"], &[]), enclosures.clone()]),
            format!(
                "blk: {enclosures}: state the matched devices' least enclosures before anything \
                 is drawn, as the rows and the resistors draw by them"
            )
        );
    }
    let figures = relaxed(Relaxed::LeastSpaces, &[], &["poly"], "w");
    for at in [drawn, not_bare] {
        assert_eq!(
            problem(&at, &[], std::slice::from_ref(&figures)),
            format!(
                "blk: {figures}: state the rows' least figures before anything is drawn, as the \
                 rows draw by them"
            )
        );
    }
    // Of no net and of no metal, whenever they are stated.
    for wrong in [
        relaxed(Relaxed::LeastSpaces, &["o1"], &["diff"], "w"),
        relaxed(Relaxed::LeastSpaces, &[], &["poly", "m1"], "w"),
    ] {
        for at in [unplaced, drawn] {
            assert_eq!(
                problem(&at, &[], std::slice::from_ref(&wrong)),
                format!(
                    "blk: {wrong}: the rows' poly and diffusion figures are the block's, of no \
                     net, and of no metal"
                )
            );
        }
    }
    // Read before the statements' own checks: a figure stated for no
    // reason is refused as stated after the rows first.
    let reasonless = relaxed(Relaxed::LeastSpaces, &[], &["diff"], "");
    assert_eq!(
        problem(&drawn, &[], std::slice::from_ref(&reasonless)),
        format!(
            "blk: {reasonless}: state the rows' least figures before anything is drawn, as the \
             rows draw by them"
        )
    );
    assert_eq!(
        problem(&unplaced, &[], std::slice::from_ref(&reasonless)),
        format!("blk: {reasonless}: say why the block keeps this minimum rule")
    );
}

#[test]
fn a_shield_is_a_supply_or_ground_and_shields_a_net_once() {
    let (package, tech) = (block(intents()), sky130());
    let placed = rows();
    let at = layout(&package, &tech, Some(&placed));
    let by_signal = shield("o1", "bias");
    assert_eq!(
        problem(&at, &[], std::slice::from_ref(&by_signal)),
        format!("blk: {by_signal}: bias is not a supply or ground port, which a shield is")
    );
    let again = shield("o1", "vdd");
    assert_eq!(
        problem(&at, &[shield("o1", "vss")], std::slice::from_ref(&again)),
        format!("blk: {again}: o1 is already shielded by vss")
    );
    // Within one call too, and the same shield twice is one.
    assert_eq!(
        problem(&at, &[], &[shield("o1", "vss"), again.clone()]),
        format!("blk: {again}: o1 is already shielded by vss")
    );
    assert_eq!(
        problem(&at, &[shield("o1", "vss")], &[shield("o1", "vss")]),
        ""
    );
    // Its own check first, in its words.
    let itself = shield("vss", "vss");
    assert_eq!(
        problem(&at, &[], std::slice::from_ref(&itself)),
        format!("blk: {itself}: a net can't shield itself; choose a supply or ground")
    );
}

#[test]
fn a_shield_and_the_net_that_it_shields_are_the_schematics() {
    // Each of the two that the module hasn't, in the words of every step
    // that finds such a net, before whether the shield is a supply or a
    // ground; one of its nets that is no supply nor ground keeps those
    // words (a_shield_is_a_supply_or_ground_and_shields_a_net_once).
    let (package, tech) = (block(intents()), sky130());
    let placed = rows();
    let at = layout(&package, &tech, Some(&placed));
    for (statement, words) in [
        (shield("zz", "vss"), "blk has no net 'zz'"),
        (shield("o1", "vsx"), "blk has no net 'vsx'"),
        (
            shield("zz", "vsx"),
            "blk has no net 'zz'; blk has no net 'vsx'",
        ),
    ] {
        assert_eq!(
            problem(&at, &[], std::slice::from_ref(&statement)),
            format!("blk: {statement}: {words}")
        );
    }
    assert_eq!(problem(&at, &[], &[shield("o1", "vss")]), "");
}

#[test]
fn rows_kept_clear_are_next_to_each_other_and_hold_transistors() {
    let (package, tech) = (block(intents()), sky130());
    let placed = rows();
    let at = layout(&package, &tech, Some(&placed));
    for (rows, words) in [
        (
            &["pmos", "core"][..],
            "no row named core; the rows are vdd, pmos, nmos, vss, loads, legs, cc, cd",
        ),
        (
            &["core", "pmos", "edge"][..],
            "no row named core or edge; the rows are vdd, pmos, nmos, vss, loads, legs, cc, cd",
        ),
        (
            &["loads"][..],
            "loads is a row of resistors; it keeps rows of transistors and taps clear",
        ),
        (
            &["loads", "legs"][..],
            "loads and legs are rows of resistors; it keeps rows of transistors and taps clear",
        ),
        (
            &["cc"][..],
            "cc is a row of a capacitor; it keeps rows of transistors and taps clear",
        ),
        (
            &["cc", "cd"][..],
            "cc and cd are rows of a capacitor each; it keeps rows of transistors and taps clear",
        ),
        (
            &["vdd", "nmos"][..],
            "its rows aren't next to each other, as pmos is between them; name every row from \
             the first to the last",
        ),
        (
            &["vdd", "vss"][..],
            "its rows aren't next to each other, as pmos and nmos are between them; name every \
             row from the first to the last",
        ),
        (
            &["vss"][..],
            "its rows hold no transistors, whose diffusion it keeps clear",
        ),
    ] {
        let statement = cleared(rows);
        assert_eq!(
            problem(&at, &[], std::slice::from_ref(&statement)),
            format!("blk: {statement}: {words}")
        );
    }
    assert_eq!(problem(&at, &[], &[cleared(&["pmos", "nmos", "vss"])]), "");
    let Stated::Cleared(found) = cleared(&["nmos", "pmos"]) else {
        unreachable!()
    };
    assert_eq!(cleared_rows(&found, &placed), Ok(Ok((1, 2))));
    // Python's IndexError of a statement of no rows, which its own check
    // refuses first.
    let Stated::Cleared(none) = cleared(&[]) else {
        unreachable!()
    };
    assert_eq!(cleared_rows(&none, &placed), Err(NoRows));
    assert_eq!(
        problem(&at, &[], &[cleared(&[])]),
        "blk: clear(): name the rows to keep clear"
    );
}

#[test]
fn rows_kept_clear_are_of_the_frame_of_the_first_that_it_names() {
    let (package, tech) = (block(intents()), sky130());
    let placed = vec![
        row("pa", "left", RowKind::Transistors),
        row("ta", "left", RowKind::Taps),
        row("pb", "right", RowKind::Transistors),
        row("tb", "right", RowKind::Taps),
    ];
    let at = layout(&package, &tech, Some(&placed));
    assert_eq!(problem(&at, &[], &[cleared(&["pb", "tb"])]), "");
    // The rows of another frame aren't its frame's.
    let across = cleared(&["ta", "pb"]);
    assert_eq!(
        problem(&at, &[], std::slice::from_ref(&across)),
        format!("blk: {across}: no row named pb; the rows are pa, ta")
    );
    // Naming none that is placed, every row.
    let unknown = cleared(&["zz"]);
    assert_eq!(
        problem(&at, &[], std::slice::from_ref(&unknown)),
        format!("blk: {unknown}: no row named zz; the rows are pa, ta, pb, tb")
    );
}

#[test]
fn gaps_held_alike_are_between_adjacent_rows_of_one_frame() {
    let (package, tech) = (block(intents()), sky130());
    let placed = vec![
        row("pa", "left", RowKind::Transistors),
        row("ta", "left", RowKind::Taps),
        row("pb", "right", RowKind::Transistors),
        row("tb", "right", RowKind::Taps),
    ];
    let at = layout(&package, &tech, Some(&placed));
    assert_eq!(
        problem(&at, &[], &[alike(&[("pa", "ta"), ("pb", "tb")])]),
        ""
    );
    for (gaps, upper, lower) in [
        (&[("pa", "ta"), ("ta", "pb")][..], "ta", "pb"),
        (&[("ta", "pa"), ("pb", "tb")][..], "ta", "pa"),
    ] {
        let statement = alike(gaps);
        assert_eq!(
            problem(&at, &[], std::slice::from_ref(&statement)),
            format!(
                "blk: {statement}: {upper} and {lower} aren't two adjacent rows of one frame, the \
                 first above the second"
            )
        );
    }
}

#[test]
fn widths_spacings_shields_and_the_same_metal_are_checked_against_the_others() {
    let (package, tech) = (block(intents()), sky130());
    let placed = rows();
    let at = layout(&package, &tech, Some(&placed));
    let unknown = width(&["zz"], 400, &[]);
    assert_eq!(
        problem(&at, &[], std::slice::from_ref(&unknown)),
        format!("blk: {unknown}: blk has no net 'zz'")
    );
    let wider = width(&["o1"], 600, &[]);
    assert_eq!(
        problem(
            &at,
            &[width(&["o1"], 400, &[])],
            std::slice::from_ref(&wider)
        ),
        format!(
            "blk: {wider}: o1 is already 0.4 um wide (width(\"o1\", 400)): a net's wires are one \
             width"
        )
    );
    // A later width of the call is read as typed.
    assert_eq!(
        problem(&at, &[], &[wider.clone(), width(&["o1"], 400, &[])]),
        format!(
            "blk: {wider}: o1 is already 0.4 um wide (width(\"o1\", 400)): a net's wires are one \
             width"
        )
    );
    for (a, b, words) in [
        (&["zz"][..], &["o1"][..], "blk has no net 'zz'"),
        (
            &["zz", "yy"][..],
            &["o1"][..],
            "blk has no net 'yy'; blk has no net 'zz'",
        ),
    ] {
        let statement = spacing(a, b);
        assert_eq!(
            problem(&at, &[], std::slice::from_ref(&statement)),
            format!("blk: {statement}: {words}")
        );
    }
    let apart = spacing(&["o1"], &["vss"]);
    let shielded = shield("o1", "vss");
    let words = format!(
        "blk: {apart}: vss shields o1 ({shielded}) within room for another wire of it, which a \
         spacing of the two contradicts once it asks for that room (from 3 times the least \
         spacing, where a layer's wires are as wide as its spacing) and short of it narrows: \
         state one or the other"
    );
    assert_eq!(
        problem(
            &at,
            std::slice::from_ref(&shielded),
            std::slice::from_ref(&apart)
        ),
        words
    );
    assert_eq!(
        problem(
            &at,
            std::slice::from_ref(&apart),
            std::slice::from_ref(&shielded)
        ),
        words
    );
    let same = Stated::SameMetal(SameMetal {
        members: v(&["M0", "M1"]),
        coverage: Coverage::Nothing,
    });
    assert_eq!(
        problem(&at, &[], std::slice::from_ref(&same)),
        format!("blk: {same}: M0 and M1 aren't a matched group of blk's, whose intent it serves")
    );
}

#[test]
fn single_cuts_name_nets_of_the_block_and_each_net_or_via_once() {
    let (package, tech) = (block(intents()), sky130());
    let placed = rows();
    let at = layout(&package, &tech, Some(&placed));
    let check = |before: &[Stated], statement: &Stated| {
        problem(&at, before, std::slice::from_ref(statement))
    };
    for (nets, words) in [
        (&["zz"][..], "blk has no net 'zz'"),
        (
            &["zz", "yy", "t"][..],
            "blk has no net 'yy'; blk has no net 'zz'",
        ),
    ] {
        let statement = single(nets, &[]);
        assert_eq!(check(&[], &statement), format!("blk: {statement}: {words}"));
    }
    let whole = single(&["t", "bias"], &[]);
    let again = single(&["bias", "vdd"], &[]);
    assert_eq!(
        check(std::slice::from_ref(&whole), &again),
        format!("blk: {again}: bias already keep single cuts, by {whole}")
    );
    // A net stated whole and by its vias, either first.
    let vias = single(&["bias"], &["v1"]);
    for (before, statement, whole, named) in [
        (whole.clone(), vias.clone(), whole.clone(), vias.clone()),
        (vias.clone(), whole.clone(), whole.clone(), vias.clone()),
    ] {
        assert_eq!(
            check(&[before], &statement),
            format!(
                "blk: {statement}: bias would keep single cuts at every connection, by {whole}, \
                 and at the vias that {named} names: state a net whole or by its vias, not both"
            )
        );
    }
    let other = single(&["bias"], &["v1", "v2"]);
    assert_eq!(
        check(std::slice::from_ref(&vias), &other),
        format!("blk: {other}: {vias} names v1 too")
    );
    // Equal statements are one.
    assert_eq!(check(std::slice::from_ref(&whole), &whole), "");
    assert_eq!(
        check(&[single(&["t"], &["v1"])], &single(&["bias"], &["v2"])),
        ""
    );
}

#[test]
fn two_cuts_cuts_modes_and_sides_are_stated_once() {
    let (package, tech) = (block(intents()), sky130());
    let placed = rows();
    let at = layout(&package, &tech, Some(&placed));
    let auto = mode(Mode::Auto);
    let heuristic = mode(Mode::Heuristic);
    assert_eq!(
        problem(
            &at,
            std::slice::from_ref(&auto),
            std::slice::from_ref(&heuristic)
        ),
        format!("blk: {heuristic}: the cuts' mode is stated already, by {auto}")
    );
    assert_eq!(
        problem(
            &at,
            std::slice::from_ref(&auto),
            std::slice::from_ref(&auto)
        ),
        ""
    );
    let first = two(&["v1", "v2"], Axis::X);
    let second = two(&["v2", "v3"], Axis::Y);
    assert_eq!(
        problem(
            &at,
            std::slice::from_ref(&first),
            std::slice::from_ref(&second)
        ),
        format!("blk: {second}: v2 already named, by {first}")
    );
    let one = single(&["bias"], &["v3"]);
    assert_eq!(
        problem(
            &at,
            std::slice::from_ref(&one),
            std::slice::from_ref(&second)
        ),
        format!("blk: {second}: v3 already named, by {one}")
    );
    let left = side("v1", "w1", "m1", None);
    let mut right = left.clone();
    if let Stated::Sided(s) = &mut right {
        s.relation = Relation::RightOf;
    }
    assert_eq!(
        problem(
            &at,
            std::slice::from_ref(&left),
            std::slice::from_ref(&right)
        ),
        format!("blk: {right}: the side is stated already, by {left}")
    );
    // Another shape, another layer: another side.
    assert_eq!(
        problem(
            &at,
            std::slice::from_ref(&left),
            &[side("v1", "w1", "m1", Some(0))]
        ),
        ""
    );
    assert_eq!(problem(&at, &[left], &[side("v1", "w1", "m2", None)]), "");
}

#[test]
fn matched_devices_least_enclosures_name_whole_groups_once() {
    let tech = sky130();
    let package = block(intents());
    let unplaced = layout(&package, &tech, None);
    for (devices, words) in [
        (
            &["M0"][..],
            "M0 is no matched transistor or resistor of blk",
        ),
        (
            &["M0", "R1"][..],
            "M0 and R1 are no matched transistor or resistor of blk",
        ),
        (
            &["M1"][..],
            "names M1 of the matched group M1, M2 but not M2, whose cuts are drawn alike: name \
             the group whole",
        ),
    ] {
        let statement = declined(devices, "w");
        assert_eq!(
            problem(&unplaced, &[], std::slice::from_ref(&statement)),
            format!("blk: {statement}: {words}")
        );
    }
    let every = declined(&[], "w");
    let pair = declined(&["M1", "M2"], "w");
    for (before, statement) in [(&every, &pair), (&pair, &every)] {
        assert_eq!(
            problem(
                &unplaced,
                std::slice::from_ref(before),
                std::slice::from_ref(statement)
            ),
            format!(
                "blk: {statement}: another statement of matched devices' least enclosures stands \
                 beside one of every matched device"
            )
        );
    }
    let again = declined(&["M1", "M2"], "v");
    assert_eq!(
        problem(
            &unplaced,
            std::slice::from_ref(&pair),
            std::slice::from_ref(&again)
        ),
        format!("blk: {again}: another statement names M1 and M2 too")
    );
    // One statement is itself, and not another beside it.
    assert_eq!(problem(&unplaced, &[], std::slice::from_ref(&pair)), "");
    assert_eq!(problem(&unplaced, &[], std::slice::from_ref(&every)), "");
    // A block of no matched transistor or resistor declines nothing.
    let plain = block(vec![symmetric("M1", "M2")]);
    assert_eq!(
        problem(
            &layout(&plain, &tech, None),
            &[],
            std::slice::from_ref(&every)
        ),
        format!(
            "blk: {every}: blk has no matched transistor or resistor, so there is nothing to \
             decline"
        )
    );
    // Nor a PDK that holds no figure for them.
    let mut pdk = descriptor();
    pdk.signoff
        .get_or_insert_default()
        .matched_cuts
        .get_or_insert_default()
        .answer = Some(pdk_rust_proto::ledare::matched_cuts::Answer::Unchecked(
        Box::new(pdk_rust_proto::ledare::Unchecked {
            reason: "a test's".to_string(),
            ..Default::default()
        }),
    ));
    let unchecked = Tech::new(pdk).expect("rules");
    assert_eq!(
        problem(
            &layout(&package, &unchecked, None),
            &[],
            std::slice::from_ref(&every)
        ),
        format!(
            "blk: {every}: sky130A holds no figure for a matched device's cuts, so there is \
             nothing to decline"
        )
    );
}

#[test]
fn unrelated_conductors_are_allowed_over_a_whole_group_that_asks_for_none() {
    let tech = sky130();
    let package = block(intents());
    let at = layout(&package, &tech, None);
    assert_eq!(problem(&at, &[], &[allowed(&["M2", "M1"])]), "");
    let part = allowed(&["M0", "M1"]);
    assert_eq!(
        problem(&at, &[], std::slice::from_ref(&part)),
        format!(
            "blk: {part}: its devices aren't all the members of one matched group of blk's that \
             asks for no unrelated conductors (those that do: M1/M2)"
        )
    );
    let plain = block(vec![matched(&["M1", "M2"], &[])]);
    assert_eq!(
        problem(
            &layout(&plain, &tech, None),
            &[],
            std::slice::from_ref(&part)
        ),
        format!(
            "blk: {part}: its devices aren't all the members of one matched group of blk's that \
             asks for no unrelated conductors (those that do: none)"
        )
    );
}

/// A parent, `top`, of the tests' block with `intents`: XC, one instance of
/// it, and X1, an instance of `outer`, which places another, X3.
fn parent(intents: Vec<Intent>) -> Package {
    let child = block(intents);
    let instance = |name: &str, module: &str| circuit_rust_proto::ledare::Instance {
        name: name.into(),
        module: module.into(),
        ..Default::default()
    };
    let placing = |name: &str, instances| Module {
        name: name.into(),
        body: Some(
            Netlist {
                instances,
                ..Default::default()
            }
            .into(),
        ),
        ..Default::default()
    };
    Package {
        modules: vec![
            placing("top", vec![instance("XC", "blk"), instance("X1", "outer")]),
            placing("outer", vec![instance("X3", "blk")]),
            child.modules[0].clone(),
        ],
        top: "top".into(),
        ..Default::default()
    }
}

#[test]
fn a_placed_blocks_group_is_named_whole_by_its_members_paths() {
    let tech = sky130();
    let package = parent(intents());
    let placed = rows();
    let at = layout(&package, &tech, Some(&placed));
    let same = |members: &[&str]| {
        Stated::SameMetal(SameMetal {
            members: v(members),
            coverage: Coverage::Nothing,
        })
    };
    // At any depth, in any order.
    assert_eq!(problem(&at, &[], &[allowed(&["XC/M2", "XC/M1"])]), "");
    assert_eq!(problem(&at, &[], &[allowed(&["X1/X3/M1", "X1/X3/M2"])]), "");
    assert_eq!(problem(&at, &[], &[same(&["XC/M1", "XC/M2"])]), "");
    // A waiver may be stated before the rows, as of the block's own.
    assert_eq!(
        problem(
            &layout(&package, &tech, None),
            &[],
            &[allowed(&["XC/M1", "XC/M2"])]
        ),
        ""
    );
    let mixed = allowed(&["XC/M1", "M1"]);
    assert_eq!(
        problem(&at, &[], std::slice::from_ref(&mixed)),
        format!(
            "top: {mixed}: names M1 by their names and XC/M1 by their paths, where a matched \
             group is one block's, the layout's own devices by their names or one placed \
             block's by their paths"
        )
    );
    for members in [&["XC/M0", "XC/M1"][..], &["XC/M1", "X1/X3/M2"][..]] {
        let part = allowed(members);
        assert_eq!(
            problem(&at, &[], std::slice::from_ref(&part)),
            format!(
                "top: {part}: its devices aren't all the members of one matched group of a \
                 block that the rows of cells place that asks for no unrelated conductors \
                 (those that do: XC:M1/M2, X1/X3:M1/M2)"
            )
        );
    }
    // A group that asks for no unrelated conductors alone serves no
    // statement of the same metal.
    let unrelated = parent(vec![matched(
        &["M1", "M2"],
        &[match_group::Geometry::NO_UNRELATED_CONDUCTORS],
    )]);
    let pair = same(&["XC/M1", "XC/M2"]);
    assert_eq!(
        problem(
            &layout(&unrelated, &tech, Some(&placed)),
            &[],
            std::slice::from_ref(&pair)
        ),
        format!(
            "top: {pair}: the group XC:M1/M2 doesn't ask for the same metal \
             (EqualMetalCoverage, which the moderate and precise presets include), the intent \
             that it serves"
        )
    );
    // A group of a MOSFET pair and a resistor asks for it, but the resistor
    // has no gate to hold.
    let with_resistor = parent(vec![matched(
        &["M1", "M2", "R1"],
        &[match_group::Geometry::EQUAL_METAL_COVERAGE],
    )]);
    let three = same(&["XC/M1", "XC/M2", "XC/R1"]);
    assert_eq!(
        problem(
            &layout(&with_resistor, &tech, Some(&placed)),
            &[],
            std::slice::from_ref(&three)
        ),
        format!("top: {three}: XC/R1 is not a MOSFET of a block that the rows of cells place")
    );
    // Its own block's devices stay its own: M1 isn't top's.
    let own = same(&["M1", "M2"]);
    assert_eq!(
        problem(&at, &[], std::slice::from_ref(&own)),
        format!("top: {own}: M1 and M2 are not MOSFETs of top")
    );
}

#[test]
fn relaxations_name_nets_and_layers_and_cover_each_line_once() {
    let (package, tech) = (block(intents()), sky130());
    let placed = rows();
    let at = layout(&package, &tech, Some(&placed));
    for (statement, words) in [
        (
            relaxed(Relaxed::LeastWidths, &["zz", "t", "yy"], &[], "w"),
            "blk has no net 'yy'; blk has no net 'zz'",
        ),
        (
            relaxed(Relaxed::LeastWidths, &[], &["poly", "via1"], "w"),
            "unknown layers poly, via1",
        ),
        (
            relaxed(Relaxed::LeastEndCaps, &["t"], &["m1"], "w"),
            "unknown layers m1",
        ),
        (
            relaxed(Relaxed::LeastEnclosures, &[], &["poly"], "w"),
            "unknown layers poly",
        ),
    ] {
        assert_eq!(
            problem(&at, &[], std::slice::from_ref(&statement)),
            format!("blk: {statement}: {words}")
        );
    }
    // Poly takes end pads and notch fills, and the rows' figures spaces.
    for statement in [
        relaxed(Relaxed::NoEndPads, &[], &["poly"], "w"),
        relaxed(Relaxed::NoNotchFill, &[], &["poly"], "w"),
        relaxed(Relaxed::LeastEndCaps, &["t"], &["poly"], "w"),
        relaxed(Relaxed::LeastSpaces, &["t"], &["m1"], "w"),
    ] {
        assert_eq!(problem(&at, &[], &[statement]), "");
    }
    let t_m3 = relaxed(Relaxed::LeastWidths, &["t"], &["m3"], "w");
    for (statement, whose, place) in [
        (
            relaxed(Relaxed::LeastWidths, &[], &["m3"], "v"),
            "t's",
            "m3",
        ),
        (
            relaxed(Relaxed::LeastWidths, &["bias", "t"], &[], "v"),
            "t's",
            "m3",
        ),
        (
            relaxed(Relaxed::LeastWidths, &["t"], &["m3", "m2"], "v"),
            "t's",
            "m3",
        ),
    ] {
        assert_eq!(
            problem(
                &at,
                std::slice::from_ref(&t_m3),
                std::slice::from_ref(&statement)
            ),
            format!("blk: {statement}: {t_m3} covers {whose} lines on {place} too")
        );
    }
    let every = relaxed(Relaxed::NoEndPads, &[], &[], "w");
    let all = relaxed(Relaxed::NoEndPads, &[], &[], "v");
    assert_eq!(
        problem(
            &at,
            std::slice::from_ref(&every),
            std::slice::from_ref(&all)
        ),
        format!("blk: {all}: {every} covers every net's lines on every layer too")
    );
    // Disjoint scopes, another kind, or an equal statement don't.
    for statement in [
        relaxed(Relaxed::LeastWidths, &["bias"], &["m3"], "v"),
        relaxed(Relaxed::LeastWidths, &["t"], &["m2"], "v"),
        relaxed(Relaxed::NoEndPads, &["t"], &["m3"], "v"),
        t_m3.clone(),
    ] {
        assert_eq!(problem(&at, std::slice::from_ref(&t_m3), &[statement]), "");
    }
    // Two `no_end_pads` that name vias cover the same lines only at a via
    // of both.
    let at_v1 = no_end_pads_at(&["t"], &["m3"], &["v1"], "w");
    assert_eq!(
        problem(
            &at,
            std::slice::from_ref(&at_v1),
            &[no_end_pads_at(&["t"], &["m3"], &["v2"], "v")]
        ),
        ""
    );
    let at_both = no_end_pads_at(&["t"], &["m3"], &["v1", "v2"], "v");
    assert_eq!(
        problem(
            &at,
            std::slice::from_ref(&at_v1),
            std::slice::from_ref(&at_both)
        ),
        format!("blk: {at_both}: {at_v1} covers t's lines on m3 too")
    );
    // One that names no via covers every via's.
    let whole = relaxed(Relaxed::NoEndPads, &["t"], &["m3"], "v");
    assert_eq!(
        problem(
            &at,
            std::slice::from_ref(&at_v1),
            std::slice::from_ref(&whole)
        ),
        format!("blk: {whole}: {at_v1} covers t's lines on m3 too")
    );
}

#[test]
fn mirror_images_keep_their_cuts_and_their_opt_outs_alike() {
    let (package, tech) = (block(intents()), sky130());
    let placed = rows();
    let at = layout(&package, &tech, Some(&placed));
    let one = single(&["i1"], &[]);
    assert_eq!(
        problem(&at, &[], std::slice::from_ref(&one)),
        format!(
            "blk: {one}: i1's image under the schematic's symmetry, i2, keeps two cuts: state it \
             too, as mirror images take their cuts alike"
        )
    );
    // Its image stated after it, in the same call, or before.
    assert_eq!(problem(&at, &[], &[one.clone(), single(&["i2"], &[])]), "");
    assert_eq!(
        problem(&at, &[single(&["i2"], &[])], std::slice::from_ref(&one)),
        ""
    );
    let vias = single(&["i2"], &["v1"]);
    assert_eq!(
        problem(&at, &[vias], std::slice::from_ref(&one)),
        format!(
            "blk: {one}: i1's image under the schematic's symmetry, i2, is stated by its vias: \
             state both whole or both by their vias, as mirror images take their cuts alike"
        )
    );
    // Without a symmetry, or where the pairs are no symmetry, a net has
    // no image.
    let loose = block(vec![]);
    assert_eq!(
        problem(
            &layout(&loose, &tech, None),
            &[],
            std::slice::from_ref(&one)
        ),
        ""
    );
    let broken = block(vec![symmetric("M1", "M1")]);
    assert_eq!(problem(&layout(&broken, &tech, None), &[], &[one]), "");
    let opt_out = relaxed(Relaxed::LeastWidths, &["o1"], &["m3"], "w");
    assert_eq!(
        problem(&at, &[], std::slice::from_ref(&opt_out)),
        format!("blk: {opt_out}: o1's mirror image o2 needs the same opt-out on the same layers")
    );
    let image = relaxed(Relaxed::LeastWidths, &["o2"], &["m3"], "w");
    assert_eq!(problem(&at, &[], &[opt_out.clone(), image]), "");
    for other in [
        relaxed(Relaxed::LeastWidths, &["o2"], &["m4"], "w"),
        relaxed(Relaxed::NoEndPads, &["o2"], &["m3"], "w"),
    ] {
        assert_eq!(
            problem(&at, &[], &[opt_out.clone(), other]),
            format!(
                "blk: {opt_out}: o1's mirror image o2 needs the same opt-out on the same layers"
            )
        );
    }
}

#[test]
fn the_images_checks_wait_for_every_statement_where_the_caller_defers_them() {
    // A procedural layout's host states a script's statements one call at
    // a time, a net's image after the net, and checks their images after
    // its run.
    let (package, tech) = (block(intents()), sky130());
    let placed = rows();
    let at = layout(&package, &tech, Some(&placed));
    let one = single(&["i1"], &[]);
    let opt_out = relaxed(Relaxed::LeastWidths, &["o1"], &["m3"], "w");
    for alone in [&one, &opt_out] {
        let given = [alone.clone()];
        assert_eq!(
            state_problem_but_images(&at, &Typed(&given), 0).expect("no failure"),
            None
        );
        assert!(
            stating_but_images(&at, Vec::new(), given.to_vec())
                .expect("no failure")
                .is_ok()
        );
        let refused = images_problem(&at, &Typed(&given)).expect("no failure");
        assert_eq!(refused, Some((0, problem(&at, &[], &given))));
    }
    // The statement that they refuse by its place, of all of them.
    let all = [
        spacing(&["a"], &["b"]),
        relaxed(Relaxed::LeastWidths, &["o2"], &["m3"], "w"),
        opt_out.clone(),
        relaxed(Relaxed::LeastWidths, &["o1"], &["m4"], "w"),
    ];
    let refused = images_problem(&at, &Typed(&all)).expect("no failure");
    assert_eq!(refused.map(|(k, _)| k), Some(3));
    // Its image after it, in a later call.
    let both = [
        opt_out,
        relaxed(Relaxed::LeastWidths, &["o2"], &["m3"], "w"),
    ];
    assert_eq!(
        images_problem(&at, &Typed(&both)).expect("no failure"),
        None
    );
    // Every other check is as `state_problem`'s.
    let shields = [shield("i1", "vss"), shield("i1", "vdd")];
    assert_eq!(
        state_problem_but_images(&at, &Typed(&shields), 1).expect("no failure"),
        state_problem(&at, &Typed(&shields), 1).expect("no failure")
    );
}

#[test]
fn the_vias_statements_come_before_a_lowering_draws_them() {
    let (package, tech) = (block(intents()), sky130());
    let placed = rows();
    let mut lowered = layout(&package, &tech, Some(&placed));
    lowered.bare = false;
    lowered.lowerings = 1;
    for (statement, what) in [
        (single(&["bias"], &["v1"]), "single cuts at vias"),
        (two(&["v1"], Axis::X), "the vias' cuts"),
        (mode(Mode::Heuristic), "the vias' cuts"),
        (side("v1", "w1", "m1", None), "the vias' pads' sides"),
    ] {
        assert_eq!(
            problem(&lowered, &[], &[shield("o1", "vss"), statement.clone()]),
            format!("blk: {statement}: state {what} before lowering the routing that draws them")
        );
    }
    // A net's single cuts whole, before a lowering or after.
    assert_eq!(problem(&lowered, &[], &[single(&["bias"], &[])]), "");
    lowered.lowerings = 0;
    assert_eq!(problem(&lowered, &[], &[two(&["v1"], Axis::X)]), "");
}

#[test]
fn the_typed_statements_compare_as_their_records() {
    let stated = [
        width(&["a"], 400, &["m3"]),
        width(&["b"], 400, &["m3"]),
        relaxed(Relaxed::LeastWidths, &["a"], &["m2"], "w"),
        spacing(&["a"], &["vss"]),
        shield("a", "vss"),
    ];
    let typed = Typed(&stated);
    assert_eq!(typed.count(), 5);
    assert_eq!(typed.kind(2), Some(Kind::Relaxation(Relaxed::LeastWidths)));
    assert_eq!(typed.kind(5), None);
    assert!(typed.identical(1, 1) && !typed.identical(0, 1));
    assert!(!typed.equal(0, 1).unwrap() && typed.equal(1, 1).unwrap());
    assert!(typed.same_layers(0, 1).unwrap() && !typed.same_layers(0, 2).unwrap());
    assert!(typed.holds(3, false, 4, false).unwrap() && typed.holds(3, true, 4, true).unwrap());
    assert!(!typed.holds(3, true, 4, false).unwrap());
    assert_eq!(typed.text(4).unwrap(), "shield(\"a\", by=\"vss\")");
    assert!(typed.text(5).is_err());
    assert_eq!(
        Kind::named("LeastSpaces"),
        Some(Kind::Relaxation(Relaxed::LeastSpaces))
    );
    assert_eq!(Kind::named("Stated"), None);
    assert_eq!(RowKind::named("capacitors"), Some(RowKind::Capacitors));
    assert_eq!(RowKind::named("passive"), None);
}

#[test]
fn stating_adds_each_statement_of_the_call_not_stated_already() {
    let (package, tech) = (block(intents()), sky130());
    let placed = rows();
    let at = layout(&package, &tech, Some(&placed));
    let stated =
        |before: Vec<Stated>, call: Vec<Stated>| stating(&at, before, call).expect("no failure");
    let first = spacing(&["t"], &["bias"]);
    let second = spacing(&["bias"], &["vdd"]);
    // None stated: those before as they are.
    assert_eq!(
        stated(vec![first.clone()], Vec::new()),
        Ok(vec![first.clone()])
    );
    // One stated already is stated once, after those before.
    assert_eq!(
        stated(
            vec![first.clone()],
            vec![second.clone(), first.clone(), second.clone()]
        ),
        Ok(vec![first.clone(), second.clone()])
    );
    // A refusal in the words of the check.
    let unknown = single(&["zz"], &[]);
    assert_eq!(
        stated(vec![first.clone()], vec![unknown.clone()]),
        Err(format!("blk: {unknown}: blk has no net 'zz'"))
    );
}

#[test]
fn what_the_check_raises_is_said_as_the_python_raised_it() {
    // Each of `Raised`'s, as the extension raises it (`raising`) and the
    // drawing step says it: a ValueError after its banner, the rules'
    // TechError among them; another class in a traceback, a KeyError's
    // words its key's repr (Sol's re-check of commit 3dfeab420).
    use crate::{Failure, Raised, Said};
    let said = |raised: Raised| raised.raising().said();
    let traceback = |class: &'static str, words: &str| Said::Traceback(class, words.to_string());
    assert_eq!(
        said(Raised::Missing(circuit::Missing("part 'M9'".into()))),
        traceback("KeyError", "'part \\'M9\\''")
    );
    assert_eq!(
        said(Raised::Unsupported(circuit::Unsupported(
            "device 'X9' has no kind".into()
        ))),
        Said::Refused("device 'X9' has no kind".into())
    );
    assert_eq!(
        said(Raised::Index("list index out of range")),
        traceback("IndexError", "list index out of range")
    );
    assert_eq!(
        said(Raised::Value(Failure::Type("t".into()))),
        traceback("TypeError", "t")
    );
    assert_eq!(
        said(Raised::Value(Failure::Value("v".into()))),
        Said::Refused("v".into())
    );
    assert_eq!(
        said(Raised::Value(Failure::Raised(Box::new(0)))),
        traceback("RuntimeError", "an exception of no Python's")
    );
    assert_eq!(
        said(Raised::Rules(tech::Error::Rules("no m9".into()))),
        Said::Refused("no m9".into())
    );
    for (error, class) in [
        (tech::Error::NoGrid, "ZeroDivisionError"),
        (tech::Error::Overflow, "OverflowError"),
        (tech::Error::NoStep, "IndexError"),
    ] {
        let words = error.to_string();
        assert_eq!(said(Raised::Rules(error)), traceback(class, &words));
    }
}

#[test]
fn a_clearances_rows_are_read_as_given() {
    // The old techniques_test.py's `ClearedRowsTest`, on its rows: the first
    // and last rows that a statement names, a refusal of its rows' kind, and
    // what the statement's own check would refuse, which `cleared_rows`
    // doesn't make: a row named twice, a blank name, which it names as no
    // row, and no rows, Python's IndexError. The words are the problem's
    // own; the wrapper wrote the statement's (`clear("", "pair")`) before
    // them.
    let placed = [
        row("top", "", RowKind::Taps),
        row("pair", "", RowKind::Transistors),
        row("bottom", "", RowKind::Taps),
        row("loads", "", RowKind::Resistors),
    ];
    let read = |rows: &[&str]| {
        let Stated::Cleared(statement) = cleared(rows) else {
            unreachable!()
        };
        cleared_rows(&statement, &placed)
    };
    assert_eq!(read(&["bottom", "pair"]), Ok(Ok((1, 2))));
    assert_eq!(
        read(&["loads"]),
        Ok(Err(
            "loads is a row of resistors; it keeps rows of transistors and taps clear".to_owned()
        ))
    );
    assert_eq!(read(&["pair", "pair"]), Ok(Ok((1, 1))));
    assert_eq!(
        read(&["", "pair"]),
        Ok(Err(
            "no row named ; the rows are top, pair, bottom, loads".to_owned()
        ))
    );
    assert_eq!(read(&[]), Err(NoRows));
    assert_eq!(NoRows::WORDS, "list index out of range");
}
