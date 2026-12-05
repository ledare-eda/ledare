// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use geometry::Rect;

use super::*;
use crate::{
    Builder, Cell, CellBudgets, CutRule, DiagonalBudget, Index, LayerSections, MESH_ASPECT,
    MESH_SIZE, MOST_CELLS, MOST_ENTRIES, MeshSize, NetworkBudgets, Pin, Raised, Rules, Shape,
    Stopped, each_network_with_budgets, mesh, meshed, networks, regions,
};

fn has_cell_x_edge(m: &mesh::Mesh, x: f64) -> bool {
    m.cells.iter().any(|c| c[0] == x || c[2] == x)
}

fn has_cell_y_edge(m: &mesh::Mesh, y: f64) -> bool {
    m.cells.iter().any(|c| c[1] == y || c[3] == y)
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn shape(layer: &str, r: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.into(),
        rect: r,
        net: net.into(),
    }
}

fn pin(net: &str, layer: &str, r: Rect) -> Pin {
    Pin {
        net: net.into(),
        layer: layer.into(),
        rect: r,
    }
}

fn square_pin_at(net: &str, layer: &str, cx: i64, cy: i64) -> Pin {
    // A 2x2 square pin has all three exits (middle and both ends) at `(cx, cy)`.
    pin(net, layer, rect(cx - 1, cy - 1, cx + 1, cy + 1))
}

fn base_rules(min_width_m1: i64, min_width_m2: i64, via_space: i64) -> Rules {
    Rules {
        wires: vec!["m1".into(), "m2".into(), "m3".into()],
        node_layers: vec!["diff".into(), "tap".into(), "poly".into()],
        cuts: HashMap::from([
            (
                "via1".to_string(),
                CutRule {
                    below: vec!["m1".into()],
                    above: "m2".into(),
                    space_nm: via_space,
                    array_space_nm: via_space,
                },
            ),
            (
                "via2".to_string(),
                CutRule {
                    below: vec!["m2".into()],
                    above: "m3".into(),
                    space_nm: via_space,
                    array_space_nm: via_space,
                },
            ),
        ]),
        min_width_nm: HashMap::from([
            ("m1".to_string(), min_width_m1),
            ("m2".to_string(), min_width_m2),
            ("m3".to_string(), min_width_m2),
        ]),
    }
}

fn build_builder<'a>(
    cell: &'a Cell,
    rules: &'a Rules,
    region_of: &'a HashMap<usize, usize>,
    implants: &'a Index,
    size: MeshSize,
    aspect: f64,
) -> Builder<'a> {
    let members: Vec<usize> = (0..cell.shapes.len())
        .filter(|&k| &*cell.shapes[k].net == "a")
        .collect();
    let pins: Vec<&Pin> = cell.pins.iter().filter(|p| &*p.net == "a").collect();
    let mut cells_left = MOST_CELLS;
    let mut diag = DiagonalBudget::default();
    Builder::new(
        "a",
        cell,
        members,
        region_of,
        pins,
        rules,
        implants,
        size,
        aspect,
        Vec::new(),
        LayerSections::CurrentDensity(1.0),
        None,
        &mut cells_left,
        &mut diag,
    )
    .expect("builder")
}

fn planned_cuts<'a>(builder: &'a Builder<'a>) -> &'a [PlannedCutArray<'a>] {
    builder.planned_cuts.as_deref().expect("planned cuts")
}

/// Filled 4x4 grid is accepted as a single footprint on both `m1` and `m2`,
/// reducing grid lines and cell counts while keeping `Cut.shapes` (all 16 cuts),
/// midpoint, and resistance-sharing count unchanged.
#[test]
fn filled_grid_is_footprinted_and_preserves_cut_shapes() {
    let mut shapes = vec![
        shape("m1", rect(0, 0, 10_000, 10_000), "a"),
        shape("m2", rect(0, 0, 10_000, 10_000), "a"),
    ];
    let mut via_indices = Vec::new();
    for ix in 0..4i64 {
        for iy in 0..4i64 {
            let x0 = 1000 + ix * 520;
            let y0 = 1000 + iy * 520;
            via_indices.push(shapes.len());
            shapes.push(shape("via1", rect(x0, y0, x0 + 260, y0 + 260), "a"));
        }
    }
    let cell = Cell {
        shapes,
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let rules = base_rules(1000, 1000, 260);
    let region_of = regions(&cell.shapes);
    let implants = Index::default();
    let builder = build_builder(&cell, &rules, &region_of, &implants, MESH_SIZE, MESH_ASPECT);
    assert_eq!(planned_cuts(&builder).len(), 1);
    let planned = &planned_cuts(&builder)[0];
    assert_eq!(planned.shapes, via_indices);
    assert!(planned.footprinted_below, "m1 should accept footprint");
    assert!(planned.footprinted_above, "m2 should accept footprint");
    assert_eq!(planned.bound, rect(1000, 1000, 2820, 2820));

    // Compare footprinted cell count against raw 16-cut mesh: strictly fewer cells
    // and interior via edges (1260, 1520, ...) are absent from emitted cell edges.
    let fp_mesh = &builder.meshes["m1"][0].0.mesh;
    let raw_cuts: Vec<Rect> = via_indices.iter().map(|&k| cell.shapes[k].rect).collect();
    let raw_mesh = meshed(
        &[rect(0, 0, 10_000, 10_000)],
        MeshSize::int(1000),
        3.0,
        &raw_cuts,
        MOST_CELLS,
    )
    .expect("raw mesh");
    assert!(
        fp_mesh.cells.len() < raw_mesh.cells.len(),
        "fp cells {} should be < raw cells {}",
        fp_mesh.cells.len(),
        raw_mesh.cells.len()
    );
    assert!(!has_cell_x_edge(fp_mesh, 1260.0));
    assert!(!has_cell_x_edge(fp_mesh, 1520.0));

    let nets = networks(&cell, &rules, MESH_SIZE, MESH_ASPECT, None).expect("networks");
    assert_eq!(nets.len(), 1);
    assert_eq!(nets[0].cuts.len(), 1);
    assert_eq!(nets[0].cuts[0].shapes, via_indices);
    assert_eq!(
        (nets[0].cuts[0].x_nm, nets[0].cuts[0].y_nm),
        (1910.0, 1910.0)
    );
}

/// The `L_∞` distance-cover check rejects a 3x3 hollow ring of vias (center via
/// missing) while keeping it as one compact `Cut` with 8 shapes.
#[test]
fn hollow_ring_is_rejected_by_distance_cover() {
    let mut shapes = vec![
        shape("m1", rect(0, 0, 5000, 5000), "a"),
        shape("m2", rect(0, 0, 5000, 5000), "a"),
    ];
    for ix in 0..3i64 {
        for iy in 0..3i64 {
            if ix == 1 && iy == 1 {
                continue;
            }
            let x0 = 1000 + ix * 520;
            let y0 = 1000 + iy * 520;
            shapes.push(shape("via1", rect(x0, y0, x0 + 260, y0 + 260), "a"));
        }
    }
    let cell = Cell {
        shapes,
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let rules = base_rules(1000, 1000, 260);
    let region_of = regions(&cell.shapes);
    let implants = Index::default();
    let builder = build_builder(&cell, &rules, &region_of, &implants, MESH_SIZE, MESH_ASPECT);
    assert_eq!(planned_cuts(&builder).len(), 1);
    assert_eq!(planned_cuts(&builder)[0].shapes.len(), 8);
    assert!(!planned_cuts(&builder)[0].footprinted_below);
    assert!(!planned_cuts(&builder)[0].footprinted_above);
}

/// L-shaped layouts are rejected: (a) an L-shaped via array inside a square pad
/// fails the `L_∞` distance-cover check, and (b) a filled 2x2 array whose
/// bounding box protrudes into an L-shaped metal's empty cutout fails piece
/// containment on that layer while still footprinting independently on the full
/// square layer above it.
#[test]
fn l_shapes_are_rejected_by_containment_and_distance_cover() {
    // (a) L-shaped 3-via cluster inside a full pad: rejected by distance cover.
    let l_vias_cell = Cell {
        shapes: vec![
            shape("m1", rect(0, 0, 4000, 4000), "a"),
            shape("m2", rect(0, 0, 4000, 4000), "a"),
            shape("via1", rect(1000, 1000, 1260, 1260), "a"),
            shape("via1", rect(1520, 1000, 1780, 1260), "a"),
            shape("via1", rect(1000, 1520, 1260, 1780), "a"),
        ],
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let rules = base_rules(1000, 1000, 260);
    let region_of = regions(&l_vias_cell.shapes);
    let implants = Index::default();
    let b = build_builder(
        &l_vias_cell,
        &rules,
        &region_of,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    assert_eq!(planned_cuts(&b).len(), 1);
    assert!(!planned_cuts(&b)[0].footprinted_below);
    assert!(!planned_cuts(&b)[0].footprinted_above);

    // (b) L-shaped m1 with a corner cutout inside B (while m2 is full square and
    // cuts cover B under L_inf growth because gap is generous): m1 fails piece
    // containment, while m2 independently passes every check.
    let l_metal_cell = Cell {
        shapes: vec![
            // m1 is [0, 3000]^2 minus cutout [1300, 3000] x [1300, 3000]
            shape("m1", rect(0, 0, 3000, 1300), "a"),
            shape("m1", rect(0, 1300, 1300, 3000), "a"),
            shape("m2", rect(0, 0, 3000, 3000), "a"),
            // 3 vias on the L arms: with gap=600 -> r=300 covers B=[1000,1560]^2
            // completely (distance cover passes), while [1300,1560]x[1300,1560]
            // is empty on m1 (piece containment rejects m1, accepts m2).
            shape("via1", rect(1000, 1000, 1260, 1260), "a"),
            shape("via1", rect(1300, 1000, 1560, 1260), "a"),
            shape("via1", rect(1000, 1300, 1260, 1560), "a"),
        ],
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let wide_gap_rules = base_rules(1000, 1000, 600);
    let region_of2 = regions(&l_metal_cell.shapes);
    let b2 = build_builder(
        &l_metal_cell,
        &wide_gap_rules,
        &region_of2,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    assert_eq!(planned_cuts(&b2).len(), 1);
    assert!(
        !planned_cuts(&b2)[0].footprinted_below,
        "m1 notch inside B must fail piece containment"
    );
    assert!(
        planned_cuts(&b2)[0].footprinted_above,
        "m2 full square must independently pass all checks"
    );
}

/// Staggered corner-to-corner `via1`/`via2` landing on `m2` (preamplifier `vss`
/// `m2` style): `via1` and `via2` bounding boxes overlap on `m2` even though
/// their individual cuts are disjoint, so symmetric obstacle disjointness
/// rejects BOTH on `m2` while `m1` and `m3` stay unaffected (and no zero-ohm
/// short occurs on `m2`).
#[test]
fn staggered_via1_via2_corner_landing_is_symmetrically_rejected() {
    let make_cell = |via2_first: bool| {
        let mut shapes = vec![
            shape("m1", rect(0, 0, 2000, 2000), "a"),
            shape("m2", rect(0, 0, 2000, 2000), "a"),
            shape("m3", rect(0, 0, 2000, 2000), "a"),
        ];
        // Two via1s on the NW-SE diagonal, two via2s on the SW-NE diagonal:
        // individual cuts are disjoint, but both arrays share B = [400, 1200]^2!
        let v1 = [
            shape("via1", rect(400, 940, 660, 1200), "a"),
            shape("via1", rect(940, 400, 1200, 660), "a"),
        ];
        let v2 = [
            shape("via2", rect(400, 400, 660, 660), "a"),
            shape("via2", rect(940, 940, 1200, 1200), "a"),
        ];
        if via2_first {
            shapes.extend(v2);
            shapes.extend(v1);
        } else {
            shapes.extend(v1);
            shapes.extend(v2);
        }
        Cell {
            shapes,
            pins: Vec::new(),
            faces: Vec::new(),
        }
    };
    let rules = base_rules(400, 400, 400);
    let implants = Index::default();
    for via2_first in [false, true] {
        let c = make_cell(via2_first);
        let region_of = regions(&c.shapes);
        let b = build_builder(&c, &rules, &region_of, &implants, MESH_SIZE, MESH_ASPECT);
        assert_eq!(planned_cuts(&b).len(), 2);
        for p in planned_cuts(&b) {
            if p.cut_layer == "via1" {
                assert!(
                    !p.footprinted_above,
                    "via1 on m2 must be rejected by obstacle disjointness"
                );
            } else {
                assert!(
                    !p.footprinted_below,
                    "via2 on m2 must be rejected by obstacle disjointness"
                );
            }
        }
        // Verify via1 and via2 are NOT shorted on m2 in the built network!
        let built = networks(&c, &rules, MESH_SIZE, MESH_ASPECT, None).expect("networks");
        assert_eq!(built[0].cuts.len(), 2);
        // Cut 0 is via1 (a[0]=m1, b[0]=m2), Cut 1 is via2 (a[1]=m2, b[1]=m3).
        assert_ne!(
            built[0].b[0], built[0].a[1],
            "staggered via1 and via2 must stay distinct nodes on m2"
        );
    }
}

/// Overlapping candidate footprints `B1` and `B2` on the same layer are
/// symmetrically rejected regardless of shape/array order — even when both
/// arrays are filled 2x2 grids that individually pass the other footprint
/// soundness checks!
#[test]
fn overlapping_candidate_footprints_reject_symmetrically_independent_of_order() {
    let make_cell = |reverse: bool| {
        let mut shapes = vec![
            shape("m1", rect(0, 0, 4000, 4000), "a"),
            shape("m2", rect(0, 0, 4000, 4000), "a"),
            shape("m3", rect(0, 0, 4000, 4000), "a"),
        ];
        // via1 2x2 at [400, 1200] x [400, 1200] (cuts 260x260, gap=280)
        let mut v1 = Vec::new();
        for x in [400, 940] {
            for y in [400, 940] {
                v1.push(shape("via1", rect(x, y, x + 260, y + 260), "a"));
            }
        }
        // via2 2x2 shifted into the gap/overlap [670, 1470] x [670, 1470]:
        // B1 and B2 overlap ([670, 1200]^2), while individual cuts are disjoint!
        let mut v2 = Vec::new();
        for x in [670, 1210] {
            for y in [670, 1210] {
                v2.push(shape("via2", rect(x, y, x + 260, y + 260), "a"));
            }
        }
        if reverse {
            shapes.extend(v2);
            shapes.extend(v1);
        } else {
            shapes.extend(v1);
            shapes.extend(v2);
        }
        Cell {
            shapes,
            pins: Vec::new(),
            faces: Vec::new(),
        }
    };
    let rules = base_rules(1000, 1000, 300);
    let implants = Index::default();
    for reverse in [false, true] {
        let c = make_cell(reverse);
        let region_of = regions(&c.shapes);
        let b = build_builder(&c, &rules, &region_of, &implants, MESH_SIZE, MESH_ASPECT);
        assert_eq!(planned_cuts(&b).len(), 2);
        for p in planned_cuts(&b) {
            if p.cut_layer == "via1" {
                assert!(p.footprinted_below, "via1 on m1 has no conflict");
                assert!(!p.footprinted_above, "via1 on m2 conflicts with via2 B'");
            } else {
                assert!(!p.footprinted_below, "via2 on m2 conflicts with via1 B'");
                assert!(p.footprinted_above, "via2 on m3 has no conflict");
            }
        }
    }
}

/// Two filled candidate arrays whose individual cuts are completely disjoint
/// and sit outside each other's bounding boxes, while their bounding boxes `B1`
/// and `B2` cross like a `+` in each other's inter-cut gaps: symmetric
/// obstacle disjointness rejects BOTH arrays on the shared layer regardless of
/// input order, keeping both distinct on `m2` and footprinted on `m1`/`m3`.
#[test]
fn crossing_bounds_in_gaps_reject_both_arrays_symmetrically() {
    let make_cell = |reverse: bool| {
        let mut shapes = vec![
            shape("m1", rect(0, 0, 4000, 4000), "a"),
            shape("m2", rect(0, 0, 4000, 4000), "a"),
            shape("m3", rect(0, 0, 4000, 4000), "a"),
        ];
        // Horizontal 2x1 via1 pair: B1 = [1000, 1500] x [1600, 1750] (gap x=[1150, 1350]).
        let v1 = [
            shape("via1", rect(1000, 1600, 1150, 1750), "a"),
            shape("via1", rect(1350, 1600, 1500, 1750), "a"),
        ];
        // Vertical 1x2 via2 pair: B2 = [1180, 1320] x [1400, 1950] (gap y=[1550, 1800]).
        // Every via1 cut is strictly disjoint from B2, and every via2 cut is
        // strictly disjoint from B1, yet B1 ∩ B2 = [1180, 1320] x [1600, 1750]!
        let v2 = [
            shape("via2", rect(1180, 1400, 1320, 1550), "a"),
            shape("via2", rect(1180, 1800, 1320, 1950), "a"),
        ];
        if reverse {
            shapes.extend(v2);
            shapes.extend(v1);
        } else {
            shapes.extend(v1);
            shapes.extend(v2);
        }
        Cell {
            shapes,
            pins: Vec::new(),
            faces: Vec::new(),
        }
    };
    let rules = base_rules(1000, 1000, 260);
    let implants = Index::default();
    for reverse in [false, true] {
        let c = make_cell(reverse);
        let region_of = regions(&c.shapes);
        let b = build_builder(&c, &rules, &region_of, &implants, MESH_SIZE, MESH_ASPECT);
        assert_eq!(planned_cuts(&b).len(), 2);
        for p in planned_cuts(&b) {
            if p.cut_layer == "via1" {
                assert!(p.footprinted_below, "via1 on m1 has no conflict");
                assert!(!p.footprinted_above, "via1 on m2 crosses via2 bound in gap");
            } else {
                assert!(!p.footprinted_below, "via2 on m2 crosses via1 bound in gap");
                assert!(p.footprinted_above, "via2 on m3 has no conflict");
            }
        }
        let built = networks(&c, &rules, MESH_SIZE, MESH_ASPECT, None).expect("networks");
        assert_eq!(built[0].cuts.len(), 2);
        assert_ne!(
            built[0].b[0], built[0].a[1],
            "crossing-gap via1 and via2 arrays must not short on m2"
        );
    }
}

/// Obstacle disjointness rejects a footprint overlapping an unattached raw cut
/// (a cut missing metal on the other side, still projected by `joining(L)`) and
/// also rejects a footprint overlapping a cut attached to a different
/// `below_layer`.
#[test]
fn unattached_and_other_below_raw_cut_obstacles_reject_footprint() {
    // Case A: unattached raw via2 sitting inside via1's B on m2 (no m3 drawn!).
    let unattached_cell = Cell {
        shapes: vec![
            shape("m1", rect(0, 0, 4000, 4000), "a"),
            shape("m2", rect(0, 0, 4000, 4000), "a"),
            shape("via1", rect(1000, 1000, 1260, 1260), "a"),
            shape("via1", rect(1520, 1000, 1780, 1260), "a"),
            shape("via1", rect(1000, 1520, 1260, 1780), "a"),
            shape("via1", rect(1520, 1520, 1780, 1780), "a"),
            // Unattached via2 sitting in the center gap of via1's B on m2:
            shape("via2", rect(1300, 1300, 1480, 1480), "a"),
        ],
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let rules = base_rules(1000, 1000, 260);
    let region_of = regions(&unattached_cell.shapes);
    let implants = Index::default();
    let b = build_builder(
        &unattached_cell,
        &rules,
        &region_of,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    assert_eq!(planned_cuts(&b).len(), 1);
    assert!(
        planned_cuts(&b)[0].footprinted_below,
        "m1 has no via2 obstacle"
    );
    assert!(
        !planned_cuts(&b)[0].footprinted_above,
        "m2 must reject footprint overlapping unattached raw via2"
    );

    // Case B: a cut whose `below` lists `["m1", "poly"]` attaches to `m1`
    // (rule order), leaving a raw projected obstacle on `poly` that must reject
    // a compact array attached to `poly`.
    let mut multi_below_rules = base_rules(1000, 1000, 260);
    multi_below_rules.wires = vec!["poly".into(), "m1".into(), "m2".into()];
    multi_below_rules.node_layers = vec!["diff".into(), "tap".into()];
    multi_below_rules.min_width_nm.insert("poly".into(), 1000);
    multi_below_rules.cuts.insert(
        "contact".into(),
        CutRule {
            below: vec!["m1".into(), "poly".into()],
            above: "m2".into(),
            space_nm: 260,
            array_space_nm: 260,
        },
    );
    let other_below_cell = Cell {
        shapes: vec![
            shape("poly", rect(0, 0, 4000, 4000), "a"),
            shape("m2", rect(0, 0, 4000, 4000), "a"),
            // Compact 2x2 contact array on poly alone (no m1 under it -> below_layer = poly):
            shape("contact", rect(1000, 1000, 1260, 1260), "a"),
            shape("contact", rect(1520, 1000, 1780, 1260), "a"),
            shape("contact", rect(1000, 1520, 1260, 1780), "a"),
            shape("contact", rect(1520, 1520, 1780, 1780), "a"),
            // Small m1 island in the center gap + contact overlapping BOTH m1 and poly:
            // attaches to `m1` (not `poly`), but `joining("poly")` still projects it!
            shape("m1", rect(1300, 1300, 1480, 1480), "a"),
            shape("contact", rect(1320, 1320, 1460, 1460), "a"),
        ],
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let region_of2 = regions(&other_below_cell.shapes);
    let b2 = build_builder(
        &other_below_cell,
        &multi_below_rules,
        &region_of2,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    let poly_array = planned_cuts(&b2)
        .iter()
        .find(|p| p.below_layer == "poly")
        .expect("poly array");
    assert_eq!(poly_array.shapes.len(), 4);
    assert!(
        !poly_array.footprinted_below,
        "poly must reject footprint overlapping contact attached to m1"
    );
}

/// Exact doubled-integer pin-exit exclusion rejects a footprint when a pin exit
/// lies on the closed boundary of `B` (even at `2^52 nm` where `f64` loses
/// half-integer precision), accepts unpinned footprints at `2^52 nm`, and
/// handles extreme `i64` coordinates without overflow in `exact_union_area_u128`
/// and `distance_cover`.
#[test]
fn closed_pin_boundary_and_large_coordinates_stay_exact() {
    // Pin exit strictly on the right boundary edge of B = [1000, 1780]^2: (1780, 1390).
    let edge_pin_cell = Cell {
        shapes: vec![
            shape("m1", rect(0, 0, 4000, 4000), "a"),
            shape("m2", rect(0, 0, 4000, 4000), "a"),
            shape("via1", rect(1000, 1000, 1260, 1260), "a"),
            shape("via1", rect(1520, 1000, 1780, 1260), "a"),
            shape("via1", rect(1000, 1520, 1260, 1780), "a"),
            shape("via1", rect(1520, 1520, 1780, 1780), "a"),
        ],
        pins: vec![square_pin_at("a", "m1", 1780, 1390)],
        faces: Vec::new(),
    };
    let rules = base_rules(1000, 1000, 260);
    let region_of = regions(&edge_pin_cell.shapes);
    let implants = Index::default();
    let b = build_builder(
        &edge_pin_cell,
        &rules,
        &region_of,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    assert!(
        !planned_cuts(&b)[0].footprinted_below,
        "pin exit on closed boundary of B must reject m1 footprint"
    );
    assert!(
        planned_cuts(&b)[0].footprinted_above,
        "m2 has no pin and must still footprint"
    );

    // At `2^52 nm`, exact doubled-integer `ExactPointBvh` rejects an edge pin
    // on `m1` while unpinned `m2` cleanly accepts footprinting in piece-local
    // coordinates.
    let base: i64 = 1i64 << 52;
    let shifted_cell = Cell {
        shapes: vec![
            shape("m1", rect(base, 0, base + 4000, 4000), "a"),
            shape("m2", rect(base, 0, base + 4000, 4000), "a"),
            shape("via1", rect(base + 1000, 1000, base + 1260, 1260), "a"),
            shape("via1", rect(base + 1520, 1000, base + 1780, 1260), "a"),
            shape("via1", rect(base + 1000, 1520, base + 1260, 1780), "a"),
            shape("via1", rect(base + 1520, 1520, base + 1780, 1780), "a"),
        ],
        pins: vec![square_pin_at("a", "m1", base + 1780, 1390)],
        faces: Vec::new(),
    };
    let region_of2 = regions(&shifted_cell.shapes);
    let b2 = build_builder(
        &shifted_cell,
        &rules,
        &region_of2,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    assert!(!planned_cuts(&b2)[0].footprinted_below);
    assert!(planned_cuts(&b2)[0].footprinted_above);

    // `ExactPointBvh` distinguishes exact half-integer coordinates even at `2^52 nm`.
    let hi_bound = rect(base + 1000, 1000, base + 1780, 1780);
    let half_outside = (2 * i128::from(base + 1780) + 1, 2 * 1390i128);
    let exact_edge = (2 * i128::from(base + 1780), 2 * 1390i128);
    let bvh_out = ExactPointBvh::build(&[half_outside]);
    let mut budget = 100usize;
    assert_eq!(
        bvh_out.any_in_closed_rect_budgeted(&hi_bound, &mut budget),
        Ok(false)
    );
    let bvh_edge = ExactPointBvh::build(&[half_outside, exact_edge]);
    let mut collected = Vec::new();
    bvh_edge.collect_in_closed_rect(&hi_bound, &mut collected);
    assert_eq!(collected, vec![1]);
    let mut zero_budget = 0usize;
    assert_eq!(
        bvh_edge.any_in_closed_rect_budgeted(&hi_bound, &mut zero_budget),
        Err(())
    );

    // Exact u128 union area and distance cover work without overflow even at i64 extremes.
    let huge = rect(i64::MIN, i64::MIN, i64::MAX, i64::MAX);
    assert_eq!(exact_union_area_u128(&[huge]), huge.wide_area());
    let left_half = rect(i64::MIN, i64::MIN, 0, i64::MAX);
    let right_half = rect(0, i64::MIN, i64::MAX, i64::MAX);
    assert_eq!(
        exact_union_area_u128(&[left_half, right_half]),
        huge.wide_area()
    );
    // Widened i128 growth in distance_cover does not overflow near i64::MIN / i64::MAX.
    let c0 = rect(i64::MIN, 0, i64::MIN + 100, 100);
    let c1 = rect(i64::MIN + 200, 0, i64::MIN + 300, 100);
    let b_ext = c0.union(&c1);
    assert!(distance_cover(b_ext, &[c0, c1], 100));
    assert!(!distance_cover(b_ext, &[c0, c1], 98));
}

/// Multi-pin bisection and exact `∂B_k` clipping guarantee that distinct pin
/// exits stay distinct in the built `Network` even when compact arrays are
/// footprinted on the same piece — covering `(7,7)+(9,10)`, `(8,7)+(8,13)`,
/// `4000x4000` closely spaced pins, and multi-array `y`-band configurations.
#[test]
fn quadtree_footprinting_preserves_distinct_pin_exits_across_pin_configurations() {
    // 1. `(7, 7) + (9, 10)` on `20x20` with compact array at `[0, 4] x [0, 12]`.
    let cuts1 = [
        rect(0, 0, 1, 7),
        rect(3, 0, 4, 7),
        rect(0, 9, 1, 12),
        rect(3, 9, 4, 12),
    ];
    let mut shapes1 = vec![
        shape("m1", rect(0, 0, 20, 20), "a"),
        shape("m2", rect(0, 0, 20, 20), "a"),
    ];
    for c in cuts1 {
        shapes1.push(shape("via1", c, "a"));
    }
    let cell1 = Cell {
        shapes: shapes1,
        pins: vec![
            square_pin_at("a", "m1", 7, 7),
            square_pin_at("a", "m1", 9, 10),
        ],
        faces: Vec::new(),
    };
    let rules1 = base_rules(7, 7, 2);
    let reg1 = regions(&cell1.shapes);
    let implants = Index::default();
    let b1 = build_builder(&cell1, &rules1, &reg1, &implants, MESH_SIZE, MESH_ASPECT);
    assert!(planned_cuts(&b1)[0].footprinted_below);
    assert!(planned_cuts(&b1)[0].footprinted_above);
    let net1 = networks(&cell1, &rules1, MESH_SIZE, MESH_ASPECT, None).expect("net1");
    assert_ne!(
        net1[0].pins[0][0].nodes, net1[0].pins[1][0].nodes,
        "final network must keep (7,7) and (9,10) distinct"
    );

    // 2. `(8, 7) + (8, 13)` vertically aligned on `20x20`.
    let cuts2 = [
        rect(0, 6, 1, 9),
        rect(3, 6, 4, 9),
        rect(0, 11, 1, 14),
        rect(3, 11, 4, 14),
    ];
    let mut shapes2 = vec![
        shape("m1", rect(0, 0, 20, 20), "a"),
        shape("m2", rect(0, 0, 20, 20), "a"),
    ];
    for c in cuts2 {
        shapes2.push(shape("via1", c, "a"));
    }
    let cell2 = Cell {
        shapes: shapes2,
        pins: vec![
            square_pin_at("a", "m1", 8, 7),
            square_pin_at("a", "m1", 8, 13),
        ],
        faces: Vec::new(),
    };
    let rules2 = base_rules(10, 10, 2);
    let reg2 = regions(&cell2.shapes);
    let b2 = build_builder(&cell2, &rules2, &reg2, &implants, MESH_SIZE, MESH_ASPECT);
    assert!(planned_cuts(&b2)[0].footprinted_below);
    assert!(planned_cuts(&b2)[0].footprinted_above);
    let net2 = networks(&cell2, &rules2, MESH_SIZE, MESH_ASPECT, None).expect("net2");
    assert_ne!(net2[0].pins[0][0].nodes, net2[0].pins[1][0].nodes);

    // 3. `4000x4000` with narrow band cut and closely spaced pins.
    let piece3 = rect(0, 0, 4000, 4000);
    let array_cuts = [
        rect(1000, 0, 1450, 450),
        rect(1550, 0, 2000, 450),
        rect(1000, 550, 1450, 1000),
        rect(1550, 550, 2000, 1000),
    ];
    let band_cut = rect(3500, 2760, 3600, 2880);
    let rules3 = base_rules(2000, 2000, 100);
    for pin_coords in [
        vec![(1400, 2820), (1600, 2820)],
        vec![(1300, 2820), (1350, 2820), (1400, 2820)],
    ] {
        let mut shapes = vec![
            shape("m1", piece3, "a"),
            shape("m2", piece3, "a"),
            shape("via1", band_cut, "a"),
        ];
        for c in array_cuts {
            shapes.push(shape("via1", c, "a"));
        }
        let pins = pin_coords
            .iter()
            .map(|&(x, y)| square_pin_at("a", "m1", x, y))
            .collect();
        let c = Cell {
            shapes,
            pins,
            faces: Vec::new(),
        };
        let reg = regions(&c.shapes);
        let b = build_builder(&c, &rules3, &reg, &implants, MESH_SIZE, MESH_ASPECT);
        let compact = planned_cuts(&b)
            .iter()
            .find(|p| p.shapes.len() == 4)
            .expect("compact array");
        assert!(compact.footprinted_below);
        assert!(compact.footprinted_above);
        let net = networks(&c, &rules3, MESH_SIZE, MESH_ASPECT, None).expect("net3");
        for i in 0..pin_coords.len() {
            for j in (i + 1)..pin_coords.len() {
                assert_ne!(
                    net[0].pins[i][0].nodes, net[0].pins[j][0].nodes,
                    "distinct pins {i} and {j} must never merge"
                );
            }
        }
    }

    // 4. Two disjoint 2x2 arrays in different `y`-bands alongside two close pins.
    let a1 = [
        rect(1000, 0, 1450, 250),
        rect(1550, 0, 2000, 250),
        rect(1000, 350, 1450, 600),
        rect(1550, 350, 2000, 600),
    ];
    let a2 = [
        rect(1000, 1200, 1450, 1450),
        rect(1550, 1200, 2000, 1450),
        rect(1000, 1550, 1450, 1800),
        rect(1550, 1550, 2000, 1800),
    ];
    let mut shapes4 = vec![
        shape("m1", piece3, "a"),
        shape("m2", piece3, "a"),
        shape("via1", band_cut, "a"),
    ];
    for c in a1.into_iter().chain(a2) {
        shapes4.push(shape("via1", c, "a"));
    }
    let cell4 = Cell {
        shapes: shapes4,
        pins: vec![
            square_pin_at("a", "m1", 1400, 2820),
            square_pin_at("a", "m1", 1600, 2820),
        ],
        faces: Vec::new(),
    };
    let reg4 = regions(&cell4.shapes);
    let b4 = build_builder(&cell4, &rules3, &reg4, &implants, MESH_SIZE, MESH_ASPECT);
    let compact4: Vec<_> = planned_cuts(&b4)
        .iter()
        .filter(|p| p.shapes.len() == 4)
        .collect();
    assert_eq!(compact4.len(), 2);
    assert!(
        compact4
            .iter()
            .all(|p| p.footprinted_below && p.footprinted_above)
    );
    let built4 = networks(&cell4, &rules3, MESH_SIZE, MESH_ASPECT, None).expect("net4");
    assert_ne!(built4[0].pins[0][0].nodes, built4[0].pins[1][0].nodes);
}

/// `CellBudgets` accounts cleanly for footprinted piece meshes without
/// over-charging: exact budget `c_m1 + c_m2` succeeds while `c_m1 + c_m2 - 1`
/// refuses with `Raised::Memory`.
#[test]
fn cell_budgets_match_footprinted_mesh_cell_counts_exactly() {
    let cuts = [
        rect(0, 0, 1, 7),
        rect(3, 0, 4, 7),
        rect(0, 9, 1, 12),
        rect(3, 9, 4, 12),
    ];
    let m1_rect = rect(0, 0, 20, 20);
    let m2_rect = rect(0, 0, 4, 12);
    let mut shapes = vec![shape("m1", m1_rect, "a"), shape("m2", m2_rect, "a")];
    for c in cuts {
        shapes.push(shape("via1", c, "a"));
    }
    let test_cell = Cell {
        shapes,
        pins: vec![
            square_pin_at("a", "m1", 7, 7),
            square_pin_at("a", "m1", 9, 10),
        ],
        faces: Vec::new(),
    };
    let rules = base_rules(7, 20, 2);
    let region_of = regions(&test_cell.shapes);
    let implants = Index::default();
    let probe = build_builder(
        &test_cell,
        &rules,
        &region_of,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    let exact_total: usize = probe
        .meshes
        .values()
        .flat_map(|v| v.iter())
        .map(|(r, _)| r.mesh.cells.len())
        .sum();
    assert!(exact_total > 1);

    let exact_budget = NetworkBudgets {
        net_cells: exact_total,
        total_cells: exact_total,
        ..NetworkBudgets::streaming()
    };
    let mut built_count = 0usize;
    each_network_with_budgets(
        &test_cell,
        &rules,
        MESH_SIZE,
        MESH_ASPECT,
        None,
        LayerSections::CurrentDensity(1.0),
        None,
        exact_budget,
        |net| {
            built_count += 1;
            assert_ne!(net.pins[0][0].nodes, net.pins[1][0].nodes);
            Ok::<(), ()>(())
        },
    )
    .expect("exact budget must succeed");
    assert_eq!(built_count, 1);

    let short_by_one = NetworkBudgets {
        net_cells: exact_total - 1,
        total_cells: exact_total - 1,
        ..NetworkBudgets::streaming()
    };
    let err = each_network_with_budgets(
        &test_cell,
        &rules,
        MESH_SIZE,
        MESH_ASPECT,
        None,
        LayerSections::CurrentDensity(1.0),
        None,
        short_by_one,
        |_| Ok::<(), ()>(()),
    );
    assert!(
        matches!(err, Err(Stopped::Raised(Raised::Memory(_)))),
        "budget exact_total - 1 must refuse, got {err:?}"
    );
}

/// Many filled via arrays on one bus with pins run in `O(N log N)` time,
/// collapse interior cut lines cleanly, and preserve every `Cut.shapes` entry.
#[test]
fn many_filled_via_arrays_on_bus_collapse_fast_and_preserve_cuts() {
    let n_arrays = 128i64;
    let pitch = 4000i64;
    let total_w = n_arrays * pitch + 2000;
    let mut shapes = vec![
        shape("m1", rect(0, 0, total_w, 4000), "a"),
        shape("m2", rect(0, 0, total_w, 4000), "a"),
    ];
    for a in 0..n_arrays {
        let ox = 1000 + a * pitch;
        for ix in 0..4i64 {
            for iy in 0..4i64 {
                let x0 = ox + ix * 520;
                let y0 = 1000 + iy * 520;
                shapes.push(shape("via1", rect(x0, y0, x0 + 260, y0 + 260), "a"));
            }
        }
    }
    let test_cell = Cell {
        shapes,
        pins: vec![square_pin_at("a", "m2", 200, 2000)],
        faces: Vec::new(),
    };
    let rules = base_rules(1000, 1000, 260);
    let region_of = regions(&test_cell.shapes);
    let implants = Index::default();
    let builder = build_builder(
        &test_cell,
        &rules,
        &region_of,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    assert_eq!(planned_cuts(&builder).len(), n_arrays as usize);
    assert!(
        planned_cuts(&builder)
            .iter()
            .all(|p| p.shapes.len() == 16 && p.footprinted_below && p.footprinted_above)
    );
    let m2_mesh = &builder.meshes["m2"][0].0.mesh;
    // Footprinted m2 omits interior via y-edges (1260, 1520, ...).
    assert!(!has_cell_y_edge(m2_mesh, 1260.0));
    assert!(!has_cell_y_edge(m2_mesh, 1520.0));
}

/// Terminal-partition verification tracks transitive pin-cut equivalence
/// through an un-footprinted cut touching a pin exit, rejecting footprinting
/// when a second pin would merge into that cut's root.
#[test]
fn terminal_partition_preserves_pin_cut_transitive_equivalence() {
    let piece = [rect(0, 0, 4000, 4000)];
    let array_cuts = [
        rect(1000, 0, 1450, 450),
        rect(1550, 0, 2000, 450),
        rect(1000, 550, 1450, 1000),
        rect(1550, 550, 2000, 1000),
    ];
    // Singleton via at [1550, 1650] x [2760, 2880] creates the y-band [2760, 2880]
    // AND touches pin p2 at (1600, 2820); p1 at (1400, 2820) must NOT merge into
    // this singleton via's electrical root when array_cuts are footprinted!
    let singleton = rect(1550, 2760, 1650, 2880);
    let mut shapes = vec![
        shape("m1", piece[0], "a"),
        shape("m2", piece[0], "a"),
        shape("via1", singleton, "a"),
    ];
    for c in array_cuts {
        shapes.push(shape("via1", c, "a"));
    }
    let test_cell = Cell {
        shapes,
        pins: vec![
            square_pin_at("a", "m1", 1400, 2820),
            square_pin_at("a", "m1", 1600, 2820),
        ],
        faces: Vec::new(),
    };
    let rules = base_rules(2000, 2000, 100);
    let built = networks(&test_cell, &rules, MESH_SIZE, MESH_ASPECT, None).expect("networks");
    let singleton_cut_idx = built[0]
        .cuts
        .iter()
        .position(|c| c.shapes.len() == 1)
        .expect("singleton cut");
    let singleton_m1_node = built[0].a[singleton_cut_idx];
    assert_eq!(
        built[0].pins[1][0].nodes,
        vec![singleton_m1_node],
        "p2 shares singleton cut's m1 node"
    );
    assert_ne!(
        built[0].pins[0][0].nodes,
        vec![singleton_m1_node],
        "p1 must remain distinct from singleton cut's m1 node"
    );
}

/// Piece-local exact doubled-integer pin lookup (`Mesh::at_exact`) never drops
/// a boundary pin exit via sub-cell rounding even when a 10-cut array is
/// footprinted on `[-19, 0] x [-20, 1]`.
#[test]
fn exact_pin_lookup_retains_boundary_exit_when_footprinted() {
    let piece = [
        rect(-19, -20, 0, -1),
        rect(-19, -1, 0, 0),
        rect(-19, 0, 0, 1),
    ];
    let cuts: Vec<Rect> = (-19..=-1)
        .step_by(2)
        .map(|x| rect(x, -11, x + 1, -10))
        .collect();
    assert_eq!(cuts.len(), 10);
    let pin_rect = rect(-9, -1, 1, 1);

    let mut shapes: Vec<Shape> = piece
        .iter()
        .map(|&r| shape("m1", r, "a"))
        .chain(std::iter::once(shape("m2", rect(-19, -20, 0, 1), "a")))
        .collect();
    for &c in &cuts {
        shapes.push(shape("via1", c, "a"));
    }
    let test_cell = Cell {
        shapes,
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: pin_rect,
        }],
        faces: Vec::new(),
    };
    let rules = base_rules(1, 1, 1);
    let region_of = regions(&test_cell.shapes);
    let implants = Index::default();
    let builder = build_builder(
        &test_cell,
        &rules,
        &region_of,
        &implants,
        MeshSize::int(7),
        3.0,
    );
    assert_eq!(planned_cuts(&builder).len(), 1);
    assert!(planned_cuts(&builder)[0].footprinted_below);
    assert!(planned_cuts(&builder)[0].footprinted_above);
    let built = networks(&test_cell, &rules, MeshSize::int(7), 3.0, None)
        .expect("networks must succeed without dropping the pin exit");
    assert_eq!(built[0].pins.len(), 1);
    assert_eq!(built[0].pins[0].len(), 3, "all three exits present");
}

/// Deduplicating piece-cut overlaps during collection avoids `S * C` bloat
/// when many overlapping metal shapes cover many cuts (both with and without
/// candidate compact arrays).
#[test]
fn overlap_collection_deduplicates_stacked_shapes_and_cuts() {
    // S = 150 overlapping metal shapes covering C = 150 cuts:
    // (a) no candidate arrays (singletons spaced > gap)
    let mut shapes_no_cand = Vec::new();
    for i in 0..150i64 {
        shapes_no_cand.push(shape("m1", rect(i, 0, 100_000 + i, 2000), "a"));
    }
    shapes_no_cand.push(shape("m2", rect(0, 0, 100_200, 2000), "a"));
    for c in 0..150i64 {
        let x0 = 200 + c * 600;
        shapes_no_cand.push(shape("via1", rect(x0, 500, x0 + 100, 600), "a"));
    }
    let cell_no_cand = Cell {
        shapes: shapes_no_cand,
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let rules = base_rules(1000, 1000, 100);
    let built_no_cand = networks(&cell_no_cand, &rules, MESH_SIZE, MESH_ASPECT, None)
        .expect("stacked shapes without candidates");
    assert_eq!(built_no_cand[0].cuts.len(), 150);

    // (b) with a candidate compact array alongside unfootprinted cuts
    let mut shapes_with_cand = cell_no_cand.shapes.clone();
    for cx in [0i64, 150] {
        for cy in [1200i64, 1350] {
            shapes_with_cand.push(shape("via1", rect(500 + cx, cy, 600 + cx, cy + 100), "a"));
        }
    }
    let cell_with_cand = Cell {
        shapes: shapes_with_cand,
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let built_with_cand = networks(&cell_with_cand, &rules, MESH_SIZE, MESH_ASPECT, None)
        .expect("stacked shapes with candidate");
    assert_eq!(built_with_cand[0].cuts.len(), 151);
}

/// Extreme sub-attometer dyadic cell size (`2^-200 nm`) overflows exact
/// coordinate headroom and refuses cleanly with `Raised::Overflow`.
#[test]
fn extreme_small_cell_size_raises_overflow_with_footprints() {
    let sq = rect(0, 0, 3, 3);
    let test_cell = Cell {
        shapes: vec![
            shape("m1", sq, "a"),
            shape("m2", sq, "a"),
            shape("via1", rect(0, 0, 1, 3), "a"),
            shape("via1", rect(2, 0, 3, 3), "a"),
        ],
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let rules = base_rules(1, 1, 1);
    let tiny = MeshSize::Dyadic {
        num: std::num::NonZeroU64::new(1).expect("nonzero"),
        shift: 200,
    };
    let err =
        networks(&test_cell, &rules, tiny, 3.0, None).expect_err("must refuse 2^-200 cell size");
    assert!(
        matches!(err, Raised::Overflow(_)),
        "expected Overflow for 2^-200 cell size; got {err:?}"
    );
}

/// A pinned 1,024-unit MIM bus (`16 x 64` arrays of `12 x 13` = `159,744` cuts)
/// accepts all 1,024 footprints on both `capm` and the pinned `m5` bus, omits
/// interior via edges, and keeps the shared `m5` bus under 250,000 cells and
/// the full cell under 500,000 cells.
#[test]
fn pinned_1024_unit_mim_bus_accepts_all_footprints_within_cell_budget() {
    let cols = 16i64;
    let rows = 64i64;
    let pitch = 12_000i64;
    let total_w = cols * pitch;
    let total_h = rows * pitch;
    let mut shapes = Vec::with_capacity(1 + (cols * rows) as usize * (1 + 12 * 13));
    shapes.push(shape("m5", rect(0, 0, total_w, total_h), "a"));
    for col in 0..cols {
        for row in 0..rows {
            let ox = col * pitch + 2_000;
            let oy = row * pitch + 2_000;
            shapes.push(shape(
                "capm",
                rect(ox - 1_000, oy - 1_000, ox + 7_000, oy + 7_500),
                "a",
            ));
            for ix in 0..12i64 {
                for iy in 0..13i64 {
                    let x0 = ox + ix * 520;
                    let y0 = oy + iy * 520;
                    shapes.push(shape("capm_via", rect(x0, y0, x0 + 260, y0 + 260), "a"));
                }
            }
        }
    }
    assert_eq!(shapes.len(), 1 + 1024 + 1024 * 156);
    let test_cell = Cell {
        shapes,
        // Rectangular pin in the bus margin produces 3 distinct exits on `m5`.
        pins: vec![pin("a", "m5", rect(0, 200, 1_000, 800))],
        faces: Vec::new(),
    };
    let rules = Rules {
        wires: vec!["capm".into(), "m5".into()],
        node_layers: vec!["diff".into(), "tap".into(), "poly".into()],
        cuts: HashMap::from([(
            "capm_via".to_string(),
            CutRule {
                below: vec!["capm".into()],
                above: "m5".into(),
                space_nm: 260,
                array_space_nm: 260,
            },
        )]),
        min_width_nm: HashMap::from([("capm".to_string(), 10_000), ("m5".to_string(), 12_000)]),
    };
    let region_of = regions(&test_cell.shapes);
    let implants = Index::default();
    let builder = build_builder(
        &test_cell,
        &rules,
        &region_of,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    let planned = planned_cuts(&builder);
    assert_eq!(planned.len(), 1024);
    assert!(
        planned
            .iter()
            .all(|p| p.shapes.len() == 156 && p.footprinted_below && p.footprinted_above),
        "all 1,024 MIM arrays must footprint on both capm and the pinned m5 bus"
    );
    let m5_mesh = &builder.meshes["m5"][0].0.mesh;
    assert!(!has_cell_x_edge(m5_mesh, 2260.0));
    assert!(!has_cell_y_edge(m5_mesh, 2260.0));
    assert!(
        m5_mesh.cells.len() < 250_000,
        "shared m5 bus cells {} must be < 250,000",
        m5_mesh.cells.len()
    );
    let total_cells: usize = builder
        .meshes
        .values()
        .flat_map(|v| v.iter())
        .map(|(r, _)| r.mesh.cells.len())
        .sum();
    assert!(
        total_cells < 500_000,
        "total 1,024-unit MIM cells {total_cells} must be < 500,000"
    );
}

/// Piece-cut collection bounds BVH node visits as well as emitted pairs so
/// zero-hit queries over diagonal pairs of long horizontal and vertical bars
/// cannot spend quadratic work before meshing, and per-piece collection lets
/// an early piece's `MOST_LINES` refusal fire ahead of later pieces' overlap
/// collection.
#[test]
fn piece_cut_collection_bounds_zero_hit_bvh_visits_on_diagonal_cross_bars() {
    let mut bar_cuts = Vec::with_capacity(400);
    for i in 0..200i64 {
        let c = 10_000 + 20 * i;
        bar_cuts.push(rect(c - 5_000, c - 1, c + 5_000, c + 1));
        bar_cuts.push(rect(c - 1, c - 5_000, c + 1, c + 5_000));
    }
    let cut_bvh = RectBvh::build(
        bar_cuts
            .iter()
            .copied()
            .enumerate()
            .map(|(ji, r)| (r, ji))
            .collect(),
    );
    // Piece shapes in the empty lower-right corner `[14_100, 9_000, 14_900, 9_800]`
    // lie strictly inside every pair's bounding box while missing every bar cut.
    let piece_shapes: Vec<Rect> = (0..100i64)
        .map(|k| rect(14_100 + k * 5, 9_000 + k * 5, 14_104 + k * 5, 9_004 + k * 5))
        .collect();

    let mut node_stamped = vec![0usize; cut_bvh.node_count()];
    let mut visits_left = 5_000;
    let mut pairs_left = MOST_ENTRIES;
    let err = Builder::collect_single_piece_cuts_with_limits(
        "a",
        "m1",
        piece_shapes.len(),
        bar_cuts.len(),
        &cut_bvh,
        &piece_shapes,
        1,
        &mut node_stamped,
        &mut visits_left,
        &mut pairs_left,
        5_000,
        MOST_ENTRIES,
    )
    .expect_err("zero-hit diagonal cross-bar queries must refuse on visit cap");
    assert!(
        matches!(err, Raised::Memory(ref msg) if msg.contains("spatial visits")),
        "expected spatial-visit MemoryError, got {err:?}"
    );

    let mut node_stamped = vec![0usize; cut_bvh.node_count()];
    let mut visits_left = MOST_ENTRIES;
    let mut pairs_left = MOST_ENTRIES;
    let under = Builder::collect_single_piece_cuts_with_limits(
        "a",
        "m1",
        piece_shapes.len(),
        bar_cuts.len(),
        &cut_bvh,
        &piece_shapes,
        1,
        &mut node_stamped,
        &mut visits_left,
        &mut pairs_left,
        MOST_ENTRIES,
        MOST_ENTRIES,
    )
    .expect("generous visit cap finishes zero-hit queries");
    assert!(under.is_empty());

    // Piece-order diagnostic preservation: 4,096 separate vertical strips
    // crossed by 4,096 horizontal cuts (with no above-layer metal) reach
    // strip 0's `MOST_LINES` refusal immediately instead of exhausting the
    // layer-wide overlap visit cap before meshing strip 0.
    let mut crossing_shapes = Vec::with_capacity(8_192);
    for i in 0..4_096i64 {
        crossing_shapes.push(shape("m1", rect(i * 2, 0, i * 2 + 1, 10_000), "a"));
    }
    for j in 0..4_096i64 {
        crossing_shapes.push(shape("via1", rect(0, j * 2, 8_192, j * 2 + 1), "a"));
    }
    let crossing_cell = Cell {
        shapes: crossing_shapes,
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let crossing_rules = base_rules(1, 1, 1);
    let crossing_err = networks(
        &crossing_cell,
        &crossing_rules,
        MeshSize::inv_pow2(27),
        MESH_ASPECT,
        None,
    )
    .expect_err("strip 0 must refuse at mesh cell/node cap");
    assert!(
        matches!(
            crossing_err,
            Raised::Memory(ref msg) if msg.contains("cells") || msg.contains("quadtree nodes")
        ),
        "expected first piece mesh MemoryError ahead of layer-wide visit cap, got {crossing_err:?}"
    );
}

/// Dual-tree BVH cut clustering matches the exact pairwise Euclidean-distance
/// clustering relation, handles a dense `200 x 200` grid of 1 nm cuts inside a
/// single 2,000 nm bucket in bounded visits so fast mesh refusals (`MOST_LINES`)
/// still fire promptly, and defers planning-budget refusals until after meshing.
#[test]
fn dense_cut_grid_clusters_in_bounded_visits_and_preserves_fast_mesh_refusal() {
    let brute_clusters = |rects: &[Rect], gap: i64| -> Vec<usize> {
        let mut sets = Sets::default();
        for _ in rects {
            sets.add();
        }
        if gap >= 0 {
            let gap_f64 = gap as f64;
            for i in 0..rects.len() {
                for j in (i + 1)..rects.len() {
                    if rects[i].distance(&rects[j]).is_some_and(|d| d <= gap_f64) {
                        sets.union(i, j);
                    }
                }
            }
        }
        (0..rects.len()).map(|i| sets.find(i)).collect()
    };

    // 1. Exact Euclidean 3-4-5 diagonal boundary & randomized brute-force parity.
    let diag = [rect(0, 0, 10, 10), rect(13, 14, 23, 24)];
    let mut budget = MOST_ENTRIES;
    let mut s5 = cluster_rects_within_gap(&diag, 5, &mut budget)
        .expect("gap=5")
        .expect("within budget");
    assert_eq!(s5.find(0), s5.find(1), "distance 5 <= gap 5 merges");
    let mut s4 = cluster_rects_within_gap(&diag, 4, &mut budget)
        .expect("gap=4")
        .expect("within budget");
    assert_ne!(s4.find(0), s4.find(1), "distance 5 > gap 4 stays separate");
    let mut s_neg = cluster_rects_within_gap(&diag, -1, &mut budget)
        .expect("gap=-1")
        .expect("within budget");
    assert_ne!(s_neg.find(0), s_neg.find(1));

    let mut seed: u64 = 0xC105_7E21_9988_7766;
    let mut next_u64 = || -> u64 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for case in 0..20usize {
        let n = 10 + (next_u64() % 45) as usize;
        let gap = [0i64, 5, 10, 50, 200][case % 5];
        let rects: Vec<Rect> = (0..n)
            .map(|_| {
                let x0 = (next_u64() % 400) as i64;
                let y0 = (next_u64() % 400) as i64;
                let w = 1 + (next_u64() % 40) as i64;
                let h = 1 + (next_u64() % 40) as i64;
                rect(x0, y0, x0 + w, y0 + h)
            })
            .collect();
        let expected = brute_clusters(&rects, gap);
        let mut b = MOST_ENTRIES;
        let mut got_sets = cluster_rects_within_gap(&rects, gap, &mut b)
            .expect("random cluster")
            .expect("within budget");
        let got: Vec<usize> = (0..n).map(|i| got_sets.find(i)).collect();
        assert_eq!(got, expected, "randomized clustering mismatch case {case}");
    }

    // 2. Dense 200 x 200 grid of 1 nm cuts on 10 nm pitch inside [0, 2000)^2.
    let mut grid_cuts = Vec::with_capacity(40_000);
    for ix in 0..200i64 {
        for iy in 0..200i64 {
            let x0 = ix * 10;
            let y0 = iy * 10;
            grid_cuts.push(rect(x0, y0, x0 + 1, y0 + 1));
        }
    }
    for (gap, expected_clusters) in [(10i64, 1usize), (2000, 1), (5, 40_000)] {
        let mut b = MOST_ENTRIES;
        let mut sets = cluster_rects_within_gap(&grid_cuts, gap, &mut b)
            .expect("dense grid")
            .expect("dense grid fits easily within visit budget");
        let mut roots: Vec<usize> = (0..grid_cuts.len()).map(|i| sets.find(i)).collect();
        roots.sort_unstable();
        roots.dedup();
        assert_eq!(
            roots.len(),
            expected_clusters,
            "unexpected cluster count for gap={gap}"
        );
    }

    // End-to-end with min_width = 1 and size = 2^-27: refuses promptly before meshing.
    let mut dense_shapes = Vec::with_capacity(2 + grid_cuts.len());
    dense_shapes.push(shape("m1", rect(0, 0, 2000, 2000), "a"));
    dense_shapes.push(shape("m2", rect(0, 0, 2000, 2000), "a"));
    for &c in &grid_cuts {
        dense_shapes.push(shape("via1", c, "a"));
    }
    let dense_cell = Cell {
        shapes: dense_shapes,
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let dense_rules = base_rules(1, 1, 10);
    let err = networks(
        &dense_cell,
        &dense_rules,
        MeshSize::inv_pow2(27),
        MESH_ASPECT,
        None,
    )
    .expect_err("size = 2^-27 must refuse at mesh cell/node cap");
    assert!(
        matches!(
            err,
            Raised::Memory(ref msg) if msg.contains("cells") || msg.contains("quadtree nodes")
        ),
        "expected mesh MemoryError, got {err:?}"
    );

    // 3. Deferred pre-mesh planning budget: fast mesh refusal fires before a
    //    planning-budget refusal, while a layout that meshes cleanly reports
    //    the deferred planning refusal when attaching cuts.
    let small_cell = Cell {
        shapes: vec![
            shape("m1", rect(0, 0, 1000, 1000), "a"),
            shape("m2", rect(0, 0, 1000, 1000), "a"),
            shape("via1", rect(100, 100, 200, 200), "a"),
            shape("via1", rect(300, 100, 400, 200), "a"),
        ],
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let small_rules = base_rules(1, 1, 200);
    let region_of = regions(&small_cell.shapes);
    let implants = Index::default();
    let members: Vec<usize> = (0..small_cell.shapes.len()).collect();
    let mut cells_left = MOST_CELLS;
    let mut diag = DiagonalBudget::default();
    let mesh_first_err = Builder::new_with_plan_visits(
        "a",
        &small_cell,
        members.clone(),
        &region_of,
        Vec::new(),
        &small_rules,
        &implants,
        MeshSize::inv_pow2(27),
        MESH_ASPECT,
        Vec::new(),
        LayerSections::CurrentDensity(1.0),
        None,
        &mut cells_left,
        &mut diag,
        1,
    )
    .err()
    .expect("mesh cell/node cap must fire before deferred cut-planning refusal");
    assert!(
        matches!(
            mesh_first_err,
            Raised::Memory(ref msg) if msg.contains("cells") || msg.contains("quadtree nodes")
        ),
        "expected mesh MemoryError ahead of cut planning, got {mesh_first_err:?}"
    );

    let mesh_rules = base_rules(1000, 1000, 200);
    let mut cells_left = MOST_CELLS;
    let mut diag = DiagonalBudget::default();
    let builder = Builder::new_with_plan_visits(
        "a",
        &small_cell,
        members,
        &region_of,
        Vec::new(),
        &mesh_rules,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
        Vec::new(),
        LayerSections::CurrentDensity(1.0),
        None,
        &mut cells_left,
        &mut diag,
        1,
    )
    .expect("meshing succeeds when planning budget is deferred");
    assert!(builder.planned_cuts.is_none());
    let mut cell_budgets = CellBudgets::new(NetworkBudgets::collecting());
    let mut net_budget = cell_budgets.start_net("a");
    let deferred_err = builder
        .build_with_budget(&mut net_budget)
        .expect_err("build_with_budget must report deferred cut-planning refusal");
    assert!(
        matches!(deferred_err, Raised::Memory(ref msg) if msg.contains("cut planning")),
        "expected deferred cut-planning MemoryError, got {deferred_err:?}"
    );
}

/// Dual-tree BVH cut clustering uses symmetric, bucket-phase-independent
/// Euclidean `Rect::distance <= gap as f64` semantics across all gaps,
/// including extreme synthetic gaps `>= 2^53 nm` where legacy 2,000 nm bucket
/// boundaries depended on translation phase and shape order.
#[test]
fn large_gap_clustering_is_symmetric_and_bucket_phase_independent() {
    let gap: i64 = 1i64 << 55;
    // Right edge 31 and left edge `gap + 32` (`gap + 32` sits on a 2,000 nm
    // bucket boundary, while `31 + gap = gap + 31` stops in the preceding
    // bucket). Their separation `gap + 1` rounds to `gap as f64`.
    let a = rect(0, 0, 31, 10);
    let b = rect(gap + 32, 0, gap + 42, 10);
    assert_eq!(a.distance(&b), Some(gap as f64));

    let mut budget_ab = MOST_ENTRIES;
    let mut sets_ab = cluster_rects_within_gap(&[a, b], gap, &mut budget_ab)
        .expect("ab")
        .expect("budget");
    let mut budget_ba = MOST_ENTRIES;
    let mut sets_ba = cluster_rects_within_gap(&[b, a], gap, &mut budget_ba)
        .expect("ba")
        .expect("budget");
    assert_eq!(sets_ab.find(0), sets_ab.find(1));
    assert_eq!(sets_ba.find(0), sets_ba.find(1));

    // Separation `gap + 10` exceeds `gap as f64` (ulp(2^55) = 8) and stays
    // separate in both orders.
    let far = rect(gap + 41, 0, gap + 51, 10);
    assert!(a.distance(&far).is_some_and(|d| d > gap as f64));
    let mut budget_far_ab = MOST_ENTRIES;
    let mut sets_far_ab = cluster_rects_within_gap(&[a, far], gap, &mut budget_far_ab)
        .expect("far ab")
        .expect("budget");
    let mut budget_far_ba = MOST_ENTRIES;
    let mut sets_far_ba = cluster_rects_within_gap(&[far, a], gap, &mut budget_far_ba)
        .expect("far ba")
        .expect("budget");
    assert_ne!(sets_far_ab.find(0), sets_far_ab.find(1));
    assert_ne!(sets_far_ba.find(0), sets_far_ba.find(1));
}

/// Clustering `n` cuts requires at least `n - 1` sibling joins and
/// `symmetric_bvh_build_steps(n)` BVH build work, so budgets below either
/// threshold refuse without building the BVH after `checked_grown` validation
/// (preserving overflow errors ahead of both budget checks).
#[test]
fn cluster_rects_within_gap_rejects_below_bvh_preflight_after_validation() {
    use std::cell::Cell as StdCell;

    let cuts: Vec<Rect> = (0..8i64)
        .map(|i| rect(i * 1_000, 0, i * 1_000 + 200, 200))
        .collect();
    let build_cost = crate::exact::symmetric_bvh_build_steps(cuts.len());
    for budget_start in [0usize, 1, 6] {
        let mut budget = budget_start;
        let mut build_work = build_cost;
        let bvh_built = StdCell::new(false);
        let out = cluster_rects_within_gap_with_builder(
            &cuts,
            200,
            &mut budget,
            &mut build_work,
            |items| {
                bvh_built.set(true);
                RectBvh::build(items)
            },
        )
        .expect("valid rects");
        assert_eq!(out.err(), Some(ClusterBudgetExceeded::Visits));
        assert!(
            !bvh_built.get(),
            "budget {budget_start} < 7 must skip BVH construction"
        );
        assert_eq!(budget, 0);
    }

    for work_start in [0usize, 1, build_cost - 1] {
        let mut budget = 64usize;
        let mut build_work = work_start;
        let bvh_built = StdCell::new(false);
        let out = cluster_rects_within_gap_with_builder(
            &cuts,
            200,
            &mut budget,
            &mut build_work,
            |items| {
                bvh_built.set(true);
                RectBvh::build(items)
            },
        )
        .expect("valid rects");
        assert_eq!(out.err(), Some(ClusterBudgetExceeded::BuildWork));
        assert!(
            !bvh_built.get(),
            "build_work {work_start} < {build_cost} must skip BVH construction"
        );
        assert_eq!(build_work, 0);
    }

    // With sufficient visits (`>= 7`) and build work (`>= build_cost`), the
    // BVH builds and separated cuts complete cleanly.
    let mut exact_budget = 64usize;
    let mut exact_work = build_cost;
    let bvh_built = StdCell::new(false);
    let sets = cluster_rects_within_gap_with_builder(
        &cuts,
        200,
        &mut exact_budget,
        &mut exact_work,
        |items| {
            bvh_built.set(true);
            RectBvh::build(items)
        },
    )
    .expect("valid rects")
    .expect("sufficient budget");
    assert!(bvh_built.get());
    assert!(64 - exact_budget >= cuts.len() - 1);
    assert_eq!(exact_work, 0);
    let _ = sets;

    // `checked_grown` overflow still takes precedence over tiny budgets
    // without building a BVH.
    let overflow_cuts = [rect(i64::MAX - 10, 0, i64::MAX - 1, 10), rect(0, 0, 10, 10)];
    let mut tiny = 0usize;
    let mut tiny_work = 0usize;
    let bvh_built = StdCell::new(false);
    let err = cluster_rects_within_gap_with_builder(
        &overflow_cuts,
        100,
        &mut tiny,
        &mut tiny_work,
        |items| {
            bvh_built.set(true);
            RectBvh::build(items)
        },
    );
    assert!(matches!(err, Err(Raised::Overflow(_))));
    assert!(!bvh_built.get());
}

/// Level-by-level `RectBvh` queries and `Builder::new_with_plan_visits`
/// consume identical visit counts and agree on pass/refuse across all eight
/// dihedral transforms (`D_4`) of two separated upper plates over one lower
/// plate with a cut on one upper plate.
#[test]
fn cut_planning_visit_budget_is_reflection_invariant_across_upper_plates() {
    let xform_rect = |r: Rect, op: u8| -> Rect {
        let pts = [(r.x0, r.y0), (r.x1, r.y1)];
        let map = |(x, y): (i64, i64)| -> (i64, i64) {
            let (x, y) = if (op & 4) != 0 { (y, x) } else { (x, y) };
            let x = if (op & 1) != 0 { -x } else { x };
            let y = if (op & 2) != 0 { -y } else { y };
            (x, y)
        };
        let (ax, ay) = map(pts[0]);
        let (bx, by) = map(pts[1]);
        rect(ax.min(bx), ay.min(by), ax.max(bx), ay.max(by))
    };

    let plates = [rect(0, 0, 1000, 1000), rect(2000, 0, 3000, 1000)];
    let query = rect(100, 100, 300, 300);
    let mut direct_spent = Vec::new();
    for op in 0..8u8 {
        let t_plates: Vec<(Rect, usize)> = plates
            .iter()
            .enumerate()
            .map(|(i, &r)| (xform_rect(r, op), i))
            .collect();
        let t_query = xform_rect(query, op);
        let bvh = RectBvh::build(t_plates);
        let mut visits = 100usize;
        let hit = bvh
            .any_overlapping_budgeted(&t_query, &mut visits, |_| false, |_, _, _| true)
            .expect("sufficient budget");
        assert!(hit, "op {op} must find overlap");
        direct_spent.push(100 - visits);
    }
    assert!(
        direct_spent.iter().all(|&v| v == direct_spent[0]),
        "RectBvh::any_overlapping_budgeted visits varied across D_4: {direct_spent:?}"
    );

    let base_shapes = [
        ("m1", rect(0, 0, 3000, 1000)),
        ("m2", rect(0, 0, 1000, 1000)),
        ("m2", rect(2000, 0, 3000, 1000)),
        ("via1", rect(100, 100, 300, 300)),
        ("via1", rect(400, 100, 600, 300)),
    ];
    let rules = base_rules(1000, 1000, 200);
    let implants = Index::default();

    let mut saw_refused = false;
    let mut saw_planned = false;
    for cap in 0..=25usize {
        let mut outcomes = Vec::new();
        for op in 0..8u8 {
            let shapes: Vec<Shape> = base_shapes
                .iter()
                .map(|&(layer, r)| shape(layer, xform_rect(r, op), "a"))
                .collect();
            let c = Cell {
                shapes,
                pins: Vec::new(),
                faces: Vec::new(),
            };
            let region_of = regions(&c.shapes);
            let members: Vec<usize> = (0..c.shapes.len()).collect();
            let mut cells_left = MOST_CELLS;
            let mut diag = DiagonalBudget::default();
            let builder = Builder::new_with_plan_visits(
                "a",
                &c,
                members,
                &region_of,
                Vec::new(),
                &rules,
                &implants,
                MESH_SIZE,
                MESH_ASPECT,
                Vec::new(),
                LayerSections::CurrentDensity(1.0),
                None,
                &mut cells_left,
                &mut diag,
                cap,
            )
            .expect("meshing succeeds");
            outcomes.push(builder.planned_cuts.is_some());
        }
        if outcomes[0] {
            saw_planned = true;
        } else {
            saw_refused = true;
        }
        assert!(
            outcomes.iter().all(|&ok| ok == outcomes[0]),
            "plan_visits={cap} differed across D_4 orientations: {outcomes:?}"
        );
    }
    assert!(saw_refused && saw_planned);
}

/// Synchronous wavefront dual-tree clustering, stamped piece-cut overlap
/// collection (`Visits` vs. `Pairs`), and closed-box `ExactPointBvh` pin
/// exclusion must spend identical budgets and return identical error kinds
/// across all 8 `D_4` symmetries.
#[test]
fn clustering_stamped_overlap_and_exact_point_bvh_budgets_are_d4_invariant() {
    let xform_pt = |mut x: i128, mut y: i128, op: u8| -> (i128, i128) {
        if op & 4 != 0 {
            x = -x;
        }
        for _ in 0..(op & 3) {
            let (nx, ny) = (-y, x);
            x = nx;
            y = ny;
        }
        (x, y)
    };
    let xform_rect = |r: Rect, op: u8| -> Rect {
        let (ax, ay) = xform_pt(i128::from(r.x0), i128::from(r.y0), op);
        let (bx, by) = xform_pt(i128::from(r.x1), i128::from(r.y1), op);
        rect(
            ax.min(bx) as i64,
            ay.min(by) as i64,
            ax.max(bx) as i64,
            ay.max(by) as i64,
        )
    };

    // 1. Four disjoint cuts `[(8,2,9,3), (6,2,7,3), (10,0,11,1), (10,4,11,5)]`
    //    with `gap = 3` (equal X/Y spread triggering a 3-child root split).
    let cuts = [
        rect(8, 2, 9, 3),
        rect(6, 2, 7, 3),
        rect(10, 0, 11, 1),
        rect(10, 4, 11, 5),
    ];
    let mut saw_none = false;
    let mut saw_some = false;
    for cap in 0..=24usize {
        let mut results = Vec::new();
        for op in 0..8u8 {
            let t_cuts: Vec<Rect> = cuts.iter().map(|&r| xform_rect(r, op)).collect();
            let mut left = cap;
            let got = cluster_rects_within_gap(&t_cuts, 3, &mut left).expect("valid cuts");
            let single_comp = got.map(|mut s| {
                let r0 = s.find(0);
                (1..4).all(|k| s.find(k) == r0)
            });
            if single_comp.is_some() {
                assert_eq!(single_comp, Some(true), "all 4 cuts form one cluster");
            }
            results.push((single_comp.is_some(), left));
        }
        if results[0].0 {
            saw_some = true;
        } else {
            saw_none = true;
        }
        assert!(
            results.iter().all(|&r| r == results[0]),
            "dual-tree clustering at cap={cap} drifted across D_4: {results:?}"
        );
    }
    assert!(saw_none && saw_some);

    // 2. Stamped piece-cut overlap collection with singleton `[0,0,1,1]` and
    //    duplicate `[2,0,3,1]` queried by `[0,0,3,1]` must preserve `Visits`
    //    vs. `Pairs` precedence and remaining budgets across `D_4`.
    let dup_cuts = [rect(0, 0, 1, 1), rect(2, 0, 3, 1), rect(2, 0, 3, 1)];
    let q_rect = rect(0, 0, 3, 1);
    let mut saw_visits = false;
    let mut saw_pairs = false;
    let mut saw_ok = false;
    for v_cap in 0..=8usize {
        for p_cap in 0..=4usize {
            let mut outcomes = Vec::new();
            for op in 0..8u8 {
                let items: Vec<(Rect, usize)> = dup_cuts
                    .iter()
                    .enumerate()
                    .map(|(i, &r)| (xform_rect(r, op), i))
                    .collect();
                let bvh = RectBvh::build(items);
                let mut stamped = vec![0usize; bvh.node_count()];
                let mut v_left = v_cap;
                let mut p_left = p_cap;
                let mut out = Vec::new();
                let res = bvh.collect_overlapping_items_stamped_budgeted(
                    &xform_rect(q_rect, op),
                    1,
                    &mut stamped,
                    &mut v_left,
                    &mut p_left,
                    &mut out,
                );
                outcomes.push((res, v_left, p_left, out.len()));
            }
            match outcomes[0].0 {
                Err(OverlapBudgetExceeded::Visits) => saw_visits = true,
                Err(OverlapBudgetExceeded::Pairs) => saw_pairs = true,
                Ok(()) => saw_ok = true,
            }
            assert!(
                outcomes.iter().all(|&o| o == outcomes[0]),
                "stamped overlap at v={v_cap}, p={p_cap} drifted across D_4: {outcomes:?}"
            );
        }
    }
    assert!(saw_visits && saw_pairs && saw_ok);

    // 3. `ExactPointBvh` pin exclusion on doubled pins `[(2,2), (6,2)]`
    //    queried by `[0,0,2,2]` must spend identical visits across `D_4`.
    let pins = [(2i128, 2i128), (6i128, 2i128)];
    let pin_q = rect(0, 0, 2, 2);
    let mut pin_saw_err = false;
    let mut pin_saw_hit = false;
    for cap in 0..=6usize {
        let mut outcomes = Vec::new();
        for op in 0..8u8 {
            let t_pins: Vec<(i128, i128)> = pins.iter().map(|&(x, y)| xform_pt(x, y, op)).collect();
            let bvh = ExactPointBvh::build(&t_pins);
            let mut left = cap;
            let res = bvh.any_in_closed_rect_budgeted(&xform_rect(pin_q, op), &mut left);
            outcomes.push((res, left));
        }
        match outcomes[0].0 {
            Err(()) => pin_saw_err = true,
            Ok(true) => pin_saw_hit = true,
            Ok(false) => panic!("query [0,0,2,2] contains pin (2,2)"),
        }
        assert!(
            outcomes.iter().all(|&o| o == outcomes[0]),
            "ExactPointBvh query at cap={cap} drifted across D_4: {outcomes:?}"
        );
    }
    assert!(pin_saw_err && pin_saw_hit);
}

/// Clustering must preserve `Rect::distance`'s exact squared-integer rounding
/// at the cutoff and pre-charge each wavefront size before materializing large
/// child-pair frontiers on dense cut grids.
#[test]
fn clustering_preserves_distance_cutoff_and_precharges_dense_grid_frontiers() {
    // 1. Cutoff parity with `Rect::distance`: `dx = 268435459, dy = 4` gives
    //    `sqrt(dx^2 + 16) = 268435459.00000006 > 268435459.0` (must NOT join),
    //    invariant across all 8 `D_4` symmetries.
    let gap = 268_435_459i64;
    let base = [rect(0, 0, 1, 1), rect(gap + 1, 5, gap + 2, 6)];
    let xform = |r: Rect, op: u8| -> Rect {
        let map = |mut x: i64, mut y: i64| {
            if op & 4 != 0 {
                x = -x;
            }
            for _ in 0..(op & 3) {
                let (nx, ny) = (-y, x);
                x = nx;
                y = ny;
            }
            (x, y)
        };
        let (ax, ay) = map(r.x0, r.y0);
        let (bx, by) = map(r.x1, r.y1);
        rect(ax.min(bx), ay.min(by), ax.max(bx), ay.max(by))
    };
    for op in 0..8u8 {
        let pair = [xform(base[0], op), xform(base[1], op)];
        let mut budget = 100usize;
        let mut sets = cluster_rects_within_gap(&pair, gap, &mut budget)
            .expect("valid cutoff pair")
            .expect("sufficient budget");
        assert_ne!(
            sets.find(0),
            sets.find(1),
            "D_4 op={op} must keep cuts separate past Rect::distance cutoff"
        );
    }

    // 2. Dense `97 × 97` grid of 1 nm cuts on 2 nm pitch with `gap = 300`:
    //    refuses cleanly before allocating the ~33.6M-pair frontier.
    let mut grid = Vec::with_capacity(97 * 97);
    for ix in 0..97i64 {
        for iy in 0..97i64 {
            grid.push(rect(2 * ix, 2 * iy, 2 * ix + 1, 2 * iy + 1));
        }
    }
    let mut budget = 2_000_000usize;
    let res = cluster_rects_within_gap(&grid, 300, &mut budget).expect("valid dense grid");
    assert!(
        res.is_none(),
        "dense grid frontier exceeding budget must refuse cleanly before materializing"
    );
    assert_eq!(budget, 0);
}

/// Compact-cut evaluation charges both exact rectilinear union sweeps
/// (`single_piece_containment_budgeted` when no single shape covers `bound`,
/// and `distance_cover` before copying candidate cuts) using the
/// orientation-independent `union_area_sweep_steps` bound.
#[test]
fn compact_cut_evaluation_charges_distance_cover_and_containment_union_sweeps() {
    // 1. Multi-rectangle containment sweep refuses before `exact_union_area_u128`
    //    when either remaining visits reach zero or sweep work is insufficient.
    let left_plate = rect(0, 0, 50, 100);
    let right_plate = rect(50, 0, 100, 100);
    let bound = rect(10, 10, 90, 90);
    let shape_bvh = RectBvh::build_tagged(vec![(left_plate, 0, 0), (right_plate, 1, 0)]);
    let shape_to_piece = [0usize, 0usize];
    let sweep_cost = union_area_sweep_steps(2);

    let mut v_tight = 100usize;
    let mut s_tight = sweep_cost - 1;
    assert_eq!(
        single_piece_containment_budgeted(
            bound,
            &shape_bvh,
            &shape_to_piece,
            &mut v_tight,
            &mut s_tight,
        ),
        Err(())
    );
    assert_eq!(s_tight, 0);

    // Exact query visits leaving `visit_budget == 0` must also refuse the sweep.
    let mut v_probe = 100usize;
    let mut s_probe = sweep_cost * 4;
    assert_eq!(
        single_piece_containment_budgeted(
            bound,
            &shape_bvh,
            &shape_to_piece,
            &mut v_probe,
            &mut s_probe,
        ),
        Ok(Some(0))
    );
    let query_visits = 100 - v_probe;
    assert_eq!(s_probe, sweep_cost * 3);
    let mut v_exact = query_visits;
    let mut s_plenty = sweep_cost * 4;
    assert_eq!(
        single_piece_containment_budgeted(
            bound,
            &shape_bvh,
            &shape_to_piece,
            &mut v_exact,
            &mut s_plenty,
        ),
        Err(())
    );
    assert_eq!(v_exact, 0);
    assert_eq!(s_plenty, 0);

    // 2. 64 x 64 array of 2 nm cuts on 3 nm pitch (1 nm gap) on one solid plate
    //    with no pins reaches `distance_cover` after just two query visits;
    //    with `eval_visit_budget = 2` (0 visits left) or `100` (sweep budget
    //    < `union_area_sweep_steps(4096)`), candidate evaluation breaks before
    //    copying the 4,096 cuts or running `distance_cover`.
    let mut shapes = Vec::with_capacity(2 + 64 * 64);
    shapes.push(shape("m1", rect(0, 0, 250, 250), "a"));
    shapes.push(shape("m2", rect(0, 0, 250, 250), "a"));
    for ix in 0..64i64 {
        for iy in 0..64i64 {
            let x0 = 10 + ix * 3;
            let y0 = 10 + iy * 3;
            shapes.push(shape("via1", rect(x0, y0, x0 + 2, y0 + 2), "a"));
        }
    }
    let test_cell = Cell {
        shapes,
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let rules = base_rules(100, 100, 1);
    let region_of = regions(&test_cell.shapes);
    let implants = Index::default();
    let builder = build_builder(
        &test_cell,
        &rules,
        &region_of,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    assert_eq!(planned_cuts(&builder).len(), 1);
    assert_eq!(planned_cuts(&builder)[0].shapes.len(), 4096);

    let piece_shapes = vec![(rect(0, 0, 250, 250), 0usize, 0usize)];
    let layer_shape_bvh = RectBvh::build_tagged(piece_shapes);
    let layer_pin_bvh = ExactPointBvh::build(&[]);
    let joining: Vec<usize> = (2..test_cell.shapes.len()).collect();
    let cover_cost = union_area_sweep_steps(4096);
    for eval_budget in [
        2usize,
        100usize,
        (cover_cost - 1) / BVH_BUILD_WORK_PER_VISIT,
    ] {
        let eval = builder.evaluate_layer_footprint_candidates(
            1,
            &[0],
            &joining,
            &layer_pin_bvh,
            &layer_shape_bvh,
            &[0],
            eval_budget,
        );
        assert!(
            !eval.candidate_accepted[0],
            "eval_budget={eval_budget} must reject 4,096-cut sweep before running distance_cover"
        );
    }
    let plenty_budget = cover_cost.div_ceil(BVH_BUILD_WORK_PER_VISIT) + 16;
    let eval_ok = builder.evaluate_layer_footprint_candidates(
        1,
        &[0],
        &joining,
        &layer_pin_bvh,
        &layer_shape_bvh,
        &[0],
        plenty_budget,
    );
    assert!(
        eval_ok.candidate_accepted[0],
        "sufficient sweep budget must accept the 64x64 compact cut array"
    );

    // 3. Containment caps `state.clipped` incrementally when `sweep_work_budget`
    //    is zero while preserving the single-containing-rectangle fast path.
    let mut dup_items: Vec<(Rect, usize, usize)> = (0..64usize)
        .map(|i| (left_plate, i, 0))
        .chain(std::iter::once((right_plate, 64, 0)))
        .collect();
    let dup_to_piece = vec![0usize; dup_items.len()];
    let dup_bvh = RectBvh::build_tagged(dup_items.clone());
    let mut v_dup = 1_000usize;
    let mut s_zero = 0usize;
    assert_eq!(
        single_piece_containment_budgeted(bound, &dup_bvh, &dup_to_piece, &mut v_dup, &mut s_zero),
        Err(()),
        "zero sweep budget with N+1 partial rectangles must refuse"
    );
    // Adding one rectangle that covers `bound` succeeds even with zero sweep budget.
    dup_items.push((rect(0, 0, 100, 100), 65, 0));
    let whole_to_piece = vec![0usize; dup_items.len()];
    let whole_bvh = RectBvh::build_tagged(dup_items);
    let mut v_whole = 1_000usize;
    let mut s_whole = 0usize;
    assert_eq!(
        single_piece_containment_budgeted(
            bound,
            &whole_bvh,
            &whole_to_piece,
            &mut v_whole,
            &mut s_whole,
        ),
        Ok(Some(0)),
        "single-containing-rectangle fast path must still accept with zero sweep budget"
    );

    // 3b. When a multi-item leaf consumes the entire `visit_budget` before the
    //     callback runs, the callback must not buffer clips using the stale
    //     pre-traversal allowance, yet must still recognize a containing rect.
    let dup_leaf_n = 256usize;
    let mut exhausted_items: Vec<(Rect, usize, usize)> = (0..dup_leaf_n)
        .map(|i| (rect(0, 0, 50, 100), i, 0))
        .collect();
    let exhausted_stp = vec![0usize; dup_leaf_n];
    let exhausted_bvh = RectBvh::build_tagged(exhausted_items.clone());
    let mut v_exact = dup_leaf_n;
    let mut s_large = dup_leaf_n * BVH_BUILD_WORK_PER_VISIT;
    let (res_zero_rem, peak_zero_rem) = crate::tests::peak_of(|| {
        single_piece_containment_budgeted(
            bound,
            &exhausted_bvh,
            &exhausted_stp,
            &mut v_exact,
            &mut s_large,
        )
    });
    assert_eq!(res_zero_rem, Err(()));
    assert_eq!(v_exact, 0);
    assert_eq!(s_large, 0);
    assert!(
        peak_zero_rem < 4 << 10,
        "callback buffered clips after visit_budget hit zero ({peak_zero_rem} bytes)"
    );
    exhausted_items.push((rect(0, 0, 100, 100), dup_leaf_n, 0));
    let mut v_with_whole = dup_leaf_n + 4;
    let mut s_with_whole = (dup_leaf_n + 4) * BVH_BUILD_WORK_PER_VISIT;
    let whole_dup_bvh = RectBvh::build_tagged(exhausted_items);
    let whole_dup_stp = vec![0usize; dup_leaf_n + 1];
    assert_eq!(
        single_piece_containment_budgeted(
            bound,
            &whole_dup_bvh,
            &whole_dup_stp,
            &mut v_with_whole,
            &mut s_with_whole,
        ),
        Ok(Some(0)),
        "single containing rectangle must still succeed alongside duplicate partial leaf"
    );

    // 4. Dual-tree clustering charges ancestor walk, sort, and child-check work
    //    in `apply_wave_unions` against `visit_budget`.
    let chain: Vec<Rect> = (0..32i64).map(|i| rect(i * 10, 0, i * 10 + 5, 5)).collect();
    let mut full_v = MOST_ENTRIES;
    let mut full_w = MOST_ENTRIES;
    let ok = cluster_rects_within_gap_with_work_budget(&chain, 6, &mut full_v, &mut full_w)
        .expect("valid chain")
        .expect("full budget succeeds");
    let _ = ok;
    let total_spent = MOST_ENTRIES - full_v;
    assert!(
        total_spent > chain.len() - 1,
        "clustering must charge wave ancestor propagation beyond n - 1"
    );
    let mut tight_v = total_spent - 1;
    let mut tight_w = MOST_ENTRIES;
    assert_eq!(
        cluster_rects_within_gap_with_work_budget(&chain, 6, &mut tight_v, &mut tight_w)
            .expect("valid chain")
            .err(),
        Some(ClusterBudgetExceeded::Visits),
        "one step below exact visit+ancestor cost must refuse cleanly"
    );
}
