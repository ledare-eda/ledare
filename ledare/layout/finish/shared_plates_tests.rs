// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The pieces of the bottom plate's metal and the top plate over each, as
//! gf180mcuD's deck measures MIMTM.11 (mim_b.rb): the cases that a probe of
//! the deck ran, each a GDS of FuseTop over Metal4, flat and placed in
//! cells (decisions/layout_library.md, "A layout's merged bottom plates
//! hold no more top plate than its PDK's rule allows, ..."). The deck found
//! MIMTM.11 on two 6000 um^2 top plates whose Metal4 overlapped, abutted or
//! met at a corner alone, or was joined by a strap; none where it stood 1.2
//! um apart, at 10,000 um^2 exactly, where 45 um of each 60 um wide top
//! plate stood over the joined Metal4 (9000 um^2), or where two top plates
//! overlapped by half (9000 um^2 merged).

use super::*;

fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

/// gf180mcuD's: FuseTop over Metal4, at most 10,000 um^2 on one piece.
const LIMIT: Limit<'static> = Limit {
    plate: "capm",
    bottom: "m4",
    rule: "MIMTM.11",
    area_nm2: 10_000_000_000,
};

/// A capacitor of `path`, drawn by the cell "cap" unless it is the cell's
/// own: its top plate `width` by `height` nm with its lower left corner at
/// (`x`, `y`), and its bottom plate 1 um around it.
fn cap(path: &'static str, x: i64, y: i64, width: i64, height: i64) -> [Flat<'static>; 2] {
    let cell = if path.is_empty() { "" } else { "cap" };
    [
        Flat {
            path,
            cell,
            layer: "capm",
            rect: r(x, y, x + width, y + height),
        },
        Flat {
            path,
            cell,
            layer: "m4",
            rect: r(x - 1000, y - 1000, x + width + 1000, y + height + 1000),
        },
    ]
}

/// The parent's own shape of `layer` at `rect`.
fn own(layer: &'static str, rect: Rect) -> Flat<'static> {
    Flat {
        path: "",
        cell: "",
        layer,
        rect,
    }
}

/// Two 60 by 100 um capacitors, 6000 um^2 each, X1's at the origin and
/// X2's at (`x`, `y`), and the parent's `more`.
fn two(x: i64, y: i64, more: &[Flat<'static>]) -> Vec<String> {
    let mut shapes: Vec<Flat<'static>> = Vec::new();
    shapes.extend(cap("X1", 0, 0, 60_000, 100_000));
    shapes.extend(cap("X2", x, y, 60_000, 100_000));
    shapes.extend_from_slice(more);
    overloaded(&shapes, &[LIMIT])
}

#[test]
fn rectangles_that_overlap_abut_or_meet_at_a_corner_are_one_piece() {
    let a = r(0, 0, 10, 10);
    assert_eq!(pieces(&[a, r(5, 5, 20, 20)]), vec![vec![0, 1]]);
    assert_eq!(pieces(&[a, r(10, 2, 20, 4)]), vec![vec![0, 1]]);
    assert_eq!(pieces(&[a, r(10, 10, 20, 20)]), vec![vec![0, 1]]);
    assert_eq!(pieces(&[a, r(-10, 10, 0, 20)]), vec![vec![0, 1]]);
    assert_eq!(pieces(&[a, r(11, 0, 20, 10)]), vec![vec![0], vec![1]]);
    assert_eq!(pieces(&[a, r(10, 11, 20, 20)]), vec![vec![0], vec![1]]);
    // A staircase of corners, given out of order: one piece, transitively,
    // and the rectangle apart from it a piece of its own.
    let stairs = [r(20, 20, 30, 30), r(50, 0, 60, 5), a, r(10, 10, 20, 20)];
    assert_eq!(pieces(&stairs), vec![vec![0, 2, 3], vec![1]]);
}

#[test]
fn two_plates_apart_are_two_pieces() {
    // X2's Metal4 1.2 um from X1's, as MIMTM.1 keeps it: 6000 um^2 on each.
    assert_eq!(two(63_200, 0, &[]), Vec::<String>::new());
}

#[test]
fn a_strap_that_joins_two_plates_past_the_limit_is_found() {
    let strap = own("m4", r(60_000, 40_000, 82_000, 45_000));
    assert_eq!(
        two(81_000, 0, &[strap]),
        vec![
            "m4 at (-1, -1)-(142, 101) um, one piece of MIM capacitors' bottom plates' metal, \
             holds 12000 um^2 of top plate (capm), past the 10000 um^2 that MIMTM.11 allows on \
             one merged bottom plate; each instance's coverage of it, which may overlap \
             another's: 6000 um^2 of X1 (cap) and 6000 um^2 of X2 (cap); keep their bottom \
             plates apart on m4, joined on another metal"
                .to_string()
        ]
    );
    // The same strap on another metal joins nothing.
    assert_eq!(
        two(81_000, 0, &[own("m5", strap.rect)]),
        Vec::<String>::new()
    );
}

#[test]
fn plates_that_abut_are_one_piece() {
    let found = two(62_000, 0, &[]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("m4 at (-1, -1)-(123, 101) um, one piece"),
        "{found:?}"
    );
}

#[test]
fn plates_that_meet_at_a_corner_alone_are_one_piece_as_the_deck_merges_them() {
    // X2's Metal4 from (61, 101) um, X1's corner: KLayout merges a layer
    // with its corners joined, and the deck found MIMTM.11 there.
    let found = two(62_000, 102_000, &[]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("m4 at (-1, -1)-(123, 203) um, one piece"),
        "{found:?}"
    );
    // A nanometre further apart, two pieces.
    assert_eq!(two(62_001, 102_000, &[]), Vec::<String>::new());
}

#[test]
fn a_piece_at_the_limit_passes_and_one_square_nanometre_more_is_found() {
    // Two 50 by 100 um top plates on one strapped piece: 10,000 um^2, which
    // the deck allows (`> 10_000`), as its fixture of MIMTM.11 holds.
    let strap = own("m4", r(50_000, 40_000, 72_000, 45_000));
    let mut shapes: Vec<Flat<'static>> = Vec::new();
    shapes.extend(cap("X1", 0, 0, 50_000, 100_000));
    shapes.extend(cap("X2", 71_000, 0, 50_000, 100_000));
    shapes.push(strap);
    assert_eq!(overloaded(&shapes, &[LIMIT]), Vec::<String>::new());
    // A 1 nm square of top plate more, the cell's own, on the strap.
    shapes.push(own("capm", r(60_000, 42_000, 60_001, 42_001)));
    let found = overloaded(&shapes, &[LIMIT]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains(
            "holds 10000.000001 um^2 of top plate (capm), past the 10000 um^2 that MIMTM.11 \
             allows on one merged bottom plate; each instance's coverage of it, which may \
             overlap another's: 5000 um^2 of X1 (cap), 5000 um^2 of X2 (cap) and 0.000001 um^2 \
             of the cell's own; keep"
        ),
        "{found:?}"
    );
}

#[test]
fn only_the_top_plate_over_a_piece_counts() {
    // Two 60 um wide top plates, 12,000 um^2, of which 45 um of each stands
    // over the one Metal4: 9000 um^2, as the deck measures FuseTop within
    // the piece.
    let shapes = [
        own("capm", r(0, 0, 60_000, 100_000)),
        own("capm", r(70_000, 0, 130_000, 100_000)),
        own("m4", r(15_000, -1000, 115_000, 101_000)),
    ];
    assert_eq!(overloaded(&shapes, &[LIMIT]), Vec::<String>::new());
    // A top plate that stands over two pieces gives each its part: of one
    // 200 um wide plate, 5500 um^2 and 14,380 um^2, the second found alone.
    let split = [
        own("capm", r(0, 0, 200_000, 100_000)),
        own("m4", r(-1000, -1000, 55_000, 101_000)),
        own("m4", r(56_200, -1000, 201_000, 101_000)),
    ];
    let found = overloaded(&split, &[LIMIT]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with(
            "m4 at (56.2, -1)-(201, 101) um, one piece of MIM capacitors' bottom plates' metal, \
             holds 14380 um^2 of top plate (capm), past the 10000 um^2 that MIMTM.11 allows on \
             one merged bottom plate; each instance's coverage of it, which may overlap \
             another's: 14380 um^2 of the cell's own; the top plate of the cell's own over it \
             alone passes the limit"
        ),
        "{found:?}"
    );
}

#[test]
fn top_plates_that_overlap_count_once() {
    // Two 60 by 100 um top plates overlapping by half on one Metal4: 9000
    // um^2 merged, as the deck merges FuseTop.
    let shapes = [
        own("capm", r(0, 0, 60_000, 100_000)),
        own("capm", r(30_000, 0, 90_000, 100_000)),
        own("m4", r(-1000, -1000, 91_000, 101_000)),
    ];
    assert_eq!(overloaded(&shapes, &[LIMIT]), Vec::<String>::new());
}

#[test]
fn nothing_is_measured_without_a_limit_or_a_top_plate() {
    let strap = own("m4", r(60_000, 40_000, 82_000, 45_000));
    let mut shapes: Vec<Flat<'static>> = Vec::new();
    shapes.extend(cap("X1", 0, 0, 60_000, 100_000));
    shapes.extend(cap("X2", 81_000, 0, 60_000, 100_000));
    shapes.push(strap);
    // A PDK whose rules cap no merged bottom plate states no limit, as
    // sky130A's.
    assert_eq!(overloaded(&shapes, &[]), Vec::<String>::new());
    // No top plate: no piece holds any.
    let bottoms: Vec<Flat<'static>> = shapes.iter().filter(|s| s.layer == "m4").copied().collect();
    assert_eq!(overloaded(&bottoms, &[LIMIT]), Vec::<String>::new());
}

#[test]
fn deeper_instances_and_the_cells_own_are_named_by_their_paths() {
    let mut shapes: Vec<Flat<'static>> = Vec::new();
    shapes.extend(cap("X1/C2", 0, 0, 60_000, 100_000));
    shapes.extend(cap("", 81_000, 0, 30_000, 100_000));
    shapes.extend(cap("X3", 132_000, 0, 30_000, 100_000));
    shapes.push(own("m4", r(60_000, 40_000, 133_000, 45_000)));
    let found = overloaded(&shapes, &[LIMIT]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains(
            "holds 12000 um^2 of top plate (capm), past the 10000 um^2 that MIMTM.11 allows on \
             one merged bottom plate; each instance's coverage of it, which may overlap \
             another's: 6000 um^2 of X1/C2 (cap), 3000 um^2 of the cell's own and 3000 um^2 of \
             X3 (cap); keep their bottom plates apart"
        ),
        "{found:?}"
    );
}

#[test]
fn coverage_may_overlap_and_one_instance_alone_past_the_limit_is_named() {
    // X1's top plate, 110 by 100 um, alone passes the limit, joined by a
    // strap to X2's 60 by 100 um: keeping the plates apart wouldn't help, so
    // the words ask for X1's top plate smaller or its bottom plate split.
    let strap = own("m4", r(110_000, 40_000, 132_000, 45_000));
    let mut shapes: Vec<Flat<'static>> = Vec::new();
    shapes.extend(cap("X1", 0, 0, 110_000, 100_000));
    shapes.extend(cap("X2", 131_000, 0, 60_000, 100_000));
    shapes.push(strap);
    let found = overloaded(&shapes, &[LIMIT]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].ends_with(
            "11000 um^2 of X1 (cap) and 6000 um^2 of X2 (cap); the top plate of X1 (cap) over \
             it alone passes the limit: make that top plate smaller, or split its bottom plate \
             into pieces that hold no more"
        ),
        "{found:?}"
    );
    // The cell's own top plate over half of X2's: the piece holds 17,000
    // um^2 merged, which its coverage by instance, 11,000, 6,000 and 3,000,
    // overstates by their overlap.
    shapes.push(own("capm", r(131_000, 0, 161_000, 100_000)));
    let found = overloaded(&shapes, &[LIMIT]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains(
            "holds 17000 um^2 of top plate (capm), past the 10000 um^2 that MIMTM.11 allows on \
             one merged bottom plate; each instance's coverage of it, which may overlap \
             another's: 11000 um^2 of X1 (cap), 6000 um^2 of X2 (cap) and 3000 um^2 of the \
             cell's own;"
        ),
        "{found:?}"
    );
}
