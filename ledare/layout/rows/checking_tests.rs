use circuit_rust_proto::ledare::{Mosfet, Polarity};

use super::*;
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
    native_problems(rows, devices, &BTreeSet::new())
        .into_iter()
        .map(|p| (p.path, p.wrong, p.valid))
        .collect()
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
            "theirs is vss (NMOS)".to_string()
        )]
    );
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
