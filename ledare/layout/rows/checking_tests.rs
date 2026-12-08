// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use circuit_rust_proto::ledare::{Module, Mosfet, Netlist, Polarity, module};
use pdk_rust_proto::ledare::{GdsLayer, Layer, MarkerSpace, MosClassLayout, MosMarker};

use super::*;
use crate::fixtures as fx;
use crate::text::Value;

fn row(left: &[&str], right: Option<&[&str]>) -> CellRow {
    CellRow::Transistors(Transistors {
        name: String::new(),
        left: left.iter().map(|n| n.to_string()).collect(),
        right: right.map(|r| r.iter().map(|n| n.to_string()).collect()),
        marks: Vec::new(),
        sd: Value::from("up"),
        dummies: Value::Int(0),
        butted: Value::Bool(false),
        source: None,
    })
}

fn taps(net: &str) -> CellRow {
    CellRow::Taps(Taps::on(net))
}

fn nmos(b: &str, fingers: i32) -> Mosfet {
    Mosfet {
        d: "d".to_string(),
        g: "g".to_string(),
        s: "s".to_string(),
        b: b.to_string(),
        cell: "n".to_string(),
        device_class: "core".to_string(),
        polarity: Polarity::NMOS.into(),
        finger_width_nm: 1000,
        length_nm: 150,
        fingers,
        multiplier: 1,
        ..Default::default()
    }
}

fn devices(items: &[(&str, Mosfet)]) -> Devices {
    items
        .iter()
        .map(|(name, mosfet)| (name.to_string(), mosfet.clone()))
        .collect()
}

fn problems(rows: &[CellRow], devices: &Devices) -> Vec<(String, String, String)> {
    let tech = fx::tech("sky130A");
    native_problems(
        &tech,
        rows,
        devices,
        &BTreeSet::new(),
        &BTreeSet::new(),
        false,
    )
    .into_iter()
    .map(|p| (p.path, p.wrong, p.valid))
    .collect()
}

/// A module named `name` whose netlist lists `nets`, as a schematic's does.
fn listing(name: &str, nets: &[&str]) -> Module {
    Module {
        name: name.into(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.iter().map(|n| n.to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[test]
fn a_tap_row_on_no_net_of_the_schematic_is_refused_at_its_row() {
    // A second ring's two rows and a plain tap row, each on a net that the
    // module hasn't, and a tap row of no net, each at its own row among the
    // rows of transistors and taps, in the drawing's words; the first ring's
    // rows on vdd, the rows of transistors and the tap row on vss, all of
    // the module's nets, are none. A first ring on such a net is refused in
    // draw/'s drawers_test, `TapNetScriptTest`.
    let ring = |net: &str, name: &str, ring: &str, around: &str| {
        CellRow::Taps(Taps {
            name: name.into(),
            ring: ring.into(),
            around: around.into(),
            ..Taps::on(net)
        })
    };
    let rows = [
        ring("d is in other", "otop", "otop", "rtop"),
        ring("vdd", "rtop", "rtop", ""),
        row(&["MP"], None),
        ring("vdd", "rbot", "rtop", ""),
        ring("d is in other", "obot", "otop", "rtop"),
        taps("vsx"),
        row(&["MN"], None),
        taps("vss"),
        taps(""),
    ];
    let module = listing("blk", &["vdd", "vss", "d", "g"]);
    let valid = "a tap row is on one of the schematic's nets: name it as the schematic does";
    assert_eq!(
        unknown_nets(&rows, &module)
            .into_iter()
            .map(|p| (p.path, p.wrong, p.valid))
            .collect::<Vec<_>>(),
        [
            ("rows[0]", "blk has no net 'd is in other'"),
            ("rows[4]", "blk has no net 'd is in other'"),
            ("rows[5]", "blk has no net 'vsx'"),
            ("rows[8]", "blk has no net ''"),
        ]
        .map(|(path, wrong)| (path.to_string(), wrong.to_string(), valid.to_string()))
    );
    let named = listing("blk", &["vdd", "vss", "d", "g", "d is in other", "vsx"]);
    assert_eq!(unknown_nets(&rows[..8], &named), []);
}

#[test]
fn rows_without_transistors_are_one_problem_of_them_all() {
    assert_eq!(
        problems(&[taps("vss")], &Devices::new()),
        [(
            String::new(),
            "no row has transistors".to_string(),
            "list the schematic's MOSFETs in rows".to_string()
        )]
    );
}

#[test]
fn beside_cells_a_tap_row_of_no_transistors_is_a_substrate_tie() {
    let beside = |rows: &[CellRow], grounds: &[&str]| -> Vec<(String, String, String)> {
        let tech = fx::tech("sky130A");
        let grounds: Grounds = grounds.iter().map(|g| g.to_string()).collect();
        native_problems(
            &tech,
            rows,
            &Devices::new(),
            &grounds,
            &BTreeSet::new(),
            true,
        )
        .into_iter()
        .map(|p| (p.path, p.wrong, p.valid))
        .collect()
    };
    // On a ground port, a tie; none at all is no problem either.
    assert_eq!(beside(&[taps("vss")], &["vss"]), []);
    assert_eq!(beside(&[], &["vss"]), []);
    // On another net, a tap of no transistor's bulk.
    assert_eq!(
        beside(&[taps("vdd")], &["vss"]),
        [(
            "rows[0]".to_string(),
            "vdd is the bulk of no transistor in the rows".to_string(),
            "the rows have no transistors; a tap row of no transistor's bulk ties the substrate, \
             on a ground port of the module that no NMOS transistor's bulk differs from"
                .to_string()
        )]
    );
}

#[test]
fn unknown_devices_name_the_schematics_in_order() {
    let found = problems(
        &[row(&["M9"], None), taps("vss")],
        &devices(&[
            ("Mb", nmos("vss", 1)),
            ("Ma", nmos("vss", 1)),
            ("MC", nmos("vss", 1)),
        ]),
    );
    assert_eq!(found[0].1, "M9 is not a MOSFET of the schematic");
    // Sorted as Python sorts strs, by code point.
    assert_eq!(found[0].2, "the schematic's MOSFETs are MC, Ma and Mb");
}

#[test]
fn fingers_that_dont_split_say_what_would() {
    assert_eq!(
        split(6, 4, false),
        "give it a multiple of 4 fingers, or 1, 2, 3 or 6 places"
    );
    assert_eq!(
        split(1, 2, false),
        "give it a multiple of 2 fingers, or 1 place"
    );
    assert_eq!(
        split(3, 2, true),
        "as its own image in a mirrored row, it has an even number of places there, so give it \
         an even number of fingers, or a third place in a row without an axis"
    );
    assert_eq!(
        split(5, 4, true),
        "as its own image in a mirrored row, it has an even number of places there, so give it \
         a multiple of 4 fingers, or a fifth place in a row without an axis"
    );
    assert_eq!(
        split(9, 2, true),
        "as its own image in a mirrored row, it has an even number of places there, so give it \
         an even number of fingers, or a third place in a row without an axis"
    );
    assert_eq!(
        split(15, 2, true),
        "as its own image in a mirrored row, it has an even number of places there, so give it \
         an even number of fingers, or a third place in a row without an axis"
    );
    assert_eq!(
        split(7, 2, true),
        "as its own image in a mirrored row, it has an even number of places there, so give it \
         an even number of fingers, or 7 places, some in rows without an axis"
    );
    assert_eq!(
        split(1, 2, true),
        "as its own image in a mirrored row, it has an even number of places there, so give it \
         an even number of fingers"
    );
    assert_eq!(ordinal(8), "a 8th");
    assert_eq!(ordinal(11), "a 11th");
    assert_eq!(ordinal(4), "a fourth");
}

#[test]
fn mirror_images_that_differ_say_how() {
    let mut wide = nmos("vss", 2);
    wide.finger_width_nm = 1500;
    wide.length_nm = 123_456_789;
    let found = problems(
        &[row(&["M1"], Some(&["M2"])), taps("vss")],
        &devices(&[("M1", nmos("vss", 2)), ("M2", wide)]),
    );
    assert_eq!(
        found,
        [(
            "rows[0]".to_string(),
            "M1 and M2 are mirror images but differ in size (fingers 1 and 1.5 um wide, 0.15 and \
             123457 um long)"
                .to_string(),
            "mirrored places hold devices of one size, or one device on the axis".to_string()
        )]
    );
}

#[test]
fn a_tap_row_of_no_bulk_names_the_bulks() {
    let found = problems(
        &[taps("vdd"), row(&["M1"], None), taps("vss")],
        &devices(&[("M1", nmos("vss", 1))]),
    );
    assert_eq!(
        found,
        [(
            "rows[0]".to_string(),
            "vdd is the bulk of no transistor in the rows".to_string(),
            "theirs is vss (NMOS); a tap row of no transistor's bulk ties the substrate, on a \
             ground port of the module that no NMOS transistor's bulk differs from"
                .to_string()
        )]
    );
}

fn pmos(b: &str) -> Mosfet {
    Mosfet {
        cell: "p".to_string(),
        polarity: Polarity::PMOS.into(),
        ..nmos(b, 1)
    }
}

fn grounded(
    rows: &[CellRow],
    devices: &Devices,
    grounds: &[&str],
) -> Vec<(String, String, String)> {
    let tech = fx::tech("sky130A");
    let grounds: Grounds = grounds.iter().map(|g| g.to_string()).collect();
    native_problems(&tech, rows, devices, &grounds, &BTreeSet::new(), false)
        .into_iter()
        .map(|p| (p.path, p.wrong, p.valid))
        .collect()
}

#[test]
fn a_tap_row_of_a_ground_port_ties_the_substrate_of_pmos_rows() {
    // The power switch's rows: PMOS in their well, and a tie of the
    // substrate on its ground port, which no transistor's bulk is.
    let rows = [taps("vss"), taps("vdd"), row(&["M1"], None), taps("vdd")];
    let devices = devices(&[("M1", pmos("vdd"))]);
    assert_eq!(grounded(&rows, &devices, &["vss"]), []);
    // Not a ground port: a tap of no transistor's bulk, as before.
    assert_eq!(
        grounded(&rows, &devices, &[])
            .into_iter()
            .map(|(path, wrong, _)| (path, wrong))
            .collect::<Vec<_>>(),
        [(
            "rows[0]".to_string(),
            "vss is the bulk of no transistor in the rows".to_string()
        )]
    );
}

#[test]
fn a_tie_on_a_ground_port_that_isnt_the_nmos_bulk_is_refused() {
    // The substrate is the NMOS transistors' bulk, vss: a tie of it to
    // another ground port would short the two.
    let found = grounded(
        &[taps("gnd"), row(&["M1"], None), taps("vss")],
        &devices(&[("M1", nmos("vss", 1))]),
        &["gnd", "vss"],
    );
    assert_eq!(
        found
            .iter()
            .map(|(_, wrong, _)| wrong.as_str())
            .collect::<Vec<_>>(),
        ["gnd is the bulk of no transistor in the rows"]
    );
}

#[test]
fn substrate_tie_needs_a_ground_port_and_no_other_nmos_bulk() {
    let grounds: Grounds = ["vss".to_string()].into();
    let pmos_only = devices(&[("M1", pmos("vdd"))]);
    assert!(substrate_tie("vss", &pmos_only, &grounds));
    assert!(!substrate_tie("vdd", &pmos_only, &grounds));
    assert!(substrate_tie(
        "vss",
        &devices(&[("M1", nmos("vss", 1))]),
        &grounds
    ));
    assert!(!substrate_tie(
        "vss",
        &devices(&[("M1", nmos("sub", 1))]),
        &grounds
    ));
}

#[test]
fn a_ring_around_a_ring_that_isnt_among_the_rows() {
    // Python's raised StopIteration here; the rows' rings say what is wrong.
    let mut outer_top = Taps::on("vdd");
    outer_top.ring = "outer".to_string();
    outer_top.around = "nowhere".to_string();
    let outer_bottom = outer_top.clone();
    let found = problems(
        &[
            CellRow::Taps(outer_top),
            taps("vss"),
            row(&["M1"], None),
            CellRow::Taps(outer_bottom),
        ],
        &devices(&[("M1", nmos("vss", 1))]),
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "rows[0]");
    assert_eq!(
        found[0].1,
        "ring 'outer' surrounds ring 'nowhere', but other rows stand between them"
    );
}

#[test]
fn in_well_holds_pmos_rows_and_well_taps() {
    assert_eq!(
        ["nmos", "pmos", "ptap", "ntap", ""].map(in_well),
        [false, true, false, true, false]
    );
}

#[test]
fn prose_lists() {
    assert_eq!(and(&[]), "");
    assert_eq!(and(&["a"]), "a");
    assert_eq!(and(&["a", "b", "c"]), "a, b and c");
    assert_eq!(or(&["1", "2"]), "1 or 2");
    assert_eq!(um(-1500), "-1.5");
    assert_eq!(um(1_000_000_000), "1e+06");
}

#[test]
fn device_class_refusals_read_mos_classes_with_no_hardcoded_name() {
    let on = |tech: &Tech, device_class: &str| -> Vec<(String, String, String)> {
        let mut m1 = nmos("vss", 1);
        m1.device_class = device_class.to_string();
        native_problems(
            tech,
            &[row(&["M1"], None), taps("vss")],
            &devices(&[("M1", m1)]),
            &BTreeSet::new(),
            &BTreeSet::new(),
            false,
        )
        .into_iter()
        .map(|p| (p.path, p.wrong, p.valid))
        .collect()
    };

    // sky130A gives thick_oxide no layout entry.
    let sky = fx::tech("sky130A");
    assert_eq!(
        on(&sky, "thick_oxide"),
        [(
            "rows[0]".to_string(),
            "M1 is a thick_oxide device, which sky130A's layout rules give no layout".to_string(),
            "its rows draw core".to_string(),
        )]
    );

    // A fixture descriptor whose class entry names a marker is still refused in step 1.
    let marked = fx::varied("gf180mcuD", |pdk| {
        let layout = pdk.layout.get_or_insert_default();
        layout.layers.push(Layer {
            name: "dualgate".to_string(),
            gds: Some(GdsLayer {
                layer: 55,
                datatype: 0,
                ..Default::default()
            })
            .into(),
            min_width_nm: 700,
            min_space_nm: 440,
            ..Default::default()
        });
        layout.mos_markers.push(MosMarker {
            layer: "dualgate".to_string(),
            outside: ["diff", "tap", "poly", "nwell"]
                .into_iter()
                .map(|l| MarkerSpace {
                    layer: l.to_string(),
                    space_nm: 240,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
        layout.mos_classes.push(MosClassLayout {
            device_class: "thick_oxide".to_string(),
            markers: vec!["dualgate".to_string()],
            ..Default::default()
        });
    });
    assert_eq!(
        on(&marked, "thick_oxide"),
        [(
            "rows[0]".to_string(),
            "M1 is a thick_oxide device, whose layout on gf180mcuD needs marker dualgate, which \
             rows do not draw yet"
                .to_string(),
            "its rows draw core".to_string(),
        )]
    );

    // A descriptor whose unmarked class is named "thin" accepts "thin" and refuses "core".
    let renamed = fx::varied("gf180mcuD", |pdk| {
        pdk.device_classes[0].name = "thin".to_string();
        pdk.layout.get_or_insert_default().mos_classes = vec![MosClassLayout {
            device_class: "thin".to_string(),
            ..Default::default()
        }];
    });
    assert_eq!(on(&renamed, "thin"), []);
    assert_eq!(
        on(&renamed, "core"),
        [(
            "rows[0]".to_string(),
            "M1 is a core device, which gf180mcuD's layout rules give no layout".to_string(),
            "its rows draw thin".to_string(),
        )]
    );

    // A descriptor with no mos_classes entry draws none.
    let none = fx::varied("gf180mcuD", |pdk| {
        pdk.layout.get_or_insert_default().mos_classes.clear();
    });
    assert_eq!(
        on(&none, "core"),
        [(
            "rows[0]".to_string(),
            "M1 is a core device, which gf180mcuD's layout rules give no layout".to_string(),
            "its rows draw no MOSFET class".to_string(),
        )]
    );
}
