// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn mesh_of(rects: &[Rect], size: MeshSize, aspect: f64, cuts: &[Rect]) -> Mesh {
    meshed(rects, size, aspect, cuts, MOST_CELLS).expect("meshed")
}

fn shape(layer: &str, r: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.into(),
        rect: r,
        net: net.into(),
    }
}

fn rules() -> Rules {
    Rules {
        wires: vec!["m1".into(), "m2".into()],
        node_layers: vec!["diff".into(), "tap".into(), "poly".into()],
        cuts: HashMap::from([
            (
                "via".to_string(),
                CutRule {
                    below: vec!["m1".into()],
                    above: "m2".into(),
                    space_nm: 100,
                    array_space_nm: 100,
                },
            ),
            (
                "contact".to_string(),
                CutRule {
                    below: vec!["diff".into(), "tap".into(), "poly".into()],
                    above: "m1".into(),
                    space_nm: 100,
                    array_space_nm: 100,
                },
            ),
        ]),
        min_width_nm: HashMap::from([("m1".to_string(), 100), ("m2".to_string(), 100)]),
    }
}

/// A cell's edge is `x + w * s / p`, in that order: `w * (s / p)` differs.
#[test]
fn a_cell_s_edges_are_in_the_python_s_order() {
    let mesh = mesh_of(&[rect(0, 0, 7, 1)], MeshSize::Unbounded, 3.0, &[]);
    assert_eq!(mesh.cells.len(), 3);
    let third = f64::from_bits(0x4002_aaaa_aaaa_aaab);
    assert_eq!(mesh.cells[0][2], third);
    assert_ne!(third, 7.0 * (1.0 / 3.0));
    assert_eq!(mesh.a, vec![0, 1]);
    assert_eq!(mesh.b, vec![1, 2]);
}

fn cell(shapes: Vec<Shape>, pins: Vec<Pin>) -> Cell {
    Cell {
        shapes,
        pins,
        faces: Vec::new(),
    }
}

#[test]
fn a_strap_and_a_via_are_one_network() {
    let built = networks(
        &cell(
            vec![
                shape("m1", rect(0, 0, 1000, 200), "a"),
                shape("via", rect(800, 50, 900, 150), "a"),
                shape("m2", rect(700, 0, 2000, 200), "a"),
            ],
            vec![Pin {
                net: "a".into(),
                layer: "m2".into(),
                rect: rect(1800, 0, 2000, 200),
            }],
        ),
        &rules(),
        MESH_SIZE,
        MESH_ASPECT,
        None,
    )
    .expect("a network");
    assert_eq!(built.len(), 1);
    let network = &built[0];
    assert_eq!(network.cuts.len(), 1);
    assert_eq!(network.cuts[0].below, "m1");
    assert_eq!((network.cuts[0].x_nm, network.cuts[0].y_nm), (850.0, 100.0));
    assert_eq!(network.layers, vec!["m1", "m2"]);
    assert_eq!(network.a.len(), network.face_layer.len() + 1);
    assert_eq!(network.pins.len(), 1);
    assert!(network.pins[0][0].name.ends_with("alone, at its middle"));
    assert!(network.sections.iter().all(|s| s.length() > 0.0));
}

#[test]
fn a_narrow_corner_gets_a_diagonal_cross_section() {
    let built = networks(
        &cell(
            vec![
                shape("m1", rect(0, 0, 1000, 1000), "a"),
                shape("m1", rect(990, 990, 2000, 2000), "a"),
            ],
            Vec::new(),
        ),
        &rules(),
        MESH_SIZE,
        MESH_ASPECT,
        None,
    )
    .expect("a network");
    assert_eq!(built.len(), 1);
    let diagonals: Vec<Span> = built[0]
        .sections
        .iter()
        .filter(|s| matches!(s.span, Span::Diagonal { .. }))
        .map(|s| s.span)
        .collect();
    assert_eq!(
        diagonals,
        vec![Span::Diagonal {
            x0: 990,
            y0: 1000,
            x1: 1000,
            y1: 990,
        }]
    );
}

#[test]
fn a_pin_off_its_metal_raises_as_the_python() {
    let found = networks(
        &cell(
            vec![shape("m2", rect(0, 0, 1000, 200), "a")],
            vec![Pin {
                net: "a".into(),
                layer: "m2".into(),
                rect: rect(900, 0, 1300, 200),
            }],
        ),
        &rules(),
        MESH_SIZE,
        MESH_ASPECT,
        None,
    );
    assert_eq!(
        found,
        Err(Raised::Electromigration(
            "the pin m2 (0.9, 0)-(1.3, 0.2) um of a: its middle, at (1.1, 0.1) um, where the \
             check has the current leave it, is over none of its net's m2"
                .into()
        ))
    );
}

#[test]
fn a_contact_without_one_implant_raises_as_the_python() {
    let found = networks(
        &cell(
            vec![
                shape("diff", rect(0, 0, 500, 500), "a"),
                shape("contact", rect(100, 100, 200, 200), "a"),
                shape("m1", rect(0, 0, 500, 500), "a"),
            ],
            Vec::new(),
        ),
        &rules(),
        MESH_SIZE,
        MESH_ASPECT,
        None,
    );
    assert_eq!(
        found,
        Err(Raised::Electromigration(
            "the contact of a at (0.1, 0.1)-(0.2, 0.2) um is on diffusion with no implant, \
             not one"
                .into()
        ))
    );
}

/// The build recurses nowhere: a long strap of many pieces' shapes on a
/// thread of 128 KiB of stack.
#[test]
fn a_long_strap_builds_on_a_small_stack() {
    let shapes: Vec<Shape> = (0..2000)
        .map(|k| shape("m1", rect(k * 500, 0, k * 500 + 600, 200), "a"))
        .collect();
    let built = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            networks(
                &cell(shapes, Vec::new()),
                &rules(),
                MESH_SIZE,
                MESH_ASPECT,
                None,
            )
            .map(|n| n[0].sections.len())
        })
        .expect("a thread")
        .join()
        .expect("no overflow");
    assert!(built.expect("a network") > 2000);
}

// mesh_test.py's cases, the mesh's own.

#[test]
fn its_cells_tile_the_metal_within_their_bounds() {
    let rects = [
        rect(0, 0, 10000, 400),
        rect(9600, 0, 10000, 5000),
        rect(3000, 385, 6000, 1400),
    ];
    let coarse_mult = (1u64 << mesh::QUADTREE_COARSE_LOG2) as f64;
    for (size_nm, aspect) in [(280u64, 3.0), (140, 1.5)] {
        let size = size_nm as f64;
        let mesh = mesh_of(&rects, MeshSize::int(size_nm), aspect, &[]);
        let area: f64 = (mesh.cells.iter())
            .map(|[x0, y0, x1, y1]| (x1 - x0) * (y1 - y0))
            .sum();
        let expected = (10000 * 400 + 400 * 4600 + 3000 * 1000) as f64;
        assert!((area - expected).abs() < 1e-3, "{area}");
        for &[x0, y0, x1, y1] in &mesh.cells {
            let (w, h) = (x1 - x0, y1 - y0);
            assert!(w.max(h) <= size * coarse_mult + 1e-6);
            assert!(w.max(h) / w.min(h).max(size) <= aspect + 1e-6);
            let (mx, my) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
            assert!(rects.iter().any(|r| {
                r.x0 as f64 <= mx && mx <= r.x1 as f64 && r.y0 as f64 <= my && my <= r.y1 as f64
            }));
        }
    }
}

/// A wire 1 um long and 0.2 um wide, meshed at most 0.25 um long: piece-anchored
/// on its midpoint `(500, 100)` into a 4x2 grid of cells, faces between each
/// adjacent pair, and cross-sections along each interior line; where a point
/// is, and what a rectangle overlaps.
#[test]
fn a_wires_cells_faces_and_cross_sections() {
    let found = mesh_of(&[rect(0, 0, 1000, 200)], MeshSize::int(250), 3.0, &[]);
    let mut expected_cells: Vec<[f64; 4]> = Vec::new();
    for x in [0.0, 250.0, 500.0, 750.0] {
        for y in [0.0, 100.0] {
            expected_cells.push([x, y, x + 250.0, y + 100.0]);
        }
    }
    assert_eq!(found.cells, expected_cells);
    assert_eq!(found.a.len(), 10);
    assert_eq!(found.b.len(), 10);
    for (idx, (&a, &b)) in found.a.iter().zip(&found.b).enumerate() {
        let ca = found.cells[a];
        let cb = found.cells[b];
        if (ca[2] - cb[0]).abs() < 1e-12 {
            assert!((found.factor[idx] - 100.0 / 250.0).abs() < 1e-12);
        } else {
            assert!((found.factor[idx] - 250.0 / 100.0).abs() < 1e-12);
        }
    }
    let spans: Vec<Span> = found.sections.iter().map(|s| s.span).collect();
    assert_eq!(
        spans,
        vec![
            Span::Axis {
                axis: Axis::X,
                at: 250.0,
                low: 0,
                high: 200,
            },
            Span::Axis {
                axis: Axis::X,
                at: 500.0,
                low: 0,
                high: 200,
            },
            Span::Axis {
                axis: Axis::X,
                at: 750.0,
                low: 0,
                high: 200,
            },
            Span::Axis {
                axis: Axis::Y,
                at: 100.0,
                low: 0,
                high: 1000,
            },
        ]
    );
    assert_eq!(found.sections[0].faces.len(), 2);
    assert_eq!(found.sections[1].faces.len(), 2);
    assert_eq!(found.sections[2].faces.len(), 2);
    assert_eq!(found.sections[3].faces.len(), 4);
    assert_eq!(found.at(250.0, 100.0), vec![0, 1, 2, 3]);
    assert_eq!(found.at(100.0, 50.0), vec![0]);
    assert_eq!(found.at(2000.0, 100.0), Vec::<usize>::new());
    assert_eq!(found.over(&rect(200, 50, 300, 150)), vec![0, 1, 2, 3]);
    assert_eq!(found.over(&rect(250, 0, 500, 200)), vec![2, 3]);
}

#[test]
fn a_cuts_edges_clip_cells_within_the_metal() {
    let cuts = [rect(-100, 50, 100, 150), rect(1500, 0, 1700, 200)];
    let found = mesh_of(&[rect(0, 0, 1000, 200)], MeshSize::Unbounded, 3.0, &cuts);
    let xs: std::collections::BTreeSet<u64> = found
        .cells
        .iter()
        .flat_map(|c| [c[0].to_bits(), c[2].to_bits()])
        .collect();
    let ys: std::collections::BTreeSet<u64> = found
        .cells
        .iter()
        .flat_map(|c| [c[1].to_bits(), c[3].to_bits()])
        .collect();
    assert!(xs.contains(&0.0f64.to_bits()));
    assert!(xs.contains(&100.0f64.to_bits()));
    assert!(xs.contains(&1000.0f64.to_bits()));
    assert!(!xs.contains(&(-100.0f64).to_bits()));
    assert!(!xs.contains(&1500.0f64.to_bits()));
    assert_eq!(
        ys.into_iter().map(f64::from_bits).collect::<Vec<_>>(),
        vec![0.0, 50.0, 150.0, 200.0]
    );
}

#[test]
fn a_long_block_is_split_along_its_length() {
    let found = mesh_of(&[rect(0, 0, 1000, 200)], MeshSize::Unbounded, 3.0, &[]);
    assert_eq!(
        found.cells,
        vec![[0.0, 0.0, 500.0, 200.0], [500.0, 0.0, 1000.0, 200.0]]
    );
    assert_eq!((found.a.clone(), found.b.clone()), (vec![0], vec![1]));
    assert_eq!(found.factor, vec![200.0 / 500.0]);
    assert_eq!(found.sections.len(), 1);
    assert_eq!(
        found.sections[0].span,
        Span::Axis {
            axis: Axis::X,
            at: 500.0,
            low: 0,
            high: 200,
        }
    );
    assert_eq!(found.sections[0].faces, vec![(0, 1)]);
}

#[test]
fn a_cross_section_runs_from_edge_to_edge() {
    let spans = |m: &Mesh| -> Vec<Span> { m.sections.iter().map(|s| s.span).collect() };
    let axis = |axis, at, low, high| Span::Axis {
        axis,
        at,
        low,
        high,
    };
    let wide = mesh_of(&[rect(0, 0, 1000, 800)], MeshSize::int(500), 3.0, &[]);
    assert_eq!(
        spans(&wide),
        vec![axis(Axis::X, 500.0, 0, 800), axis(Axis::Y, 400.0, 0, 1000)]
    );
    assert!(wide.sections.iter().all(|s| s.faces.len() == 2));
    let apart = mesh_of(
        &[rect(0, 0, 1000, 200), rect(0, 400, 1000, 600)],
        MeshSize::int(500),
        3.0,
        &[],
    );
    assert_eq!(
        spans(&apart),
        vec![axis(Axis::X, 500.0, 0, 200), axis(Axis::X, 500.0, 400, 600)]
    );
    let corner = mesh_of(
        &[rect(0, 0, 1000, 200), rect(800, 0, 1000, 1000)],
        MeshSize::int(5000),
        3.0,
        &[],
    );
    assert_eq!(
        spans(&corner),
        vec![
            axis(Axis::X, 800.0, 0, 200),
            axis(Axis::Y, 200.0, 800, 1000)
        ]
    );
}

// network_test.py's cases of the builder's own.

/// Shapes that overlap or share a stretch of edge are one piece; those
/// that touch only at a corner, or not at all, are pieces apart.
#[test]
fn a_layers_pieces() {
    let a = rect(0, 0, 1000, 400);
    for (other, joined) in [
        (rect(500, 200, 1500, 600), true),
        (rect(1000, 0, 1400, 2000), true),
        (rect(1000, 400, 1400, 2000), false),
        (rect(1200, 0, 1400, 400), false),
    ] {
        let pieces = geometry::regions(&[a, other]);
        assert_eq!(pieces.len(), if joined { 1 } else { 2 }, "{other}");
    }
    let bridged = [a, rect(1200, 0, 1400, 400), rect(900, 100, 1300, 300)];
    assert_eq!(geometry::regions(&bridged), vec![vec![0, 1, 2]]);
}

/// For each cut of net a's network, the cells of each layer's mesh that
/// its nodes join, as built.
fn cut_cells(shapes: Vec<Shape>) -> Vec<HashMap<String, Vec<[f64; 4]>>> {
    let cell = cell(shapes, Vec::new());
    let rules = rules();
    let region_of = regions(&cell.shapes);
    let implants = Index::default();
    let members: Vec<usize> = (0..cell.shapes.len())
        .filter(|&k| &*cell.shapes[k].net == "a")
        .collect();
    let mut diagonal_budget = DiagonalBudget::default();
    let mut builder = Builder::new(
        "a",
        &cell,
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
        &mut MOST_CELLS.clone(),
        &mut diagonal_budget,
    )
    .expect("a builder");
    builder.cuts().expect("its cuts");
    let ends = builder.ends.clone();
    let mut found = Vec::new();
    for (below, above) in ends {
        let roots: HashSet<usize> = [builder.nodes.find(below), builder.nodes.find(above)].into();
        let mut cells: HashMap<String, Vec<[f64; 4]>> = HashMap::new();
        let meshes: Vec<(String, Vec<(Mesh, usize)>)> = (builder.meshes.iter())
            .map(|(layer, pieces)| {
                (
                    layer.to_string(),
                    pieces.iter().map(|(r, f)| (r.mesh.clone(), *f)).collect(),
                )
            })
            .collect();
        for (layer, pieces) in meshes {
            let entry = cells.entry(layer).or_default();
            for (mesh, first) in pieces {
                for k in 0..mesh.cells.len() {
                    if roots.contains(&builder.nodes.find(first + k)) {
                        entry.push(mesh.cells[k]);
                    }
                }
            }
        }
        found.push(cells);
    }
    found
}

/// That a cut joins cells of m1 and m2, all under it.
fn within(found: &HashMap<String, Vec<[f64; 4]>>, cut: Rect) {
    for layer in ["m1", "m2"] {
        assert!(!found[layer].is_empty(), "{layer}");
        for &[x0, y0, x1, y1] in &found[layer] {
            assert!(
                cut.x0 as f64 <= x0
                    && x1 <= cut.x1 as f64
                    && cut.y0 as f64 <= y0
                    && y1 <= cut.y1 as f64,
                "{layer} ({x0}, {y0})-({x1}, {y1}) outside {cut}"
            );
        }
    }
}

/// A via that overhangs its m1 and m2 joins the metal under it alone.
#[test]
fn a_cut_past_its_metals_edge() {
    let cut = rect(1850, 70, 2110, 330);
    let found = cut_cells(vec![
        shape("m1", rect(0, 0, 2000, 400), "a"),
        shape("m2", rect(0, 0, 2000, 400), "a"),
        shape("via", cut, "a"),
    ]);
    assert_eq!(found.len(), 1);
    within(&found[0], cut);
}

/// Two vias side by side, each its own resistor along a wire narrower
/// than them, join each the cells under it, none of the other's.
#[test]
fn two_cuts_that_abut() {
    let cuts = [rect(1000, 70, 1260, 330), rect(1260, 70, 1520, 330)];
    let found = cut_cells(vec![
        shape("m1", rect(0, 0, 3000, 400), "a"),
        shape("m2", rect(0, 0, 3000, 400), "a"),
        shape("via", cuts[0], "a"),
        shape("via", cuts[1], "a"),
    ]);
    assert_eq!(found.len(), 2);
    for (cells, cut) in found.iter().zip(cuts) {
        within(cells, cut);
    }
    let first: HashSet<[u64; 4]> = (found[0]["m1"].iter())
        .map(|c| c.map(f64::to_bits))
        .collect();
    assert!(
        found[1]["m1"]
            .iter()
            .all(|c| !first.contains(&c.map(f64::to_bits)))
    );
}

/// A via across the gap between two m1 shapes joins both, by the cells
/// under it alone.
#[test]
fn a_cut_across_two_shapes() {
    let cut = rect(900, 70, 1160, 330);
    let found = cut_cells(vec![
        shape("m1", rect(0, 0, 1000, 400), "a"),
        shape("m1", rect(1100, 0, 2000, 400), "a"),
        shape("m2", rect(0, 0, 2000, 400), "a"),
        shape("via", cut, "a"),
    ]);
    assert_eq!(found.len(), 1);
    within(&found[0], cut);
    assert!(found[0]["m1"].iter().any(|c| c[2] <= 1000.0));
    assert!(found[0]["m1"].iter().any(|c| c[0] >= 1100.0));
}

// Past 2^53 nm, where grid lines round together: what the Python's
// arithmetic raised, raised before anything is allocated.

/// Lines that round to one float in world coordinates collapse a cell's edges
/// and are refused with `Overflow`.
#[test]
fn a_rectangle_of_no_width_raises_as_math_ceil_did() {
    let at = 1i64 << 60;
    let found = meshed(
        &[rect(at, 0, at + 1024, 1000)],
        MeshSize::UNIT,
        3.0,
        &[],
        MOST_CELLS,
    );
    assert!(
        matches!(found, Err(Raised::Overflow(ref msg)) if msg.contains("fall or collapse")),
        "{found:?}"
    );
    // Its height across, the same.
    let found = meshed(
        &[rect(0, at, 1000, at + 1024)],
        MeshSize::UNIT,
        3.0,
        &[],
        MOST_CELLS,
    );
    assert!(
        matches!(found, Err(Raised::Overflow(ref msg)) if msg.contains("fall or collapse")),
        "{found:?}"
    );
}

/// An exact dyadic shift beyond exact headroom raises `Overflow`, NaN aspect
/// raises `Value`, and `MeshSize::Unbounded` refines nothing by size.
#[test]
fn exact_mesh_size_bounds_and_unbounded_behavior() {
    let piece = [rect(0, 0, 10, 10)];
    let tiny = MeshSize::Dyadic {
        num: std::num::NonZeroU64::new(1).expect("nonzero"),
        shift: 200,
    };
    assert!(matches!(
        meshed(&piece, tiny, 3.0, &[], MOST_CELLS),
        Err(Raised::Overflow(_))
    ));
    assert!(matches!(
        meshed(&piece, MeshSize::UNIT, f64::NAN, &[], MOST_CELLS),
        Err(Raised::Value(_))
    ));
    let unbounded = meshed(&piece, MeshSize::Unbounded, 3.0, &[], MOST_CELLS).expect("unbounded");
    assert_eq!(unbounded.cells, vec![[0.0, 0.0, 10.0, 10.0]]);
}

/// Counts past the bounds are refused before anything is allocated: quadtree
/// nodes, strip cell bounds, and cell counts.
#[test]
fn counts_past_the_bounds_raise_a_memory_error() {
    fn memory<T>(found: Result<T, Raised>) -> bool {
        matches!(found, Err(Raised::Memory(_)))
    }
    assert!(memory(meshed(
        &[rect(0, 0, 1 << 40, 10)],
        MeshSize::UNIT,
        3.0,
        &[],
        MOST_CELLS
    )));
    let grid = meshed(
        &[rect(0, 0, 1 << 15, 1 << 16)],
        MeshSize::UNIT,
        3.0,
        &[],
        MOST_CELLS,
    );
    assert!(memory(grid));
    let tall = meshed(
        &[rect(0, 0, 1, 1_000_000_000)],
        MeshSize::Unbounded,
        3.0,
        &[],
        MOST_CELLS,
    );
    assert!(memory(tall));
    // The cells left to the cell's other nets bound each mesh.
    let few = meshed(&[rect(0, 0, 1000, 100)], MeshSize::Unbounded, 3.0, &[], 3);
    assert!(memory(few));
    assert!(meshed(&[rect(0, 0, 1000, 100)], MeshSize::Unbounded, 3.0, &[], 4).is_ok());
}

/// A negative aspect, which no caller passes and of which the Python made
/// blocks of no cells, is refused.
#[test]
fn a_negative_aspect_is_refused() {
    let found = meshed(
        &[rect(0, 0, 1000, 100)],
        MeshSize::int(1_000_000_000_000),
        -1.0,
        &[],
        MOST_CELLS,
    );
    assert!(matches!(found, Err(Raised::Value(_))));
}

/// Standalone `meshed` refuses world-`f64` collapsed cell edges past `2^53`
/// with `Overflow`, while electrical `networks` stays in exact piece-local
/// coordinates and builds identically to the origin-translated wire.
#[test]
fn a_piece_of_no_cell_raises_an_index_error() {
    let at = 1i64 << 60;
    let standalone = meshed(
        &[rect(at, 0, at + 4, 1000)],
        MeshSize::int(1_000_000_000),
        MESH_ASPECT,
        &[],
        MOST_CELLS,
    );
    assert!(
        matches!(standalone, Err(Raised::Overflow(ref msg)) if msg.contains("fall or collapse")),
        "{standalone:?}"
    );
    let shifted = networks(
        &cell(
            vec![shape("m1", rect(at, 0, at + 4, 1000), "a")],
            Vec::new(),
        ),
        &rules(),
        MeshSize::int(1_000_000_000),
        MESH_ASPECT,
        None,
    )
    .expect("exact piece-local network succeeds at 2^60");
    let origin = networks(
        &cell(vec![shape("m1", rect(0, 0, 4, 1000), "a")], Vec::new()),
        &rules(),
        MeshSize::int(1_000_000_000),
        MESH_ASPECT,
        None,
    )
    .expect("origin network");
    assert_eq!(shifted[0].a, origin[0].a);
    assert_eq!(shifted[0].b, origin[0].b);
    assert_eq!(shifted[0].face_factor, origin[0].face_factor);
    assert_eq!(shifted[0].sections.len(), origin[0].sections.len());
}

/// A cut grown by its space past 64 bits raises `Rect.grown`'s
/// OverflowError, where the crate had used it ungrown.
#[test]
fn a_cut_grown_past_64_bits_raises_as_rect_grown_did() {
    let top = i64::MAX - 10;
    let found = networks(
        &cell(
            vec![
                shape("m1", rect(top - 1000, 0, top, 1000), "a"),
                shape("m2", rect(top - 1000, 0, top, 1000), "a"),
                shape("via", rect(top - 100, 0, top, 100), "a"),
            ],
            Vec::new(),
        ),
        &rules(),
        MeshSize::int(1_000_000_000),
        MESH_ASPECT,
        None,
    );
    assert_eq!(
        found.map(|_| ()),
        Err(Raised::Overflow(PAST_64_BITS.to_string()))
    );
}

/// Exact doubled-integer pin lookup near `i64::MAX` keeps valid pin exits
/// strictly within 64-bit bounds without spurious float rounding overflow,
/// while an explicit doubled coordinate past `i64::MAX` still raises `Overflow`.
#[test]
fn a_pin_s_end_past_64_bits_raises_as_rect_did() {
    let (x0, x1) = (i64::MAX - 4096, i64::MAX);
    let pin = Pin {
        net: "a".into(),
        layer: "m1".into(),
        rect: rect(x0, 0, x1, 2),
    };
    let c = cell(vec![shape("m1", rect(x0, 0, x1, 4096), "a")], vec![pin]);
    let found = networks(
        &c,
        &rules(),
        MeshSize::int(1_000_000_000),
        MESH_ASPECT,
        None,
    )
    .expect("exact pin lookup succeeds");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].pins.len(), 1);

    let region_of = regions(&c.shapes);
    let implants = Index::default();
    let mut cells_left = MOST_CELLS;
    let mut diag_budget = DiagonalBudget::default();
    let test_rules = rules();
    let builder = Builder::new(
        "a",
        &c,
        vec![0],
        &region_of,
        c.pins.iter().collect(),
        &test_rules,
        &implants,
        MeshSize::int(1_000_000_000),
        MESH_ASPECT,
        Vec::new(),
        LayerSections::CurrentDensity(1.0),
        None,
        &mut cells_left,
        &mut diag_budget,
    )
    .expect("builder");
    let mut visits = MOST_ENTRIES;
    assert_eq!(
        builder.at_exact_in_pieces(
            "m1",
            &[0],
            2 * i128::from(i64::MAX),
            2,
            1,
            MOST_ENTRIES,
            &mut visits,
        ),
        Err(Raised::Overflow(
            "9223372036854775808: an edge past the 64 bits that a Rect holds".to_string()
        ))
    );
}

/// The BVH-backed `Index` refuses insertions past its build-step bound before
/// mutating, indexes many `1 mm × 1 mm` boxes without bucket blowup, stays
/// invariant under 1 nm translation across `2000 nm` boundaries, and matches
/// brute-force closed-box intersection and metered strict-overlap queries.
#[test]
fn the_index_is_bounded_and_finds_the_same_either_way() {
    // 1. Cap enforced before mutation; cached BVH invalidates when a new
    //    rectangle is inserted after an earlier query.
    let mut capped = Index::with_limit(exact::symmetric_bvh_build_steps(2));
    capped.add(1, &rect(0, 0, 10, 10)).expect("first");
    assert_eq!(capped.near(&rect(0, 0, 20_000, 20_000)), vec![1]);
    capped
        .add(2, &rect(10_000, 10_000, 10_010, 10_010))
        .expect("second");
    assert_eq!(capped.near(&rect(0, 0, 20_000, 20_000)), vec![1, 2]);
    assert_eq!(capped.near(&rect(0, 0, 3000, 3000)), vec![1]);
    assert!(matches!(
        capped.add(3, &rect(20_000, 20_000, 20_010, 20_010)),
        Err(Raised::Memory(_))
    ));
    assert_eq!(capped.len(), 2);

    // 2. 100 boxes of `1 mm × 1 mm` (`1_000_000 × 1_000_000 nm`) succeed
    //    cleanly (legacy 2000 nm buckets tripped `MOST_ENTRIES` at 67 boxes)
    //    and huge query rectangles return every overlapping entry sorted.
    let mut wide = Index::default();
    let mm = 1_000_000i64;
    for i in 0..100usize {
        let x0 = (i as i64) * (mm + 1_000);
        wide.add(i, &rect(x0, 0, x0 + mm, mm)).expect("1 mm box");
    }
    assert_eq!(wide.len(), 100);
    let huge = rect(0, 0, 1 << 40, 1 << 40);
    assert_eq!(wide.near(&huge), (0..100).collect::<Vec<usize>>());
    assert_eq!(wide.near(&rect(mm, 0, mm + 500, mm)), vec![0]);

    // 3. 1 nm translation invariance across a 2000 nm boundary and exact
    //    parity with brute-force closed-box intersection.
    let boxes = [
        rect(1990, 0, 1999, 10),
        rect(1999, 0, 2000, 10),
        rect(2000, 0, 2010, 10),
        rect(2001, 0, 2011, 10),
        rect(1999, 0, 2000, 10),
    ];
    let query = rect(1999, 2, 2000, 8);
    let mut base_idx = Index::default();
    let mut shifted_idx = Index::default();
    for (i, &b) in boxes.iter().enumerate() {
        base_idx.add(i, &b).expect("base");
        let s = rect(b.x0 + 1, b.y0 + 1, b.x1 + 1, b.y1 + 1);
        shifted_idx.add(i, &s).expect("shifted");
    }
    let expected: Vec<usize> = boxes
        .iter()
        .enumerate()
        .filter(|(_, b)| {
            b.x0 <= query.x1 && query.x0 <= b.x1 && b.y0 <= query.y1 && query.y0 <= b.y1
        })
        .map(|(i, _)| i)
        .collect();
    assert_eq!(base_idx.near(&query), expected);
    assert_eq!(
        shifted_idx.near(&rect(
            query.x0 + 1,
            query.y0 + 1,
            query.x1 + 1,
            query.y1 + 1
        )),
        expected
    );

    // 4. Budgeted strict-overlap query meters level-atomic BFS visits upfront,
    //    excludes edge-only touches (`boxes[0]` and `boxes[2]`), and uses
    //    identical visit counts under X reflection and 90° rotation.
    let mut strict_hits = Vec::new();
    let mut visits = 100usize;
    assert!(base_idx.collect_overlapping_budgeted(&query, &mut strict_hits, &mut visits));
    strict_hits.sort_unstable();
    assert_eq!(strict_hits, vec![1, 4]);
    let spent = 100 - visits;
    let mut tight_out = Vec::new();
    let mut tight_v = spent - 1;
    assert!(!base_idx.collect_overlapping_budgeted(&query, &mut tight_out, &mut tight_v));
    assert_eq!(tight_v, 0);

    let reflect_x = |r: &Rect| rect(-r.x1, r.y0, -r.x0, r.y1);
    let rot90 = |r: &Rect| rect(-r.y1, r.x0, -r.y0, r.x1);
    for transform in [reflect_x as fn(&Rect) -> Rect, rot90 as fn(&Rect) -> Rect] {
        let mut xform_idx = Index::default();
        for (i, b) in boxes.iter().enumerate() {
            xform_idx.add(i, &transform(b)).expect("transformed");
        }
        let xq = transform(&query);
        let mut xhits = Vec::new();
        let mut xv = 100usize;
        assert!(xform_idx.collect_overlapping_budgeted(&xq, &mut xhits, &mut xv));
        xhits.sort_unstable();
        assert_eq!(xhits, vec![1, 4]);
        assert_eq!(100 - xv, spent);
        let mut xtight = Vec::new();
        let mut xtv = spent - 1;
        assert!(!xform_idx.collect_overlapping_budgeted(&xq, &mut xtight, &mut xtv));
        assert_eq!(xtv, 0);
    }

    // 5. Zero-width queries enclosed by an indexed rectangle preserve
    //    `Rect::overlaps` semantics (e.g. degenerate contacts passed via Rust).
    let zero_w = Rect {
        x0: 1995,
        y0: 2,
        x1: 1995,
        y1: 8,
    };
    assert!(boxes[0].overlaps(&zero_w));
    let mut zw_hits = Vec::new();
    let mut zw_v = 100usize;
    assert!(base_idx.collect_overlapping_budgeted(&zero_w, &mut zw_hits, &mut zw_v));
    assert_eq!(zw_hits, vec![0]);
}

/// A cut's side on a layer that has no cell under it raises the Python's
/// AssertionError, in its words. No cell reaches it through `networks`:
/// a cut whose rectangle rounds to nothing makes a grid rectangle of one
/// side nought first, which `math.ceil` refuses.
#[test]
fn a_cut_on_no_layer_raises_the_python_s_assertion() {
    let cell = cell(
        vec![
            shape("m1", rect(0, 0, 1000, 400), "a"),
            shape("via", rect(100, 70, 360, 330), "a"),
        ],
        Vec::new(),
    );
    let rules = rules();
    let region_of = regions(&cell.shapes);
    let implants = Index::default();
    let mut diagonal_budget = DiagonalBudget::default();
    let mut builder = Builder::new(
        "a",
        &cell,
        vec![0, 1],
        &region_of,
        Vec::new(),
        &rules,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
        Vec::new(),
        LayerSections::CurrentDensity(1.0),
        None,
        &mut MOST_CELLS.clone(),
        &mut diagonal_budget,
    )
    .expect("a builder");
    assert_eq!(
        builder.side("m2", &[1]),
        Err(Raised::Assertion(
            "a's cuts at (0.1, 0.07)-(0.36, 0.33) um are on no m2".to_string()
        ))
    );
}

/// The bytes that the tests' program has allocated and not freed, and the
/// most since `peak_of` last started counting.
static LIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The system's allocator, counting.
struct Counting;

// SAFETY: every call is the system allocator's, as given; the counts are
// only read.
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        use std::sync::atomic::Ordering::Relaxed;
        // SAFETY: the caller's layout, passed on.
        let found = unsafe { std::alloc::System.alloc(layout) };
        if !found.is_null() {
            let now = LIVE.fetch_add(layout.size(), Relaxed) + layout.size();
            PEAK.fetch_max(now, Relaxed);
        }
        found
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: std::alloc::Layout) {
        // SAFETY: the caller's pointer and layout, passed on.
        unsafe { std::alloc::System.dealloc(at, layout) };
        LIVE.fetch_sub(layout.size(), std::sync::atomic::Ordering::Relaxed);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The most bytes that `f` held at once beyond what was held before it.
/// The tests run on one thread, so only `f` allocates meanwhile.
pub(crate) fn peak_of<T>(f: impl FnOnce() -> T) -> (T, usize) {
    use std::sync::atomic::Ordering::Relaxed;
    let before = LIVE.load(Relaxed);
    PEAK.store(before, Relaxed);
    let found = f();
    (found, PEAK.load(Relaxed) - before)
}

/// Each count is refused before what it counts is made: huge strip bounds and
/// extreme aspect splits refuse without allocating large buffers.
#[test]
fn a_count_is_refused_before_what_it_counts_is_allocated() {
    let (grid, held) = peak_of(|| {
        meshed(
            &[rect(0, 0, 1 << 25, 33)],
            MeshSize::UNIT,
            3.0,
            &[],
            MOST_CELLS,
        )
    });
    assert!(matches!(grid, Err(Raised::Memory(_))), "{grid:?}");
    assert!(held < 64 << 10, "{held} bytes");
    let (tall, held) = peak_of(|| {
        meshed(
            &[rect(0, 0, 1, 1_000_000_000)],
            MeshSize::Unbounded,
            3.0,
            &[],
            MOST_CELLS,
        )
    });
    assert!(matches!(tall, Err(Raised::Memory(_))), "{tall:?}");
    assert!(held < 64 << 10, "{held} bytes");
    let (long, held) = peak_of(|| {
        meshed(
            &[rect(0, 0, 1 << 40, 10)],
            MeshSize::UNIT,
            3.0,
            &[],
            MOST_CELLS,
        )
    });
    assert!(matches!(long, Err(Raised::Memory(_))), "{long:?}");
    assert!(held < 64 << 10, "{held} bytes");
    // A mesh that passes holds what it makes.
    let (fine, held) = peak_of(|| {
        meshed(
            &[rect(0, 0, 100_000, 20)],
            MeshSize::int(10),
            3.0,
            &[],
            MOST_CELLS,
        )
    });
    let n_cells = fine.expect("meshed").cells.len();
    assert!(n_cells >= 10_000, "expected >= 10_000 cells, got {n_cells}");
    assert!(held > n_cells * 32, "{held} bytes");
}

/// A negative aspect's refusal comes after an exact cell-size headroom
/// overflow.
#[test]
fn the_size_s_errors_come_before_a_negative_aspect_s() {
    let piece = [rect(0, 0, 1000, 100)];
    let tiny = MeshSize::Dyadic {
        num: std::num::NonZeroU64::new(1).expect("nonzero"),
        shift: 200,
    };
    assert!(matches!(
        meshed(&piece, tiny, -1.0, &[], MOST_CELLS),
        Err(Raised::Overflow(_))
    ));
    assert!(matches!(
        meshed(&piece, MeshSize::int(1_000_000_000_000), -1.0, &[], MOST_CELLS),
        Err(Raised::Value(words)) if words.contains("aspect")
    ));
}

/// Many disjoint rectangular pieces with pins on
/// one layer must not perform quadratic per-piece obstacle scans when no piece
/// has opposing concave corners, and lazy layer obstacle indexing must charge
/// its shared `DiagonalBudget` when a prunable corner queries obstacles.
#[test]
fn many_disjoint_pinned_pieces_avoid_quadratic_obstacle_scans() {
    let count = 20_000i64;
    let mut shapes = Vec::with_capacity(count as usize);
    let mut pins = Vec::with_capacity(count as usize);
    for k in 0..count {
        let r = rect(k * 4000, 0, k * 4000 + 100, 100);
        shapes.push(shape("m1", r, "a"));
        pins.push(Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: r,
        });
    }
    let test_cell = cell(shapes, pins);
    let r = rules();
    let nets = networks(&test_cell, &r, MESH_SIZE, MESH_ASPECT, None).expect("networks");
    assert_eq!(nets.len(), 1);
    assert!(nets[0].sections.is_empty());

    // When a piece has a prunable diagonal (west overhang 300 nm <= hypot(600, 200)),
    // lazy obstacle indexing must charge `DiagonalBudget` before collecting and
    // building the layer BVH.
    let mut l_shapes = vec![
        shape("m1", rect(0, 0, 1000, 300), "a"),
        shape("m1", rect(400, 100, 1200, 1200), "a"),
    ];
    let mut l_pins = Vec::with_capacity(2000);
    for k in 1..=2000i64 {
        let r = rect(k * 4000, 0, k * 4000 + 100, 100);
        l_shapes.push(shape("m1", r, "a"));
        l_pins.push(Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: r,
        });
    }
    let l_cell = cell(l_shapes, l_pins);
    let region_of = regions(&l_cell.shapes);
    let implants = Index::default();
    let mut tight = DiagonalBudget {
        steps_left: 500,
        ..DiagonalBudget::default()
    };
    let res = Builder::new(
        "a",
        &l_cell,
        (0..l_cell.shapes.len()).collect(),
        &region_of,
        l_cell.pins.iter().collect(),
        &r,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
        Vec::new(),
        LayerSections::CurrentDensity(1.0),
        None,
        &mut MOST_CELLS.clone(),
        &mut tight,
    );
    assert!(
        matches!(res, Err(Raised::Memory(ref msg)) if msg.contains("steps")),
        "expected tight budget to refuse lazy layer obstacle indexing"
    );
}

/// Post-cut sound KCL pruning rules (single-node inlet, stacked-cut wire pad,
/// and orthogonal split on a tapped rail with centerline contacts) prune
/// guaranteed-dominated diagonals while keeping a pad diagonal separating two
/// opposite-side vias.
#[test]
fn sound_post_cut_pruning_rules_match_kcl_bounds() {
    let diag_spans = |shapes: Vec<Shape>| -> Vec<Span> {
        let nets = networks(
            &cell(shapes, Vec::new()),
            &rules(),
            MeshSize::UNIT,
            3.0,
            None,
        )
        .expect("networks");
        nets[0]
            .sections
            .iter()
            .filter(|s| s.layer == "m1")
            .map(|s| s.span)
            .filter(|s| matches!(s, Span::Diagonal { .. }))
            .collect()
    };

    // 1. Single-via dead-end pad on a straight 140 nm wire (Rule 1).
    let single_via_pad = vec![
        shape("m1", rect(0, 60, 2000, 200), "a"),
        shape("m1", rect(700, 0, 1300, 260), "a"),
        shape("via", rect(925, 55, 1075, 205), "a"),
        shape("m2", rect(700, 0, 1300, 260), "a"),
    ];
    assert_eq!(diag_spans(single_via_pad), Vec::new());

    // 2. Stacked multi-cut pad on a straight 140 nm vertical wire: because the
    // vias inject current inside [400, 2600], no source-free subset `R`
    // separates the diagonal from the 140 nm necks, so conservative `±∂_G(R)`
    // pruning keeps the two diagonals safely.
    let mut stacked_pad = vec![
        shape("m1", rect(60, 0, 200, 3000), "a"),
        shape("m1", rect(0, 400, 260, 2600), "a"),
        shape("m2", rect(0, 400, 260, 2600), "a"),
    ];
    for k in 0..4 {
        let y0 = 500 + k * 500;
        stacked_pad.push(shape("via", rect(45, y0, 215, y0 + 170), "a"));
    }
    assert_eq!(
        diag_spans(stacked_pad),
        vec![
            Span::Diagonal {
                x0: 60,
                y0: 400,
                x1: 200,
                y1: 2600,
            },
            Span::Diagonal {
                x0: 60,
                y0: 2600,
                x1: 200,
                y1: 400,
            },
        ]
    );

    // 3. Tapped horizontal rail: when all taps are dead ends with cuts only at
    // the rail's far ends (outside the diagonal's region), exact `±∂_G(R)`
    // prunes diagonals bounded by the narrower 1500 nm rail cross-sections;
    // when interior vias inject current between opposite taps, conservative
    // single-subset `±∂_G(R)` keeps those diagonals safely.
    let mut cut_free_tapped = vec![
        shape("m1", rect(0, 0, 4000, 1500), "a"),
        shape("m1", rect(1000, 1500, 1200, 2500), "a"),
        shape("m1", rect(2600, -1000, 2800, 0), "a"),
        shape("via", rect(100, 665, 270, 835), "a"),
        shape("via", rect(3700, 665, 3870, 835), "a"),
        shape("m2", rect(0, 0, 4000, 1500), "a"),
    ];
    assert_eq!(diag_spans(cut_free_tapped.split_off(0)), Vec::new());

    // 4. Pad with two opposite-side cuts overlapping a tall bar (every vertical
    // cut between the cuts spans the 10 um tall bar, so no orthogonal cutset
    // bounds the 671 nm diagonal): diagonal MUST be kept.
    let two_side_pad = vec![
        shape("m1", rect(0, -5000, 300, 5000), "a"),
        shape("m1", rect(-300, -300, 600, 300), "a"),
        shape("via", rect(-250, -200, 50, 200), "a"),
        shape("via", rect(250, -200, 550, 200), "a"),
        shape("m2", rect(-300, -300, 600, 300), "a"),
    ];
    assert!(
        !diag_spans(two_side_pad).is_empty(),
        "opposite-side cuts across a tall bar must keep their diagonal"
    );
}

/// `networks_without_sections` and `meshed_with_sections(..., false)` leave
/// cross-sections empty while matching `networks` / `meshed` bit for bit on
/// every other field (nodes, edges, cuts, layers, face factors, pins,
/// contacts, and shapes), including narrow corners.
#[test]
fn networks_without_sections_matches_full_networks_bit_for_bit() {
    let rects = [
        rect(0, 0, 2000, 400),
        rect(1600, 0, 2000, 1400),
        rect(600, 300, 1200, 900),
    ];
    let cuts = [rect(100, 100, 200, 200), rect(1700, 1100, 1800, 1200)];
    let full_mesh = meshed(&rects, MeshSize::int(250), 3.0, &cuts, MOST_CELLS).expect("full mesh");
    let no_sec_mesh =
        mesh::meshed_with_sections(&rects, MeshSize::int(250), 3.0, &cuts, MOST_CELLS, false)
            .expect("mesh");
    assert!(!full_mesh.sections.is_empty());
    assert!(no_sec_mesh.sections.is_empty());
    assert_eq!(no_sec_mesh.origin, full_mesh.origin);
    assert_eq!(no_sec_mesh.cells, full_mesh.cells);
    assert_eq!(no_sec_mesh.a, full_mesh.a);
    assert_eq!(no_sec_mesh.b, full_mesh.b);
    assert_eq!(
        no_sec_mesh
            .factor
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        full_mesh
            .factor
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>()
    );

    let test_cell = Cell {
        shapes: vec![
            shape("diff", rect(0, 0, 600, 400), "a"),
            shape("nplus", rect(-100, -100, 700, 500), ""),
            shape("contact", rect(100, 100, 200, 200), "a"),
            shape("m1", rect(0, 0, 1500, 400), "a"),
            shape("m1", rect(1200, 0, 1500, 1200), "a"),
            shape("via", rect(1250, 950, 1350, 1050), "a"),
            shape("m2", rect(1000, 800, 2400, 1200), "a"),
        ],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m2".into(),
            rect: rect(2200, 800, 2400, 1200),
        }],
        faces: vec![Face {
            key: 77,
            plate: 6,
            layer: "m2".into(),
            rect: rect(1100, 850, 1900, 1150),
        }],
    };
    let r = rules();
    let full = networks(&test_cell, &r, MESH_SIZE, MESH_ASPECT, None).expect("full");
    let no_sec =
        networks_without_sections(&test_cell, &r, MESH_SIZE, MESH_ASPECT, None).expect("no_sec");
    assert_eq!(full.len(), 1);
    assert_eq!(no_sec.len(), 1);
    assert!(!full[0].sections.is_empty());
    assert!(!full[0].rows.is_empty());
    assert!(!full[0].columns.is_empty());
    assert!(!full[0].signs.is_empty());
    assert!(no_sec[0].sections.is_empty());
    assert!(no_sec[0].rows.is_empty());
    assert!(no_sec[0].columns.is_empty());
    assert!(no_sec[0].signs.is_empty());
    assert!(no_sec[0].section_ends.is_empty());

    let mut stripped = full[0].clone();
    stripped.sections.clear();
    stripped.rows.clear();
    stripped.columns.clear();
    stripped.signs.clear();
    stripped.section_ends.clear();
    assert_eq!(no_sec[0], stripped);
    assert_eq!(
        no_sec[0]
            .face_factor
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>(),
        full[0]
            .face_factor
            .iter()
            .map(|v| v.to_bits())
            .collect::<Vec<_>>()
    );

    // Narrow corners mesh cleanly without sections too, matching `networks`
    // on every non-section field.
    let corner_cell = cell(
        vec![
            shape("m1", rect(0, 0, 1000, 1000), "a"),
            shape("m1", rect(990, 990, 2000, 2000), "a"),
        ],
        Vec::new(),
    );
    let corner_full = networks(&corner_cell, &r, MESH_SIZE, MESH_ASPECT, None).expect("full");
    let corner_no_sec =
        networks_without_sections(&corner_cell, &r, MESH_SIZE, MESH_ASPECT, None).expect("no_sec");
    assert!(corner_no_sec[0].sections.is_empty());
    let mut corner_stripped = corner_full[0].clone();
    corner_stripped.sections.clear();
    corner_stripped.rows.clear();
    corner_stripped.columns.clear();
    corner_stripped.signs.clear();
    corner_stripped.section_ends.clear();
    assert_eq!(corner_no_sec[0], corner_stripped);
}

/// `Builder::build` must charge `diagonal_budget`
/// for remapping/sorting poly diagonal boundary ends (`map_end`) and sorting
/// diagonal sections across pieces.
#[test]
fn builder_budgets_poly_end_remapping_and_diagonal_sorting() {
    let mut shapes = Vec::new();
    for p in 0..16i64 {
        let ox = p * 500;
        shapes.push(shape("poly", rect(ox, 0, ox + 100, 100), "a"));
        shapes.push(shape("poly", rect(ox + 50, 50, ox + 150, 150), "a"));
    }
    let cell = Cell {
        shapes,
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let mut poly_rules = rules();
    poly_rules.wires.push("poly".into());
    poly_rules.min_width_nm.insert("poly".into(), 10);
    let region_of = regions(&cell.shapes);
    let implants = Index::default();
    let members: Vec<usize> = (0..cell.shapes.len()).collect();

    // First run with full budget to observe the exact `Builder::build` spend.
    let mut cells_left = MOST_CELLS;
    let mut new_budget = DiagonalBudget::default();
    let builder = Builder::new(
        "a",
        &cell,
        members.clone(),
        &region_of,
        Vec::new(),
        &poly_rules,
        &implants,
        MeshSize::int(5),
        3.0,
        Vec::new(),
        LayerSections::KeepAllDiagonals,
        None,
        &mut cells_left,
        &mut new_budget,
    )
    .expect("builder new");
    let mut build_budget = DiagonalBudget::default();
    let net = builder
        .build(&mut build_budget)
        .expect("builder build full budget");
    let build_spent = MOST_DIAGONAL_STEPS - build_budget.steps_left;
    let diag_count = net
        .sections
        .iter()
        .filter(|s| matches!(s.span, Span::Diagonal { .. }))
        .count();
    // On `poly`, tied diagonal variants `{D_L, D_H}` are both emitted (2 per corner),
    // and every orthogonal and diagonal poly cross-section emits fixed-offset `section_ends`.
    assert_eq!(diag_count, 32);
    assert_eq!(net.section_ends.len(), net.sections.len());

    // Measure how much `finalize_diagonals` alone spends so we prove `Builder::build`
    // spends strictly MORE than finalization (for `map_end` + diagonal sorting).
    let mut cells_left2 = MOST_CELLS;
    let mut new_budget2 = DiagonalBudget::default();
    let builder2 = Builder::new(
        "a",
        &cell,
        members.clone(),
        &region_of,
        Vec::new(),
        &poly_rules,
        &implants,
        MeshSize::int(5),
        3.0,
        Vec::new(),
        LayerSections::KeepAllDiagonals,
        None,
        &mut cells_left2,
        &mut new_budget2,
    )
    .expect("builder2 new");
    let mut tight_budget = DiagonalBudget {
        steps_left: build_spent - 1,
        ..DiagonalBudget::default()
    };
    let err = builder2.build(&mut tight_budget);
    assert!(
        matches!(err, Err(Raised::Memory(_))),
        "expected MemoryError at build_spent - 1 ({}), got {err:?}",
        build_spent - 1
    );
    // Exact `build_spent` must succeed deterministically.
    let mut cells_left3 = MOST_CELLS;
    let mut new_budget3 = DiagonalBudget::default();
    let builder3 = Builder::new(
        "a",
        &cell,
        members,
        &region_of,
        Vec::new(),
        &poly_rules,
        &implants,
        MeshSize::int(5),
        3.0,
        Vec::new(),
        LayerSections::KeepAllDiagonals,
        None,
        &mut cells_left3,
        &mut new_budget3,
    )
    .expect("builder3 new");
    let mut exact_budget = DiagonalBudget {
        steps_left: build_spent,
        ..DiagonalBudget::default()
    };
    let net_exact = builder3
        .build(&mut exact_budget)
        .expect("exact build_spent must succeed");
    assert_eq!(net_exact.sections.len(), net.sections.len());
    assert_eq!(exact_budget.steps_left, 0);
}

/// When a wire layer has no configured
/// `min_width_nm` at or past `2^53` nm, fallback mesh sizing must derive from
/// the canonical union's feature width so adding a buried rectangle or
/// splitting a rectangle never shrinks `least` to a sub-ULP step and causes
/// `Overflow` at finite aspect.
#[test]
fn fallback_min_width_past_2_to_53_is_invariant_to_buried_and_split_rects() {
    let b: i64 = 1_i64 << 53;
    let mut no_min_rules = rules();
    no_min_rules.min_width_nm.clear();

    let run_net = |rects: &[Rect]| -> Network {
        let c = cell(
            rects.iter().map(|&r| shape("m1", r, "a")).collect(),
            Vec::new(),
        );
        let mut nets = networks(&c, &no_min_rules, MeshSize::UNIT, 3.0, None)
            .expect("networks should succeed");
        assert_eq!(nets.len(), 1);
        nets.pop().expect("one network")
    };

    let base = [rect(b, 0, b + 8, 8), rect(b + 4, 4, b + 12, 12)];
    let buried_odd = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 12, 12),
        rect(b + 1, 1, b + 3, 2),
    ];
    let buried_even = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 12, 12),
        rect(b + 2, 1, b + 4, 2),
    ];
    let split = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 5, 12),
        rect(b + 5, 4, b + 12, 12),
    ];

    let net_base = run_net(&base);
    for (label, variant) in [
        ("buried_odd", buried_odd.as_slice()),
        ("buried_even", buried_even.as_slice()),
        ("split", split.as_slice()),
    ] {
        let net = run_net(variant);
        assert_eq!(net.a, net_base.a, "{label}: edges a differ");
        assert_eq!(net.b, net_base.b, "{label}: edges b differ");
        assert_eq!(net.sections, net_base.sections, "{label}: sections differ");
    }

    // Thin 1 nm vertical overlap between two 8x8 nm arms must still keep the
    // 8 nm canonical feature width (not shrink to the 1 nm overlap strip).
    let thin_base = [rect(b, 0, b + 8, 8), rect(b + 4, 7, b + 12, 15)];
    let thin_buried = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 7, b + 12, 15),
        rect(b + 1, 1, b + 3, 2),
    ];
    let net_thin_base = run_net(&thin_base);
    let net_thin_buried = run_net(&thin_buried);
    assert_eq!(net_thin_buried.a, net_thin_base.a);
    assert_eq!(net_thin_buried.b, net_thin_base.b);
    assert_eq!(net_thin_buried.sections, net_thin_base.sections);
}

/// End-to-end `networks` checks for sparse L-rail, sparse inverted-L rail,
/// and sparse 9,000-step corridor layouts (companion to `mesh/visibility_tests.rs`).
#[test]
fn sparse_l_rail_and_corridor_networks_build_cleanly() {
    let mut l_rail = Vec::with_capacity(8_202);
    l_rail.push(shape("m1", rect(0, 0, 820_200, 100), "a"));
    l_rail.push(shape("m1", rect(0, 100, 100, 820_200), "a"));
    for t in (200..=820_000i64).step_by(200) {
        l_rail.push(shape("m1", rect(t, 100, t + 100, 200), "a"));
        l_rail.push(shape("m1", rect(100, t, 200, t + 100), "a"));
    }
    let built_l = networks(
        &cell(l_rail, Vec::new()),
        &rules(),
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("sparse L-rail networks");
    assert_eq!(built_l.len(), 1);
    assert_eq!(built_l[0].nodes, 24_603);
    assert!(
        built_l[0]
            .sections
            .iter()
            .all(|s| !matches!(s.span, Span::Diagonal { .. }))
    );

    let n = 500i64;
    let v = 200 * n + 200;
    let mut inv_l = Vec::with_capacity((2 * n + 3) as usize);
    inv_l.push(shape("m1", rect(0, v, v + 100, v + 100), "a"));
    inv_l.push(shape("m1", rect(v, 0, v + 100, v), "a"));
    for k in 1..=n {
        let t = 200 * k;
        inv_l.push(shape("m1", rect(t, v + 100, t + 100, v + 200), "a"));
        inv_l.push(shape("m1", rect(v + 100, t, v + 200, t + 100), "a"));
    }
    let built_inv = networks(
        &cell(inv_l, Vec::new()),
        &rules(),
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("n=500 networks");
    assert_eq!(built_inv.len(), 1);
    assert_eq!(built_inv[0].nodes, 3_005);
    assert!(
        built_inv[0]
            .sections
            .iter()
            .all(|s| !matches!(s.span, Span::Diagonal { .. }))
    );

    let mut corridor = Vec::with_capacity(18_003);
    for k in 0..9_000i64 {
        corridor.push(shape("m1", rect(0, 200 * k, 300, 200 * k + 100), "a"));
        corridor.push(shape(
            "m1",
            rect(-100, 200 * k + 100, 300, 200 * k + 200),
            "a",
        ));
    }
    let y = 1_800_000i64;
    corridor.push(shape("m1", rect(200, y, 300, y + 100), "a"));
    corridor.push(shape("m1", rect(0, y + 100, 300, y + 200), "a"));
    corridor.push(shape("m1", rect(0, y + 200, 100, y + 300), "a"));
    let built_corridor = networks(
        &cell(corridor, Vec::new()),
        &rules(),
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("corridor networks");
    assert_eq!(built_corridor.len(), 1);
    assert_eq!(built_corridor[0].nodes, 72_010);
    assert!(
        built_corridor[0]
            .sections
            .iter()
            .all(|s| !matches!(s.span, Span::Diagonal { .. }))
    );
}

/// End-to-end `networks` and `networks_without_sections` checks with unset
/// `min_width_nm` for 400 nested redundant rectangles and the 3,800-tooth comb
/// past `2^53` nm (companion to `mesh/union_sweep_tests.rs`).
#[test]
fn nested_and_comb_past_2_to_53_networks_match_without_sections() {
    let b: i64 = 1_i64 << 53;
    let mut no_min_rules = rules();
    no_min_rules.min_width_nm.clear();

    let nested: Vec<Shape> = (0..400i64)
        .map(|k| shape("m1", rect(b + k, k, b + 800 - k, 800 - k), "a"))
        .collect();
    let nested_cell = cell(nested, Vec::new());
    let without = networks_without_sections(&nested_cell, &no_min_rules, MeshSize::UNIT, 3.0, None)
        .expect("networks_without_sections on 400 nested rects");
    let with = networks(&nested_cell, &no_min_rules, MeshSize::UNIT, 3.0, None)
        .expect("networks on 400 nested rects");
    assert_eq!(without.len(), 1);
    assert_eq!(with.len(), 1);
    assert_eq!(without[0].a, with[0].a);
    assert_eq!(without[0].b, with[0].b);

    let teeth = 3_800i64;
    let tooth_h = 10_000i64;
    let mut bare_comb = Vec::with_capacity(teeth as usize + 1);
    bare_comb.push(shape("m1", rect(b, 0, b + 8 * teeth - 4, 4), "a"));
    for t in 0..teeth {
        bare_comb.push(shape(
            "m1",
            rect(b + 8 * t, 4, b + 8 * t + 4, 4 + tooth_h),
            "a",
        ));
    }
    let mut buried_comb = bare_comb.clone();
    for k in 0..3_000i64 {
        let y0 = 10 + 3 * k;
        buried_comb.push(shape("m1", rect(b + 1, y0, b + 3, y0 + 2), "a"));
    }
    let bare_cell = cell(bare_comb, Vec::new());
    let buried_cell = cell(buried_comb, Vec::new());
    let bare_net = networks(
        &bare_cell,
        &no_min_rules,
        MeshSize::int(100_000),
        f64::INFINITY,
        None,
    )
    .expect("bare comb networks");
    let buried_net = networks(
        &buried_cell,
        &no_min_rules,
        MeshSize::int(100_000),
        f64::INFINITY,
        None,
    )
    .expect("buried comb networks");
    let buried_no_sec = networks_without_sections(
        &buried_cell,
        &no_min_rules,
        MeshSize::int(100_000),
        f64::INFINITY,
        None,
    )
    .expect("buried comb networks_without_sections");
    assert_eq!(buried_net[0].a, bare_net[0].a);
    assert_eq!(buried_net[0].b, bare_net[0].b);
    assert_eq!(buried_net[0].sections, bare_net[0].sections);
    assert_eq!(buried_no_sec[0].a, bare_net[0].a);
    assert_eq!(buried_no_sec[0].b, bare_net[0].b);
}

/// Enriched `Raised::Memory` diagnostics include offending net, layer, piece
/// bounding box in um, shape/cut counts, relevant cell/leaf/entry/diagonal
/// counts, and top-3 `(net, layer)` contributors (descending cell count, then
/// `(net, layer)` tie-break) whenever a cumulative cell budget is exceeded.
#[test]
fn memory_diagnostics_include_piece_context_counts_and_top_contributors() {
    // Standalone `meshed` pre-allocation strip bound reports cell count, bbox, shape/cut counts.
    let Err(Raised::Memory(msg_x)) = meshed(
        &[rect(0, 0, 1 << 30, 100)],
        MeshSize::UNIT,
        3.0,
        &[],
        MOST_CELLS,
    ) else {
        panic!("expected x-span pre-allocation MemoryError");
    };
    assert!(
        msg_x.contains(&MOST_CELLS.to_string())
            && msg_x.contains("cells")
            && msg_x.contains(" um")
            && msg_x.contains("1 shapes, 0 cuts"),
        "{msg_x}"
    );
    let Err(Raised::Memory(msg_y)) = meshed(
        &[rect(0, 0, 100, 1 << 30)],
        MeshSize::UNIT,
        3.0,
        &[],
        MOST_CELLS,
    ) else {
        panic!("expected y-span pre-allocation MemoryError");
    };
    assert!(
        msg_y.contains(&MOST_CELLS.to_string())
            && msg_y.contains("cells")
            && msg_y.contains(" um")
            && msg_y.contains("1 shapes, 0 cuts"),
        "{msg_y}"
    );

    // Standalone `meshed` diagonal finalization refusal includes cell and leaf counts.
    // Concave corners (800, 500) and (1000, 100) form an unpruned diagonal of width sqrt(200^2+400^2) < 500.
    let narrow_corner = [rect(0, 0, 1000, 500), rect(800, 100, 1800, 600)];
    let corner_mesh = mesh_of(&narrow_corner, MeshSize::int(100), 3.0, &[]);
    let corner_cells = format!("{} cells across ", corner_mesh.cells.len());
    let mut zero_diag = DiagonalBudget::with_limits(
        MOST_RAW_DIAGONALS,
        0,
        MOST_DIAGONAL_FACES,
        MOST_DIAGONAL_STEPS,
    );
    let Err(Raised::Memory(msg_standalone_diag)) = mesh::meshed_with_sections_and_budget(
        &narrow_corner,
        MeshSize::int(100),
        3.0,
        &[],
        MOST_CELLS,
        true,
        &mut zero_diag,
    ) else {
        panic!("expected standalone diagonal finalization MemoryError");
    };
    assert!(
        msg_standalone_diag.contains("diagonal cross-sections")
            && msg_standalone_diag.contains("2 shapes, 0 cuts")
            && msg_standalone_diag.contains(&corner_cells)
            && msg_standalone_diag.contains("leaves"),
        "{msg_standalone_diag}"
    );

    // Standalone `meshed` cell cap refuses before allocating initial subrectangles
    // when the pre-allocation bound already exceeds `most`, and reports leaf count
    // once leaf subdivision passes `most` during final cell emission.
    let Err(Raised::Memory(msg_prealloc)) = meshed(
        &[rect(0, 0, 1000, 100)],
        MeshSize::Unbounded,
        3.0,
        &[rect(100, 10, 200, 90)],
        3,
    ) else {
        panic!("expected pre-allocation cell-cap MemoryError");
    };
    assert!(
        msg_prealloc.contains("more than 3 cells")
            && msg_prealloc.contains("(0, 0)-(1, 0.1) um")
            && msg_prealloc.contains("1 shapes, 1 cuts")
            && msg_prealloc.contains("pre-allocation strip bound"),
        "{msg_prealloc}"
    );
    let Err(Raised::Memory(msg_cells)) = meshed(
        &[rect(0, 0, 1000, 100)],
        MeshSize::Unbounded,
        3.0,
        &[rect(100, 10, 200, 90)],
        10,
    ) else {
        panic!("expected leaf-to-cell cell-cap MemoryError");
    };
    assert!(
        msg_cells.contains("more than 10 cells")
            && msg_cells.contains("(0, 0)-(1, 0.1) um")
            && msg_cells.contains("1 shapes, 1 cuts")
            && msg_cells.contains("9 leaves"),
        "{msg_cells}"
    );

    // Network-level cell-bound and MOST_ENTRIES enrich with net & layer.
    let mut unit_rules = rules();
    unit_rules.min_width_nm.insert("m1".into(), 1);
    let Err(Raised::Memory(net_cells)) = networks(
        &cell(
            vec![shape("m1", rect(0, 0, 1 << 30, 10), "bus")],
            Vec::new(),
        ),
        &unit_rules,
        MeshSize::UNIT,
        3.0,
        None,
    ) else {
        panic!("expected network cell-bound MemoryError");
    };
    assert!(
        net_cells.contains("net bus, layer m1")
            && net_cells.contains(&MOST_CELLS.to_string())
            && net_cells.contains("1 shapes, 0 cuts"),
        "{net_cells}"
    );

    let Err(Raised::Memory(net_entries)) = networks(
        &cell(
            vec![shape("m1", rect(0, 0, 1 << 40, 1 << 40), "huge")],
            Vec::new(),
        ),
        &rules(),
        MeshSize::UNIT,
        3.0,
        None,
    ) else {
        panic!("expected network MOST_ENTRIES MemoryError");
    };
    assert!(
        net_entries.contains("net huge, layer m1")
            && net_entries.contains(&MOST_ENTRIES.to_string())
            && net_entries.contains("1 shapes, 0 cuts")
            && net_entries.contains(" um"),
        "{net_entries}"
    );

    // A large `10 mm × 10 mm` elbow now builds its per-layer piece-index
    // `WorldRectBvh` cleanly without grid-bucket blowup.
    let mut elbow_rules = rules();
    elbow_rules.min_width_nm.insert("m1".into(), 10_000_000);
    let elbow_nets = networks(
        &cell(
            vec![
                shape("m1", rect(0, 0, 10_000_000, 1_000), "elbow"),
                shape("m1", rect(0, 0, 1_000, 10_000_000), "elbow"),
            ],
            Vec::new(),
        ),
        &elbow_rules,
        MeshSize::UNIT,
        20_000.0,
        None,
    )
    .expect("large elbow piece indexes cleanly in WorldRectBvh");
    assert!(elbow_nets.iter().any(|n| n.net == "elbow"));

    // A single giant `nplus` implant shape now indexes in O(1) BVH nodes
    // without bucket blowup, while `Builder::implant` meters spatial visits
    // against `cut_visit_limit`.
    let huge_implant_nets = networks(
        &cell(
            vec![shape("nplus", rect(0, 0, 1 << 40, 1 << 40), "")],
            Vec::new(),
        ),
        &rules(),
        MeshSize::UNIT,
        3.0,
        None,
    )
    .expect("large single implant box indexes cleanly in BVH");
    assert!(huge_implant_nets.is_empty());

    let mut imp_shapes = vec![
        shape("diff", rect(0, 0, 1000, 1000), "a"),
        shape("m1", rect(0, 0, 1000, 1000), "a"),
        shape("contact", rect(100, 100, 300, 300), "a"),
    ];
    for i in 0..64i64 {
        imp_shapes.push(shape("nplus", rect(i * 2000, 0, i * 2000 + 1500, 1500), ""));
    }
    let imp_cell = cell(imp_shapes, Vec::new());
    let imp_reg = regions(&imp_cell.shapes);
    let mut imp_index = Index::default();
    for (k, s) in imp_cell.shapes.iter().enumerate() {
        if &*s.layer == "nplus" {
            imp_index.add(k, &s.rect).expect("implant");
        }
    }
    let imp_rules = rules();
    let run_imp = |v_lim: usize| -> Result<Network, Raised> {
        let mut cl = MOST_CELLS;
        let mut dg = DiagonalBudget::default();
        let mut b = Builder::new(
            "a",
            &imp_cell,
            vec![0, 1, 2],
            &imp_reg,
            Vec::new(),
            &imp_rules,
            &imp_index,
            MeshSize::UNIT,
            MESH_ASPECT,
            Vec::new(),
            LayerSections::None,
            None,
            &mut cl,
            &mut dg,
        )?;
        b.cut_visit_limit = v_lim;
        let mut cb = CellBudgets::new(NetworkBudgets::collecting());
        let mut nb = cb.start_net("a");
        b.build_with_budget(&mut nb)
    };
    assert!(
        matches!(run_imp(2), Err(Raised::Memory(ref msg)) if msg.contains("spatial visits")),
        "tight visit cap must refuse during implant BVH lookup"
    );
    let imp_net = run_imp(64).expect("64 implants attach cleanly within metered BVH visits");
    assert_eq!(imp_net.cuts[0].below, "diff");
    assert_eq!(imp_net.cuts[0].implant, "nplus");

    // Top-3 `(net, layer)` contributors with deterministic tie-breaking:
    // min_width_nm = 100 on m1 and m2; a=36 (6x6), b=36 (6x6, tied with a),
    // c/m2=16 (4x4), d=4 (2x2), e=16 (4x4 -> refuses at total_cells = 100).
    let mut grid_rules = rules();
    grid_rules.min_width_nm.insert("m1".into(), 100);
    grid_rules.min_width_nm.insert("m2".into(), 100);
    let multi = cell(
        vec![
            shape("m1", rect(0, 0, 600, 600), "a"),
            shape("m1", rect(1000, 0, 1600, 600), "b"),
            shape("m2", rect(2000, 0, 2400, 400), "c"),
            shape("m1", rect(3000, 0, 3200, 200), "d"),
            shape("m1", rect(4000, 0, 4400, 400), "e"),
        ],
        Vec::new(),
    );
    let collecting_tight = NetworkBudgets {
        net_cells: 100,
        total_cells: 100,
        ..NetworkBudgets::collecting()
    };
    let Err(Stopped::Raised(Raised::Memory(msg_collect))) = each_network_with_budgets(
        &multi,
        &grid_rules,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::CurrentDensity(1.0),
        None,
        collecting_tight,
        |_| Ok::<(), ()>(()),
    ) else {
        panic!("expected cumulative MemoryError in collecting mode");
    };
    assert!(
        msg_collect.contains("net e, layer m1")
            && msg_collect.contains("(4, 0)-(4.4, 0.4) um")
            && msg_collect.contains("1 shapes, 0 cuts")
            && (msg_collect.contains("pre-allocation strip bound") || msg_collect.contains("leaves"))
            && msg_collect.contains(
                "top (net, layer) contributors: (a, m1): 36 cells, (b, m1): 36 cells, (c, m2): 16 cells"
            ),
        "{msg_collect}"
    );
    assert!(!msg_collect.contains("(d, m1)"), "{msg_collect}");

    // When the offending piece itself is the largest contributor, it leads top-3.
    let small_then_big = cell(
        vec![
            shape("m1", rect(0, 0, 200, 200), "a"),     // 4 cells
            shape("m1", rect(1000, 0, 1200, 200), "b"), // 4 cells
            shape("m1", rect(2000, 0, 2200, 200), "c"), // 4 cells
            shape("m1", rect(3000, 0, 3600, 600), "d"), // 36 cells (> 18 left)
        ],
        Vec::new(),
    );
    let stream_tight = NetworkBudgets {
        net_cells: 40,
        total_cells: 30,
        ..NetworkBudgets::streaming()
    };
    let Err(Stopped::Raised(Raised::Memory(msg_lead))) = each_network_with_budgets(
        &small_then_big,
        &grid_rules,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::CurrentDensity(1.0),
        None,
        stream_tight,
        |_| Ok::<(), ()>(()),
    ) else {
        panic!("expected cumulative MemoryError in streaming mode");
    };
    assert!(
        msg_lead.contains("net d, layer m1")
            && msg_lead.contains("cumulative cell-wide mesh limit of 30 cells exceeded")
            && (msg_lead.contains("pre-allocation strip bound") || msg_lead.contains("leaves"))
            && msg_lead.contains(
                "top (net, layer) contributors: (d, m1): >=36 cells, (a, m1): 4 cells, (b, m1): 4 cells"
            ),
        "{msg_lead}"
    );

    // Multi-layer offending net: completed layers and prior pieces of the current net
    // combine with the bounded completed-net top-3 in O(1) diagnostic storage.
    let mut budgets = CellBudgets::new(NetworkBudgets::streaming());
    let ((), held_record) = peak_of(|| {
        for i in 0..10_000usize {
            let name = format!("n{i:05}");
            let mut nb = budgets.start_net(&name);
            let cells = match i {
                100 => 40,
                5000 => 40, // ties n00100; n00100 wins tie-break
                9000 => 30,
                _ => 1,
            };
            nb.record_piece_cells("m1", cells);
            nb.finish();
        }
    });
    assert_eq!(budgets.top_completed.len(), TOP_CONTRIBUTORS);
    assert!(
        held_record < 8 << 10,
        "CellBudgets retained {held_record} bytes across 10,000 nets"
    );
    let mut active = budgets.start_net("z_cur");
    active.record_piece_cells("m1", 35); // completed layer of current net
    active.record_piece_cells("m2", 10); // first piece of offending layer
    let (top, held_format) = peak_of(|| active.top_contributors("z_cur", "m2", Some(26)));
    assert_eq!(
        top,
        "(n00100, m1): 40 cells, (n05000, m1): 40 cells, (z_cur, m2): >=36 cells"
    );
    assert!(
        held_format < 8 << 10,
        "top_contributors allocated {held_format} bytes"
    );
    let top_with_m1 = active.top_contributors("z_cur", "m2", Some(5));
    assert_eq!(
        top_with_m1,
        "(n00100, m1): 40 cells, (n05000, m1): 40 cells, (z_cur, m1): 35 cells"
    );
    let top_overflow = active.top_contributors("z_cur", "m2", None);
    assert_eq!(
        top_overflow,
        "(z_cur, m2): overflow cells, (n00100, m1): 40 cells, (n05000, m1): 40 cells"
    );
}

/// Streaming separates per-net cell budgets (`MOST_NET_CELLS`) from cumulative
/// cell-wide work guards (`MOST_TOTAL_CELLS`), refusing before cell allocation,
/// while collecting APIs retain the cumulative `MOST_CELLS` cap.
#[test]
fn streaming_and_collecting_cell_budgets_behave_as_specified() {
    let collecting = NetworkBudgets::collecting();
    assert!(!collecting.streaming);
    assert_eq!(collecting.net_cells, MOST_CELLS);
    assert_eq!(collecting.total_cells, MOST_CELLS);
    assert_eq!(collecting.net_raw_diagonals, MOST_RAW_DIAGONALS);
    assert_eq!(collecting.total_raw_diagonals, MOST_RAW_DIAGONALS);
    assert_eq!(collecting.diagonals, MOST_DIAGONALS);
    assert_eq!(collecting.diagonal_faces, MOST_DIAGONAL_FACES);
    assert_eq!(collecting.net_diagonal_steps, MOST_DIAGONAL_STEPS);
    assert_eq!(collecting.total_diagonal_steps, MOST_DIAGONAL_STEPS);

    let streaming = NetworkBudgets::streaming();
    assert!(streaming.streaming);
    assert_eq!(streaming.net_cells, MOST_NET_CELLS);
    assert_eq!(streaming.total_cells, MOST_TOTAL_CELLS);
    assert_eq!(streaming.net_raw_diagonals, MOST_RAW_DIAGONALS);
    assert_eq!(streaming.total_raw_diagonals, MOST_TOTAL_RAW_DIAGONALS);
    assert_eq!(streaming.diagonals, MOST_DIAGONALS);
    assert_eq!(streaming.diagonal_faces, MOST_DIAGONAL_FACES);
    assert_eq!(streaming.net_diagonal_steps, MOST_DIAGONAL_STEPS);
    assert_eq!(streaming.total_diagonal_steps, MOST_TOTAL_DIAGONAL_STEPS);

    // Two nets, 64 cells each (1600 x 400 at h_fine = 100 -> 16x4, total 128 cells).
    let mut grid_rules = rules();
    grid_rules.min_width_nm.insert("m1".into(), 100);
    let two_nets = cell(
        vec![
            shape("m1", rect(0, 0, 1600, 400), "a"),
            shape("m1", rect(3000, 0, 4600, 400), "b"),
        ],
        Vec::new(),
    );
    let expected =
        networks(&two_nets, &grid_rules, MeshSize::UNIT, 3.0, None).expect("default networks");
    assert_eq!(expected.len(), 2);
    assert_eq!((expected[0].nodes, expected[1].nodes), (64, 64));

    // Collecting with cap 80 fails on net b (64 + 64 > 80).
    let collect_80 = NetworkBudgets {
        net_cells: 80,
        total_cells: 80,
        ..NetworkBudgets::collecting()
    };
    let Err(Stopped::Raised(Raised::Memory(msg))) = each_network_with_budgets(
        &two_nets,
        &grid_rules,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::CurrentDensity(1.0),
        None,
        collect_80,
        |_| Ok::<(), ()>(()),
    ) else {
        panic!("expected collecting cap 80 to fail");
    };
    assert!(
        msg.contains("net b, layer m1") && msg.contains("(a, m1): 64 cells"),
        "{msg}"
    );

    // Streaming with net_cells = 80 and total_cells = 160 passes both nets!
    let stream_ok = NetworkBudgets {
        net_cells: 80,
        total_cells: 160,
        ..NetworkBudgets::streaming()
    };
    let mut streamed = Vec::new();
    each_network_with_budgets(
        &two_nets,
        &grid_rules,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::CurrentDensity(1.0),
        None,
        stream_ok,
        |net| {
            streamed.push(net);
            Ok::<(), ()>(())
        },
    )
    .expect("streaming with net_cells=80, total_cells=160 must pass");
    assert_eq!(streamed, expected);

    // Streaming per-net limit exceeded alone (net_cells = 50, total_cells = 200).
    let stream_net_fail = NetworkBudgets {
        net_cells: 50,
        total_cells: 200,
        ..NetworkBudgets::streaming()
    };
    let Err(Stopped::Raised(Raised::Memory(msg_net))) = each_network_with_budgets(
        &two_nets,
        &grid_rules,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::CurrentDensity(1.0),
        None,
        stream_net_fail,
        |_| Ok::<(), ()>(()),
    ) else {
        panic!("expected per-net cap 50 to fail");
    };
    assert!(
        msg_net.contains("net a, layer m1")
            && msg_net.contains("per-net mesh limit of 50 cells exceeded")
            && !msg_net.contains("top (net, layer) contributors"),
        "{msg_net}"
    );

    // Streaming cumulative limit exceeded (net_cells = 80, total_cells = 100).
    let stream_total_fail = NetworkBudgets {
        net_cells: 80,
        total_cells: 100,
        ..NetworkBudgets::streaming()
    };
    let Err(Stopped::Raised(Raised::Memory(msg_total))) = each_network_with_budgets(
        &two_nets,
        &grid_rules,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::CurrentDensity(1.0),
        None,
        stream_total_fail,
        |_| Ok::<(), ()>(()),
    ) else {
        panic!("expected cumulative cap 100 to fail");
    };
    assert!(
        msg_total.contains("net b, layer m1")
            && msg_total.contains("cumulative cell-wide mesh limit of 100 cells exceeded")
            && msg_total.contains("(a, m1): 64 cells")
            && msg_total.contains("(b, m1): >=64 cells"),
        "{msg_total}"
    );

    // Refusal via `net_cells_left.min(total_cells_left)` happens before allocating cells
    // (1 x 51 index buckets, 1 x 1 grid block, 1e9 > MOST_NET_CELLS cells refused before alloc).
    let huge_piece = cell(
        vec![shape("m1", rect(0, 0, 1, 100_000), "tall")],
        Vec::new(),
    );
    let mut huge_rules = rules();
    huge_rules.min_width_nm.insert("m1".into(), 1_000_000);
    let (res, held) = peak_of(|| {
        each_network_with_budgets(
            &huge_piece,
            &huge_rules,
            MeshSize::Unbounded,
            1e-4,
            None,
            LayerSections::None,
            None,
            NetworkBudgets::streaming(),
            |_| Ok::<(), ()>(()),
        )
    });
    assert!(
        matches!(res, Err(Stopped::Raised(Raised::Memory(ref msg))) if msg.contains("net tall, layer m1")),
        "{res:?}"
    );
    assert!(held < 64 << 10, "allocated {held} bytes before refusing");

    // Refusal against tight `total_cells_left` (< `net_cells_left`) also happens before alloc.
    let two_tall = cell(
        vec![
            shape("m1", rect(0, 0, 1000, 1000), "a"),
            shape("m1", rect(2000, 0, 2001, 100_000), "b"),
        ],
        Vec::new(),
    );
    let tight_total = NetworkBudgets {
        net_cells: 100_000,
        total_cells: 50_000,
        ..NetworkBudgets::streaming()
    };
    let (res, held) = peak_of(|| {
        each_network_with_budgets(
            &two_tall,
            &huge_rules,
            MeshSize::Unbounded,
            1.0,
            None,
            LayerSections::None,
            None,
            tight_total,
            |_| Ok::<(), ()>(()),
        )
    });
    assert!(
        matches!(
            res,
            Err(Stopped::Raised(Raised::Memory(ref msg)))
                if msg.contains("net b, layer m1")
                    && msg.contains("cumulative cell-wide mesh limit of 50000 cells exceeded")
        ),
        "{res:?}"
    );
    assert!(held < 64 << 10, "allocated {held} bytes before refusing");
}

/// All four `DiagonalBudget` counters behave accurately across streamed nets:
/// storage counters (`diagonals`, `diagonal_faces`) reset between streamed nets
/// while remaining cumulative when collecting; work counters (`raw_diagonals`,
/// `steps`) enforce both per-net and cumulative caps under streaming.
#[test]
fn streaming_diagonal_budgets_split_storage_and_work_across_all_four_counters() {
    let mut diag_rules = rules();
    diag_rules.min_width_nm.insert("m1".into(), 100);
    // One stepped piece per net producing multiple unpruned diagonals.
    let net_shapes = |ox: i64, name: &str| -> Vec<Shape> {
        vec![
            shape("m1", rect(ox, 0, ox + 1000, 300), name),
            shape("m1", rect(ox + 700, 200, ox + 1700, 500), name),
            shape("m1", rect(ox + 1400, 400, ox + 2400, 700), name),
        ]
    };

    // Measure exact single-net spend on all four diagonal counters.
    let one_cell = cell(net_shapes(0, "a"), Vec::new());
    let region_of = regions(&one_cell.shapes);
    let implants = Index::default();
    let mut cells_left = MOST_CELLS;
    let mut probe = DiagonalBudget::default();
    let builder = Builder::new(
        "a",
        &one_cell,
        (0..one_cell.shapes.len()).collect(),
        &region_of,
        Vec::new(),
        &diag_rules,
        &implants,
        MeshSize::UNIT,
        3.0,
        Vec::new(),
        LayerSections::KeepAllDiagonals,
        None,
        &mut cells_left,
        &mut probe,
    )
    .expect("probe new");
    let piece_raw = &builder.meshes["m1"][0].0;
    let expected_counts = format!(
        "{} cells across {} leaves",
        piece_raw.mesh.cells.len(),
        piece_raw.leaves,
    );
    let _net = builder.build(&mut probe).expect("probe build");
    let raw_1 = MOST_RAW_DIAGONALS - probe.raw_diagonals_left;
    let diag_1 = MOST_DIAGONALS - probe.diagonals_left;
    let faces_1 = MOST_DIAGONAL_FACES - probe.faces_left;
    let steps_1 = MOST_DIAGONAL_STEPS - probe.steps_left;
    assert!(raw_1 >= 2 && diag_1 >= 2 && faces_1 >= 2 && steps_1 > 10);

    let mut two_shapes = net_shapes(0, "a");
    two_shapes.extend(net_shapes(5000, "b"));
    let two_cell = cell(two_shapes, Vec::new());

    let mut three_shapes = net_shapes(0, "a");
    three_shapes.extend(net_shapes(5000, "b"));
    three_shapes.extend(net_shapes(10_000, "c"));
    let three_cell = cell(three_shapes, Vec::new());

    let run = |c: &Cell, budgets: NetworkBudgets| -> Result<usize, Raised> {
        let mut count = 0usize;
        each_network_with_budgets(
            c,
            &diag_rules,
            MeshSize::UNIT,
            3.0,
            None,
            LayerSections::KeepAllDiagonals,
            None,
            budgets,
            |_| {
                count += 1;
                Ok::<(), std::convert::Infallible>(())
            },
        )
        .map_err(|stopped| match stopped {
            Stopped::Raised(r) => r,
            Stopped::Sink(never) => match never {},
        })?;
        Ok(count)
    };

    // 1. `diagonals` (storage): resets per net under streaming, cumulative under collecting.
    let diag_collect = NetworkBudgets {
        diagonals: diag_1,
        ..NetworkBudgets::collecting()
    };
    let Err(Raised::Memory(msg)) = run(&two_cell, diag_collect) else {
        panic!("collecting diagonals={diag_1} must fail on 2nd net");
    };
    assert!(
        msg.contains("net b, layer m1")
            && msg.contains("cumulative limit")
            && msg.contains("diagonal cross-sections")
            && msg.contains("3 shapes, 0 cuts")
            && msg.contains(&expected_counts)
            && msg.contains(" um"),
        "{msg}"
    );
    let diag_stream = NetworkBudgets {
        diagonals: diag_1,
        ..NetworkBudgets::streaming()
    };
    assert_eq!(
        run(&three_cell, diag_stream).expect("streaming diagonals resets"),
        3
    );
    let diag_stream_fail = NetworkBudgets {
        diagonals: diag_1 - 1,
        ..NetworkBudgets::streaming()
    };
    let Err(Raised::Memory(msg)) = run(&two_cell, diag_stream_fail) else {
        panic!("streaming diagonals={} must fail on 1st net", diag_1 - 1);
    };
    assert!(
        msg.contains("net a, layer m1")
            && msg.contains("per-net limit")
            && msg.contains("diagonal cross-sections")
            && msg.contains(&expected_counts),
        "{msg}"
    );

    // 2. `diagonal_faces` (storage): resets per net under streaming, cumulative under collecting.
    let faces_collect = NetworkBudgets {
        diagonal_faces: faces_1,
        ..NetworkBudgets::collecting()
    };
    let Err(Raised::Memory(msg)) = run(&two_cell, faces_collect) else {
        panic!("collecting diagonal_faces={faces_1} must fail on 2nd net");
    };
    assert!(
        msg.contains("net b, layer m1")
            && msg.contains("cumulative limit")
            && msg.contains("face entries")
            && msg.contains("3 shapes, 0 cuts")
            && msg.contains(&expected_counts),
        "{msg}"
    );
    let faces_stream = NetworkBudgets {
        diagonal_faces: faces_1,
        ..NetworkBudgets::streaming()
    };
    assert_eq!(
        run(&three_cell, faces_stream).expect("streaming faces resets"),
        3
    );
    let faces_stream_fail = NetworkBudgets {
        diagonal_faces: faces_1 - 1,
        ..NetworkBudgets::streaming()
    };
    let Err(Raised::Memory(msg)) = run(&two_cell, faces_stream_fail) else {
        panic!(
            "streaming diagonal_faces={} must fail on 1st net",
            faces_1 - 1
        );
    };
    assert!(
        msg.contains("net a, layer m1")
            && msg.contains("per-net limit")
            && msg.contains("face entries")
            && msg.contains(&expected_counts),
        "{msg}"
    );

    // 3. `raw_diagonals` (work): enforces BOTH per-net and cumulative caps under streaming.
    let raw_stream_2 = NetworkBudgets {
        net_raw_diagonals: raw_1,
        total_raw_diagonals: 2 * raw_1,
        ..NetworkBudgets::streaming()
    };
    assert_eq!(run(&two_cell, raw_stream_2).expect("2 nets fit 2*raw_1"), 2);
    let Err(Raised::Memory(msg)) = run(&three_cell, raw_stream_2) else {
        panic!("3rd net must hit cumulative raw_diagonals cap");
    };
    assert!(
        msg.contains("net c, layer m1")
            && msg.contains("cumulative cell-wide limit")
            && msg.contains("diagonal cross-section candidates")
            && msg.contains("3 shapes, 0 cuts")
            && msg.contains(&expected_counts),
        "{msg}"
    );
    let raw_stream_net_fail = NetworkBudgets {
        net_raw_diagonals: raw_1 - 1,
        total_raw_diagonals: 10 * raw_1,
        ..NetworkBudgets::streaming()
    };
    let Err(Raised::Memory(msg)) = run(&two_cell, raw_stream_net_fail) else {
        panic!("1st net must hit per-net raw_diagonals cap");
    };
    assert!(
        msg.contains("net a, layer m1")
            && msg.contains("per-net limit")
            && msg.contains("diagonal cross-section candidates")
            && msg.contains(&expected_counts),
        "{msg}"
    );

    // 4. `steps` (work): enforces BOTH per-net and cumulative caps under streaming.
    let steps_stream_2 = NetworkBudgets {
        net_diagonal_steps: steps_1,
        total_diagonal_steps: 2 * steps_1,
        ..NetworkBudgets::streaming()
    };
    assert_eq!(
        run(&two_cell, steps_stream_2).expect("2 nets fit 2*steps_1"),
        2
    );
    let Err(Raised::Memory(msg)) = run(&three_cell, steps_stream_2) else {
        panic!("3rd net must hit cumulative diagonal steps cap");
    };
    assert!(
        msg.contains("net c, layer m1")
            && msg.contains("cumulative cell-wide diagonal limit")
            && msg.contains("steps")
            && msg.contains("3 shapes, 0 cuts"),
        "{msg}"
    );
    let steps_stream_net_fail = NetworkBudgets {
        net_diagonal_steps: steps_1 - 1,
        total_diagonal_steps: 10 * steps_1,
        ..NetworkBudgets::streaming()
    };
    let Err(Raised::Memory(msg)) = run(&two_cell, steps_stream_net_fail) else {
        panic!("1st net must hit per-net diagonal steps cap");
    };
    assert!(
        msg.contains("net a, layer m1")
            && msg.contains("per-net diagonal limit")
            && msg.contains("steps")
            && msg.contains(&expected_counts),
        "{msg}"
    );
}

/// Near `2^53 nm`, streaming meshes with cross-sections disabled (`LayerSections::None`)
/// still charge canonical minimum-width discovery and grid preparation to the active
/// streaming step budget, while collecting `networks_without_sections` preserves its
/// existing behavior.
#[test]
fn streaming_without_sections_charges_canonicalization_to_step_budget() {
    let base = (1i64 << 53) - 10;
    let one_net = cell(
        vec![
            shape("m1", rect(base, 0, base + 10, 10), "a"),
            shape("m1", rect(base + 10, 0, base + 20, 10), "a"),
        ],
        Vec::new(),
    );
    let two_nets = cell(
        vec![
            shape("m1", rect(base, 0, base + 10, 10), "a"),
            shape("m1", rect(base + 10, 0, base + 20, 10), "a"),
            shape("m1", rect(base, 100, base + 10, 110), "b"),
            shape("m1", rect(base + 10, 100, base + 20, 110), "b"),
        ],
        Vec::new(),
    );

    let zero_steps_stream = NetworkBudgets {
        net_diagonal_steps: 0,
        total_diagonal_steps: 0,
        ..NetworkBudgets::streaming()
    };
    let zero_steps_collect = NetworkBudgets {
        net_diagonal_steps: 0,
        total_diagonal_steps: 0,
        ..NetworkBudgets::collecting()
    };

    // Case 1: unconfigured `min_width_nm` triggers canonical minimum-width discovery.
    let mut rules_auto = rules();
    rules_auto.min_width_nm.remove("m1");
    let Err(Stopped::Raised(Raised::Memory(msg_auto))) = each_network_with_budgets(
        &one_net,
        &rules_auto,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::None,
        None,
        zero_steps_stream,
        |_| Ok::<(), ()>(()),
    ) else {
        panic!("streaming without sections must charge layer_min_width_nm canonicalization");
    };
    assert!(
        msg_auto.contains("net a, layer m1")
            && msg_auto.contains("diagonal step limits exceeded")
            && msg_auto.contains("on piece ")
            && msg_auto.contains("2 shapes, 0 cuts"),
        "{msg_auto}"
    );
    // Minimum-width canonicalization reports the piece's actual overlapping cut count.
    let with_cut = cell(
        vec![
            shape("m1", rect(base, 0, base + 10, 10), "a"),
            shape("m1", rect(base + 10, 0, base + 20, 10), "a"),
            shape("via", rect(base + 2, 2, base + 8, 8), "a"),
            shape("m2", rect(base, 0, base + 10, 10), "a"),
        ],
        Vec::new(),
    );
    let Err(Stopped::Raised(Raised::Memory(msg_auto_cut))) = each_network_with_budgets(
        &with_cut,
        &rules_auto,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::None,
        None,
        zero_steps_stream,
        |_| Ok::<(), ()>(()),
    ) else {
        panic!("streaming without sections must charge layer_min_width_nm with joining cuts");
    };
    assert!(
        msg_auto_cut.contains("net a, layer m1")
            && msg_auto_cut.contains("on piece ")
            && msg_auto_cut.contains("2 shapes, 1 cuts"),
        "{msg_auto_cut}"
    );
    // Collecting preserves existing behavior with LayerSections::None.
    each_network_with_budgets(
        &one_net,
        &rules_auto,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::None,
        None,
        zero_steps_collect,
        |_| Ok::<(), ()>(()),
    )
    .expect("collecting without sections preserves local canonicalization budget");

    // Case 2: configured `min_width_nm` skips `layer_min_width_nm` and triggers `prepare_grid`.
    let mut rules_fixed = rules();
    rules_fixed.min_width_nm.insert("m1".into(), 10);
    let Err(Stopped::Raised(Raised::Memory(msg_grid))) = each_network_with_budgets(
        &one_net,
        &rules_fixed,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::None,
        None,
        zero_steps_stream,
        |_| Ok::<(), ()>(()),
    ) else {
        panic!("streaming without sections must charge prepare_grid canonicalization");
    };
    assert!(
        msg_grid.contains("net a, layer m1")
            && msg_grid.contains("diagonal step limits exceeded")
            && msg_grid.contains("2 shapes, 0 cuts"),
        "{msg_grid}"
    );
    each_network_with_budgets(
        &one_net,
        &rules_fixed,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::None,
        None,
        zero_steps_collect,
        |_| Ok::<(), ()>(()),
    )
    .expect("collecting without sections preserves local prepare_grid canonicalization budget");

    // Cumulative cell-wide step guard accumulates canonicalization work across streamed nets.
    let mut probe = DiagonalBudget::default();
    let _ = mesh::canonical_min_feature_nm(
        &[
            rect(base, 0, base + 10, 10),
            rect(base + 10, 0, base + 20, 10),
        ],
        &mut probe,
    )
    .expect("probe canonical steps");
    let steps_for_one = MOST_DIAGONAL_STEPS - probe.steps_left;
    assert!(steps_for_one > 0);
    // With min_width_nm configured, each net runs canonicalize_union_rects once in prepare_grid.
    // Give enough per-net budget for one net, and a tight cumulative cap that fits 1 net but not 2.
    let mut exact_one = 0usize;
    for limit in 1..=steps_for_one * 4 {
        let b = NetworkBudgets {
            net_diagonal_steps: limit,
            total_diagonal_steps: limit,
            ..NetworkBudgets::streaming()
        };
        if each_network_with_budgets(
            &one_net,
            &rules_fixed,
            MeshSize::UNIT,
            3.0,
            None,
            LayerSections::None,
            None,
            b,
            |_| Ok::<(), ()>(()),
        )
        .is_ok()
        {
            exact_one = limit;
            break;
        }
    }
    assert!(exact_one > 0, "expected finite prepare_grid step cost");
    let tight_total = NetworkBudgets {
        net_diagonal_steps: exact_one,
        total_diagonal_steps: exact_one,
        ..NetworkBudgets::streaming()
    };
    let Err(Stopped::Raised(Raised::Memory(msg_two))) = each_network_with_budgets(
        &two_nets,
        &rules_fixed,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::None,
        None,
        tight_total,
        |_| Ok::<(), ()>(()),
    ) else {
        panic!("second streamed net must hit cumulative diagonal step guard");
    };
    assert!(
        msg_two.contains("net b, layer m1")
            && msg_two.contains("cumulative cell-wide diagonal limit")
            && msg_two.contains("steps"),
        "{msg_two}"
    );

    // Layer-wide diagonal preparation on a multi-piece layer labels layer scope explicitly
    // (not `on piece`), counts distinct cuts across pieces without double-counting a shared via,
    // and reports the layer's combined cell and block counts.
    let mut diag_rules = rules();
    diag_rules.min_width_nm.insert("m1".into(), 100);
    let two_pieces_one_net = cell(
        vec![
            shape("m1", rect(0, 0, 1000, 300), "a"),
            shape("m1", rect(700, 200, 1700, 500), "a"),
            shape("m1", rect(5000, 0, 6000, 300), "a"),
            shape("m1", rect(5700, 200, 6700, 500), "a"),
            // One via straddling both disconnected m1 pieces must count as 1 distinct layer cut.
            shape("via", rect(900, 100, 5100, 200), "a"),
            shape("m2", rect(800, 50, 5200, 250), "a"),
        ],
        vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(100, 50, 200, 150),
        }],
    );
    let region_of = regions(&two_pieces_one_net.shapes);
    let implants = Index::default();
    let mut cells_left = MOST_CELLS;
    let mut probe_new = DiagonalBudget::default();
    let probe_builder = Builder::new(
        "a",
        &two_pieces_one_net,
        (0..two_pieces_one_net.shapes.len()).collect(),
        &region_of,
        two_pieces_one_net.pins.iter().collect(),
        &diag_rules,
        &implants,
        MeshSize::UNIT,
        3.0,
        Vec::new(),
        LayerSections::KeepAllDiagonals,
        None,
        &mut cells_left,
        &mut probe_new,
    )
    .expect("probe two-piece builder");
    let total_cells: usize = probe_builder.meshes["m1"]
        .iter()
        .map(|(raw, _)| raw.mesh.cells.len())
        .sum();
    let total_leaves: usize = probe_builder.meshes["m1"]
        .iter()
        .map(|(raw, _)| raw.leaves)
        .sum();
    let steps_before_build = MOST_DIAGONAL_STEPS - probe_new.steps_left;
    let layer_prep_budget = NetworkBudgets {
        net_diagonal_steps: steps_before_build,
        total_diagonal_steps: steps_before_build.saturating_mul(2),
        ..NetworkBudgets::streaming()
    };
    let Err(Stopped::Raised(Raised::Memory(msg_layer))) = each_network_with_budgets(
        &two_pieces_one_net,
        &diag_rules,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::KeepAllDiagonals,
        None,
        layer_prep_budget,
        |_| Ok::<(), ()>(()),
    ) else {
        panic!("expected layer-wide diagonal preparation refusal on two-piece net");
    };
    assert!(
        msg_layer.contains("net a, layer m1")
            && msg_layer.contains("on layer (2 pieces in (0, 0)-(6.7, 0.5) um; 4 shapes, 1 cuts;")
            && msg_layer.contains(&format!("{total_cells} cells across {total_leaves} leaves"))
            && !msg_layer.contains("on piece"),
        "{msg_layer}"
    );

    // Bounded cut-count lookup on a canonicalization refusal stops within
    // `MAX_DIAGNOSTIC_CUT_CHECKS` and reports `cut count unavailable` rather than doing
    // quadratic work across many piece shapes and non-overlapping joining cuts.
    let mut big_shapes = Vec::with_capacity(520);
    for i in 0..260i64 {
        big_shapes.push(shape(
            "m1",
            rect(
                base + i * 10,
                i * 10,
                base + (i + 1) * 10 + 1,
                (i + 1) * 10 + 1,
            ),
            "a",
        ));
    }
    for i in 0..260i64 {
        // Place vias inside the piece's bounding box but outside every staircase step.
        big_shapes.push(shape(
            "via",
            rect(base + 500 + i * 5, 0, base + 500 + i * 5 + 2, 2),
            "a",
        ));
    }
    let big_cell = cell(big_shapes, Vec::new());
    let Err(Stopped::Raised(Raised::Memory(msg_bounded))) = each_network_with_budgets(
        &big_cell,
        &rules_auto,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::None,
        None,
        zero_steps_stream,
        |_| Ok::<(), ()>(()),
    ) else {
        panic!("expected canonicalization step refusal with bounded cut diagnostic");
    };
    assert!(
        msg_bounded.contains("net a, layer m1")
            && msg_bounded.contains("on piece ")
            && msg_bounded.contains("260 shapes, 0 cuts"),
        "{msg_bounded}"
    );
}

#[test]
fn nested_disconnected_rings_assign_pins_and_faces_without_quadratic_work() {
    let mut shapes = Vec::new();
    let mut pins = Vec::new();
    let mut faces = Vec::new();

    // Innermost plate holding 300 pins (900 exits) and 300 faces.
    shapes.push(shape("m1", rect(0, 0, 12_000, 12_000), "a"));
    for i in 0..300i64 {
        let col = i % 20;
        let row = i / 20;
        let x = 200 + col * 500;
        let y = 200 + row * 700;
        pins.push(Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(x, y, x + 200, y + 200),
        });
        faces.push(Face {
            key: i + 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(x, y + 250, x + 200, y + 450),
        });
    }

    // 250 disconnected nested outer rings whose bounding boxes all enclose the
    // innermost plate (and all 900 pin exits + 300 faces).
    for r in 1..=250i64 {
        let d = r * 400;
        let w = 200;
        shapes.push(shape("m1", rect(-d, -d, 12_000 + d, -d + w), "a"));
        shapes.push(shape(
            "m1",
            rect(-d, 12_000 + d - w, 12_000 + d, 12_000 + d),
            "a",
        ));
        shapes.push(shape("m1", rect(-d, -d + w, -d + w, 12_000 + d - w), "a"));
        shapes.push(shape(
            "m1",
            rect(12_000 + d - w, -d + w, 12_000 + d, 12_000 + d - w),
            "a",
        ));
    }

    let c = Cell {
        shapes,
        pins,
        faces,
    };
    let mut rules = rules();
    rules.min_width_nm.insert("m1".to_string(), 200);
    let nets = networks_with_face_contact_limit(&c, &rules, MeshSize::int(4), 3.0, 100_000)
        .expect("nested rings must reuse owning piece IDs for both pin and face attachment");
    assert_eq!(nets.len(), 1);
    assert_eq!(nets[0].pins.len(), 300);
    assert_eq!(nets[0].contacts.len(), 300);

    // 2,000 distinct-key faces and 2,000 pins on the innermost plate surrounded
    // by the same 250 outer rings: carrying owning piece IDs from drawn-shape
    // assignment into both `Builder::faces` and `Builder::pins` avoids scanning
    // `2,000 × 251 = 502,000` piece bounding boxes for faces and
    // `2,000 × 4 × 251 = 2,008,000` piece queries for pins, so a tight
    // `face_contact_limit = 100_000` succeeds.
    let mut ring_shapes = vec![shape("m1", rect(0, 0, 12_000, 12_000), "a")];
    for r in 1..=250i64 {
        let d = r * 400;
        let w = 200;
        ring_shapes.push(shape("m1", rect(-d, -d, 12_000 + d, -d + w), "a"));
        ring_shapes.push(shape(
            "m1",
            rect(-d, 12_000 + d - w, 12_000 + d, 12_000 + d),
            "a",
        ));
        ring_shapes.push(shape("m1", rect(-d, -d + w, -d + w, 12_000 + d - w), "a"));
        ring_shapes.push(shape(
            "m1",
            rect(12_000 + d - w, -d + w, 12_000 + d, 12_000 + d - w),
            "a",
        ));
    }
    let many_faces: Vec<Face> = (1..=2_000i64)
        .map(|k| Face {
            key: k,
            plate: 0,
            layer: "m1".into(),
            rect: rect(4_000, 4_000, 4_200, 4_200),
        })
        .collect();
    let many_pins: Vec<Pin> = (0..2_000)
        .map(|_| Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(6_000, 6_000, 6_200, 6_200),
        })
        .collect();
    let ring_cell = Cell {
        shapes: ring_shapes,
        pins: many_pins,
        faces: many_faces,
    };
    let ring_nets = networks_with_face_contact_limit(
        &ring_cell,
        &rules,
        MeshSize::Unbounded,
        3.0,
        100_000,
    )
    .expect("face and pin attachment must reuse owning piece IDs instead of scanning ring bboxes");
    assert_eq!(ring_nets.len(), 1);
    assert_eq!(ring_nets[0].contacts.len(), 2_000);
    assert_eq!(ring_nets[0].pins.len(), 2_000);
}

#[test]
fn attachment_distinguishes_visit_and_contact_budget_refusals() {
    let mut rules = rules();
    rules.min_width_nm.insert("m1".to_string(), 100);

    // 1. Single-cell square + one covering face + `limit = 1`: owner lookup
    //    spends the sole visit, so cell-BVH root entry hits the visit cap while
    //    the contact cap still has 1 entry left.
    let single_cell = Cell {
        shapes: vec![shape("m1", rect(0, 0, 100, 100), "a")],
        pins: Vec::new(),
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(0, 0, 100, 100),
        }],
    };
    let Err(Raised::Memory(visit_msg)) =
        networks_with_face_contact_limit(&single_cell, &rules, MeshSize::Unbounded, 3.0, 1)
    else {
        panic!("expected spatial-visit budget refusal on limit=1");
    };
    assert!(
        visit_msg.contains("source attachment")
            && visit_msg.contains("too many spatial visits (more than 1 visits)"),
        "expected spatial-visit diagnostic, got: {visit_msg}"
    );

    // 2. 4-cell bar + one covering face with ample visit budget and tight
    //    3-contact cap: cell-BVH traversal succeeds and leaf hits exceed the
    //    contact budget, reporting `too many face-cell contacts`.
    let four_cell = Cell {
        shapes: vec![shape("m1", rect(0, 0, 400, 100), "a")],
        pins: Vec::new(),
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(0, 0, 400, 100),
        }],
    };
    let region_of = regions(&four_cell.shapes);
    let implants = Index::default();
    let mut cells_left = MOST_CELLS;
    let mut diag_budget = DiagonalBudget::default();
    let mut builder = Builder::new(
        "a",
        &four_cell,
        vec![0],
        &region_of,
        Vec::new(),
        &rules,
        &implants,
        MeshSize::Unbounded,
        1.0,
        four_cell.faces.iter().collect(),
        LayerSections::None,
        None,
        &mut cells_left,
        &mut diag_budget,
    )
    .expect("builder");
    builder.face_visit_limit = 100;
    builder.face_contact_limit = 3;
    let Err(Raised::Memory(contact_msg)) = builder.build(&mut diag_budget) else {
        panic!("expected face-cell contact budget refusal on 4-cell bar with contact limit=3");
    };
    assert!(
        contact_msg.contains("source attachment")
            && contact_msg.contains("too many face-cell contacts (more than 3 entries)"),
        "expected face-cell contact diagnostic, got: {contact_msg}"
    );

    // 3. Direct `Mesh::over_budgeted` check for both `Visits` and `Pairs`.
    let bar_mesh = crate::mesh::meshed(
        &[rect(0, 0, 400, 100)],
        MeshSize::Unbounded,
        1.0,
        &[],
        crate::mesh::MOST_CELLS,
    )
    .expect("4-cell bar mesh");
    assert_eq!(bar_mesh.cells.len(), 4);
    let mut v0 = 0usize;
    let mut h10 = 10usize;
    assert_eq!(
        bar_mesh.over_budgeted(&rect(0, 0, 400, 100), &mut v0, &mut h10),
        Err(crate::footprint::OverlapBudgetExceeded::Visits)
    );
    let mut v100 = 100usize;
    let mut h3 = 3usize;
    assert_eq!(
        bar_mesh.over_budgeted(&rect(0, 0, 400, 100), &mut v100, &mut h3),
        Err(crate::footprint::OverlapBudgetExceeded::Pairs)
    );

    // 4. Pin attachment with `limit = 1` refuses cleanly on spatial visits.
    let single_pin = Cell {
        shapes: vec![shape("m1", rect(0, 0, 100, 100), "a")],
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(20, 20, 80, 80),
        }],
        faces: Vec::new(),
    };
    let Err(Raised::Memory(pin_msg)) =
        networks_with_face_contact_limit(&single_pin, &rules, MeshSize::Unbounded, 3.0, 1)
    else {
        panic!("expected pin-attachment spatial-visit refusal on limit=1");
    };
    assert!(
        pin_msg.contains("pin attachment")
            && pin_msg.contains("too many spatial visits (more than 1 visits)"),
        "expected pin-attachment visit diagnostic, got: {pin_msg}"
    );

    // 5. `WorldRectBvh::any_overlapping_budgeted` is `D_4`-invariant in both
    //    answer and visit count and rejects edge-touching / empty queries.
    let base_items = [
        (rect(0, 0, 10, 10), 0usize),
        (rect(20, 0, 30, 10), 1),
        (rect(40, 20, 50, 30), 2),
        (rect(10, 40, 20, 50), 3),
        (rect(30, 30, 40, 40), 4),
    ];
    let d4_rect = |r: Rect, op: usize| -> Rect {
        let mut pts = [(r.x0, r.y0), (r.x1, r.y1)];
        for (x, y) in &mut pts {
            if op & 4 != 0 {
                *x = 60 - *x;
            }
            for _ in 0..(op & 3) {
                let (nx, ny) = (60 - *y, *x);
                *x = nx;
                *y = ny;
            }
        }
        rect(
            pts[0].0.min(pts[1].0),
            pts[0].1.min(pts[1].1),
            pts[0].0.max(pts[1].0),
            pts[0].1.max(pts[1].1),
        )
    };
    for query in [
        rect(22, 2, 28, 8),   // strict hit
        rect(10, 0, 20, 10),  // edge-touching only (miss)
        rect(25, 0, 25, 10),  // degenerate empty width (miss)
        rect(55, 55, 58, 58), // disjoint miss
    ] {
        let mut baseline = None;
        for op in 0..8 {
            let items: Vec<(Rect, usize)> = base_items
                .iter()
                .map(|&(r, t)| (d4_rect(r, op), t))
                .collect();
            let bvh = crate::mesh::WorldRectBvh::build(items);
            let q = d4_rect(query, op);
            let mut v = 1_000usize;
            let got = bvh.any_overlapping_budgeted(&q, &mut v).expect("query");
            let used = 1_000 - v;
            match baseline {
                None => baseline = Some((got, used)),
                Some(exp) => assert_eq!(
                    (got, used),
                    exp,
                    "any_overlapping_budgeted drifted at op={op}, query={query:?}"
                ),
            }
        }
        let expected_hit = query == rect(22, 2, 28, 8);
        assert_eq!(baseline.unwrap().0, expected_hit, "query={query:?}");
    }

    // 6. Edge-touching neighbor cells from the padded BVH query spend only
    //    the visit budget, never the face-contact budget: two adjacent unit
    //    cells with a face over only the first succeed at `contact_limit = 1`.
    let two_cell = Cell {
        shapes: vec![shape("m1", rect(0, 0, 2, 1), "a")],
        pins: Vec::new(),
        faces: vec![Face {
            key: 1,
            plate: 0,
            layer: "m1".into(),
            rect: rect(0, 0, 1, 1),
        }],
    };
    let mut unit_rules = rules.clone();
    unit_rules.min_width_nm.insert("m1".to_string(), 1);
    let region_of_two = regions(&two_cell.shapes);
    let mut c_left = MOST_CELLS;
    let mut d_budget = DiagonalBudget::default();
    let mut b_edge = Builder::new(
        "a",
        &two_cell,
        vec![0],
        &region_of_two,
        Vec::new(),
        &unit_rules,
        &implants,
        MeshSize::Unbounded,
        1.0,
        two_cell.faces.iter().collect(),
        LayerSections::None,
        None,
        &mut c_left,
        &mut d_budget,
    )
    .expect("two-cell builder");
    assert_eq!(b_edge.meshes["m1"][0].0.mesh.cells.len(), 2);
    b_edge.face_visit_limit = 100;
    b_edge.face_contact_limit = 1;
    let net_edge = b_edge
        .build(&mut d_budget)
        .expect("edge-touching neighbor cell must not spend contact budget");
    assert_eq!(net_edge.contacts.len(), 1);
    assert_eq!(net_edge.contacts[0].1.len(), 1);

    // 7. Per-layer minimum-visit pre-check refuses guaranteed over-budget pin
    //    inputs before allocating per-pin feature tables or owner storage.
    let wire_layers = vec![("m1", vec![0usize])];
    let valid_pin = Pin {
        net: "a".into(),
        layer: "m1".into(),
        rect: rect(0, 0, 10, 10),
    };
    let five_pins = vec![&valid_pin; 5];
    let one_shape_bvh = exact::symmetric_bvh_build_steps(1);
    assert_eq!(one_shape_bvh, 3);
    assert!(
        check_layer_feature_visit_minima("a", &wire_layers, &[], &five_pins, one_shape_bvh + 20)
            .is_ok(),
        "1 shape BVH (3) + 5 valid pins (20) require 23 visits and must fit limit=23"
    );
    let Err(Raised::Memory(pre_msg)) =
        check_layer_feature_visit_minima("a", &wire_layers, &[], &five_pins, one_shape_bvh + 19)
    else {
        panic!("1 shape BVH (3) + 5 valid pins (20) must refuse at limit=22");
    };
    assert!(
        pre_msg.contains("piece-pin assignment")
            && pre_msg.contains("too many spatial visits (more than 22 visits)"),
        "unexpected pre-check diagnostic: {pre_msg}"
    );
    const { assert!((MOST_ENTRIES / 4 + 1) * 4 > MOST_ENTRIES) };

    // 8. Multi-layer net-wide pre-check refuses guaranteed over-budget face and
    //    pin attachment totals spread across two populated wire layers even when
    //    each layer fits its per-layer assignment budget.
    let two_wire_layers = vec![("m1", vec![0usize]), ("m2", vec![1usize])];
    let face_m1 = Face {
        plate: 0,
        layer: "m1".into(),
        rect: rect(0, 0, 10, 10),
        key: 1,
    };
    let face_m2 = Face {
        plate: 1,
        layer: "m2".into(),
        rect: rect(0, 0, 10, 10),
        key: 2,
    };
    let mut split_faces: Vec<&Face> = Vec::new();
    for _ in 0..11 {
        split_faces.push(&face_m1);
    }
    for _ in 0..10 {
        split_faces.push(&face_m2);
    }
    assert!(
        check_layer_feature_visit_minima("a", &two_wire_layers, &split_faces, &[], 21).is_ok(),
        "21 total faces across two layers must fit limit=21"
    );
    let Err(Raised::Memory(face_net_msg)) =
        check_layer_feature_visit_minima("a", &two_wire_layers, &split_faces, &[], 20)
    else {
        panic!("21 total faces (11 on m1 + 10 on m2) must refuse at limit=20");
    };
    assert!(
        face_net_msg.contains("source attachment")
            && face_net_msg.contains("layer m2")
            && face_net_msg.contains("more than 20 visits"),
        "unexpected multi-layer face pre-check diagnostic: {face_net_msg}"
    );

    let pin_m2 = Pin {
        net: "a".into(),
        layer: "m2".into(),
        rect: rect(0, 0, 10, 10),
    };
    let mut split_pins: Vec<&Pin> = Vec::new();
    for _ in 0..4 {
        split_pins.push(&valid_pin);
    }
    for _ in 0..4 {
        split_pins.push(&pin_m2);
    }
    assert!(
        check_layer_feature_visit_minima("a", &two_wire_layers, &[], &split_pins, 24).is_ok(),
        "8 valid pins across two layers (24 exit visits, 16 per layer) must fit limit=24"
    );
    let Err(Raised::Memory(pin_net_msg)) =
        check_layer_feature_visit_minima("a", &two_wire_layers, &[], &split_pins, 20)
    else {
        panic!("8 valid pins (4 on m1 + 4 on m2) must refuse at limit=20");
    };
    assert!(
        pin_net_msg.contains("pin attachment")
            && pin_net_msg.contains("layer m2")
            && pin_net_msg.contains("more than 20 visits"),
        "unexpected multi-layer pin pre-check diagnostic: {pin_net_msg}"
    );
}

/// Compact-cut fallback must reuse the piece's already-built `PieceUnion`
/// instead of saving/restoring `budget.diag` and paying union construction
/// work twice when a compact-cut attempt fails on cell limits.
#[test]
fn compact_cut_fallback_reuses_union_and_never_charges_diagonal_budget_twice() {
    let mut rules = Rules {
        wires: vec!["m1".into(), "m2".into()],
        ..Default::default()
    };
    rules.cuts.insert(
        "v1".into(),
        CutRule {
            below: vec!["m1".into()],
            above: "m2".into(),
            space_nm: 300,
            array_space_nm: 400,
        },
    );
    rules.min_width_nm.insert("m1".into(), 100);
    rules.min_width_nm.insert("m2".into(), 100);

    let plate = rect(0, 0, 2_000, 2_000);
    let mut shapes = vec![
        Shape {
            net: "a".into(),
            layer: "m1".into(),
            rect: plate,
        },
        Shape {
            net: "a".into(),
            layer: "m2".into(),
            rect: plate,
        },
    ];
    for ix in 0..4i64 {
        for iy in 0..4i64 {
            shapes.push(Shape {
                net: "a".into(),
                layer: "v1".into(),
                rect: rect(
                    200 + ix * 400,
                    200 + iy * 400,
                    300 + ix * 400,
                    300 + iy * 400,
                ),
            });
        }
    }
    let cell = Cell {
        shapes,
        pins: Vec::new(),
        faces: Vec::new(),
    };

    let mut b_probe = DiagonalBudget::default();
    let start = b_probe.steps_left;
    mesh::build_piece_union(&[plate], &mut b_probe).expect("probe union");
    let u_cost = start - b_probe.steps_left;
    assert!(u_cost > 0);

    // With `steps == u_cost` and `cells == 0`, the union is built once and
    // reused across compact-cut and raw-cut fallback, reaching the cell
    // refusal rather than refusing on diagonal step budget.
    let budgets_exact = NetworkBudgets {
        net_cells: 0,
        total_cells: 0,
        net_diagonal_steps: u_cost,
        total_diagonal_steps: u_cost,
        ..NetworkBudgets::streaming()
    };
    let res = each_network_with_budgets(
        &cell,
        &rules,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::KeepAllDiagonals,
        None,
        budgets_exact,
        |_| Ok::<(), std::convert::Infallible>(()),
    );
    assert!(
        matches!(res, Err(Stopped::Raised(Raised::Memory(ref msg))) if msg.contains("cells")),
        "expected cell refusal after single union build, got {res:?}"
    );

    // One step below `u_cost` refuses during the single union build itself.
    let budgets_short = NetworkBudgets {
        net_cells: 0,
        total_cells: 0,
        net_diagonal_steps: u_cost - 1,
        total_diagonal_steps: u_cost - 1,
        ..NetworkBudgets::streaming()
    };
    let res_short = each_network_with_budgets(
        &cell,
        &rules,
        MeshSize::UNIT,
        3.0,
        None,
        LayerSections::KeepAllDiagonals,
        None,
        budgets_short,
        |_| Ok::<(), std::convert::Infallible>(()),
    );
    assert!(
        matches!(res_short, Err(Stopped::Raised(Raised::Memory(ref msg))) if msg.contains("diagonal") && msg.contains("steps")),
        "expected diagonal step refusal at u_cost - 1, got {res_short:?}"
    );
}

/// When `MeshSize::Unbounded` enforces `most.min(MOST_QUADTREE_NODES)` below
/// larger configured streaming or collecting cell budgets, the network API must
/// report the enforced clipping cap (`33554432`) rather than claiming the
/// unexceeded network limits (`40000000`) were exceeded.
#[test]
fn network_unbounded_cell_refusal_reports_enforced_clipping_cap() {
    let rules = rules();
    let plate = rect(0, 0, 10_000, 10_000);
    let faces: Vec<Face> = (0..3_000i64)
        .map(|i| Face {
            key: i,
            plate: 0,
            layer: "m1".into(),
            rect: rect(2 * i + 1, 2 * i + 1, 2 * i + 2, 2 * i + 2),
        })
        .collect();
    let cell = Cell {
        shapes: vec![shape("m1", plate, "a")],
        pins: Vec::new(),
        faces,
    };

    for budgets in [
        NetworkBudgets {
            net_cells: 40_000_000,
            total_cells: 40_000_000,
            ..NetworkBudgets::streaming()
        },
        NetworkBudgets {
            net_cells: 40_000_000,
            total_cells: 40_000_000,
            ..NetworkBudgets::collecting()
        },
    ] {
        let res = each_network_with_budgets(
            &cell,
            &rules,
            MeshSize::Unbounded,
            3.0,
            None,
            LayerSections::KeepAllDiagonals,
            None,
            budgets,
            |_| Ok::<(), std::convert::Infallible>(()),
        );
        match res {
            Err(Stopped::Raised(Raised::Memory(msg))) => {
                assert!(
                    msg.contains(&MOST_QUADTREE_NODES.to_string()),
                    "expected enforced cap {MOST_QUADTREE_NODES}, got: {msg}"
                );
                assert!(
                    msg.contains("36012001"),
                    "expected exact grid count 36012001, got: {msg}"
                );
                assert!(
                    !msg.contains("40000000"),
                    "must not blame unexceeded 40000000 budget, got: {msg}"
                );
            }
            other => panic!("expected Memory refusal with enforced cap, got {other:?}"),
        }
    }
}

/// Layer-level diagonal section ordering charges an orientation-invariant
/// `n + sort_step_cost(n)` step bound so transposing section coordinates never
/// changes whether `append_layer` fits a tight `DiagonalBudget`.
#[test]
fn append_layer_diagonal_sort_budget_is_invariant_under_transposition() {
    let make_sec = |x0: i64, y0: i64| BuiltSection {
        span: Span::Diagonal {
            x0,
            y0,
            x1: x0 + 1,
            y1: y0 + 1,
        },
        exact_at: None,
        faces: vec![(0, 1)],
        ends: None,
    };
    let orig = || vec![make_sec(0, 0), make_sec(100, 200), make_sec(200, 100)];
    let transposed = || vec![make_sec(0, 0), make_sec(200, 100), make_sec(100, 200)];
    let exact_steps = 3 + exact::sort_step_cost(3);

    for (label, sections) in [("orig", orig()), ("transposed", transposed())] {
        let mut out = AssembledSections::default();
        let mut budget = DiagonalBudget {
            steps_left: exact_steps,
            ..DiagonalBudget::default()
        };
        out.append_layer("m1", sections, &mut budget)
            .unwrap_or_else(|e| panic!("{label}: exact budget {exact_steps} failed: {e:?}"));
        assert_eq!(budget.steps_left, 0, "{label}: exact budget must reach 0");
    }

    for steps in [5usize, exact_steps - 1] {
        for (label, sections) in [("orig", orig()), ("transposed", transposed())] {
            let mut out = AssembledSections::default();
            let mut budget = DiagonalBudget {
                steps_left: steps,
                ..DiagonalBudget::default()
            };
            assert!(
                matches!(
                    out.append_layer("m1", sections, &mut budget),
                    Err(Raised::Memory(_))
                ),
                "{label}: steps_left={steps} must refuse identically across orientations"
            );
        }
    }
}

/// Piece section-end remapping charges all orthogonal ends together and all
/// diagonal ends together before remapping any end, so reflecting a section
/// (swapping `low_end <-> high_end`) or reordering sections across a piece
/// yields identical refusal counts and leaves `steps_left` unchanged on failure.
#[test]
fn piece_section_end_remapping_refusal_is_invariant_under_reflection() {
    let one_root = vec![(0i64, 1.0)];
    let two_roots = vec![(1i64, 0.5), (2i64, 0.5)];
    let make_ortho = |low: Vec<(i64, f64)>, high: Vec<(i64, f64)>| mesh::BuiltOrthoSection {
        run: mesh::Run::new(
            Span::Axis {
                axis: Axis::X,
                at: 5.0,
                low: 0,
                high: 10,
            },
            vec![(0, 1)],
        ),
        ends: Some((low, high)),
    };
    let make_diag = |low: Vec<(i64, f64)>, high: Vec<(i64, f64)>| mesh::BuiltDiagonal {
        run: mesh::Run::new(
            Span::Diagonal {
                x0: 0,
                y0: 0,
                x1: 10,
                y1: 10,
            },
            vec![(0, 1)],
        ),
        low_end: low,
        high_end: high,
    };

    // Diagonal ends: 1 root (cost 1) + 2 roots (cost 2 + sort_step_cost(2) = 4) = 5.
    let diag_orig = mesh::FinalizedSections {
        ortho: Vec::new(),
        diagonals: vec![make_diag(one_root.clone(), two_roots.clone())],
    };
    let diag_refl = mesh::FinalizedSections {
        ortho: Vec::new(),
        diagonals: vec![make_diag(two_roots.clone(), one_root.clone())],
    };
    let mut ob1 = OrthoBudget::default();
    let mut db1 = DiagonalBudget {
        steps_left: 2,
        ..DiagonalBudget::default()
    };
    let e1 = charge_piece_section_end_remapping(&diag_orig, &mut ob1, &mut db1)
        .expect_err("diag orig must refuse with 2 steps");
    let mut ob2 = OrthoBudget::default();
    let mut db2 = DiagonalBudget {
        steps_left: 2,
        ..DiagonalBudget::default()
    };
    let e2 = charge_piece_section_end_remapping(&diag_refl, &mut ob2, &mut db2)
        .expect_err("diag reflected must refuse with 2 steps");
    assert_eq!(format!("{e1:?}"), format!("{e2:?}"));
    assert_eq!(db1.steps_left, 2);
    assert_eq!(db2.steps_left, 2);
    assert_eq!(db1.exceeded, db2.exceeded);

    // Exact 5 steps succeeds for both orientations with 0 remaining.
    for (label, fin) in [("orig", &diag_orig), ("refl", &diag_refl)] {
        let mut ob = OrthoBudget::default();
        let mut db = DiagonalBudget {
            steps_left: 5,
            ..DiagonalBudget::default()
        };
        charge_piece_section_end_remapping(fin, &mut ob, &mut db)
            .unwrap_or_else(|e| panic!("{label}: exact 5 steps failed: {e:?}"));
        assert_eq!(db.steps_left, 0);
    }

    // Multi-section orthogonal piece: reordering sections and swapping ends
    // produces identical failure diagnostics at `steps_left = 2`.
    let ortho_a = mesh::FinalizedSections {
        ortho: vec![
            make_ortho(one_root.clone(), two_roots.clone()),
            make_ortho(one_root.clone(), one_root.clone()),
        ],
        diagonals: Vec::new(),
    };
    let ortho_b = mesh::FinalizedSections {
        ortho: vec![
            make_ortho(one_root.clone(), one_root.clone()),
            make_ortho(two_roots, one_root),
        ],
        diagonals: Vec::new(),
    };
    let mut oa = OrthoBudget {
        steps_left: 2,
        ..OrthoBudget::default()
    };
    let mut ob = OrthoBudget {
        steps_left: 2,
        ..OrthoBudget::default()
    };
    let mut da = DiagonalBudget::default();
    let mut db = DiagonalBudget::default();
    let ea = charge_piece_section_end_remapping(&ortho_a, &mut oa, &mut da)
        .expect_err("ortho_a refuses at 2 steps");
    let eb = charge_piece_section_end_remapping(&ortho_b, &mut ob, &mut db)
        .expect_err("ortho_b refuses at 2 steps");
    assert_eq!(format!("{ea:?}"), format!("{eb:?}"));
    assert_eq!(oa.steps_left, 2);
    assert_eq!(ob.steps_left, 2);
}

/// `append_layer` checks the diagonal ordering step budget before allocating
/// diagonal or orthogonal partition buffers, so 65,536 finalized diagonals with
/// zero steps left refuse with zero allocation.
#[test]
fn append_layer_refuses_zero_budget_before_allocating_diagonal_buffers() {
    let found: Vec<BuiltSection> = (0..65_536i64)
        .map(|i| BuiltSection {
            span: Span::Diagonal {
                x0: i * 2,
                y0: 0,
                x1: i * 2 + 1,
                y1: 1,
            },
            exact_at: None,
            faces: Vec::new(),
            ends: None,
        })
        .collect();
    let mut out = AssembledSections::default();
    let mut budget = DiagonalBudget {
        steps_left: 0,
        ..DiagonalBudget::default()
    };
    let (res, held) = peak_of(|| out.append_layer("m1", found, &mut budget));
    assert!(
        matches!(res, Err(Raised::Memory(_))),
        "expected Memory refusal at zero steps, got {res:?}"
    );
    assert!(
        held < 4 << 10,
        "must not allocate diagonal buffers before checking budget, allocated {held} bytes"
    );

    // A single diagonal section must also charge its 1-step partition debit
    // before allocating or returning `Ok`.
    let one_diag = || {
        vec![BuiltSection {
            span: Span::Diagonal {
                x0: 0,
                y0: 0,
                x1: 1,
                y1: 1,
            },
            exact_at: None,
            faces: Vec::new(),
            ends: None,
        }]
    };
    let mut out_zero = AssembledSections::default();
    let mut b_zero = DiagonalBudget {
        steps_left: 0,
        ..DiagonalBudget::default()
    };
    assert!(
        matches!(
            out_zero.append_layer("m1", one_diag(), &mut b_zero),
            Err(Raised::Memory(_))
        ),
        "single diagonal must refuse at steps_left = 0"
    );
    let mut out_one = AssembledSections::default();
    let mut b_one = DiagonalBudget {
        steps_left: 1,
        ..DiagonalBudget::default()
    };
    out_one
        .append_layer("m1", one_diag(), &mut b_one)
        .expect("single diagonal succeeds at steps_left = 1");
    assert_eq!(b_one.steps_left, 0);
}

/// Per-layer feature-assignment BVH construction must precharge
/// `symmetric_bvh_build_steps(piece_rects.len())` against the assignment visit
/// budget before collecting BVH input or allocating BVH nodes (and before
/// building the layer BVH in `check_layer_feature_visit_minima`).
#[test]
fn layer_feature_assignment_bvh_charges_build_before_allocating() {
    let face = Face {
        key: 0,
        plate: 0,
        layer: "m1".into(),
        rect: rect(0, 0, 1, 1),
    };
    let faces = [&face];

    // 1. Exact `1024 x 1024 = 1,048,576` nested boxes `(0, 0, i, j)` with one
    //    face at `(0, 0)-(1, 1)` exceed `MOST_ENTRIES` during BVH construction
    //    and refuse in both pre-check and `assign_layer_features_to_pieces`
    //    before allocating BVH buffers.
    let big_count = 1_024 * 1_024usize;
    let wire_layers = vec![("m1", (0..big_count).collect::<Vec<usize>>())];
    let Err(Raised::Memory(pre_msg)) =
        check_layer_feature_visit_minima("a", &wire_layers, &faces, &[], MOST_ENTRIES)
    else {
        panic!("1,048,576 shapes + 1 face must refuse in pre-check against MOST_ENTRIES");
    };
    assert!(
        pre_msg.contains("piece-face assignment") && pre_msg.contains(&MOST_ENTRIES.to_string()),
        "unexpected pre-check message: {pre_msg}"
    );

    let mut big_rects = Vec::with_capacity(big_count);
    for i in 1..=1_024i64 {
        for j in 1..=1_024i64 {
            big_rects.push(rect(0, 0, i, j));
        }
    }
    let big_stp = vec![0usize; big_count];
    let mut face_pieces = HashMap::new();
    let mut pin_has_under = HashSet::new();
    let mut pin_exit_pieces = HashMap::new();
    let (res, held) = peak_of(|| {
        assign_layer_features_to_pieces(
            "a",
            "m1",
            1,
            &big_rects,
            &big_stp,
            &faces,
            &[],
            &[0],
            &[],
            MOST_ENTRIES,
            &mut face_pieces,
            &mut pin_has_under,
            &mut pin_exit_pieces,
        )
    });
    assert!(
        matches!(res, Err(Raised::Memory(ref msg)) if msg.contains("piece-face assignment")),
        "expected Memory refusal before building 1M-shape assignment BVH, got {:?}",
        res.err()
    );
    assert!(
        held < 4 << 10,
        "must not allocate assignment BVH buffers before budget check, allocated {held} bytes"
    );

    // 2. Tight boundary on 32 shapes + 1 face: `build_cost - 1` refuses before
    //    allocating BVH buffers; `build_cost` deducts build cost leaving 0
    //    visits so the first face query refuses.
    let small_rects: Vec<Rect> = (1..=32i64).map(|i| rect(0, 0, i, i)).collect();
    let small_stp = vec![0usize; 32];
    let build_cost = exact::symmetric_bvh_build_steps(32);
    let (res_short, held_short) = peak_of(|| {
        assign_layer_features_to_pieces(
            "a",
            "m1",
            1,
            &small_rects,
            &small_stp,
            &faces,
            &[],
            &[0],
            &[],
            build_cost - 1,
            &mut face_pieces,
            &mut pin_has_under,
            &mut pin_exit_pieces,
        )
    });
    assert!(matches!(res_short, Err(Raised::Memory(_))));
    assert!(
        held_short < 4 << 10,
        "must not allocate BVH at build_cost - 1, allocated {held_short} bytes"
    );

    let res_zero_query = assign_layer_features_to_pieces(
        "a",
        "m1",
        1,
        &small_rects,
        &small_stp,
        &faces,
        &[],
        &[0],
        &[],
        build_cost,
        &mut face_pieces,
        &mut pin_has_under,
        &mut pin_exit_pieces,
    );
    assert!(
        matches!(res_zero_query, Err(Raised::Memory(_))),
        "build_cost alone leaves 0 visits for the face query and must refuse"
    );
}

/// Reflecting an electrical network across `x = 2^53` must not cause one
/// orientation to fail with world-`f64` cell-edge collapse while the other
/// succeeds, even when standalone `meshed` refuses the collapsed world cell.
#[test]
fn reflected_electrical_networks_past_2_to_53_build_identically() {
    let t: i64 = 1i64 << 53;
    let bar = rect(t - 4, 0, t + 4, 2);
    let tab_right = rect(t, 2, t + 1, 3);
    let tab_left = rect(t - 1, 2, t, 3);

    // Standalone `meshed` still rejects the collapsed `[T, T+1]` world cell.
    assert!(matches!(
        meshed(&[bar, tab_right], MeshSize::Unbounded, f64::INFINITY, &[], MOST_CELLS),
        Err(Raised::Overflow(ref msg)) if msg.contains("fall or collapse")
    ));

    // Electrical `networks` stays in exact piece-local coordinates so both
    // reflected orientations build cleanly with identical graph structure.
    let net_right = networks(
        &cell(
            vec![shape("m1", bar, "a"), shape("m1", tab_right, "a")],
            Vec::new(),
        ),
        &rules(),
        MeshSize::Unbounded,
        f64::INFINITY,
        None,
    )
    .expect("right-tab electrical network builds past 2^53");
    let net_left = networks(
        &cell(
            vec![shape("m1", bar, "a"), shape("m1", tab_left, "a")],
            Vec::new(),
        ),
        &rules(),
        MeshSize::Unbounded,
        f64::INFINITY,
        None,
    )
    .expect("left-tab electrical network builds past 2^53");

    assert_eq!(net_right.len(), 1);
    assert_eq!(net_left.len(), 1);
    assert_eq!(net_right[0].a.len(), net_left[0].a.len());
    assert_eq!(net_right[0].sections.len(), net_left[0].sections.len());
    let mut f_right = net_right[0].face_factor.clone();
    let mut f_left = net_left[0].face_factor.clone();
    f_right.sort_by(|a, b| a.total_cmp(b));
    f_left.sort_by(|a, b| a.total_cmp(b));
    assert_eq!(f_right, f_left);
}

/// Compact-cut candidate evaluation charges BVH construction work (including
/// the pin-exit `ExactPointBvh`) before collecting pin exits or building BVHs,
/// falling back cleanly to raw cuts when construction exceeds `MOST_ENTRIES`.
#[test]
fn compact_cut_evaluation_falls_back_to_raw_before_building_over_budget_pin_bvh() {
    // 1 wire rectangle, 1 two-cut candidate, and 262,144 pins (`786,432` exits):
    // passes feature-assignment preflight (`3 + 4 * 262,144 = 1,048,579`), while
    // candidate BVH construction (`251,920,384+`) exceeds `MOST_ENTRIES`.
    let n_pins = 262_144usize;
    assert!(
        exact::symmetric_bvh_build_steps(1) + 4 * n_pins <= MOST_ENTRIES,
        "262,144 pins on 1 wire must pass feature-assignment preflight"
    );
    let eval_cost = candidate_eval_bvh_cost(1, n_pins, 1);
    assert!(
        eval_cost > MOST_ENTRIES,
        "candidate BVH build cost {eval_cost} must exceed MOST_ENTRIES={MOST_ENTRIES}"
    );

    let plate = rect(0, 0, 10_000, 10_000);
    let mut pins = Vec::with_capacity(n_pins);
    for i in 0..n_pins {
        let x = ((i % 512) as i64) * 16 + 2;
        let y = ((i / 512) as i64) * 16 + 2;
        pins.push(Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(x, y, x + 2, y + 2),
        });
    }
    let test_cell = Cell {
        shapes: vec![
            shape("m1", plate, "a"),
            shape("m2", plate, "a"),
            shape("via", rect(9_000, 9_000, 9_050, 9_050), "a"),
            shape("via", rect(9_100, 9_000, 9_150, 9_050), "a"),
        ],
        pins,
        faces: Vec::new(),
    };
    let budgets = NetworkBudgets {
        net_cells: 1,
        total_cells: 1,
        ..NetworkBudgets::streaming()
    };
    let res = each_network_with_budgets(
        &test_cell,
        &rules(),
        MeshSize::int(10_000),
        3.0,
        None,
        LayerSections::None,
        None,
        budgets,
        |_| Ok::<(), std::convert::Infallible>(()),
    );
    assert!(
        matches!(
            res,
            Err(Stopped::Raised(Raised::Memory(ref msg)))
                if msg.contains("steps refining a mesh") || msg.contains("cells")
        ),
        "expected raw-cut fallback to refuse inside mesh limits without building over-budget pin BVH, got {res:?}"
    );
}

/// `PieceCutCollector::new` and `plan_cuts_with_budget` precharge
/// `symmetric_bvh_build_steps` before building `RectBvh` trees.
#[test]
fn cut_collector_and_planner_precharge_bvh_construction() {
    let cuts: Vec<(Rect, usize)> = (0..16i64)
        .map(|i| (rect(i * 100, 0, i * 100 + 20, 20), i as usize))
        .collect();
    let build_cost = exact::symmetric_bvh_build_steps(cuts.len());
    let err = PieceCutCollector::new(
        "a",
        "m1",
        1,
        cuts.len(),
        cuts.len(),
        std::iter::from_fn(|| -> Option<(Rect, usize)> {
            panic!("over-budget PieceCutCollector::new must refuse before polling cut_items");
        }),
        build_cost - 1,
        MOST_ENTRIES,
    )
    .err()
    .expect("budget below BVH build cost must refuse before building");
    assert!(
        matches!(err, Raised::Memory(ref msg) if msg.contains("spatial visits")),
        "unexpected error: {err:?}"
    );
    let collector = PieceCutCollector::new(
        "a",
        "m1",
        1,
        cuts.len(),
        cuts.len(),
        cuts.iter().copied(),
        build_cost,
        MOST_ENTRIES,
    )
    .expect("exact BVH build cost succeeds");
    assert_eq!(collector.visits_left, 0);

    // Cut planning precharges `symmetric_bvh_build_steps` for every needed
    // conductor layer before building `layer_bvhs`, reporting the actual
    // enforced BVH build-work cap (`max_visits * BVH_BUILD_WORK_PER_VISIT`).
    let m1_shapes: Vec<Shape> = (0..16i64)
        .map(|i| shape("m1", rect(i * 100, 0, i * 100 + 50, 50), "a"))
        .collect();
    let mut all_shapes = m1_shapes;
    all_shapes.push(shape("m2", rect(0, 0, 100, 100), "a"));
    all_shapes.push(shape("via", rect(10, 10, 30, 30), "a"));
    let c = Cell {
        shapes: all_shapes,
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let region_of = regions(&c.shapes);
    let implants = Index::default();
    let members: Vec<usize> = (0..c.shapes.len()).collect();
    let layer_bvh_cost = exact::symmetric_bvh_build_steps(16) + exact::symmetric_bvh_build_steps(1);
    let tight_visits = (layer_bvh_cost - 1) / footprint::BVH_BUILD_WORK_PER_VISIT;
    let max_build_work = tight_visits * footprint::BVH_BUILD_WORK_PER_VISIT;
    assert!(max_build_work < layer_bvh_cost);
    let test_rules = rules();
    let mut cells_left = MOST_CELLS;
    let mut diag = DiagonalBudget::default();
    let builder = Builder::new_with_plan_visits(
        "a",
        &c,
        members,
        &region_of,
        Vec::new(),
        &test_rules,
        &implants,
        MESH_SIZE,
        MESH_ASPECT,
        Vec::new(),
        LayerSections::None,
        None,
        &mut cells_left,
        &mut diag,
        tight_visits,
    )
    .expect("meshing succeeds when planning budget is deferred");
    assert!(
        builder.planned_cuts.is_none(),
        "planning budget below layer BVH build cost must defer refusal"
    );
    let refusal = builder
        .plan_cuts_refusal
        .as_deref()
        .expect("deferred planning refusal message");
    assert!(
        refusal.contains("BVH build work") && refusal.contains(&max_build_work.to_string()),
        "expected BVH build work refusal reporting {max_build_work}, got: {refusal}"
    );
}

/// Network cut attachment deduplicates coincident unfootprinted cuts before
/// querying `Mesh::over_budgeted`, enforces shared visit and cut-cell contact
/// limits across all planned cuts, and keeps `Visits` vs. `Pairs` refusal
/// precedence invariant under reflection.
#[test]
fn network_cut_attachment_deduplicates_coincident_cuts_and_enforces_budgets() {
    // 1. 4,000 coincident vias on a fined-meshed plate with a pin exit inside
    //    the via footprint (rejecting compaction on `m1`): dedup collapses all
    //    4,000 identical rectangles to 1 query, succeeding cleanly with bounded
    //    contact work instead of multiplying hits by 4,000.
    let plate = rect(0, 0, 128, 128);
    let via_rect = rect(32, 32, 96, 96);
    let mut shapes = vec![shape("m1", plate, "a"), shape("m2", plate, "a")];
    for _ in 0..4_000 {
        shapes.push(shape("via", via_rect, "a"));
    }
    let test_cell = Cell {
        shapes,
        pins: vec![Pin {
            net: "a".into(),
            layer: "m1".into(),
            rect: rect(60, 60, 62, 62),
        }],
        faces: Vec::new(),
    };
    let mut fine_rules = rules();
    fine_rules.min_width_nm.insert("m1".to_string(), 8);
    fine_rules.min_width_nm.insert("m2".to_string(), 8);
    let region_of = regions(&test_cell.shapes);
    let implants = Index::default();
    let members: Vec<usize> = (0..test_cell.shapes.len()).collect();
    let pins: Vec<&Pin> = test_cell.pins.iter().collect();
    let mut cells_left = MOST_CELLS;
    let mut diag = DiagonalBudget::default();
    let mut builder = Builder::new(
        "a",
        &test_cell,
        members,
        &region_of,
        pins,
        &fine_rules,
        &implants,
        MeshSize::UNIT,
        MESH_ASPECT,
        Vec::new(),
        LayerSections::None,
        None,
        &mut cells_left,
        &mut diag,
    )
    .expect("meshing succeeds");
    assert!(
        !builder.planned_cuts.as_deref().expect("planned")[0].footprinted_below,
        "pin exit inside via footprint must reject compaction on m1"
    );
    // Contact cap well below `4_000 * 64 = 256_000` still succeeds because the
    // 4,000 coincident cuts deduplicate to 1 rectangle before querying.
    builder.cut_contact_limit = 512;
    let mut cell_budgets = CellBudgets::new(NetworkBudgets::collecting());
    let mut net_budget = cell_budgets.start_net("a");
    let net = builder
        .build_with_budget(&mut net_budget)
        .expect("coincident vias deduplicate and attach within tight contact limit");
    assert_eq!(net.cuts.len(), 1);
    assert_eq!(net.cuts[0].shapes.len(), 4_000);

    // 2. Distinct overlapping vias with a pin rejecting compaction hit both
    //    `cut_contact_limit` and `cut_visit_limit`, and preserve `Visits` vs.
    //    `Pairs` precedence across reflection.
    let make_distinct_cell = |reflect: bool| -> Cell {
        let map_x = |x: i64| if reflect { 128 - x } else { x };
        let map_r = |r: Rect| {
            let x0 = map_x(r.x0);
            let x1 = map_x(r.x1);
            rect(x0.min(x1), r.y0, x0.max(x1), r.y1)
        };
        let mut s = vec![shape("m1", plate, "a"), shape("m2", plate, "a")];
        for i in 0..8i64 {
            s.push(shape("via", map_r(rect(16 + i, 16, 80 + i, 80)), "a"));
        }
        Cell {
            shapes: s,
            pins: vec![Pin {
                net: "a".into(),
                layer: "m1".into(),
                rect: map_r(rect(40, 40, 42, 42)),
            }],
            faces: Vec::new(),
        }
    };
    let run_with_limits = |reflect: bool, v_lim: usize, c_lim: usize| -> Result<(), String> {
        let c = make_distinct_cell(reflect);
        let reg = regions(&c.shapes);
        let imp = Index::default();
        let mem: Vec<usize> = (0..c.shapes.len()).collect();
        let ps: Vec<&Pin> = c.pins.iter().collect();
        let mut cl = MOST_CELLS;
        let mut dg = DiagonalBudget::default();
        let mut b = Builder::new(
            "a",
            &c,
            mem,
            &reg,
            ps,
            &fine_rules,
            &imp,
            MeshSize::UNIT,
            MESH_ASPECT,
            Vec::new(),
            LayerSections::None,
            None,
            &mut cl,
            &mut dg,
        )
        .expect("mesh builds");
        b.cut_visit_limit = v_lim;
        b.cut_contact_limit = c_lim;
        let mut cb = CellBudgets::new(NetworkBudgets::collecting());
        let mut nb = cb.start_net("a");
        match b.build_with_budget(&mut nb) {
            Ok(_) => Ok(()),
            Err(Raised::Memory(msg)) => Err(msg),
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    };
    let contacts_err = run_with_limits(false, MOST_ENTRIES, 10)
        .expect_err("tight contact limit must refuse distinct overlapping vias");
    assert!(
        contacts_err.contains("cut-cell contacts") && contacts_err.contains("10 entries"),
        "{contacts_err}"
    );
    let visits_err = run_with_limits(false, 20, MOST_ENTRIES)
        .expect_err("tight visit limit must refuse cut attachment");
    assert!(
        visits_err.contains("spatial visits") && visits_err.contains("20 visits"),
        "{visits_err}"
    );
    // When both caps are exceeded, both original and reflected geometries refuse cleanly.
    let both_orig = run_with_limits(false, 50, 10).expect_err("both tight");
    let both_refl = run_with_limits(true, 50, 10).expect_err("both tight reflected");
    assert!(
        both_orig.contains("spatial visits") || both_orig.contains("cut-cell contacts"),
        "{both_orig}"
    );
    assert!(
        both_refl.contains("spatial visits") || both_refl.contains("cut-cell contacts"),
        "{both_refl}"
    );

    // 3. Reflection invariance at a 2000 nm boundary: a 1 nm square via at
    //    `[1999, 2000] x [0, 1]` with identical 1-cell `m1`/`m2` plates and an
    //    unrelated `m2` piece at `[2001, 2002] x [0, 1]` uses `WorldRectBvh`
    //    for piece lookup (`1` visit on `m1` places + `1` on `m1` cell + `3`
    //    on `m2` places + `1` on `m2` cell = `6` visits), staying identical
    //    under reflection and metering every piece-index BVH visit upfront.
    let run_bucket_boundary = |reflect: bool, v_lim: usize, c_lim: usize| -> Result<(), String> {
        let map_r = |r: Rect| {
            if reflect {
                rect(-r.x1, r.y0, -r.x0, r.y1)
            } else {
                r
            }
        };
        let c = Cell {
            shapes: vec![
                shape("m1", map_r(rect(1999, 0, 2000, 1)), "a"),
                shape("m2", map_r(rect(1999, 0, 2000, 1)), "a"),
                shape("m2", map_r(rect(2001, 0, 2002, 1)), "a"),
                shape("via", map_r(rect(1999, 0, 2000, 1)), "a"),
            ],
            pins: Vec::new(),
            faces: Vec::new(),
        };
        let mut r = rules();
        r.min_width_nm.insert("m1".to_string(), 1);
        r.min_width_nm.insert("m2".to_string(), 1);
        let reg = regions(&c.shapes);
        let imp = Index::default();
        let mem: Vec<usize> = (0..c.shapes.len()).collect();
        let mut cl = MOST_CELLS;
        let mut dg = DiagonalBudget::default();
        let mut b = Builder::new(
            "a",
            &c,
            mem,
            &reg,
            Vec::new(),
            &r,
            &imp,
            MeshSize::UNIT,
            MESH_ASPECT,
            Vec::new(),
            LayerSections::None,
            None,
            &mut cl,
            &mut dg,
        )
        .expect("mesh builds");
        b.cut_visit_limit = v_lim;
        b.cut_contact_limit = c_lim;
        let mut cb = CellBudgets::new(NetworkBudgets::collecting());
        let mut nb = cb.start_net("a");
        match b.build_with_budget(&mut nb) {
            Ok(_) => Ok(()),
            Err(Raised::Memory(msg)) => Err(msg),
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    };
    run_bucket_boundary(false, 6, 2).expect("exact 6 visits succeeds before reflection");
    run_bucket_boundary(true, 6, 2).expect("exact 6 visits succeeds after reflection");
    let orig_5 = run_bucket_boundary(false, 5, 2).expect_err("5 visits refuses");
    let refl_5 = run_bucket_boundary(true, 5, 2).expect_err("5 visits refuses reflected");
    assert!(orig_5.contains("spatial visits"), "{orig_5}");
    assert!(refl_5.contains("spatial visits"), "{refl_5}");

    // 3b. Many disconnected pads inside a single 2000 nm square plus a long
    //     strip on the other layer: piece-index `WorldRectBvh` visits scale
    //     logarithmically (sublinear in pad count) and are metered before
    //     collecting pieces.
    let mut dense_shapes = vec![
        shape("m1", rect(0, 0, 2_000_000, 100), "a"),
        shape("via", rect(0, 0, 10, 10), "a"),
    ];
    for row in 0..16i64 {
        for col in 0..16i64 {
            dense_shapes.push(shape(
                "m2",
                rect(col * 20, row * 20, col * 20 + 10, row * 20 + 10),
                "a",
            ));
        }
    }
    let dense_cell = Cell {
        shapes: dense_shapes,
        pins: Vec::new(),
        faces: Vec::new(),
    };
    let mut dense_rules = rules();
    dense_rules.min_width_nm.insert("m1".to_string(), 100);
    dense_rules.min_width_nm.insert("m2".to_string(), 10);
    let dense_reg = regions(&dense_cell.shapes);
    let dense_imp = Index::default();
    let run_dense = |v_lim: usize| -> Result<(), Raised> {
        let mut cl = MOST_CELLS;
        let mut dg = DiagonalBudget::default();
        let mut b = Builder::new(
            "a",
            &dense_cell,
            (0..dense_cell.shapes.len()).collect(),
            &dense_reg,
            Vec::new(),
            &dense_rules,
            &dense_imp,
            MeshSize::Unbounded,
            20_000.0,
            Vec::new(),
            LayerSections::None,
            None,
            &mut cl,
            &mut dg,
        )?;
        b.cut_visit_limit = v_lim;
        let mut cb = CellBudgets::new(NetworkBudgets::collecting());
        let mut nb = cb.start_net("a");
        b.build_with_budget(&mut nb).map(|_| ())
    };
    assert!(
        matches!(run_dense(4), Err(Raised::Memory(ref msg)) if msg.contains("spatial visits")),
        "tight visit limit must refuse during piece-index BVH lookup"
    );
    run_dense(64).expect("256 pads in one 2000 nm square attach in < 64 metered BVH visits");

    // 4. `Mesh::over_budgeted` charges `sort_step_cost(found.len())` to
    //    `visits_left`, while `Mesh::over_unordered_budgeted` avoids sorting.
    let bar = crate::mesh::meshed(
        &[rect(0, 0, 1600, 100)],
        MeshSize::Unbounded,
        1.0,
        &[],
        crate::mesh::MOST_CELLS,
    )
    .expect("16-cell bar");
    assert_eq!(bar.cells.len(), 16);
    let mut vu = 10_000usize;
    let mut hu = 10_000usize;
    let unordered = bar
        .over_unordered_budgeted(&rect(0, 0, 1600, 100), &mut vu, &mut hu)
        .expect("unordered ok");
    let unordered_visits = 10_000 - vu;
    let mut vs = 10_000usize;
    let mut hs = 10_000usize;
    let sorted = bar
        .over_budgeted(&rect(0, 0, 1600, 100), &mut vs, &mut hs)
        .expect("sorted ok");
    let sorted_visits = 10_000 - vs;
    assert_eq!(unordered.len(), 16);
    assert_eq!(sorted, (0..16).collect::<Vec<_>>());
    assert_eq!(
        sorted_visits,
        unordered_visits + exact::sort_step_cost(16),
        "sorted over_budgeted must add sort_step_cost(16)"
    );
    let mut v_just_unordered = unordered_visits;
    let mut h_ok = 10_000usize;
    assert_eq!(
        bar.over_budgeted(&rect(0, 0, 1600, 100), &mut v_just_unordered, &mut h_ok),
        Err(footprint::OverlapBudgetExceeded::Visits),
        "sorted over_budgeted must refuse when visits omit sort_step_cost"
    );

    // 5. Piece-cut collection and layer feature assignment charge
    //    `sort_step_cost` before sorting multi-item hit lists.
    let cuts: Vec<(Rect, usize)> = (0..16i64)
        .map(|i| (rect(i * 4, 0, i * 4 + 2, 2), i as usize))
        .collect();
    let cut_bvh = footprint::RectBvh::build(cuts);
    let broad = [rect(0, 0, 100, 10)];
    let mut stamped = vec![0usize; cut_bvh.node_count()];
    let mut v_full = 10_000usize;
    let mut p_full = 10_000usize;
    let collected = Builder::collect_single_piece_cuts_with_limits(
        "a",
        "m1",
        1,
        16,
        &cut_bvh,
        &broad,
        1,
        &mut stamped,
        &mut v_full,
        &mut p_full,
        10_000,
        10_000,
    )
    .expect("collect 16 cuts");
    assert_eq!(collected.len(), 16);
    let exact_cut_visits = 10_000 - v_full;
    let mut v_short = exact_cut_visits - 1;
    let mut p_ok = 10_000usize;
    let mut stamped2 = vec![0usize; cut_bvh.node_count()];
    assert!(matches!(
        Builder::collect_single_piece_cuts_with_limits(
            "a",
            "m1",
            1,
            16,
            &cut_bvh,
            &broad,
            1,
            &mut stamped2,
            &mut v_short,
            &mut p_ok,
            exact_cut_visits - 1,
            10_000,
        ),
        Err(Raised::Memory(ref msg)) if msg.contains("spatial visits")
    ));
    assert!(
        exact_cut_visits > exact::sort_step_cost(16),
        "expected cut collector visits ({exact_cut_visits}) to include sort_step_cost(16)"
    );

    let pieces: Vec<Rect> = (0..16i64).map(|i| rect(i * 4, 0, i * 4 + 2, 2)).collect();
    let stp: Vec<usize> = (0..16).collect();
    let broad_face = Face {
        key: 0,
        plate: 0,
        layer: "m1".into(),
        rect: rect(0, 0, 100, 10),
    };
    let mut fp = HashMap::new();
    let mut phu = HashSet::new();
    let mut pep = HashMap::new();
    let bvh_only = exact::symmetric_bvh_build_steps(16);
    let mut raw_hits = Vec::new();
    let mut raw_v = 10_000usize;
    let mut raw_p = 10_000usize;
    let mut tag_st = vec![0usize; 16];
    let wb = mesh::WorldRectBvh::build(
        pieces
            .iter()
            .copied()
            .enumerate()
            .map(|(i, r)| (r, i))
            .collect(),
    );
    wb.collect_distinct_tags_overlapping_budgeted(
        &broad_face.rect,
        1,
        &mut tag_st,
        &mut raw_v,
        &mut raw_p,
        &mut raw_hits,
    )
    .expect("raw face query");
    let query_only = 10_000 - raw_v;
    assert!(matches!(
        assign_layer_features_to_pieces(
            "a",
            "m1",
            16,
            &pieces,
            &stp,
            &[&broad_face],
            &[],
            &[0],
            &[],
            bvh_only + query_only,
            &mut fp,
            &mut phu,
            &mut pep,
        ),
        Err(Raised::Memory(ref msg)) if msg.contains("piece-face assignment")
    ));
    assign_layer_features_to_pieces(
        "a",
        "m1",
        16,
        &pieces,
        &stp,
        &[&broad_face],
        &[],
        &[0],
        &[],
        bvh_only + query_only + exact::sort_step_cost(16),
        &mut fp,
        &mut phu,
        &mut pep,
    )
    .expect("exact build + query + sort budget succeeds");

    // Non-root mixed-tag leaf: charging `cn.len - 1` extra leaf visits before
    // scanning the leaf payload refuses immediately when visits expire right
    // after reaching a large mixed leaf, keeping peak allocation independent
    // of the leaf payload size (`32_768 * 8 = 262_144` bytes if buffered).
    let mixed_count = 32_768usize;
    let mut mixed_items: Vec<(Rect, usize)> = (0..mixed_count)
        .map(|tag| (rect(0, 0, 10, 10), tag))
        .collect();
    mixed_items.push((rect(100, 0, 110, 10), mixed_count));
    let mixed_bvh = mesh::WorldRectBvh::build(mixed_items);
    let mut mixed_st = vec![0usize; mixed_count + 1];
    let mut mixed_out = Vec::new();
    let mut mixed_v = 3usize; // root (1) + 2 children (2) -> 0 left for mixed leaf payload
    let mut mixed_p = mixed_count + 1;
    let (mixed_res, mixed_peak) = peak_of(|| {
        mixed_bvh.collect_distinct_tags_overlapping_budgeted(
            &rect(0, 0, 10, 10),
            1,
            &mut mixed_st,
            &mut mixed_v,
            &mut mixed_p,
            &mut mixed_out,
        )
    });
    assert_eq!(mixed_res, Err(footprint::OverlapBudgetExceeded::Visits));
    assert!(mixed_out.is_empty());
    assert_eq!(mixed_v, 0);
    assert!(
        mixed_peak < 4_096,
        "refused mixed-leaf query allocated {mixed_peak} bytes (expected < 4096)"
    );
    let mut mixed_v_ok = 3 + (mixed_count - 1);
    let mut mixed_p_ok = mixed_count + 1;
    mixed_bvh
        .collect_distinct_tags_overlapping_budgeted(
            &rect(0, 0, 10, 10),
            2,
            &mut mixed_st,
            &mut mixed_v_ok,
            &mut mixed_p_ok,
            &mut mixed_out,
        )
        .expect("exact visit budget covers non-root mixed leaf");
    assert_eq!(mixed_out.len(), mixed_count);
    assert_eq!(mixed_v_ok, 0);
}
