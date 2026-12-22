// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The assembly's refusal, in its own words, of a rail window's middle that
//! the rules would take past 64 bits.

use geometry::Rect;

use super::*;
use crate::request_testing;

const MOST: i64 = i64::MAX;

#[test]
fn a_rail_windows_middle_past_64_bits_is_refused() {
    // A pin that a choice's two cuts centre across its rail: its window
    // from the terminal's bottom to its top, less the pads' reach; its
    // middle within 64 bits where the pads stand about the point, and past
    // them where they stand far below it.
    let tech = Tech::new(request_testing::descriptor("sky130A")).expect("its rules");
    let held = RowsHeld {
        placed: None,
        rows_at: Ordered::new(),
        pin_rows: Ordered::new(),
        object_rows: Ordered::new(),
        pin_frames: Ordered::new(),
        object_frames: Ordered::new(),
        shape_rows: Ordered::new(),
        shape_tops: Ordered::new(),
        shape_frames: Ordered::new(),
        row_names: Vec::new(),
        free_rows: Vec::new(),
    };
    let terminal = Shape::new("m1", Rect::new(0, MOST - 1000, 100, MOST), "a");
    let about = [Region {
        x0: -5,
        y0: -5,
        x1: 5,
        y1: 5,
    }];
    let found = window(&tech, &held, "p", &terminal, &about, Some("y"), "").expect("a window");
    let found: Vec<(&str, &str, i128)> = found
        .iter()
        .map(|d| (d.before.as_str(), d.after.as_str(), d.distance))
        .collect();
    assert_eq!(
        found,
        vec![
            ("$zero", "p.x", 5),
            ("p.x", "$zero", -95),
            ("$zero", "p.y", 9223372036854775305),
            ("p.y", "$zero", -9223372036854775305),
        ]
    );
    // A window whose two edges' sum is odd, its middle rounded down, then
    // to the grid; and one of no height, which isn't centred.
    for (rect, pad, wanted) in [
        (
            Rect::new(0, 0, 100, 99),
            (-5, -5, 5, 5),
            [
                ("$zero", "p.x", 5),
                ("p.x", "$zero", -95),
                ("$zero", "p.y", 45),
                ("p.y", "$zero", -45),
            ],
        ),
        (
            Rect::new(0, 0, 100, 10),
            (-3, -3, 3, 7),
            [
                ("$zero", "p.x", 3),
                ("p.x", "$zero", -97),
                ("$zero", "p.y", 3),
                ("p.y", "$zero", -3),
            ],
        ),
    ] {
        let terminal = Shape::new("m1", rect, "a");
        let pads = [Region {
            x0: pad.0,
            y0: pad.1,
            x1: pad.2,
            y1: pad.3,
        }];
        let found = window(&tech, &held, "p", &terminal, &pads, Some("y"), "").expect("a window");
        let found: Vec<(&str, &str, i128)> = found
            .iter()
            .map(|d| (d.before.as_str(), d.after.as_str(), d.distance))
            .collect();
        assert_eq!(found, wanted);
    }
    // The first turned a quarter, a rail upright, as a cell's rail pin
    // after a quarter turn: centred across it in x, its middle rounded
    // down, then to the grid, and in y from its bottom to its top.
    let upright = Shape::new("m1", Rect::new(0, 0, 99, 100), "a");
    let found = window(&tech, &held, "p", &upright, &about, Some("x"), "").expect("a window");
    let found: Vec<(&str, &str, i128)> = found
        .iter()
        .map(|d| (d.before.as_str(), d.after.as_str(), d.distance))
        .collect();
    assert_eq!(
        found,
        vec![
            ("$zero", "p.x", 45),
            ("p.x", "$zero", -45),
            ("$zero", "p.y", 5),
            ("p.y", "$zero", -95),
        ]
    );
    let far = [Region {
        x0: -5,
        y0: -(1 << 62) - 10,
        x1: 5,
        y1: -(1 << 62),
    }];
    let Err(via_rows::Error::Layout(text)) =
        window(&tech, &held, "p", &terminal, &far, Some("y"), "")
    else {
        panic!("a refusal");
    };
    assert_eq!(
        text,
        "p: the middle of its native m1 pin window, 13835058055282163216 nm, past the 64 bits \
         in which the rules take a length"
    );
}
