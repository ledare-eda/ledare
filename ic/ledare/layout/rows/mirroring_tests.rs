use circuit_rust_proto::ledare::Mosfet;

use super::*;
use crate::declarations::Transistors;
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
