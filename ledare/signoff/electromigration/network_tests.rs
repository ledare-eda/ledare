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
            x0: 9700,
            y0: 1500,
            x1: 10000,
            y1: 1200,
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
            x0: 9700,
            y0: 9700,
            x1: 10000,
            y1: 10000,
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
                x0: 9500,
                y0: 1500,
                x1: 10000,
                y1: 1000,
            },
            Span::Diagonal {
                x0: 9500,
                y0: 1500,
                x1: 10200,
                y1: 1200,
            },
            Span::Diagonal {
                x0: 9700,
                y0: 1700,
                x1: 10000,
                y1: 1000,
            },
            Span::Diagonal {
                x0: 9700,
                y0: 1700,
                x1: 10200,
                y1: 1200,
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
            x0: 0,
            y0: 1000,
            x1: 500,
            y1: 800,
        }]
    );
    // A '+' crossing whose arms carry current (cuts on all four ends) keeps
    // both diagonals because two arms entering can sum past the diagonal's
    // width (1000 + 2000 > hypot(2000, 1000)). Without cuts or pins, the arms
    // are source-free dead-end stubs so KCL soundly prunes both diagonals, as
    // it also does for a comb rail with opposite-side narrower teeth.
    let cross = [rect(-5000, 0, 5000, 1000), rect(0, -5000, 2000, 5000)];
    assert_eq!(diagonals(&cross), Vec::new());
    let cross_cuts = [
        rect(-4900, 200, -4700, 800),
        rect(4700, 200, 4900, 800),
        rect(500, -4900, 1500, -4700),
        rect(500, 4700, 1500, 4900),
    ];
    let cross_diags: Vec<Span> = mesh::meshed(&cross, 500.0, 2.0, &cross_cuts, mesh::MOST_CELLS)
        .unwrap()
        .sections
        .into_iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(
        cross_diags,
        vec![
            Span::Diagonal {
                x0: 0,
                y0: 0,
                x1: 2000,
                y1: 1000,
            },
            Span::Diagonal {
                x0: 0,
                y0: 1000,
                x1: 2000,
                y1: 0,
            },
        ]
    );
    let mut comb = vec![rect(0, 0, 1000, 20000)];
    for k in 0..10 {
        comb.push(rect(-1000, k * 2000, 0, k * 2000 + 500));
        comb.push(rect(1000, k * 2000 + 1000, 2000, k * 2000 + 1500));
    }
    assert_eq!(diagonals(&comb), Vec::new());
    // Corner-grazing visibility checks (falling and rising): two wide arms
    // whose 1414 nm diagonal passes the orthogonal-width bound, with a 100 x 100
    // empty hole placed either 1 nm clear of the midpoint (visible) or touching
    // the exact midpoint (not visible).
    let falling_with_hole = |gap: i64| -> Vec<Rect> {
        let h0 = 500 + gap;
        let h1 = 600 + gap;
        vec![
            rect(-5000, -2000, 1000, h0),
            rect(-5000, h0, h0, 1000),
            rect(0, 0, h0, 3000),
            rect(h0, 0, 6000, h0),
            rect(h1, h0, 6000, 3000),
            rect(0, h1, 6000, 3000),
        ]
    };
    let falling_target = Span::Diagonal {
        x0: 0,
        y0: 1000,
        x1: 1000,
        y1: 0,
    };
    assert!(diagonals(&falling_with_hole(1)).contains(&falling_target));
    assert!(!diagonals(&falling_with_hole(0)).contains(&falling_target));

    let rising_with_hole = |gap: i64| -> Vec<Rect> {
        let hx0 = 500 + gap;
        let hx1 = 600 + gap;
        let hy0 = 400 - gap;
        let hy1 = 500 - gap;
        vec![
            rect(-5000, hy1, 1000, 3000),
            rect(-5000, 0, hx0, hy1),
            rect(0, -2000, hx0, 1000),
            rect(hx0, hy1, 6000, 1000),
            rect(hx1, -2000, 6000, hy1),
            rect(0, -2000, 6000, hy0),
        ]
    };
    let rising_target = Span::Diagonal {
        x0: 0,
        y0: 0,
        x1: 1000,
        y1: 1000,
    };
    assert!(diagonals(&rising_with_hole(1)).contains(&rising_target));
    assert!(!diagonals(&rising_with_hole(0)).contains(&rising_target));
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

/// Finding 5 regression: exact integer endpoints preserve diagonal width past
/// `2^53` nm where f64 rounding shifts `(b + 1, 6) -> (b + 8, 0)` from
/// `sqrt(85)` nm to `10` nm.
#[test]
fn diagonal_exact_integer_endpoints_past_2_to_53() {
    let b: i64 = 1i64 << 53;
    let piece = [
        rect(b - 1000, -100, b + 8, 6),
        rect(b + 1, 0, b + 1000, 100),
    ];
    let mesh = meshed(&piece, 100.0, 3.0, &[], MOST_CELLS).expect("meshed");
    let diags: Vec<Span> = mesh
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(
        diags,
        vec![Span::Diagonal {
            x0: b + 1,
            y0: 6,
            x1: b + 8,
            y1: 0,
        }]
    );
    assert!(
        (diags[0].length() - 85_f64.sqrt()).abs() < 1e-12,
        "expected sqrt(85), got {}",
        diags[0].length()
    );
}

/// Finding 3 regression: diagonal discovery and face-entry budgets refuse
/// unbounded work cleanly with `Raised::Memory`, and the 1D strip cut matches
/// a brute-force 2D cell-side scan on multi-block falling and rising corners.
#[test]
fn diagonal_budgets_and_1d_strip_equivalence() {
    // 1. 1D strip cut equivalence against brute-force 2D cell-side scan for
    // both falling and rising multi-block overlaps.
    for (rects, rising) in [
        (
            [rect(0, 0, 10000, 1500), rect(9400, 900, 11200, 11200)],
            false,
        ),
        (
            [rect(0, 900, 10000, 2400), rect(9400, -8000, 11200, 1500)],
            true,
        ),
    ] {
        let mesh = meshed(&rects, 150.0, 2.0, &[], MOST_CELLS).expect("meshed");
        let diag = mesh
            .sections
            .iter()
            .find(|s| matches!(s.span, Span::Diagonal { .. }))
            .expect("diagonal section");
        let Span::Diagonal { x0, y0, x1, y1 } = diag.span else {
            unreachable!()
        };
        let (x_p, x_q) = (x0 as f64, x1 as f64);
        let (y_lo, y_hi) = (y0.min(y1) as f64, y0.max(y1) as f64);
        let (dx, h) = (x_q - x_p, y_hi - y_lo);
        let is_high = |k: usize| -> bool {
            let c = mesh.cells[k];
            let (cx, cy) = ((c[0] + c[2]) * 0.5, (c[1] + c[3]) * 0.5);
            if x_p <= cx && cx <= x_q && y_lo <= cy && cy <= y_hi {
                let ox = (c[0] - x_p) + (c[2] - x_q);
                let oy = (c[1] - y_lo) + (c[3] - y_hi);
                (if rising {
                    ox * h - oy * dx
                } else {
                    ox * h + oy * dx
                }) > 0.0
            } else if rising {
                (cx >= x_q && cy <= y_hi) || (cx >= x_p && cy <= y_lo)
            } else {
                (cx >= x_q && cy >= y_lo) || (cx >= x_p && cy >= y_hi)
            }
        };
        let mut expected: Vec<(usize, i8)> = Vec::new();
        for f in 0..mesh.a.len() {
            let sa = is_high(mesh.a[f]) as i8;
            let sb = is_high(mesh.b[f]) as i8;
            if sb != sa {
                expected.push((f, sb - sa));
            }
        }
        assert_eq!(diag.faces, expected, "rising={rising}");
    }

    // 2. Explicit DiagonalBudget caps refuse steps, diagonals, and face entries
    // before unbounded allocation.
    let staircase = [
        rect(0, 0, 10000, 1500),
        rect(9700, 1200, 11200, 11200),
        rect(9500, 1000, 10200, 1700),
    ];
    let prune = LayerSections::CurrentDensity(1.0);
    let mut tight_steps = DiagonalBudget {
        steps_left: 2,
        ..DiagonalBudget::default()
    };
    assert!(matches!(
        mesh::meshed_raw(
            &staircase,
            200.0,
            2.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            prune,
            &mut tight_steps,
        ),
        Err(Raised::Memory(msg)) if msg.contains("steps")
    ));
    let mut tight_diags = DiagonalBudget {
        diagonals_left: 1,
        ..DiagonalBudget::default()
    };
    let raw = mesh::meshed_raw(
        &staircase,
        200.0,
        2.0,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        prune,
        &mut tight_diags,
    )
    .expect("raw");
    let mut nodes = Sets::default();
    for _ in 0..raw.mesh.cells.len() {
        nodes.add();
    }
    assert!(matches!(
        raw.finalize_diagonals(
            "m1",
            "a",
            0,
            &mut |n| nodes.find(n),
            &[],
            &mut mesh::LazyRectTree::empty(),
            prune,
            &mut tight_diags
        ),
        Err(Raised::Memory(msg)) if msg.contains("diagonal cross-sections")
    ));
    let mut tight_faces = DiagonalBudget {
        faces_left: 1,
        ..DiagonalBudget::default()
    };
    let raw = mesh::meshed_raw(
        &staircase,
        200.0,
        2.0,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        prune,
        &mut tight_faces,
    )
    .expect("raw");
    assert!(matches!(
        raw.finalize_diagonals(
            "m1",
            "a",
            0,
            &mut |n| nodes.find(n),
            &[],
            &mut mesh::LazyRectTree::empty(),
            prune,
            &mut tight_faces
        ),
        Err(Raised::Memory(msg)) if msg.contains("face entries")
    ));

    // Exhausting `steps_left` after discovery must fail `collect_specials` and
    // `finalize_diagonals` before scanning the mesh or emitting any diagonal.
    let mut after_discovery = DiagonalBudget::default();
    let raw = mesh::meshed_raw(
        &staircase,
        200.0,
        2.0,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        prune,
        &mut after_discovery,
    )
    .expect("raw");
    assert!(!raw.diagonals.is_empty());
    let mut zero_steps = DiagonalBudget {
        steps_left: 0,
        ..DiagonalBudget::default()
    };
    assert!(matches!(
        mesh::collect_specials(
            &raw.mesh,
            0,
            &mut |n| nodes.find(n),
            &HashSet::new(),
            &HashMap::new(),
            &mut zero_steps,
        ),
        Err(Raised::Memory(msg)) if msg.contains("steps")
    ));
    assert!(matches!(
        raw.finalize_diagonals(
            "m1",
            "a",
            0,
            &mut |n| nodes.find(n),
            &[],
            &mut mesh::LazyRectTree::empty(),
            prune,
            &mut zero_steps,
        ),
        Err(Raised::Memory(msg)) if msg.contains("steps")
    ));

    // Cloning pin points in `collect_specials` must charge `steps_left`.
    let many_pins: HashMap<usize, Vec<(i128, i128)>> =
        HashMap::from([(nodes.find(0), vec![(0, 0); 1024])]);
    let mut pin_budget = DiagonalBudget {
        steps_left: raw.mesh.cells.len() * 2 + 16,
        ..DiagonalBudget::default()
    };
    assert!(matches!(
        mesh::collect_specials(
            &raw.mesh,
            0,
            &mut |n| nodes.find(n),
            &HashSet::new(),
            &many_pins,
            &mut pin_budget,
        ),
        Err(Raised::Memory(msg)) if msg.contains("steps")
    ));

    // Obstacle BVH construction and queries during discovery must charge `steps_left`.
    // Use an overlap whose orthogonal overhang satisfies `cutset_fits` so
    // `pair_certificates` queries `extra_obstacles`.
    let prunable_corner = [rect(0, 0, 1000, 300), rect(400, 100, 1200, 1200)];
    let mut bare_budget = DiagonalBudget::default();
    let _ = mesh::meshed_raw(
        &prunable_corner,
        200.0,
        2.0,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        prune,
        &mut bare_budget,
    )
    .expect("bare");
    let many_obstacles: Vec<[f64; 4]> = (0..128)
        .map(|k| {
            let x = (450 + k * 4) as f64;
            let y = (100 + k) as f64;
            [x, y, x + 2.0, y + 2.0]
        })
        .collect();
    let mut obstacle_budget = DiagonalBudget::default();
    let _ = mesh::meshed_raw(
        &prunable_corner,
        200.0,
        2.0,
        &[],
        &mut mesh::LazyRectTree::from_rects(many_obstacles),
        MOST_CELLS,
        prune,
        &mut obstacle_budget,
    )
    .expect("with obstacles");
    assert!(
        obstacle_budget.steps_left < bare_budget.steps_left,
        "obstacle BVH work must deduct from steps_left ({} vs {})",
        obstacle_budget.steps_left,
        bare_budget.steps_left
    );

    // Exhausting `steps_left` after collection (enough steps to collect items
    // but not to build the BVH) must fail BEFORE reserving item or node buffers.
    let big_count = 1usize << 20;
    let mut big_lazy =
        mesh::LazyRectTree::lazy(big_count, move || vec![[0.0, 0.0, 1.0, 1.0]; big_count]);
    let mut collection_only = DiagonalBudget {
        steps_left: big_count,
        ..DiagonalBudget::default()
    };
    let (res, held) = peak_of(|| big_lazy.any_touches(&[0.0, 0.0, 1.0, 1.0], &mut collection_only));
    assert!(matches!(res, Err(Raised::Memory(msg)) if msg.contains("steps")));
    assert!(
        held < 64 << 10,
        "lazy BVH reserved buffer before checking build budget: {held} bytes"
    );

    // Round-6 Finding 2 regression: poly boundary weights must charge
    // `faces_left` before inserting each new root so a depleted budget stops
    // immediately without allocating per-side weight maps/vectors.
    let poly_pair = [rect(-2, 0, 10000, 2), rect(0, 1, 10002, 4)];
    let mut poly_disc = DiagonalBudget::default();
    let poly_raw = mesh::meshed_raw(
        &poly_pair,
        2.0,
        3.0,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut poly_disc,
    )
    .expect("poly raw");
    let mut poly_nodes = Sets::default();
    for _ in 0..poly_raw.mesh.cells.len() {
        poly_nodes.add();
    }
    let mut m1_budget = DiagonalBudget {
        faces_left: 5001,
        ..DiagonalBudget::default()
    };
    let (m1_res, m1_held) = peak_of(|| {
        poly_raw.finalize_diagonals(
            "m1",
            "a",
            0,
            &mut |n| poly_nodes.find(n),
            &[],
            &mut mesh::LazyRectTree::empty(),
            LayerSections::KeepAllDiagonals,
            &mut m1_budget,
        )
    });
    assert!(m1_res.is_ok(), "{:?}", m1_res.err());
    assert_eq!(m1_budget.faces_left, 0);
    let mut poly_budget = DiagonalBudget {
        faces_left: 5001,
        ..DiagonalBudget::default()
    };
    let (poly_res, poly_held) = peak_of(|| {
        poly_raw.finalize_diagonals(
            "poly",
            "a",
            0,
            &mut |n| poly_nodes.find(n),
            &[],
            &mut mesh::LazyRectTree::empty(),
            LayerSections::KeepAllDiagonals,
            &mut poly_budget,
        )
    });
    assert!(matches!(
        poly_res,
        Err(Raised::Memory(msg)) if msg.contains("face entries")
    ));
    assert!(
        poly_held <= m1_held + (64 << 10),
        "poly boundary weights allocated past depleted faces_left: poly={poly_held} vs m1={m1_held}"
    );
}

/// Round-6 Finding 1 regression: opposing concave corners whose y coordinates
/// cannot form a diagonal must be filtered by both coordinates in
/// `O((L + R) log R)` without enumerating non-qualifying pairs or exhausting
/// `MOST_DIAGONAL_STEPS`, in both pruned and unpruned modes.
#[test]
fn non_staggered_corner_pairs_do_not_exhaust_diagonal_budget() {
    let tabs = 8_192i64;
    let pitch = 500i64;
    let tab_w = 250i64;
    let left_span = tabs * pitch;
    let bridge_x0 = left_span;
    let bridge_x1 = bridge_x0 + 500;
    let right_x0 = bridge_x1;
    let right_x1 = right_x0 + tabs * pitch;

    let mut rects = Vec::with_capacity((tabs * 2 + 4) as usize);
    // Left rail [0, left_span] x [0, 500], full-height bridge [bridge_x0, bridge_x1] x [0, 1000],
    // right rail [right_x0, right_x1] x [500, 1000].
    rects.push(rect(0, 0, bridge_x1, 500));
    rects.push(rect(bridge_x0, 0, bridge_x1, 1000));
    rects.push(rect(bridge_x0, 500, right_x1, 1000));
    for k in 0..tabs {
        let lx0 = k * pitch + 100;
        rects.push(rect(lx0, 500, lx0 + tab_w, 1000));
        let rx0 = right_x0 + k * pitch + 100;
        rects.push(rect(rx0, 0, rx0 + tab_w, 500));
    }

    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &rects,
            500.0,
            3.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("mode {mode:?} failed: {e:?}"));
        assert!(raw.diagonals.is_empty(), "mode {mode:?}");
    }

    // Also add one higher tab on the far right overlapping the last downward
    // tab (`right_x1 - 400..right_x1 - 150`) so `b`-ranges overlap across all
    // 8,192 tabs while only 1 staggered falling pair exists — exercises the
    // `BTreeMap` sweep path in `for_each_staggered_pair`.
    rects.push(rect(right_x1 - 200, 1000, right_x1, 1500));
    for (mode, expected) in [
        (LayerSections::CurrentDensity(1.0), 0usize),
        (LayerSections::KeepAllDiagonals, 1usize),
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &rects,
            500.0,
            3.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("shifted-y mode {mode:?} failed: {e:?}"));
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS / 2,
            "mode {mode:?} spent too many steps: {} left",
            budget.steps_left
        );
        assert_eq!(raw.diagonals.len(), expected, "shifted-y mode {mode:?}");
    }
}

/// Round-4 Finding 2 regression: many disjoint rectangular pieces with pins on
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
        let nets = networks(&cell(shapes, Vec::new()), &rules(), 1.0, 3.0, None).expect("networks");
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

    // 2. Stacked multi-cut dead-end pad on a straight 140 nm vertical wire (Rule 2).
    let mut stacked_pad = vec![
        shape("m1", rect(60, 0, 200, 3000), "a"),
        shape("m1", rect(0, 400, 260, 2600), "a"),
        shape("m2", rect(0, 400, 260, 2600), "a"),
    ];
    for k in 0..4 {
        let y0 = 500 + k * 500;
        stacked_pad.push(shape("via", rect(45, y0, 215, y0 + 170), "a"));
    }
    assert_eq!(diag_spans(stacked_pad), Vec::new());

    // 3. Tapped horizontal rail with centerline row of contacts (Rule 3): long
    // shallow diagonals across the 1500 nm rail are soundly pruned.
    let mut tapped_rail = vec![
        shape("m1", rect(0, 0, 10000, 1500), "a"),
        shape("m2", rect(0, 0, 10000, 1500), "a"),
    ];
    for k in 0..8 {
        let x = 500 + k * 1000;
        tapped_rail.push(shape("m1", rect(x, 1500, x + 200, 3000), "a"));
        tapped_rail.push(shape("m1", rect(x + 100, -1500, x + 300, 0), "a"));
    }
    for k in 0..20 {
        let x = 200 + k * 450;
        tapped_rail.push(shape("via", rect(x, 665, x + 170, 835), "a"));
    }
    let long_diags: Vec<Span> = diag_spans(tapped_rail)
        .into_iter()
        .filter(|s| s.length() > 2000.0)
        .collect();
    assert_eq!(long_diags, Vec::new());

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

/// Pruning certificates use `Span::Diagonal::length` (`portable_hypot`), matching
/// reported diagonal length bit for bit even where native `f64::hypot` rounds 1 ULP
/// higher (`5_014_049_949_260_864` vs `5_014_049_949_260_863` nm).
#[test]
fn pruning_uses_portable_hypot_length() {
    let dx: i64 = 4_345_284_283_225_751;
    let dy: i64 = 2_501_839_601_500_092;
    let reported_len: i64 = 5_014_049_949_260_863;
    let native_hypot_len: i64 = 5_014_049_949_260_864;
    let diag = Span::Diagonal {
        x0: 0,
        y0: dy,
        x1: dx,
        y1: 0,
    };
    assert_eq!(diag.length(), reported_len as f64);

    // Axis overhang equal to native `f64::hypot` (1 nm wider than `portable_hypot`)
    // must NOT prune the diagonal.
    let kept_rects = [
        rect(-1_000_000_000_000_000, dy - native_hypot_len, dx, dy),
        rect(0, 0, dx + 6_000_000_000_000_000, dy + 6_000_000_000_000_000),
    ];
    let kept = meshed(&kept_rects, 1e17, 100.0, &[], MOST_CELLS).expect("meshed");
    let kept_diags: Vec<Span> = kept
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(kept_diags, vec![diag]);

    // Shrinking the west overhang by 1 nm to match `portable_hypot` allows pruning.
    let pruned_rects = [
        rect(-1_000_000_000_000_000, dy - reported_len, dx, dy),
        rect(0, 0, dx + 6_000_000_000_000_000, dy + 6_000_000_000_000_000),
    ];
    let pruned = meshed(&pruned_rects, 1e17, 100.0, &[], MOST_CELLS).expect("meshed");
    let pruned_diags: Vec<Span> = pruned
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(pruned_diags, Vec::new());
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
    let full_mesh = meshed(&rects, 250.0, 3.0, &cuts, MOST_CELLS).expect("full mesh");
    let no_sec_mesh =
        mesh::meshed_with_sections(&rects, 250.0, 3.0, &cuts, MOST_CELLS, false).expect("mesh");
    assert!(!full_mesh.sections.is_empty());
    assert!(no_sec_mesh.sections.is_empty());
    assert_eq!(no_sec_mesh.xs, full_mesh.xs);
    assert_eq!(no_sec_mesh.ys, full_mesh.ys);
    assert_eq!(no_sec_mesh.blocks, full_mesh.blocks);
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

/// Round-7 Finding regression: sparse nets whose `(nx - 1) * (ny - 1)` coarse
/// grid exceeds `MOST_DIAGONAL_STEPS` must discover concave corners from
/// occupied blocks instead of scanning empty grid vertices, both when zero
/// staggered pairs exist and when a real diagonal is present.
#[test]
fn sparse_l_rail_tabs_do_not_scan_empty_grid() {
    let mut rects = Vec::with_capacity(8_202);
    rects.push(rect(0, 0, 820_200, 100));
    rects.push(rect(0, 100, 100, 820_200));
    for t in (200..=820_000i64).step_by(200) {
        rects.push(rect(t, 100, t + 100, 200));
        rects.push(rect(100, t, 200, t + 100));
    }

    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &rects,
            100.0,
            3.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("sparse L-rail mode {mode:?} failed: {e:?}"));
        assert!(raw.diagonals.is_empty(), "mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "mode {mode:?} spent too many steps on sparse grid: {} left",
            budget.steps_left
        );
    }

    let shapes: Vec<Shape> = rects.iter().map(|&r| shape("m1", r, "a")).collect();
    let built = networks(&cell(shapes, Vec::new()), &rules(), 1.0, 3.0, None)
        .expect("sparse L-rail networks");
    assert_eq!(built.len(), 1);
    assert_eq!(built[0].nodes, 24_603);
    assert!(
        built[0]
            .sections
            .iter()
            .all(|s| !matches!(s.span, Span::Diagonal { .. }))
    );

    // Adding a single corner pad at `(-50, -50, 50, 50)` introduces one visible
    // falling diagonal `(0, 50) -> (50, 0)` on the same 8,200+ x 8,200+ sparse
    // grid; both modes must find it without exhausting `DiagonalBudget`.
    let mut with_diag = rects;
    with_diag.push(rect(-50, -50, 50, 50));
    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &with_diag,
            100.0,
            3.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("sparse L-rail + diagonal mode {mode:?} failed: {e:?}"));
        let spans: Vec<(i64, i64, i64, i64)> = raw
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1))
            .collect();
        assert_eq!(spans, vec![(0, 50, 50, 0)], "mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "mode {mode:?} spent too many steps with diagonal: {} left",
            budget.steps_left
        );
    }

    // Verify all four concave corner types emitted from a single central cell
    // (`+` junction) match identically on the sparse occupied-cell path
    // (`(nx - 1) * (ny - 1) > divided_blocks.len()`).
    let mut sparse_plus = vec![
        rect(0, 100, 300, 200),
        rect(100, 0, 200, 300),
        rect(300, 100, 6_300, 150),
        rect(100, 300, 150, 6_300),
    ];
    for t in (400..=6_100i64).step_by(200) {
        sparse_plus.push(rect(t, 150, t + 100, 180));
        sparse_plus.push(rect(150, t, 180, t + 100));
    }
    let mut plus_budget = DiagonalBudget::default();
    let plus_raw = mesh::meshed_raw(
        &sparse_plus,
        10_000.0,
        100.0,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut plus_budget,
    )
    .expect("sparse plus");
    let plus_spans: Vec<(i64, i64, i64, i64)> = plus_raw
        .diagonals
        .iter()
        .map(|d| (d.x0, d.y0, d.x1, d.y1))
        .collect();
    assert!(
        plus_spans.contains(&(100, 100, 200, 200)),
        "missing rising SW->NE diagonal from central cell: {plus_spans:?}"
    );
    assert!(
        plus_spans.contains(&(100, 200, 200, 100)),
        "missing falling NW->SE diagonal from central cell: {plus_spans:?}"
    );

    // Sparse grid where every column has many fine subdivisions inside a single
    // tall coarse row (`y = -20_000..0` subdivided 200x) must jump across fine
    // rows in `O(K_a * (log ny + log col))` instead of falling back to `ny` per
    // column.
    let mut subdivided = Vec::with_capacity(8_203);
    subdivided.push(rect(0, -20_000, 820_200, 100));
    subdivided.push(rect(0, 100, 100, 820_200));
    for t in (200..=820_000i64).step_by(200) {
        subdivided.push(rect(t, 100, t + 100, 200));
        subdivided.push(rect(100, t, 200, t + 100));
    }
    let mut sub_budget = DiagonalBudget::default();
    let sub_raw = mesh::meshed_raw(
        &subdivided,
        100.0,
        3.0,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::CurrentDensity(1.0),
        &mut sub_budget,
    )
    .expect("subdivided sparse L-rail");
    assert!(sub_raw.diagonals.is_empty());
    assert!(
        sub_budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
        "subdivided sparse L-rail spent too many steps: {} left",
        sub_budget.steps_left
    );
}

/// Round-8 Finding 1 regression: sparse inverted-L rails whose staggered
/// corners lie on separate arms and cannot see each other must not exhaust
/// `DiagonalBudget` in either `CurrentDensity` or `KeepAllDiagonals`, with or
/// without an extra real diagonal on the untabbed corner.
#[test]
fn sparse_inverted_l_rail_does_not_exhaust_diagonal_budget() {
    let build_inverted_l = |n: i64| -> (i64, Vec<Rect>) {
        let v = 200 * n + 200;
        let mut rects = Vec::with_capacity((2 * n + 3) as usize);
        rects.push(rect(0, v, v + 100, v + 100));
        rects.push(rect(v, 0, v + 100, v));
        for k in 1..=n {
            let t = 200 * k;
            rects.push(rect(t, v + 100, t + 100, v + 200));
            rects.push(rect(v + 100, t, v + 200, t + 100));
        }
        (v, rects)
    };

    // n = 500: both modes succeed with zero diagonals, and `networks` builds 3,005 nodes.
    let (_, rects_500) = build_inverted_l(500);
    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &rects_500,
            100.0,
            3.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("inverted-L n=500 mode {mode:?} failed: {e:?}"));
        assert!(raw.diagonals.is_empty(), "n=500 mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "n=500 mode {mode:?} spent too many steps: {} left",
            budget.steps_left
        );
    }
    let shapes_500: Vec<Shape> = rects_500.iter().map(|&r| shape("m1", r, "a")).collect();
    let built_500 =
        networks(&cell(shapes_500, Vec::new()), &rules(), 1.0, 3.0, None).expect("n=500 networks");
    assert_eq!(built_500.len(), 1);
    assert_eq!(built_500[0].nodes, 3_005);
    assert!(
        built_500[0]
            .sections
            .iter()
            .all(|s| !matches!(s.span, Span::Diagonal { .. }))
    );

    // n = 4,100: both modes succeed with zero diagonals, and adding a real
    // rising-diagonal pad `(v + 50, -50, v + 150, 50)` finds `(v + 50, 0) -> (v + 100, 50)`.
    let (v, mut rects_4100) = build_inverted_l(4_100);
    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &rects_4100,
            100.0,
            3.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("inverted-L n=4100 mode {mode:?} failed: {e:?}"));
        assert!(raw.diagonals.is_empty(), "n=4100 mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "n=4100 mode {mode:?} spent too many steps: {} left",
            budget.steps_left
        );
    }

    rects_4100.push(rect(v + 50, -50, v + 150, 50));
    for (mode, expect_pruned_count) in [
        (LayerSections::CurrentDensity(1.0), 1usize),
        (LayerSections::KeepAllDiagonals, 4_101usize),
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &rects_4100,
            100.0,
            3.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("inverted-L n=4100 + pad mode {mode:?} failed: {e:?}"));
        let spans: Vec<(i64, i64, i64, i64, bool)> = raw
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
            .collect();
        assert_eq!(
            spans.len(),
            expect_pruned_count,
            "n=4100 + pad mode {mode:?}"
        );
        assert!(
            spans.contains(&(v + 50, 0, v + 100, 50, true)),
            "missing real rising diagonal on n=4100 + pad mode {mode:?}"
        );
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "n=4100 + pad mode {mode:?} spent too many steps: {} left",
            budget.steps_left
        );
    }
}

/// Exhaustive equivalence check: the horizontal trapezoidal visibility funnel
/// (including degree-1 convex-hull chain compression) must emit the exact same
/// visible diagonal set as brute-force `visible_falling`/`visible_rising` on
/// all 65,536 `4 x 4` occupancy patterns plus multi-row corridors and holes.
#[test]
fn trapezoid_funnel_matches_brute_force_on_all_4x4_grids_and_holes() {
    for mask in 0u32..65_536 {
        let mut rects = Vec::new();
        for a in 0..4i64 {
            for b in 0..4i64 {
                if (mask & (1u32 << (a * 4 + b))) != 0 {
                    rects.push(rect(a * 100, b * 100, (a + 1) * 100, (b + 1) * 100));
                }
            }
        }
        if rects.is_empty() {
            continue;
        }
        let expected = mesh::brute_force_visible_diagonals(&rects, 1000.0, 100.0);
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &rects,
            1000.0,
            100.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut budget,
        )
        .expect("4x4 meshed_raw");
        let mut actual: Vec<(i64, i64, i64, i64, bool)> = raw
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
            .collect();
        actual.sort_unstable();
        assert_eq!(actual, expected, "mismatch on 4x4 mask {mask:#06x}");
    }

    // Multi-bend corridor + holes + non-uniform spacings exercising convex-hull
    // chain compression (`chain_portals.len() >= 4`) in both rising and falling
    // directions.
    let xs_step = [0i64, 70, 210, 290, 500, 620, 900, 1100];
    let ys_step = [0i64, 90, 170, 340, 410, 600, 770, 950];
    let mut seed = 0x1234_5678_9abc_def0u64;
    for trial in 0..256 {
        let mut rects = Vec::new();
        for a in 0..xs_step.len() - 1 {
            for b in 0..ys_step.len() - 1 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let occupied = if trial < 64 {
                    (seed >> 62) != 0 // ~75% dense -> lots of holes
                } else {
                    (seed >> 63) != 0 // ~50% dense -> long corridors & bends
                };
                if occupied {
                    rects.push(rect(xs_step[a], ys_step[b], xs_step[a + 1], ys_step[b + 1]));
                }
            }
        }
        if rects.is_empty() {
            continue;
        }
        let expected = mesh::brute_force_visible_diagonals(&rects, 10_000.0, 100.0);
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &rects,
            10_000.0,
            100.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut budget,
        )
        .expect("7x7 meshed_raw");
        let mut actual: Vec<(i64, i64, i64, i64, bool)> = raw
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
            .collect();
        actual.sort_unstable();
        assert_eq!(actual, expected, "mismatch on 7x7 trial {trial}");
    }
}

/// Round-8 Finding 2 regression: diagonal discovery must not allocate or
/// binary-search edge maps with zero remaining step budget.
#[test]
fn diagonal_discovery_respects_zero_step_budget() {
    let cuts: Vec<Rect> = (0..50_000i64)
        .map(|i| rect(2 * i, 0, 2 * i + 1, 1))
        .collect();
    // 1D strip (`y_edges.len() == 2`): returns immediately without building
    // either edge map or consuming steps.
    let mut zero_1d = DiagonalBudget {
        steps_left: 0,
        ..DiagonalBudget::default()
    };
    let raw_1d = mesh::meshed_raw(
        &[rect(0, 0, 100_000, 1)],
        100_000.0,
        3.0,
        &cuts,
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut zero_1d,
    )
    .expect("1D strip with zero steps");
    assert!(raw_1d.diagonals.is_empty());
    assert_eq!(zero_1d.steps_left, 0);

    // 2D piece (`x_edges.len() >= 3` and `y_edges.len() >= 3`): `edge_grid`
    // must fail immediately with `steps_left == 0` before allocating edge maps.
    let mut zero_2d = DiagonalBudget {
        steps_left: 0,
        ..DiagonalBudget::default()
    };
    let res_2d = mesh::meshed_raw(
        &[rect(0, 0, 100_000, 2)],
        100_000.0,
        3.0,
        &cuts,
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut zero_2d,
    );
    assert!(matches!(
        res_2d,
        Err(Raised::Memory(msg)) if msg.contains("steps")
    ));
}

/// Round-8 Finding 3 regression: a fully buried rectangle whose edge rounds
/// onto the same `f64` mesh line past `2^53` nm must not alter diagonal
/// endpoints or reported diagonal width.
#[test]
fn buried_edge_past_2_to_53_does_not_change_diagonal_width() {
    let b: i64 = 1_i64 << 53;
    let base = [rect(b, 0, b + 8, 8), rect(b + 4, 4, b + 12, 12)];
    let with_buried = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 12, 12),
        rect(b, 1, b + 3, 2),
    ];
    let with_buried_in_ne = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 12, 12),
        rect(b + 5, 4, b + 8, 12),
    ];
    let diag_spans = |rects: &[Rect], cuts: &[Rect]| -> Vec<Span> {
        let m = meshed(rects, 100.0, f64::INFINITY, cuts, MOST_CELLS).expect("meshed");
        m.sections
            .iter()
            .map(|s| s.span)
            .filter(|s| matches!(s, Span::Diagonal { .. }))
            .collect()
    };
    let expected = vec![Span::Diagonal {
        x0: b + 4,
        y0: 8,
        x1: b + 8,
        y1: 4,
    }];
    let base_diags = diag_spans(&base, &[]);
    let buried_diags = diag_spans(&with_buried, &[]);
    let ne_buried_diags = diag_spans(&with_buried_in_ne, &[]);
    let cut_collided_diags = diag_spans(&base, &[rect(b, 1, b + 3, 2)]);
    assert_eq!(base_diags, expected);
    assert_eq!(buried_diags, expected);
    assert_eq!(ne_buried_diags, expected);
    assert_eq!(cut_collided_diags, expected);
    assert_eq!(
        buried_diags[0].length().to_bits(),
        base_diags[0].length().to_bits()
    );
}

/// Round-9 Finding 1 regression: a sparse corridor with thousands of eligible
/// sources and zero visible diagonals (both when a downstream portal makes all
/// targets geometrically unreachable and when targets lie strictly right of the
/// bottleneck while interior bars also carry left-side targets) must finish well
/// within the step budget.
#[test]
fn sparse_corridor_with_sources_and_bottleneck_does_not_exhaust_budget() {
    // 1. Sol's exact 9,000-step corridor with a rising target at x = 100 behind
    // a portal x in [200, 300].
    let mut corridor = Vec::with_capacity(18_003);
    for k in 0..9_000i64 {
        corridor.push(rect(0, 200 * k, 300, 200 * k + 100));
        corridor.push(rect(-100, 200 * k + 100, 300, 200 * k + 200));
    }
    let y = 1_800_000i64;
    corridor.push(rect(200, y, 300, y + 100));
    corridor.push(rect(0, y + 100, 300, y + 200));
    corridor.push(rect(0, y + 200, 100, y + 300));

    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &corridor,
            100.0,
            3.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("corridor mode {mode:?} failed: {e:?}"));
        assert!(raw.diagonals.is_empty(), "corridor mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "corridor mode {mode:?} spent too many steps: {} left",
            budget.steps_left
        );
    }
    let shapes: Vec<Shape> = corridor.iter().map(|&r| shape("m1", r, "a")).collect();
    let built =
        networks(&cell(shapes, Vec::new()), &rules(), 1.0, 3.0, None).expect("corridor networks");
    assert_eq!(built.len(), 1);
    assert_eq!(built[0].nodes, 63_005);
    assert!(
        built[0]
            .sections
            .iter()
            .all(|s| !matches!(s.span, Span::Diagonal { .. }))
    );

    // 2. Adversarial CorridorTree test: 4,000 corridor bars where every bar
    // carries a left-side NE-out target at x = -200, every step carries a
    // SW-out source at x = 0, and a target at x = 291 sits above a flush
    // [290, 300] chimney so `e.a0 < max_target_a` (290 < 291) passes on every
    // portal, yet zero of the 4,000 sources at x = 0 can see (291, top + 10_200).
    let build_stubbed = |steps: i64| -> Vec<Rect> {
        let mut rects = Vec::with_capacity((steps as usize) * 3 + 4);
        for k in 0..steps {
            rects.push(rect(-300, 200 * k, 300, 200 * k + 100));
            rects.push(rect(-300, 200 * k + 100, -200, 200 * k + 150));
            rects.push(rect(0, 200 * k + 100, 300, 200 * k + 200));
        }
        let top = 200 * steps;
        rects.push(rect(-300, top, 300, top + 100));
        rects.push(rect(290, top + 100, 300, top + 10_100));
        rects.push(rect(200, top + 10_100, 300, top + 10_200));
        rects.push(rect(200, top + 10_200, 291, top + 10_300));
        rects
    };
    // Exact parity against brute-force visibility on a small instance.
    let small_stubbed = build_stubbed(10);
    let expected_small = mesh::brute_force_visible_diagonals(&small_stubbed, 100_000.0, 100.0);
    let mut small_budget = DiagonalBudget::default();
    let small_raw = mesh::meshed_raw(
        &small_stubbed,
        100_000.0,
        100.0,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut small_budget,
    )
    .expect("small stubbed corridor");
    let mut actual_small: Vec<(i64, i64, i64, i64, bool)> = small_raw
        .diagonals
        .iter()
        .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
        .collect();
    actual_small.sort_unstable();
    assert_eq!(actual_small, expected_small);

    // Large 4,000-step instance: all 4,001 rising sources enter CorridorTree,
    // only `(290, top + 10_100) -> (291, top + 10_200)` is visible, and >75%
    // of the step budget remains.
    let big_stubbed = build_stubbed(4_000);
    let mut big_budget = DiagonalBudget::default();
    let big_raw = mesh::meshed_raw(
        &big_stubbed,
        100_000.0,
        100.0,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut big_budget,
    )
    .expect("4000-step stubbed corridor");
    let rising_diags: Vec<(i64, i64, i64, i64)> = big_raw
        .diagonals
        .iter()
        .filter(|d| d.rising)
        .map(|d| (d.x0, d.y0, d.x1, d.y1))
        .collect();
    let top = 200 * 4_000i64;
    assert_eq!(rising_diags, vec![(290, top + 10_100, 291, top + 10_200)]);
    assert!(
        big_budget.steps_left > MOST_DIAGONAL_STEPS * 3 / 4,
        "4000-step stubbed corridor spent too many steps: {} left",
        big_budget.steps_left
    );
}

/// Round-9 Findings 2 & 3 regression: past `2^53` nm, concave corner discovery
/// and visibility must run on the exact `i64` union so `f64` rounding never
/// hides a visible diagonal, emits one crossing outside the metal, or changes
/// reported width when a rectangle is split across a sub-ULP seam.
#[test]
fn exact_i64_visibility_and_split_invariance_past_2_to_53() {
    let b: i64 = 1_i64 << 53;

    // Finding 2A: exact ray `(b+1, 0) -> (b+8, 2)` crosses `y = 1` at `b + 4.5 > b + 4`
    // (strictly inside), even though `(b+1) as f64 == b` hits the corner `(b+4, 1)`.
    let hidden_visible = [
        rect(b + 1, -1, b + 12, 0),
        rect(b - 4, 0, b + 12, 1),
        rect(b + 4, 1, b + 12, 2),
        rect(b + 4, 2, b + 8, 3),
    ];
    let expected_hidden = vec![(b + 1, 0, b + 8, 2, true)];
    assert_eq!(
        mesh::brute_force_visible_diagonals(&hidden_visible, 100.0, f64::INFINITY),
        expected_hidden
    );
    let mut budget = DiagonalBudget::default();
    let raw_hidden = mesh::meshed_raw(
        &hidden_visible,
        100.0,
        f64::INFINITY,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut budget,
    )
    .expect("hidden_visible meshed_raw");
    let got_hidden: Vec<(i64, i64, i64, i64, bool)> = raw_hidden
        .diagonals
        .iter()
        .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
        .collect();
    assert_eq!(got_hidden, expected_hidden);
    // Finalizing with KeepAllDiagonals (as poly does) emits the exact diagonal;
    // adding a cut in the dead-end overhang also keeps it under CurrentDensity.
    let finalized_keep = raw_hidden
        .finalize_diagonals(
            "poly",
            "a",
            0,
            &mut |k| k,
            &[],
            &mut mesh::LazyRectTree::empty(),
            LayerSections::KeepAllDiagonals,
            &mut budget,
        )
        .expect("hidden keep_all finalize");
    assert!(finalized_keep.iter().any(|d| {
        d.run.span
            == Span::Diagonal {
                x0: b + 1,
                y0: 0,
                x1: b + 8,
                y1: 2,
            }
    }));
    // Putting two vertically stacked cuts across the 8 nm horizontal neck
    // (`b+4..b+8, 1..2` on the low side and `b+4..b+8, 0..1` on the high side)
    // invalidates every orthogonal KCL bound so CurrentDensity also keeps the
    // narrower 7.28 nm diagonal `(b+1, 0) -> (b+8, 2)`.
    let finalized_with_cut = meshed(
        &hidden_visible,
        100.0,
        f64::INFINITY,
        &[rect(b + 4, 1, b + 8, 2), rect(b + 4, 0, b + 8, 1)],
        MOST_CELLS,
    )
    .expect("hidden with cuts meshed");
    assert!(finalized_with_cut.sections.iter().any(|s| {
        s.span
            == Span::Diagonal {
                x0: b + 1,
                y0: 0,
                x1: b + 8,
                y1: 2,
            }
    }));

    // Finding 2B: exact ray `(b+3, 0) -> (b+14, 4)` crosses `y = 1` at `b + 5.75 < b + 6`
    // (outside metal), even though `(b+3) as f64 == b+4` crossed at `b + 6.5`.
    let spurious_outside = [
        rect(b + 3, -1, b + 18, 0),
        rect(b - 4, 0, b + 18, 1),
        rect(b + 6, 1, b + 18, 4),
        rect(b + 6, 4, b + 14, 5),
    ];
    assert!(
        mesh::brute_force_visible_diagonals(&spurious_outside, 100.0, f64::INFINITY).is_empty()
    );
    let mut budget = DiagonalBudget::default();
    let raw_spurious = mesh::meshed_raw(
        &spurious_outside,
        100.0,
        f64::INFINITY,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut budget,
    )
    .expect("spurious_outside meshed_raw");
    assert!(
        raw_spurious.diagonals.is_empty(),
        "spurious outside-metal diagonal emitted: {:?}",
        raw_spurious
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1))
            .collect::<Vec<_>>()
    );

    // Finding 3: splitting `(b+4, 4, b+12, 12)` into `(b+4, 4, b+5, 12)` and
    // `(b+5, 4, b+12, 12)` preserves the exact integer union and diagonal width.
    let unsplit = [rect(b, 0, b + 8, 8), rect(b + 4, 4, b + 12, 12)];
    let split_rects = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 5, 12),
        rect(b + 5, 4, b + 12, 12),
    ];
    let expected_span = vec![Span::Diagonal {
        x0: b + 4,
        y0: 8,
        x1: b + 8,
        y1: 4,
    }];
    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut b1 = DiagonalBudget::default();
        let r1 = mesh::meshed_raw(
            &unsplit,
            100.0,
            f64::INFINITY,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut b1,
        )
        .expect("unsplit");
        let mut b2 = DiagonalBudget::default();
        let r2 = mesh::meshed_raw(
            &split_rects,
            100.0,
            f64::INFINITY,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut b2,
        )
        .expect("split");
        let to_spans = |raw: &mesh::RawMesh| -> Vec<Span> {
            raw.diagonals
                .iter()
                .map(|d| Span::Diagonal {
                    x0: d.x0,
                    y0: d.y0,
                    x1: d.x1,
                    y1: d.y1,
                })
                .collect()
        };
        assert_eq!(to_spans(&r1), expected_span, "unsplit mode {mode:?}");
        assert_eq!(to_spans(&r2), expected_span, "split mode {mode:?}");
    }
    let finalized_split =
        meshed(&split_rects, 100.0, f64::INFINITY, &[], MOST_CELLS).expect("split meshed");
    let diag_spans: Vec<Span> = finalized_split
        .sections
        .iter()
        .map(|s| s.span)
        .filter(|s| matches!(s, Span::Diagonal { .. }))
        .collect();
    assert_eq!(diag_spans, expected_span);
    assert_eq!(diag_spans[0].length().to_bits(), 32.0_f64.sqrt().to_bits());

    // Sparse exact-i64 grid past 2^53 (grid_cells > MOST_PREFIX_ENTRIES = 1M):
    // exercises ExactGrid::Sparse without dense O(enx * eny) allocation or scan.
    let sbase = b + 1;
    let mut sparse_hi = Vec::with_capacity(1_102);
    sparse_hi.push(rect(sbase, 0, sbase + 120_200, 100));
    sparse_hi.push(rect(sbase, 100, sbase + 100, 120_200));
    for k in 1..=550i64 {
        let t = 200 * k;
        sparse_hi.push(rect(sbase + t, 100, sbase + t + 100, 200));
        sparse_hi.push(rect(sbase + 100, t, sbase + 200, t + 100));
    }
    let mut sparse_budget = DiagonalBudget::default();
    let sparse_raw = mesh::meshed_raw(
        &sparse_hi,
        100.0,
        3.0,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut sparse_budget,
    )
    .expect("sparse exact-i64 grid past 2^53");
    assert!(sparse_raw.diagonals.is_empty());
    assert!(
        sparse_budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
        "sparse exact-i64 spent too many steps: {} left",
        sparse_budget.steps_left
    );
}

/// Round-9 Finding 4A regression: `sort_budgeted_by` must charge every element
/// comparison to the step budget and stop immediately on budget exhaustion,
/// never exceeding the remaining step budget on any input sequence.
#[test]
fn sort_budgeted_charges_every_comparison() {
    let mut s = 4u64;
    let mut keys = Vec::with_capacity(16);
    for _ in 0..16 {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
        keys.push((s >> 32) as u32);
    }
    let mut expected = keys.clone();
    expected.sort();

    let mut actual = keys.clone();
    let mut budget = DiagonalBudget::default();
    let mut comparisons = 0usize;
    mesh::sort_budgeted_by(
        &mut actual,
        |a, b| {
            comparisons += 1;
            a.cmp(b)
        },
        || budget.take_step(),
    )
    .expect("sort succeeds with full budget");
    assert_eq!(actual, expected);
    assert_eq!(MOST_DIAGONAL_STEPS - budget.steps_left, comparisons);

    // One fewer step than needed must fail cleanly and never perform more
    // comparisons than the granted step budget.
    let mut tight = keys;
    let mut tight_budget = DiagonalBudget {
        steps_left: comparisons - 1,
        ..DiagonalBudget::default()
    };
    let mut tight_comparisons = 0usize;
    let res = mesh::sort_budgeted_by(
        &mut tight,
        |a, b| {
            tight_comparisons += 1;
            a.cmp(b)
        },
        || tight_budget.take_step(),
    );
    assert!(matches!(res, Err(Raised::Memory(_))), "{res:?}");
    assert_eq!(tight_comparisons, comparisons - 1);
    assert_eq!(tight_budget.steps_left, 0);

    // Verify exact comparison accounting, stability, and sorting correctness on
    // sorted, reverse-sorted, duplicate-heavy, and randomized inputs.
    let mut seed = 0xfeed_face_cafe_beefu64;
    let mut next_u32 = || -> u32 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as u32
    };
    let cases: Vec<Vec<(u32, usize)>> = vec![
        (0..256).map(|i| (i as u32, i)).collect(),
        (0..256)
            .rev()
            .enumerate()
            .map(|(i, k)| (k as u32, i))
            .collect(),
        (0..256).map(|i| ((i % 7) as u32, i)).collect(),
        (0..512).map(|i| (next_u32() % 64, i)).collect(),
        (0..512).map(|i| (next_u32(), i)).collect(),
    ];
    for (ci, input) in cases.iter().enumerate() {
        let mut expected = input.clone();
        expected.sort_by_key(|&(k, _)| k);
        let mut got = input.clone();
        let mut b = DiagonalBudget::default();
        let mut cmps = 0usize;
        mesh::sort_budgeted_by(
            &mut got,
            |a, b| {
                cmps += 1;
                a.0.cmp(&b.0)
            },
            || b.take_step(),
        )
        .unwrap_or_else(|e| panic!("case {ci} failed: {e:?}"));
        assert_eq!(got, expected, "case {ci} stability/order mismatch");
        assert_eq!(MOST_DIAGONAL_STEPS - b.steps_left, cmps, "case {ci}");
        if ci == 0 {
            assert_eq!(cmps, input.len() - 1, "sorted input must take n - 1 cmps");
        }
    }
}

/// Round-10 Finding 1 regression: corridors with thousands of sources feeding
/// into hundreds of successive shadowed left- or right-side blockers (including
/// alternating low-ray/high-ray Case-A/Case-B traps) must prune in polylog
/// steps per source via `ShadowEnvelope` rather than exhausting the step budget,
/// while staying 100% exact against the brute-force visibility oracle.
#[test]
fn shadowed_blocker_corridor_prunes_in_polylog_steps() {
    let build_left_shadowed = |n: i64, m: i64, unshadow_idx: Option<i64>| -> Vec<Rect> {
        let mut rects = Vec::with_capacity((2 * n + 4 * m + 1) as usize);
        for k in 0..n {
            rects.push(rect(0, 2 * k, 1, 2 * k + 1));
            rects.push(rect(-1, 2 * k + 1, 1, 2 * k + 2));
        }
        let right = 16 * m + 8;
        let mut y = 2_000_000_000i64;
        rects.push(rect(0, 2 * n, right, y));
        for k in 0..m {
            let l = 8 * m + 8 * k;
            let v = y + (3 * y + l - 1) / l;
            rects.push(rect(l, y, right, v));
            if unshadow_idx == Some(k) {
                // Push the target strictly past the tangent ray from `(l, y)`
                // (which crosses `v` near `l + 3`) while staying strictly
                // inside `right = 16 * m + 8`.
                let t_x = l + 8;
                rects.push(rect(l, v, t_x, v + 1));
                rects.push(rect(t_x + 1, v, right, v + 2));
            } else {
                rects.push(rect(l, v, l + 1, v + 1));
                rects.push(rect(l + 2, v, right, v + 2));
            }
            rects.push(rect(0, v + 2, right, v + 3));
            y = v + 3;
        }
        rects
    };

    // Exact oracle agreement on both fully-shadowed and 1-unshadowed small corridors.
    for unshadow in [None, Some(4)] {
        let small = build_left_shadowed(12, 8, unshadow);
        let expected = mesh::brute_force_visible_diagonals(&small, 1e12, f64::INFINITY);
        if unshadow.is_none() {
            assert!(expected.is_empty(), "expected 0 visible diagonals");
        } else {
            assert!(
                !expected.is_empty(),
                "expected unshadowed visible diagonals"
            );
        }
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &small,
            1e12,
            f64::INFINITY,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut budget,
        )
        .expect("small left-shadowed corridor");
        let got: Vec<(i64, i64, i64, i64, bool)> = raw
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
            .collect();
        assert_eq!(got, expected, "oracle mismatch for unshadow={unshadow:?}");
    }

    // Large Round-10 repro: 15,000 sources x 400 successive shadowed left
    // blockers. Without `ShadowEnvelope` this spent 85.4M steps and exhausted
    // `MOST_DIAGONAL_STEPS`; with `ShadowEnvelope` it finishes with >75% left.
    let large_left = build_left_shadowed(15_000, 400, None);
    for mode in [
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &large_left,
            1e12,
            f64::INFINITY,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("corridor(15_000, 400) failed in {mode:?}: {e:?}"));
        assert!(raw.diagonals.is_empty(), "mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 3 / 4,
            "corridor(15_000, 400) spent too many steps in {mode:?}: {} left",
            budget.steps_left
        );
    }

    // Symmetric right-target shadowed-blocker corridor (exact right-side dual:
    // `ray(r_k)` strictly decreases while every right `NE-out` target `(r+4, v+1)`
    // clears earlier `max_ray` yet is shadowed by `(r, y)`), exercising
    // `right_wall_hull`, `own_right_shadow`, and `parent_right_shadow`.
    let build_right_shadowed = |n: i64, m: i64, unshadow_idx: Option<i64>| -> Vec<Rect> {
        let mut rects = Vec::with_capacity((2 * n + 4 * m + 1) as usize);
        for k in 0..n {
            rects.push(rect(0, 2 * k, 1, 2 * k + 1));
            rects.push(rect(-1, 2 * k + 1, 1, 2 * k + 2));
        }
        let r0 = 8 * m;
        let mut y = 2_000_000_000i64;
        rects.push(rect(0, 2 * n, r0, y));
        for k in 0..m {
            let r = r0 + 5 * k;
            let v = y + (2 * y) / r;
            let y_next = y + (12 * y) / r;
            rects.push(rect(0, y, r, v));
            if unshadow_idx == Some(k) {
                // Step inward by 1 at `v` to create a visible right `NE-out`
                // target at `(r - 1, v)` clearing `(r, v)` and all earlier walls.
                rects.push(rect(0, v, r - 1, v + 2));
            } else {
                // Place the `NE-out` target at `(r + 4, v + 1)`: clears earlier
                // `ray(r_{k-1}, v_{k-1})` yet is strictly shadowed by `(r, v)`.
                rects.push(rect(0, v, r + 5, v + 1));
                rects.push(rect(0, v + 1, r + 4, v + 2));
            }
            rects.push(rect(0, v + 2, r + 5, y_next));
            y = y_next;
        }
        rects
    };

    for unshadow in [None, Some(3)] {
        let small_r = build_right_shadowed(10, 8, unshadow);
        let expected = mesh::brute_force_visible_diagonals(&small_r, 1e12, f64::INFINITY);
        if unshadow.is_none() {
            assert!(expected.is_empty(), "expected 0 right-shadowed diagonals");
        } else {
            assert!(!expected.is_empty(), "expected unshadowed right diagonals");
        }
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &small_r,
            1e12,
            f64::INFINITY,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut budget,
        )
        .expect("small right-shadowed corridor");
        let got: Vec<(i64, i64, i64, i64, bool)> = raw
            .diagonals
            .iter()
            .map(|d| (d.x0, d.y0, d.x1, d.y1, d.rising))
            .collect();
        assert_eq!(
            got, expected,
            "right-shadowed mismatch unshadow={unshadow:?}"
        );
    }

    let large_right = build_right_shadowed(8_000, 250, None);
    let mut right_budget = DiagonalBudget::default();
    let raw_right = mesh::meshed_raw(
        &large_right,
        1e12,
        f64::INFINITY,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut right_budget,
    )
    .expect("large right-shadowed corridor");
    assert!(raw_right.diagonals.is_empty());
    assert!(
        right_budget.steps_left > MOST_DIAGONAL_STEPS * 3 / 4,
        "large right-shadowed corridor spent too many steps: {} left",
        right_budget.steps_left
    );

    // Case-A/Case-B nested trap: each block pairs a locally-unshadowed low-ray
    // target (after a wide reset `l = 0`, defeated only by an earlier subtree's
    // `parent_left_shadow`) with a rising left wall and shadowed high-ray target.
    let build_nested_trap = |n: i64, m: i64| -> Vec<Rect> {
        let mut rects = Vec::with_capacity((2 * n + 7 * m + 4) as usize);
        for k in 0..n {
            rects.push(rect(0, 2 * k, 1, 2 * k + 1));
            rects.push(rect(-1, 2 * k + 1, 1, 2 * k + 2));
        }
        let right = 16 * m + 64;
        let mut y = 2_000_000_000i64;
        rects.push(rect(0, 2 * n, right, y));
        // Initial portal raising `min_ray` above the low-ray junk targets.
        let l_init = 4 * m;
        rects.push(rect(l_init, y, right, y + 10));
        rects.push(rect(0, y + 10, right, y + 11));
        y += 11;
        for k in 0..m {
            // Locally-unshadowed low-ray target at `x = 2` (clears `l = 0`, fails `l_init`).
            rects.push(rect(0, y, 2, y + 1));
            rects.push(rect(3, y, right, y + 2));
            rects.push(rect(0, y + 2, right, y + 3));
            y += 3;
            // Rising blocker `l` shadowing a high-ray target at `l + 1`.
            let l = 8 * m + 8 * k;
            let v = y + (3 * y + l - 1) / l;
            rects.push(rect(l, y, right, v));
            rects.push(rect(l, v, l + 1, v + 1));
            rects.push(rect(l + 2, v, right, v + 2));
            rects.push(rect(0, v + 2, right, v + 3));
            y = v + 3;
        }
        rects
    };

    let small_trap = build_nested_trap(8, 10);
    let expected_trap = mesh::brute_force_visible_diagonals(&small_trap, 1e12, f64::INFINITY);
    assert!(expected_trap.is_empty());
    let mut small_trap_budget = DiagonalBudget::default();
    let raw_small_trap = mesh::meshed_raw(
        &small_trap,
        1e12,
        f64::INFINITY,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut small_trap_budget,
    )
    .expect("small nested trap");
    assert!(raw_small_trap.diagonals.is_empty());

    let large_trap = build_nested_trap(6_000, 200);
    let mut trap_budget = DiagonalBudget::default();
    let raw_trap = mesh::meshed_raw(
        &large_trap,
        1e12,
        f64::INFINITY,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut trap_budget,
    )
    .expect("large nested Case-A/B trap");
    assert!(raw_trap.diagonals.is_empty());
    assert!(
        trap_budget.steps_left > MOST_DIAGONAL_STEPS * 3 / 4,
        "nested Case-A/B trap spent too many steps: {} left",
        trap_budget.steps_left
    );
}

/// Round-10 Finding 2 regression: past `2^53` nm, splitting a rectangle on an
/// inexact `f64` seam or adding a buried rectangle produces the exact same mesh
/// and diagonal even at finite `aspect = 3.0`, and a visible diagonal whose
/// endpoints collapse to one `f64` raises `Overflow` rather than a misleading
/// `Electromigration` error.
#[test]
fn inexact_split_buried_and_collapsed_diagonal_past_2_to_53() {
    let b: i64 = 1_i64 << 53;
    let base_x = [rect(b, 0, b + 8, 8), rect(b + 4, 4, b + 12, 12)];
    let split_x = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 5, 12),
        rect(b + 5, 4, b + 12, 12),
    ];
    let buried_x = [
        rect(b, 0, b + 8, 8),
        rect(b + 4, 4, b + 12, 12),
        rect(b, 1, b + 3, 2),
    ];
    let base_y = [rect(0, b, 8, b + 8), rect(4, b + 4, 12, b + 12)];
    let split_y = [
        rect(0, b, 8, b + 8),
        rect(4, b + 4, 12, b + 5),
        rect(4, b + 5, 12, b + 12),
    ];

    for aspect in [3.0, f64::INFINITY] {
        let m_base = meshed(&base_x, 100.0, aspect, &[], MOST_CELLS).expect("base_x");
        let m_split = meshed(&split_x, 100.0, aspect, &[], MOST_CELLS).expect("split_x");
        let m_buried = meshed(&buried_x, 100.0, aspect, &[], MOST_CELLS).expect("buried_x");
        assert_eq!(m_split.xs, m_base.xs, "split_x xs aspect={aspect}");
        assert_eq!(m_split.ys, m_base.ys, "split_x ys aspect={aspect}");
        assert_eq!(m_split.cells, m_base.cells, "split_x cells aspect={aspect}");
        assert_eq!(
            m_split.sections, m_base.sections,
            "split_x sections aspect={aspect}"
        );
        assert_eq!(m_buried.xs, m_base.xs, "buried_x xs aspect={aspect}");
        assert_eq!(m_buried.ys, m_base.ys, "buried_x ys aspect={aspect}");
        assert_eq!(
            m_buried.cells, m_base.cells,
            "buried_x cells aspect={aspect}"
        );
        assert_eq!(
            m_buried.sections, m_base.sections,
            "buried_x sections aspect={aspect}"
        );
        let diags: Vec<Span> = m_split
            .sections
            .iter()
            .map(|s| s.span)
            .filter(|s| matches!(s, Span::Diagonal { .. }))
            .collect();
        assert_eq!(
            diags,
            vec![Span::Diagonal {
                x0: b + 4,
                y0: 8,
                x1: b + 8,
                y1: 4,
            }]
        );
        assert_eq!(diags[0].length().to_bits(), 32.0_f64.sqrt().to_bits());

        let my_base = meshed(&base_y, 100.0, aspect, &[], MOST_CELLS).expect("base_y");
        let my_split = meshed(&split_y, 100.0, aspect, &[], MOST_CELLS).expect("split_y");
        assert_eq!(my_split.xs, my_base.xs, "split_y xs aspect={aspect}");
        assert_eq!(my_split.ys, my_base.ys, "split_y ys aspect={aspect}");
        assert_eq!(
            my_split.sections, my_base.sections,
            "split_y sections aspect={aspect}"
        );
    }

    // 1x1 nm overlap at 2^53 nm: exact diagonal `(b, 8) -> (b+1, 7)` collapses
    // onto one float x-coordinate and must raise `Overflow` in both modes and
    // at both finite and infinite aspect (never `Electromigration`).
    let collapsed = [rect(b - 8, 0, b + 1, 8), rect(b, 7, b + 8, 15)];
    for aspect in [3.0, f64::INFINITY] {
        for mode in [
            LayerSections::CurrentDensity(1.0),
            LayerSections::KeepAllDiagonals,
        ] {
            let mut budget = DiagonalBudget::default();
            let err = mesh::meshed_raw(
                &collapsed,
                100.0,
                aspect,
                &[],
                &mut mesh::LazyRectTree::empty(),
                MOST_CELLS,
                mode,
                &mut budget,
            );
            assert!(
                matches!(err, Err(Raised::Overflow(_))),
                "expected Overflow for collapsed diagonal (aspect={aspect}, mode={mode:?}), got {:?}",
                err.err()
            );
        }
    }
}

/// Round-10 Finding 3 regression: diagonal finalization (both poly boundary
/// weight maps and flipped-cut `cut_map` coboundary updates) must use
/// deterministic ordering so step consumption and budget boundary decisions
/// never vary across `HashMap` seeds.
#[test]
fn diagonal_finalization_budget_is_deterministic() {
    let corner = [rect(0, 0, 80, 80), rect(40, 40, 120, 120)];

    // 1. Poly boundary-weight finalization (100 iterations).
    let mut spent_poly = std::collections::BTreeSet::new();
    for _ in 0..100 {
        let mut build_budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &corner,
            2.0,
            3.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut build_budget,
        )
        .expect("poly corner raw");
        let mut fin_budget = DiagonalBudget::default();
        let built = raw
            .finalize_diagonals(
                "poly",
                "a",
                0,
                &mut |k| k,
                &[],
                &mut mesh::LazyRectTree::empty(),
                LayerSections::KeepAllDiagonals,
                &mut fin_budget,
            )
            .expect("poly finalize");
        assert_eq!(built.len(), 1);
        spent_poly.insert(MOST_DIAGONAL_STEPS - fin_budget.steps_left);
    }
    assert_eq!(
        spent_poly.len(),
        1,
        "poly finalization steps varied across runs: {spent_poly:?}"
    );
    let exact_poly_steps = *spent_poly.iter().next().expect("exact step count");
    for _ in 0..50 {
        let mut build_budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &corner,
            2.0,
            3.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut build_budget,
        )
        .expect("poly raw");
        let mut ok_budget = DiagonalBudget {
            steps_left: exact_poly_steps,
            ..DiagonalBudget::default()
        };
        assert!(
            raw.finalize_diagonals(
                "poly",
                "a",
                0,
                &mut |k| k,
                &[],
                &mut mesh::LazyRectTree::empty(),
                LayerSections::KeepAllDiagonals,
                &mut ok_budget,
            )
            .is_ok(),
            "exact budget {exact_poly_steps} must always succeed"
        );
        let mut fail_budget = DiagonalBudget {
            steps_left: exact_poly_steps - 1,
            ..DiagonalBudget::default()
        };
        let err = raw.finalize_diagonals(
            "poly",
            "a",
            0,
            &mut |k| k,
            &[],
            &mut mesh::LazyRectTree::empty(),
            LayerSections::KeepAllDiagonals,
            &mut fail_budget,
        );
        assert!(
            matches!(err, Err(Raised::Memory(_))),
            "budget {} must always fail, got {:?}",
            exact_poly_steps - 1,
            err.err()
        );
    }

    // 2. Flipped-cut (`!flips.is_empty()`) coboundary path with a cut straddling
    // cells adjacent to the staircase (50 iterations).
    let cut = [rect(54, 54, 62, 62)];
    let mut spent_flips = std::collections::BTreeSet::new();
    for _ in 0..50 {
        let mut build_budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &corner,
            4.0,
            3.0,
            &cut,
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut build_budget,
        )
        .expect("cut corner raw");
        // Merge every cell inside `cut` into one shorted cut node so `flips` is
        // exercised when finalizing the diagonal.
        let mut sets = Sets::default();
        for _ in 0..raw.mesh.cells.len() {
            sets.add();
        }
        let mut cut_cells = Vec::new();
        for (k, c) in raw.mesh.cells.iter().enumerate() {
            if c[0] >= 54.0 && c[2] <= 62.0 && c[1] >= 54.0 && c[3] <= 62.0 {
                cut_cells.push(k);
            }
        }
        assert!(cut_cells.len() >= 2, "cut should cover multiple cells");
        for &k in &cut_cells[1..] {
            sets.union(cut_cells[0], k);
        }
        let cut_roots: HashSet<usize> = [sets.find(cut_cells[0])].into_iter().collect();
        let mut fin_budget = DiagonalBudget::default();
        let specials = mesh::collect_specials(
            &raw.mesh,
            0,
            &mut |n| sets.find(n),
            &cut_roots,
            &HashMap::new(),
            &mut fin_budget,
        )
        .expect("collect specials");
        assert!(!specials.is_empty());
        let built = raw
            .finalize_diagonals(
                "m1",
                "a",
                0,
                &mut |n| sets.find(n),
                &specials,
                &mut mesh::LazyRectTree::empty(),
                LayerSections::KeepAllDiagonals,
                &mut fin_budget,
            )
            .expect("flipped finalize");
        assert_eq!(built.len(), 1);
        spent_flips.insert(MOST_DIAGONAL_STEPS - fin_budget.steps_left);
    }
    assert_eq!(
        spent_flips.len(),
        1,
        "flipped-cut finalization steps varied across runs: {spent_flips:?}"
    );
}

/// Round-10 Finding 4A regression: `Builder::build` must charge `diagonal_budget`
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
        5.0,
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
    assert_eq!(diag_count, 16);
    assert_eq!(net.section_ends.len(), 16);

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
        5.0,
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
        5.0,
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

/// Round-11 Finding 1 regression: when a concave corner's rounded coordinate
/// collapses onto an outer mesh boundary (`ip == 0`, `xs[iq] == xs[columns]`,
/// `j_lo == 0`, `ys[j_hi] == ys[rows]`) or loses an occupied neighbor block in
/// `f64`, exact discovery must raise `Raised::Overflow` rather than panicking
/// on `diag.ip - 1` during poly boundary averaging.
#[test]
fn rounded_boundary_concave_corner_raises_overflow_not_panic() {
    let b: i64 = 1_i64 << 54;
    let cases: [(&str, Vec<Rect>); 5] = [
        // Exact repro: left endpoint rounds onto mesh index 0 (`ip == 0`).
        (
            "west boundary collapse",
            vec![rect(b - 1, 0, b + 8, 8), rect(b, 4, b + 12, 12)],
        ),
        // Mirrored east boundary collapse (`xs[iq] == xs[columns]`).
        (
            "east boundary collapse",
            vec![rect(b - 12, 0, b, 8), rect(b - 8, 4, b + 1, 12)],
        ),
        // South boundary collapse (`j_lo == 0`).
        (
            "south boundary collapse",
            vec![rect(0, b - 1, 8, b + 8), rect(4, b, 12, b + 12)],
        ),
        // North boundary collapse (`ys[j_hi] == ys[rows]`).
        (
            "north boundary collapse",
            vec![rect(0, b - 12, 8, b), rect(4, b - 8, 12, b + 1)],
        ),
        // Non-boundary west foot with sub-ULP collapsed arm `[b - 1, b]`:
        // `ip == 1 > 0` but occupied west neighbor `(ip - 1, jp - 1)` is lost.
        (
            "lost west neighbor",
            vec![
                rect(b - 10, 0, b - 1, 2),
                rect(b - 1, 0, b + 8, 8),
                rect(b, 4, b + 12, 12),
            ],
        ),
    ];
    for (name, rects) in cases {
        for mode in [
            LayerSections::KeepAllDiagonals,
            LayerSections::CurrentDensity(1.0),
        ] {
            let mut budget = DiagonalBudget::default();
            let err = mesh::meshed_raw(
                &rects,
                2.0,
                f64::INFINITY,
                &[],
                &mut mesh::LazyRectTree::empty(),
                MOST_CELLS,
                mode,
                &mut budget,
            );
            assert!(
                matches!(err, Err(Raised::Overflow(_))),
                "{name} ({mode:?}): expected Overflow, got {:?}",
                err.err()
            );
        }
    }
}

/// Round-11 Finding 2 regression: when a wire layer has no configured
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
        let mut nets =
            networks(&c, &no_min_rules, 1.0, 3.0, None).expect("networks should succeed");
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

/// Round-11 Finding 3 regression: 400 nested rectangles past `2^53` nm whose
/// union is a single rectangle must canonicalize in `O(N log N)` via the
/// coverage sweep without repeatedly filling covered grid cells or exhausting
/// the diagonal budget, whether sections are disabled or enabled.
#[test]
fn nested_redundant_rectangles_past_2_to_53_do_not_exhaust_budget() {
    let b: i64 = 1_i64 << 53;
    let nested: Vec<Rect> = (0..400i64)
        .map(|k| rect(b + k, k, b + 800 - k, 800 - k))
        .collect();

    for mode in [
        LayerSections::None,
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut budget = DiagonalBudget::default();
        let raw = mesh::meshed_raw(
            &nested,
            1000.0,
            3.0,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut budget,
        )
        .unwrap_or_else(|e| panic!("400 nested rects failed in {mode:?}: {e:?}"));
        assert_eq!(raw.mesh.cells.len(), 1, "mode {mode:?}");
        assert!(raw.diagonals.is_empty(), "mode {mode:?}");
        assert!(
            budget.steps_left > MOST_DIAGONAL_STEPS * 99 / 100,
            "400 nested rects spent too many steps in {mode:?}: {} left",
            budget.steps_left
        );
    }

    // Both `networks_without_sections` and `networks` succeed cleanly with
    // `min_width_nm` unset as well.
    let nested_cell = cell(
        nested.iter().map(|&r| shape("m1", r, "a")).collect(),
        Vec::new(),
    );
    let mut no_min_rules = rules();
    no_min_rules.min_width_nm.clear();
    let without = networks_without_sections(&nested_cell, &no_min_rules, 1.0, 3.0, None)
        .expect("networks_without_sections on 400 nested rects");
    let with = networks(&nested_cell, &no_min_rules, 1.0, 3.0, None)
        .expect("networks on 400 nested rects");
    assert_eq!(without.len(), 1);
    assert_eq!(with.len(), 1);
    assert_eq!(without[0].a, with[0].a);
    assert_eq!(without[0].b, with[0].b);

    // 400 nested rectangles inside the lower arm of a corner overlap still
    // canonicalize cleanly and measure the exact diagonal `(b+400, 800)->(b+800, 400)`.
    let mut nested_corner = nested;
    nested_corner.push(rect(b + 400, 400, b + 1200, 1200));
    let mut corner_budget = DiagonalBudget::default();
    let raw_corner = mesh::meshed_raw(
        &nested_corner,
        1000.0,
        3.0,
        &[],
        &mut mesh::LazyRectTree::empty(),
        MOST_CELLS,
        LayerSections::KeepAllDiagonals,
        &mut corner_budget,
    )
    .expect("nested corner");
    assert_eq!(raw_corner.diagonals.len(), 1);
    let d = &raw_corner.diagonals[0];
    assert_eq!((d.x0, d.y0, d.x1, d.y1), (b + 400, 800, b + 800, 400));
    assert!(
        corner_budget.steps_left > MOST_DIAGONAL_STEPS * 99 / 100,
        "nested corner spent too many steps: {} left",
        corner_budget.steps_left
    );
}

/// Round-12 Finding 1 regression: a connected comb with 3,800 persistent teeth
/// past `2^53` nm plus 3,000 buried rectangles inside one tooth at distinct
/// heights must canonicalize incrementally in `O((N + S) log N)` without
/// rescanning unchanged runs, matching the bare comb in all three section modes
/// and in fallback-width `networks`.
#[test]
fn comb_with_many_buried_rects_past_2_to_53_stays_o_n_log_n() {
    let b: i64 = 1_i64 << 53;
    let teeth = 3_800i64;
    let tooth_h = 10_000i64;
    // Spine across all 3,800 teeth at y in [0, 4] plus teeth of width 4 nm on
    // 8 nm pitch (`x in [b + 8*t, b + 8*t + 4], y in [4, 10_004]`), all exact
    // in `f64` at `2^53` nm so the bare comb meshes into `3 * 3800 - 1 = 11_399`
    // cells at large `size` and infinite aspect.
    let mut bare_comb = Vec::with_capacity(teeth as usize + 1);
    bare_comb.push(rect(b, 0, b + 8 * teeth - 4, 4));
    for t in 0..teeth {
        bare_comb.push(rect(b + 8 * t, 4, b + 8 * t + 4, 4 + tooth_h));
    }

    let mut buried_comb = bare_comb.clone();
    for k in 0..3_000i64 {
        let y0 = 10 + 3 * k;
        buried_comb.push(rect(b + 1, y0, b + 3, y0 + 2));
    }

    for mode in [
        LayerSections::None,
        LayerSections::CurrentDensity(1.0),
        LayerSections::KeepAllDiagonals,
    ] {
        let mut bare_budget = DiagonalBudget::default();
        let bare_raw = mesh::meshed_raw(
            &bare_comb,
            100_000.0,
            f64::INFINITY,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut bare_budget,
        )
        .unwrap_or_else(|e| panic!("bare comb failed in {mode:?}: {e:?}"));
        assert_eq!(bare_raw.mesh.cells.len(), 11_399);

        let mut buried_budget = DiagonalBudget::default();
        let buried_raw = mesh::meshed_raw(
            &buried_comb,
            100_000.0,
            f64::INFINITY,
            &[],
            &mut mesh::LazyRectTree::empty(),
            MOST_CELLS,
            mode,
            &mut buried_budget,
        )
        .unwrap_or_else(|e| panic!("buried comb failed in {mode:?}: {e:?}"));
        assert_eq!(buried_raw.mesh.xs, bare_raw.mesh.xs, "mode {mode:?}");
        assert_eq!(buried_raw.mesh.ys, bare_raw.mesh.ys, "mode {mode:?}");
        assert_eq!(
            buried_raw.mesh.cells.len(),
            bare_raw.mesh.cells.len(),
            "mode {mode:?}"
        );
        assert_eq!(
            buried_raw.diagonals.len(),
            bare_raw.diagonals.len(),
            "mode {mode:?}"
        );
        assert!(
            buried_budget.steps_left > MOST_DIAGONAL_STEPS * 9 / 10,
            "3800-tooth comb + 3000 buried rects spent too many steps in {mode:?}: {} left",
            buried_budget.steps_left
        );
    }

    // Also verify `networks` and `networks_without_sections` with fallback
    // `min_width_nm` unset (exercises `canonical_min_feature_nm` on the comb).
    let mut no_min_rules = rules();
    no_min_rules.min_width_nm.clear();
    let bare_cell = cell(
        bare_comb.iter().map(|&r| shape("m1", r, "a")).collect(),
        Vec::new(),
    );
    let buried_cell = cell(
        buried_comb.iter().map(|&r| shape("m1", r, "a")).collect(),
        Vec::new(),
    );
    let bare_net = networks(&bare_cell, &no_min_rules, 100_000.0, f64::INFINITY, None)
        .expect("bare comb networks");
    let buried_net = networks(&buried_cell, &no_min_rules, 100_000.0, f64::INFINITY, None)
        .expect("buried comb networks");
    let buried_no_sec =
        networks_without_sections(&buried_cell, &no_min_rules, 100_000.0, f64::INFINITY, None)
            .expect("buried comb networks_without_sections");
    assert_eq!(buried_net[0].a, bare_net[0].a);
    assert_eq!(buried_net[0].b, bare_net[0].b);
    assert_eq!(buried_net[0].sections, bare_net[0].sections);
    assert_eq!(buried_no_sec[0].a, bare_net[0].a);
    assert_eq!(buried_no_sec[0].b, bare_net[0].b);
}

/// Verifies that incremental `canonical_union_strips` matches a brute-force 2D
/// exact-union grid oracle and produces pairwise-disjoint, maximally merged
/// horizontal strips across 200 randomized overlapping, abutting, and nested
/// rectangle configurations.
#[test]
fn canonical_union_strips_matches_grid_oracle_on_random_and_abutting_layouts() {
    let mut seed = 0x5eed_cafe_1234_5678u64;
    let mut next_u64 = || -> u64 {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        seed
    };

    for case in 0..200 {
        let count = 1 + (next_u64() % 24) as usize;
        let mut rects = Vec::with_capacity(count);
        for _ in 0..count {
            let x0 = (next_u64() % 10) as i64;
            let x1 = x0 + 1 + (next_u64() % 6) as i64;
            let y0 = (next_u64() % 10) as i64;
            let y1 = y0 + 1 + (next_u64() % 6) as i64;
            rects.push(rect(x0, y0, x1, y1));
        }
        // Add an abutting stacked pair and a buried rect to stress equal-y
        // `+1`/`-1` cancellation and zero-flip updates.
        if case % 2 == 0 {
            rects.push(rect(0, 2, 12, 5));
            rects.push(rect(0, 5, 12, 8));
            rects.push(rect(1, 3, 11, 7));
        }

        let mut budget = DiagonalBudget::default();
        let strips = mesh::canonical_union_strips(&rects, &mut budget).expect("canonical strips");

        // Build brute-force occupancy over `[0..16) x [0..16)`.
        let mut expected = [[false; 16]; 16];
        for r in &rects {
            for x in r.x0..r.x1 {
                for y in r.y0..r.y1 {
                    expected[x as usize][y as usize] = true;
                }
            }
        }
        let mut covered = [[0usize; 16]; 16];
        for s in &strips {
            assert!(
                s.x0 < s.x1 && s.y0 < s.y1,
                "case {case}: non-positive {s:?}"
            );
            for x in s.x0..s.x1 {
                for y in s.y0..s.y1 {
                    covered[x as usize][y as usize] += 1;
                }
            }
        }
        for x in 0..16 {
            for y in 0..16 {
                let want = usize::from(expected[x][y]);
                assert_eq!(
                    covered[x][y], want,
                    "case {case}: occupancy mismatch at ({x}, {y}); strips={strips:?}"
                );
            }
        }
        // Verify maximality: no two strips can merge horizontally or vertically.
        for i in 0..strips.len() {
            for j in (i + 1)..strips.len() {
                let (a, b) = (strips[i], strips[j]);
                assert!(
                    !(a.y0 == b.y0 && a.y1 == b.y1 && (a.x1 == b.x0 || b.x1 == a.x0)),
                    "case {case}: horizontally mergeable {a:?} and {b:?}"
                );
                assert!(
                    !(a.x0 == b.x0 && a.x1 == b.x1 && (a.y1 == b.y0 || b.y1 == a.y0)),
                    "case {case}: vertically mergeable {a:?} and {b:?}"
                );
            }
        }
    }
}
