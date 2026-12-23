// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Frames aligned at subcells' axes and by links that span them.

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::Error;
use crate::native::fixtures::{frame, geometry_of, given_changed, mos, tap};
use crate::native::{Failure, place_frames, place_frames_linked};

#[test]
fn frames_align_at_subcell_axes_and_linked_spanning_trees_and_refuse_invalid() {
    let row_turned = |name: &str, instances: &[&str], angle: Option<i64>| {
        Native::Instances(Instances {
            left: instances.iter().map(|n| n.to_string()).collect(),
            right: None,
            name: Value::from(name),
            mirrored: Vec::new(),
            turned: angle
                .map(|a| vec![(instances[0].to_string(), a)])
                .unwrap_or_default(),
            source: Some("cells.stk:4".into()),
        })
    };
    let subcell_map = |names: &[&str]| -> BTreeMap<String, crate::instances::Subcell> {
        let ports: BTreeSet<String> = ["in", "out", "vdd", "vss"]
            .into_iter()
            .map(String::from)
            .collect();
        names
            .iter()
            .map(|n| {
                (
                    (*n).to_string(),
                    crate::instances::Subcell {
                        ports: ports.clone(),
                        axis: false,
                        paired: false,
                        member: false,
                        interface: None,
                    },
                )
            })
            .collect()
    };
    let with_subcells = |subs: &BTreeMap<String, crate::instances::Subcell>,
                         change: fn(&mut BTreeMap<String, cell_rust_proto::ledare::Library>),
                         run: &dyn Fn(&Given<'_>) -> Placing<Placement>| {
        given_changed("gf180mcuD", "top", change, |base| {
            let mut given = *base;
            given.children.subcells = subs;
            run(&given)
        })
    };
    let subs = subcell_map(&["X1", "X2"]);

    // 1. Align a single-subcell `cells` row (with off-centre `twice_axis_y = 2800`,
    //    i.e., local y = 1400 nm) with a tap rail, both upright and turned 180 degrees.
    for (angle, expected_twice) in [(None, 2800i64), (Some(180), 2000i64)] {
        let found = with_subcells(
            &subs,
            |libs| {
                geometry_of(libs, "unit").twice_axis_y = Some(2800);
            },
            &|given| {
                place_frames(
                    given,
                    &[
                        frame("left", vec![row_turned("stages", &["X1"], angle)]),
                        frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                    ],
                    &[],
                    &Value::Tuple(vec![Value::from("stages"), Value::from("ground")]),
                    &[],
                    None,
                    None,
                    &[],
                    &[],
                )
            },
        )
        .expect("subcell axis aligns with rail");
        let ground = found.rows.iter().find(|r| r.name == "ground").unwrap();
        let rail = ground.rail.as_ref().unwrap().shape.rect;
        let stages = found.rows.iter().find(|r| r.name == "stages").unwrap();
        let placed_twice = expected_twice + 2 * stages.offset;
        assert_eq!(
            stages.subcell_twice_axis_y,
            Some(placed_twice),
            "angle={angle:?}: Row.subcell_twice_axis_y must record transformed placed axis"
        );
        assert_eq!(
            rail.y0 + rail.y1,
            placed_twice,
            "angle={angle:?}: rail middle must match transformed subcell axis"
        );
    }

    // 2. Linked alignment across a non-monotone 3-frame spanning tree (0 <-- 2 <-- 1):
    //    frame 0 (bias, bottom-aligned with frame 2) and frames 1 & 2 (subcells) aligned at axes.
    let linked = with_subcells(
        &subs,
        |libs| {
            geometry_of(libs, "unit").twice_axis_y = Some(2400);
        },
        &|given| {
            let links = vec![
                DeclaredAlignLink {
                    frame: 2,
                    anchor: DeclaredAlignAnchor::Bottom,
                    reference: 0,
                    ref_anchor: DeclaredAlignAnchor::Bottom,
                },
                DeclaredAlignLink {
                    frame: 1,
                    anchor: DeclaredAlignAnchor::Row("stage_a".into()),
                    reference: 2,
                    ref_anchor: DeclaredAlignAnchor::Row("stage_b".into()),
                },
            ];
            place_frames_linked(
                given,
                &[
                    frame("bias", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                    frame("left", vec![row_turned("stage_a", &["X1"], None)]),
                    frame("right", vec![row_turned("stage_b", &["X2"], None)]),
                ],
                &[],
                &Value::None,
                &links,
                &[],
                None,
                None,
                &[],
                &[],
            )
        },
    )
    .expect("non-monotone spanning tree aligns cleanly");
    assert!(matches!(linked.align, Some(placed::Align::Links(ref ls)) if ls.len() == 2));
    let stage_a = linked.rows.iter().find(|r| r.name == "stage_a").unwrap();
    let stage_b = linked.rows.iter().find(|r| r.name == "stage_b").unwrap();
    assert_eq!(stage_a.offset, stage_b.offset);

    let refusal = |res: Placing<Placement>| match res {
        Err(Failure::Error(Error::Rows(words))) => words,
        other => panic!("expected rows refusal, got {other:?}"),
    };

    // 3. Refusal: quarter-turned subcell lays its horizontal axis across.
    let words = refusal(with_subcells(
        &subs,
        |libs| {
            geometry_of(libs, "unit").twice_axis_y = Some(2400);
        },
        &|given| {
            place_frames(
                given,
                &[
                    frame("left", vec![row_turned("stages", &["X1"], Some(90))]),
                    frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                ],
                &[],
                &Value::Tuple(vec![Value::from("stages"), Value::from("ground")]),
                &[],
                None,
                None,
                &[],
                &[],
            )
        },
    ));
    assert!(
        words.contains("turns subcell") && words.contains("90"),
        "{words}"
    );

    // 4. Refusal: multi-subcell row of cells cannot be an axis anchor.
    let words = refusal(with_subcells(
        &subs,
        |libs| {
            geometry_of(libs, "unit").twice_axis_y = Some(2400);
        },
        &|given| {
            place_frames(
                given,
                &[
                    frame("left", vec![row_turned("stages", &["X1", "X2"], None)]),
                    frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                ],
                &[],
                &Value::Tuple(vec![Value::from("stages"), Value::from("ground")]),
                &[],
                None,
                None,
                &[],
                &[],
            )
        },
    ));
    assert!(words.contains("places no subcell alone"), "{words}");

    // 5. Refusal: subcell without recorded `twice_axis_y` forwards `axis_unsettled`.
    let words = refusal(with_subcells(
        &subs,
        |libs| {
            let g = geometry_of(libs, "unit");
            g.twice_axis_y = None;
            g.axis_unsettled = "its sources disagree".to_string();
        },
        &|given| {
            place_frames(
                given,
                &[
                    frame("left", vec![row_turned("stages", &["X1"], None)]),
                    frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                ],
                &[],
                &Value::Tuple(vec![Value::from("stages"), Value::from("ground")]),
                &[],
                None,
                None,
                &[],
                &[],
            )
        },
    ));
    assert!(
        words.contains("records no horizontal axis") && words.contains("its sources disagree"),
        "{words}"
    );

    // 6. Refusal: a subcell's axis between two grid points (`twice_axis_y = 2405`), which
    //    can't stand level with a rail on one, with what its cell says puts it there.
    let words = refusal(with_subcells(
        &subs,
        |libs| {
            let g = geometry_of(libs, "unit");
            g.twice_axis_y = Some(2405);
            g.axis_off_grid = "it halves the gap that `exact_gap(a, b, 45)` pins".to_string();
        },
        &|given| {
            place_frames(
                given,
                &[
                    frame("left", vec![row_turned("stages", &["X1"], None)]),
                    frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                ],
                &[],
                &Value::Tuple(vec![Value::from("stages"), Value::from("ground")]),
                &[],
                None,
                None,
                &[],
                &[],
            )
        },
    ));
    assert_eq!(
        words,
        "place_frames align=('stages', 'ground'): the axis of subcell `X1` in row 'stages' of \
         frame 'left' (y = 1202.5 nm in it) and the middle of rail 'ground' of frame 'right' (y = 1570 \
         nm in it) can't stand level: every shape stands on the 5 nm grid, and the axis of subcell `X1` \
         in row 'stages' stands half a grid step off it, since it halves the gap that \
         `exact_gap(a, b, 45)` pins"
    );

    // 6b. Two subcells whose axes are both between two grid points stand level.
    let level = with_subcells(
        &subs,
        |libs| {
            geometry_of(libs, "unit").twice_axis_y = Some(2405);
        },
        &|given| {
            place_frames(
                given,
                &[
                    frame("left", vec![row_turned("stage_a", &["X1"], None)]),
                    frame("right", vec![row_turned("stage_b", &["X2"], Some(180))]),
                ],
                &[],
                &Value::Tuple(vec![Value::from("stage_a"), Value::from("stage_b")]),
                &[],
                None,
                None,
                &[],
                &[],
            )
        },
    )
    .expect("two axes half a step off the grid stand level");
    let axis = |name: &str| {
        (level.rows.iter())
            .find(|r| r.name == name)
            .and_then(|r| r.subcell_twice_axis_y)
    };
    assert!(axis("stage_a").is_some_and(|twice| twice % 10 != 0));
    assert_eq!(axis("stage_a"), axis("stage_b"));

    // 6c. Refusal: one between two grid points beside one on the grid, whose own gap
    //     may be pinned to stand it between two as well (as in 6b). `X1` stands upright,
    //     its axis 1202.5 nm up; `X2`, of a cell of the same drawing, is given its own.
    let words = refusal(with_subcells(
        &subs,
        |libs| {
            let g = geometry_of(libs, "unit");
            g.twice_axis_y = Some(2405);
            g.axis_off_grid = "a row sets it".to_string();
            let mut level = libs["unit"].clone();
            level.top = "level".to_string();
            for cell in level.cells.iter_mut().filter(|c| c.name == "unit") {
                cell.name = "level".to_string();
            }
            libs.insert("level".to_string(), level);
            geometry_of(libs, "level").twice_axis_y = Some(2400);
        },
        &|given| {
            let mut cells = given.children.instances.clone();
            cells.get_mut("X2").expect("the parent places it").module = "level".to_string();
            let mut given = *given;
            given.children.instances = &cells;
            place_frames(
                &given,
                &[
                    frame("left", vec![row_turned("stage_a", &["X1"], None)]),
                    frame("right", vec![row_turned("stage_b", &["X2"], None)]),
                ],
                &[],
                &Value::Tuple(vec![Value::from("stage_a"), Value::from("stage_b")]),
                &[],
                None,
                None,
                &[],
                &[],
            )
        },
    ));
    assert!(
        words.ends_with(
            "and the axis of subcell `X1` in row 'stage_a' stands half a grid step off it, since \
             a row sets it; or, where the axis of subcell `X2` in row 'stage_b' halves a gap, pin \
             that gap in the subcell's layout with `exact_gap`, a grid step wider than it is \
             drawn, which stands both lines half a grid step off the grid"
        ),
        "{words}"
    );

    // 7. Refusal: a hierarchical child block (not a subcell) is not an axis anchor.
    let empty = BTreeMap::new();
    let words = refusal(with_subcells(
        &empty,
        |libs| {
            geometry_of(libs, "unit").twice_axis_y = Some(2400);
        },
        &|given| {
            place_frames(
                given,
                &[
                    frame("left", vec![row_turned("stages", &["X1"], None)]),
                    frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
                ],
                &[],
                &Value::Tuple(vec![Value::from("stages"), Value::from("ground")]),
                &[],
                None,
                None,
                &[],
                &[],
            )
        },
    ));
    assert!(words.contains("places no subcell alone"), "{words}");
}

/// An anchor in quarter-nm, `why` what puts it there.
fn anchor(detail: &str, quarter_y: i128, why: &str) -> ResolvedAnchor {
    ResolvedAnchor {
        row: "row".into(),
        quarter_y,
        rail: None,
        is_edge: false,
        subcell: false,
        detail: detail.into(),
        why: why.into(),
    }
}

/// Each anchor that stands between two grid points is named with how far off
/// it stands and why, whichever frame's it is, and both where both do; one on
/// the grid isn't blamed.
#[test]
fn an_unlevel_pair_blames_each_anchor_that_is_off_the_grid() {
    let on = anchor(
        "the middle of rail 'tie'",
        4 * -180,
        "the rail is 360 nm tall",
    );
    let half = anchor("the axis of subcell `X1`", 4 * 1000 + 10, "it halves a gap");
    let quarter = anchor("midline(a, b)", 4 * 2000 - 5, "");
    assert_eq!(
        unlevel(5, [("left", &on), ("right", &half)]),
        "the middle of rail 'tie' of frame 'left' (y = -180 nm in it) and the axis of subcell `X1` of \
         frame 'right' (y = 1002.5 nm in it) can't stand level: every shape stands on the 5 nm grid, \
         and the axis of subcell `X1` stands half a grid step off it, since it halves a gap"
    );
    assert_eq!(
        unlevel(5, [("left", &half), ("right", &quarter)]),
        "the axis of subcell `X1` of frame 'left' (y = 1002.5 nm in it) and midline(a, b) of frame \
         'right' (y = 1998.75 nm in it) can't stand level: every shape stands on the 5 nm grid, and the \
         axis of subcell `X1` stands half a grid step off it, since it halves a gap; and \
         midline(a, b) stands 1.25 nm off it, since its own layout puts it there"
    );
}

/// A subcell's axis on the grid beside a line half a step off it may be pinned
/// half a step off too, which is said where it would stand them level: not of
/// a line that is off by less, nor of an axis that is itself to blame.
#[test]
fn a_subcells_axis_on_the_grid_may_be_pinned_off_it_too() {
    let subcell = |quarter_y: i128| ResolvedAnchor {
        subcell: true,
        ..anchor("the axis of subcell `X1`", quarter_y, "it halves a gap")
    };
    let line = |quarter_y: i128| anchor("the axis of subcell `X2`", quarter_y, "a row sets it");
    let offered = "since a row sets it; or, where the axis of subcell `X1` halves a gap, pin that \
                   gap in the subcell's layout with `exact_gap`, a grid step wider than it is \
                   drawn, which stands both lines half a grid step off the grid";
    let words = unlevel(5, [("left", &subcell(4000)), ("right", &line(4010))]);
    assert!(words.ends_with(offered), "{words}");
    let words = unlevel(5, [("left", &line(4010)), ("right", &subcell(4000))]);
    assert!(words.ends_with(offered), "{words}");
    for [one, two] in [[4000, 4005], [4010, 4000]] {
        let words = unlevel(5, [("left", &subcell(one)), ("right", &line(two))]);
        assert!(!words.contains("pin that gap"), "{words}");
    }
}
