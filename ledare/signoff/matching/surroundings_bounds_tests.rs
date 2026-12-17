// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The bounds against a walk of every shape of a tree: the cells'
//! summaries, the instances' boxes and each query's shapes, placements and
//! answer, on seeded hierarchies placed by all eight turns and mirrors, with
//! instances of no name and of a name that holds a "/", repeated cells and
//! cells of no shapes; the trees of the top's shapes and instances built
//! and not; and a shape past 64 bits refused where `Tree::flat` refuses it.

use super::*;
use buffa::Message;
use cell_rust_proto::ledare::{
    Cell as CellMessage, Geometry, Library, Placement, Rect as CellRect, Shape, cell,
};

/// A shape on `layer` of `net` over the rectangle (x0, y0)-(x1, y1).
pub(crate) fn shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: buffa::MessageField::some(CellRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// An instance `name` of the cell named `cell`, turned by `rotation`,
/// mirrored where `mirror`, then moved by (x, y).
pub(crate) fn placement(
    name: &str,
    cell: &str,
    x: i64,
    y: i64,
    rotation: i32,
    mirror: bool,
) -> Placement {
    Placement {
        name: name.to_string(),
        cell: cell.to_string(),
        x,
        y,
        rotation,
        mirror,
        ..Default::default()
    }
}

/// The cell `name` of `shapes` and `placements`, with `geometry`'s records.
pub(crate) fn cell_of(
    name: &str,
    shapes: Vec<Shape>,
    placements: Vec<Placement>,
    geometry: Geometry,
) -> CellMessage {
    CellMessage {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes,
            placements,
            ..geometry
        }))),
        ..Default::default()
    }
}

/// The tree of `cells`, whose top is named `top`.
pub(crate) fn tree_of(cells: Vec<CellMessage>, top: &str) -> Tree {
    let library = Library {
        cells,
        top: top.to_string(),
        pdk: "test".to_string(),
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).expect("a tree")
}

/// A shape that a walk found: its placement's place, its cell, its place
/// among the cell's shapes, its rectangle and its placement's serial.
type Walked = (Vec<usize>, usize, usize, Rect, u64);

/// Every shape of the cell made at `at` of `tree` and below it, where it is
/// in that cell, with the instances' places down to its placement: a walk of
/// its own, each placement's own shapes then each instance's in their
/// order, each shape moved level by level (`Transform::checked_rect`), as
/// the Python moved it, and counted by the placements entered, depth first,
/// for its serial; None where a shape passes 64 bits.
fn walked(tree: &Tree, at: usize) -> Option<Vec<Walked>> {
    fn visit(
        tree: &Tree,
        cell: usize,
        place: &mut Vec<usize>,
        moves: &mut Vec<Transform>,
        serial: &mut u64,
        found: &mut Vec<Walked>,
    ) -> Option<()> {
        let own = *serial;
        for (shape, rect) in tree.cells()[cell].rects.iter().enumerate() {
            let mut rect = *rect;
            for transform in moves.iter().rev() {
                rect = transform.checked_rect(&rect)?;
            }
            found.push((place.clone(), cell, shape, rect, own));
        }
        for (at, instance) in tree.cells()[cell].instances.iter().enumerate() {
            *serial += 1;
            place.push(at);
            moves.push(instance.transform);
            visit(tree, instance.cell, place, moves, serial, found)?;
            moves.pop();
            place.pop();
        }
        Some(())
    }
    let mut found = Vec::new();
    visit(
        tree,
        at,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut 0,
        &mut found,
    )?;
    Some(found)
}

/// Every shape of `tree`'s top, as `Tree::flat` gives it, with its
/// placement's place: the walk's, held to `flat`'s one by one, whose paths
/// it takes.
pub(crate) fn reference(tree: &Tree) -> Vec<(Vec<usize>, Flat)> {
    let walked = walked(tree, 0).expect("no shape past 64 bits");
    let flat: Vec<Flat> = tree.flat(0).map(|s| s.expect("no overflow")).collect();
    assert_eq!(walked.len(), flat.len());
    walked
        .into_iter()
        .zip(flat)
        .map(|((place, cell, shape, rect, serial), flat)| {
            assert_eq!(
                (cell, shape, rect, serial),
                (flat.cell, flat.shape, flat.rect, flat.serial)
            );
            (place, flat)
        })
        .collect()
}

/// What `query` reads of `reference`'s shapes, as each of them says.
pub(crate) fn read<'r>(
    tree: &Tree,
    reference: &'r [(Vec<usize>, Flat)],
    region: Rect,
    overlap: bool,
    layers: &[&str],
    excluding: Option<&[usize]>,
) -> Vec<&'r (Vec<usize>, Flat)> {
    (reference.iter())
        .filter(|(place, flat)| {
            let layer = flat.message(tree).layer.as_str();
            let meets = if overlap {
                flat.rect.overlaps(&region)
            } else {
                flat.rect.meets(&region)
            };
            layers.contains(&layer) && meets && excluding.is_none_or(|out| !place.starts_with(out))
        })
        .collect()
}

/// A seeded xorshift sequence.
pub(crate) struct Seeded(pub(crate) u64);

impl Seeded {
    pub(crate) fn below(&mut self, n: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as i64
    }

    pub(crate) fn one_in(&mut self, n: i64) -> bool {
        self.below(n) == 0
    }

    pub(crate) fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as i64) as usize]
    }

    /// A rectangle within (-span, -span)-(span, span), at most `size` wide
    /// and high.
    pub(crate) fn rect(&mut self, span: i64, size: i64) -> (i64, i64, i64, i64) {
        let (x0, y0) = (self.below(2 * span) - span, self.below(2 * span) - span);
        (x0, y0, x0 + 1 + self.below(size), y0 + 1 + self.below(size))
    }
}

/// The layers of the seeded trees' shapes.
pub(crate) const SEEDED_LAYERS: [&str; 12] = [
    "nwell", "diff", "poly", "li", "m1", "m2", "m3", "capm", "tap", "contact", "res", "pwell",
];

/// A seeded tree: a top and up to six cells below it, each placing only
/// cells after it, by any of the eight turns and mirrors, its instances
/// named in order, some of no name or of a name that holds a "/"; a top of
/// up to 48 shapes and 40 instances where `wide`.
pub(crate) fn seeded_tree(seed: u64, wide: bool) -> Tree {
    let mut rng = Seeded(0x9e37_79b9_7f4a_7c15 ^ seed.wrapping_mul(0x2545_f491_4f6c_dd1d));
    let count = 2 + rng.below(6) as usize;
    let names: Vec<String> = (0..count).map(|k| format!("c{k}")).collect();
    let mut cells = Vec::new();
    for k in 0..count {
        let top = k == 0;
        let shapes_count = if top && wide {
            40 + rng.below(9)
        } else {
            rng.below(7)
        };
        let shapes: Vec<Shape> = (0..shapes_count)
            .map(|_| {
                let (x0, y0, x1, y1) = rng.rect(30_000, 12_000);
                shape(
                    rng.pick(&SEEDED_LAYERS),
                    rng.pick(&["", "a", "b"]),
                    x0,
                    y0,
                    x1,
                    y1,
                )
            })
            .collect();
        let mut placements = Vec::new();
        if k + 1 < count {
            let placed = if top && wide {
                32 + rng.below(9)
            } else {
                rng.below(4)
            };
            for p in 0..placed {
                let child = k + 1 + rng.below((count - k - 1) as i64) as usize;
                let name = match rng.below(12) {
                    0 if p == 0 => String::new(),
                    1 => format!("X{p}/a"),
                    _ => format!("X{p}"),
                };
                placements.push(placement(
                    &name,
                    &names[child],
                    rng.below(120_000) - 60_000,
                    rng.below(120_000) - 60_000,
                    rng.pick(&[0, 90, 180, 270]),
                    rng.one_in(2),
                ));
            }
        }
        cells.push(cell_of(&names[k], shapes, placements, Geometry::default()));
    }
    tree_of(cells, "c0")
}

/// Each cell's summary is the box of its shapes below it, of all of them and
/// of each layer's, as a walk from it finds them, and each of the top's
/// instances' box is its shapes' in the top.
#[test]
fn a_cells_summary_bounds_its_shapes_below_it() {
    for seed in 0..60 {
        let tree = seeded_tree(seed, seed % 5 == 0);
        let bounds = Bounds::of(&tree).expect("bounds");
        for at in 0..tree.cells().len() {
            let shapes = walked(&tree, at).expect("no overflow");
            let summary = bounds.cell(at);
            assert_eq!(
                summary.bbox,
                Rect::bounding(shapes.iter().map(|s| s.3)),
                "seed {seed}, cell {at}"
            );
            for layer in SEEDED_LAYERS {
                let expected = Rect::bounding(
                    (shapes.iter())
                        .filter(|s| tree.geometry(s.1).shapes[s.2].layer == layer)
                        .map(|s| s.3),
                );
                assert_eq!(
                    summary.on(&bounds.layers([layer])),
                    expected,
                    "seed {seed}, {layer}"
                );
            }
        }
        let reference = reference(&tree);
        for instance in 0..tree.cells()[0].instances.len() {
            let expected = Rect::bounding(
                (reference.iter())
                    .filter(|(place, _)| place.first() == Some(&instance))
                    .map(|(_, flat)| flat.rect),
            );
            assert_eq!(
                bounds.placed(instance),
                expected,
                "seed {seed}, X{instance}"
            );
        }
    }
}

/// Each query gives the shapes that `Tree::flat` gives on its layers,
/// reading its region, left out where they are of its placement, in
/// `flat`'s order and as `flat` gives them, their paths and serials too;
/// each placement read once, and whether there are any; on regions of
/// every size, everywhere included, of placements at every depth, and the
/// top's own; with the trees of the top's shapes and instances built on
/// the wide tops, and not on the others.
#[test]
fn a_query_reads_what_flat_gives_there() {
    for seed in 0..60 {
        let wide = seed % 5 == 0;
        let tree = seeded_tree(seed, wide);
        let reference = reference(&tree);
        let bounds = Bounds::of(&tree).expect("bounds");
        let places: Vec<Vec<usize>> = {
            let mut places: Vec<Vec<usize>> = reference.iter().map(|(p, _)| p.clone()).collect();
            places.dedup();
            places
        };
        let mut rng = Seeded(seed + 1);
        for q in 0..120 {
            let region = if rng.one_in(10) {
                EVERYWHERE
            } else {
                let (x0, y0, x1, y1) = rng.rect(80_000, 60_000);
                Rect::new(x0, y0, x1, y1)
            };
            let overlap = rng.one_in(2);
            let layers: Vec<&str> = (SEEDED_LAYERS.iter().copied())
                .filter(|_| rng.one_in(3))
                .collect();
            let excluding: Option<Vec<usize>> = match rng.below(4) {
                0 => None,
                1 if !places.is_empty() => {
                    Some(places[rng.below(places.len() as i64) as usize].clone())
                }
                2 if !tree.cells()[0].instances.is_empty() => Some(vec![
                    rng.below(tree.cells()[0].instances.len() as i64) as usize,
                ]),
                _ if rng.one_in(8) => Some(Vec::new()),
                _ => None,
            };
            let selected = bounds.layers(layers.iter().copied());
            let query = Query {
                region,
                overlap,
                layers: &selected,
                excluding: excluding.as_deref(),
            };
            let expected = read(
                &tree,
                &reference,
                region,
                overlap,
                &layers,
                excluding.as_deref(),
            );
            let words = format!("seed {seed}, query {q}");
            let flats: Vec<Flat> = expected.iter().map(|(_, flat)| flat.clone()).collect();
            assert_eq!(bounds.shapes(&query), flats, "{words}");
            assert_eq!(bounds.any(&query), !flats.is_empty(), "{words}");
            let mut cells: Vec<PlacedCell> = Vec::new();
            for (place, flat) in &expected {
                if cells.last().is_none_or(|c| c.serial != flat.serial) {
                    cells.push(PlacedCell {
                        place: place.clone(),
                        path: flat.path.clone(),
                        cell: flat.cell,
                        serial: flat.serial,
                    });
                }
            }
            assert_eq!(bounds.cells(&query), cells, "{words}");
        }
        let top = &tree.cells()[0];
        assert_eq!(
            bounds.top_shapes.get().is_some(),
            top.rects.len() >= LAZY_MIN,
            "seed {seed}"
        );
        assert_eq!(
            bounds.placements.get().is_some(),
            top.instances.len() >= LAZY_MIN,
            "seed {seed}"
        );
        assert_eq!(top.rects.len() >= LAZY_MIN, wide, "seed {seed}");
    }
}

/// The fewest rectangles of a list that a lazy tree is built of.
const LAZY_MIN: usize = static_bvh::LAZY_MIN_ITEMS;

/// A placement's place by its instances' names, and where it stands in the
/// top, as `Tree::standing` composes its transforms.
#[test]
fn a_placement_is_found_by_its_names_and_stands_where_standing_puts_it() {
    for seed in 0..30 {
        let tree = seeded_tree(seed, false);
        let bounds = Bounds::of(&tree).expect("bounds");
        // Each placement's place, depth first, as `standing` walks them.
        let mut places: Vec<Vec<usize>> = vec![Vec::new()];
        fn below(tree: &Tree, cell: usize, place: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
            for (at, instance) in tree.cells()[cell].instances.iter().enumerate() {
                place.push(at);
                out.push(place.clone());
                below(tree, instance.cell, place, out);
                place.pop();
            }
        }
        below(&tree, 0, &mut Vec::new(), &mut places);
        let standing: Vec<_> = tree.standing(0, "").collect();
        assert_eq!(places.len(), standing.len());
        for (place, (_, cell, transform)) in places.iter().zip(standing) {
            assert_eq!(bounds.transform(place), transform, "seed {seed}, {place:?}");
            let mut names = Vec::new();
            let mut at = 0;
            for &k in place {
                let instance = &tree.cells()[at].instances[k];
                names.push(instance.name.as_str());
                at = instance.cell;
            }
            assert_eq!(at, cell);
            assert_eq!(bounds.place_of(&names).as_ref(), Some(place), "seed {seed}");
        }
        assert_eq!(bounds.place_of(&["no such instance"]), None);
    }
}

/// A shape that passes 64 bits at a level between its cell and the top is
/// refused, as `Tree::flat` refuses it, though it is back within them in
/// the top; one placed just within them is not.
#[test]
fn a_shape_past_64_bits_at_some_level_is_refused_as_flat_refuses_it() {
    let edge = i64::MAX - 1_000;
    for (inner, refused) in [(edge - 10, false), (edge + 10, true)] {
        let leaf = cell_of(
            "leaf",
            vec![shape("m1", "", 0, 0, 1_000, 1_000)],
            vec![],
            Geometry::default(),
        );
        let mid = cell_of(
            "mid",
            vec![],
            vec![placement("X1", "leaf", inner, 0, 0, false)],
            Geometry::default(),
        );
        let top = cell_of(
            "top",
            vec![shape("m2", "", 0, 0, 10, 10)],
            vec![placement("X1", "mid", -edge, 0, 0, false)],
            Geometry::default(),
        );
        let tree = tree_of(vec![leaf, mid, top], "top");
        let flat_refused = tree.flat(0).any(|s| s.is_err());
        assert_eq!(flat_refused, refused);
        assert_eq!(Bounds::of(&tree).is_err(), refused);
    }
}

/// A shape's path is its instances' names up to the last that isn't "",
/// joined by "/", as `Tree::flat` names it.
#[test]
fn a_path_leaves_out_the_names_of_no_name_below_the_last() {
    assert_eq!(&*flat_path(&[]), "");
    assert_eq!(&*flat_path(&["X1", "X2"]), "X1/X2");
    assert_eq!(&*flat_path(&["X1", ""]), "X1");
    assert_eq!(&*flat_path(&["", "X2"]), "/X2");
    assert_eq!(&*flat_path(&["", ""]), "");
    assert_eq!(&*flat_path(&["X1/a", "", "X3"]), "X1/a//X3");
}

#[test]
fn the_gap_between_selected_layers_prunes_a_subtree() {
    let cell = cell_of(
        "top",
        vec![
            shape("diff", "", 0, 0, 100, 100),
            shape("poly", "", 300, 0, 400, 100),
        ],
        vec![],
        Geometry::default(),
    );
    let tree = tree_of(vec![cell], "top");
    let bounds = Bounds::of(&tree).unwrap();
    let mut query = Query {
        region: Rect::new(150, 0, 250, 100),
        overlap: false,
        layers: &bounds.layers(["diff", "poly"]),
        excluding: None,
    };
    assert!(!bounds.reaches(0, &Placed::TOP, &query));
    query.region.x1 = 300;
    assert!(bounds.reaches(0, &Placed::TOP, &query));
}
