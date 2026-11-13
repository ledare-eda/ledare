//! What building_test.py, which tests the building through building.py,
//! doesn't reach: the order in which the dummies are gathered, Python's
//! str of their keys, and the words of a strict zip.

use super::*;
use crate::fixtures::{r, row};
use crate::planning::TapRow;

fn key(d: &str, cell: &str, polarity: i64, width: i64) -> DummyKey {
    (
        d.to_string(),
        "g".to_string(),
        "s".to_string(),
        "vss".to_string(),
        cell.to_string(),
        "core".to_string(),
        polarity,
        width,
        150,
    )
}

#[test]
fn dummies_are_gathered_in_the_order_of_pythons_str_of_their_keys() {
    // Python's sorted(found, key=str): a repr in double quotes, of a net
    // with a quote, before one in single quotes, and 1000 before 500 as
    // their digits order.
    let dummies = [
        (key("a", "nfet", 1, 1000), 2),
        (key("it's", "nfet", 1, 1000), 1),
        (key("a", "nfet", 1, 500), 4),
        (key("a", "nfet", 1, 1000), 3),
        (key("b", "µ", 2, 1000), 5),
    ];
    assert_eq!(gathered(&dummies), [(1, 1), (0, 5), (2, 4), (4, 5)]);
    assert_eq!(
        key_str(&dummies[1].0),
        "(\"it's\", 'g', 's', 'vss', 'nfet', 'core', 1, 1000, 150)"
    );
    assert_eq!(gathered(&[]), []);
}

#[test]
fn facing_refuses_rows_of_other_lengths_as_a_strict_zip() {
    let tap = Row::Tap(TapRow {
        source: None,
        net: "vss".to_string(),
        kind: "ptap".to_string(),
        ring: String::new(),
        around: String::new(),
    });
    assert_eq!(
        facing(&[tap.clone(), tap.clone()], 1),
        Err(Error::value("zip() argument 2 is shorter than argument 1"))
    );
    assert_eq!(
        facing(std::slice::from_ref(&tap), 2),
        Err(Error::value("zip() argument 2 is longer than argument 1"))
    );
    assert_eq!(facing(&[tap], 1), Ok(vec![false]));
}

#[test]
fn a_row_moved_and_turned_keeps_its_other_fields() {
    let mut drawn = row(
        "ptap",
        r(0, 0, 1000, 300),
        vec![Shape::new("tap", r(0, 0, 1000, 300), "vss")],
    );
    drawn.rail = Some(r(0, 50, 1000, 250));
    drawn.contact_rows = 2;
    drawn.end = 7;
    let moved = shifted(&drawn, 5, -10);
    assert_eq!(moved.active, r(5, -10, 1005, 290));
    assert_eq!(moved.rail, Some(r(5, 40, 1005, 240)));
    assert_eq!((moved.end, moved.contact_rows), (12, 2));
    let over = turned(&drawn).unwrap();
    assert_eq!((over.bottom, over.top), (-300, 0));
    assert_eq!(over.shapes[0].rect, r(0, -300, 1000, 0));
    assert_eq!(over.rail, Some(r(0, -250, 1000, -50)));
    assert_eq!((over.end, over.contact_rows), (7, 2));
}
