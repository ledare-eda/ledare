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
pub(crate) fn peak_of<T>(f: impl FnOnce() -> T) -> (T, usize) {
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
    let built_l = networks(&cell(l_rail, Vec::new()), &rules(), 1.0, 3.0, None)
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
    let built_inv =
        networks(&cell(inv_l, Vec::new()), &rules(), 1.0, 3.0, None).expect("n=500 networks");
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
    let built_corridor =
        networks(&cell(corridor, Vec::new()), &rules(), 1.0, 3.0, None).expect("corridor networks");
    assert_eq!(built_corridor.len(), 1);
    assert_eq!(built_corridor[0].nodes, 63_005);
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
    let without = networks_without_sections(&nested_cell, &no_min_rules, 1.0, 3.0, None)
        .expect("networks_without_sections on 400 nested rects");
    let with = networks(&nested_cell, &no_min_rules, 1.0, 3.0, None)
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
