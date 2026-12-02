// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The line of the blocks' fill that gave way under the layout's metal.

use report_rust_proto::ledare::RemovedLayer;

use super::*;

fn removed(path: &str, cell: &str, layers: &[(&str, u64)]) -> RemovedFill {
    RemovedFill {
        path: path.into(),
        cell: cell.into(),
        layers: layers
            .iter()
            .map(|&(layer, polygons)| RemovedLayer {
                layer: layer.into(),
                polygons,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_layout_whose_blocks_fill_gave_nothing_up_has_no_line() {
    let line = fill_removed_line(&SignoffReport::default());
    assert_eq!(line.rating.as_known(), Some(UNLISTED));
    assert_eq!(line.family.as_known(), Some(Family::FILL_REMOVED));
    assert_eq!(line.key, "fill_removed");
}

#[test]
fn each_placement_that_gave_squares_up_is_listed_by_its_path_and_layers() {
    let report = SignoffReport {
        removed_fill: vec![
            removed("X1", "unit", &[("m3", 7), ("m4", 1)]),
            removed("X3/XA[0,2]", "leaf", &[("m5", 1)]),
        ],
        ..Default::default()
    };
    let line = fill_removed_line(&report);
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert_eq!(line.check, TITLE);
    assert_eq!(
        line.result,
        "Its blocks' fill gave way to its metal over them, in 2 placements: X1 (unit), 7 \
         squares on m3 and 1 on m4; X3/XA[0,2] (leaf), 1 square on m5"
    );
    let items: Vec<(&str, &str, f64, &str)> = line
        .items
        .iter()
        .map(|i| {
            (
                i.item.as_str(),
                i.quantity.as_str(),
                i.value,
                i.unit.as_str(),
            )
        })
        .collect();
    assert_eq!(
        items,
        [
            ("X1", "m3", 7.0, "squares"),
            ("X1", "m4", 1.0, "squares"),
            ("X3/XA[0,2]", "m5", 1.0, "squares"),
        ]
    );
    assert!(
        line.items
            .iter()
            .all(|i| !i.over && i.places[0].cell == i.item)
    );
    let details: Vec<&str> = line.items.iter().map(|i| i.detail.as_str()).collect();
    assert_eq!(
        details,
        ["7 squares of unit", "1 square of unit", "1 square of leaf"]
    );
}
