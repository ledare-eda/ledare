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
    assert_eq!(line.rating.as_known(), Some(Rating::NOTE));
    assert_eq!(line.check, MIRRORED_TITLE);
    assert_eq!(
        line.result,
        "0 squares of the top cell's own fill mirrored across the middle, against 0 across the \
         axis alone"
    );
    assert!(line.items.is_empty());
}

#[test]
fn mirrored_fill_lists_each_layer_as_ungraded_note_outside_the_pass_tally() {
    use report_rust_proto::ledare::{MirroredFill, MirroredFillLayer};
    let layer = |name: &str, across_middle: u64, across_axis: u64| MirroredFillLayer {
        layer: name.into(),
        across_middle,
        across_axis,
        ..Default::default()
    };
    // All-dropped case (e.g. sky130A OTA with flag forced: 0 vs 18): must be
    // rated Note, not OK, and left out of the Rules heading tally.
    let report = SignoffReport {
        mirrored_fill: vec![MirroredFill {
            layers: vec![layer("m4", 0, 14), layer("m5", 0, 4)],
            ..Default::default()
        }],
        ..Default::default()
    };
    let line = fill_mirrored_line(&report);
    assert_eq!(line.rating.as_known(), Some(Rating::NOTE));
    assert_eq!(
        line.result,
        "0 squares of the top cell's own fill mirrored across the middle, against 18 across the \
         axis alone: 0 on m4 (against 14) and 0 on m5 (against 4)"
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
                "0 squares of the top cell's own fill across the middle, against 14 across the \
                 axis alone"
            ),
            (
                "m5",
                "squares",
                0.0,
                "squares",
                "0 squares of the top cell's own fill across the middle, against 4 across the \
                 axis alone"
            ),
        ]
    );
    assert!(line.items.iter().all(|i| !i.over && i.places.is_empty()));

    // Heading summary must not count the ungraded Note line in the pass tally.
    let ok_line = single("DRC", "", note("No violations"), Rating::OK);
    let (summary_words, counts) = crate::heading::summary(&[ok_line.clone(), line.clone()]);
    assert_eq!(summary_words, "1 OK");
    assert_eq!(counts.len(), 1);
    assert_eq!(counts[0].rating.as_known(), Some(Rating::OK));
    assert_eq!(counts[0].lines, 1);
    assert_eq!(
        crate::render::rated(&line).expect("rendered"),
        "Fill mirrored across the middle: Note"
    );

    // Singular "1 square" when total or a layer holds 1.
    let single_report = SignoffReport {
        mirrored_fill: vec![MirroredFill {
            layers: vec![layer("m4", 1, 2)],
            ..Default::default()
        }],
        ..Default::default()
    };
    let single_line = fill_mirrored_line(&single_report);
    assert_eq!(single_line.rating.as_known(), Some(Rating::NOTE));
    assert_eq!(
        single_line.result,
        "1 square of the top cell's own fill mirrored across the middle, against 2 across the \
         axis alone: 1 on m4 (against 2)"
    );
    assert_eq!(
        single_line.items[0].detail,
        "1 square of the top cell's own fill across the middle, against 2 across the axis alone"
    );

    // Failed axis-only comparison run: still rated Note and left out of the
    // Rules heading's counts, reporting the top cell's own fill count beside
    // why the comparison count couldn't be made.
    let degraded_report = SignoffReport {
        mirrored_fill: vec![MirroredFill {
            layers: vec![layer("m4", 44, 0), layer("m5", 28, 0)],
            comparison_error: "gf180mcuD's fill of mirror_bank failed: klayout exited 1".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let degraded_line = fill_mirrored_line(&degraded_report);
    assert_eq!(degraded_line.rating.as_known(), Some(Rating::NOTE));
    assert_eq!(
        degraded_line.result,
        "the top cell's own fill mirrored across the middle: 72 squares; the count with the fill \
         mirrored across its axis alone couldn't be made: gf180mcuD's fill of mirror_bank failed: \
         klayout exited 1"
    );
    assert_eq!(degraded_line.items.len(), 2);
    assert_eq!(
        degraded_line.items[0].detail,
        "44 squares of the top cell's own fill across the middle (the count across the axis alone \
         couldn't be made)"
    );
    let (degraded_summary, degraded_counts) =
        crate::heading::summary(&[ok_line.clone(), degraded_line]);
    assert_eq!(degraded_summary, "1 OK");
    assert_eq!(degraded_counts.len(), 1);

    let degraded_zero_report = SignoffReport {
        mirrored_fill: vec![MirroredFill {
            layers: Vec::new(),
            comparison_error: "magic exited 1".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let degraded_zero = fill_mirrored_line(&degraded_zero_report);
    assert_eq!(degraded_zero.rating.as_known(), Some(Rating::NOTE));
    assert_eq!(
        degraded_zero.result,
        "the top cell's own fill mirrored across the middle: 0 squares; the count with the fill \
         mirrored across its axis alone couldn't be made: magic exited 1"
    );
    assert!(degraded_zero.items.is_empty());
}

#[test]
fn mirrored_fill_of_strips_names_the_frames_whose_strips_are_mirrored_top_to_bottom() {
    use report_rust_proto::ledare::{MirroredFill, MirroredFillLayer};
    let layer = |name: &str, across_middle: u64, across_axis: u64| MirroredFillLayer {
        layer: name.into(),
        across_middle,
        across_axis,
        ..Default::default()
    };
    let report = SignoffReport {
        mirrored_fill: vec![MirroredFill {
            layers: vec![layer("m4", 40, 46), layer("m5", 2, 2)],
            frames: vec!["input".into(), "output".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let line = fill_mirrored_line(&report);
    // The same line, key and place as a layout of one frame's, rated Note.
    assert_eq!(line.rating.as_known(), Some(Rating::NOTE));
    assert_eq!(line.family.as_known(), Some(Family::FILL_MIRRORED));
    assert_eq!(
        (line.key.as_str(), line.check.as_str()),
        ("fill_mirrored", MIRRORED_TITLE)
    );
    assert_eq!(line.by, MIRRORED_STRIPS_BY);
    assert_eq!(
        line.result,
        "42 squares of the top cell's own fill with the strips of the frames input and output \
         mirrored top to bottom, against 48 with no strip mirrored top to bottom: 40 on m4 \
         (against 46) and 2 on m5 (against 2)"
    );
    let details: Vec<&str> = line.items.iter().map(|i| i.detail.as_str()).collect();
    assert_eq!(
        details,
        [
            "40 squares of the top cell's own fill as its strips are mirrored, against 46 with \
             no strip mirrored top to bottom",
            "2 squares of the top cell's own fill as its strips are mirrored, against 2 with no \
             strip mirrored top to bottom",
        ]
    );
    let ok_line = single("DRC", "", note("No violations"), Rating::OK);
    let (summary, counts) = crate::heading::summary(&[ok_line.clone(), line]);
    assert_eq!((summary.as_str(), counts.len()), ("1 OK", 1));

    // One frame, and no square in either count.
    let one = SignoffReport {
        mirrored_fill: vec![MirroredFill {
            frames: vec!["cmfb".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let one_line = fill_mirrored_line(&one);
    assert_eq!(one_line.rating.as_known(), Some(Rating::NOTE));
    assert_eq!(
        one_line.result,
        "0 squares of the top cell's own fill with the strip of the frame cmfb mirrored top to \
         bottom, against 0 with no strip mirrored top to bottom"
    );
    assert!(one_line.items.is_empty());

    // The count with no strip mirrored top to bottom failed.
    let degraded = SignoffReport {
        mirrored_fill: vec![MirroredFill {
            layers: vec![layer("m4", 40, 0)],
            frames: vec!["input".into()],
            comparison_error: "KLayout exited unsuccessfully".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let degraded_line = fill_mirrored_line(&degraded);
    assert_eq!(degraded_line.rating.as_known(), Some(Rating::NOTE));
    assert_eq!(
        degraded_line.result,
        "the top cell's own fill with the strip of the frame input mirrored top to bottom: 40 \
         squares; the count with no strip mirrored top to bottom couldn't be made: KLayout \
         exited unsuccessfully"
    );
    assert_eq!(
        degraded_line.items[0].detail,
        "40 squares of the top cell's own fill as its strips are mirrored (the count with no \
         strip mirrored top to bottom couldn't be made)"
    );
    let (summary, counts) = crate::heading::summary(&[ok_line, degraded_line]);
    assert_eq!((summary.as_str(), counts.len()), ("1 OK", 1));
}
