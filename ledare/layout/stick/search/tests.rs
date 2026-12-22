// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the channels and the write-back, on diagrams read with
//! search_test.proto's parameters, which they read none of.

use std::sync::Arc;

use stick_frontend::{
    DescriptorPool, Document, Edit, Pdk, Place, RowsEntry, Schema, Which, apply, print, read,
};

use crate::channels::{self, Channel, List};
use crate::outcome::{area, said};
use crate::report::limit_met::Limit;
use crate::report::{
    Cell, DrawReport, FailureKind, FrameReport, Freed, LimitMet, Limits, Outcome, Stage,
    TrackReport, WireReport,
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
                c1 := column(net(\"a\")),
                c2 := column(net(\"a\")),
                c3 := column(net(\"a\")),
                c4 := column(net(\"a\")),
                c5 := column(net(\"a\")),
                c6 := column(net(\"a\")),
                right_end(top, bottom),
            ],
            rows = [
                top := rail(net(\"a\"), c1, c2, c3, c4, c5, c6),
{rows}                bottom := rail(net(\"a\"), c1, c2, c3, c4, c5, c6),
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
        "                t1 := track(wire(net(\"a\"), c1, c2)),
                t2 := track(wire(net(\"a\"), c3, c4)),
                pair := row(
                    \"M1 M2\",
                    above = [ta := track(wire(net(\"a\"), c1, c2))],
                    below = [tb := track(wire(net(\"a\"), c3, c4))],
                    sd = \"up\",
                ),
                t3 := track(wire(net(\"a\"), c5, c6)),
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

/// A row of cells' own tracks are lists of its channels, as a row of
/// transistors' are, and a freed lowering's heights are written back into
/// them, the row's `mirrored` and `turned` kept.
#[test]
fn a_row_of_cells_own_tracks_are_written_back_in_their_lists() {
    let text = diagram(
        "                stages := cells(
                    \"X1 X2\",
                    mirrored = [part(\"X1\")],
                    turned = {part(\"X2\"): 90},
                    above = [
                        ua1 := track(wire(net(\"a\"), c1, c2)),
                        ua2 := track(wire(net(\"a\"), c3, c4)),
                    ],
                    below = [
                        ub1 := track(wire(net(\"a\"), c1, c2)),
                        ub2 := track(wire(net(\"a\"), c5, c6)),
                    ],
                ),
",
    )
    .replace("left_end(top, bottom)", "left_end(top, stages, bottom)")
    .replace("right_end(top, bottom)", "right_end(top, stages, bottom)");
    let document = document(&text);
    let list = |place: channels::Place, tracks: &[&str]| List {
        place,
        tracks: tracks.iter().map(|t| t.to_string()).collect(),
    };
    let found = channels::channels(&document);
    assert_eq!(
        found.into_iter().map(|c| c.lists).collect::<Vec<_>>(),
        [
            vec![list(
                channels::Place::Above("stages".to_string()),
                &["ua1", "ua2"]
            )],
            vec![list(
                channels::Place::Below("stages".to_string()),
                &["ub1", "ub2"]
            )],
        ]
    );
    // Each own track's wire, as the draw report gives it.
    let RowsEntry::Cells(stages) = &document.layout.frames[0].thing.rows[1] else {
        panic!("the second entry is the row of cells");
    };
    let report_of = |track: &stick_frontend::Labelled<stick_frontend::Track>, y: i64| {
        let wire = &track.thing.wires[0];
        TrackReport {
            label: track.label.as_ref().unwrap().value.clone(),
            wires: vec![WireReport {
                start: wire.range.start,
                end: wire.range.end,
                y,
                x_low: 0,
                x_high: 100,
                layer: "m2".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        }
    };
    // The lowering stood each list's second track above its first.
    let (above, below) = (&stages.thing.above, &stages.thing.below);
    let report = DrawReport {
        frames: vec![FrameReport {
            tracks: vec![
                report_of(&above[0], 400),
                report_of(&above[1], 500),
                report_of(&below[0], 100),
                report_of(&below[1], 200),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let edits = write_back(&document, &report, |_| true);
    assert_eq!(
        labelled(&edits),
        ["move ua2 --above=ua1", "move ub2 --above=ub1"]
    );
    let mut edited = document.clone();
    for one in &edits {
        edited = apply(&edited, one).expect("each edit applies");
    }
    let printed = print(&edited);
    let reread = read(&printed, &schema()).expect("the edited text reads");
    let RowsEntry::Cells(after) = &reread.layout.frames[0].thing.rows[1] else {
        panic!("the second entry is still the row of cells: {printed}");
    };
    let labels = |tracks: &[stick_frontend::Labelled<stick_frontend::Track>]| -> Vec<String> {
        tracks
            .iter()
            .map(|t| t.label.as_ref().unwrap().value.clone())
            .collect()
    };
    assert_eq!(labels(&after.thing.above), ["ua2", "ua1"], "{printed}");
    assert_eq!(labels(&after.thing.below), ["ub2", "ub1"], "{printed}");
    assert!(
        printed.contains(
            "mirrored = [part(\"X1\")],\n                    turned = {part(\"X2\"): 90},"
        ),
        "{printed}"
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
        "                t1 := track(wire(net(\"a\"), c1, c2)),
                t2 := track(wire(net(\"a\"), c3, c4)),
                t3 := track(wire(net(\"a\"), c5, c6), wire(net(\"a\"), c1, c2, layer = \"m4\")),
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
            "                t3 := track(wire(net(\"a\"), c5, c6)),
                t1 := track(wire(net(\"a\"), c1, c2), wire(net(\"a\"), c3, c4)),
                t3_2 := track(wire(net(\"a\"), c1, c2, layer = \"m4\")),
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
    assert_eq!(said(&passed, false), "6.0 µm² (2.000 × 3.000 µm)");
    // `finish` failed after the lowering, which left the cell's geometry in
    // the report: no area, and the failure said.
    let finish = report(Outcome {
        stage: Stage::FINISH.into(),
        message: "top1 is in two unconnected pieces".into(),
        ..Default::default()
    });
    assert_eq!(area(&finish), None);
    assert_eq!(said(&finish, false), "FINISH fails");
    let unproven = report(Outcome {
        stage: Stage::LOWERING.into(),
        kind: FailureKind::UNPROVEN.into(),
        ..Default::default()
    });
    assert_eq!(said(&unproven, false), "lowering fails (UNPROVEN)");
}

#[test]
fn a_limit_met_is_named_at_its_value_strict_freed_and_raised() {
    let at =
        |kind: FailureKind, met: Option<Limit>, limits: Option<Limits>, freed: bool| DrawReport {
            outcome: Outcome {
                stage: Stage::LOWERING.into(),
                kind: kind.into(),
                limit_met: met.map_or_else(Default::default, |limit| {
                    let what = match limit {
                        Limit::Budget(_) => String::new(),
                        _ => "the wire length".to_string(),
                    };
                    LimitMet {
                        lowering_pass: "decide".into(),
                        what,
                        limit: Some(limit),
                        ..Default::default()
                    }
                    .into()
                }),
                ..Default::default()
            }
            .into(),
            limits: limits.map_or_else(Default::default, Into::into),
            freed: if freed {
                Freed {
                    all: true,
                    ..Default::default()
                }
                .into()
            } else {
                Default::default()
            },
            ..Default::default()
        };
    let build = Limits {
        work: 50.0,
        conflicts: 100_000,
        budget: 200.0,
        ..Default::default()
    };
    let solve = "(the `decide` pass's solve of the wire length)";
    let cases = [
        // A strict draw, at the build's limits, fails at the one that the
        // record names, at its value.
        (
            at(
                FailureKind::WORK_LIMIT,
                Some(Limit::Work(50.0)),
                Some(build.clone()),
                false,
            ),
            false,
            format!("lowering fails at work=50 {solve}"),
        ),
        (
            at(
                FailureKind::CONFLICT_LIMIT,
                Some(Limit::Conflicts(100_000)),
                Some(build.clone()),
                false,
            ),
            false,
            format!("lowering fails at conflicts=100000 {solve}"),
        ),
        (
            at(
                FailureKind::OUT_OF_BUDGET,
                Some(Limit::Budget(200.0)),
                Some(build.clone()),
                false,
            ),
            false,
            "lowering fails at budget=200 (the `decide` pass's metric)".to_string(),
        ),
        // A freed one at the build's needs raised limits.
        (
            at(
                FailureKind::CONFLICT_LIMIT,
                Some(Limit::Conflicts(100_000)),
                Some(build.clone()),
                true,
            ),
            false,
            format!("needs raised limits at conflicts=100000 {solve}"),
        ),
        // At `--limits`, it meets even those, at their values.
        (
            at(
                FailureKind::WORK_LIMIT,
                Some(Limit::Work(1000.0)),
                None,
                true,
            ),
            true,
            format!("needs limits beyond `--limits` at work=1000 {solve}"),
        ),
        (
            at(
                FailureKind::OUT_OF_BUDGET,
                Some(Limit::Budget(11_000.5)),
                None,
                true,
            ),
            true,
            "needs limits beyond `--limits` at budget=11000.5 (the `decide` pass's metric)"
                .to_string(),
        ),
        // A report without the record names the limit of its kind at the
        // limits that it solved at.
        (
            at(FailureKind::CONFLICT_LIMIT, None, Some(build), true),
            false,
            "needs raised limits at conflicts=100000".to_string(),
        ),
        // The drawing's deadline is no limit of the lowering's.
        (
            at(FailureKind::DEADLINE, None, None, true),
            true,
            "lowering stopped at the drawing's deadline".to_string(),
        ),
    ];
    for (report, raised, words) in cases {
        assert_eq!(said(&report, raised), words);
    }
}

mod choosing {
    use std::collections::{BTreeMap, BTreeSet};

    use stick_frontend::{Edit, Place};

    use crate::choose::{Combined, Counting, Results, Verdict, combine, judge, prune};

    fn results(areas: &[(&str, Option<i64>)]) -> Results {
        areas.iter().map(|(v, a)| (v.to_string(), *a)).collect()
    }

    fn counting(counted: &[&str], allow_loss: Option<f64>) -> Counting {
        Counting {
            counted: counted.iter().map(|v| v.to_string()).collect(),
            allow_loss,
        }
    }

    /// A made-up edit, by a name.
    fn edit(name: &str) -> Edit {
        Edit::Move {
            track: name.to_string(),
            to: Place::Above("t0".to_string()),
        }
    }

    fn name(edit: &Edit) -> String {
        match edit {
            Edit::Move { track, .. } => track.clone(),
            _ => unreachable!(),
        }
    }

    /// Changes of areas, by variant.
    type Changes = Vec<(&'static str, i64)>;

    /// Made-up strict draws of edit sequences: each edit adds its change to
    /// each variant's area, the base's, and `pair`'s two edits together add
    /// `extra` more.
    struct Fake {
        base: Results,
        changes: BTreeMap<String, Changes>,
        pair: Option<(String, String, Changes)>,
        rounds: usize,
    }

    impl Fake {
        fn draw(&self, edits: &[Edit]) -> Results {
            let names: BTreeSet<String> = edits.iter().map(name).collect();
            let mut found = self.base.clone();
            let mut add = |changes: &[(&str, i64)]| {
                for (v, c) in changes {
                    if let Some(Some(area)) = found.get_mut(*v) {
                        *area += c;
                    }
                }
            };
            for n in &names {
                add(&self.changes[n]);
            }
            if let Some((a, b, extra)) = &self.pair
                && names.contains(a)
                && names.contains(b)
            {
                add(extra);
            }
            found
        }

        fn confirm(&mut self, sequences: &[Vec<Edit>]) -> Vec<Option<Results>> {
            self.rounds += 1;
            sequences.iter().map(|e| Some(self.draw(e))).collect()
        }
    }

    const BASE: &[(&str, Option<i64>)] = &[("a", Some(1000)), ("b", Some(2000))];

    #[test]
    fn a_candidate_is_better_everywhere_a_trade_off_or_neither() {
        let base = results(BASE);
        let all = counting(&["a", "b"], None);
        let judged = |areas: &[(&str, Option<i64>)], c: &Counting| judge(&base, &results(areas), c);
        assert_eq!(
            judged(&[("a", Some(900)), ("b", Some(2000))], &all),
            Verdict::Better
        );
        assert_eq!(
            judged(&[("a", Some(900)), ("b", Some(2100))], &all),
            Verdict::TradeOff
        );
        assert_eq!(
            judged(&[("a", Some(1000)), ("b", Some(2000))], &all),
            Verdict::NoGain
        );
        assert_eq!(
            judged(&[("a", Some(1100)), ("b", Some(2000))], &all),
            Verdict::NoGain
        );
        assert_eq!(
            judged(&[("a", Some(900)), ("b", None)], &all),
            Verdict::Fails("b".to_string())
        );
    }

    #[test]
    fn for_a_pdk_only_its_variants_count_but_every_other_must_pass() {
        let base = results(BASE);
        let only_a = counting(&["a"], None);
        assert_eq!(
            judge(
                &base,
                &results(&[("a", Some(900)), ("b", Some(2500))]),
                &only_a
            ),
            Verdict::Better
        );
        assert_eq!(
            judge(&base, &results(&[("a", Some(900)), ("b", None)]), &only_a),
            Verdict::Fails("b".to_string())
        );
        // Compromise: the same is a trade-off.
        assert_eq!(
            judge(
                &base,
                &results(&[("a", Some(900)), ("b", Some(2500))]),
                &counting(&["a", "b"], None)
            ),
            Verdict::TradeOff
        );
    }

    #[test]
    fn allow_loss_admits_a_loss_within_it_where_the_mean_change_gains() {
        let base = results(BASE);
        let loss = counting(&["a", "b"], Some(5.0));
        // a −10 %, b +4 %: within 5 %, and the mean, −3 %, gains.
        assert_eq!(
            judge(
                &base,
                &results(&[("a", Some(900)), ("b", Some(2080))]),
                &loss
            ),
            Verdict::AdmittedLoss
        );
        // a −1 %, b +4 %: the mean, +1.5 %, loses.
        assert_eq!(
            judge(
                &base,
                &results(&[("a", Some(990)), ("b", Some(2080))]),
                &loss
            ),
            Verdict::TradeOff
        );
        // a −20 %, b +6 %: beyond 5 %.
        assert_eq!(
            judge(
                &base,
                &results(&[("a", Some(800)), ("b", Some(2120))]),
                &loss
            ),
            Verdict::TradeOff
        );
        // A small variant's loss weighs as a large one's: each in per cent of
        // its own area, a −4 % and b +4 % gain nothing in total.
        assert_eq!(
            judge(
                &base,
                &results(&[("a", Some(960)), ("b", Some(2080))]),
                &loss
            ),
            Verdict::TradeOff
        );
    }

    fn fake(changes: &[(&str, Vec<(&'static str, i64)>)]) -> Fake {
        Fake {
            base: results(BASE),
            changes: changes
                .iter()
                .map(|(n, c)| (n.to_string(), c.clone()))
                .collect(),
            pair: None,
            rounds: 0,
        }
    }

    fn candidates(fake: &Fake, names: &[&str]) -> Vec<(Vec<Edit>, Results)> {
        names
            .iter()
            .map(|n| (vec![edit(n)], fake.draw(&[edit(n)])))
            .collect()
    }

    #[test]
    fn the_admitted_candidates_combine_best_first_where_it_gains() {
        let mut fake = fake(&[
            ("e1", vec![("a", -100)]),
            ("e2", vec![("b", -100)]),
            ("e3", vec![("a", -200), ("b", 100)]),
        ]);
        // e3 makes e1 worth less: together they lose a.
        fake.pair = Some(("e1".into(), "e2".into(), vec![("b", 300)]));
        let all = counting(&["a", "b"], None);
        let given = candidates(&fake, &["e1", "e2", "e3"]);
        let base = fake.base.clone();
        let combined = combine(&base, &all, &given, &mut |s| fake.confirm(s)).unwrap();
        // e1 gains −10 % of a, e2 −5 % of b: e1 first; with e2 b loses, so
        // e2 isn't kept; e3, a trade-off, isn't admitted.
        assert_eq!(combined.edits, [edit("e1")]);
        assert_eq!(combined.combined, [0]);
        // Without the interaction, both.
        fake.pair = None;
        let combined = combine(&base, &all, &given, &mut |s| fake.confirm(s)).unwrap();
        assert_eq!(combined.edits, [edit("e1"), edit("e2")]);
        assert_eq!(
            combined.results,
            results(&[("a", Some(900)), ("b", Some(1900))])
        );
        // None admitted: no combination.
        assert_eq!(
            combine(&base, &all, &given[2..], &mut |s| fake.confirm(s)),
            None
        );
    }

    #[test]
    fn a_candidate_past_the_best_prefix_joins_in_a_later_round() {
        // e2 spoils e1, so the prefixes stop at e1; e3, after e2 by its gain,
        // joins the combination in the next round.
        let mut fake = fake(&[
            ("e1", vec![("a", -100)]),
            ("e2", vec![("b", -100)]),
            ("e3", vec![("b", -40)]),
        ]);
        fake.pair = Some(("e1".into(), "e2".into(), vec![("a", 300)]));
        let all = counting(&["a", "b"], None);
        let given = candidates(&fake, &["e1", "e2", "e3"]);
        let base = fake.base.clone();
        let combined = combine(&base, &all, &given, &mut |s| fake.confirm(s)).unwrap();
        assert_eq!(combined.edits, [edit("e1"), edit("e3")]);
        assert_eq!(combined.combined, [0, 2]);
        assert_eq!(
            combined.results,
            results(&[("a", Some(900)), ("b", Some(1960))])
        );
        // The prefixes, then two rounds: e3 joins, then e2 is tried again.
        assert_eq!(fake.rounds, 3);
    }

    #[test]
    fn an_added_candidate_must_better_the_mean_against_the_base() {
        // The reviewer's case: with `--allow-loss=10`, e1 alone is a −25 %
        // mean, e1 and e2 together −24 %; against e1's areas the pair is an
        // admitted loss (−10 % and +7 %), but it worsens the mean against the
        // base, which ranks the proposals, so it isn't taken.
        let base = results(&[("a", Some(1000)), ("b", Some(1000))]);
        let loss = counting(&["a", "b"], Some(10.0));
        let given = vec![
            (
                vec![edit("e1")],
                results(&[("a", Some(500)), ("b", Some(1000))]),
            ),
            (
                vec![edit("e2")],
                results(&[("a", Some(1000)), ("b", Some(900))]),
            ),
        ];
        let mut rounds = 0;
        let combined = combine(&base, &loss, &given, &mut |sequences| {
            rounds += 1;
            sequences
                .iter()
                .map(|s| {
                    Some(if s.len() == 2 {
                        results(&[("a", Some(450)), ("b", Some(1070))])
                    } else {
                        results(&[("a", Some(500)), ("b", Some(1000))])
                    })
                })
                .collect()
        })
        .unwrap();
        assert_eq!(combined.edits, [edit("e1")]);
        assert_eq!(combined.combined, [0]);
        assert_eq!(rounds, 2, "the prefixes and one round of additions");
    }

    #[test]
    fn pruning_drops_each_edit_whose_removal_loses_nothing() {
        let mut fake = fake(&[
            ("e1", vec![("a", -100)]),
            ("e2", vec![]),
            ("e3", vec![]),
            ("e4", vec![("b", -100)]),
        ]);
        let all = counting(&["a", "b"], None);
        let edits = vec![edit("e1"), edit("e2"), edit("e3"), edit("e4")];
        let combined = Combined {
            results: fake.draw(&edits),
            edits,
            combined: vec![0],
        };
        let (kept, dropped, found) = prune(&all, &combined, &mut |s| fake.confirm(s));
        assert_eq!(kept, [edit("e1"), edit("e4")]);
        assert_eq!(dropped, [edit("e2"), edit("e3")]);
        assert_eq!(found, combined.results);
        // Every removal at once, then the pruned set: two rounds.
        assert_eq!(fake.rounds, 2);
        // e2 and e3 each lose nothing alone but together a gets worse: one
        // by one, e2 is dropped, and e3 kept.
        fake.pair = Some(("e2".into(), "e3".into(), vec![("a", -50)]));
        fake.rounds = 0;
        let edits = vec![edit("e1"), edit("e2"), edit("e3")];
        let combined = Combined {
            results: fake.draw(&edits),
            edits,
            combined: vec![0],
        };
        let (kept, dropped, _) = prune(&all, &combined, &mut |s| fake.confirm(s));
        assert_eq!(
            kept,
            [edit("e1"), edit("e2"), edit("e3")],
            "neither alone loses nothing"
        );
        assert!(dropped.is_empty());
        // Each removal loses here (e2 or e3 alone undoes the pair's gain), so
        // nothing is dropped in one round.
        assert_eq!(fake.rounds, 1);
    }

    #[test]
    fn pruning_falls_back_to_one_by_one_where_dropping_all_loses() {
        // e2 and e3: either alone may go, as the other carries the gain; both
        // together lose it.
        let mut fake = fake(&[
            ("e1", vec![("a", -100)]),
            ("e2", vec![("b", -100)]),
            ("e3", vec![("b", -100)]),
        ]);
        fake.pair = Some(("e2".into(), "e3".into(), vec![("b", 100)]));
        let all = counting(&["a", "b"], None);
        let edits = vec![edit("e1"), edit("e2"), edit("e3")];
        let combined = Combined {
            results: fake.draw(&edits),
            edits,
            combined: vec![0],
        };
        let (kept, dropped, found) = prune(&all, &combined, &mut |s| fake.confirm(s));
        assert_eq!(kept, [edit("e1"), edit("e3")]);
        assert_eq!(dropped, [edit("e2")]);
        assert_eq!(found, combined.results);
    }
}

mod singling {
    use super::{at, labelled, track};
    use crate::writeback::{Placed, list_edits};

    #[test]
    fn merge_order_ignores_heights_for_single_edits_but_not_for_write_back() {
        // Write-back doesn't merge tracks at heights apart; a single edit
        // would, where the wires don't pass (singles.rs).
        let tracks: Vec<Placed> = vec![
            track("t1", vec![at(500, 0, 10)]),
            track("t2", vec![at(300, 20, 30)]),
        ];
        let mut fresh = |b: &str| format!("{b}_2");
        assert!(labelled(&list_edits(&tracks, &mut fresh)).is_empty());
        assert_eq!(
            crate::writeback::merge_order(&tracks[0], &tracks[1], false),
            Some(vec![
                stick_frontend::Which::Upper,
                stick_frontend::Which::Lower
            ])
        );
    }
}

mod imaged {
    use std::collections::BTreeMap;

    use stick_frontend::{Document, RowsEntry, apply, print};

    use super::{diagram, document};
    use crate::report::{DrawReport, FrameReport, TrackReport, WireReport};
    use crate::singles::singles;
    use crate::writeback::{Inexpressible, inexpressible, write_back};

    /// A report of `document`'s tracks, each wire of each at the height
    /// given for it, by its track's label, x 0 to 10 on m2.
    fn stood(document: &Document, heights: &[(&str, &[i64])]) -> DrawReport {
        let mut tracks = Vec::new();
        for entry in &document.layout.frames[0].thing.rows {
            let found: Vec<_> = match entry {
                RowsEntry::Track(t) => vec![t],
                RowsEntry::Row(r) => r.thing.above.iter().chain(&r.thing.below).collect(),
                _ => Vec::new(),
            };
            for track in found {
                let label = track.label.as_ref().unwrap().value.clone();
                let Some((_, ys)) = heights.iter().find(|(l, _)| **l == label) else {
                    continue;
                };
                tracks.push(TrackReport {
                    label,
                    wires: track
                        .thing
                        .wires
                        .iter()
                        .zip(ys.iter())
                        .map(|(w, &y)| WireReport {
                            start: w.range.start,
                            end: w.range.end,
                            y,
                            x_low: 0,
                            x_high: 10,
                            layer: "m2".into(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                });
            }
        }
        DrawReport {
            frames: vec![FrameReport {
                tracks,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn a_single_edit_is_made_with_its_images_edit() {
        // The mirror fixture: under mirror_y, t1 and t4 are each other's
        // images, and t2 and t3; swapping t1 and t2 needs t4 and t3 swapped
        // too, in the same sequence.
        let text = diagram(
            "                t1 := track(wire(net(\"a\"), c1, c2)),
                t2 := track(wire(net(\"a\"), c3, c4)),
                t3 := track(wire(net(\"a\"), c3, c4)),
                t4 := track(wire(net(\"a\"), c1, c2)),
",
        )
        .replace(
            "            ],\n        ),\n    ],\n)\n",
            "            ],\n            symmetry = [\n                mirror_y(),\n            ],\n        ),\n    ],\n)\n",
        );
        let document = document(&text);
        let report = stood(
            &document,
            &[
                ("t1", &[400]),
                ("t2", &[300]),
                ("t3", &[200]),
                ("t4", &[100]),
            ],
        );
        let images: BTreeMap<String, String> =
            [("t1", "t4"), ("t4", "t1"), ("t2", "t3"), ("t3", "t2")]
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect();
        let found: Vec<Vec<String>> = singles(&document, &report, &images)
            .iter()
            .map(|s| s.iter().map(ToString::to_string).collect())
            .collect();
        let pair = vec![
            "move t2 --above=t1".to_string(),
            "move t3 --below=t4".to_string(),
        ];
        assert!(found.contains(&pair), "{found:?}");
        // The middle pair is its own image: its swap needs none.
        assert!(
            found.contains(&vec!["move t3 --above=t2".to_string()]),
            "{found:?}"
        );
        // A track without an image, as one beyond a statement's lines, gives
        // its edits none.
        let partial: BTreeMap<String, String> = [("t3", "t2"), ("t2", "t3")]
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let found: Vec<Vec<String>> = singles(&document, &report, &partial)
            .iter()
            .map(|s| s.iter().map(ToString::to_string).collect())
            .collect();
        assert!(
            found.contains(&vec!["move t2 --above=t1".to_string()]),
            "{found:?}"
        );
        // The sequence leaves the tracks in mirrored order.
        let mut edited = document.clone();
        for words in &pair {
            let edit =
                stick_frontend::Edit::parse(&words.split_whitespace().collect::<Vec<_>>()).unwrap();
            edited = apply(&edited, &edit).unwrap();
        }
        let printed = print(&edited);
        let at = |label: &str| printed.find(&format!("{label} :=")).unwrap();
        assert!(
            at("t2") < at("t1") && at("t1") < at("t4") && at("t4") < at("t3"),
            "{printed}"
        );
    }

    /// A channel of a run track above a row and the row's own track above
    /// it: two lists of one channel.
    fn crossing() -> String {
        diagram(
            "                t1 := track(wire(net(\"a\"), c1, c2), wire(net(\"a\"), c3, c4)),
                pair := row(
                    \"M1 M2\",
                    above = [ta := track(wire(net(\"a\"), c5, c6))],
                    sd = \"up\",
                ),
",
        )
        .replace("left_end(top, bottom)", "left_end(top, pair, bottom)")
        .replace("right_end(top, bottom)", "right_end(top, pair, bottom)")
    }

    #[test]
    fn a_crossing_that_writes_back_nothing_is_still_inexpressible() {
        // `ta`, of the row's `above`, stood above `t1`, of the run: each list
        // has one track, so the write-back has no edit, but the crossing is
        // there to report.
        let document = document(&crossing());
        let report = stood(&document, &[("t1", &[300, 300]), ("ta", &[500])]);
        assert!(write_back(&document, &report, |_| true).is_empty());
        assert_eq!(
            inexpressible(&document, &report, |_| true),
            [Inexpressible {
                channel: "between `top` and `pair`".into(),
                track: "ta".into(),
                list: "`pair`'s `above`".into(),
                beyond: "t1".into(),
            }]
        );
    }

    #[test]
    fn a_wire_below_the_lower_list_is_inexpressible_whatever_the_middles() {
        // `t1`'s wires at 100 and 0, `ta`'s at 40: the middles, 50 and 40,
        // stay in order, but `t1`'s wire at 0 stands below `ta`, which no edit
        // keeps.
        let document = document(&crossing());
        let report = stood(&document, &[("t1", &[100, 0]), ("ta", &[40])]);
        assert_eq!(
            inexpressible(&document, &report, |_| true)
                .iter()
                .map(|p| (p.track.as_str(), p.beyond.as_str()))
                .collect::<Vec<_>>(),
            [("ta", "t1")]
        );
        // In order, wire by wire, nothing is.
        let report = stood(&document, &[("t1", &[100, 60]), ("ta", &[40])]);
        assert!(inexpressible(&document, &report, |_| true).is_empty());
    }
}
