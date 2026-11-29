// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The devices' and the nets' mirror images (`images`, `mirror_map`), of
//! rows declared in code and of the tests' pictures (rows/testing.py's,
//! which the fixtures copy).

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::Mosfet;

use super::*;
use crate::declarations::Transistors;
use crate::fixtures as fx;
use crate::text::Value;

fn mirrored(left: &[&str], right: &[&str]) -> CellRow {
    CellRow::Transistors(Transistors {
        name: String::new(),
        left: left.iter().map(|n| n.to_string()).collect(),
        right: Some(right.iter().map(|n| n.to_string()).collect()),
        marks: Vec::new(),
        sd: Value::from("up"),
        dummies: Value::Int(0),
        butted: Value::Bool(false),
        source: Some("a.py:3".to_string()),
    })
}

fn mosfet(d: &str, g: &str, s: &str, b: &str) -> Mosfet {
    Mosfet {
        d: d.to_string(),
        g: g.to_string(),
        s: s.to_string(),
        b: b.to_string(),
        cell: "n".to_string(),
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    }
}

#[test]
fn images_keep_the_order_of_their_first_places() {
    let rows = [
        mirrored(&["M3", "M5"], &["M6", "M4"]),
        mirrored(&["M0"], &["M0"]),
    ];
    let found = images(&rows).unwrap();
    let names: Vec<(&str, &str, usize)> = found
        .iter()
        .map(|(a, (b, k))| (a.as_str(), b.as_str(), *k))
        .collect();
    assert_eq!(
        names,
        [
            ("M3", "M4", 0),
            ("M4", "M3", 0),
            ("M5", "M6", 0),
            ("M6", "M5", 0),
            ("M0", "M0", 1)
        ]
    );
}

#[test]
fn a_device_mirrored_to_two_is_an_error_at_its_row() {
    let rows = [mirrored(&["M1"], &["M2"]), mirrored(&["M1"], &["M3"])];
    assert_eq!(
        images(&rows).unwrap_err(),
        "a.py:3: M1 is mirrored to both M2 and M3"
    );
}

#[test]
fn a_net_that_mirrors_to_two_is_lost_with_its_images() {
    // A current mirror: the gates' net mirrors to the diode's drain and to
    // the other's, so neither has an image; the supply is its own.
    let devices: Devices = [
        ("M3".to_string(), mosfet("x", "x", "vdd", "vdd")),
        ("M4".to_string(), mosfet("out", "x", "vdd", "vdd")),
    ]
    .into_iter()
    .collect();
    let (device_image, net_image) = mirror_map(&[mirrored(&["M3"], &["M4"])], &devices).unwrap();
    assert_eq!(device_image.len(), 2);
    assert_eq!(net_image, vec![("vdd".to_string(), "vdd".to_string())]);
    let unknown = mirror_map(&[mirrored(&["M3"], &["M9"])], &devices).unwrap_err();
    assert_eq!(unknown, "M9 is not a MOSFET of the schematic");
}

// The mirror images of pictures' rows, of devices (`images`) and of nets
// (`mirror_map`), as Python's dicts hold them, whatever their order.

/// The images of `picture`'s rows, by device.
fn images_of(picture: &str) -> Result<BTreeMap<String, (String, usize)>, String> {
    images(&fx::picture(picture, None)).map(|found| found.into_iter().collect())
}

/// Images as a test writes them: (device, image, row).
fn expected(given: &[(&str, &str, usize)]) -> BTreeMap<String, (String, usize)> {
    given
        .iter()
        .map(|(a, b, k)| (a.to_string(), (b.to_string(), *k)))
        .collect()
}

/// Names to their images, as a test writes them.
fn named(given: &[(&str, &str)]) -> BTreeMap<String, String> {
    given
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// Each name of a mapping to its image.
type Named = BTreeMap<String, String>;

/// The device images and the net images of `picture`'s rows, by name.
fn mapped(picture: &str, devices: &Devices) -> Result<(Named, Named), String> {
    mirror_map(&fx::picture(picture, None), devices)
        .map(|(d, n)| (d.into_iter().collect(), n.into_iter().collect()))
}

/// MOSFETs of one size (testing.py's `mosfet`), by name, each on the nets
/// "d g s b" given.
fn of_one_size(nets: &[(&'static str, &str)]) -> Devices {
    fx::devices(nets.iter().map(|&(name, terminals)| {
        let [d, g, s, b]: [&str; 4] = terminals
            .split_whitespace()
            .collect::<Vec<_>>()
            .try_into()
            .expect("four nets");
        (name, fx::mosfet(s, d, 1000, g, b, 1))
    }))
}

/// A five-transistor OTA: a differential pair with its tail, and a current
/// mirror load whose diode, M3, is on the left.
fn ota() -> Devices {
    of_one_size(&[
        ("M3", "o1 o1 vdd vdd"),
        ("M4", "o2 o1 vdd vdd"),
        ("M1", "o1 i1 t vss"),
        ("M2", "o2 i2 t vss"),
        ("M0", "t bias vss vss"),
    ])
}

/// The right side is written left to right, so its last name is the image
/// of the left's first.
#[test]
fn mirrored_places_pair_from_the_axis_out() {
    assert_eq!(
        images_of("M3 M5 | M6 M4"),
        Ok(expected(&[
            ("M3", "M4", 0),
            ("M4", "M3", 0),
            ("M5", "M6", 0),
            ("M6", "M5", 0)
        ]))
    );
}

#[test]
fn a_device_on_the_axis_is_its_own_image() {
    assert_eq!(
        images_of("M1 M0 | M0 M2"),
        Ok(expected(&[
            ("M0", "M0", 0),
            ("M1", "M2", 0),
            ("M2", "M1", 0)
        ]))
    );
}

#[test]
fn rows_without_an_axis_mirror_nothing() {
    assert_eq!(images_of("tap vdd\nM1 M2\ntap vss"), Ok(BTreeMap::new()));
    assert_eq!(
        images_of("M5 M1\nM1 | M2"),
        Ok(expected(&[("M1", "M2", 1), ("M2", "M1", 1)]))
    );
}

/// Each device's row is the first mirrored row it is in, from the top, on
/// either side of the axis, not the last: its index among the rows, not
/// its line in the picture.
#[test]
fn a_device_keeps_the_first_row_that_mirrors_it() {
    let picture = [
        "tap vdd",
        "M3 | M4",
        "",
        "M1 M2 | M1 M2  # a cross-coupled quad",
        "M2 M1 | M2 M1",
        "M4 | M3",
        "M0 | M0",
    ]
    .join("\n");
    assert_eq!(
        images_of(&picture),
        Ok(expected(&[
            ("M0", "M0", 5),
            ("M1", "M2", 2),
            ("M2", "M1", 2),
            ("M3", "M4", 1),
            ("M4", "M3", 1),
        ]))
    );
}

/// A device mirrored to two others is an error on the row that mirrors it
/// to the second, whichever side of the axis it is on, and so is a device
/// on the axis mirrored to another. The error starts with the row's
/// source, a picture's line, and a row from nowhere's has none.
#[test]
fn a_device_has_one_image() {
    for (picture, message) in [
        (
            "M1 | M2\n\nM1 | M3",
            "line 3: M1 is mirrored to both M2 and M3",
        ),
        (
            "M1 | M2\n\nM3 | M2",
            "line 3: M2 is mirrored to both M1 and M3",
        ),
        (
            "M0 | M0\n\nM0 | M1",
            "line 3: M0 is mirrored to both M0 and M1",
        ),
        ("M1 M1 | M2 M3", "line 1: M1 is mirrored to both M3 and M2"),
    ] {
        assert_eq!(images_of(picture), Err(message.to_string()), "{picture}");
    }
    let mut row = mirrored(&["M1", "M1"], &["M2", "M3"]);
    if let CellRow::Transistors(row) = &mut row {
        row.source = None;
    }
    assert_eq!(
        images(&[row]),
        Err("M1 is mirrored to both M3 and M2".to_string())
    );
}

/// Rather than leave names out: only rows declared in code can have them
/// (a picture's are refused), and the error starts with the row's source.
#[test]
fn halves_of_different_lengths_are_refused() {
    assert_eq!(
        images(&[mirrored(&["M1", "M3"], &["M2"])]),
        Err("a.py:3: the two sides of `|` must have as many names (2 and 1)".to_string())
    );
}

#[test]
fn images_of_devices_and_nets() {
    let pdk = fx::descriptor("sky130A");
    let (device_image, net_image) = mapped(fx::PAIR, &fx::pair(&pdk, 2000)).unwrap();
    assert_eq!(
        device_image,
        named(&[("M0", "M0"), ("M1", "M2"), ("M2", "M1")])
    );
    let mut expected = fx::pair_image();
    expected.extend(named(&[("t", "t"), ("bias", "bias"), ("vss", "vss")]));
    assert_eq!(net_image, expected);
}

/// M1's drain mirrors to M2's drain, its gate to M2's gate, and so on, the
/// bulk too.
#[test]
fn each_terminal_mirrors_to_its_images_same_terminal() {
    let devices = of_one_size(&[("M1", "d1 g1 s1 b1"), ("M2", "d2 g2 s2 b2")]);
    let (_, net_image) = mapped("M1 | M2", &devices).unwrap();
    let pairs = [("d1", "d2"), ("g1", "g2"), ("s1", "s2"), ("b1", "b2")];
    let mut expected = named(&pairs);
    expected.extend(named(&pairs.map(|(a, b)| (b, a))));
    assert_eq!(net_image, expected);
}

#[test]
fn images_must_have_one_size() {
    let pdk = fx::descriptor("sky130A");
    let found = mapped(fx::PAIR, &fx::pair(&pdk, 4000)).unwrap_err();
    assert!(
        found.contains("M1 and M2 are mirror images but differ in size"),
        "{found}"
    );
}

/// Their finger widths, lengths, fingers, multipliers or cells: a PMOS
/// isn't the image of an NMOS of its size.
#[test]
fn images_differ_in_size_if_any_dimension_or_the_cell_does() {
    for name in fx::PDKS {
        let pdk = fx::descriptor(name);
        let l = fx::min_length(&pdk);
        let nets = ("o2", "i2", "t", "vss");
        let others = [
            ("finger width", fx::nfet(&pdk, (2000, l, 1, 1), nets)),
            ("length", fx::nfet(&pdk, (1000, 2 * l, 1, 1), nets)),
            ("fingers", fx::nfet(&pdk, (2000, l, 2, 1), nets)),
            ("multiplier", fx::nfet(&pdk, (1000, l, 1, 2), nets)),
            ("polarity", fx::pfet(&pdk, (1000, l, 1, 1), nets)),
        ];
        for (what, other) in others {
            let devices = fx::devices([
                (
                    "M1",
                    fx::nfet(&pdk, (1000, l, 1, 1), ("o1", "i1", "t", "vss")),
                ),
                ("M2", other),
            ]);
            let found = mapped("M1 | M2", &devices).unwrap_err();
            assert!(
                found.contains("M1 and M2 are mirror images but differ in size"),
                "{name}, {what}: {found}"
            );
        }
    }
}

/// Every name in a symmetric row, on either side or on the axis, is a
/// MOSFET of the schematic.
#[test]
fn mirrored_names_must_be_mosfets() {
    for picture in ["M1 | X1", "X1 | M1", "X1 | X1", "M1 M2 | X1 M1"] {
        assert_eq!(
            mapped(picture, &ota()).unwrap_err(),
            "X1 is not a MOSFET of the schematic",
            "{picture}"
        );
    }
}

#[test]
fn a_device_has_one_image_among_the_schematics_devices() {
    let pdk = fx::descriptor("sky130A");
    let found = mapped("M1 | M2\nM1 | M0", &fx::pair(&pdk, 2000)).unwrap_err();
    assert!(
        found.contains("line 2: M1 is mirrored to both M2 and M0"),
        "{found}"
    );
}

/// M0, in a row of its own, isn't mirrored, and its nets are mapped only as
/// far as the pair has them: t and vss, but not bias.
#[test]
fn nets_only_in_rows_without_an_axis_are_not_mapped() {
    let (device_image, net_image) = mapped("M1 | M2\nM0", &ota()).unwrap();
    assert_eq!(device_image, named(&[("M1", "M2"), ("M2", "M1")]));
    assert_eq!(
        net_image,
        named(&[
            ("o1", "o2"),
            ("o2", "o1"),
            ("i1", "i2"),
            ("i2", "i1"),
            ("t", "t"),
            ("vss", "vss")
        ])
    );
}

/// o1 would mirror to both o2 and o3, so it has no image, and o2 and o3,
/// which would mirror to it, haven't either.
#[test]
fn nets_without_one_image_have_none() {
    let pdk = fx::descriptor("sky130A");
    let devices = fx::devices(
        [("M1", "o1"), ("M2", "o2"), ("M3", "o1"), ("M4", "o3")]
            .map(|(name, d)| (name, fx::nfet(&pdk, (1000, 150, 1, 1), (d, "g", "s", "s")))),
    );
    let (_, net_image) = mapped("M1 | M2\nM3 | M4", &devices).unwrap();
    assert_eq!(net_image, named(&[("g", "g"), ("s", "s")]));
}

/// The diode M3 has its drain and gate on o1, and M4 its gate: o1 would
/// mirror to both o2 (the drains) and itself (the gates), so it has no
/// image, nor has o2, though it would mirror to o1 alone. The devices are
/// still mirror images, and the pair's other nets keep theirs.
#[test]
fn a_current_mirror_load_loses_its_nets() {
    let (device_image, net_image) = mapped("M3 | M4\nM1 | M2\nM0 | M0\ntap vss", &ota()).unwrap();
    assert_eq!(
        device_image,
        named(&[
            ("M0", "M0"),
            ("M1", "M2"),
            ("M2", "M1"),
            ("M3", "M4"),
            ("M4", "M3")
        ])
    );
    assert_eq!(
        net_image,
        named(&[
            ("i1", "i2"),
            ("i2", "i1"),
            ("t", "t"),
            ("bias", "bias"),
            ("vss", "vss"),
            ("vdd", "vdd")
        ])
    );
}
