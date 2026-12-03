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

#[test]
fn a_layout_not_mirrored_across_the_middle_has_no_mirrored_fill_line() {
    let line = fill_mirrored_line(&SignoffReport::default());
    assert_eq!(line.rating.as_known(), Some(UNLISTED));
    assert_eq!(line.family.as_known(), Some(Family::FILL_MIRRORED));
    assert_eq!(line.key, "fill_mirrored");
}

#[test]
fn mirrored_fill_with_zero_squares_in_both_runs_is_still_listed() {
    use report_rust_proto::ledare::MirroredFill;
    let report = SignoffReport {
        mirrored_fill: vec![MirroredFill::default()],
        ..Default::default()
    };
    let line = fill_mirrored_line(&report);
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert_eq!(line.check, MIRRORED_TITLE);
    assert_eq!(
        line.result,
        "0 squares mirrored across the middle, against 0 across the axis alone"
    );
    assert!(line.items.is_empty());
}

#[test]
fn mirrored_fill_lists_each_layer_against_across_the_axis_alone() {
    use report_rust_proto::ledare::{MirroredFill, MirroredFillLayer};
    let layer = |name: &str, across_middle: u64, across_axis: u64| MirroredFillLayer {
        layer: name.into(),
        across_middle,
        across_axis,
        ..Default::default()
    };
    let report = SignoffReport {
        mirrored_fill: vec![MirroredFill {
            layers: vec![layer("m4", 0, 14), layer("m5", 0, 4)],
            ..Default::default()
        }],
        ..Default::default()
    };
    let line = fill_mirrored_line(&report);
    assert_eq!(line.rating.as_known(), Some(Rating::OK));
    assert_eq!(
        line.result,
        "0 squares mirrored across the middle, against 18 across the axis alone: 0 on m4 (against \
         14) and 0 on m5 (against 4)"
    );
    let items: Vec<(&str, &str, f64, &str, &str)> = line
        .items
        .iter()
        .map(|i| {
            (
                i.item.as_str(),
                i.quantity.as_str(),
                i.value,
                i.unit.as_str(),
                i.detail.as_str(),
            )
        })
        .collect();
    assert_eq!(
        items,
        [
            (
                "m4",
                "squares",
                0.0,
                "squares",
                "0 squares across the middle, against 14 across the axis alone"
            ),
            (
                "m5",
                "squares",
                0.0,
                "squares",
                "0 squares across the middle, against 4 across the axis alone"
            ),
        ]
    );
    assert!(line.items.iter().all(|i| !i.over && i.places.is_empty()));

    // Singular "1 square" when total or a layer holds 1.
    let single_report = SignoffReport {
        mirrored_fill: vec![MirroredFill {
            layers: vec![layer("m4", 1, 2)],
            ..Default::default()
        }],
        ..Default::default()
    };
    let single_line = fill_mirrored_line(&single_report);
    assert_eq!(
        single_line.result,
        "1 square mirrored across the middle, against 2 across the axis alone: 1 on m4 (against 2)"
    );
    assert_eq!(
        single_line.items[0].detail,
        "1 square across the middle, against 2 across the axis alone"
    );
}
