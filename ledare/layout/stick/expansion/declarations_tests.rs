// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the rows' declarations, on small diagrams of a block of the
//! tests' own: a differential pair M1 and M2 on a tail M0, their loads M3
//! and M4, two resistors R1 and R2, capacitors C1 and C2 on outp and outn,
//! each other's images under the pairs' nets, and C3 on mid, and instances
//! of child
//! blocks, two stages X1 and X2 and two arrays XP and XN, each read,
//! evaluated and resolved on gf180mcuD against expansion_test.proto's
//! parameters, unset.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use placement_rust_proto::ledare::rows as message;
use stick_frontend::{
    DescriptorPool, Device, DeviceKind, DynamicMessage, Facts, Pdk, PdkLayers, Port, Role, Schema,
    evaluate, read, resolve, switches,
};

use stick_frontend::variant::{Def, Variant};

use super::declarations;

const MESSAGE: &str = "ledare.stick_expansion_test.ExpansionTestParameters";

fn pool() -> Arc<DescriptorPool> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("EXPANSION_TEST_DESCRIPTORS").expect("EXPANSION_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("the descriptor set");
    Arc::new(DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap())
}

fn device(kind: DeviceKind, terminals: &[(&str, &str)]) -> Device {
    Device {
        kind,
        terminals: terminals
            .iter()
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .collect(),
    }
}

/// The tests' block's module, "blk", whose nets are its devices'
/// terminals'.
fn schematic(devices: &BTreeMap<String, Device>) -> circuit_rust_proto::ledare::Module {
    use circuit_rust_proto::ledare::{Module, Netlist, module};
    let nets: BTreeSet<String> = devices
        .values()
        .flat_map(|d| d.terminals.values().cloned())
        .collect();
    Module {
        name: "blk".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.into_iter().collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The tests' block, on gf180mcuD's metals.
fn facts() -> Facts {
    let nmos = |d, g, s| {
        device(
            DeviceKind::Mosfet,
            &[("d", d), ("g", g), ("s", s), ("b", "vss")],
        )
    };
    let pmos = |d, g| {
        device(
            DeviceKind::Mosfet,
            &[("d", d), ("g", g), ("s", "vdd"), ("b", "vdd")],
        )
    };
    let stage = |a, y| {
        device(
            DeviceKind::Instance,
            &[("a", a), ("y", y), ("vdd", "vdd"), ("vss", "vss")],
        )
    };
    let array = |top| device(DeviceKind::Instance, &[("top", top), ("vss", "vss")]);
    let devices: BTreeMap<String, Device> = [
        ("M0", nmos("tail", "bias", "vss")),
        ("M1", nmos("outn", "inp", "tail")),
        ("M2", nmos("outp", "inn", "tail")),
        ("M3", pmos("outn", "outn")),
        ("M4", pmos("outp", "outn")),
        (
            "R1",
            device(
                DeviceKind::Resistor,
                &[("a", "outp"), ("b", "mid"), ("body", "vss")],
            ),
        ),
        (
            "R2",
            device(
                DeviceKind::Resistor,
                &[("a", "mid"), ("b", "vss"), ("body", "vss")],
            ),
        ),
        (
            "C1",
            device(DeviceKind::Capacitor, &[("a", "outp"), ("b", "vss")]),
        ),
        (
            "C2",
            device(DeviceKind::Capacitor, &[("a", "outn"), ("b", "vss")]),
        ),
        (
            "C3",
            device(DeviceKind::Capacitor, &[("a", "mid"), ("b", "vss")]),
        ),
        ("X1", stage("inp", "mid")),
        ("X2", stage("mid", "outp")),
        ("XP", array("outp")),
        ("XN", array("outn")),
    ]
    .into_iter()
    .map(|(name, device)| (name.to_string(), device))
    .collect();
    let module = schematic(&devices);
    let port = |role| Port { role };
    let ports = [("vdd", port(Role::Supply)), ("vss", port(Role::Ground))]
        .into_iter()
        .map(|(name, port)| (name.to_string(), port))
        .collect();
    let images = [
        ("inn", "inp"),
        ("inp", "inn"),
        ("outn", "outp"),
        ("outp", "outn"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect();
    let metals: Vec<String> = ["m1", "m2", "m3", "m4", "m5"].map(String::from).to_vec();
    let mut layers: BTreeSet<String> = metals.iter().cloned().collect();
    layers.extend(["diff", "poly"].map(String::from));
    Facts {
        module,
        devices,
        ports,
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images,
        pdk: PdkLayers {
            layers,
            metals,
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    }
}

fn messages(diagnostics: Vec<stick_frontend::Diagnostic>) -> Vec<String> {
    diagnostics.into_iter().map(|d| d.message).collect()
}

/// The diagram `text` resolved, or the messages of its diagnostics, of
/// reading or checking.
fn resolved(text: &str) -> Result<Variant, Vec<String>> {
    let pool = pool();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
    let document = read(text, &schema).map_err(messages)?;
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
    let switches = switches(&document, &parameters, pdk);
    resolve(&document, &switches, &values, &facts()).map_err(messages)
}

/// The declarations of the diagram `text`, named `test.stk`, or the
/// messages of its diagnostics, of reading, checking or the expansion.
fn expanded(text: &str) -> Result<message::Declarations, Vec<String>> {
    declarations(&resolved(text)?, "test.stk", text).map_err(messages)
}

/// The thing of `variant` labelled `label`.
fn labelled(variant: &Variant, label: &str) -> usize {
    variant
        .things
        .iter()
        .position(|thing| thing.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("nothing is labelled {label}"))
}

/// A frame of `rows`, the lines of its `rows` list, whose bands are
/// `bands`, and its `extra` keywords after them.
fn frame(label: &str, bands: &str, rows: &str, extra: &str) -> String {
    format!(
        "        {label}frame(
            columns = [
                left_end({bands}),
                right_end({bands}),
            ],
            rows = [
{rows}            ],
{extra}        ),
"
    )
}

/// A layout of `frames`, with `rest` after them.
fn layout(frames: &[String], rest: &str) -> String {
    format!(
        "layout(\n    frames = [\n{}    ],\n{rest})\n",
        frames.concat()
    )
}

fn value(found: &message::Value) -> rows::text::Value {
    rows::messages::value_of(Some(found))
}

fn transistors(row: &message::DeclaredRow) -> &message::Transistors {
    match &row.row {
        Some(message::declared_row::Row::Transistors(t)) => t,
        other => panic!("{other:?} is no row of transistors"),
    }
}

fn taps(row: &message::DeclaredRow) -> &message::Taps {
    match &row.row {
        Some(message::declared_row::Row::Taps(t)) => t,
        other => panic!("{other:?} is no row of taps"),
    }
}

fn gaps(found: &[message::StatedGap]) -> Vec<String> {
    use message::stated_gap::Gap as G;
    found
        .iter()
        .map(|gap| match &gap.gap {
            Some(G::Nm(nm)) => format!("{nm}"),
            Some(G::AtLeast(nm)) => format!("at_least({nm})"),
            other => format!("{other:?}"),
        })
        .collect()
}

/// The rows of a frame, of every kind, as Python's `place_rows` declares
/// them: one frame of no name, tracks left out.
fn rows() -> String {
    layout(
        &[frame(
            "",
            "top, load, pair, chain, body, cap, bottom",
            "                top := rail(net(\"vdd\"), contact_rows = 2, width = 480),
                load := row(\"M3 ~ M4\", sd = \"down\", dummies = 1, butted = True),
                t := track(wire(net(\"outn\"), contacts(load), contacts(pair))),
                pair := row(\"M1 M0 | M0 M2\", sd = \"up\"),
                chain := resistors(\"R1 R2\", body := rail(net(\"vss\")), tap = \"down\", turned = [part(\"R2\")]),
                cap := capacitors(\"C1\", contacts = \"left\"),
                bottom := rail(net(\"vss\")),
",
            "",
        )],
        "",
    )
}

#[test]
fn a_frame_is_place_rows_rows_from_the_top_down() {
    let found = expanded(&rows()).unwrap();
    assert_eq!(found.frames.len(), 1);
    let frame = &found.frames[0];
    assert_eq!(frame.name, "");
    assert!(frame.gaps.is_empty());
    assert!(found.gaps.is_empty());
    assert!(found.align.as_option().is_none());
    assert_eq!(frame.rows.len(), 6, "the track is no row");

    let top = taps(&frame.rows[0]);
    assert_eq!((top.name.as_str(), top.net.as_str()), ("top", "vdd"));
    assert_eq!(value(&top.rail_width), 480.into());
    assert_eq!(value(&top.contact_rows), 2.into());
    assert_eq!(value(&top.width), rows::text::Value::None);
    assert_eq!(top.source.as_deref(), Some("test.stk:9"));

    let load = transistors(&frame.rows[1]);
    assert_eq!(load.name, "load");
    assert_eq!(load.left, ["M3", "M4"]);
    assert!(load.right.as_option().is_none());
    assert_eq!(load.marks, ["~"]);
    assert_eq!(value(&load.sd), "down".into());
    assert_eq!(value(&load.dummies), 1.into());
    assert_eq!(value(&load.butted), true.into());
    assert_eq!(load.source.as_deref(), Some("test.stk:10"));

    let pair = transistors(&frame.rows[2]);
    assert_eq!(pair.left, ["M1", "M0"]);
    assert_eq!(pair.right.as_option().unwrap().names, ["M0", "M2"]);
    assert!(pair.marks.is_empty());
    assert_eq!(value(&pair.dummies), 0.into());
    assert_eq!(value(&pair.butted), false.into());
    assert_eq!(pair.source.as_deref(), Some("test.stk:12"));

    let Some(message::declared_row::Row::Resistors(chain)) = &frame.rows[3].row else {
        panic!("{:?} is no row of resistors", frame.rows[3]);
    };
    assert_eq!(chain.left, ["R1", "R2"]);
    assert_eq!(value(&chain.name), "chain".into());
    assert_eq!(value(&chain.tap), "down".into());
    assert_eq!(
        value(&chain.flipped),
        rows::text::Value::Tuple(vec!["R2".into()])
    );
    assert_eq!(chain.flipped_names, ["R2"]);
    assert_eq!(chain.source.as_deref(), Some("test.stk:13"));

    let Some(message::declared_row::Row::Capacitors(cap)) = &frame.rows[4].row else {
        panic!("{:?} is no row of a capacitor", frame.rows[4]);
    };
    assert_eq!(cap.names, ["C1"]);
    assert_eq!(value(&cap.name), "cap".into());
    assert_eq!(value(&cap.contacts), "left".into());
    assert_eq!(cap.source.as_deref(), Some("test.stk:14"));

    let bottom = taps(&frame.rows[5]);
    assert_eq!(value(&bottom.rail_width), rows::text::Value::None);
    assert_eq!(value(&bottom.contact_rows), 1.into());
}

#[test]
fn a_dict_of_half_turns_declares_what_a_list_does() {
    let declared = |turned: &str| {
        let text = layout(
            &[frame(
                "",
                "chain, body",
                &format!(
                    "                chain := resistors(\"R1 R2\", body := rail(net(\"vss\")), tap = \
                     \"down\", turned = {turned}),\n"
                ),
                "",
            )],
            "",
        );
        expanded(&text).unwrap()
    };
    let listed = declared("[part(\"R2\"), part(\"R1\")]");
    let Some(message::declared_row::Row::Resistors(chain)) = &listed.frames[0].rows[0].row else {
        panic!("{:?} is no row of resistors", listed.frames[0].rows[0]);
    };
    assert_eq!(chain.flipped_names, ["R2", "R1"], "in the order written");
    assert_eq!(declared("{part(\"R2\"): 180, part(\"R1\"): 180}"), listed);
}

fn instances(row: &message::DeclaredRow) -> &message::Instances {
    match &row.row {
        Some(message::declared_row::Row::Instances(i)) => i,
        other => panic!("{other:?} is no row of cells"),
    }
}

#[test]
fn a_row_of_cells_declares_its_instances_halves_mirrors_and_turns() {
    let text = layout(
        &[frame(
            "",
            "stages, arrays",
            "                stages := cells(
                    \"X1 X2\",
                    turned = {part(\"X2\"): 90},
                    above = [t := track(wire(net(\"mid\"), contacts(stages)))],
                ),
                arrays := cells(\"XP | XN\", mirrored = [part(\"XP\")], turned = [part(\"XN\"), part(\"XP\")]),
",
            "",
        )],
        "",
    );
    let found = expanded(&text).unwrap();
    let frame = &found.frames[0];
    assert_eq!(frame.rows.len(), 2, "a row of cells' own track is no row");
    let turns = |row: &message::Instances| -> Vec<(String, i64)> {
        row.turned
            .iter()
            .map(|t| (t.instance.clone(), t.degrees))
            .collect()
    };

    let stages = instances(&frame.rows[0]);
    assert_eq!(value(&stages.name), "stages".into());
    assert_eq!(stages.left, ["X1", "X2"]);
    assert!(stages.right.as_option().is_none(), "no axis");
    assert!(stages.mirrored.is_empty());
    assert_eq!(turns(stages), [("X2".to_string(), 90)]);
    assert_eq!(stages.source.as_deref(), Some("test.stk:9"));

    let arrays = instances(&frame.rows[1]);
    assert_eq!(arrays.left, ["XP"]);
    assert_eq!(arrays.right.as_option().unwrap().names, ["XN"]);
    assert_eq!(arrays.mirrored, ["XP"]);
    assert_eq!(
        turns(arrays),
        [("XN".to_string(), 180), ("XP".to_string(), 180)],
        "a list turns each a half, in the order written"
    );
    assert_eq!(arrays.source.as_deref(), Some("test.stk:14"));
}

/// A row of cells' statements: each `meet` is the layout's `Meet`, in the
/// order written, its sets their rows' labels, halves and nets, its source
/// its line; each `exclude_fill` the layout's `FillGroup`, the instances of
/// its rows of cells.
#[test]
fn a_meet_and_an_exclude_fill_are_the_layouts_and_the_other_statements_declare_nothing() {
    let cells = frame(
        "",
        "stages, arrays",
        "                stages := cells(\"X1 X2\"),
                arrays := cells(\"XP | XN\", mirrored = [part(\"XP\")]),
",
        "",
    );
    let plain = expanded(&layout(std::slice::from_ref(&cells), "")).unwrap();
    assert!(plain.meets.is_empty());
    let stated = expanded(&layout(
        std::slice::from_ref(&cells),
        "    statements = [
        exclude_fill(arrays, why = \"the arrays keep the fill out\"),
    ],
",
    ))
    .unwrap();
    let groups: Vec<Vec<String>> = stated
        .fill_groups
        .iter()
        .map(|g| g.instances.clone())
        .collect();
    assert_eq!(groups, [["XP", "XN"].map(String::from).to_vec()]);
    let mut ungrouped = stated.clone();
    ungrouped.fill_groups.clear();
    assert_eq!(plain, ungrouped);
    let met = expanded(&layout(
        &[cells],
        "    statements = [
        exact_gap(stages, arrays, 0),
        meet(contact_set(stages, net(\"outp\")), contact_set(left(arrays), net(\"outp\"))),
        meet(contact_set(stages, net(\"vss\")), contact_set(right(arrays), net(\"vss\"))),
    ],
",
    ))
    .unwrap();
    let pins = |p: &message::PinSet| (p.row.clone(), p.half.as_known(), p.net.clone());
    let found: Vec<_> = met
        .meets
        .iter()
        .map(|m| {
            (
                pins(m.a.as_option().unwrap()),
                pins(m.b.as_option().unwrap()),
                m.source.clone(),
            )
        })
        .collect();
    let whole = Some(message::pin_set::Half::WHOLE);
    assert_eq!(
        found,
        [
            (
                ("stages".to_string(), whole, "outp".to_string()),
                (
                    "arrays".to_string(),
                    Some(message::pin_set::Half::LEFT),
                    "outp".to_string()
                ),
                Some("test.stk:16".to_string()),
            ),
            (
                ("stages".to_string(), whole, "vss".to_string()),
                (
                    "arrays".to_string(),
                    Some(message::pin_set::Half::RIGHT),
                    "vss".to_string()
                ),
                Some("test.stk:17".to_string()),
            ),
        ]
    );
    // The rest is the declarations without the meets.
    let mut without = met.clone();
    without.meets.clear();
    let gapped = expanded(&layout(
        &[frame(
            "",
            "stages, arrays",
            "                stages := cells(\"X1 X2\"),
                arrays := cells(\"XP | XN\", mirrored = [part(\"XP\")]),
",
            "",
        )],
        "    statements = [
        exact_gap(stages, arrays, 0),
    ],
",
    ))
    .unwrap();
    assert_eq!(without, gapped);
}

#[test]
fn a_capacitors_contacts_stand_on_the_side_that_it_states() {
    for side in ["left", "right"] {
        let text = layout(
            &[frame(
                "",
                "top, cap, bottom",
                &format!(
                    "                top := rail(net(\"vdd\")),
                cap := capacitors(\"C1\", contacts = \"{side}\"),
                bottom := rail(net(\"vss\")),
"
                ),
                "",
            )],
            "",
        );
        let found = expanded(&text).unwrap();
        let Some(message::declared_row::Row::Capacitors(cap)) = &found.frames[0].rows[1].row else {
            panic!("{:?} is no row of a capacitor", found.frames[0].rows[1]);
        };
        assert_eq!(value(&cap.contacts), side.into());
    }
}

#[test]
fn a_ring_is_named_by_its_top_rail_and_states_what_it_surrounds() {
    let text = layout(
        &[frame(
            "",
            "outer_top, top, pair, bottom, outer_bottom",
            "                outer_top := rail(net(\"vdd\")),
                top := rail(net(\"vss\")),
                pair := row(\"M1 | M2\", sd = \"up\"),
                bottom := rail(net(\"vss\"), ring = top),
                outer_bottom := rail(net(\"vdd\"), ring = outer_top),
",
            "",
        )],
        "",
    );
    let found = expanded(&text).unwrap();
    let rings: Vec<(String, String, String)> = found.frames[0]
        .rows
        .iter()
        .filter(|row| matches!(row.row, Some(message::declared_row::Row::Taps(_))))
        .map(|row| {
            let t = taps(row);
            (t.name.clone(), t.ring.clone(), t.around.clone())
        })
        .collect();
    let ring = |name: &str, ring: &str, around: &str| {
        (name.to_string(), ring.to_string(), around.to_string())
    };
    assert_eq!(
        rings,
        [
            ring("outer_top", "outer_top", "top"),
            ring("top", "top", ""),
            ring("bottom", "top", ""),
            ring("outer_bottom", "outer_top", "top"),
        ]
    );
}

#[test]
fn a_frames_gaps_are_auto_but_those_stated() {
    let text = layout(
        &[frame(
            "",
            "top, pair, load, bottom",
            "                top := rail(net(\"vss\")),
                pair := row(\"M1 | M2\", sd = \"up\"),
                t := track(wire(net(\"outn\"), contacts(pair), contacts(load))),
                load := row(\"M3 M4\", sd = \"down\"),
                bottom := rail(net(\"vdd\")),
",
            "",
        )],
        "    statements = [
        least_gap(pair, load, 240),
        exact_gap(bottom, load, 120),
        least_gap(top, pair, p().gap),
    ],
",
    );
    let found = expanded(&text).unwrap();
    assert_eq!(
        gaps(&found.frames[0].gaps),
        ["at_least(0)", "at_least(240)", "120"],
        "the track is no row, and a gap of no length doesn't exist"
    );
}

/// Two frames, `core` and `side`, side by side, with `rest` after them.
fn two_frames(core: &str, rest: &str) -> String {
    layout(
        &[
            frame(
                core,
                "top, pair, ground",
                "                top := rail(net(\"vdd\")),
                pair := row(\"M1 M0 | M0 M2\", sd = \"up\"),
                ground := rail(net(\"vss\")),
",
                "",
            ),
            frame(
                if core.is_empty() { "" } else { "side := " },
                "load, chain, body",
                "                load := row(\"M3 M4\", sd = \"down\"),
                chain := resistors(\"R1 R2\", body := rail(net(\"vss\")), tap = \"down\"),
",
                "",
            ),
        ],
        rest,
    )
}

#[test]
fn frames_are_place_frames_named_by_their_labels() {
    let text = two_frames(
        "core := ",
        "    align = \"bottom\",
    statements = [least_gap(core, side, 500)],
",
    );
    let found = expanded(&text).unwrap();
    let names: Vec<&str> = found.frames.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["core", "side"]);
    assert_eq!(gaps(&found.gaps), ["at_least(500)"]);
    assert_eq!(value(found.align.as_option().unwrap()), "bottom".into());
}

#[test]
fn frames_strapped_at_their_rails_stand_level_at_them() {
    let text = two_frames(
        "",
        "    straps = [strap(net(\"vss\"), ground, body, layer = \"m2\")],\n",
    );
    let found = expanded(&text).unwrap();
    assert!(found.gaps.is_empty());
    let names: Vec<&str> = found.frames.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        ["top", "load"],
        "a frame that no statement names has no label, and is named by its top band's"
    );
    assert_eq!(
        value(found.align.as_option().unwrap()),
        rows::text::Value::Tuple(vec!["ground".into(), "chain".into()]),
        "a row of resistors' body stands for its row"
    );
}

#[test]
fn frames_side_by_side_need_an_alignment() {
    let errors = expanded(&two_frames("", "")).unwrap_err();
    assert_eq!(
        errors,
        [
            "frames side by side stand level as `align` says, or at the rails that the layout's \
             straps join across them, one rail of each frame, and these have neither",
        ]
    );
}

#[test]
fn a_gap_at_a_row_of_resistors_body_is_the_rows() {
    let text = layout(
        &[frame(
            "",
            "pair, chain, body, bottom",
            "                pair := row(\"M1 | M2\", sd = \"up\"),
                chain := resistors(\"R1 R2\", body := rail(net(\"vss\")), tap = \"down\"),
                bottom := rail(net(\"vdd\")),
",
            "",
        )],
        "    statements = [
        exact_gap(body, bottom, 300),
        exact_gap(pair, chain, 200),
    ],
",
    );
    let found = expanded(&text).unwrap();
    assert_eq!(
        found.frames[0].rows.len(),
        3,
        "the body is no row of its own"
    );
    assert_eq!(gaps(&found.frames[0].gaps), ["200", "300"]);
}

#[test]
fn a_gap_is_stated_once() {
    let text = layout(
        &[frame(
            "",
            "top, pair",
            "                top := rail(net(\"vss\")),
                pair := row(\"M1 | M2\", sd = \"up\"),
",
            "",
        )],
        "    statements = [
        least_gap(top, pair, 0),
        exact_gap(pair, top, 100),
    ],
",
    );
    assert_eq!(
        expanded(&text).unwrap_err(),
        ["the gap between `pair` and `top` is stated twice"]
    );
}

#[test]
fn a_frame_without_a_label_is_named_by_its_top_labelled_band() {
    // A frame labelled as another frame's would be named: the label can't
    // be a band's, as a label labels one thing.
    let frames = [
        frame(
            "frame2 := ",
            "a",
            "                a := rail(net(\"vss\")),\n",
            "",
        ),
        frame(
            "middle := ",
            "b",
            "                b := rail(net(\"vss\")),\n",
            "",
        ),
        frame("", "c", "                c := rail(net(\"vss\")),\n", ""),
    ];
    let text = layout(
        &frames,
        "    straps = [
        strap(net(\"vss\"), a, b, layer = \"m2\"),
        strap(net(\"vss\"), b, c, layer = \"m2\"),
    ],
    statements = [least_gap(frame2, middle, 100)],
",
    );
    let found = expanded(&text).unwrap();
    let names: Vec<&str> = found.frames.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["frame2", "middle", "c"]);
}

#[test]
fn a_frame_without_a_name_or_of_anothers_is_refused() {
    let text = two_frames(
        "",
        "    straps = [strap(net(\"vss\"), ground, body, layer = \"m2\")],\n",
    );
    let mut variant = resolved(&text).unwrap();
    // As no resolved variant has them: the second frame's bands without
    // labels, then the first frame labelled as the second's top band.
    for label in ["load", "chain"] {
        let k = labelled(&variant, label);
        variant.things[k].label = None;
    }
    assert_eq!(
        declarations(&variant, "test.stk", &text).map_err(messages),
        Err(vec![
            "this frame has no label, nor a band with one, which frames side by side are named by"
                .to_string()
        ])
    );
    let mut variant = resolved(&text).unwrap();
    let first = variant.frames[0].index();
    variant.things[first].label = Some("load".to_string());
    assert_eq!(
        declarations(&variant, "test.stk", &text).map_err(messages),
        Err(vec![
            "this frame is named \"load\", as a frame before it is".to_string()
        ])
    );
}

/// Four frames of a rail each, `a` to `d`, with `rest` after them.
fn four_frames(rest: &str) -> String {
    let frames: Vec<String> = ["a", "b", "c", "d"]
        .iter()
        .map(|rail| {
            frame(
                "",
                rail,
                &format!("                {rail} := rail(net(\"vss\")),\n"),
                "",
            )
        })
        .collect();
    layout(&frames, rest)
}

#[test]
fn frames_stand_level_at_one_group_of_strapped_rails() {
    let chained = four_frames(
        "    straps = [
        strap(net(\"vss\"), a, b, layer = \"m2\"),
        strap(net(\"vss\"), c, d, layer = \"m2\"),
        strap(net(\"vss\"), b, c, layer = \"m2\"),
    ],
",
    );
    let found = expanded(&chained).unwrap();
    assert_eq!(
        value(found.align.as_option().unwrap()),
        rows::text::Value::Tuple(vec!["a".into(), "b".into(), "c".into(), "d".into()]),
        "rails joined through each other are one group"
    );
    let apart = four_frames(
        "    straps = [
        strap(net(\"vss\"), a, b, layer = \"m2\"),
        strap(net(\"vss\"), c, d, layer = \"m2\"),
    ],
",
    );
    assert_eq!(
        expanded(&apart).unwrap_err(),
        [
            "this strap joins rails apart from those that a strap before it joins across the \
             frames: frames side by side stand level at one rail of each, which the layout's \
             straps between rails join as one group"
        ]
    );
    let some = four_frames(
        "    straps = [
        strap(net(\"vss\"), a, b, layer = \"m2\"),
        strap(net(\"vss\"), b, c, layer = \"m2\"),
    ],
",
    );
    assert_eq!(
        expanded(&some).unwrap_err(),
        [
            "the layout's straps join the rails of `a`, `b`, `c` across the frames, which isn't \
             one rail of each frame, as frames side by side stand level at one rail of each"
        ]
    );
}

#[test]
fn a_bodys_tap_options_are_refused_rather_than_dropped() {
    let mut variant = resolved(&rows()).unwrap();
    // As the front end refuses them, no resolved variant has them.
    let body = labelled(&variant, "body");
    let Def::Rail(rail) = &mut variant.things[body].def else {
        panic!("`body` is no rail");
    };
    rail.contact_rows = 2;
    assert_eq!(
        declarations(&variant, "test.stk", &rows()).map_err(messages),
        Err(vec![
            "a row of resistors' body states none of a tap row's options, `contact_rows`, \
             `width` and `ring`, as the row draws its own tap"
                .to_string()
        ])
    );
}

#[test]
fn exclude_fill_of_passive_rows_and_cells_writes_their_fill_groups() {
    let body = frame(
        "",
        "arrays, chain, body, cap",
        "                arrays := cells(\"XP | XN\", mirrored = [part(\"XP\")]),
                chain := resistors(\"R1 R2\", body := rail(net(\"vss\")), tap = \"down\"),
                cap := capacitors(\"C1\", contacts = \"left\"),
",
        "",
    );
    let plain = expanded(&layout(std::slice::from_ref(&body), "")).unwrap();
    assert!(plain.fill_groups.is_empty());

    let passives_only = expanded(&layout(
        std::slice::from_ref(&body),
        "    statements = [
        exclude_fill(chain, cap, why = \"passive rows alone\"),
    ],
",
    ))
    .unwrap();
    let groups: Vec<(Vec<&str>, Vec<&str>)> = passives_only
        .fill_groups
        .iter()
        .map(|g| {
            (
                g.instances.iter().map(String::as_str).collect(),
                g.rows.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(groups, [(vec![], vec!["chain", "cap"])]);
    assert!(
        passives_only.fill_groups[0]
            .source
            .as_deref()
            .is_some_and(|s| s.starts_with("test.stk:")),
        "{:?}",
        passives_only.fill_groups[0].source
    );

    let mixed = expanded(&layout(
        &[body],
        "    statements = [
        exclude_fill(arrays, chain, cap, why = \"cells and passives together\"),
    ],
",
    ))
    .unwrap();
    let groups: Vec<(Vec<&str>, Vec<&str>)> = mixed
        .fill_groups
        .iter()
        .map(|g| {
            (
                g.instances.iter().map(String::as_str).collect(),
                g.rows.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(groups, [(vec!["XP", "XN"], vec!["chain", "cap"])]);
    assert!(
        mixed.fill_groups[0]
            .source
            .as_deref()
            .is_some_and(|s| s.starts_with("test.stk:")),
        "{:?}",
        mixed.fill_groups[0].source
    );
    let mut ungrouped = mixed.clone();
    ungrouped.fill_groups.clear();
    assert_eq!(plain, ungrouped);
}

#[test]
fn a_subcells_row_in_exclude_fill_keeps_mains_members() {
    // A cells-only `exclude_fill` naming a subcell's row beside a row of
    // instances writes only the instances row's members, matching pre-existing
    // behaviour where a subcell's row has an empty pattern.
    let stage = |a, y| {
        device(
            DeviceKind::Instance,
            &[("a", a), ("y", y), ("vdd", "vdd"), ("vss", "vss")],
        )
    };
    let array = |top| device(DeviceKind::Instance, &[("top", top), ("vss", "vss")]);
    let devices: BTreeMap<String, Device> = [
        ("X1", stage("bias", "mid")),
        ("XP", array("outp")),
        ("XN", array("outn")),
    ]
    .map(|(n, d)| (n.to_string(), d))
    .into();
    let module = schematic(&devices);
    let port = |role| Port { role };
    let ports: BTreeMap<String, Port> = [
        ("bias", port(Role::Bias)),
        ("mid", port(Role::Signal)),
        ("outp", port(Role::Signal)),
        ("outn", port(Role::Signal)),
        ("vdd", port(Role::Supply)),
        ("vss", port(Role::Ground)),
    ]
    .map(|(n, p)| (n.to_string(), p))
    .into();
    let mut pdk_layers = PdkLayers::default();
    pdk_layers.metals = ["m1", "m2", "m3", "m4", "m5"].map(String::from).to_vec();
    pdk_layers.layers = pdk_layers.metals.iter().cloned().collect();
    let subcell_facts = Facts {
        module,
        devices,
        ports,
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: BTreeMap::new(),
        pdk: pdk_layers,
        cut: false,
        diode_bodies: BTreeMap::new(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };

    let diagram = |statement: &str| {
        format!(
            "def child():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(one),
                    right_end(one),
                ],
                rows = [
                    one := cell(part(\"X1\")),
                ],
            ),
        ],
        interface = interface(
            exports = [
                forward(port(\"X1.a\")),
                forward(port(\"X1.y\")),
                forward(port(\"X1.vdd\")),
                forward(port(\"X1.vss\")),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(f, arrays),
                right_end(f, arrays),
            ],
            rows = [
                f := cell(child()),
                arrays := cells(\"XP | XN\", mirrored = [part(\"XP\")]),
            ],
        ),
    ],
    statements = [
        {statement},
    ],
)
"
        )
    };
    let resolve_subcell = |text: &str| -> Variant {
        let pool = pool();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
        let document = read(text, &schema).unwrap();
        let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let switches = switches(&document, &parameters, pdk);
        resolve(&document, &switches, &values, &subcell_facts).unwrap()
    };

    let both_text = diagram("exclude_fill(f, arrays, why = \"subcell and instances\")");
    let both_variant = resolve_subcell(&both_text);
    let both_decls = declarations(&both_variant, "test.stk", &both_text).unwrap();
    let groups: Vec<Vec<&str>> = both_decls
        .fill_groups
        .iter()
        .map(|g| g.instances.iter().map(String::as_str).collect())
        .collect();
    assert_eq!(groups, [vec!["XP", "XN"]]);

    let subcell_only_text = diagram("exclude_fill(f, why = \"subcell alone\")");
    let subcell_only_variant = resolve_subcell(&subcell_only_text);
    let subcell_only_decls =
        declarations(&subcell_only_variant, "test.stk", &subcell_only_text).unwrap();
    let groups: Vec<Vec<&str>> = subcell_only_decls
        .fill_groups
        .iter()
        .map(|g| g.instances.iter().map(String::as_str).collect())
        .collect();
    assert_eq!(groups, [Vec::<&str>::new()]);
}

#[test]
fn an_unexpected_row_kind_in_exclude_fill_is_refused() {
    let text = layout(
        &[frame(
            "",
            "cap, ground",
            "                cap := capacitors(\"C1\", contacts = \"left\"),
                ground := rail(net(\"vss\")),
",
            "",
        )],
        "    statements = [
        exclude_fill(cap, why = \"capacitor\"),
    ],
",
    );
    let mut variant = resolved(&text).unwrap();
    let ground = stick_frontend::Id(labelled(&variant, "ground") as u32);
    let stick_frontend::variant::StatementKind::ExcludeFill { rows } =
        &mut variant.statements[0].kind
    else {
        panic!("expected ExcludeFill");
    };
    rows.push(ground);
    assert_eq!(
        declarations(&variant, "test.stk", &text).map_err(messages),
        Err(vec![
            "`exclude_fill` names `ground`, a `rail`: the statement takes rows of cells, \
             resistors, capacitors or capacitor units alone, a fault of Ledare's"
                .to_string()
        ])
    );
}

/// The row images of each frame of the diagram `text`, as `(a, b,
/// across)`.
fn images(text: &str) -> Vec<Vec<(u32, u32, bool)>> {
    expanded(text)
        .unwrap()
        .frames
        .iter()
        .map(|frame| {
            frame
                .images
                .iter()
                .map(|image| (image.a, image.b, image.across))
                .collect()
        })
        .collect()
}

/// A layout of one frame of `rows`, `bands` its bands, under `symmetry`.
fn under(bands: &str, rows: &str, symmetry: &str) -> String {
    layout(
        &[frame(
            "",
            bands,
            rows,
            &format!("            symmetry = [{symmetry}],\n"),
        )],
        "",
    )
}

const CAPS: &str = "                c1 := capacitors(\"C1\", contacts = \"right\"),
                tie := rail(net(\"vss\")),
                c2 := capacitors(\"C2\", contacts = \"right\"),
";

#[test]
fn a_mirror_y_makes_two_rows_of_a_capacitor_at_mirrored_places_images() {
    assert_eq!(
        images(&under("c1, tie, c2", CAPS, "mirror_y(nets = schematic())")),
        [[(0, 2, false)]]
    );
    // Rows of transistors between them are no images that the
    // declarations write.
    let text = under(
        "c1, upper, ground, lower, c2",
        "                c1 := capacitors(\"C1\", contacts = \"right\"),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(net(\"vss\")),
                lower := row(\"M2\", sd = \"down\"),
                c2 := capacitors(\"C2\", contacts = \"right\"),
",
        "mirror_y(nets = schematic())",
    );
    assert_eq!(images(&text), [[(0, 4, false)]]);
}

#[test]
fn a_band_order_that_pairs_a_capacitors_row_with_another_pictures_nothing() {
    let rows = "                upper := row(\"M1\", sd = \"up\"),
                ground := rail(net(\"vss\")),
                lower := row(\"M2\", sd = \"down\"),
                c1 := capacitors(\"C1\", contacts = \"right\"),
                c2 := capacitors(\"C2\", contacts = \"right\"),
";
    let bands = "upper, ground, lower, c1, c2";
    // Without `within`, M1's row pairs with c2 and M2's with c1.
    assert_eq!(
        images(&under(bands, rows, "mirror_y(nets = schematic())")),
        [Vec::<(u32, u32, bool)>::new()]
    );
    // `within` pairs the two alone.
    assert_eq!(
        images(&under(
            bands,
            rows,
            "mirror_y(nets = schematic(), within = [c1, c2])"
        )),
        [[(3, 4, false)]]
    );
}

#[test]
fn a_half_turn_about_the_axis_makes_them_images_across_and_a_mirror_x_none() {
    assert_eq!(
        images(&under("c1, tie, c2", CAPS, "half_turn(nets = schematic())")),
        [[(0, 2, true)]]
    );
    // Turned about two contacts' midpoint, which the text can't place on
    // the axis, or under `mirror_x`, the rows are no images.
    let about = "half_turn(nets = schematic(), about = [contact_set(c1, net(\"outp\")), \
                 contact_set(c2, net(\"outn\"))])";
    assert_eq!(
        images(&under("c1, tie, c2", CAPS, about)),
        [Vec::<(u32, u32, bool)>::new()]
    );
    assert_eq!(
        images(&under("c1, tie, c2", CAPS, "mirror_x(nets = schematic())")),
        [Vec::<(u32, u32, bool)>::new()]
    );
}

#[test]
fn a_middle_row_of_a_capacitor_is_its_own_image_and_each_two_are_written_once() {
    let text = under(
        "c1, c3, c2",
        "                c1 := capacitors(\"C1\", contacts = \"right\"),
                c3 := capacitors(\"C3\", contacts = \"right\"),
                c2 := capacitors(\"C2\", contacts = \"right\"),
",
        "mirror_y(nets = schematic()), mirror_y(nets = schematic(), within = [c1, c2])",
    );
    assert_eq!(images(&text), [[(0, 2, false), (1, 1, false)]]);
}

#[test]
fn each_frame_writes_its_own_row_images() {
    let text = layout(
        &[
            frame(
                "",
                "c1, tie, c2",
                CAPS,
                "            symmetry = [mirror_y(nets = schematic())],\n",
            ),
            frame(
                "",
                "upper, ground, lower",
                "                upper := row(\"M1\", sd = \"up\"),
                ground := rail(net(\"vss\")),
                lower := row(\"M2\", sd = \"down\"),
",
                "            symmetry = [mirror_y(nets = schematic())],\n",
            ),
        ],
        "    align = \"bottom\",\n",
    );
    assert_eq!(images(&text), [vec![(0, 2, false)], vec![]]);
}

#[test]
fn paired_resistor_rows_write_tap_and_row_images() {
    let rows = "                r1 := resistors(\"R1\", b1 := rail(net(\"vss\")), tap = \"down\"),
                tie := rail(net(\"vss\")),
                r2 := resistors(\"R2\", b2 := rail(net(\"vss\")), tap = \"up\", turned = [part(\"R2\")]),
";
    let text = under("r1, b1, tie, b2, r2", rows, "mirror_y(nets = schematic())");
    let found = expanded(&text).unwrap();
    let Some(message::declared_row::Row::Resistors(upper)) = &found.frames[0].rows[0].row else {
        panic!("expected resistors");
    };
    let Some(message::declared_row::Row::Resistors(lower)) = &found.frames[0].rows[2].row else {
        panic!("expected resistors");
    };
    assert_eq!(value(&upper.tap), "down".into());
    assert_eq!(value(&lower.tap), "up".into());
    assert_eq!(images(&text), [[(0, 2, false)]]);

    let ht = under("r1, b1, tie, b2, r2", rows, "half_turn(nets = schematic())");
    assert_eq!(images(&ht), [[(0, 2, true)]]);
}

#[test]
fn align_lines_lowers_full_partial_and_strap_combined_layouts_and_refuses_invalid() {
    let f_left = frame(
        "",
        "u1, g1, l1",
        "                u1 := row(\"M1\", sd = \"up\"),
                g1 := rail(net(\"vss\")),
                l1 := row(\"M2\", sd = \"down\"),
",
        "            symmetry = [s_left := mirror_y(nets = schematic())],\n",
    );
    let f_right = frame(
        "",
        "u2, g2, l2",
        "                u2 := row(\"M3\", sd = \"up\"),
                g2 := rail(net(\"vdd\")),
                l2 := row(\"M4\", sd = \"down\"),
",
        "            symmetry = [s_right := mirror_y(nets = schematic())],\n",
    );
    let f_bias = frame(
        "",
        "b, gb",
        "                b := row(\"M0\", sd = \"down\"),
                gb := rail(net(\"vss\")),
",
        "",
    );

    // 1. Full coverage with different-net axis rails emits Declarations.align_links.
    let full = layout(
        &[f_left.clone(), f_right.clone()],
        "    statements = [align_lines(axis(s_left), axis(s_right))],\n",
    );
    let found = expanded(&full).unwrap();
    assert!(!found.align.is_set());
    assert_eq!(found.align_links.len(), 1);
    assert_eq!(
        (found.align_links[0].frame, found.align_links[0].reference),
        (1, 0)
    );
    assert_eq!(found.align_links[0].anchor.as_option().unwrap().row, "g2");
    assert_eq!(
        found.align_links[0].ref_anchor.as_option().unwrap().row,
        "g1"
    );

    // 2. Full coverage mixing mirrored axes and a rail of an unmirrored frame.
    let full_rail = layout(
        &[f_left.clone(), f_right.clone(), f_bias.clone()],
        "    statements = [align_lines(axis(s_left), axis(s_right), midline(gb))],\n",
    );
    let found = expanded(&full_rail).unwrap();
    assert!(!found.align.is_set());
    assert_eq!(found.align_links.len(), 2);
    assert_eq!(
        (
            found.align_links[0].frame,
            found.align_links[0].reference,
            found.align_links[0]
                .anchor
                .as_option()
                .unwrap()
                .row
                .as_str(),
            found.align_links[0]
                .ref_anchor
                .as_option()
                .unwrap()
                .row
                .as_str(),
        ),
        (1, 0, "g2", "g1")
    );
    assert_eq!(
        (
            found.align_links[1].frame,
            found.align_links[1].reference,
            found.align_links[1]
                .anchor
                .as_option()
                .unwrap()
                .row
                .as_str(),
            found.align_links[1]
                .ref_anchor
                .as_option()
                .unwrap()
                .row
                .as_str(),
        ),
        (2, 0, "gb", "g1")
    );

    // 3. Partial align_lines + layout(align = "bottom") (both s_0 == 0 and s_0 > 0)
    //    emits Declarations.align_links.
    let partial_s0_zero = layout(
        &[f_left.clone(), f_right.clone(), f_bias.clone()],
        "    align = \"bottom\",\n    statements = [align_lines(axis(s_left), axis(s_right))],\n",
    );
    let found = expanded(&partial_s0_zero).unwrap();
    assert!(!found.align.is_set());
    assert_eq!(found.align_links.len(), 2);
    assert_eq!(
        (found.align_links[0].frame, found.align_links[0].reference),
        (1, 0)
    );
    assert_eq!(found.align_links[0].anchor.as_option().unwrap().row, "g2");
    assert_eq!(
        found.align_links[0].ref_anchor.as_option().unwrap().row,
        "g1"
    );
    assert_eq!(
        (found.align_links[1].frame, found.align_links[1].reference),
        (2, 0)
    );
    assert_eq!(
        found.align_links[1]
            .anchor
            .as_option()
            .unwrap()
            .kind
            .as_known(),
        Some(message::align_anchor::Kind::BOTTOM)
    );

    let partial_s0_pos = layout(
        &[f_bias.clone(), f_left.clone(), f_right.clone()],
        "    align = \"bottom\",\n    statements = [align_lines(axis(s_left), axis(s_right))],\n",
    );
    let found = expanded(&partial_s0_pos).unwrap();
    assert_eq!(found.align_links.len(), 2);
    assert_eq!(
        (found.align_links[0].frame, found.align_links[0].reference),
        (1, 0)
    );
    assert_eq!(
        found.align_links[0]
            .anchor
            .as_option()
            .unwrap()
            .kind
            .as_known(),
        Some(message::align_anchor::Kind::BOTTOM)
    );
    assert_eq!(
        (found.align_links[1].frame, found.align_links[1].reference),
        (2, 1)
    );
    assert_eq!(found.align_links[1].anchor.as_option().unwrap().row, "g2");
    assert_eq!(
        found.align_links[1].ref_anchor.as_option().unwrap().row,
        "g1"
    );

    // 4. Partial align_lines + inter-frame rail strap (non-monotone tree: bias--right--left).
    let f_bias_vdd = frame(
        "",
        "b, gb",
        "                b := row(\"M0\", sd = \"down\"),
                gb := rail(net(\"vdd\")),
",
        "",
    );
    let strap_tree = layout(
        &[f_bias_vdd, f_left.clone(), f_right.clone()],
        "    straps = [strap(net(\"vdd\"), gb, g2, layer = \"m2\")],\n    statements = [align_lines(axis(s_left), axis(s_right))],\n",
    );
    let found = expanded(&strap_tree).unwrap();
    assert_eq!(found.align_links.len(), 2);
    assert_eq!(
        (found.align_links[0].frame, found.align_links[0].reference),
        (2, 0)
    );
    assert_eq!(
        (found.align_links[1].frame, found.align_links[1].reference),
        (1, 2)
    );

    // 5. Self-image capacitor row (a == b) is accepted as single-row axis anchor.
    let f_self_cap = frame(
        "",
        "c1, cmid, c2",
        "                c1 := capacitors(\"C1\", contacts = \"right\"),
                cmid := capacitors(\"C3\", contacts = \"right\"),
                c2 := capacitors(\"C2\", contacts = \"right\"),
",
        "            symmetry = [s_caps := mirror_y(nets = schematic())],\n",
    );
    let self_cap_aligned = layout(
        &[f_left.clone(), f_self_cap],
        "    statements = [align_lines(axis(s_left), axis(s_caps))],\n",
    );
    let found = expanded(&self_cap_aligned).unwrap();
    assert!(!found.align.is_set());
    assert_eq!(found.align_links.len(), 1);
    assert_eq!(found.align_links[0].anchor.as_option().unwrap().row, "cmid");
    assert_eq!(
        found.align_links[0].ref_anchor.as_option().unwrap().row,
        "g1"
    );

    // 6. Refusal: paired passive rows only (a != b, no rail on axis).
    let f_paired_only = frame(
        "",
        "c1, c2",
        "                c1 := capacitors(\"C1\", contacts = \"right\"),
                c2 := capacitors(\"C2\", contacts = \"right\"),
",
        "            symmetry = [s_caps := mirror_y(nets = schematic())],\n",
    );
    let paired_only = layout(
        &[f_left.clone(), f_paired_only],
        "    statements = [align_lines(axis(s_left), axis(s_caps))],\n",
    );
    let errs = expanded(&paired_only).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("only by a pair of passive rows") && m.contains("wrap frame")),
        "{errs:?}"
    );

    // 7. Refusal: correspondence-only frame (even number of transistor rows, no axis rail).
    let f_corr_only = frame(
        "",
        "u2, l2",
        "                u2 := row(\"M3\", sd = \"up\"),
                l2 := row(\"M4\", sd = \"down\"),
",
        "            symmetry = [s_corr := mirror_y(nets = schematic())],\n",
    );
    let corr_only = layout(
        &[f_left.clone(), f_corr_only],
        "    statements = [align_lines(axis(s_left), axis(s_corr))],\n",
    );
    let errs = expanded(&corr_only).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("no single-row placement-time axis source")),
        "{errs:?}"
    );

    // 8. Refusal: uncovered frame with neither layout(align) nor inter-frame strap.
    let uncovered = layout(
        &[f_bias.clone(), f_left.clone(), f_right.clone()],
        "    statements = [align_lines(axis(s_left), axis(s_right))],\n",
    );
    let errs = expanded(&uncovered).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("`b`") && m.contains("not connected to `align_lines`")),
        "{errs:?}"
    );

    // 9. Refusal: overconstrained cycle between align_lines and strap on different rows.
    let f_left_extra = |label: &str| {
        frame(
            label,
            "t1, u1, g1, l1, b1",
            "                t1 := rail(net(\"vdd\")),
                u1 := row(\"M1\", sd = \"up\"),
                g1 := rail(net(\"vss\")),
                l1 := row(\"M2\", sd = \"down\"),
                b1 := rail(net(\"vdd\")),
",
            "            symmetry = [s_left := mirror_y(nets = schematic())],\n",
        )
    };
    let f_right_extra = |label: &str| {
        frame(
            label,
            "t2, u2, g2, l2, b2",
            "                t2 := rail(net(\"vdd\")),
                u2 := row(\"M3\", sd = \"up\"),
                g2 := rail(net(\"vss\")),
                l2 := row(\"M4\", sd = \"down\"),
                b2 := rail(net(\"vdd\")),
",
            "            symmetry = [s_right := mirror_y(nets = schematic())],\n",
        )
    };
    let cycle = layout(
        &[f_left_extra(""), f_right_extra(""), f_bias],
        "    straps = [strap(net(\"vdd\"), t1, t2, layer = \"m2\"), strap(net(\"vss\"), g1, gb, layer = \"m2\")],\n    statements = [align_lines(axis(s_left), axis(s_right))],\n",
    );
    let errs = expanded(&cycle).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains("overconstrained")),
        "{errs:?}"
    );

    // 10. Naming a mirrored frame's own axis rail via midline(g2) lowers identically.
    let f_right_alias = frame(
        "right := ",
        "t2, u2, g2, l2, b2",
        "                t2 := rail(net(\"vdd\")),
                u2 := row(\"M3\", sd = \"up\"),
                g2 := rail(net(\"vss\")),
                l2 := row(\"M4\", sd = \"down\"),
                b2 := rail(net(\"vdd\")),
",
        "            symmetry = [mirror_y(nets = schematic())],\n",
    );
    let on_axis_alias = layout(
        &[f_left_extra("left := "), f_right_alias],
        "    statements = [align_lines(axis(s_left), midline(g2)), least_gap(left, right, 6000)],\n",
    );
    let found = expanded(&on_axis_alias).unwrap();
    assert!(!found.align.is_set());
    assert_eq!(found.align_links.len(), 1);
    assert_eq!(found.align_links[0].anchor.as_option().unwrap().row, "g2");
    assert_eq!(
        found.align_links[0].ref_anchor.as_option().unwrap().row,
        "g1"
    );
}

#[test]
fn transistor_row_images_emitted_only_for_subcells_claiming_top_to_bottom_credit() {
    let text = "layout(
    frames = [
        frame(
            columns = [
                vss_col := column(net(\"vss\")),
                left_end(upper, tie, lower),
                right_end(upper, tie, lower),
            ],
            rows = [
                t_on := track(w_on := wire(net(\"outn\"), contacts(upper), to = \"left\")),
                upper := row(\"M1\", sd = \"up\"),
                t_gp := track(w_gp := wire(net(\"inp\"), gate(upper), to = \"left\")),
                tie := rail(net(\"vss\"), vss_col),
                t_gn := track(w_gn := wire(net(\"inn\"), gate(lower), to = \"left\")),
                lower := row(\"M2\", sd = \"down\"),
                t_op := track(w_op := wire(net(\"outp\"), contacts(lower), to = \"left\")),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port(\"outn\"), w_on),
            expose(port(\"inp\"), w_gp),
            expose(port(\"vss\"), tie),
            expose(port(\"inn\"), w_gn),
            expose(port(\"outp\"), w_op),
        ],
    ),
)
";
    let mut variant = resolved(text).unwrap();

    // 1. Flat layout (`variant.part == None`): NO transistor RowImage emitted.
    let flat = declarations(&variant, "sub.stk", text).unwrap();
    assert!(
        flat.frames[0].images.is_empty(),
        "flat layout must not emit transistor RowImages: {:?}",
        flat.frames[0].images
    );

    // 2. Subcell claiming top-to-bottom credit for (M1, M2): emits RowImage { a: 0, b: 2, across: false }.
    variant.part = Some(stick_frontend::Part {
        name: "pair".to_string(),
        devices: vec!["M1".to_string(), "M2".to_string()],
        ports: vec![
            "inn".to_string(),
            "inp".to_string(),
            "outn".to_string(),
            "outp".to_string(),
            "vss".to_string(),
        ],
        top_to_bottom: true,
        top_to_bottom_devices: vec!["M1".to_string(), "M2".to_string()],
        ..Default::default()
    });
    let sub = declarations(&variant, "sub.stk", text).unwrap();
    assert_eq!(sub.frames[0].images.len(), 1, "{:?}", sub.frames[0].images);
    let img = &sub.frames[0].images[0];
    assert_eq!((img.a, img.b, img.across), (0, 2, false));
}
