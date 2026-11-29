// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Tests of the crate `cell_flat`: placements against the Python's level by
// level moves, each `Transform::checked_rect`, which `Shape.transformed`
// called; the walks' orders and paths; and how much each reads.

use super::*;
use std::cell::RefCell;

/// A seeded stream of numbers (splitmix64), so that a failure repeats.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[(self.next() % from.len() as u64) as usize]
    }
}

/// Coordinates at the ends of 64 bits and near nothing, where a level's
/// move passes 64 bits or doesn't.
const EDGES: [i64; 13] = [
    i64::MIN,
    i64::MIN + 1,
    i64::MIN / 2,
    -(1 << 40),
    -7,
    -1,
    0,
    1,
    5,
    1 << 40,
    i64::MAX / 2,
    i64::MAX - 1,
    i64::MAX,
];

fn transform(numbers: &mut Numbers) -> Transform {
    Transform::checked(
        numbers.pick(&EDGES),
        numbers.pick(&EDGES),
        numbers.pick(&[0, 90, 180, 270]),
        numbers.pick(&[false, true]),
    )
    .unwrap()
}

fn rect(numbers: &mut Numbers) -> Rect {
    loop {
        let (a, b) = (numbers.pick(&EDGES), numbers.pick(&EDGES));
        let (c, d) = (numbers.pick(&EDGES), numbers.pick(&EDGES));
        if let Ok(rect) = Rect::checked(a.min(b), c.min(d), a.max(b), c.max(d)) {
            return rect;
        }
    }
}

/// `rect` moved level by level, from the innermost transform out, as the
/// Python's generators moved it: None where a level passes 64 bits.
fn level_by_level(path: &[Transform], rect: &Rect) -> Option<Rect> {
    path.iter()
        .rev()
        .try_fold(*rect, |rect, transform| transform.checked_rect(&rect))
}

#[test]
fn a_shape_is_placed_where_the_levels_moves_put_it_or_refused_where_they_were() {
    let mut numbers = Numbers(1209);
    let (mut placed_some, mut refused_some) = (0, 0);
    for _ in 0..40_000 {
        let depth = 1 + (numbers.next() % 5) as usize;
        let path: Vec<Transform> = (0..depth).map(|_| transform(&mut numbers)).collect();
        let placed = path
            .iter()
            .try_fold(Placed::TOP, |placed, inner| placed.placing(inner))
            .unwrap();
        for _ in 0..4 {
            let rect = rect(&mut numbers);
            let expected = level_by_level(&path, &rect);
            assert_eq!(placed.rect(&rect), expected, "{path:?} {rect:?}");
            if expected.is_some() {
                placed_some += 1;
            } else {
                refused_some += 1;
            }
        }
    }
    // Both kinds are met many times, so the comparison tells.
    assert!(placed_some > 10_000 && refused_some > 10_000);
}

#[test]
fn a_shape_that_fits_at_the_top_but_not_between_is_refused_as_the_python_refused_it() {
    // The inner level moves the shape past 64 bits and the outer brings it
    // back: the top cell's coordinates fit, but the Python's `Rect` of the
    // cell between was refused.
    let inner = Transform::checked(i64::MAX - 10, 0, 0, false).unwrap();
    let outer = Transform::checked(-(i64::MAX - 10), 0, 0, false).unwrap();
    let placed = Placed::TOP
        .placing(&outer)
        .unwrap()
        .placing(&inner)
        .unwrap();
    let rect = Rect::new(0, 0, 20, 1);
    assert_eq!(level_by_level(&[outer, inner], &rect), None);
    assert_eq!(placed.rect(&rect), None);
    assert_eq!(
        placed.rect(&Rect::new(0, 0, 10, 1)),
        Some(Rect::new(0, 0, 10, 1))
    );
    // And the other way: the composed offset is far, the shape near.
    let far = Transform::checked(i64::MAX, 0, 0, false).unwrap();
    let back = Transform::checked(-1, 0, 180, false).unwrap();
    let placed = Placed::TOP.placing(&far).unwrap().placing(&back).unwrap();
    let rect = Rect::new(0, 0, 1, 1);
    assert_eq!(placed.rect(&rect), level_by_level(&[far, back], &rect));
    assert_eq!(
        placed.rect(&rect),
        Some(Rect::new(i64::MAX - 2, -1, i64::MAX - 1, 0))
    );
}

#[test]
fn a_turn_of_none_of_the_four_is_refused_not_a_panic() {
    let turned = Transform {
        x: 0,
        y: 0,
        rotation: 45,
        mirror: false,
    };
    assert_eq!(Placed::TOP.placing(&turned), Err(Unturned(45)));
}

/// A hierarchy as plain data: each cell's shapes and instances, which a
/// test can change as a walk reads them.
/// A cell as plain data: its shapes and its instances, each a name, the
/// index of the cell that it places and its transform.
type Drawn = (Vec<Rect>, Vec<Instance<String, usize>>);

#[derive(Default)]
struct Plain {
    cells: RefCell<Vec<Drawn>>,
    counts: RefCell<Counts>,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    shapes: usize,
    shape: usize,
    instances: usize,
    instance: usize,
    path: usize,
}

struct Cells;

impl Tree for Cells {
    type Cell = usize;
    type Path = String;
    type Shapes = usize;
    type Instances = usize;
}

impl Reader<Cells> for &Plain {
    type Shape = Rect;
    type Name = String;
    type Error = String;

    fn key(&self, cell: &usize) -> usize {
        *cell
    }

    fn shapes(&mut self, cell: &usize) -> Result<usize, String> {
        self.counts.borrow_mut().shapes += 1;
        Ok(*cell)
    }

    fn shape(&mut self, shapes: &usize, at: usize) -> Option<Rect> {
        self.counts.borrow_mut().shape += 1;
        self.cells.borrow()[*shapes].0.get(at).copied()
    }

    fn instances(&mut self, cell: &usize) -> Result<usize, String> {
        self.counts.borrow_mut().instances += 1;
        Ok(*cell)
    }

    fn instance(&mut self, instances: &usize, at: usize) -> InstanceRead<String, usize, String> {
        self.counts.borrow_mut().instance += 1;
        Ok(self.cells.borrow()[*instances].1.get(at).cloned())
    }

    fn path(&mut self, path: &String, name: String) -> Result<String, String> {
        self.counts.borrow_mut().path += 1;
        if name == "refused" {
            return Err(name);
        }
        Ok(if path.is_empty() {
            name
        } else {
            format!("{path}/{name}")
        })
    }
}

fn moved(x: i64, y: i64) -> Transform {
    Transform::checked(x, y, 0, false).unwrap()
}

/// Every shape of a flat walk: its path and where it is.
fn flat(plain: &Plain, top: usize) -> Result<Vec<(String, Rect)>, Stop<String>> {
    let mut walk = Walk::<Cells>::new(top, String::new(), top);
    let mut reader = plain;
    let mut found = Vec::new();
    while let Some((shape, at)) = walk.next_shape(&mut reader)? {
        let frame = &walk.frames()[at];
        found.push((frame.path.clone(), frame.placed.rect(&shape).unwrap()));
    }
    Ok(found)
}

/// Every cell of a walk of cells, with its path.
fn cells(plain: &Plain, top: usize) -> Result<Vec<(String, usize)>, Stop<String>> {
    let mut walk = Walk::<Cells>::new(top, String::new(), top);
    let mut reader = plain;
    let mut found = Vec::new();
    while let Some(at) = walk.next_cell(&mut reader)? {
        let frame = &walk.frames()[at];
        found.push((frame.path.clone(), frame.cell));
    }
    Ok(found)
}

fn square(x: i64) -> Rect {
    Rect::new(x, 0, x + 1, 1)
}

#[test]
fn a_walk_gives_each_cells_own_shapes_then_its_instances_in_order() {
    let plain = Plain::default();
    *plain.cells.borrow_mut() = vec![
        (
            vec![square(0), square(1)],
            vec![
                ("A".into(), 1, moved(100, 0)),
                ("B".into(), 2, moved(200, 0)),
            ],
        ),
        (vec![square(2)], vec![("C".into(), 2, moved(10, 0))]),
        (vec![square(3)], vec![]),
    ];
    assert_eq!(
        flat(&plain, 0).unwrap(),
        vec![
            (String::new(), square(0)),
            (String::new(), square(1)),
            ("A".into(), square(102)),
            ("A/C".into(), square(113)),
            ("B".into(), square(203)),
        ]
    );
    assert_eq!(
        cells(&plain, 0).unwrap(),
        vec![
            (String::new(), 0),
            ("A".into(), 1),
            ("A/C".into(), 2),
            ("B".into(), 2)
        ]
    );
}

#[test]
fn the_lists_are_read_as_they_stand_when_the_walk_reaches_them() {
    // A shape appended to the list that the walk is reading is met, as a
    // list's iterator meets it; one appended to a list that it is done
    // with isn't.
    let plain = Plain::default();
    *plain.cells.borrow_mut() = vec![
        (vec![square(0)], vec![("A".into(), 1, moved(0, 0))]),
        (vec![square(1)], vec![]),
    ];
    let mut walk = Walk::<Cells>::new(0, String::new(), 0);
    let mut reader = &plain;
    let (first, _) = walk.next_shape(&mut reader).unwrap().unwrap();
    assert_eq!(first, square(0));
    plain.cells.borrow_mut()[0].0.push(square(5));
    let (second, _) = walk.next_shape(&mut reader).unwrap().unwrap();
    assert_eq!(second, square(5));
    let (third, _) = walk.next_shape(&mut reader).unwrap().unwrap();
    assert_eq!(third, square(1));
    plain.cells.borrow_mut()[0].0.push(square(9));
    assert_eq!(walk.next_shape(&mut reader).unwrap(), None);
}

#[test]
fn cells_that_place_each_other_stop_the_walk_where_it_meets_one_again() {
    let plain = Plain::default();
    *plain.cells.borrow_mut() = vec![
        (vec![square(0)], vec![("A".into(), 1, moved(0, 0))]),
        (vec![square(1)], vec![("B".into(), 0, moved(0, 0))]),
    ];
    let mut walk = Walk::<Cells>::new(0, String::new(), 0);
    let mut reader = &plain;
    assert!(walk.next_shape(&mut reader).unwrap().is_some());
    assert!(walk.next_shape(&mut reader).unwrap().is_some());
    assert_eq!(walk.next_shape(&mut reader), Err(Stop::Cycle));
    // Ended, as a generator that raised is.
    assert_eq!(walk.next_shape(&mut reader), Ok(None));
    assert!(walk.frames().is_empty());
    assert_eq!(cells(&plain, 0), Err(Stop::Cycle));
    // A cell placed twice side by side is no cycle.
    plain.cells.borrow_mut()[1].1 = vec![];
    plain.cells.borrow_mut()[0]
        .1
        .push(("A2".into(), 1, moved(5, 0)));
    assert_eq!(flat(&plain, 0).unwrap().len(), 3);
}

#[test]
fn the_readers_error_ends_the_walk() {
    let plain = Plain::default();
    *plain.cells.borrow_mut() = vec![
        (vec![], vec![("refused".into(), 1, moved(0, 0))]),
        (vec![square(1)], vec![]),
    ];
    let mut walk = Walk::<Cells>::new(0, String::new(), 0);
    let mut reader = &plain;
    assert_eq!(
        walk.next_shape(&mut reader),
        Err(Stop::Raised("refused".to_string()))
    );
    assert_eq!(walk.next_shape(&mut reader), Ok(None));
}

#[test]
fn a_wide_and_a_deep_hierarchy_are_read_once_each() {
    const N: usize = 10_000;
    // Wide: a top cell placing N cells of one shape each.
    let plain = Plain::default();
    let mut wide = vec![(vec![], Vec::new())];
    for at in 1..=N {
        wide[0].1.push((format!("X{at}"), at, moved(at as i64, 0)));
        wide.push((vec![square(0)], vec![]));
    }
    *plain.cells.borrow_mut() = wide;
    assert_eq!(flat(&plain, 0).unwrap().len(), N);
    assert_eq!(
        *plain.counts.borrow(),
        Counts {
            shapes: N + 1,
            shape: 1 + 2 * N,
            instances: N + 1,
            instance: (N + 1) + N,
            path: N,
        }
    );
    // Deep: N cells, each of one shape, each placing the next.
    let plain = Plain::default();
    *plain.cells.borrow_mut() = (0..N)
        .map(|at| {
            let below = if at + 1 < N {
                vec![("X".to_string(), at + 1, moved(1, 0))]
            } else {
                vec![]
            };
            (vec![square(0)], below)
        })
        .collect();
    let found = flat(&plain, 0).unwrap();
    assert_eq!(found.len(), N);
    assert_eq!(found[N - 1].1, square(N as i64 - 1));
    assert_eq!(
        *plain.counts.borrow(),
        Counts {
            shapes: N,
            shape: 2 * N,
            instances: N,
            instance: 2 * N - 1,
            path: N - 1,
        }
    );
    *plain.counts.borrow_mut() = Counts::default();
    assert_eq!(cells(&plain, 0).unwrap().len(), N);
    assert_eq!(
        *plain.counts.borrow(),
        Counts {
            shapes: 0,
            shape: 0,
            instances: N,
            instance: 2 * N - 1,
            path: N - 1,
        }
    );
}

/// A hierarchy whose cells are `Rc`s that the walk alone holds, so that a
/// test sees when the walk lets go of one: each cell's children by index,
/// the cell that each cell's last read placed, and, at each read of an
/// instance after the first, whether that cell, the walk's last left, is
/// held still.
struct Shared;

impl Tree for Shared {
    type Cell = std::rc::Rc<usize>;
    type Path = ();
    type Shapes = ();
    type Instances = usize;
}

struct Holding<'a> {
    children: &'a [Vec<usize>],
    placed: Vec<Option<std::rc::Weak<usize>>>,
    held: Vec<bool>,
}

impl Reader<Shared> for Holding<'_> {
    type Shape = ();
    type Name = ();
    type Error = ();

    fn key(&self, cell: &std::rc::Rc<usize>) -> usize {
        **cell
    }

    fn shapes(&mut self, _cell: &std::rc::Rc<usize>) -> Result<(), ()> {
        Ok(())
    }

    fn shape(&mut self, _shapes: &(), _at: usize) -> Option<()> {
        None
    }

    fn instances(&mut self, cell: &std::rc::Rc<usize>) -> Result<usize, ()> {
        Ok(**cell)
    }

    fn instance(
        &mut self,
        instances: &usize,
        at: usize,
    ) -> InstanceRead<(), std::rc::Rc<usize>, ()> {
        if let Some(before) = &self.placed[*instances] {
            self.held.push(before.upgrade().is_some());
        }
        let Some(&child) = self.children[*instances].get(at) else {
            return Ok(None);
        };
        let cell = std::rc::Rc::new(child);
        self.placed[*instances] = Some(std::rc::Rc::downgrade(&cell));
        Ok(Some((
            (),
            cell,
            Transform::checked(0, 0, 0, false).unwrap(),
        )))
    }

    fn path(&mut self, _path: &(), _name: ()) -> Result<(), ()> {
        Ok(())
    }
}

#[test]
fn a_left_cell_is_held_until_the_cell_below_reads_its_next_instance() {
    // The top places 1 and 2; 1 places 3. Each read of a cell's next
    // instance sees the cell that its read before placed held still, the
    // walk's last left, as the Python's loop held it; once the walk is
    // done, it holds none.
    let children = vec![vec![1, 2], vec![3], vec![], vec![]];
    let mut reader = Holding {
        children: &children,
        placed: vec![None; 4],
        held: Vec::new(),
    };
    let mut walk = Walk::<Shared>::new(std::rc::Rc::new(0), (), 0);
    let mut entered = Vec::new();
    while let Some(at) = walk.next_cell(&mut reader).unwrap() {
        entered.push((*walk.frames()[at].cell, walk.frames()[at].serial()));
    }
    assert_eq!(entered, vec![(0, 0), (1, 1), (3, 2), (2, 3)]);
    assert_eq!(reader.held, vec![true, true, true]);
    assert!(walk.held().next().is_none());
    assert!(
        reader
            .placed
            .iter()
            .flatten()
            .all(|placed| placed.upgrade().is_none())
    );
}
