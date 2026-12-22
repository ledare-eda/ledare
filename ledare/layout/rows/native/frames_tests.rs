// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Frames side by side that hold rows of cells: how far apart their cells'
//! shapes and their fill exclusions keep them, and what stands in one frame
//! alone.

use std::sync::atomic::Ordering;

use tech::LeastRows;

use super::*;
use crate::declarations::Instances;
use crate::instances::Children;
use crate::native::fixtures::{PLACED, beside, cells_row, frame, given, mos, placed, tap, tech};
use crate::native::{CellShape, place_frames};

/// Frame `k` of `placed`, frames side by side, as the facing reads it
/// where it stands: its rows, its own shapes and its rows of cells'
/// cells', as `place_frames` read it beside the frames before it.
fn frame_alone(placed: &Placement, k: usize) -> Placement {
    let frame = &placed.frames[k];
    Placement {
        rows: (placed.rows.iter())
            .filter(|r| r.frame == frame.name)
            .cloned()
            .collect(),
        shapes: frame.shapes.clone(),
        cell_shapes: (placed.cell_shapes.iter())
            .filter(|c| frame.rows.contains(&c.row))
            .cloned()
            .collect(),
        ..placed.clone()
    }
}

#[test]
fn frames_side_by_side_stand_as_far_apart_as_their_cells_shapes_ask() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let found = beside(
            pdk,
            "top",
            &[
                frame("left", vec![cells_row(&["X1"])]),
                frame("right", vec![tap("ground", "vss"), mos("nmos", "MN", "up")]),
            ],
            &[],
        )
        .expect("frames side by side place a row of cells");
        let tech = tech(pdk);
        // The cells stand in the left frame, which their shapes span,
        // the instance placed once, as in one frame.
        let [left, right] = found.frames.as_slice() else {
            panic!("two frames");
        };
        assert_eq!(left.rows, vec!["stages".to_string()], "{pdk}");
        let placements: Vec<&str> = (found.rows.iter())
            .flat_map(|r| r.placements.iter().map(|p| p.name.as_str()))
            .collect();
        assert_eq!(placements, vec!["X1"], "{pdk}");
        assert!(!found.cell_shapes.is_empty(), "{pdk}");
        assert!(found.cell_shapes.iter().all(|c| c.row == "stages"), "{pdk}");
        let cells =
            devices::bounding(found.cell_shapes.iter().map(|c| c.shape.rect)).expect("a box");
        assert!(left.extent.contains(&cells), "{pdk}");
        // None of the cells' shapes is among the rows' own, which the
        // drawing step draws, as it places the cell.
        assert!(left.shapes.is_empty(), "{pdk}");
        // The right frame stands as near the left as the rules between
        // its shapes and the cells' allow, on the grid: there, they ask
        // nothing more, and a grid step nearer, they ask for a move.
        let here = frame_alone(&found, 0);
        let views = [facing_frame(&here, &[])];
        let there = frame_alone(&found, 1);
        let asked = |dx: i64| {
            placed::facing::clearance(
                &tech,
                LeastRows::default(),
                &views,
                &facing_frame(&shifted(&there, dx, 0), &[]),
            )
            .expect("the rules")
        };
        assert_eq!(asked(0), 0, "{pdk}");
        assert!(asked(-tech.grid()) > 0, "{pdk}");
        assert!(right.envelope.x0 > left.envelope.x1, "{pdk}");
    }
}

#[test]
fn an_instance_is_placed_once_across_frames_side_by_side_too() {
    let found = beside(
        "sky130A",
        "top",
        &[
            frame("left", vec![cells_row(&["X1"])]),
            frame(
                "right",
                vec![match cells_row(&["X1"]) {
                    Native::Instances(i) => Native::Instances(Instances {
                        name: Value::from("again"),
                        ..i
                    }),
                    _ => unreachable!(),
                }],
            ),
        ],
        &[],
    );
    assert_eq!(
        found,
        Err(Failure::Error(Error::Rows(
            "place_frames places X1 in two rows of cells; an instance is placed once".to_string()
        )))
    );
}

/// A frame of one row of cells, `row`, as `base`'s, its cells' shapes
/// `shapes`, each its layer, its rectangle and its `exclude_fill`
/// group, where they stand, and no shape of its own.
fn marked(base: &Placement, row: &str, shapes: &[(&str, Rect, Option<usize>)]) -> Placement {
    let envelope = devices::bounding(shapes.iter().map(|(_, r, _)| *r)).expect("a box");
    Placement {
        rows: vec![Row {
            name: row.to_string(),
            offset: 0,
            envelope,
            ..base.rows[0].clone()
        }],
        shapes: Vec::new(),
        cell_shapes: (shapes.iter())
            .map(|&(layer, rect, group)| CellShape {
                shape: Shape::new(layer, rect, ""),
                row: row.to_string(),
                group,
            })
            .collect(),
        ..base.clone()
    }
}

/// Frames side by side on gf180mcuD, bottoms aligned, of cells `X<k>` of
/// modules `cell_<k>`, each drawing `cells[k]`, each a layer and a
/// rectangle: frame `frame_<f>` holds a row of cells, `row_<k>`, of each
/// cell of `frames[f]`, top to bottom, at least 5 um apart, but the cell
/// `capacitor`, whose row is a row of a capacitor, `cap`, of C1, in its
/// stead; the cells `grouped`, by index, of one `exclude_fill`, the
/// capacitor's row among them; `gaps` between the frames, and placed
/// again where a lowering's solve put them, each frame's rows' gaps `at`
/// and the frames' gaps `apart`: the reviews of step 7's repeats
/// (scratch/pr302_round3's `framed_placement`).
struct Framed<'a> {
    cells: &'a [&'a [(&'a str, Rect)]],
    frames: &'a [&'a [usize]],
    capacitor: Option<usize>,
    grouped: &'a [usize],
    gaps: &'a [StatedGap],
}

impl Framed<'_> {
    fn placed(&self, at: Option<&[Vec<i64>]>, apart: Option<&[i64]>) -> Placing<Placement> {
        use crate::declarations::Capacitors;
        use buffa::MessageField;
        use cell_rust_proto::ledare as cell;
        use circuit_rust_proto::ledare as circuit;
        let tech = tech("gf180mcuD");
        let instance = |k: usize| format!("X{k}");
        let module = |k: usize| format!("cell_{k}");
        let mut libraries = BTreeMap::new();
        let mut modules = BTreeMap::new();
        let mut instances = BTreeMap::new();
        for (k, drawn) in self.cells.iter().enumerate() {
            if Some(k) == self.capacitor {
                continue;
            }
            let shapes = (drawn.iter())
                .map(|(layer, r)| cell::Shape {
                    layer: layer.to_string(),
                    rect: MessageField::some(cell::Rect {
                        x0: r.x0,
                        y0: r.y0,
                        x1: r.x1,
                        y1: r.y1,
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .collect();
            libraries.insert(
                module(k),
                cell::Library {
                    pdk: tech.name().into(),
                    top: module(k),
                    cells: vec![cell::Cell {
                        name: module(k),
                        body: Some(cell::cell::Body::Geometry(Box::new(cell::Geometry {
                            shapes,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            );
            modules.insert(
                module(k),
                circuit::Module {
                    name: module(k),
                    ..Default::default()
                },
            );
            instances.insert(
                instance(k),
                circuit::Instance {
                    name: instance(k),
                    module: module(k),
                    ..Default::default()
                },
            );
        }
        let row = |k: usize| {
            if Some(k) == self.capacitor {
                return Native::Capacitors(Capacitors {
                    names: vec!["C1".to_string()],
                    name: Value::from("cap"),
                    contacts: Value::from("left"),
                    turned: Vec::new(),
                    source: None,
                });
            }
            Native::Instances(Instances {
                left: vec![instance(k)],
                right: None,
                name: Value::from(format!("row_{k}").as_str()),
                mirrored: Vec::new(),
                turned: Vec::new(),
                source: None,
            })
        };
        let frames: Vec<Option<Frame>> = (self.frames.iter().enumerate())
            .map(|(f, held)| {
                Some(Frame {
                    name: format!("frame_{f}"),
                    rows: held.iter().map(|&k| row(k)).collect(),
                    gaps: vec![StatedGap::AtLeast(5_000); held.len() - 1],
                    images: Vec::new(),
                })
            })
            .collect();
        let groups = [FillGroup {
            instances: (self.grouped.iter())
                .filter(|&&k| Some(k) != self.capacitor)
                .map(|&k| instance(k))
                .collect(),
            rows: (self.grouped.iter())
                .filter(|&&k| Some(k) == self.capacitor)
                .map(|_| "cap".to_string())
                .collect(),
            source: None,
        }];
        let given = Given {
            tech: &tech,
            least: LeastRows::default(),
            devices: &Default::default(),
            grounds: &Default::default(),
            resistors: &Default::default(),
            capacitors: &Default::default(),
            diodes: &Default::default(),
            children: Children {
                instances: &instances,
                cells: &libraries,
                differing: &Default::default(),
                modules: &modules,
                subcells: &Default::default(),
                child_interfaces: None,
            },
            matched: &Default::default(),
            current: &[],
            single: &[],
            single_at: &[],
            untaken: &Default::default(),
            uncontacted: &Default::default(),
            script: false,
            rows: (0x302, PLACED.fetch_add(1, Ordering::Relaxed)),
            fill_groups: &groups,
            units: &Default::default(),
        };
        let heights;
        let at = match (at, apart) {
            (Some(at), _) => Some(at),
            (None, Some(_)) => {
                heights = (self.frames.iter())
                    .map(|held| vec![5_000; held.len() - 1])
                    .collect::<Vec<_>>();
                Some(heights.as_slice())
            }
            (None, None) => None,
        };
        place_frames(
            &given,
            &frames,
            self.gaps,
            &Value::from("bottom"),
            &[],
            at,
            apart,
            &[],
            &[],
        )
    }
}

/// The gaps between `placed`'s frames, between their envelopes.
fn gaps_of(placed: &Placement) -> Vec<i64> {
    (placed.frames.windows(2))
        .map(|p| p[1].envelope.x0 - p[0].envelope.x1)
        .collect()
}

#[test]
fn an_exclude_fill_whose_members_stand_in_two_frames_is_refused() {
    // A statement's members stand in one frame of frames side by side:
    // its box would join the frames across the gaps that the routing
    // moves, one box over every member where it names a passive row,
    // whatever stands between (the review of step 7's third round: a row
    // of a capacitor and a cell two frames apart, whose box overlapped
    // the middle frame's cell's exclusion, which `finish` refuses). So
    // is a statement of cells alone, whose box no rule can join two
    // frames by, which a statement for each frame draws alike.
    let r = Rect::new(0, 0, 5_000, 5_000);
    let cell: &[(&str, Rect)] = &[("ndmy", r), ("pmndmy", r)];
    let gaps = [StatedGap::AtLeast(30_000), StatedGap::AtLeast(30_000)];
    for (capacitor, members) in [(Some(0), "'cap'"), (None, "'X0', 'X2'")] {
        let found = Framed {
            cells: &[cell, cell, cell],
            frames: &[&[0], &[1], &[2]],
            capacitor,
            grouped: &[0, 2],
            gaps: &gaps,
        }
        .placed(None, None);
        let members = match capacitor {
            Some(_) => format!("'X2', {members}"),
            None => members.to_string(),
        };
        assert_eq!(
            found,
            Err(Failure::Error(Error::Rows(format!(
                "place_frames: an `exclude_fill` of {members} has members in frames \
                 'frame_0' and 'frame_2', but a statement's members stand in one frame \
                 of frames side by side: the fill exclusion that it draws over them would \
                 join the frames across their gaps, which the routing moves; state one \
                 `exclude_fill` for each frame"
            ))))
        );
    }
}

#[test]
fn a_groups_areas_in_two_rows_keep_the_other_frames_fill_exclusions_across() {
    // On gf180mcuD, whose NDMY shapes keep 20 um apart or merge (DE.4):
    // frame_0 holds a cell of an `exclude_fill` group in each of two
    // rows, a 5 um square over a 40 um bar, at least 5 um apart, over
    // which the group's statement draws one box; frame_1's marker of no
    // group stands high up. The box grows up as a lowering raises the
    // square's row, so frame_1's marker keeps the fill exclusion's
    // space from the band of the group's areas across, whatever their
    // heights: 20 um from the bar's end, where a box held by one row let
    // it stand 2.5 um away, and the box that a raised row grew came
    // 10.3 um from it, which `finish` refused (the review of step 7's
    // third round). Placed again with the square's row raised 10 um,
    // the gap holds, and the box that `finish` draws there keeps the
    // space.
    let r = Rect::new;
    let (top, base, high) = (
        r(0, 0, 5_000, 5_000),
        r(0, 0, 40_000, 5_000),
        r(0, 35_000, 5_000, 40_000),
    );
    let cells: &[&[(&str, Rect)]] = &[
        &[("ndmy", top), ("pmndmy", top)],
        &[("ndmy", base), ("pmndmy", base)],
        &[("ndmy", high), ("m1", top)],
    ];
    let gaps = [StatedGap::AtLeast(2_500)];
    let framed = Framed {
        cells,
        frames: &[&[0, 1], &[2]],
        capacitor: None,
        grouped: &[0, 1],
        gaps: &gaps,
    };
    let placed = framed.placed(None, None).expect("placed");
    assert_eq!(gaps_of(&placed), [20_000]);
    assert!(placed.frames.iter().all(|f| f.bridges.is_empty()));
    let raised = [vec![15_000], Vec::new()];
    let again = framed
        .placed(Some(&raised), Some(&[20_000]))
        .expect("placed again with the square's row raised");
    assert_eq!(gaps_of(&again), [20_000]);
    // The box that `finish` draws over the areas where they stand, and
    // frame_1's marker.
    let tech = tech("gf180mcuD");
    let areas: Vec<(usize, Rect)> = (again.cell_shapes.iter())
        .filter(|c| c.shape.layer == "pmndmy")
        .map(|c| (0, c.shape.rect))
        .collect();
    let [(_, drawn)] = placed::cell_rules::bridges(&tech, &areas)[..] else {
        panic!("one box over {areas:?}");
    };
    let marker = (again.cell_shapes.iter())
        .find(|c| c.row == "row_2" && c.shape.layer == "ndmy")
        .expect("frame_1's marker")
        .shape
        .rect;
    let square = u128::from(20_000_u64).pow(2);
    assert!(
        drawn.squared_distance(&marker).is_some_and(|d| d >= square),
        "{drawn:?} and {marker:?}"
    );
}

#[test]
fn frames_keep_their_fill_exclusions_from_the_box_that_a_frames_group_draws() {
    // On gf180mcuD: frame `two`'s row of cells holds two cells of one
    // `exclude_fill` group, their stated areas 14 um apart, one tall and
    // one short, over which the group's statement draws one box, which
    // the frame holds, owned by its row; frame `four`'s marker of no
    // group high up faces the box beyond the short area but no marker:
    // it keeps the box's space, where its facing of the markers alone
    // would stand it nearer.
    let tech = tech("gf180mcuD");
    let base = placed("gf180mcuD", &[cells_row(&["X1"])]).expect("placed");
    let r = Rect::new;
    let (b, c, d) = (
        r(0, 0, 5_000, 55_000),
        r(19_000, 0, 24_000, 5_000),
        r(0, 50_000, 5_000, 55_000),
    );
    let two = marked(
        &base,
        "two",
        &[
            ("ndmy", b, Some(0)),
            ("pmndmy", b, Some(0)),
            ("ndmy", c, Some(0)),
            ("pmndmy", c, Some(0)),
        ],
    );
    let four = marked(&base, "four", &[("ndmy", d, None)]);
    assert_eq!(
        held_bridges(&tech, &two),
        vec![Bridge {
            layer: "ndmy".to_string(),
            rect: r(0, 0, 24_000, 55_000),
            group: 0,
            row: "two".to_string(),
        }]
    );
    let moved = [two];
    let held = given("gf180mcuD", |given| clearance(given, &moved, &four)).expect("rules");
    assert_eq!(held, c.x1 + 20_000);
    let views = [facing_frame(&moved[0], &[])];
    let alone = placed::facing::clearance(
        &tech,
        LeastRows::default(),
        &views,
        &facing_frame(&four, &[]),
    )
    .expect("rules");
    assert_eq!(alone, b.x1 + 20_000);
}
