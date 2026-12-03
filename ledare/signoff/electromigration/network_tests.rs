// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn mesh_of(rects: &[Rect], size: f64, aspect: f64, cuts: &[Rect]) -> Mesh {
    meshed(rects, size, aspect, cuts, MOST_CELLS).expect("meshed")
}

fn lines_of(edges: &[i64], size: f64) -> Vec<f64> {
    mesh::lines(edges, size).expect("lines")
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

/// A line is `e0 + (e1 - e0) * k / n` as Python computes it, the product
/// an int and its quotient correctly rounded: not the float of the span
/// divided, which rounds twice.
#[test]
fn a_line_is_the_python_s_exact_quotient() {
    let span = (1i64 << 55) + 1;
    let found = lines_of(&[0, span], 1.5e16);
    assert_eq!(found.len(), 4);
    let exact = f64::from_bits(0x4345_5555_5555_5556);
    assert_eq!(found[1], exact);
    assert_ne!(found[1], span as f64 / 3.0);
    assert_eq!(found[3], span as f64);
}

/// A cell's edge is `x + w * s / p`, in that order: `w * (s / p)` differs.
#[test]
fn a_cell_s_edges_are_in_the_python_s_order() {
    let mesh = mesh_of(&[rect(0, 0, 7, 1)], 100.0, 3.0, &[]);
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
            x0: 990.0,
            y0: 1000.0,
            x1: 1000.0,
            y1: 990.0,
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
    for (size, aspect) in [(280.0, 3.0), (140.0, 1.5)] {
        let mesh = mesh_of(&rects, size, aspect, &[]);
        let area: f64 = (mesh.cells.iter())
            .map(|[x0, y0, x1, y1]| (x1 - x0) * (y1 - y0))
            .sum();
        let expected = (10000 * 400 + 400 * 4600 + 3000 * 1000) as f64;
        assert!((area - expected).abs() < 1e-3, "{area}");
        for &[x0, y0, x1, y1] in &mesh.cells {
            let (w, h) = (x1 - x0, y1 - y0);
            assert!(w.max(h) <= size + 1e-6);
            assert!(w.max(h) / w.min(h) <= aspect + 1e-6);
            assert!(rects.iter().any(|r| {
                r.x0 as f64 <= x0 && x1 <= r.x1 as f64 && r.y0 as f64 <= y0 && y1 <= r.y1 as f64
            }));
        }
    }
}

#[test]
fn the_grid_lines_split_each_interval_evenly() {
    let found = lines_of(&[0, 1000, 1500], 400.0);
    let expected = [0.0, 1000.0 / 3.0, 2000.0 / 3.0, 1000.0, 1250.0, 1500.0];
    assert_eq!(found.len(), expected.len());
    for (a, b) in found.iter().zip(expected) {
        assert!((a - b).abs() < 1e-9, "{a} {b}");
    }
    assert_eq!(lines_of(&[0, 300], 400.0), vec![0.0, 300.0]);
}

/// A wire 1 um long and 0.2 um wide, meshed at most 0.25 um long: four
/// cells along it, a face between each two, and on each grid line across
/// it a cross-section of its face; where a point is, and what a rectangle
/// overlaps.
#[test]
fn a_wires_cells_faces_and_cross_sections() {
    let found = mesh_of(&[rect(0, 0, 1000, 200)], 250.0, 3.0, &[]);
    let cells: Vec<[f64; 4]> = [0.0, 250.0, 500.0, 750.0]
        .iter()
        .map(|&x| [x, 0.0, x + 250.0, 200.0])
        .collect();
    assert_eq!(found.cells, cells);
    assert_eq!(
        (found.a.clone(), found.b.clone()),
        (vec![0, 1, 2], vec![1, 2, 3])
    );
    assert!(found.factor.iter().all(|f| (f - 0.8).abs() < 1e-12));
    let sections: Vec<(Span, Vec<(usize, i8)>)> = (found.sections.iter())
        .map(|s| (s.span, s.faces.clone()))
        .collect();
    assert_eq!(
        sections,
        vec![
            (
                Span::Axis {
                    axis: Axis::X,
                    at: 250.0,
                    low: 0.0,
                    high: 200.0,
                },
                vec![(0, 1)]
            ),
            (
                Span::Axis {
                    axis: Axis::X,
                    at: 500.0,
                    low: 0.0,
                    high: 200.0,
                },
                vec![(1, 1)]
            ),
            (
                Span::Axis {
                    axis: Axis::X,
                    at: 750.0,
                    low: 0.0,
                    high: 200.0,
                },
                vec![(2, 1)]
            ),
        ]
    );
    assert_eq!(found.at(250.0, 100.0), vec![0, 1]);
    assert_eq!(found.at(100.0, 100.0), vec![0]);
    assert_eq!(found.at(2000.0, 100.0), Vec::<usize>::new());
    assert_eq!(found.over(&rect(200, 50, 300, 150)), vec![0, 1]);
    assert_eq!(found.over(&rect(250, 0, 500, 200)), vec![1]);
}

#[test]
fn a_cuts_edges_are_grid_lines_within_the_metal() {
    let cuts = [rect(-100, 50, 100, 150), rect(1500, 0, 1700, 200)];
    let found = mesh_of(&[rect(0, 0, 1000, 200)], 2000.0, 3.0, &cuts);
    assert_eq!(found.xs, vec![0.0, 100.0, 1000.0]);
    assert_eq!(found.ys, vec![0.0, 50.0, 150.0, 200.0]);
}

#[test]
fn a_long_block_is_split_along_its_length() {
    let found = mesh_of(&[rect(0, 0, 1000, 200)], 2000.0, 3.0, &[]);
    assert_eq!(
        found.cells,
        vec![[0.0, 0.0, 500.0, 200.0], [500.0, 0.0, 1000.0, 200.0]]
    );
    assert_eq!((found.a.clone(), found.b.clone()), (vec![0], vec![1]));
    assert_eq!(found.factor, vec![200.0 / 500.0]);
    assert!(found.sections.is_empty());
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
    let wide = mesh_of(&[rect(0, 0, 1000, 800)], 500.0, 3.0, &[]);
    assert_eq!(
        spans(&wide),
        vec![
            axis(Axis::X, 500.0, 0.0, 800.0),
            axis(Axis::Y, 400.0, 0.0, 1000.0)
        ]
    );
    assert!(wide.sections.iter().all(|s| s.faces.len() == 2));
    let apart = mesh_of(
        &[rect(0, 0, 1000, 200), rect(0, 400, 1000, 600)],
        500.0,
        3.0,
        &[],
    );
    assert_eq!(
        spans(&apart),
        vec![
            axis(Axis::X, 500.0, 0.0, 200.0),
            axis(Axis::X, 500.0, 400.0, 600.0)
        ]
    );
    let corner = mesh_of(
        &[rect(0, 0, 1000, 200), rect(800, 0, 1000, 1000)],
        5000.0,
        3.0,
        &[],
    );
    assert_eq!(
        spans(&corner),
        vec![
            axis(Axis::X, 800.0, 0.0, 200.0),
            axis(Axis::Y, 200.0, 800.0, 1000.0)
        ]
    );
}

#[test]
fn diagonal_cross_sections_follow_the_merged_union() {
    let diagonals = |rects: &[Rect]| -> Vec<Span> {
        mesh_of(rects, 280.0, 3.0, &[])
            .sections
            .into_iter()
            .filter(|s| matches!(s.span, Span::Diagonal { .. }))
            .map(|s| s.span)
            .collect()
    };
    let a = rect(0, 0, 10000, 1500);
    let b = rect(9700, 1200, 11200, 11200);
    // Falling diagonal across a 0.3 x 0.3 um corner overlap of 1.5 um wires.
    assert_eq!(
        diagonals(&[a, b]),
        vec![Span::Diagonal {
            x0: 9700.0,
            y0: 1500.0,
            x1: 10000.0,
            y1: 1200.0,
        }]
    );
    // Rising diagonal (SW-out to NE-out), whose cut uses both +1 and -1 faces.
    let rising_mesh = mesh_of(
        &[rect(0, 9700, 10000, 11200), rect(9700, 0, 11200, 10000)],
        280.0,
        3.0,
        &[],
    );
    let rising_runs: Vec<&mesh::Run> = rising_mesh
        .sections
        .iter()
        .filter(|s| matches!(s.span, Span::Diagonal { .. }))
        .collect();
    assert_eq!(rising_runs.len(), 1);
    assert_eq!(
        rising_runs[0].span,
        Span::Diagonal {
            x0: 9700.0,
            y0: 9700.0,
            x1: 10000.0,
            y1: 10000.0,
        }
    );
    assert!(rising_runs[0].faces.iter().any(|&(_, s)| s == 1));
    assert!(rising_runs[0].faces.iter().any(|&(_, s)| s == -1));
    // Overlaps wider than a wire, full-width L-bends, and corner-touching
    // shapes leave no narrow diagonal.
    for other in [
        rect(8800, 300, 10300, 10300),
        rect(8500, 0, 10000, 10000),
        rect(9700, 1200, 10000, 11200),
        rect(10000, 1500, 11500, 11500),
    ] {
        assert_eq!(diagonals(&[a, other]), Vec::new(), "{other}");
    }
    // A small third shape over the overlap widens the neck from 0.424 um to
    // 0.707 um, still narrower than the 1.5 um wires: all four opposing
    // concave-corner pairs across the stepped overlap are detected on the
    // merged union.
    let partial = [a, b, rect(9500, 1000, 10200, 1700)];
    assert_eq!(
        diagonals(&partial),
        vec![
            Span::Diagonal {
                x0: 9500.0,
                y0: 1500.0,
                x1: 10000.0,
                y1: 1000.0,
            },
            Span::Diagonal {
                x0: 9500.0,
                y0: 1500.0,
                x1: 10200.0,
                y1: 1200.0,
            },
            Span::Diagonal {
                x0: 9700.0,
                y0: 1700.0,
                x1: 10000.0,
                y1: 1000.0,
            },
            Span::Diagonal {
                x0: 9700.0,
                y0: 1700.0,
                x1: 10200.0,
                y1: 1200.0,
            },
        ]
    );
    // Filling the L-corner removes the opposing concave corner altogether.
    let full_l = [a, b, rect(9700, 0, 11200, 1500)];
    assert_eq!(diagonals(&full_l), Vec::new());
    // Exact geometry from the dac_driver vss bug report: a 0.28 x 0.90 um
    // buried shape inside a 0.50 x 2.50 um pin column plus a 0.38 x 0.62 um
    // parent landing pad. The merged union has no narrow diagonal at all.
    let buried = rect(-218580, 1050, -218300, 1950);
    let pad = rect(-218780, 505, -218400, 1125);
    let column = rect(-218580, 0, -218080, 2500);
    assert_eq!(diagonals(&[buried, pad, column]), Vec::new());
    // Three non-overlapping rectangles forming a diagonal narrowing (a 1.0 um
    // left wire, a 0.5 um middle bar, and a 1.0 um right wire offset by 0.8 um)
    // is caught on the merged union even though no two rectangles overlap.
    let staircase = [
        rect(-5000, 0, 0, 1000),
        rect(0, 0, 500, 1800),
        rect(500, 800, 5000, 1800),
    ];
    assert_eq!(
        diagonals(&staircase),
        vec![Span::Diagonal {
            x0: 0.0,
            y0: 1000.0,
            x1: 500.0,
            y1: 800.0,
        }]
    );
    // A '+' crossing and a comb rail with opposite-side narrower teeth produce
    // no diagonal cross-sections.
    let cross = [rect(-5000, 0, 5000, 1000), rect(0, -5000, 2000, 5000)];
    assert_eq!(diagonals(&cross), Vec::new());
    let mut comb = vec![rect(0, 0, 1000, 20000)];
    for k in 0..10 {
        comb.push(rect(-1000, k * 2000, 0, k * 2000 + 500));
        comb.push(rect(1000, k * 2000 + 1000, 2000, k * 2000 + 1500));
    }
    assert_eq!(diagonals(&comb), Vec::new());
    // Two opposing concave corners whose connecting segment grazes an empty
    // cutout are not falsely treated as visible across metal.
    let framed = [
        // Wide arms meeting at (0, 2000) NW-out and (2000, 0) SE-out, with an
        // empty 1000 x 1000 cutout at [1000, 2000] x [1000, 2000] touching the
        // midpoint (1000, 1000) of the diagonal (0, 2000)-(2000, 0).
        rect(-5000, 0, 1000, 2000),
        rect(0, -5000, 2000, 1000),
        rect(0, 2000, 1000, 7000),
        rect(2000, 0, 7000, 1000),
    ];
    assert!(!diagonals(&framed).contains(&Span::Diagonal {
        x0: 0.0,
        y0: 2000.0,
        x1: 2000.0,
        y1: 0.0,
    }));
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
        &mut MOST_CELLS.clone(),
    )
    .expect("a builder");
    builder.cuts().expect("its cuts");
    let ends = builder.ends.clone();
    let mut found = Vec::new();
    for (below, above) in ends {
        let roots: HashSet<usize> = [builder.nodes.find(below), builder.nodes.find(above)].into();
        let mut cells: HashMap<String, Vec<[f64; 4]>> = HashMap::new();
        let meshes: Vec<(String, Vec<(Mesh, usize)>)> = (builder.meshes.iter())
            .map(|(layer, pieces)| (layer.to_string(), pieces.clone()))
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

fn infinity() -> Raised {
    Raised::Overflow("cannot convert float infinity to integer".to_string())
}

/// Lines that round to one float make a rectangle of no width, whose
/// count of cells across, `math.ceil` of an infinity, the Python refused.
#[test]
fn a_rectangle_of_no_width_raises_as_math_ceil_did() {
    let at = 1i64 << 60;
    let found = meshed(&[rect(at, 0, at + 1024, 1000)], 1.0, 3.0, &[], MOST_CELLS);
    assert_eq!(found, Err(infinity()));
    // Its height across, the same.
    let found = meshed(&[rect(0, at, 1000, at + 1024)], 1.0, 3.0, &[], MOST_CELLS);
    assert_eq!(found, Err(infinity()));
}

/// A count of lines that isn't finite, or a size of nought, raises as the
/// Python's division and `math.ceil` did; a negative size refines nothing,
/// as there.
#[test]
fn a_count_of_lines_raises_as_the_python_did() {
    assert_eq!(mesh::lines(&[0, 10], 1e-310), Err(infinity()));
    assert_eq!(
        mesh::lines(&[0, 10], f64::NAN),
        Err(Raised::Value(
            "cannot convert float NaN to integer".to_string()
        ))
    );
    for size in [0.0, -0.0] {
        assert_eq!(
            mesh::lines(&[0, 10], size),
            Err(Raised::ZeroDivision("float division by zero".to_string()))
        );
    }
    assert_eq!(lines_of(&[0, 10], -1.0), vec![0.0, 10.0]);
}

/// Counts past the bounds are refused before anything is allocated: lines,
/// the grid's rectangles and the cells.
#[test]
fn counts_past_the_bounds_raise_a_memory_error() {
    fn memory<T>(found: Result<T, Raised>) -> bool {
        matches!(found, Err(Raised::Memory(_)))
    }
    assert!(memory(mesh::lines(&[0, 1 << 40], 1.0)));
    let grid = meshed(&[rect(0, 0, 1 << 14, 1 << 15)], 1.0, 3.0, &[], MOST_CELLS);
    assert!(memory(grid));
    let tall = meshed(&[rect(0, 0, 1, 1_000_000_000)], 1e12, 3.0, &[], MOST_CELLS);
    assert!(memory(tall));
    // The cells left to the cell's other nets bound each mesh.
    let few = meshed(&[rect(0, 0, 1000, 100)], 1e12, 3.0, &[], 3);
    assert!(memory(few));
    assert!(meshed(&[rect(0, 0, 1000, 100)], 1e12, 3.0, &[], 4).is_ok());
}

/// A negative aspect, which no caller passes and of which the Python made
/// blocks of no cells, is refused.
#[test]
fn a_negative_aspect_is_refused() {
    let found = meshed(&[rect(0, 0, 1000, 100)], 1e12, -1.0, &[], MOST_CELLS);
    assert!(matches!(found, Err(Raised::Value(_))));
}

/// A piece whose lines all round to one float has no cell, where the
/// Python took its first node: an IndexError.
#[test]
fn a_piece_of_no_cell_raises_an_index_error() {
    let at = 1i64 << 60;
    let found = networks(
        &cell(
            vec![shape("m1", rect(at, 0, at + 4, 1000), "a")],
            Vec::new(),
        ),
        &rules(),
        1e9,
        MESH_ASPECT,
        None,
    );
    assert_eq!(
        found.map(|_| ()),
        Err(Raised::Index("list index out of range".to_string()))
    );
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
        1e9,
        MESH_ASPECT,
        None,
    );
    assert_eq!(
        found.map(|_| ()),
        Err(Raised::Overflow(PAST_64_BITS.to_string()))
    );
}

/// A pin's end whose nanometre square passes 64 bits raises the
/// OverflowError of `Rect`'s edge, in its words.
#[test]
fn a_pin_s_end_past_64_bits_raises_as_rect_did() {
    let (x0, x1) = (i64::MAX - 4096, i64::MAX);
    let pin = Pin {
        net: "a".into(),
        layer: "m1".into(),
        rect: rect(x0, 0, x1, 2),
    };
    let found = networks(
        &cell(vec![shape("m1", rect(x0, 0, x1, 4096), "a")], vec![pin]),
        &rules(),
        1e9,
        MESH_ASPECT,
        None,
    );
    assert_eq!(
        found.map(|_| ()),
        Err(Raised::Overflow(
            "9223372036854775808: an edge past the 64 bits that a Rect holds".to_string()
        ))
    );
}

/// An index refuses more entries than its bound, before it adds any; and
/// a rectangle over more squares than it holds finds the same as each of
/// its squares would.
#[test]
fn the_index_is_bounded_and_finds_the_same_either_way() {
    let mut index = Index::default();
    let huge = rect(0, 0, 1 << 40, 1 << 40);
    assert!(matches!(index.add(0, &huge), Err(Raised::Memory(_))));
    assert_eq!(index.entries, 0);
    index.add(1, &rect(0, 0, 10, 10)).expect("added");
    index
        .add(2, &rect(10_000, 10_000, 10_010, 10_010))
        .expect("added");
    assert_eq!(index.near(&huge), vec![1, 2]);
    assert_eq!(index.near(&rect(0, 0, 3000, 3000)), vec![1]);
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
        &mut MOST_CELLS.clone(),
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
fn peak_of<T>(f: impl FnOnce() -> T) -> (T, usize) {
    use std::sync::atomic::Ordering::Relaxed;
    let before = LIVE.load(Relaxed);
    PEAK.store(before, Relaxed);
    let found = f();
    (found, PEAK.load(Relaxed) - before)
}

/// Each count is refused before what it counts is made: a grid of
/// 8,388,608 by 33 rectangles before its 8,388,609 lines (64 MiB), cells
/// before the grid's rectangles are divided into them, and lines before
/// any line.
#[test]
fn a_count_is_refused_before_what_it_counts_is_allocated() {
    let (grid, held) = peak_of(|| meshed(&[rect(0, 0, 1 << 23, 33)], 1.0, 3.0, &[], MOST_CELLS));
    assert!(matches!(grid, Err(Raised::Memory(_))), "{grid:?}");
    assert!(held < 64 << 10, "{held} bytes");
    let (tall, held) =
        peak_of(|| meshed(&[rect(0, 0, 1, 1_000_000_000)], 1e12, 3.0, &[], MOST_CELLS));
    assert!(matches!(tall, Err(Raised::Memory(_))), "{tall:?}");
    assert!(held < 64 << 10, "{held} bytes");
    let (lines, held) = peak_of(|| mesh::lines(&[0, 1 << 40], 1.0));
    assert!(matches!(lines, Err(Raised::Memory(_))), "{lines:?}");
    assert!(held < 64 << 10, "{held} bytes");
    // A mesh that passes holds what it makes.
    let (fine, held) = peak_of(|| meshed(&[rect(0, 0, 1000, 1000)], 10.0, 3.0, &[], MOST_CELLS));
    assert_eq!(fine.expect("meshed").cells.len(), 10_000);
    assert!(held > 10_000 * 32, "{held} bytes");
}

/// A negative aspect's refusal comes after the size's errors, which keep
/// the Python's precedence.
#[test]
fn the_size_s_errors_come_before_a_negative_aspect_s() {
    let piece = [rect(0, 0, 1000, 100)];
    assert_eq!(
        meshed(&piece, 0.0, -1.0, &[], MOST_CELLS).map(|_| ()),
        Err(Raised::ZeroDivision("float division by zero".to_string()))
    );
    assert_eq!(
        meshed(&piece, f64::NAN, -1.0, &[], MOST_CELLS).map(|_| ()),
        Err(Raised::Value(
            "cannot convert float NaN to integer".to_string()
        ))
    );
    assert!(matches!(
        meshed(&piece, 1e12, -1.0, &[], MOST_CELLS),
        Err(Raised::Value(words)) if words.contains("aspect")
    ));
}
