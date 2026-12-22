// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A row of cells' place among the rows, outside wells: abutting rows of
//! cells, the rows that it stacks with, and the tap row across it.

use super::*;
use crate::native::fixtures::{cells_row, geometry_of, given_changed, mos, placed, tap};

#[test]
fn rows_of_cells_abut_edge_to_edge_across_a_gap_pinned_at_0() {
    // Two rows of a unit each, its cell stating that it abuts at its
    // top and bottom, the upper turned by 180, so that its supply rail
    // and n-well, at its own top, meet the lower's at the seam: edge to
    // edge across a gap pinned at 0, its least as placed; across a free
    // gap, which a lowering may widen, apart by the rules between their
    // shapes.
    let row = |name: &str, instance: &str| {
        Native::Instances(Instances {
            left: vec![instance.to_string()],
            right: None,
            name: Value::from(name),
            mirrored: Vec::new(),
            turned: if name == "uppers" {
                vec![(instance.to_string(), 180)]
            } else {
                Vec::new()
            },
            source: Some("cells.stk:4".into()),
        })
    };
    let rows = [row("uppers", "X1"), row("floors", "X2")];
    for pdk in ["gf180mcuD", "sky130A"] {
        let place = |gap: StatedGap| {
            given_changed(
                pdk,
                "top",
                |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                    let unit = libraries.get_mut("unit").expect("unit's Library");
                    let Some(cell_rust_proto::ledare::cell::Body::Geometry(geometry)) =
                        unit.cells[0].body.as_mut()
                    else {
                        panic!("unit's geometry");
                    };
                    geometry.abutting = [
                        circuit_rust_proto::ledare::port::Edge::TOP,
                        circuit_rust_proto::ledare::port::Edge::BOTTOM,
                    ]
                    .map(Into::into)
                    .to_vec();
                },
                |given| place(given, &rows, &[gap], None, &[], &[], &[], &[]),
            )
            .expect("placed")
        };
        let apart = |found: &Placement| found.rows[0].envelope.y0 - found.rows[1].envelope.y1;
        let pinned = place(StatedGap::Nm(0));
        assert_eq!(apart(&pinned), 0, "{pdk}");
        assert_eq!(
            pinned.least,
            [pinned.rows[0].offset - pinned.rows[1].offset],
            "{pdk}"
        );
        let free = place(StatedGap::AtLeast(0));
        assert!(apart(&free) > 0, "{pdk}");
    }
    // Unturned, the upper's ground rail would meet the lower's supply
    // rail at the seam: no abutting, and the rows stand apart by the
    // rules between their shapes, past the gap stated.
    let unturned = [
        Native::Instances(Instances {
            turned: Vec::new(),
            ..match &rows[0] {
                Native::Instances(i) => i.clone(),
                _ => unreachable!(),
            }
        }),
        rows[1].clone(),
    ];
    let found = given_changed(
        "sky130A",
        "top",
        |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
            geometry_of(libraries, "unit").abutting = [
                circuit_rust_proto::ledare::port::Edge::TOP,
                circuit_rust_proto::ledare::port::Edge::BOTTOM,
            ]
            .map(Into::into)
            .to_vec();
        },
        |given| {
            place(
                given,
                &unturned,
                &[StatedGap::Nm(0)],
                None,
                &[],
                &[],
                &[],
                &[],
            )
        },
    );
    let found = found.expect("placed");
    assert!(found.rows[0].envelope.y0 > found.rows[1].envelope.y1);
}

#[test]
fn rows_placed_again_at_a_wider_free_gap_keep_an_abutting_seam_closed() {
    // Two rows of units that abut, the upper turned by 180 so that their
    // supply rails meet, across a gap pinned at 0, and a row of a double
    // below them across a free gap, which the
    // lowering widens: placed again at the lowering's gaps, as its
    // drawing places them, the pinned gap still abuts, edge to edge,
    // and the free one stands as wide as the lowering made it.
    let row = |name: &str, instance: &str| {
        Native::Instances(Instances {
            left: vec![instance.to_string()],
            right: None,
            name: Value::from(name),
            mirrored: Vec::new(),
            turned: if name == "uppers" {
                vec![(instance.to_string(), 180)]
            } else {
                Vec::new()
            },
            source: Some("cells.stk:4".into()),
        })
    };
    let rows = [
        row("uppers", "X1"),
        row("floors", "X2"),
        row("doubles", "X3"),
    ];
    let stated = [StatedGap::Nm(0), StatedGap::AtLeast(0)];
    for pdk in ["gf180mcuD", "sky130A"] {
        let place = |gaps: &[StatedGap], stated: Option<&[StatedGap]>| {
            given_changed(
                pdk,
                "top",
                |libraries: &mut BTreeMap<String, cell_rust_proto::ledare::Library>| {
                    geometry_of(libraries, "unit").abutting = [
                        circuit_rust_proto::ledare::port::Edge::TOP,
                        circuit_rust_proto::ledare::port::Edge::BOTTOM,
                    ]
                    .map(Into::into)
                    .to_vec();
                },
                |given| place(given, &rows, gaps, stated, &[], &[], &[], &[]),
            )
            .expect("placed")
        };
        let apart =
            |found: &Placement, k: usize| found.rows[k].envelope.y0 - found.rows[k + 1].envelope.y1;
        let first = place(&stated, None);
        assert_eq!(apart(&first, 0), 0, "{pdk}");
        let wider = apart(&first, 1) + 500;
        let again = place(&[StatedGap::Nm(0), StatedGap::Nm(wider)], Some(&stated));
        assert_eq!((apart(&again, 0), apart(&again, 1)), (0, wider), "{pdk}");
    }
}

#[test]
fn a_row_of_cells_stacks_among_the_rows_outside_wells() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let found = placed(
            pdk,
            &[
                tap("top", "vdd"),
                mos("pmos", "MP", "down"),
                cells_row(&["X1"]),
                mos("nmos", "MN", "up"),
                tap("ground", "vss"),
            ],
        )
        .expect("placed");
        let names: Vec<&str> = found.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["top", "pmos", "stages", "nmos", "ground"]);
        let cells = &found.rows[2];
        assert!(found.rows[1].envelope.y0 >= cells.envelope.y1, "{pdk}");
        assert!(cells.envelope.y0 >= found.rows[3].envelope.y1, "{pdk}");
        // Its placement moved up with it, its box's bottom where the
        // row's offset puts it.
        assert_eq!(cells.placements[0].transform.y, cells.offset, "{pdk}");
        assert_eq!(cells.envelope.y0, cells.offset, "{pdk}");
        // The PMOS row's well ends before it, as at a passive row.
        for well in found.shapes.iter().filter(|s| s.layer == "nwell") {
            assert!(!well.rect.overlaps(&cells.envelope), "{pdk} {}", well.rect);
        }
        // None of its cells' shapes is the rows'.
        assert!(
            !found
                .shapes
                .iter()
                .any(|s| s.layer == "m3" && cells.envelope.contains(&s.rect)),
            "{pdk}"
        );
    }
}

#[test]
fn a_frame_of_cells_ties_its_substrate_with_a_tap_row_across_its_cells() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let found = placed(pdk, &[cells_row(&["X1", "X2"]), tap("ground", "vss")]).expect("placed");
        let [cells, ground] = found.rows.as_slice() else {
            panic!("two rows");
        };
        assert!(cells.envelope.y0 >= ground.envelope.y1, "{pdk}");
        // Its tap and its rail across the cells.
        let rail = ground.rail.as_ref().expect("its rail").shape.rect;
        for spans in [ground.active, rail] {
            assert!(
                spans.x0 <= cells.envelope.x0 && cells.envelope.x1 <= spans.x1,
                "{pdk} {spans} {}",
                cells.envelope
            );
        }
    }
    // A tap row of no transistor's bulk is a tie, on a ground port.
    let found = placed("sky130A", &[cells_row(&["X1"]), tap("top", "vdd")]);
    let Err(Failure::Problems { problems, .. }) = found else {
        panic!("a tap row of no ground beside cells is refused: {found:?}");
    };
    assert!(
        problems
            .iter()
            .any(|p| p.wrong == "vdd is the bulk of no transistor in the rows"),
        "{problems:?}"
    );
}
