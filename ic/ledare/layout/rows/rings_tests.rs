//! The rings' tests that reach a stage alone: the columns of a ring that a
//! cell records, drawn again between its net's tap rows ([`recorded`]).
//! Where the placement puts a ring's columns, and what it refuses of a
//! ring, are native_test.py's, through the placement.

use super::*;
use crate::building::shifted;
use crate::fixtures::{PDKS, tech};

/// A tap row of `column`'s kind and net, from `x0` to `x1`, at `y`.
fn tap_row(tech: &Tech, column: &Column<'_>, (x0, x1): (i64, i64), y: i64) -> mos::Row {
    let row = mos::tap_row(
        tech,
        LeastRows::default(),
        column.kind,
        column.net,
        x0,
        x1,
        TapOptions {
            rail_width: column.rail_width,
            contact_rows: column.contact_rows,
            array_across: false,
            height: 0,
        },
    )
    .expect("the tap row draws");
    shifted(&row, 0, y)
}

/// The columns of a ring that a cell records are those that stand where
/// it records them ([`standing`]), drawn between its tap rows ([`drawn`]):
/// each column's tap from where its left edge stands, as wide as the
/// columns stand, from the bottom tap row's tap to the top one's, of one
/// and of two rows of contacts, between two tap rows and three.
#[test]
fn a_recorded_ring_s_columns_stand_where_it_records_them() {
    for name in PDKS {
        let tech = tech(name);
        let least = LeastRows::default();
        for (kind, net) in [("ptap", "vss"), ("ntap", "vdd")] {
            for contact_rows in [1, 2] {
                for spans in [1, 2] {
                    let column = Column {
                        kind,
                        net,
                        contact_rows,
                        rail_width: 0,
                        tap_width: 0,
                    };
                    let (left, right) = (-3000, 2500);
                    let standing = standing(&tech, least, left, right, &column).unwrap();
                    let across = (left, right + standing.width);
                    let taps: Vec<mos::Row> = (0..=spans)
                        .map(|k| tap_row(&tech, &column, across, 4000 * k))
                        .collect();
                    let found = recorded(&tech, least, (left, right), &column, &taps).unwrap();
                    let what = format!("{name}, {kind}, {contact_rows} rows, {spans} spans");
                    assert_eq!(
                        found,
                        drawn(&standing, &tech, least, &taps).unwrap(),
                        "{what}"
                    );
                    let mut columns: Vec<Rect> = found
                        .iter()
                        .filter(|s| s.layer == "tap")
                        .map(|s| s.rect)
                        .collect();
                    columns.sort_by_key(|r| r.x0);
                    assert_eq!(columns.len(), 2, "{what}");
                    let (bottom, top) = (taps[0].active, taps[spans as usize].active);
                    for (column, x0) in columns.iter().zip([left, right]) {
                        assert_eq!((column.x0, column.width()), (x0, standing.width), "{what}");
                        assert!(column.y0 <= bottom.y1 && column.y1 >= top.y0, "{what}");
                    }
                }
            }
        }
    }
}
