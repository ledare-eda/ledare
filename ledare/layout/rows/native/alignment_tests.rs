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

    // 6. Refusal: non-rail axis parity mismatch (odd grid step `twice_axis_y = 2405` vs rail).
    let words = refusal(with_subcells(
        &subs,
        |libs| {
            geometry_of(libs, "unit").twice_axis_y = Some(2405);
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
        words.contains("can't stand level on the") && words.contains("grid parity"),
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
