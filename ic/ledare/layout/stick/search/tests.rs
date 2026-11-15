//! Tests of the channels and the write-back, on diagrams read with
//! search_test.proto's parameters, which they read none of.

use std::sync::Arc;

use stick_frontend::{
    DescriptorPool, Document, Edit, Pdk, Place, RowsEntry, Schema, Which, apply, print, read,
};

use crate::channels::{self, Channel, List};
use crate::outcome::{area, said};
use crate::report::{
    Cell, DrawReport, FailureKind, FrameReport, Freed, Outcome, Stage, TrackReport, WireReport,
};
use crate::writeback::{At, Placed, list_edits, write_back};

fn schema() -> Schema {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("SEARCH_TEST_DESCRIPTORS").expect("SEARCH_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("the descriptor set");
    let pool = Arc::new(DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap());
    let pdks = [Pdk::new("gf180mcuD")];
    Schema::new(
        &pool,
        "ledare.stick_search_test.SearchTestParameters",
        &pdks,
    )
    .unwrap()
}

/// A frame of `rows` between a rail at its top and one at its bottom, with
/// columns `c1` to `c6` of net "a".
fn diagram(rows: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(top, bottom),
                c1 := column(\"a\"),
                c2 := column(\"a\"),
                c3 := column(\"a\"),
                c4 := column(\"a\"),
                c5 := column(\"a\"),
                c6 := column(\"a\"),
                right_end(top, bottom),
            ],
            rows = [
                top := rail(\"a\", c1, c2, c3, c4, c5, c6),
{rows}                bottom := rail(\"a\", c1, c2, c3, c4, c5, c6),
            ],
        ),
    ],
)
"
    )
}

fn document(text: &str) -> Document {
    read(text, &schema()).expect("the diagram reads")
}

fn at(y: i64, x_low: i64, x_high: i64) -> Option<At> {
    Some(At {
        y,
        x_low,
        x_high,
        layer: "m2".to_string(),
    })
}

fn track(label: &str, wires: Vec<Option<At>>) -> Placed {
    Placed {
        label: label.to_string(),
        wires,
    }
}

fn labelled(edits: &[Edit]) -> Vec<String> {
    edits.iter().map(ToString::to_string).collect()
}

/// A fresh label of a split's new track, after its track.
fn fresh(base: &str) -> String {
    format!("{base}_2")
}

#[test]
fn a_rows_own_tracks_go_with_the_channels_around_it() {
    let text = diagram(
        "                t1 := track(wire(\"a\", c1, c2)),
                t2 := track(wire(\"a\", c3, c4)),
                pair := row(
                    \"M1 M2\",
                    above = [ta := track(wire(\"a\", c1, c2))],
                    below = [tb := track(wire(\"a\", c3, c4))],
                    sd = \"up\",
                ),
                t3 := track(wire(\"a\", c5, c6)),
",
    )
    .replace("left_end(top, bottom)", "left_end(top, pair, bottom)")
    .replace("right_end(top, bottom)", "right_end(top, pair, bottom)");
    let found = channels::channels(&document(&text));
    let list = |place: channels::Place, tracks: &[&str]| List {
        place,
        tracks: tracks.iter().map(|t| t.to_string()).collect(),
    };
    assert_eq!(
        found,
        [
            Channel {
                frame: 0,
                name: "between `top` and `pair`".to_string(),
                lists: vec![
                    list(channels::Place::Run, &["t1", "t2"]),
                    list(channels::Place::Above("pair".to_string()), &["ta"]),
                ],
            },
            Channel {
                frame: 0,
                name: "between `pair` and `bottom`".to_string(),
                lists: vec![
                    list(channels::Place::Below("pair".to_string()), &["tb"]),
                    list(channels::Place::Run, &["t3"]),
                ],
            },
        ]
    );
}

#[test]
fn tracks_are_moved_to_the_order_of_their_heights() {
    let edits = list_edits(
        &[
            track("t1", vec![at(100, 0, 10)]),
            track("t2", vec![at(500, 0, 10)]),
            track("t3", vec![at(300, 20, 30)]),
        ],
        &mut fresh,
    );
    assert_eq!(
        labelled(&edits),
        ["move t2 --above=t1", "move t3 --above=t1"]
    );
}

#[test]
fn neighbours_at_overlapping_heights_that_dont_pass_are_merged() {
    // t2's wire stands right of t1's, at its height: merged, t1's first.
    let edits = list_edits(
        &[
            track("t1", vec![at(300, 0, 10)]),
            track("t2", vec![at(300, 20, 30), None]),
        ],
        &mut fresh,
    );
    assert_eq!(
        edits,
        [Edit::Merge {
            upper: "t1".to_string(),
            lower: "t2".to_string(),
            order: vec![Which::Upper, Which::Lower, Which::Lower],
        }]
    );
    // Its wire left of t1's: t2's first, its wire that doesn't stand after
    // it.
    let edits = list_edits(
        &[
            track("t1", vec![at(300, 40, 50)]),
            track("t2", vec![at(300, 0, 10), None]),
        ],
        &mut fresh,
    );
    assert_eq!(labelled(&edits), ["merge t1 t2 --order=lower,lower,upper"]);
    // Wires that pass each other on one layer aren't merged.
    let edits = list_edits(
        &[
            track("t1", vec![at(300, 0, 30)]),
            track("t2", vec![at(300, 20, 50)]),
        ],
        &mut fresh,
    );
    assert_eq!(labelled(&edits), Vec::<String>::new());
    // Nor are wires at heights apart.
    let edits = list_edits(
        &[
            track("t1", vec![at(500, 0, 10)]),
            track("t2", vec![at(300, 20, 30)]),
        ],
        &mut fresh,
    );
    assert!(edits.is_empty(), "{edits:?}");
}

#[test]
fn a_track_on_both_sides_of_another_is_split() {
    // t1 stands at 500 and 100, t2 at 300 between: t1's lower wire goes to
    // a new track below it, which t2 then stands above.
    let edits = list_edits(
        &[
            track("t1", vec![at(500, 0, 10), at(100, 20, 30)]),
            track("t2", vec![at(300, 0, 30)]),
        ],
        &mut fresh,
    );
    assert_eq!(
        edits,
        [
            Edit::Split {
                track: "t1".to_string(),
                wires: vec![1],
                new: Which::Lower,
                label: "t1_2".to_string(),
            },
            Edit::Move {
                track: "t2".to_string(),
                to: Place::Above("t1_2".to_string()),
            },
        ]
    );
}

#[test]
fn a_freed_lowering_is_written_back_as_edits_that_apply() {
    let text = diagram(
        "                t1 := track(wire(\"a\", c1, c2)),
                t2 := track(wire(\"a\", c3, c4)),
                t3 := track(wire(\"a\", c5, c6), wire(\"a\", c1, c2, layer = \"m4\")),
",
    );
    let document = document(&text);
    // Each track's wires' ranges, as the draw report gives them.
    let ranges: Vec<(String, Vec<(u32, u32)>)> = document.layout.frames[0]
        .thing
        .rows
        .iter()
        .filter_map(|entry| match entry {
            RowsEntry::Track(t) => Some((
                t.label.as_ref().unwrap().value.clone(),
                t.thing
                    .wires
                    .iter()
                    .map(|w| (w.range.start, w.range.end))
                    .collect(),
            )),
            _ => None,
        })
        .collect();
    let wire = |track: usize, k: usize, y: i64, x: (i64, i64), layer: &str| WireReport {
        start: ranges[track].1[k].0,
        end: ranges[track].1[k].1,
        y,
        x_low: x.0,
        x_high: x.1,
        layer: layer.to_string(),
        ..Default::default()
    };
    // The lowering stood t3's first wire on top, t1 at its own height to the
    // left of t2, and t3's second wire at the bottom: t3 is split, t1 and t2
    // merged.
    let report = DrawReport {
        frames: vec![FrameReport {
            tracks: vec![
                TrackReport {
                    label: "t1".into(),
                    wires: vec![wire(0, 0, 300, (0, 100), "m2")],
                    ..Default::default()
                },
                TrackReport {
                    label: "t2".into(),
                    wires: vec![wire(1, 0, 300, (200, 300), "m2")],
                    ..Default::default()
                },
                TrackReport {
                    label: "t3".into(),
                    wires: vec![
                        wire(2, 0, 500, (400, 500), "m2"),
                        wire(2, 1, 100, (0, 100), "m4"),
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let edits = write_back(&document, &report, |_| true);
    assert_eq!(
        labelled(&edits),
        [
            "split t3 t3_2 --below --wires=2",
            "move t3 --above=t1",
            "merge t1 t2 --order=upper,lower",
        ]
    );
    let mut edited = document.clone();
    for one in &edits {
        edited = apply(&edited, one).expect("each edit applies");
    }
    let printed = print(&edited);
    assert!(
        printed.contains(
            "                t3 := track(wire(\"a\", c5, c6)),
                t1 := track(wire(\"a\", c1, c2), wire(\"a\", c3, c4)),
                t3_2 := track(wire(\"a\", c1, c2, layer = \"m4\")),
"
        ),
        "{printed}"
    );
    // Lists whose tracks aren't all freed are left as written.
    assert!(write_back(&document, &report, |t| t == "t1").is_empty());
}

#[test]
fn a_failed_draw_has_no_area_whatever_cell_its_report_keeps() {
    let cell = Cell {
        width: 2000,
        height: 3000,
        area: 6_000_000,
        ..Default::default()
    };
    let report = |outcome: Outcome| DrawReport {
        outcome: outcome.into(),
        cell: cell.clone().into(),
        ..Default::default()
    };
    let passed = report(Outcome {
        passed: true,
        ..Default::default()
    });
    assert_eq!(area(&passed), Some(6.0));
    assert_eq!(said(&passed), "6.0 µm² (2.000 × 3.000 µm)");
    // `finish` failed after the lowering, which left the cell's geometry in
    // the report: no area, and the failure said.
    let finish = report(Outcome {
        stage: Stage::FINISH.into(),
        message: "top1 is in two unconnected pieces".into(),
        ..Default::default()
    });
    assert_eq!(area(&finish), None);
    assert_eq!(said(&finish), "FINISH fails");
    // A freed lowering at a limit needs raised limits; a strict one fails.
    let mut limit = report(Outcome {
        stage: Stage::LOWERING.into(),
        kind: FailureKind::WORK_LIMIT.into(),
        ..Default::default()
    });
    assert_eq!(area(&limit), None);
    assert_eq!(said(&limit), "lowering fails (WORK_LIMIT)");
    limit.freed = Freed {
        all: true,
        ..Default::default()
    }
    .into();
    assert_eq!(said(&limit), "needs raised limits (WORK_LIMIT)");
}
