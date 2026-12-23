// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Rows of cells placed across by line-ups, within one frame and among
//! several, and the tap row beside them.

use super::*;
use crate::declarations::Half;
use crate::native::fixtures::{beside_lined, cells_row, frame, given, mos, tap};

/// A row of cells named `name` of `names`, without an axis.
fn named_row(name: &str, names: &[&str]) -> Native {
    match cells_row(names) {
        Native::Instances(i) => Native::Instances(Instances {
            name: Value::from(name),
            ..i
        }),
        _ => unreachable!(),
    }
}

/// A line-up of row `a`'s pins on `net` with row `b`'s, each whole,
/// written at the diagram's line 9.
fn lined(a: &str, b: &str, net: &str) -> LineUp {
    let pins = |row: &str| Pins {
        row: row.to_string(),
        half: Half::Whole,
        net: net.to_string(),
        filter: None,
    };
    LineUp {
        a: pins(a),
        b: pins(b),
        source: Some("cells.stk:9".into()),
    }
}

/// Twice the middle across of `row`'s contact `name`.
fn twice_middle(row: &Row, name: &str) -> i64 {
    let found = row.contacts.iter().find(|c| c.name == name);
    let r = found.unwrap_or_else(|| panic!("{name}")).shape.rect;
    r.x0 + r.x1
}

#[test]
fn a_tap_row_spans_a_row_of_cells_lined_up_past_the_others() {
    // X3, a double 4.5 um wide whose output pin spans it, over X4, a
    // wide cell 4 um wide whose output pin stands 0.9 to 1.3 um in:
    // centred, X4 stands within X3's span; lined up by their outputs,
    // past its right end, and the tap row, a substrate tie in a frame
    // of no transistors, spans the rows of cells where they stand.
    for pdk in ["gf180mcuD", "sky130A"] {
        let rows = [
            named_row("upper", &["X3"]),
            named_row("lower", &["X4"]),
            tap("ground", "vss"),
        ];
        let place = |line_ups: &[LineUp]| {
            given(pdk, |given| {
                place(given, &rows, &[], None, &[], &[], line_ups, &[])
            })
        };
        let alone = place(&[]).expect("placed");
        let found = place(&[lined("upper", "lower", "out")]).expect("lined up");
        let [upper, lower, ground] = found.rows.as_slice() else {
            panic!("three rows");
        };
        assert_eq!(
            twice_middle(lower, "lower.X4.y"),
            twice_middle(upper, "upper.X3.y"),
            "{pdk}"
        );
        let across = |r: &Rect| (r.x0, r.x1);
        assert_eq!(
            across(&upper.envelope),
            across(&alone.rows[0].envelope),
            "{pdk}"
        );
        assert!(
            alone.rows[1].envelope.x1 <= alone.rows[0].envelope.x1,
            "{pdk}"
        );
        assert!(lower.envelope.x1 > upper.envelope.x1, "{pdk}");
        let rail = ground.rail.as_ref().expect("its rail").shape.rect;
        for spans in [ground.active, rail] {
            assert!(
                spans.x0 <= upper.envelope.x0.min(lower.envelope.x0)
                    && lower.envelope.x1 <= spans.x1,
                "{pdk} {spans} {}",
                lower.envelope
            );
        }
        assert!(ground.active.x1 > alone.rows[2].active.x1, "{pdk}");
    }
}

#[test]
fn a_line_up_places_rows_that_aren_t_neighbours_either_way_up_across_a_free_gap() {
    // A row between them, no gap pinned, and `b` above `a` or below it:
    // a meet of the same pins is refused, a line-up places them.
    let rows = [
        named_row("upper", &["X3"]),
        named_row("middle", &["X1"]),
        named_row("lower", &["X4"]),
    ];
    for (a, b) in [("upper", "lower"), ("lower", "upper")] {
        let found = given("sky130A", |given| {
            place(
                given,
                &rows,
                &[],
                None,
                &[],
                &[],
                &[lined(a, b, "out")],
                &[],
            )
        })
        .expect("lined up");
        assert_eq!(
            twice_middle(&found.rows[0], "upper.X3.y"),
            twice_middle(&found.rows[2], "lower.X4.y"),
            "{b} moved"
        );
    }
    let lined = lined("upper", "lower", "out");
    let meet = Meet {
        a: lined.a,
        b: lined.b,
        source: lined.source,
    };
    let found = given("sky130A", |given| {
        place(given, &rows, &[], None, &[], &[meet], &[], &[])
    });
    let Err(Failure::Error(Error::Rows(words))) = found else {
        panic!("a meet of rows that aren't neighbours is refused: {found:?}");
    };
    assert!(words.contains("aren't neighbours"), "{words}");
}

#[test]
fn a_line_up_places_a_row_within_one_frame_of_several_and_not_across_two() {
    // As in one frame, beside a frame of a tap and a transistor.
    for pdk in ["gf180mcuD", "sky130A"] {
        let cells = || vec![named_row("upper", &["X3"]), named_row("lower", &["X4"])];
        let line_ups = [lined("upper", "lower", "out")];
        let alone = given(pdk, |given| {
            place(given, &cells(), &[], None, &[], &[], &line_ups, &[])
        })
        .expect("one frame");
        let found = beside_lined(
            pdk,
            "top",
            &[
                frame("cells", cells()),
                frame(
                    "beside",
                    vec![tap("ground", "vss"), mos("nmos", "MN", "up")],
                ),
            ],
            &[],
            &line_ups,
        )
        .expect("a line-up of one frame's rows placed beside another frame");
        let at = |placed: &Placement| -> Vec<(String, i64)> {
            (placed.rows.iter())
                .flat_map(|r| r.placements.iter())
                .filter(|p| p.name != "MN")
                .map(|p| (p.name.clone(), p.transform.x))
                .collect()
        };
        assert_eq!(at(&found), at(&alone), "{pdk}");
        assert_eq!(found.frames[0].offset, 0, "{pdk}");
        let [upper, lower] = &found.rows[..2] else {
            panic!("the frame of cells' rows first");
        };
        assert_eq!(
            twice_middle(lower, "lower.X4.y"),
            twice_middle(upper, "upper.X3.y"),
            "{pdk}"
        );
    }
    // Rows of two frames, which stand beside each other by their gaps
    // and their alignment.
    let found = beside_lined(
        "sky130A",
        "top",
        &[
            frame("upper", vec![named_row("upper", &["X3"])]),
            frame("lower", vec![named_row("lower", &["X4"])]),
        ],
        &[],
        &[lined("upper", "lower", "out")],
    );
    let Err(Failure::Error(Error::Rows(words))) = found else {
        panic!("a line-up across frames is refused: {found:?}");
    };
    assert_eq!(
        words,
        "cells.stk:9: line_up(contact_set(upper, net(\"out\")), contact_set(lower, net(\"out\"))): it \
         lines up row 'upper' of frame 'upper' with row 'lower' of frame 'lower', but a \
         line_up places a row of cells within its frame: frames side by side stand beside \
         each other by their gaps and their alignment; place both rows in one frame"
    );
}
