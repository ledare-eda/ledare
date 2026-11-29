// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The U-shaped diffusion's Us, holes and items on shapes made up for
//! them, its words, its arithmetic at the edges of 64 bits, and the work
//! and memory that a piece of many rectangles and many pieces cost.
//! u_shaped_diffusion_fixtures_test holds the rest, on cells that the rows
//! and a test's hand draw.

use signoff_rust_proto::ledare::UShapedDiffusionRule;

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn named(rect: Rect, net: &str) -> (Rect, String) {
    (rect, net.to_owned())
}

fn rule() -> UShapedDiffusion {
    UShapedDiffusion {
        answer: Some(Answer::Limits(Box::new(UShapedDiffusionRule {
            rule: "SH.7".to_owned(),
            ..Default::default()
        }))),
        source: "manual".to_owned(),
        ..Default::default()
    }
}

/// A U: two walls 3 um high on a floor 1 um deep, its mouth 2 um wide.
fn u_shape() -> Vec<Rect> {
    vec![
        rect(0, 0, 4000, 1000),
        rect(0, 1000, 1000, 4000),
        rect(3000, 1000, 4000, 4000),
    ]
}

fn on(net: &str, rects: &[Rect]) -> Vec<(Rect, String)> {
    rects.iter().map(|&r| named(r, net)).collect()
}

/// A U of the probes' shape: a floor from `low` to `high` between `y0` and
/// `y1`, and walls 1 nm wide up to `y2` at its ends.
fn wide_u(low: i64, high: i64, y0: i64, y1: i64, y2: i64) -> Vec<Rect> {
    vec![
        rect(low, y0, high, y1),
        rect(low, y1, low + 1, y2),
        rect(high - 1, y1, high, y2),
    ]
}

#[test]
fn a_u_by_its_floor() {
    let found = us(&u_shape());
    assert_eq!(
        found,
        // Anticlockwise, the floor runs right to left, the piece below it
        // on its left.
        [U {
            start: (3000, 1000),
            end: (1000, 1000),
            walls: (3000, 3000),
        }]
    );
    assert_eq!(found[0].mouth(), 2000);
    assert_eq!(held(&u_shape()), 1);
}

/// A ring's hole is no U's, nor an L's two concave corners.
#[test]
fn a_ring_and_an_l_are_no_us() {
    let ring = vec![
        rect(0, 0, 3000, 1000),
        rect(0, 2000, 3000, 3000),
        rect(0, 1000, 1000, 2000),
        rect(2000, 1000, 3000, 2000),
    ];
    assert_eq!(us(&ring), []);
    let l = vec![rect(0, 0, 3000, 1000), rect(0, 1000, 1000, 3000)];
    assert_eq!(us(&l), []);
}

/// A dummy that the cell draws and the circuit doesn't have is in the
/// item's name, as in its words, and not among the finding's devices.
#[test]
fn a_drawn_dummy_is_named_by_the_item_and_is_no_device() {
    use std::collections::HashSet;
    let fingers = [
        ("M1".to_owned(), rect(1000, 500, 2000, 1000)),
        ("MD1".to_owned(), rect(2000, 500, 3000, 1000)),
    ];
    let drawn: HashSet<String> = ["MD1".to_owned()].into();
    let found = findings_of(&on("s", &u_shape()), &fingers, &drawn, &rule());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].item, "M1/MD1");
    assert_eq!(found[0].devices, vec!["M1".to_owned()]);
    // Of drawn dummies alone: the item, the floor, and no device.
    let alone = [("MD1".to_owned(), rect(1000, 500, 3000, 1000))];
    let found = findings_of(&on("s", &u_shape()), &alone, &drawn, &rule());
    assert_eq!(found[0].item, "MD1");
    assert!(found[0].devices.is_empty() && found[0].nets.is_empty());
    let floor = &us(&u_shape())[0];
    assert_eq!(found[0].floor, (floor.start, floor.end));
    // None drawn: every device, as `findings` gives them.
    let all = findings(&on("s", &u_shape()), &fingers, &rule());
    assert_eq!(all[0].devices, vec!["M1".to_owned(), "MD1".to_owned()]);
}

#[test]
fn the_finding_by_its_items() {
    // The floor's channel, M1's, names it; without one, its COMP's net.
    let fingers = [("M1".to_owned(), rect(1000, 500, 3000, 1000))];
    let found = findings(&on("s", &u_shape()), &fingers, &rule());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].item, "M1");
    assert_eq!(
        found[0].context,
        "a U of COMP with a mouth 2 um wide between walls 3 and 3 um deep, M1's diffusion \
         narrower than its neighbours' on both sides; SH.7 advises against U-shaped COMP"
    );
    assert_eq!(found[0].value, 1);
    // Of the devices that it names, at its U's floor.
    let floor = &us(&u_shape())[0];
    assert_eq!(found[0].floor, (floor.start, floor.end));
    assert_eq!(
        (found[0].devices.clone(), found[0].nets.clone()),
        (vec!["M1".to_owned()], Vec::new())
    );
    let found = findings(&on("s", &u_shape()), &[], &rule());
    assert_eq!(found[0].item, "s");
    assert_eq!(
        (found[0].devices.clone(), found[0].nets.clone()),
        (Vec::new(), vec!["s".to_owned()])
    );
    let found = findings(&on("", &u_shape()), &[], &rule());
    assert_eq!(found[0].item, "COMP");
    assert!(found[0].devices.is_empty() && found[0].nets.is_empty());
    assert_eq!(found[0].floor, (floor.start, floor.end));
    assert_eq!(
        findings(&on("s", &u_shape()), &[], &UShapedDiffusion::default()),
        vec![]
    );
}

/// A non-ASCII UTF-8 name is an item as any other, in its finding's words.
#[test]
fn a_name_past_ascii() {
    let mut comp = vec![(u_shape()[0], "α".to_owned())];
    comp.extend(on("", &u_shape()[1..]));
    let found = findings(&comp, &[], &rule());
    assert_eq!(found[0].item, "α");
    assert_eq!(
        found[0].context,
        "a U of COMP with a mouth 2 um wide between walls 3 and 3 um deep, α's diffusion \
         narrower than its neighbours' on both sides; SH.7 advises against U-shaped COMP"
    );
}

/// Two parts that meet at a corner's point alone are walked as two loops,
/// turning left there, and a U of one is found.
#[test]
fn parts_meeting_at_a_point() {
    let mut rects = u_shape();
    rects.push(rect(4000, 4000, 5000, 5000));
    rects.push(rect(4000, 3000, 5000, 4000));
    let found = us(&rects);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].start, found[0].end), ((3000, 1000), (1000, 1000)));
}

/// A U whose mouth passes 64 bits, as Python's ints held it: its mouth
/// 3 * 2^62 - 2 nm, which the base wrote "1.38351e+16 um".
#[test]
fn a_mouth_past_64_bits() {
    let low = i64::MIN;
    let high = 1i64 << 62;
    let shape = wide_u(low, high, 0, 1, 2);
    let found = us(&shape);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].mouth(), 3 * (1i128 << 62) - 2);
    assert_eq!(found[0].walls, (1, 1));
    let found = findings(&on("a", &shape), &[], &rule());
    let words = &found[0].context;
    assert!(
        words.starts_with("a U of COMP with a mouth 1.38351e+16 um wide between walls 0.001 and"),
        "{words}"
    );
}

/// A U across nearly the whole plane of 64 bits, whose twice area passes
/// 128 bits: anticlockwise all the same, its one U found, as the base
/// found it.
#[test]
fn an_area_past_128_bits() {
    let (low, high) = (i64::MIN, i64::MAX);
    let shape = wide_u(low, high, i64::MIN, i64::MAX - 5, i64::MAX - 1);
    let found = us(&shape);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].mouth(), (1i128 << 64) - 3);
    assert_eq!(found[0].walls, (4, 4));
    assert_eq!(findings(&on("a", &shape), &[], &rule()).len(), 1);
}

/// The U's turns, rotated and mirrored: each a U, as the base found it.
#[test]
fn a_u_turned_every_way() {
    let shape = [(0, 0, 33, 2), (0, 2, 1, 3), (32, 2, 33, 15)];
    for mirror in [false, true] {
        for rotation in [0, 90, 180, 270] {
            let t = geometry::Transform::checked(0, 0, rotation, mirror).unwrap();
            let rects: Vec<Rect> = shape
                .iter()
                .map(|&(x0, y0, x1, y1)| t.rect(&rect(x0, y0, x1, y1)))
                .collect();
            assert_eq!(us(&rects).len(), 1, "{rotation} {mirror}");
        }
    }
}

/// A staircase of 200 rectangles, each touching the last: its grid of 201
/// by 201 cells is read once, a cell at a time, where the Python held each
/// cell to each rectangle, eight million.
#[test]
fn a_pieces_cells_are_marked_once() {
    let n = 200;
    let stairs: Vec<Rect> = (0..n)
        .map(|i| rect(i * 1000, i * 1000, i * 1000 + 2000, i * 1000 + 2000))
        .collect();
    COUNT.with(|c| c.set(0));
    let found = us(&stairs);
    let read = COUNT.with(std::cell::Cell::get);
    // A staircase turns left and right in turn: no U.
    assert_eq!(found, []);
    assert_eq!(read, 201 * 201);
}

/// The staircase's grid, 202 edges each way, held a column at a time: each
/// buffer of its rows, none of more than their differences' 203 cells, of
/// which three columns of 201 and the differences live at once, 806 cells,
/// where the grid's would be 40,401.
#[test]
fn a_pieces_buffers_are_its_rows() {
    let n = 200;
    let stairs: Vec<Rect> = (0..n)
        .map(|i| rect(i * 1000, i * 1000, i * 1000 + 2000, i * 1000 + 2000))
        .collect();
    ALLOCATED.with(|c| c.set(0));
    us(&stairs);
    assert_eq!(ALLOCATED.with(std::cell::Cell::get), 203);
}

/// A thousand Us in a row, apart, their floors on one line: each floor
/// meets its own U's rectangles alone, the sweep's steps a few for each,
/// where the Python held each floor to every rectangle with an edge on
/// its line, three million.
#[test]
fn floors_on_one_line_read_their_own_us() {
    let n: i64 = 1000;
    let shapes: Vec<(Rect, String)> = (0..n)
        .flat_map(|i| {
            let x = i * 40;
            [(0, 0, 33, 2), (0, 2, 1, 3), (32, 2, 33, 15)]
                .map(|(x0, y0, x1, y1)| named(rect(x + x0, y0, x + x1, y1), "a"))
        })
        .collect();
    COUNT.with(|c| c.set(0));
    let found = findings(&shapes, &[], &rule());
    let read = COUNT.with(std::cell::Cell::get);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].value, 1000);
    // Each U's 9 cells, and the sweep's steps over the floors and the
    // rectangles, logarithmic each.
    assert!(read > 9 * 1000, "read {read}");
    assert!(read <= 60_000, "read {read}");
}
