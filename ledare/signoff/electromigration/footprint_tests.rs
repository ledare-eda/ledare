// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use geometry::Rect;

use super::*;
use crate::{
    Builder, Cell, CellBudgets, CutRule, DiagonalBudget, Index, LayerSections, MESH_ASPECT,
    MESH_SIZE, MOST_CELLS, MOST_ENTRIES, NetworkBudgets, Pin, Raised, Rules, Shape, Stopped,
    each_network_with_budgets, meshed, networks, regions,
};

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
    size: f64,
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

/// Brute-force reference terminal partition computed directly from a full
/// materialized `Mesh` via `Mesh::at` and `Mesh::over`.
fn brute_force_mesh_partition(
    mesh: &mesh::Mesh,
    pins: &[(f64, f64)],
    attached_cuts: &[Vec<Rect>],
) -> TerminalPartition {
    let num_pins = pins.len();
    let num_terms = num_pins + attached_cuts.len();
    let mut uf = Sets::default();
    for _ in 0..num_terms {
        uf.add();
    }
    let mut present = vec![false; num_terms];
    let mut cell_owner: HashMap<usize, usize> = HashMap::new();
    for (pi, &(px, py)) in pins.iter().enumerate() {
        for cell_idx in mesh.at(px, py) {
            present[pi] = true;
            if let Some(&prev) = cell_owner.get(&cell_idx) {
                uf.union(prev, pi);
            } else {
                cell_owner.insert(cell_idx, pi);
            }
        }
    }
    for (ai, rects) in attached_cuts.iter().enumerate() {
        let term = num_pins + ai;
        for r in rects {
            for cell_idx in mesh.over(r) {
                present[term] = true;
                if let Some(&prev) = cell_owner.get(&cell_idx) {
                    uf.union(prev, term);
                } else {
                    cell_owner.insert(cell_idx, term);
                }
            }
        }
    }
    TerminalPartition {
        roots: (0..num_terms).map(|t| uf.find(t)).collect(),
        present,
    }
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
    // and interior via edges (1260, 1520, ...) are absent from xs/ys.
    let fp_mesh = &builder.meshes["m1"][0].0.mesh;
    let raw_cuts: Vec<Rect> = via_indices.iter().map(|&k| cell.shapes[k].rect).collect();
    let raw_mesh = meshed(
        &[rect(0, 0, 10_000, 10_000)],
        1000.0,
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
    assert!(!fp_mesh.xs.contains(&1260.0));
    assert!(!fp_mesh.xs.contains(&1520.0));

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

/// Pin-exit exclusion rejects a footprint when a pin exit lies on the closed
/// `f64` boundary of `B` (edge or corner) or when coordinates reach
/// `>= 2^52 nm`, and `exact_union_area_u128` handles extreme `i64` coordinates
/// without overflow.
#[test]
fn closed_f64_pin_boundary_and_near_f64_limit_reject_footprinting() {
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

    // Coordinates at `2^52 nm` (`FOOTPRINT_F64_LIMIT`): rejected on both layers.
    let base: i64 = 1i64 << 52;
    let limit_cell = Cell {
        shapes: vec![
            shape("m1", rect(base, 0, base + 4000, 4000), "a"),
            shape("m2", rect(base, 0, base + 4000, 4000), "a"),
            shape("via1", rect(base + 1000, 1000, base + 1260, 1260), "a"),
            shape("via1", rect(base + 1520, 1000, base + 1780, 1260), "a"),
            shape("via1", rect(base + 1000, 1520, base + 1260, 1780), "a"),
            shape("via1", rect(base + 1520, 1520, base + 1780, 1780), "a"),
        ],
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let region_of2 = regions(&limit_cell.shapes);
    let b2 = build_builder(
        &limit_cell,
        &rules,
        &region_of2,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    assert!(!planned_cuts(&b2)[0].footprinted_below);
    assert!(!planned_cuts(&b2)[0].footprinted_above);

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

/// Pin-partition merge regression for `(7,7)+(9,10)`: footprinting `A` merges
/// the two pin exits into one cell in `M_fp` while `M_raw` keeps them separate,
/// so terminal-partition verification rejects footprinting on `m1` and
/// preserves the exact `M_raw` terminal partition.
#[test]
fn pin_partition_7_7_and_9_10_rejects_footprinting_on_merge() {
    let cuts = [
        rect(0, 0, 1, 7),
        rect(3, 0, 4, 7),
        rect(0, 9, 1, 12),
        rect(3, 9, 4, 12),
    ];
    let bound = Rect::bounding(cuts).expect("bound");
    let piece = [rect(0, 0, 20, 20)];
    let pins_xy = [(7.0, 7.0), (9.0, 10.0)];

    // Verify M_fp alone WOULD merge (7,7) and (9,10) while M_raw keeps them apart.
    let m_raw = meshed(&piece, 7.0, 3.0, &cuts, MOST_CELLS).expect("raw mesh");
    let m_fp = meshed(&piece, 7.0, 3.0, &[bound], MOST_CELLS).expect("fp mesh");
    let pi_raw = brute_force_mesh_partition(&m_raw, &pins_xy, &[cuts.to_vec()]);
    let pi_fp = brute_force_mesh_partition(&m_fp, &pins_xy, &[vec![bound]]);
    assert_ne!(
        pi_raw.roots[0], pi_raw.roots[1],
        "M_raw must keep (7,7) and (9,10) separate"
    );
    assert_eq!(
        pi_fp.roots[0], pi_fp.roots[1],
        "M_fp merges (7,7) and (9,10)"
    );

    let mut shapes = vec![shape("m1", piece[0], "a"), shape("m2", piece[0], "a")];
    for c in cuts {
        shapes.push(shape("via1", c, "a"));
    }
    let cell = Cell {
        shapes,
        pins: vec![
            square_pin_at("a", "m1", 7, 7),
            square_pin_at("a", "m1", 9, 10),
        ],
        faces: Vec::new(),
    };
    let rules = base_rules(7, 7, 2);
    let region_of = regions(&cell.shapes);
    let implants = Index::default();
    let b = build_builder(&cell, &rules, &region_of, &implants, MESH_SIZE, MESH_ASPECT);
    assert!(
        !planned_cuts(&b)[0].footprinted_below,
        "terminal-partition verification must reject footprinting on m1 for (7,7)+(9,10)"
    );
    assert!(
        planned_cuts(&b)[0].footprinted_above,
        "m2 has no pins and still footprints"
    );
    let built = networks(&cell, &rules, MESH_SIZE, MESH_ASPECT, None).expect("networks");
    assert_ne!(
        built[0].pins[0][0].nodes, built[0].pins[1][0].nodes,
        "final network must keep (7,7) and (9,10) distinct"
    );
}

/// Pin-partition merge regression for `(8,7)+(8,13)`: footprinting `A` merges
/// the vertically aligned pin exits in `M_fp` while `M_raw` separates them, so
/// terminal-partition verification rejects footprinting on `m1`.
#[test]
fn pin_partition_8_7_and_8_13_rejects_footprinting_on_merge() {
    let cuts = [
        rect(0, 6, 1, 9),
        rect(3, 6, 4, 9),
        rect(0, 11, 1, 14),
        rect(3, 11, 4, 14),
    ];
    let bound = Rect::bounding(cuts).expect("bound");
    let piece = [rect(0, 0, 20, 20)];
    let pins_xy = [(8.0, 7.0), (8.0, 13.0)];

    let m_raw = meshed(&piece, 10.0, 3.0, &cuts, MOST_CELLS).expect("raw mesh");
    let m_fp = meshed(&piece, 10.0, 3.0, &[bound], MOST_CELLS).expect("fp mesh");
    let pi_raw = brute_force_mesh_partition(&m_raw, &pins_xy, &[cuts.to_vec()]);
    let pi_fp = brute_force_mesh_partition(&m_fp, &pins_xy, &[vec![bound]]);
    assert_ne!(
        pi_raw.roots[0], pi_raw.roots[1],
        "M_raw must keep (8,7) and (8,13) separate"
    );
    assert_eq!(
        pi_fp.roots[0], pi_fp.roots[1],
        "M_fp merges (8,7) and (8,13)"
    );

    let mut shapes = vec![shape("m1", piece[0], "a"), shape("m2", piece[0], "a")];
    for c in cuts {
        shapes.push(shape("via1", c, "a"));
    }
    let cell = Cell {
        shapes,
        pins: vec![
            square_pin_at("a", "m1", 8, 7),
            square_pin_at("a", "m1", 8, 13),
        ],
        faces: Vec::new(),
    };
    let rules = base_rules(10, 10, 2);
    let region_of = regions(&cell.shapes);
    let implants = Index::default();
    let b = build_builder(&cell, &rules, &region_of, &implants, MESH_SIZE, MESH_ASPECT);
    assert!(!planned_cuts(&b)[0].footprinted_below);
    assert!(planned_cuts(&b)[0].footprinted_above);
    let built = networks(&cell, &rules, MESH_SIZE, MESH_ASPECT, None).expect("networks");
    assert_ne!(built[0].pins[0][0].nodes, built[0].pins[1][0].nodes);
}

/// Aspect-subdivision MERGE `(1400,2820)+(1600,2820)` and SPLIT
/// `(1300,2820)+(1350,2820)+(1400,2820)` regressions on `4000x4000`:
/// terminal-partition verification enforces bidirectional equality
/// `Π_fp == Π_raw` (zero new merges AND zero splits).
#[test]
fn subdivision_merge_and_split_4000x4000_reject_footprinting() {
    let piece = [rect(0, 0, 4000, 4000)];
    let array_cuts = [
        rect(1000, 0, 1450, 450),
        rect(1550, 0, 2000, 450),
        rect(1000, 550, 1450, 1000),
        rect(1550, 550, 2000, 1000),
    ];
    let bound = Rect::bounding(array_cuts).expect("bound");
    // Singleton via creating the narrow `y`-band [2760, 2880] (`h = 120`, `aspect*h = 360`).
    let band_cut = rect(3500, 2760, 3600, 2880);
    let mut raw_cuts = array_cuts.to_vec();
    raw_cuts.push(band_cut);
    let fp_cuts = vec![bound, band_cut];

    let m_raw = meshed(&piece, 2000.0, 3.0, &raw_cuts, MOST_CELLS).expect("raw");
    let m_fp = meshed(&piece, 2000.0, 3.0, &fp_cuts, MOST_CELLS).expect("fp");

    // 1. Subdivision-merge: (1400, 2820) + (1600, 2820)
    let merge_pins = [(1400.0, 2820.0), (1600.0, 2820.0)];
    let pi_raw_m =
        brute_force_mesh_partition(&m_raw, &merge_pins, &[array_cuts.to_vec(), vec![band_cut]]);
    let pi_fp_m = brute_force_mesh_partition(&m_fp, &merge_pins, &[vec![bound], vec![band_cut]]);
    assert_ne!(
        pi_raw_m.roots[0], pi_raw_m.roots[1],
        "M_raw keeps 1400 and 1600 separate"
    );
    assert_eq!(
        pi_fp_m.roots[0], pi_fp_m.roots[1],
        "M_fp merges 1400 and 1600 via aspect split"
    );

    // 2. Subdivision-split: (1300, 2820) + (1350, 2820) + (1400, 2820)
    let split_pins = [(1300.0, 2820.0), (1350.0, 2820.0), (1400.0, 2820.0)];
    let pi_raw_s =
        brute_force_mesh_partition(&m_raw, &split_pins, &[array_cuts.to_vec(), vec![band_cut]]);
    let pi_fp_s = brute_force_mesh_partition(&m_fp, &split_pins, &[vec![bound], vec![band_cut]]);
    assert_eq!(
        pi_raw_s.roots[0], pi_raw_s.roots[1],
        "M_raw merges 1300 and 1350"
    );
    assert_eq!(
        pi_raw_s.roots[1], pi_raw_s.roots[2],
        "M_raw merges 1350 and 1400"
    );
    assert_ne!(
        pi_fp_s.roots[0], pi_fp_s.roots[1],
        "M_fp splits 1300 from 1350/1400"
    );

    let rules = base_rules(2000, 2000, 100);
    let implants = Index::default();

    let make_cell = |pin_coords: &[(i64, i64)]| {
        let mut shapes = vec![
            shape("m1", piece[0], "a"),
            shape("m2", piece[0], "a"),
            shape("via1", band_cut, "a"),
        ];
        for c in array_cuts {
            shapes.push(shape("via1", c, "a"));
        }
        let pins = pin_coords
            .iter()
            .map(|&(x, y)| square_pin_at("a", "m1", x, y))
            .collect();
        Cell {
            shapes,
            pins,
            faces: Vec::new(),
        }
    };

    // Merge case: rejected on m1, pins remain distinct in Network.
    let merge_cell = make_cell(&[(1400, 2820), (1600, 2820)]);
    let reg_m = regions(&merge_cell.shapes);
    let b_m = build_builder(
        &merge_cell,
        &rules,
        &reg_m,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    let compact_m = planned_cuts(&b_m)
        .iter()
        .find(|p| p.shapes.len() == 4)
        .expect("compact array");
    assert!(!compact_m.footprinted_below, "merge case must reject m1");
    assert!(compact_m.footprinted_above, "m2 has no pins");
    let net_m = networks(&merge_cell, &rules, MESH_SIZE, MESH_ASPECT, None).expect("merge net");
    assert_ne!(net_m[0].pins[0][0].nodes, net_m[0].pins[1][0].nodes);

    // Split case: rejected on m1, all 3 pins stay merged in Network as in M_raw.
    let split_cell = make_cell(&[(1300, 2820), (1350, 2820), (1400, 2820)]);
    let reg_s = regions(&split_cell.shapes);
    let b_s = build_builder(
        &split_cell,
        &rules,
        &reg_s,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
    );
    let compact_s = planned_cuts(&b_s)
        .iter()
        .find(|p| p.shapes.len() == 4)
        .expect("compact array");
    assert!(!compact_s.footprinted_below, "split case must reject m1");
    assert!(compact_s.footprinted_above, "m2 has no pins");
    let net_s = networks(&split_cell, &rules, MESH_SIZE, MESH_ASPECT, None).expect("split net");
    assert_eq!(net_s[0].pins[0][0].nodes, net_s[0].pins[1][0].nodes);
    assert_eq!(net_s[0].pins[1][0].nodes, net_s[0].pins[2][0].nodes);
}

/// Multi-array `y`-band projection: two disjoint 2x2 arrays in different `y`
/// bands share interior `x` edges (`1450`, `1550`). Footprinting either array
/// alone would leave those `x` lines intact, so ONLY the combined `M_fp`
/// check catches that footprinting both simultaneously merges `(1400, 2820)`
/// and `(1600, 2820)`.
#[test]
fn multi_array_y_band_projection_is_caught_by_combined_check() {
    let piece = [rect(0, 0, 4000, 4000)];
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
    let b1 = Rect::bounding(a1).expect("b1");
    let b2 = Rect::bounding(a2).expect("b2");
    let band_cut = rect(3500, 2760, 3600, 2880);
    let pins_xy = [(1400.0, 2820.0), (1600.0, 2820.0)];

    // Verify footprinting ONLY a1 (keeping a2 raw) keeps pins separate!
    let mut only_a1_fp = vec![b1, band_cut];
    only_a1_fp.extend_from_slice(&a2);
    let m_only_a1 = meshed(&piece, 2000.0, 3.0, &only_a1_fp, MOST_CELLS).expect("only a1");
    let pi_only_a1 = brute_force_mesh_partition(
        &m_only_a1,
        &pins_xy,
        &[vec![b1], a2.to_vec(), vec![band_cut]],
    );
    assert_ne!(
        pi_only_a1.roots[0], pi_only_a1.roots[1],
        "footprinting a1 alone preserves separation"
    );

    // Verify footprinting BOTH a1 and a2 merges the pins!
    let both_fp = vec![b1, b2, band_cut];
    let m_both = meshed(&piece, 2000.0, 3.0, &both_fp, MOST_CELLS).expect("both");
    let pi_both =
        brute_force_mesh_partition(&m_both, &pins_xy, &[vec![b1], vec![b2], vec![band_cut]]);
    assert_eq!(
        pi_both.roots[0], pi_both.roots[1],
        "combined footprinting merges pins"
    );

    // End-to-end: Builder must reject footprinting BOTH on m1 (and preserve separation).
    let mut shapes = vec![
        shape("m1", piece[0], "a"),
        shape("m2", piece[0], "a"),
        shape("via1", band_cut, "a"),
    ];
    for c in a1.into_iter().chain(a2) {
        shapes.push(shape("via1", c, "a"));
    }
    let cell = Cell {
        shapes,
        pins: vec![
            square_pin_at("a", "m1", 1400, 2820),
            square_pin_at("a", "m1", 1600, 2820),
        ],
        faces: Vec::new(),
    };
    let rules = base_rules(2000, 2000, 100);
    let region_of = regions(&cell.shapes);
    let implants = Index::default();
    let builder = build_builder(&cell, &rules, &region_of, &implants, MESH_SIZE, MESH_ASPECT);
    let compact: Vec<_> = planned_cuts(&builder)
        .iter()
        .filter(|p| p.shapes.len() == 4)
        .collect();
    assert_eq!(compact.len(), 2);
    assert!(
        compact.iter().all(|p| !p.footprinted_below),
        "combined terminal-partition verification must reject both arrays on m1"
    );
    assert!(
        compact.iter().all(|p| p.footprinted_above),
        "m2 has no pins and footprints both arrays"
    );
    let built = networks(&cell, &rules, MESH_SIZE, MESH_ASPECT, None).expect("networks");
    assert_ne!(built[0].pins[0][0].nodes, built[0].pins[1][0].nodes);
}

/// Brute-force `M_raw` oracle parity test for `partition_1d_for_test` across
/// randomized and adversarial pieces (pins on grid lines, pins on aspect-split
/// cell boundaries, pins on cut boundaries, overhanging cuts, overlapping cuts
/// inside a notch, unattached raw cut obstacles, multi-shape L/C pieces,
/// extreme `2^51 nm` plateau sub-cells, and `MOST_LINES` conservative fallback).
#[test]
fn local_1d_partition_matches_brute_force_mesh_oracle_and_handles_most_lines() {
    // 1. Adversarial fixtures
    let c_shape = vec![
        rect(0, 0, 1000, 300),
        rect(0, 300, 300, 700),
        rect(0, 700, 1000, 1000),
    ];
    // Two cuts overhanging into the C-notch [300, 1000] x [300, 700] and
    // overlapping ONLY inside the empty notch (must NOT merge!).
    let notch_c1 = rect(200, 250, 600, 550);
    let notch_c2 = rect(450, 450, 800, 750);
    let extra_c3 = rect(50, 50, 250, 250);
    let grid_cuts = vec![notch_c1, notch_c2, extra_c3];
    let attached = vec![vec![notch_c1], vec![notch_c2], vec![extra_c3]];
    let pins = vec![
        (50.0, 150.0),   // on cut boundary of extra_c3 -> merges with extra_c3!
        (250.0, 250.0),  // on corner of extra_c3 AND notch_c1!
        (1000.0, 150.0), // on right boundary of piece
        (150.0, 500.0),  // interior of left vertical arm
    ];
    let oracle_mesh = meshed(&c_shape, 400.0, 3.0, &grid_cuts, MOST_CELLS).expect("c_shape mesh");
    let expected = brute_force_mesh_partition(&oracle_mesh, &pins, &attached);
    let actual = partition_1d_for_test(&c_shape, &pins, &attached, &grid_cuts, 400.0, 3.0)
        .expect("1d partition");
    assert_eq!(actual, expected, "C-shape notch & boundary oracle parity");

    // 2. Deterministic pseudo-random sweep (60 varied layouts, sizes, aspects)
    let mut seed: u64 = 0x5EED_C0DE_1234_5678;
    let mut next_u64 = || -> u64 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut next_range =
        |lo: i64, hi: i64| -> i64 { lo + (next_u64() % (hi - lo + 1) as u64) as i64 };
    for case in 0..60usize {
        // Connected L/T/cross piece of 1..=3 overlapping rects.
        let mut piece = vec![rect(0, 0, next_range(400, 1200), next_range(400, 1200))];
        if case % 2 == 0 {
            piece.push(rect(
                next_range(0, 300),
                next_range(0, 300),
                next_range(500, 1400),
                next_range(500, 1400),
            ));
        }
        if case % 3 == 0 {
            piece.push(rect(
                next_range(200, 500),
                0,
                next_range(600, 1500),
                next_range(200, 400),
            ));
        }
        let bound = Rect::bounding(piece.iter().copied()).expect("bound");
        let num_arrays = next_range(1, 4) as usize;
        let mut attached: Vec<Vec<Rect>> = Vec::new();
        let mut grid_cuts: Vec<Rect> = Vec::new();
        for _ in 0..num_arrays {
            let n_cuts = next_range(1, 3) as usize;
            let mut arr = Vec::new();
            for _ in 0..n_cuts {
                let x0 = next_range(bound.x0 - 50, bound.x1 - 50);
                let y0 = next_range(bound.y0 - 50, bound.y1 - 50);
                let w = next_range(40, 250);
                let h = next_range(40, 250);
                let r = rect(x0, y0, x0 + w, y0 + h);
                arr.push(r);
                grid_cuts.push(r);
            }
            attached.push(arr);
        }
        // Add an unattached raw cut obstacle (in grid_cuts, NOT in attached).
        grid_cuts.push(rect(
            next_range(bound.x0, bound.x1 - 50),
            next_range(bound.y0, bound.y1 - 50),
            bound.x1,
            bound.y1,
        ));
        let num_pins = next_range(2, 9) as usize;
        let mut pins: Vec<(f64, f64)> = Vec::new();
        for _ in 0..num_pins {
            let px = next_range(bound.x0 * 2, bound.x1 * 2) as f64 / 2.0;
            let py = next_range(bound.y0 * 2, bound.y1 * 2) as f64 / 2.0;
            if piece.iter().any(|r| closed_contains_f64(r, px, py)) {
                pins.push((px, py));
            }
        }
        if pins.is_empty() {
            pins.push((bound.x0 as f64 + 10.0, bound.y0 as f64 + 10.0));
        }
        let size = [100.0, 250.0, 500.0, 1000.0][case % 4];
        let aspect = [1.5, 2.0, 3.0][case % 3];
        let m = mesh::meshed_with_sections(&piece, size, aspect, &grid_cuts, MOST_CELLS, false)
            .expect("rand mesh");
        let expected = brute_force_mesh_partition(&m, &pins, &attached);
        let actual = partition_1d_for_test(&piece, &pins, &attached, &grid_cuts, size, aspect)
            .expect("rand 1d partition");
        assert_eq!(
            actual, expected,
            "randomized oracle mismatch on case {case}"
        );
    }

    // 3. `2^51 nm` plateau sub-cell test (where `sub_edge` rounds multiple sub-cells
    // onto the same float -> exercises the `max_box_cells > 16` RectBvh branch!).
    let hi: i64 = 1i64 << 51;
    let plateau_sq = [rect(hi, 0, hi + 1, 1)];
    let plateau_pins = [
        (hi as f64, 0.5),
        (hi as f64 + 0.5, 0.5),
        (hi as f64 + 1.0, 0.5),
        (hi as f64, 0.5), // duplicate pin box
    ];
    let plateau_m = meshed(&plateau_sq, 100.0, 0.01, &[], MOST_CELLS).expect("plateau mesh");
    let expected_p = brute_force_mesh_partition(&plateau_m, &plateau_pins, &[]);
    let actual_p = partition_1d_for_test(&plateau_sq, &plateau_pins, &[], &[], 100.0, 0.01)
        .expect("plateau 1d partition");
    assert_eq!(
        actual_p, expected_p,
        "2^51 nm plateau sub-cell oracle parity"
    );

    // 4. `MOST_LINES` conservative fallback: `build_1d_grid_lines` returns `None`
    // cleanly without allocating when `MOST_LINES` would be exceeded.
    assert!(
        partition_1d_for_test(
            &[rect(0, 0, 1 << 30, 10)],
            &[(5.0, 5.0)],
            &[],
            &[],
            1.0,
            3.0,
        )
        .is_none(),
        "MOST_LINES overflow must conservatively return None"
    );
}

/// `CellBudgets` no-double-charge test when `M_fp` is built and then rejected by
/// terminal-partition verification, falling back to `M_raw`:
/// - `net_cells == total_cells == c_raw` (strictly `< c_fp + c_raw`) MUST SUCCEED
/// - `net_cells == c_raw - 1` MUST REFUSE before allocating `M_raw`'s cells
/// - `net_cells == c_fp - 1` MUST REFUSE before allocating `M_fp`'s cells.
#[test]
fn cell_budgets_do_not_double_charge_on_partition_fallback() {
    // Use the `(7,7)+(9,10)` merge case on m1 ONLY (make m2 a small single-cell
    // strap? No, m2 must cover B=[0,4]x[0,12]; set min_width_nm("m2")=20 so m2 is
    // 1x1 = 1 cell, keeping the math completely crisp!).
    let cuts = [
        rect(0, 0, 1, 7),
        rect(3, 0, 4, 7),
        rect(0, 9, 1, 12),
        rect(3, 9, 4, 12),
    ];
    let bound = Rect::bounding(cuts).expect("bound");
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

    // Measure exact cell counts of m1 (M_fp and M_raw) and m2 (footprinted).
    let m1_fp = meshed(&[m1_rect], 7.0, 3.0, &[bound], MOST_CELLS).expect("m1_fp");
    let m1_raw = meshed(&[m1_rect], 7.0, 3.0, &cuts, MOST_CELLS).expect("m1_raw");
    let m2_fp = meshed(&[m2_rect], 20.0, 3.0, &[bound], MOST_CELLS).expect("m2_fp");
    let c_fp = m1_fp.cells.len();
    let c_raw = m1_raw.cells.len();
    let c_m2 = m2_fp.cells.len();
    assert!(c_fp < c_raw, "expected c_fp ({c_fp}) < c_raw ({c_raw})");
    let exact_total = c_raw + c_m2;
    assert!(
        exact_total < c_fp + c_raw + c_m2,
        "double-charging would exceed exact_total"
    );

    // 1. Exact budget `c_raw + c_m2` MUST SUCCEED (proves discarded M_fp cells
    // were NOT charged against CellBudgets!).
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
            // Also verify fallback preserved separation of (7,7) and (9,10).
            assert_ne!(net.pins[0][0].nodes, net.pins[1][0].nodes);
            Ok::<(), ()>(())
        },
    )
    .expect("exact budget c_raw + c_m2 must succeed without double-charging discarded M_fp");
    assert_eq!(built_count, 1);

    // 2. `c_raw + c_m2 - 1`: fails with Raised::Memory.
    let short_by_one = NetworkBudgets {
        net_cells: exact_total - 1,
        total_cells: exact_total - 1,
        ..NetworkBudgets::streaming()
    };
    let err_raw = each_network_with_budgets(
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
        matches!(err_raw, Err(Stopped::Raised(Raised::Memory(_)))),
        "budget exact_total - 1 must refuse, got {err_raw:?}"
    );

    // 3. `c_fp - 1`: refuses before allocating even M_fp's cells!
    let below_fp = NetworkBudgets {
        net_cells: c_fp - 1,
        total_cells: c_fp - 1,
        ..NetworkBudgets::streaming()
    };
    let err_fp = each_network_with_budgets(
        &test_cell,
        &rules,
        MESH_SIZE,
        MESH_ASPECT,
        None,
        LayerSections::CurrentDensity(1.0),
        None,
        below_fp,
        |_| Ok::<(), ()>(()),
    );
    assert!(
        matches!(err_fp, Err(Stopped::Raised(Raised::Memory(_)))),
        "budget c_fp - 1 must refuse before building M_fp, got {err_fp:?}"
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
    // Footprinted m2 only has y-lines from [0, 1000, 2820, 4000] (no interior 1260/1520/1780/...).
    assert!(!m2_mesh.ys.contains(&1260.0));
    assert!(!m2_mesh.ys.contains(&1520.0));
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

/// Terminal-partition verification must compare terminal presence in addition
/// to equivalence roots so a footprint that rounds a pin exit's sub-cell right
/// edge below the exit coordinate (turning a present exit into an empty
/// `Mesh::at` result) is rejected instead of matching a singleton root.
#[test]
fn terminal_partition_rejects_footprint_that_drops_pin_exit_via_subcell_rounding() {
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
    let bound = Rect::bounding(cuts.iter().copied()).expect("bound");
    let pin_rect = rect(-9, -1, 1, 1);
    let pins_xy: Vec<(f64, f64)> = crate::pin_exits(&pin_rect)
        .into_iter()
        .map(|(pt, _, _)| pt)
        .collect();
    // Right exit is at (0.0, 0.0).
    let right_idx = pins_xy
        .iter()
        .position(|&(x, y)| x == 0.0 && y == 0.0)
        .expect("right exit at (0, 0)");

    // Mesh oracle parity: M_raw holds (0, 0), M_fp drops it while all roots stay singletons!
    let m_raw = meshed(&piece, 7.0, 3.0, &cuts, MOST_CELLS).expect("raw mesh");
    let m_fp = meshed(&piece, 7.0, 3.0, &[bound], MOST_CELLS).expect("fp mesh");
    let oracle_raw = brute_force_mesh_partition(&m_raw, &pins_xy, std::slice::from_ref(&cuts));
    let oracle_fp = brute_force_mesh_partition(&m_fp, &pins_xy, &[vec![bound]]);
    let local_raw = partition_1d_for_test(
        &piece,
        &pins_xy,
        std::slice::from_ref(&cuts),
        &cuts,
        7.0,
        3.0,
    )
    .expect("raw 1d");
    let local_fp =
        partition_1d_for_test(&piece, &pins_xy, &[vec![bound]], &[bound], 7.0, 3.0).expect("fp 1d");
    assert_eq!(local_raw, oracle_raw, "1D raw matches full mesh oracle");
    assert_eq!(local_fp, oracle_fp, "1D fp matches full mesh oracle");
    assert_eq!(
        local_raw.roots, local_fp.roots,
        "all roots stay identical singletons"
    );
    assert!(
        local_raw.present[right_idx],
        "M_raw holds right exit (0, 0)"
    );
    assert!(
        !local_fp.present[right_idx],
        "M_fp drops right exit (0, 0) via sub-cell rounding"
    );
    assert_ne!(
        local_fp, local_raw,
        "TerminalPartition inequality catches the dropped exit"
    );

    // End-to-end: terminal-partition verification rejects footprinting on m1 so
    // `Builder::pin` succeeds.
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
    let builder = build_builder(&test_cell, &rules, &region_of, &implants, 7.0, 3.0);
    assert_eq!(planned_cuts(&builder).len(), 1);
    assert!(
        !planned_cuts(&builder)[0].footprinted_below,
        "terminal-partition verification must reject footprinting on m1 when it drops a pin exit"
    );
    assert!(
        planned_cuts(&builder)[0].footprinted_above,
        "m2 has no pins and still footprints the 10-cut array"
    );
    let built = networks(&test_cell, &rules, 7.0, 3.0, None)
        .expect("networks must succeed without dropping the pin exit");
    assert_eq!(built[0].pins.len(), 1);
}

/// Bounded overlap processing before meshing:
/// 1. Deduplicating piece-cut overlaps during collection avoids `S * C` bloat
///    when many overlapping metal shapes cover many cuts (both with and without
///    candidate compact arrays).
/// 2. `partition_on_grid` prunes same-terminal stacked cuts via `uniform_tag`
///    and conservatively returns `None` (triggering raw fallback) when its step
///    budget is exhausted.
#[test]
fn overlap_collection_and_partition_verifier_stay_bounded() {
    // 1. S = 150 overlapping metal shapes covering C = 150 cuts:
    //    (a) no candidate arrays (singletons spaced > gap)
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

    //    (b) with a candidate compact array alongside unfootprinted cuts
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

    // 2. Partition verifier: 1,000 stacked cuts of a single terminal prune via
    //    `uniform_tag` in O(M log M) instead of O(M^2), and a tiny step budget
    //    returns `None` cleanly for conservative raw fallback.
    let piece = [rect(0, 0, 2000, 2000)];
    let stacked: Vec<Rect> = (0..1000i64)
        .map(|i| rect(100, 100, 500 + (i % 7), 500 + (i % 5)))
        .collect();
    let second = vec![rect(1200, 1200, 1400, 1400)];
    let mut grid_cuts = stacked.clone();
    grid_cuts.extend_from_slice(&second);
    let attached = vec![stacked, second];
    let pins = [(200.0, 200.0), (1300.0, 1300.0)];

    // With generous-but-subquadratic budget (50_000 << 1_000^2 = 1_000_000),
    // uniform_tag pruning completes and produces exact pin-cut linkage!
    let part =
        partition_1d_with_budget_for_test(&piece, &pins, &attached, &grid_cuts, 500.0, 3.0, 50_000)
            .expect("uniform_tag pruning keeps 1,000 stacked cuts well under 50,000 steps");
    assert_eq!(part.present, vec![true, true, true, true]);
    assert_eq!(part.roots[0], part.roots[2], "pin 0 joins stacked array 0");
    assert_eq!(part.roots[1], part.roots[3], "pin 1 joins array 1");
    assert_ne!(
        part.roots[0], part.roots[1],
        "the two terminals stay disjoint"
    );

    // Exhausting step_budget returns `None` cleanly so verification falls back.
    assert!(
        partition_1d_with_budget_for_test(&piece, &pins, &attached, &grid_cuts, 500.0, 3.0, 50)
            .is_none(),
        "exhausted step budget must conservatively return None"
    );
}

/// When speculative `M_fp` preparation fails (for example dividing a 3 nm
/// footprint interval by `1e-308` -> `Overflow`), `mesh_layer` must fall back
/// to raw meshing so the returned error describes the raw attempt (`MOST_LINES`
/// `MemoryError`, not `Overflow`).
#[test]
fn speculative_footprint_prepare_error_falls_back_to_raw_diagnostic() {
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
    let err =
        networks(&test_cell, &rules, 1e-308, 3.0, None).expect_err("must refuse 1e-308 cell size");
    assert!(
        matches!(err, Raised::Memory(ref msg) if msg.contains("grid lines")),
        "expected raw MOST_LINES MemoryError, not speculative M_fp Overflow; got {err:?}"
    );
}

/// A pinned 1,024-unit MIM bus (`16 x 64` arrays of `12 x 13` = `159,744` cuts)
/// excludes already-proven-disjoint arrays from the cut-to-cut partition pass
/// while keeping them indexed for pin-to-cut checks, so all 1,024 footprints
/// are accepted on both `capm` and the pinned `m5` bus without hitting
/// `MAX_PARTITION_STEPS`.
#[test]
fn pinned_1024_unit_mim_bus_accepts_all_footprints_within_partition_budget() {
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
    assert!(!m5_mesh.xs.contains(&2260.0));
    assert!(!m5_mesh.ys.contains(&2260.0));

    // Also confirm `proven_disjoint = true` still retains exact pin-to-cut
    // detection when a pin touches an array's boundary.
    let piece = [rect(0, 0, 4000, 4000)];
    let array_cuts = vec![
        rect(1000, 1000, 1260, 1260),
        rect(1520, 1000, 1780, 1260),
        rect(1000, 1520, 1260, 1780),
        rect(1520, 1520, 1780, 1780),
    ];
    let bound = Rect::bounding(array_cuts.iter().copied()).expect("bound");
    let pins_xy = [(1000.0, 1130.0), (3500.0, 3500.0)];
    let (xs, ys) = mesh::build_1d_grid_lines(&piece, &array_cuts, 1000.0).expect("grid lines");
    let bvh = RectBvh::build_tagged(vec![(piece[0], 0, 0)]);
    let shape_to_piece = [0usize];
    let mut step_budget = MAX_PARTITION_STEPS;
    let with_disjoint = partition_on_grid(
        &pins_xy,
        &[AttachedTerminal {
            rects: array_cuts.clone(),
            bound,
            proven_disjoint: true,
        }],
        &xs,
        &ys,
        3.0,
        InsideLookup::PieceBvh {
            layer_shape_bvh: &bvh,
            shape_to_piece: &shape_to_piece,
            piece_idx: 0,
        },
        &bvh,
        &shape_to_piece,
        0,
        &mut step_budget,
    )
    .expect("proven_disjoint partition");
    let full = partition_1d_for_test(
        &piece,
        &pins_xy,
        std::slice::from_ref(&array_cuts),
        &array_cuts,
        1000.0,
        3.0,
    )
    .expect("full partition");
    assert_eq!(with_disjoint, full);
    assert_eq!(with_disjoint.roots[0], with_disjoint.roots[2]);
    assert_ne!(with_disjoint.roots[1], with_disjoint.roots[2]);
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
    let crossing_err = networks(&crossing_cell, &crossing_rules, 1e-8, MESH_ASPECT, None)
        .expect_err("strip 0 must refuse at MOST_LINES");
    assert!(
        matches!(crossing_err, Raised::Memory(ref msg) if msg.contains("grid lines")),
        "expected first piece MOST_LINES MemoryError ahead of layer-wide visit cap, got \
         {crossing_err:?}"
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

    // End-to-end with min_width = 1 and size = 1e-8: refuses promptly at MOST_LINES.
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
    let err = networks(&dense_cell, &dense_rules, 1e-8, MESH_ASPECT, None)
        .expect_err("size = 1e-8 must refuse at MOST_LINES");
    assert!(
        matches!(err, Raised::Memory(ref msg) if msg.contains("grid lines")),
        "expected MOST_LINES MemoryError, got {err:?}"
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
        1e-8,
        MESH_ASPECT,
        Vec::new(),
        LayerSections::CurrentDensity(1.0),
        None,
        &mut cells_left,
        &mut diag,
        1,
    )
    .err()
    .expect("MOST_LINES must fire before deferred cut-planning refusal");
    assert!(
        matches!(mesh_first_err, Raised::Memory(ref msg) if msg.contains("grid lines")),
        "expected MOST_LINES MemoryError ahead of cut planning, got {mesh_first_err:?}"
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

/// Disconnected nested rings surrounding a central pinned plate share a single
/// layer-wide pin-lookup budget so total work stays bounded rather than scaling
/// as `P x E`; rings whose pin membership remains unverified fall back cleanly
/// to raw meshing.
#[test]
fn nested_rings_share_layer_wide_pin_lookup_budget() {
    let mut piece_rects = Vec::new();
    // Piece 0: central plate `[0, 10_000]^2` holding 40 pins (120 exits).
    piece_rects.push(rect(0, 0, 10_000, 10_000));
    // Pieces 1..=30: concentric disconnected rings around the central plate.
    for ring in 1..=30i64 {
        let d = ring * 2_000;
        let w = 800;
        let lo = -d;
        let hi = 10_000 + d;
        piece_rects.push(rect(lo, lo, hi, lo + w));
        piece_rects.push(rect(lo, hi - w, hi, hi));
        piece_rects.push(rect(lo, lo + w, lo + w, hi - w));
        piece_rects.push(rect(hi - w, lo + w, hi, hi - w));
    }
    let groups = geometry::regions(&piece_rects);
    assert_eq!(groups.len(), 31);
    let mut shape_to_piece = vec![0usize; piece_rects.len()];
    for (g_idx, group) in groups.iter().enumerate() {
        for &si in group {
            shape_to_piece[si] = g_idx;
        }
    }
    let layer_shape_bvh = RectBvh::build_tagged(
        piece_rects
            .iter()
            .copied()
            .enumerate()
            .map(|(si, r)| (r, si, shape_to_piece[si]))
            .collect(),
    );
    let mut pin_exits_layer = Vec::new();
    for p in 0..40i64 {
        let px = 500 + (p % 8) * 1_000;
        let py = 500 + (p / 8) * 1_000;
        for (rounded, exact, _) in crate::pin_exits(&rect(px - 10, py - 10, px + 10, py + 10)) {
            pin_exits_layer.push((rounded, exact));
        }
    }
    let pin_rounded: Vec<(f64, f64)> = pin_exits_layer.iter().map(|&(pt, _)| pt).collect();
    let pin_bvh = PointBvh::build(&pin_rounded);

    // A tight layer-wide budget shared across all 30 rings caps total visits
    // (verifying the first several rings and returning `None` for later rings
    // once exhausted, triggering raw fallback).
    let mut shared_budget = 25_000usize;
    let mut pin_candidates = Vec::new();
    let mut verified_rings = 0usize;
    let mut unverified_rings = 0usize;
    for (g_idx, group) in groups.iter().enumerate() {
        let piece: Vec<Rect> = group.iter().map(|&k| piece_rects[k]).collect();
        let bound = Rect::bounding(piece.iter().copied()).expect("bound");
        if bound == rect(0, 0, 10_000, 10_000) {
            continue;
        }
        match crate::collect_piece_pins_budgeted(
            &piece,
            &bound,
            &[],
            &[],
            &pin_exits_layer,
            &pin_bvh,
            &layer_shape_bvh,
            &shape_to_piece,
            g_idx,
            &mut shared_budget,
            &mut pin_candidates,
        ) {
            Some(pins_p) => {
                assert!(pins_p.is_empty(), "outer ring holds no central pins");
                verified_rings += 1;
            }
            None => unverified_rings += 1,
        }
    }
    assert_eq!(shared_budget, 0, "shared layer budget must cap total work");
    assert!(
        verified_rings >= 1 && unverified_rings >= 1,
        "early rings verify and later rings fall back cleanly ({verified_rings} verified, \
         {unverified_rings} unverified)"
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

/// Visiting pin blocks in deterministic `(i, j)` order guarantees identical
/// union-dependent BVH pruning and exact remaining budget across repeated runs.
///
/// With A cuts `(2,2)-(6,6)` + `(0,10)-(1,11)`, B cuts `(4,0)-(8,2)` +
/// `(4,6)-(8,8)`, grid size `2`, and pins `(5,2)` and `(5,5)`:
/// - In prescribed `(i, j)` order, seam pin `(5,2)` spans `y=[0,2]` and
///   `y=[2,4]`, merging A and B before block `y=[4,6]` (`(5,5)`) runs, so
///   B's subtree (`[4,8]×[0,8]`, which overlaps `[4,6]×[4,6]`) is pruned by
///   `uniform_tag` without descending into B's leaves.
/// - Reversing which block runs first (mirroring the seam to `(5,6)` and
///   placing the interior pin at `(5,3)` in `y=[2,4]`, which runs before
///   `y=[4,6]`/`y=[6,8]`) visits B's leaves first and spends strictly more
///   steps, proving this fixture distinguishes block-iteration order.
#[test]
fn partition_on_grid_pin_block_order_and_budget_are_deterministic() {
    let piece = vec![rect(0, 0, 10, 12)];
    let cut_a = AttachedTerminal::from_rects(vec![rect(2, 2, 6, 6), rect(0, 10, 1, 11)], false);
    let cut_b = AttachedTerminal::from_rects(vec![rect(4, 0, 8, 2), rect(4, 6, 8, 8)], false);
    let attached = vec![cut_a, cut_b];
    let mut grid_cuts = Vec::new();
    for term in &attached {
        grid_cuts.extend(term.rects.iter().copied());
    }
    let (xs, ys) = crate::mesh::build_1d_grid_lines(&piece, &grid_cuts, 2.0).expect("1d grid");
    let layer_shape_bvh = RectBvh::build_tagged(vec![(piece[0], 0, 0)]);
    let shape_to_piece = vec![0usize];
    let run_with_pins = |pins: &[(f64, f64)]| -> (TerminalPartition, usize) {
        let initial_budget = 50_000usize;
        let mut budget = initial_budget;
        let part = partition_on_grid(
            pins,
            &attached,
            &xs,
            &ys,
            3.0,
            InsideLookup::PieceBvh {
                layer_shape_bvh: &layer_shape_bvh,
                shape_to_piece: &shape_to_piece,
                piece_idx: 0,
            },
            &layer_shape_bvh,
            &shape_to_piece,
            0,
            &mut budget,
        )
        .expect("sufficient budget");
        (part, initial_budget - budget)
    };

    // Prescribed `(i, j)` order: seam `(5,2)` precedes `(5,5)`, pruning B's
    // subtree in block `y=[4,6]`.
    let pins_seam_first = vec![(5.0, 2.0), (5.0, 5.0)];
    let (first_part, spent_seam_first) = run_with_pins(&pins_seam_first);
    // Seam `(5,6)` lies in `y=[4,6]`/`y=[6,8]`, AFTER interior `(5,3)` in
    // `y=[2,4]`, so block `y=[2,4]` descends into both of B's leaves first.
    let pins_interior_first = vec![(5.0, 6.0), (5.0, 3.0)];
    let (other_part, spent_interior_first) = run_with_pins(&pins_interior_first);

    assert_eq!(
        first_part.roots[2], first_part.roots[3],
        "seam pin (5,2) merges terminals A and B"
    );
    assert_eq!(
        other_part.roots[2], other_part.roots[3],
        "seam pin (5,6) also merges terminals A and B"
    );
    assert!(
        spent_seam_first < spent_interior_first,
        "prescribed (i, j) order must prune B's subtree after seam (5,2) merges A and B \
         (seam-first spent {spent_seam_first} vs interior-first spent {spent_interior_first})"
    );

    for _ in 0..32 {
        let (part, spent) = run_with_pins(&pins_seam_first);
        assert_eq!(part, first_part);
        assert_eq!(
            spent, spent_seam_first,
            "prescribed (i, j) order must spend the exact pruned step count on every run"
        );
    }
}

/// `verify_piece_terminal_partition` checks known minimum step requirements
/// before `Π_fp` and before `build_raw`, and `partition_on_grid` short-circuits
/// before building BVHs whenever the remaining step budget cannot cover the
/// next mandatory pass.
#[test]
fn verify_piece_terminal_partition_skips_raw_when_budget_exhausted() {
    use std::cell::Cell as StdCell;

    let piece = vec![rect(0, 0, 12_000, 4_000)];
    let raw_array_a = vec![
        rect(1_000, 1_000, 1_200, 1_200),
        rect(1_400, 1_000, 1_600, 1_200),
        rect(1_000, 1_400, 1_200, 1_600),
        rect(1_400, 1_400, 1_600, 1_600),
    ];
    let raw_array_b = vec![
        rect(8_000, 1_000, 8_200, 1_200),
        rect(8_400, 1_000, 8_600, 1_200),
        rect(8_000, 1_400, 8_200, 1_600),
        rect(8_400, 1_400, 8_600, 1_600),
    ];
    let bound_a = Rect::bounding(raw_array_a.iter().copied()).expect("array a bound");
    let bound_b = Rect::bounding(raw_array_b.iter().copied()).expect("array b bound");
    let fp_cuts = vec![bound_a, bound_b];
    let mut raw_cuts = raw_array_a.clone();
    raw_cuts.extend(raw_array_b.iter().copied());
    let mut diag = DiagonalBudget::default();
    let prepared_fp =
        crate::mesh::prepare_grid(&piece, 500.0, 3.0, &fp_cuts, MOST_CELLS, true, &mut diag)
            .ok()
            .expect("prepare compact grid");
    let layer_shape_bvh = RectBvh::build_tagged(vec![(piece[0], 0, 0)]);
    let shape_to_piece = vec![0usize];
    let pins_p = vec![(500.0, 2_000.0), (10_500.0, 2_000.0)];
    let attached_fp = vec![
        AttachedTerminal {
            rects: vec![bound_a],
            bound: bound_a,
            proven_disjoint: true,
        },
        AttachedTerminal {
            rects: vec![bound_b],
            bound: bound_b,
            proven_disjoint: true,
        },
    ];
    let min_pass_steps = min_partition_steps(pins_p.len(), &attached_fp);
    assert_eq!(min_pass_steps, 4);

    // Measure the exact cost of the compact partition alone.
    let mut probe_budget = 100_000usize;
    let _ = partition_on_grid(
        &pins_p,
        &attached_fp,
        &prepared_fp.xs,
        &prepared_fp.ys,
        3.0,
        InsideLookup::Prepared(&prepared_fp),
        &layer_shape_bvh,
        &shape_to_piece,
        0,
        &mut probe_budget,
    )
    .expect("compact partition succeeds");
    let fp_exact_steps = 100_000 - probe_budget;
    assert!(fp_exact_steps > min_pass_steps);

    // Budgets below the two-pass minimum, mid-compact budgets, exact compact
    // exhaustion, and budgets leaving fewer than `min_pass_steps` steps after
    // the compact pass (including 1, 2, or 3 steps left for 2 terminals + 2
    // pins) must all reject without invoking the lazy raw builder.
    for start_budget in [
        0usize,
        1,
        min_pass_steps * 2 - 1,
        fp_exact_steps - 1,
        fp_exact_steps,
        fp_exact_steps + 1,
        fp_exact_steps + min_pass_steps - 1,
    ] {
        let mut budget = start_budget;
        let raw_built = StdCell::new(false);
        let ok = verify_piece_terminal_partition(
            &piece,
            &pins_p,
            &attached_fp,
            || {
                raw_built.set(true);
                (
                    vec![
                        AttachedTerminal {
                            rects: raw_array_a.clone(),
                            bound: bound_a,
                            proven_disjoint: true,
                        },
                        AttachedTerminal {
                            rects: raw_array_b.clone(),
                            bound: bound_b,
                            proven_disjoint: true,
                        },
                    ],
                    raw_cuts.clone(),
                )
            },
            &prepared_fp,
            500.0,
            3.0,
            &layer_shape_bvh,
            &shape_to_piece,
            0,
            &mut budget,
        );
        assert!(!ok, "budget {start_budget} must reject conservatively");
        assert!(
            !raw_built.get(),
            "budget {start_budget} must not build raw inputs or raw grid lines"
        );
        assert_eq!(budget, 0);
    }

    // With one proven-disjoint terminal and one pin on the piece, tight budgets
    // that expire before querying `pin_cut_bvh` fail cleanly with zero budget
    // remaining.
    for tiny in 0usize..=4 {
        let mut budget = tiny;
        let part = partition_on_grid(
            &pins_p[..1],
            &attached_fp[..1],
            &prepared_fp.xs,
            &prepared_fp.ys,
            3.0,
            InsideLookup::Prepared(&prepared_fp),
            &layer_shape_bvh,
            &shape_to_piece,
            0,
            &mut budget,
        );
        assert!(part.is_none(), "tiny budget {tiny} must return None");
        assert_eq!(budget, 0);
    }

    // With sufficient budget, raw verification runs and succeeds.
    let mut full_budget = 100_000usize;
    let raw_built = StdCell::new(false);
    let ok = verify_piece_terminal_partition(
        &piece,
        &pins_p,
        &attached_fp,
        || {
            raw_built.set(true);
            (
                vec![
                    AttachedTerminal {
                        rects: raw_array_a.clone(),
                        bound: bound_a,
                        proven_disjoint: true,
                    },
                    AttachedTerminal {
                        rects: raw_array_b.clone(),
                        bound: bound_b,
                        proven_disjoint: true,
                    },
                ],
                raw_cuts.clone(),
            )
        },
        &prepared_fp,
        500.0,
        3.0,
        &layer_shape_bvh,
        &shape_to_piece,
        0,
        &mut full_budget,
    );
    assert!(ok);
    assert!(raw_built.get());
    assert!(full_budget < 100_000 - fp_exact_steps - min_pass_steps);
}

/// When the shared layer pin-lookup budget is already zero on a pinned layer,
/// `collect_piece_pins_budgeted` rejects immediately without inspecting the
/// piece; on an unpinned layer it still succeeds with an empty pin list.
#[test]
fn collect_piece_pins_budgeted_zero_budget_short_circuits() {
    let piece = vec![rect(0, 0, 2_000, 2_000)];
    let bound = piece[0];
    let layer_shape_bvh = RectBvh::build_tagged(vec![(piece[0], 0, 0)]);
    let shape_to_piece = vec![0usize];
    let pin_exits_layer = vec![((500.0, 500.0), (500i128, 500i128))];
    let pin_bvh = PointBvh::build(&[(500.0, 500.0)]);
    let mut candidates = Vec::new();
    let mut zero_budget = 0usize;

    assert!(
        crate::collect_piece_pins_budgeted(
            &piece,
            &bound,
            &[],
            &[],
            &pin_exits_layer,
            &pin_bvh,
            &layer_shape_bvh,
            &shape_to_piece,
            0,
            &mut zero_budget,
            &mut candidates,
        )
        .is_none()
    );
    assert_eq!(zero_budget, 0);

    let empty_bvh = PointBvh::build(&[]);
    let unpinned = crate::collect_piece_pins_budgeted(
        &piece,
        &bound,
        &[],
        &[],
        &[],
        &empty_bvh,
        &layer_shape_bvh,
        &shape_to_piece,
        0,
        &mut zero_budget,
        &mut candidates,
    );
    assert_eq!(unpinned, Some(Vec::new()));
}

/// Clustering `n` cuts requires at least `n - 1` sibling joins, so budgets
/// below `n - 1` return `Ok(None)` without building the BVH after
/// `checked_grown` validation (preserving overflow errors ahead of the budget
/// check).
#[test]
fn cluster_rects_within_gap_rejects_below_n_minus_one_after_validation() {
    use std::cell::Cell as StdCell;

    let cuts: Vec<Rect> = (0..8i64)
        .map(|i| rect(i * 1_000, 0, i * 1_000 + 200, 200))
        .collect();
    for budget_start in [0usize, 1, 6] {
        let mut budget = budget_start;
        let bvh_built = StdCell::new(false);
        let out = cluster_rects_within_gap_with_builder(&cuts, 200, &mut budget, |items| {
            bvh_built.set(true);
            RectBvh::build(items)
        })
        .expect("valid rects");
        assert!(out.is_none(), "budget {budget_start} < 7 must refuse");
        assert!(
            !bvh_built.get(),
            "budget {budget_start} < 7 must skip BVH construction"
        );
        assert_eq!(budget, 0);
    }

    // With sufficient visits (`>= 7`), the BVH builds and separated cuts
    // complete cleanly.
    let mut exact_budget = 64usize;
    let bvh_built = StdCell::new(false);
    let sets = cluster_rects_within_gap_with_builder(&cuts, 200, &mut exact_budget, |items| {
        bvh_built.set(true);
        RectBvh::build(items)
    })
    .expect("valid rects")
    .expect("sufficient budget");
    assert!(bvh_built.get());
    assert!(64 - exact_budget >= cuts.len() - 1);
    let _ = sets;

    // `checked_grown` overflow still takes precedence over a tiny visit budget
    // without building a BVH.
    let overflow_cuts = [rect(i64::MAX - 10, 0, i64::MAX - 1, 10), rect(0, 0, 10, 10)];
    let mut tiny = 0usize;
    let bvh_built = StdCell::new(false);
    let err = cluster_rects_within_gap_with_builder(&overflow_cuts, 100, &mut tiny, |items| {
        bvh_built.set(true);
        RectBvh::build(items)
    });
    assert!(matches!(err, Err(Raised::Overflow(_))));
    assert!(!bvh_built.get());
}
