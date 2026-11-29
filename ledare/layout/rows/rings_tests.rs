// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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

/// A ring's tap rows whose columns' spans of contacts would pass 64 bits
/// are refused, as its columns' edges are: two rows overlapping at the top
/// edge, where the span starts a contact's space above the lower one's
/// contacts, and one span longer than 64 bits hold, from near i64::MIN to
/// near i64::MAX.
#[test]
fn a_ring_s_spans_past_64_bits_are_refused() {
    for name in PDKS {
        let tech = tech(name);
        let least = LeastRows::default();
        let column = Column {
            kind: "ptap",
            net: "vss",
            contact_rows: 1,
            rail_width: 0,
            tap_width: 0,
        };
        let past = Err(Error::past_64_bits());
        let nominal = tap_row(&tech, &column, (0, 20_000), 0);
        for below in 1..=3 {
            let taps = [
                tap_row(&tech, &column, (0, 20_000), i64::MAX - nominal.top - below),
                tap_row(&tech, &column, (0, 20_000), i64::MAX - nominal.top),
            ];
            let found = recorded(&tech, least, (0, 19_000), &column, &taps);
            assert_eq!(found, past, "{name}, {below}");
        }
        // And at the bottom edge, where the span ends a contact's space
        // below the upper one's contacts.
        for above in 1..=3 {
            let taps = [
                tap_row(&tech, &column, (0, 20_000), i64::MIN - nominal.bottom),
                tap_row(
                    &tech,
                    &column,
                    (0, 20_000),
                    i64::MIN - nominal.bottom + above,
                ),
            ];
            let found = recorded(&tech, least, (0, 19_000), &column, &taps);
            assert_eq!(found, past, "{name}, {above}");
        }
        let tall = [
            tap_row(&tech, &column, (0, 20_000), i64::MIN + 10_000),
            tap_row(&tech, &column, (0, 20_000), i64::MAX - 10_000),
        ];
        let found = recorded(&tech, least, (0, 19_000), &column, &tall);
        assert_eq!(found, past, "{name}");
        // At either edge, as far apart as a span holds: drawn.
        let apart = 4 * (nominal.top - nominal.bottom) + 100_000;
        for y in [i64::MIN - nominal.bottom, i64::MAX - nominal.top - apart] {
            let taps = [
                tap_row(&tech, &column, (0, 20_000), y),
                tap_row(&tech, &column, (0, 20_000), y + apart),
            ];
            assert!(
                recorded(&tech, least, (0, 19_000), &column, &taps).is_ok(),
                "{name}"
            );
        }
    }
}

/// A recorded ring's columns at the 64-bit edges ([`standing`]): each of
/// the four edges, the outer ones and the inner ones, exactly at the edge
/// stands, and a nanometre past it is refused as past 64 bits, where the
/// crate's overflow checks panicked.
#[test]
fn a_ring_s_columns_past_64_bits_are_refused() {
    for name in PDKS {
        let tech = tech(name);
        let least = LeastRows::default();
        let column = Column {
            kind: "ptap",
            net: "vss",
            contact_rows: 1,
            rail_width: 0,
            tap_width: 0,
        };
        let at = |left: i64, right: i64| standing(&tech, least, left, right, &column);
        // Each column's shapes reach from `low` to `high` of its tap's left
        // edge, each held in 64 bits.
        let origin = at(0, 0).unwrap();
        let (low, high) = (origin.outer_left, origin.outer_right);
        assert!(low <= 0 && high >= origin.inner.0, "{name}");
        let past = Err(Error::past_64_bits());
        // The right column at the top, then the left one.
        assert_eq!(
            at(0, i64::MAX - high).unwrap().outer_right,
            i64::MAX,
            "{name}"
        );
        assert_eq!(at(0, i64::MAX - high + 1), past, "{name}");
        assert!(at(i64::MAX - high, 0).is_ok(), "{name}");
        assert_eq!(at(i64::MAX - high + 1, 0), past, "{name}");
        // The left column at the bottom, then the right one.
        assert_eq!(
            at(i64::MIN - low, 0).unwrap().outer_left,
            i64::MIN,
            "{name}"
        );
        assert!(at(0, i64::MIN - low).is_ok(), "{name}");
        if low < 0 {
            assert_eq!(at(i64::MIN - low - 1, 0), past, "{name}");
            assert_eq!(at(0, i64::MIN - low - 1), past, "{name}");
        }
        // Drawn between two tap rows there, its columns stand; one further,
        // refused (where the columns' edges once passed 64 bits as the
        // columns were drawn).
        let taps = [
            tap_row(&tech, &column, (0, 20_000), 0),
            tap_row(&tech, &column, (0, 20_000), 10_000),
        ];
        let drawn = |left: i64, right: i64| recorded(&tech, least, (left, right), &column, &taps);
        for (left, right) in [
            (i64::MAX - high, 0),
            (0, i64::MIN - low),
            (i64::MIN - low, i64::MAX - high),
        ] {
            assert!(drawn(left, right).is_ok(), "{name}");
        }
        let refused = drawn(i64::MAX - origin.inner.0, 0).map(|_| ());
        assert_eq!(refused, Err(Error::past_64_bits()), "{name}");
    }
}
