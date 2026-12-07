// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of strip_edges.rs: each seam at its gap's middle but where a frame
// mirrored left to right needs it elsewhere, met as nearly as its gap
// allows, and at the middle where two mirrored neighbours' needs conflict.

use super::*;

fn plain(x0: i64, x1: i64) -> Framed {
    Framed { x0, x1, axis: None }
}

fn mirrored(x0: i64, x1: i64, axis: i64) -> Framed {
    Framed {
        x0,
        x1,
        axis: Some(axis),
    }
}

#[test]
fn frames_mirrored_nowhere_meet_at_their_gaps_middles_rounded_down() {
    let frames = [
        plain(-9_000, -1_003),
        plain(1_000, 5_000),
        plain(7_000, 9_000),
    ];
    assert_eq!(
        edges(&frames, -9_500, 9_500, 5),
        vec![(-9_500, -5), (-5, 6_000), (6_000, 9_500)]
    );
}

#[test]
fn a_first_frames_need_moves_its_seam_off_the_middle_to_mirror_the_box_edge() {
    // As the Miller OTA's core: its box edge 12315 nm left of its axis, its
    // gap's middle 11770 nm right of it.
    let frames = [mirrored(-11_000, 11_000, 0), plain(12_540, 36_000)];
    assert_eq!(
        edges(&frames, -12_315, 36_500, 5),
        vec![(-12_315, 12_315), (12_315, 36_500)]
    );
}

#[test]
fn a_need_past_the_gap_is_met_as_nearly_as_the_gap_allows() {
    let frames = [mirrored(-11_000, 11_000, 0), plain(13_000, 30_000)];
    assert_eq!(
        edges(&frames, -14_000, 30_000, 5),
        vec![(-14_000, 13_000), (13_000, 30_000)]
    );
}

#[test]
fn a_last_frames_need_moves_its_seam_to_mirror_the_box_edge() {
    let frames = [plain(0, 10_000), mirrored(13_000, 27_000, 20_000)];
    assert_eq!(
        edges(&frames, 0, 29_000, 5),
        vec![(0, 11_000), (11_000, 29_000)]
    );
}

#[test]
fn a_frame_between_two_seams_gets_the_second_at_the_firsts_mirror() {
    // The first gap's middle, 11250, lets the second gap mirror it, at
    // 29750, past that gap's middle, 29250.
    let frames = [
        plain(0, 10_000),
        mirrored(12_500, 28_500, 20_500),
        plain(30_000, 40_000),
    ];
    assert_eq!(
        edges(&frames, 0, 40_000, 5),
        vec![(0, 11_250), (11_250, 29_750), (29_750, 40_000)]
    );
}

#[test]
fn a_frame_between_two_seams_moves_the_first_where_the_next_gap_can_mirror_it() {
    // The first gap's middle, 11500, would need the second seam at 30500,
    // past the second gap's 30000: the first moves to 12000.
    let frames = [
        plain(0, 10_000),
        mirrored(13_000, 29_000, 21_000),
        plain(30_000, 40_000),
    ];
    assert_eq!(
        edges(&frames, 0, 40_000, 5),
        vec![(0, 12_000), (12_000, 30_000), (30_000, 40_000)]
    );
}

#[test]
fn two_mirrored_neighbours_that_agree_share_the_seam_that_both_need() {
    let frames = [
        mirrored(-11_000, 11_000, 0),
        mirrored(15_000, 43_000, 29_000),
    ];
    assert_eq!(
        edges(&frames, -12_000, 46_000, 5),
        vec![(-12_000, 12_000), (12_000, 46_000)]
    );
}

#[test]
fn two_mirrored_neighbours_that_conflict_meet_at_their_gaps_middle() {
    // The left needs the seam at 12000, the right at 14000.
    let frames = [
        mirrored(-11_000, 11_000, 0),
        mirrored(15_000, 43_000, 30_000),
    ];
    assert_eq!(
        edges(&frames, -12_000, 46_000, 5),
        vec![(-12_000, 13_000), (13_000, 46_000)]
    );
}

fn row_frame(name: &str, x0: i64, x1: i64) -> placed_rust_proto::ledare::rows::Frame {
    placed_rust_proto::ledare::rows::Frame {
        name: name.to_string(),
        envelope: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
            x0,
            y0: 0,
            x1,
            y1: 1_000,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn strip(frame: &str, axis_x: Option<i64>) -> FillStrip {
    FillStrip {
        frame: frame.to_string(),
        axis_x,
        ..Default::default()
    }
}

#[test]
fn span_stands_each_strip_at_its_frames_edges_of_its_own_axis() {
    let rows = Rows {
        frames: vec![
            row_frame("core", -11_000, 11_000),
            row_frame("second", 12_540, 36_000),
        ],
        ..Default::default()
    };
    let mut strips = [strip("core", Some(0)), strip("second", None)];
    span(&mut strips, &rows, -12_315, 36_500, 5).unwrap();
    let edges: Vec<(i64, i64)> = strips.iter().map(|s| (s.x0, s.x1)).collect();
    assert_eq!(edges, vec![(-12_315, 12_315), (12_315, 36_500)]);
}

#[test]
fn span_refuses_strips_of_other_frames_than_the_rows() {
    let rows = Rows {
        frames: vec![row_frame("core", 0, 10), row_frame("second", 20, 30)],
        ..Default::default()
    };
    let mut strips = [strip("core", None)];
    assert_eq!(
        span(&mut strips, &rows, 0, 30, 5),
        Err(
            "the strip of the frame (none) stands where the rows place the frame second"
                .to_string()
        )
    );
}
