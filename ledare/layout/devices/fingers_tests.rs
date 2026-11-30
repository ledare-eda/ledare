// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The fingers as fingers.py recognises them: each outcome of `_finger`,
//! a finger along y with its source either side, one along x, and each
//! refusal, in the Python's words; a dummy of the parallel devices told
//! apart by its size, and an NMOS from a PMOS dummy by its implant, as
//! parallel devices of one polarity are not; poly past all four sides;
//! diffusion that meets a channel at its corner alone; the diffusion that
//! a finger's source and drain enter, by its index; and the channels among
//! a cell's shapes, from the bottom left, as the Python gives them.

use super::*;

thread_local! {
    /// How many shapes `recognised` has found as a cell's own, through
    /// `own_of`, which a test counts so that each cell's shapes are found
    /// by the index of the paths, each shape once, whatever the machine's
    /// load.
    pub(super) static VISITED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many diffusion shapes the runs' bands have read (`Bands::run`),
    /// which a test counts so that each band's shapes are read once for
    /// its fingers, not once for each.
    pub(super) static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many spans, paths and scopes the runs' bands hold, joined once
    /// for a band or again for a path and scope, which a test counts so
    /// that they hold each shape about once, not once for each path that
    /// reads it.
    pub(super) static HELD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many nodes or shapes `RectIndex::candidates` has visited, which
    /// tests count so that within one cell, recognising many fingers visits
    /// `O(n log n)` nodes rather than scanning every poly, diffusion region
    /// and implant per finger.
    pub(super) static INDEX_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

fn shape<'a>(layer: &'a str, r: Rect, net: &'a str) -> Shape<'a> {
    Shape {
        layer,
        rect: r,
        net,
    }
}

fn mosfet(g: &str, s: &str, d: &str, width: i64, length: i64) -> Mosfet {
    Mosfet {
        g: g.to_string(),
        s: s.to_string(),
        d: d.to_string(),
        finger_width_nm: width,
        length_nm: length,
        ..Default::default()
    }
}

/// The MOSFETs of the tests' module: two of their own nets, and two on the
/// same nets of two sizes.
fn mosfets() -> Vec<(String, Mosfet)> {
    [
        ("MA", mosfet("ga", "sa", "da", 1000, 150)),
        ("MB", mosfet("gb", "sb", "db", 1000, 150)),
        ("MC", mosfet("gc", "sc", "dc", 1000, 150)),
        ("MD", mosfet("gc", "sc", "dc", 2000, 150)),
    ]
    .map(|(n, m)| (n.to_string(), m))
    .to_vec()
}

/// The device, direction and source side that `finger` recognises, or its refusal.
fn found(
    channel: Rect,
    polys: &[Shape<'_>],
    regions: &[Shape<'_>],
    mosfets: &[(String, Mosfet)],
    dummies: &[&str],
) -> String {
    match finger(&channel, polys, regions, &[], mosfets, dummies) {
        Err(wrong) => wrong,
        Ok((device, direction, source)) => format!("{device} {direction:?} {source:?}"),
    }
}

/// A channel, the poly and diffusion about it, the dummies and what
/// `finger` gives.
type Case<'a> = (Rect, Vec<Shape<'a>>, Vec<Shape<'a>>, Vec<&'a str>, &'a str);

#[test]
fn fingers_report_devices_directions_source_sides_and_geometric_refusals() {
    let mosfets = mosfets();
    let c = rect(0, 0, 150, 1000);
    let (left, right) = (rect(-300, 0, 0, 1000), rect(150, 0, 450, 1000));
    let gate = shape("poly", rect(0, -200, 150, 1200), "ga");
    let across = rect(0, 0, 1000, 150);
    let tall = rect(0, 0, 150, 2000);
    let cases: Vec<Case<'_>> = vec![
        // Poly spans y=-200..1200 across channel y=0..1000: Y. Gate ga and ends sa/da
        // select MA; sa touches x=0, Left.
        (
            c,
            vec![gate],
            vec![shape("diff", left, "sa"), shape("diff", right, "da")],
            vec![],
            "MA Y Some(Left)",
        ),
        // The same Y channel has sa at x=150: MA, source Right. This distinguishes
        // swapping the diffusion sides.
        (
            c,
            vec![gate],
            vec![shape("diff", left, "da"), shape("diff", right, "sa")],
            vec![],
            "MA Y Some(Right)",
        ),
        // Poly spans x=-200..1200 across x=0..1000: X. Gate gb and sb/db select MB; sb
        // reaches y=0, Bottom.
        (
            across,
            vec![shape("poly", rect(-200, 0, 1200, 150), "gb")],
            vec![
                shape("diff", rect(0, -300, 1000, 0), "sb"),
                shape("diff", rect(0, 150, 1000, 450), "db"),
            ],
            vec![],
            "MB X Some(Bottom)",
        ),
        // Two overlapping polys have distinct gate nets ga and gb: reject before
        // inspecting the diffusion, names sorted.
        (
            c,
            vec![gate, shape("poly", rect(0, -200, 150, 1200), "gb")],
            vec![shape("diff", left, "sa"), shape("diff", right, "da")],
            vec![],
            " has gates of ga and gb over it",
        ),
        // Poly starts at y=100, inside channel [0,1000], and spans no opposite x
        // sides: no crossing direction.
        (
            c,
            vec![shape("poly", rect(0, 100, 150, 1200), "ga")],
            vec![shape("diff", left, "sa"), shape("diff", right, "da")],
            vec![],
            " (ga): the poly over it doesn't cross it one way",
        ),
        // Y requires diffusion on x=0 and x=150; the latter has no region, hence right
        // is missing.
        (
            c,
            vec![gate],
            vec![shape("diff", left, "sa")],
            vec![],
            " (ga): no diffusion on its right",
        ),
        // At x=0, sa overlaps y=0..1000 and xx overlaps 500..1000: two left nets,
        // ordered sa then xx.
        (
            c,
            vec![gate],
            vec![
                shape("diff", left, "sa"),
                shape("diff", rect(-300, 500, 0, 1000), "xx"),
                shape("diff", right, "da"),
            ],
            vec![],
            " (ga): diffusion of sa and xx on its left",
        ),
        // Gate ga exists, but the unordered ends {sa,zz} match no device (MA needs
        // {sa,da}). No dummies supplied.
        (
            c,
            vec![gate],
            vec![shape("diff", left, "sa"), shape("diff", right, "zz")],
            vec![],
            " (gate ga, between sa and zz) is no MOSFET of the module",
        ),
        // The same unmatched {sa,zz}, now with a dummy candidate allowed: use the
        // dummy-aware refusal.
        (
            c,
            vec![gate],
            vec![shape("diff", left, "sa"), shape("diff", right, "zz")],
            vec!["MA"],
            " (gate ga, between sa and zz) is no MOSFET of the module or dummy of the cell",
        ),
        // Gate gc with {sc,dc} matches MC/MD. As dummies they separate by W=2000,
        // L=150: MD, Y, sc on Left.
        (
            tall,
            vec![shape("poly", rect(0, -200, 150, 2200), "gc")],
            vec![
                shape("diff", rect(-300, 0, 0, 2000), "sc"),
                shape("diff", rect(150, 0, 450, 2000), "dc"),
            ],
            vec!["MC", "MD"],
            "MD Y Some(Left)",
        ),
        // Poly crosses both axes; only Left/Right have diffusion, selecting Y and MA
        // with source sa on Left.
        (
            c,
            vec![shape("poly", rect(-50, -200, 200, 1200), "ga")],
            vec![shape("diff", left, "sa"), shape("diff", right, "da")],
            vec![],
            "MA Y Some(Left)",
        ),
        // The left region meets the channel only at (0,1000), zero overlap length: no
        // left diffusion.
        (
            c,
            vec![gate],
            vec![
                shape("diff", rect(-300, 1000, 0, 1300), "sa"),
                shape("diff", right, "da"),
            ],
            vec![],
            " (ga): no diffusion on its left",
        ),
        // No poly overlaps the channel, so no gate can be identified (before a
        // direction or device).
        (c, vec![], vec![], vec![], " has no gate over it"),
        // An X channel checks Bottom before Top; no region reaches y=0, so its lower
        // side is missing.
        (
            across,
            vec![shape("poly", rect(-200, 0, 1200, 150), "gb")],
            vec![shape("diff", rect(0, 150, 1000, 450), "db")],
            vec![],
            " (gb): no diffusion on its lower side",
        ),
        // The Bottom region is sb, but none reaches y=150: its upper side is missing.
        (
            across,
            vec![shape("poly", rect(-200, 0, 1200, 150), "gb")],
            vec![shape("diff", rect(0, -300, 1000, 0), "sb")],
            vec![],
            " (gb): no diffusion on its upper side",
        ),
        // The rotated gc dummy channel has W=2000 along x and L=150 along y: MD, X, sc
        // on Bottom.
        (
            rect(0, 0, 2000, 150),
            vec![shape("poly", rect(-200, 0, 2200, 150), "gc")],
            vec![
                shape("diff", rect(0, -300, 2000, 0), "sc"),
                shape("diff", rect(0, 150, 2000, 450), "dc"),
            ],
            vec!["MC", "MD"],
            "MD X Some(Bottom)",
        ),
    ];
    for (channel, polys, regions, dummies, expected) in cases {
        assert_eq!(
            found(channel, &polys, &regions, &mosfets, &dummies),
            expected
        );
    }
}

#[test]
fn parallel_devices_cant_be_told_apart_but_a_source_on_both_sides_is_none() {
    // M1 and M2 on the same nets and of one size, alike as dummies or
    // not; M4's source and drain one net, so that its source has no side.
    let mosfets: Vec<(String, Mosfet)> = [
        ("M1", mosfet("g", "s", "d", 1000, 150)),
        ("M2", mosfet("g", "s", "d", 1000, 150)),
        ("M4", mosfet("g", "s", "s", 1000, 150)),
    ]
    .map(|(n, m)| (n.to_string(), m))
    .to_vec();
    let c = |x: i64| rect(x, 0, x + 150, 1000);
    let shapes = [
        shape("diff", c(0), ""),
        shape("poly", rect(0, -200, 150, 1200), "g"),
        shape("diff", rect(-300, 0, 0, 1000), "s"),
        shape("diff", rect(150, 0, 450, 1000), "d"),
        shape("diff", c(2000), ""),
        shape("diff", rect(2000, 1000, 2150, 1300), "zz"),
        shape("diff", c(4000), ""),
        shape("poly", rect(4000, -200, 4150, 1200), "g"),
        shape("diff", rect(3700, 0, 4000, 1000), "s"),
        shape("diff", rect(4150, 0, 4450, 1000), "s"),
    ];
    let polys: Vec<Shape<'_>> = shapes
        .iter()
        .filter(|s| s.layer == "poly")
        .copied()
        .collect();
    let regions: Vec<Shape<'_>> = shapes
        .iter()
        .filter(|s| s.layer == "diff" && !s.net.is_empty())
        .copied()
        .collect();
    let parallel = " (gate g, between s and d) is M1 or M2, which are on the same nets: the \
                    fingers of parallel devices can't be told apart (LVS merges those of one \
                    cell and length)";
    for dummies in [&[][..], &["M1", "M2"][..]] {
        assert_eq!(found(c(0), &polys, &regions, &mosfets, dummies), parallel);
        assert_eq!(
            found(c(2000), &polys, &regions, &mosfets, dummies),
            " has no gate over it"
        );
        assert_eq!(
            found(c(4000), &polys, &regions, &mosfets, dummies),
            "M4 Y None"
        );
    }
    // The cell's channels: the one that is a finger of one device.
    assert_eq!(channels(&shapes, &mosfets), [("M4".to_string(), c(4000))]);
    assert_eq!(channels(&[], &mosfets), []);
    // The devices given in another order, the module's: the parallel ones
    // named by name, as the Python sorts them.
    let reversed: Vec<(String, Mosfet)> = mosfets.iter().rev().cloned().collect();
    assert_eq!(found(c(0), &polys, &regions, &reversed, &[]), parallel);
}

#[test]
fn channels_run_from_the_bottom_left() {
    // Three fingers of MA and MB, listed out of order: by y0, then x0,
    // then the device.
    let mosfets = mosfets();
    let mut shapes = Vec::new();
    for (x, y, gate, s, d) in [
        (2000, 0, "gb", "sb", "db"),
        (0, 3000, "ga", "sa", "da"),
        (0, 0, "ga", "sa", "da"),
    ] {
        shapes.push(shape("diff", rect(x, y, x + 150, y + 1000), ""));
        shapes.push(shape("poly", rect(x, y - 200, x + 150, y + 1200), gate));
        shapes.push(shape("diff", rect(x - 300, y, x, y + 1000), s));
        shapes.push(shape("diff", rect(x + 150, y, x + 450, y + 1000), d));
    }
    let found: Vec<(String, Rect)> = channels(&shapes, &mosfets);
    assert_eq!(
        found,
        [
            ("MA".to_string(), rect(0, 0, 150, 1000)),
            ("MB".to_string(), rect(2000, 0, 2150, 1000)),
            ("MA".to_string(), rect(0, 3000, 150, 4000)),
        ]
    );
}

#[test]
fn diffusion_beside_a_channel_reaches_its_edge_from_outside() {
    // Along a stretch of the edge, reaching it: one that stops short isn't
    // beside, nor one that meets it at a corner alone; one that reaches
    // across the edge is, as the Python reads it.
    let c = rect(0, 0, 100, 100);
    let regions = [
        shape("diff", rect(-50, 0, 0, 100), "left"),
        shape("diff", rect(-50, 100, 0, 150), "corner"),
        shape("diff", rect(-50, 0, -10, 100), "short"),
        shape("diff", rect(100, 50, 150, 60), "right"),
        shape("diff", rect(0, -50, 100, 0), "bottom"),
        shape("diff", rect(20, 100, 30, 200), "top"),
        shape("diff", rect(90, 0, 150, 100), "into"),
    ];
    let nets = |side| beside(&c, side, &regions).into_iter().collect::<Vec<_>>();
    assert_eq!(nets(Side::Left), ["left"]);
    assert_eq!(nets(Side::Right), ["into", "right"]);
    assert_eq!(nets(Side::Bottom), ["bottom"]);
    assert_eq!(nets(Side::Top), ["top"]);
}

#[test]
fn the_diffusion_that_a_fingers_source_and_drain_enter() {
    // Two fingers along y that share the diffusion between them, at a
    // row's two ends: each's source and drain enter the first region on
    // its side, the shared one both. A finger along x, its source above.
    // Where the source and drain are one net, the source's is on the left.
    let regions = [
        shape("diff", rect(-100, 0, 0, 100), "s"),
        shape("diff", rect(100, 0, 200, 100), "d"),
        shape("diff", rect(100, 0, 200, 50), "d"),
        shape("diff", rect(300, 0, 400, 100), "s"),
        shape("diff", rect(1000, -100, 1100, 0), "y"),
        shape("diff", rect(1000, 100, 1100, 200), "x"),
    ];
    let left = rect(0, 0, 100, 100);
    let right = rect(200, 0, 300, 100);
    let across = rect(1000, 0, 1100, 100);
    let y = Direction::Y;
    assert_eq!(
        diffusions(&left, y, Some(Side::Left), &regions),
        Some((0, 1))
    );
    assert_eq!(
        diffusions(&right, y, Some(Side::Right), &regions),
        Some((3, 1))
    );
    assert_eq!(diffusions(&left, y, None, &regions), Some((0, 1)));
    let x = Direction::X;
    assert_eq!(
        diffusions(&across, x, Some(Side::Top), &regions),
        Some((5, 4))
    );
    assert_eq!(diffusions(&rect(500, 0, 600, 100), y, None, &regions), None);
}

#[test]
fn a_region_beside_a_channel_across_all_of_64_bits() {
    // A channel and a region whose overlap along it passes 64 bits, which
    // fingers.py's `_beside` measures with Python's ints: the region's net.
    let channel = Rect::new(0, -10, 10, i64::MAX);
    let region = shape("diff", Rect::new(-5, i64::MIN, 0, i64::MAX), "s");
    assert_eq!(
        beside(&channel, Side::Left, &[region]),
        BTreeSet::from(["s"])
    );
    let wide = Rect::new(-10, 0, i64::MAX, 10);
    let below = shape("diff", Rect::new(i64::MIN, -5, i64::MAX, 0), "d");
    assert_eq!(beside(&wide, Side::Bottom, &[below]), BTreeSet::from(["d"]));
}

#[test]
fn equal_channels_are_each_their_own_shape() {
    // Two channels of one rectangle, each of its own shape: each by its
    // index, in the shapes' order (fingers_test.py's
    // ShapesTest.test_channels_are_the_shapes_own_rectangles, its nets
    // named as `mosfets` names them; the Python's `is` of each rectangle
    // is the index that the binding gave it back by).
    let channel = rect(1, 0, 2, 2);
    let shapes = [
        shape("poly", rect(1, -1, 2, 3), "ga"),
        shape("diff", rect(0, 0, 1, 2), "sa"),
        shape("diff", channel, ""),
        shape("diff", channel, ""),
        shape("diff", rect(2, 0, 3, 2), "da"),
    ];
    let at = channels_at(&shapes, &mosfets());
    assert_eq!(at, [("MA".to_string(), 2), ("MA".to_string(), 3)]);
    assert_eq!(
        channels(&shapes, &mosfets()),
        [("MA".to_string(), channel), ("MA".to_string(), channel)]
    );
}

#[test]
fn equal_channels_of_one_mosfet_of_no_size_are_each_their_own_shape() {
    // fingers_test.py's ShapesTest.test_channels_are_the_shapes_own_rectangles
    // on its own input, after review (F-1b): one MOSFET, M, on d, g, s and
    // b, its width and length unset; its two equal channels each by its
    // index, in the shapes' order.
    let channel = rect(1, 0, 2, 2);
    let shapes = [
        shape("poly", rect(1, -1, 2, 3), "g"),
        shape("diff", rect(0, 0, 1, 2), "s"),
        shape("diff", channel, ""),
        shape("diff", channel, ""),
        shape("diff", rect(2, 0, 3, 2), "d"),
    ];
    let mosfets = [(
        "M".to_string(),
        Mosfet {
            d: "d".to_string(),
            g: "g".to_string(),
            s: "s".to_string(),
            b: "b".to_string(),
            ..Default::default()
        },
    )];
    assert_eq!(
        channels_at(&shapes, &mosfets),
        [("M".to_string(), 2), ("M".to_string(), 3)]
    );
    assert_eq!(
        channels(&shapes, &mosfets),
        [("M".to_string(), channel), ("M".to_string(), channel)]
    );
}

/// A MOSFET of `polarity` on `vss` all four, as a row's end dummy is.
fn on_vss(polarity: Polarity) -> Mosfet {
    Mosfet {
        polarity: polarity.into(),
        ..mosfet("vss", "vss", "vss", 1000, 150)
    }
}

/// The shapes of a finger on `vss` at `x`, under the implants `over`.
fn vss_finger<'a>(x: i64, over: &[&'a str]) -> Vec<Shape<'a>> {
    let mut shapes = vec![
        shape("diff", rect(x, 0, x + 150, 1000), ""),
        shape("poly", rect(x, -200, x + 150, 1200), "vss"),
        shape("diff", rect(x - 300, 0, x, 1000), "vss"),
        shape("diff", rect(x + 150, 0, x + 450, 1000), "vss"),
    ];
    for layer in over {
        shapes.push(shape(layer, rect(x - 500, -300, x + 650, 1300), ""));
    }
    shapes
}

#[test]
fn an_nmos_and_a_pmos_dummy_of_one_size_are_told_apart_by_their_implant() {
    // An NMOS and a PMOS dummy on vss, of one size: the implant over a
    // channel tells which it is; under neither implant, or both, it is
    // either, and refused, as it was before implants were read.
    let mosfets: Vec<(String, Mosfet)> = [
        ("dummy1", on_vss(Polarity::NMOS)),
        ("dummy2", on_vss(Polarity::PMOS)),
    ]
    .map(|(n, m)| (n.to_string(), m))
    .to_vec();
    let dummies = ["dummy1", "dummy2"];
    let either = " (gate vss, between vss and vss) is dummy1 or dummy2, which are on the same \
                  nets: the fingers of parallel devices can't be told apart (LVS merges those \
                  of one cell and length)";
    let at = |over: &[&str]| {
        let shapes = vss_finger(0, over);
        let polys: Vec<Shape<'_>> = shapes
            .iter()
            .filter(|s| s.layer == "poly")
            .copied()
            .collect();
        let regions: Vec<Shape<'_>> = shapes
            .iter()
            .filter(|s| s.layer == "diff" && !s.net.is_empty())
            .copied()
            .collect();
        let implants: Vec<Shape<'_>> = shapes
            .iter()
            .filter(|s| is_implant(s.layer))
            .copied()
            .collect();
        match finger(
            &shapes[0].rect,
            &polys,
            &regions,
            &implants,
            &mosfets,
            &dummies,
        ) {
            Err(wrong) => wrong,
            Ok((device, direction, source)) => format!("{device} {direction:?} {source:?}"),
        }
    };
    assert_eq!(at(&["nplus"]), "dummy1 Y None");
    assert_eq!(at(&["pplus"]), "dummy2 Y None");
    assert_eq!(at(&[]), either);
    assert_eq!(at(&["nplus", "pplus"]), either);
    // A layer that is no implant's says nothing.
    assert_eq!(at(&["nwell"]), either);
    // The cell's channels: each under its implant, each its dummy's; with
    // no implant among the shapes, neither, as before.
    let mut shapes = vss_finger(0, &["nplus"]);
    shapes.extend(vss_finger(2000, &["pplus"]));
    assert_eq!(
        channels(&shapes, &mosfets),
        [
            ("dummy1".to_string(), rect(0, 0, 150, 1000)),
            ("dummy2".to_string(), rect(2000, 0, 2150, 1000)),
        ]
    );
    let bare: Vec<Shape<'_>> = shapes
        .iter()
        .filter(|s| !is_implant(s.layer))
        .copied()
        .collect();
    assert_eq!(channels(&bare, &mosfets), []);
}

#[test]
fn parallel_devices_of_one_polarity_stay_refused_under_their_implant() {
    // Two NMOS dummies of one size on vss, and a PMOS: under the n
    // implant, the two NMOS are parallel, and refused; under the p, the
    // PMOS alone.
    let mosfets: Vec<(String, Mosfet)> = [
        ("dummy1", on_vss(Polarity::NMOS)),
        ("dummy2", on_vss(Polarity::NMOS)),
        ("dummy3", on_vss(Polarity::PMOS)),
    ]
    .map(|(n, m)| (n.to_string(), m))
    .to_vec();
    let mut shapes = vss_finger(0, &["nplus"]);
    shapes.extend(vss_finger(2000, &["pplus"]));
    assert_eq!(
        channels(&shapes, &mosfets),
        [("dummy3".to_string(), rect(2000, 0, 2150, 1000))]
    );
    let polys: Vec<Shape<'_>> = shapes
        .iter()
        .filter(|s| s.layer == "poly")
        .copied()
        .collect();
    let regions: Vec<Shape<'_>> = shapes
        .iter()
        .filter(|s| s.layer == "diff" && !s.net.is_empty())
        .copied()
        .collect();
    let implants: Vec<Shape<'_>> = shapes
        .iter()
        .filter(|s| is_implant(s.layer))
        .copied()
        .collect();
    let dummies = ["dummy1", "dummy2", "dummy3"];
    assert_eq!(
        finger(
            &rect(0, 0, 150, 1000),
            &polys,
            &regions,
            &implants,
            &mosfets,
            &dummies
        ),
        Err(
            " (gate vss, between vss and vss) is dummy1 or dummy2, which are on the same nets: \
             the fingers of parallel devices can't be told apart (LVS merges those of one cell \
             and length)"
                .to_string()
        )
    );
}

#[test]
fn a_channel_of_one_candidate_is_its_under_either_implant() {
    // The polarity narrows only candidates of two: a channel of one
    // device is that device's under the other polarity's implant too,
    // which DRC and LVS judge, not the recognition.
    let mosfets = vec![("dummy1".to_string(), on_vss(Polarity::NMOS))];
    let shapes = vss_finger(0, &["pplus"]);
    assert_eq!(
        channels(&shapes, &mosfets),
        [("dummy1".to_string(), rect(0, 0, 150, 1000))]
    );
}

#[test]
fn the_polarity_chooses_no_dummy_of_another_size() {
    // An NMOS dummy 1 um wide and a PMOS 2 um wide on vss: a channel
    // 1.5 um wide is neither's, under either implant, and refused as
    // before; one 1 um wide is the NMOS's by its size, under the p implant
    // too, as the polarity narrows only candidates of two.
    let mosfets: Vec<(String, Mosfet)> = [
        ("dummy1", on_vss(Polarity::NMOS)),
        (
            "dummy2",
            Mosfet {
                finger_width_nm: 2000,
                ..on_vss(Polarity::PMOS)
            },
        ),
    ]
    .map(|(n, m)| (n.to_string(), m))
    .to_vec();
    let dummies = ["dummy1", "dummy2"];
    let at = |height: i64, implant: &str| {
        let polys = [shape("poly", rect(0, -200, 150, height + 200), "vss")];
        let regions = [
            shape("diff", rect(-300, 0, 0, height), "vss"),
            shape("diff", rect(150, 0, 450, height), "vss"),
        ];
        let implants = [shape(implant, rect(-500, -300, 650, height + 300), "")];
        let channel = rect(0, 0, 150, height);
        match finger(&channel, &polys, &regions, &implants, &mosfets, &dummies) {
            Err(wrong) => wrong,
            Ok((device, _, _)) => device,
        }
    };
    for implant in ["nplus", "pplus"] {
        assert!(at(1500, implant).contains(" is dummy1 or dummy2, which are on the same nets"));
    }
    assert_eq!(at(1000, "pplus"), "dummy1");
    assert_eq!(at(2000, "nplus"), "dummy2");
}

#[test]
fn an_implant_tells_the_polarity_where_it_covers_the_channel_alone() {
    // The union of one implant's shapes over the whole channel, and none
    // of the other's over any of it: a sliver, a part, or a part of the
    // other's beside a whole cover, tells nothing.
    let c = rect(0, 0, 150, 1000);
    let polarity_of = |shapes: &[Shape<'_>]| polarity(&c, shapes);
    let n = |r: Rect| shape("nplus", r, "");
    let p = |r: Rect| shape("pplus", r, "");
    assert_eq!(
        polarity_of(&[n(rect(-50, -50, 200, 1050))]),
        Some(Polarity::NMOS)
    );
    assert_eq!(polarity_of(&[p(c)]), Some(Polarity::PMOS));
    // Two shapes that cover it between them.
    assert_eq!(
        polarity_of(&[n(rect(-50, -50, 200, 500)), n(rect(-50, 500, 200, 1050))]),
        Some(Polarity::NMOS)
    );
    // A sliver 1 nm wide, and half of it.
    assert_eq!(polarity_of(&[n(rect(0, 0, 1, 1000))]), None);
    assert_eq!(polarity_of(&[p(rect(-50, -50, 200, 500))]), None);
    // A whole cover and a tap's implant reaching over its edge.
    assert_eq!(
        polarity_of(&[n(rect(-50, -50, 200, 1050)), p(rect(-50, 900, 200, 1200))]),
        None
    );
    // The other's touching its edge alone overlaps none of it.
    assert_eq!(
        polarity_of(&[n(rect(-50, -50, 200, 1000)), p(rect(-50, 1000, 200, 1200))]),
        Some(Polarity::NMOS)
    );
    assert_eq!(polarity_of(&[]), None);
}

/// A MOSFET of `fingers` fingers, d, g and s its nets, 1 um wide and 150
/// nm long, as the scenario's module has it.
fn counted(d: &str, g: &str, s: &str, fingers: i32) -> Mosfet {
    Mosfet {
        fingers,
        multiplier: 1,
        ..mosfet(g, s, d, 1000, 150)
    }
}

fn flat<'a>(path: &'a str, layer: &'a str, r: Rect, net: &'a str) -> Flat<'a> {
    Flat {
        path,
        layer,
        rect: r,
        net,
        scope: "",
    }
}

/// The leaf's shapes, as `Cell.flat` gives them at `path`, moved by `dx`:
/// a channel, its gate, its source's and drain's diffusion, and an n-well
/// around it.
fn leaf_shapes(path: &str, dx: i64) -> Vec<Flat<'_>> {
    vec![
        flat(path, "diff", rect(dx, 0, dx + 150, 1000), ""),
        flat(path, "poly", rect(dx, -200, dx + 150, 1200), "g"),
        flat(path, "diff", rect(dx - 500, 0, dx, 1000), "s"),
        flat(path, "diff", rect(dx + 150, 0, dx + 650, 1000), "d"),
        flat(path, "nwell", rect(dx - 2000, -2000, dx + 2000, 3000), ""),
    ]
}

fn modules() -> Vec<(&'static str, Vec<(String, Mosfet)>)> {
    vec![
        (
            "top",
            vec![
                ("M1".to_owned(), counted("d", "g", "s", 2)),
                ("M2".to_owned(), counted("y", "x", "z", 1)),
            ],
        ),
        ("leaf", vec![("M3".to_owned(), counted("d", "g", "s", 1))]),
    ]
}

fn placed<'a>(path: &'a str, name: &'a str) -> Placed<'a> {
    Placed {
        path,
        name,
        external: false,
        dummies: vec![],
    }
}

#[test]
fn every_problem_of_every_cell_in_the_pythons_words_and_order() {
    // The top's own finger of M1, a channel of no gate, an n-well of no
    // finger's; the leaf placed as X1, 20 um right; and a cell of no
    // module placed as X2.
    let mut shapes = vec![
        flat("", "diff", rect(0, 0, 150, 1000), ""),
        flat("", "poly", rect(0, -200, 150, 1200), "g"),
        flat("", "diff", rect(-500, 0, 0, 1000), "s"),
        flat("", "diff", rect(150, 0, 650, 1000), "d"),
        flat("", "diff", rect(5000, 0, 5150, 1000), ""),
        flat("", "nwell", rect(10000, 0, 12000, 2000), ""),
    ];
    shapes.extend(leaf_shapes("X1", 20000));
    let walk = [
        placed("", "top"),
        placed("X1", "leaf"),
        placed("X2", "orphan"),
    ];
    assert_eq!(
        recognised(&shapes, &walk, &modules()),
        Err(vec![
            "top: channel at (5, 0)-(5.15, 1) um has no gate over it".to_owned(),
            "top: M1 has 2 fingers in the schematic but 1 in the cell".to_owned(),
            "top: M2 has 1 finger in the schematic but 0 in the cell".to_owned(),
            "X2 (orphan): the circuit has no module orphan".to_owned(),
        ])
    );
}

#[test]
fn a_finger_with_its_run_its_diffusions_and_its_wells_edges() {
    let found = recognised(&leaf_shapes("", 0), &[placed("", "leaf")], &modules());
    let edge = |x0, y0, x1, y1| Edge { x0, y0, x1, y1 };
    assert_eq!(
        found,
        Ok(vec![Found {
            path: String::new(),
            module: "leaf".to_owned(),
            device: "M3".to_owned(),
            channel: rect(0, 0, 150, 1000),
            direction: Direction::Y,
            source: Some(Side::Left),
            diffusion: rect(-500, 0, 650, 1000),
            source_diffusion: 2,
            drain_diffusion: 3,
            well: Within::In,
            region: Some(0),
            wells: vec![
                edge(2000, -2000, 2000, 3000),
                edge(-2000, -2000, -2000, 3000),
                edge(-2000, -2000, 2000, -2000),
                edge(-2000, 3000, 2000, 3000),
            ],
            dummy: false,
        }])
    );
}

#[test]
fn the_outline_of_overlapping_and_abutting_wells() {
    let edge = |x0, y0, x1, y1| Edge { x0, y0, x1, y1 };
    assert_eq!(
        edges(&[
            rect(0, 0, 10, 10),
            rect(5, 5, 15, 15),
            rect(30, 0, 40, 10),
            rect(40, 0, 50, 10),
        ]),
        [
            edge(0, 0, 0, 10),
            edge(5, 10, 5, 15),
            edge(10, 0, 10, 5),
            edge(15, 5, 15, 15),
            edge(30, 0, 30, 10),
            edge(50, 0, 50, 10),
            edge(0, 0, 10, 0),
            edge(30, 0, 50, 0),
            edge(10, 5, 15, 5),
            edge(0, 10, 5, 10),
            edge(30, 10, 50, 10),
            edge(5, 15, 15, 15),
        ]
    );
}

#[test]
fn an_edge_is_near_to_its_reach_and_no_farther() {
    let channel = rect(0, 0, 100, 100);
    let at = |x: i64| Edge {
        x0: x,
        y0: 0,
        x1: x,
        y1: 100,
    };
    assert_eq!(at(100 + WELL_REACH_NM).near(&channel), Some(400_000_000));
    assert_eq!(at(101 + WELL_REACH_NM).near(&channel), None);
    // A corner's distance, squared: 3² + 4² for 5 nm.
    let corner = Edge {
        x0: 103,
        y0: 104,
        x1: 200,
        y1: 104,
    };
    assert_eq!(corner.near(&channel), Some(25));
    assert_eq!(at(i64::MAX).near(&channel), None);
}

#[test]
fn each_cells_shapes_are_read_once_however_many_cells_are_placed() {
    // 4,000 placed cells of 20 shapes each: each cell's own are found by
    // one index of the paths, so the shapes read as a cell's own are the
    // shapes, not the placements times the shapes.
    let paths: Vec<String> = (0..4000).map(|k| format!("X{k}")).collect();
    let mut shapes = Vec::new();
    for (k, path) in paths.iter().enumerate() {
        for j in 0..20 {
            let x = (k as i64) * 100_000 + j * 1000;
            shapes.push(flat(path, "m1", rect(x, 0, x + 500, 500), "a"));
        }
    }
    let mut walk = vec![placed("", "top")];
    walk.extend(paths.iter().map(|p| placed(p, "empty")));
    let modules = vec![("top", vec![]), ("empty", vec![])];
    VISITED.with(|visited| visited.set(0));
    assert_eq!(recognised(&shapes, &walk, &modules), Ok(vec![]));
    assert_eq!(VISITED.with(std::cell::Cell::get), shapes.len());
}

/// A diffusion shape of the flat cell, of `path` and drawn in `scope`.
fn diff<'a>(path: &'a str, scope: &'a str, r: Rect) -> Flat<'a> {
    Flat {
        path,
        layer: "diff",
        rect: r,
        net: "",
        scope,
    }
}

/// `run` of `channel` as `recognised` gave it every diffusion shape that
/// the finger at `path`, drawn in `scope`, reads.
fn run_of_every(
    diffusion: &[&Flat<'_>],
    channel: &Rect,
    direction: Direction,
    path: &str,
    scope: &str,
) -> Rect {
    let runs: Vec<Rect> = (diffusion.iter())
        .filter(|s| s.path != path || s.scope == scope)
        .map(|s| s.rect)
        .collect();
    run(channel, direction, &runs)
}

/// A generator of numbers, xorshift's, for the cells made up here.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, n: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as i64
    }
}

/// On cells made up of diffusion of two paths and two scopes, in rows and
/// columns that touch, overlap and stand apart, some spanning many bands,
/// each channel's run by the bands is `run`'s of every shape, either way,
/// of either path and scope.
#[test]
fn the_bands_give_run_s_answer() {
    let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
    for case in 0..200 {
        let mut shapes = Vec::new();
        let count = 1 + numbers.below(60);
        for _ in 0..count {
            let path = ["", "X1"][numbers.below(2) as usize];
            let scope = ["", "s"][numbers.below(2) as usize];
            let x0 = numbers.below(12) * 500 - 3000;
            let y0 = numbers.below(12) * 500 - 3000;
            let long = if numbers.below(10) == 0 {
                4_000_000
            } else {
                500 * (1 + numbers.below(6))
            };
            let (w, h) = if numbers.below(2) == 0 {
                (long, 500)
            } else {
                (500, long)
            };
            shapes.push(diff(path, scope, rect(x0, y0, x0 + w, y0 + h)));
        }
        let diffusion: Vec<&Flat<'_>> = shapes.iter().collect();
        let bands = Bands::of(&diffusion);
        let mut joined = JoinedSpans::default();
        for s in &shapes {
            for direction in [Direction::X, Direction::Y] {
                for (path, scope) in [("", ""), ("X1", "s"), (s.path, s.scope)] {
                    assert_eq!(
                        bands.run(&mut joined, &s.rect, direction, path, scope),
                        run_of_every(&diffusion, &s.rect, direction, path, scope),
                        "case {case}: {} {direction:?} {path:?} {scope:?}",
                        s.rect
                    );
                }
            }
        }
    }
}

/// A chain of shapes that touch end to end across a hundred bands joins
/// whole, from a channel at either end; one that spans more bands than the
/// grid holds a shape in is read for every band.
#[test]
fn a_chain_across_many_bands_and_a_shape_past_them() {
    let mut shapes: Vec<Flat<'_>> = (0..200)
        .map(|k| diff("", "", rect(k * 1000, 0, (k + 1) * 1000, 500)))
        .collect();
    shapes.push(diff(
        "",
        "",
        rect(-5000, 10_000, 5000, 10_000 + 3 * BAND * MOST_BANDS),
    ));
    let diffusion: Vec<&Flat<'_>> = shapes.iter().collect();
    let bands = Bands::of(&diffusion);
    assert_eq!(bands.tall, [200]);
    let mut joined = JoinedSpans::default();
    for channel in [rect(0, 0, 1000, 500), rect(199_000, 0, 200_000, 500)] {
        assert_eq!(
            bands.run(&mut joined, &channel, Direction::Y, "", ""),
            rect(0, 0, 200_000, 500)
        );
    }
    let high = rect(
        -1000,
        2 * BAND * MOST_BANDS,
        1000,
        2 * BAND * MOST_BANDS + 500,
    );
    assert_eq!(
        bands.run(&mut joined, &high, Direction::X, "", ""),
        rect(-1000, 10_000, 1000, 10_000 + 3 * BAND * MOST_BANDS)
    );
}

/// Of the finger's own cell, only its own drawing's diffusion joins its
/// run; every other cell's does, each kept apart by the path and scope that
/// read it.
#[test]
fn a_run_reads_its_own_drawing_and_other_cells() {
    let shapes = [
        diff("X1", "a", rect(0, 0, 1000, 500)),
        diff("X1", "b", rect(1000, 0, 2000, 500)),
        diff("X2", "", rect(-1000, 0, 0, 500)),
    ];
    let diffusion: Vec<&Flat<'_>> = shapes.iter().collect();
    let bands = Bands::of(&diffusion);
    let mut joined = JoinedSpans::default();
    let channel = rect(0, 0, 1000, 500);
    assert_eq!(
        bands.run(&mut joined, &channel, Direction::Y, "X1", "a"),
        rect(-1000, 0, 1000, 500)
    );
    assert_eq!(
        bands.run(
            &mut joined,
            &rect(1000, 0, 2000, 500),
            Direction::Y,
            "X1",
            "b"
        ),
        rect(1000, 0, 2000, 500)
    );
    assert_eq!(
        bands.run(&mut joined, &channel, Direction::Y, "X3", ""),
        rect(-1000, 0, 2000, 500)
    );
}

/// Fifty rows of forty shapes, each of whose twenty fingers joins its
/// row's run: each band's shapes are read once, for its fingers, and no
/// other band's, where `recognised` gave each finger every shape.
#[test]
fn a_band_is_read_once_for_its_fingers() {
    let mut shapes = Vec::new();
    for row in 0..50 {
        let y = row * 10 * BAND;
        for k in 0..40 {
            shapes.push(diff("", "", rect(k * 300, y, (k + 1) * 300, y + 500)));
        }
    }
    let diffusion: Vec<&Flat<'_>> = shapes.iter().collect();
    let bands = Bands::of(&diffusion);
    let mut joined = JoinedSpans::default();
    READ.with(|read| read.set(0));
    for row in 0..50 {
        let y = row * 10 * BAND;
        for k in (0..40).step_by(2) {
            let channel = rect(k * 300, y, (k + 1) * 300, y + 500);
            assert_eq!(
                bands.run(&mut joined, &channel, Direction::Y, "", ""),
                rect(0, y, 12_000, y + 500)
            );
        }
    }
    let read = READ.with(std::cell::Cell::get);
    assert_eq!(read, shapes.len());
}

/// Two thousand placed cells in one row, each its own shape of diffusion at
/// the same height, each with a finger: the row's band is read once for
/// every finger, whatever their paths, where spans joined for each path
/// read the row for each.
#[test]
fn a_row_of_placed_cells_is_read_once() {
    let paths: Vec<String> = (0..2000).map(|k| format!("X{k}")).collect();
    let shapes: Vec<Flat<'_>> = (paths.iter().enumerate())
        .map(|(k, path)| {
            let x = k as i64 * 1000;
            diff(path, "", rect(x, 0, x + 600, 500))
        })
        .collect();
    let diffusion: Vec<&Flat<'_>> = shapes.iter().collect();
    let bands = Bands::of(&diffusion);
    let mut joined = JoinedSpans::default();
    READ.with(|read| read.set(0));
    HELD.with(|held| held.set(0));
    for s in &shapes {
        let channel = rect(s.rect.x0 + 200, 0, s.rect.x0 + 400, 500);
        assert_eq!(
            bands.run(&mut joined, &channel, Direction::Y, s.path, s.scope),
            s.rect
        );
    }
    let read = READ.with(std::cell::Cell::get);
    assert!(read <= shapes.len(), "{read} shapes read");
    // Each shape's span once, and its path and scope once.
    let held = HELD.with(std::cell::Cell::get);
    assert!(held <= 2 * shapes.len(), "{held} spans held");
}

/// A channel whose rectangle is inverted, as only a caller that doesn't
/// check its rectangles gives one, along its run or across it: its run is
/// `run`'s, of every shape, the first joined span that holds it.
#[test]
fn an_inverted_channel_takes_run_s_span() {
    let shapes = [
        diff("", "", rect(400, 0, 500, 1000)),
        diff("", "", rect(100, 0, 200, 1000)),
        diff("", "", rect(0, 20_000, 1000, 20_500)),
    ];
    let diffusion: Vec<&Flat<'_>> = shapes.iter().collect();
    let bands = Bands::of(&diffusion);
    let mut joined = JoinedSpans::default();
    for (channel, found) in [
        (rect(500, 0, 100, 1000), rect(100, 0, 200, 1000)),
        (
            rect(200, 25_000, 300, 20_000),
            rect(0, 25_000, 1000, 20_000),
        ),
    ] {
        let every = run_of_every(&diffusion, &channel, Direction::Y, "", "");
        assert_eq!(every, found);
        assert_eq!(
            bands.run(&mut joined, &channel, Direction::Y, "", ""),
            found
        );
    }
}

/// Two thousand placed cells in a row, abutting, each finger's span across
/// its run from its own height to one top, so that each finger's band
/// covers every earlier cell's diffusion, and a shape of the last cell's
/// other drawing past the row's end: every run is `run`'s, of every shape
/// that it reads, the last's without that shape, and the bands hold about
/// as many spans as the cell's diffusion, not a band for each finger of
/// every earlier cell's.
#[test]
fn nested_bands_hold_no_more_than_the_diffusion() {
    let paths: Vec<String> = (0..2000).map(|k| format!("X{k}")).collect();
    let mut shapes: Vec<Flat<'_>> = (paths.iter().enumerate())
        .map(|(k, path)| {
            let x = k as i64 * 1000;
            diff(path, "", rect(x, k as i64, x + 1000, 10_000))
        })
        .collect();
    shapes.push(diff(
        &paths[1999],
        "other",
        rect(2_000_000, 0, 2_000_500, 10_000),
    ));
    let diffusion: Vec<&Flat<'_>> = shapes.iter().collect();
    let bands = Bands::of(&diffusion);
    let mut joined = JoinedSpans::default();
    HELD.with(|held| held.set(0));
    for s in &shapes[..2000] {
        let channel = rect(s.rect.x0 + 200, s.rect.y0, s.rect.x0 + 400, 10_000);
        let found = bands.run(&mut joined, &channel, Direction::Y, s.path, s.scope);
        assert_eq!(
            found,
            run_of_every(&diffusion, &channel, Direction::Y, s.path, s.scope)
        );
        assert_eq!(found, rect(0, s.rect.y0, s.rect.x1, 10_000));
    }
    assert!(joined.full);
    let held = HELD.with(std::cell::Cell::get);
    assert!(held <= 4 * shapes.len() + 4096, "{held} spans held");
}

/// Diffusion whose rectangle is inverted, as only a caller that doesn't
/// check its rectangles gives: every run is `run`'s, of every shape, on
/// the review's cell and on cells made up with inverted shapes among them.
#[test]
fn inverted_diffusion_gives_run_s_answer() {
    let shapes = [
        diff("", "", rect(0, 0, 150, 1000)),
        diff("", "", rect(-300, 0, 0, 1000)),
        diff("", "", rect(150, 0, 450, 1000)),
        diff("", "", rect(600, 0, -1000, 1000)),
    ];
    let diffusion: Vec<&Flat<'_>> = shapes.iter().collect();
    let bands = Bands::of(&diffusion);
    let mut joined = JoinedSpans::default();
    let channel = rect(0, 0, 150, 1000);
    assert_eq!(
        run_of_every(&diffusion, &channel, Direction::Y, "", ""),
        rect(-300, 0, 450, 1000)
    );
    assert_eq!(
        bands.run(&mut joined, &channel, Direction::Y, "", ""),
        rect(-300, 0, 450, 1000)
    );
    let mut numbers = Numbers(0x2545_f491_4f6c_dd1d);
    for case in 0..200 {
        let mut shapes = Vec::new();
        for _ in 0..1 + numbers.below(40) {
            let path = ["", "X1"][numbers.below(2) as usize];
            let scope = ["", "s"][numbers.below(2) as usize];
            let (x0, y0) = (numbers.below(12) * 250, numbers.below(12) * 250);
            let (w, h) = (250 * (1 + numbers.below(6)), 250 * (1 + numbers.below(6)));
            let r = match numbers.below(4) {
                0 => rect(x0 + w, y0, x0, y0 + h),
                1 => rect(x0, y0 + h, x0 + w, y0),
                _ => rect(x0, y0, x0 + w, y0 + h),
            };
            shapes.push(diff(path, scope, r));
        }
        let diffusion: Vec<&Flat<'_>> = shapes.iter().collect();
        let bands = Bands::of(&diffusion);
        let mut joined = JoinedSpans::default();
        for s in &shapes {
            for direction in [Direction::X, Direction::Y] {
                assert_eq!(
                    bands.run(&mut joined, &s.rect, direction, s.path, s.scope),
                    run_of_every(&diffusion, &s.rect, direction, s.path, s.scope),
                    "case {case}: {} {direction:?}",
                    s.rect
                );
            }
        }
    }
}

/// Six thousand long strips of diffusion, as tap rows and guard rings
/// are, each across a thousand bands either way: each is held in at most
/// four bands of each way, the rest apart, read for every band.
#[test]
fn a_long_shape_is_held_in_few_bands() {
    let shapes: Vec<Flat<'_>> = (0..6000)
        .map(|k| {
            let at = k * 3000;
            if k % 2 == 0 {
                diff("", "", rect(0, at, 2_000_000, at + 500))
            } else {
                diff("", "", rect(at, 0, at + 500, 2_000_000))
            }
        })
        .collect();
    let diffusion: Vec<&Flat<'_>> = shapes.iter().collect();
    let bands = Bands::of(&diffusion);
    let entries: usize = (bands.rows.values().chain(bands.columns.values()))
        .map(Vec::len)
        .sum();
    assert!(entries <= 8 * shapes.len(), "{entries} entries");
    assert_eq!(bands.tall.len() + bands.wide.len(), shapes.len());
}

// --- Differential tests: indexed per-cell recognition vs old scan reference ---

/// The old linear `dict_of`, kept as reference.
fn dict_of_reference<T: Clone>(pairs: impl IntoIterator<Item = (String, T)>) -> Vec<(String, T)> {
    let mut found: Vec<(String, T)> = Vec::new();
    for (name, value) in pairs {
        match found.iter_mut().find(|(known, _)| *known == name) {
            Some((_, held)) => *held = value,
            None => found.push((name, value)),
        }
    }
    found
}

/// The old unindexed `channels_at`, kept as reference.
fn channels_at_reference(
    shapes: &[Shape<'_>],
    mosfets: &[(String, Mosfet)],
) -> Vec<(String, usize)> {
    let polys: Vec<Shape<'_>> = shapes
        .iter()
        .filter(|s| s.layer == "poly" && !s.net.is_empty())
        .copied()
        .collect();
    let regions: Vec<Shape<'_>> = shapes
        .iter()
        .filter(|s| s.layer == "diff" && !s.net.is_empty())
        .copied()
        .collect();
    let implants: Vec<Shape<'_>> = shapes
        .iter()
        .filter(|s| is_implant(s.layer))
        .copied()
        .collect();
    let mut found: Vec<(String, usize)> = shapes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.layer == "diff" && s.net.is_empty())
        .filter_map(|(at, s)| {
            finger(&s.rect, &polys, &regions, &implants, mosfets, &[])
                .ok()
                .map(|(device, _, _)| (device, at))
        })
        .collect();
    found.sort_by(|a, b| {
        let (r, s) = (&shapes[a.1].rect, &shapes[b.1].rect);
        (r.y0, r.x0, &a.0).cmp(&(s.y0, s.x0, &b.0))
    });
    found
}

/// The old unindexed per-cell `recognised` (scanning every poly, diffusion
/// region, implant, MOSFET and finger count per cell), kept as reference.
fn recognised_reference(
    flat: &[Flat<'_>],
    walk: &[Placed<'_>],
    modules: &[(&str, Vec<(String, Mosfet)>)],
) -> Result<Vec<Found>, Vec<String>> {
    let mut by_name: std::collections::HashMap<&str, &Vec<(String, Mosfet)>> =
        std::collections::HashMap::new();
    for (name, mosfets) in modules {
        by_name.insert(name, mosfets);
    }
    let diffusion: Vec<&Flat<'_>> = flat.iter().filter(|s| s.layer == "diff").collect();
    let bands = Bands::of(&diffusion);
    let mut joined = JoinedSpans::default();
    let wells: Vec<Rect> = (flat.iter())
        .filter(|s| s.layer == "nwell")
        .map(|s| s.rect)
        .collect();
    let outline = edges(&wells);
    let region = geometry::Region::new(wells);
    let mut by_path: std::collections::HashMap<&str, Vec<usize>> = std::collections::HashMap::new();
    for (k, s) in flat.iter().enumerate() {
        by_path.entry(s.path).or_default().push(k);
    }
    let mut found: Vec<Found> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for placed in walk {
        if placed.external {
            continue;
        }
        let where_ = if placed.path.is_empty() {
            placed.name.to_owned()
        } else {
            format!("{} ({})", placed.path, placed.name)
        };
        let Some(module) = by_name.get(placed.name) else {
            problems.push(format!(
                "{where_}: the circuit has no module {}",
                placed.name
            ));
            continue;
        };
        let mosfets = dict_of_reference(module.iter().cloned());
        let dummies = dict_of_reference(placed.dummies.iter().cloned());
        let candidates = dict_of_reference(mosfets.iter().chain(dummies.iter()).cloned());
        let dummy_names: Vec<&str> = dummies.iter().map(|(name, _)| name.as_str()).collect();
        let own: Vec<(usize, &Flat<'_>)> = by_path
            .get(placed.path)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|&k| (k, &flat[k]))
            .collect();
        let polys: Vec<Shape<'_>> = (own.iter())
            .filter(|(_, s)| s.layer == "poly" && !s.net.is_empty())
            .map(|(_, s)| view(s))
            .collect();
        let regions_at: Vec<usize> = (own.iter())
            .filter(|(_, s)| s.layer == "diff" && !s.net.is_empty())
            .map(|(k, _)| *k)
            .collect();
        let regions: Vec<Shape<'_>> = regions_at.iter().map(|&k| view(&flat[k])).collect();
        let implants: Vec<Shape<'_>> = (own.iter())
            .filter(|(_, s)| is_implant(s.layer))
            .map(|(_, s)| view(s))
            .collect();
        let mut fingers: Vec<Found> = Vec::new();
        for (_, drawn) in own
            .iter()
            .filter(|(_, s)| s.layer == "diff" && s.net.is_empty())
        {
            let channel = drawn.rect;
            let recognised = finger(
                &channel,
                &polys,
                &regions,
                &implants,
                &candidates,
                &dummy_names,
            );
            let (device, direction, source) = match recognised {
                Ok(found) => found,
                Err(wrong) => {
                    problems.push(format!("{where_}: channel at {channel}{wrong}"));
                    continue;
                }
            };
            let (source_at, drain_at) = diffusions(&channel, direction, source, &regions)
                .expect("a finger has diffusion on both its ends");
            let (well, region_at) = region.lying(&channel);
            let mut nearby: Vec<(i128, Edge)> = (outline.iter())
                .filter_map(|e| e.near(&channel).map(|d| (d, *e)))
                .collect();
            nearby.sort();
            let dummy = dummy_names.contains(&device.as_str());
            fingers.push(Found {
                path: placed.path.to_owned(),
                module: placed.name.to_owned(),
                device,
                channel,
                direction,
                source,
                diffusion: bands.run(&mut joined, &channel, direction, placed.path, drawn.scope),
                source_diffusion: regions_at[source_at],
                drain_diffusion: regions_at[drain_at],
                well,
                region: region_at,
                wells: nearby.into_iter().map(|(_, e)| e).collect(),
                dummy,
            });
        }
        let count = |name: &str| fingers.iter().filter(|f| f.device == name).count();
        let mut sorted = mosfets.clone();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, m) in &sorted {
            let expected = i64::from(m.fingers) * i64::from(m.multiplier);
            let drawn = count(name);
            if i64::try_from(drawn).ok() != Some(expected) {
                let what = if expected == 1 { "finger" } else { "fingers" };
                problems.push(format!(
                    "{where_}: {name} has {expected} {what} in the schematic but {drawn} in the cell"
                ));
            }
        }
        let mut sorted = dummies.clone();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, m) in &sorted {
            let expected = i64::from(m.fingers) * i64::from(m.multiplier);
            let drawn = count(name);
            if i64::try_from(drawn).ok() != Some(expected) {
                let what = if expected == 1 { "finger" } else { "fingers" };
                problems.push(format!(
                    "{where_}: dummy {name} has {expected} {what} as the cell reports it but {drawn} drawn"
                ));
            }
        }
        found.extend(fingers);
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    found.sort_by(|a, b| {
        (a.path.as_str(), a.channel.y0, a.channel.x0).cmp(&(
            b.path.as_str(),
            b.channel.y0,
            b.channel.x0,
        ))
    });
    Ok(found)
}

impl Numbers {
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below((i + 1) as i64) as usize;
            items.swap(i, j);
        }
    }

    fn choose<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as i64) as usize]
    }
}

/// Owned shape data for building arbitrary seeded cells in the differential
/// tests.
struct OwnedFlat {
    path: String,
    layer: &'static str,
    rect: Rect,
    net: String,
    scope: String,
}

fn borrow_flat(owned: &[OwnedFlat]) -> Vec<Flat<'_>> {
    owned
        .iter()
        .map(|s| Flat {
            path: &s.path,
            layer: s.layer,
            rect: s.rect,
            net: &s.net,
            scope: &s.scope,
        })
        .collect()
}

fn borrow_shapes(owned: &[OwnedFlat]) -> Vec<Shape<'_>> {
    owned
        .iter()
        .map(|s| Shape {
            layer: s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect()
}

fn add_flat(
    shapes: &mut Vec<OwnedFlat>,
    path: &str,
    layer: &'static str,
    rect: Rect,
    net: &str,
    scope: &str,
) {
    shapes.push(OwnedFlat {
        path: path.to_owned(),
        layer,
        rect,
        net: net.to_owned(),
        scope: scope.to_owned(),
    });
}

#[allow(clippy::too_many_arguments)]
fn mosfet_full(
    g: &str,
    s: &str,
    d: &str,
    width: i64,
    length: i64,
    fingers: i32,
    multiplier: i32,
    polarity: Polarity,
) -> Mosfet {
    Mosfet {
        g: g.to_owned(),
        s: s.to_owned(),
        d: d.to_owned(),
        finger_width_nm: width,
        length_nm: length,
        fingers,
        multiplier,
        polarity: polarity.into(),
        ..Default::default()
    }
}

fn assert_matches_reference(
    label: &str,
    shapes: &[OwnedFlat],
    walk: &[Placed<'_>],
    modules: &[(&str, Vec<(String, Mosfet)>)],
) {
    let flat = borrow_flat(shapes);
    let actual = recognised(&flat, walk, modules);
    let expected = recognised_reference(&flat, walk, modules);
    assert_eq!(actual, expected, "{label}: recognised mismatch");
    if walk.len() == 1
        && !walk[0].external
        && walk[0].dummies.is_empty()
        && let Some((_, mosfets)) = modules.iter().find(|(n, _)| *n == walk[0].name)
    {
        let own: Vec<OwnedFlat> = shapes
            .iter()
            .filter(|s| s.path == walk[0].path)
            .map(|s| OwnedFlat {
                path: s.path.clone(),
                layer: s.layer,
                rect: s.rect,
                net: s.net.clone(),
                scope: s.scope.clone(),
            })
            .collect();
        let borrowed = borrow_shapes(&own);
        assert_eq!(
            channels_at(&borrowed, mosfets),
            channels_at_reference(&borrowed, mosfets),
            "{label}: channels_at mismatch"
        );
    }
}

/// Differential test over 3,000 seeded cells covering five regimes:
/// empty and one-finger cells; wrong gates and missing ends; dummies and
/// multipliers (with size and implant disambiguation); fingers sharing
/// regions, stacked same-net regions in shuffled cell order and point
/// touches; and many devices in one cell. Holds both `recognised` and
/// `channels_at` to the unindexed reference on every cell, ok or err.
#[test]
fn indexed_recognition_matches_reference_on_thousands_of_seeded_cells() {
    let mut rng = Numbers(0xd1b5_4a32_d192_ed03);
    let nets = ["n0", "n1", "n2", "n3", "n4", "vss", "vdd"];
    let mut ok_count = 0usize;
    let mut err_count = 0usize;
    let check = |label: String,
                 shapes: &[OwnedFlat],
                 walk: &[Placed<'_>],
                 modules: &[(&str, Vec<(String, Mosfet)>)],
                 ok_c: &mut usize,
                 err_c: &mut usize| {
        let flat = borrow_flat(shapes);
        let actual = recognised(&flat, walk, modules);
        let expected = recognised_reference(&flat, walk, modules);
        assert_eq!(actual, expected, "{label}: recognised mismatch");
        if actual.is_ok() {
            *ok_c += 1;
        } else {
            *err_c += 1;
        }
        if walk.len() == 1
            && !walk[0].external
            && walk[0].dummies.is_empty()
            && let Some((_, mosfets)) = modules.iter().find(|(n, _)| *n == walk[0].name)
        {
            let borrowed = borrow_shapes(shapes);
            assert_eq!(
                channels_at(&borrowed, mosfets),
                channels_at_reference(&borrowed, mosfets),
                "{label}: channels_at mismatch"
            );
        }
    };

    // 1. Empty cells and one-finger cells (300 cases).
    for case in 0..300 {
        let mut shapes = Vec::new();
        let mut mosfets = Vec::new();
        let mut dummies = Vec::new();
        let mode = case % 6;
        let external = mode == 5;
        let missing_module = mode == 4;
        if mode == 1 {
            // Empty shapes, 1..3 devices expected.
            for k in 0..1 + rng.below(3) {
                mosfets.push((
                    format!("M{k}"),
                    mosfet_full(
                        "g",
                        "s",
                        "d",
                        1000,
                        150,
                        1 + rng.below(3) as i32,
                        1,
                        Polarity::NMOS,
                    ),
                ));
            }
        } else if mode == 2 || mode == 3 {
            // One-finger cell along X or Y, optional swap / same-net / dummy.
            let along_x = rng.below(2) == 0;
            let g = *rng.choose(&nets);
            let s = *rng.choose(&nets);
            let d = if rng.below(3) == 0 {
                s
            } else {
                *rng.choose(&nets)
            };
            let (a, b) = if rng.below(2) == 0 { (s, d) } else { (d, s) };
            let x = rng.below(20) * 500 - 5000;
            let y = rng.below(20) * 500 - 5000;
            if along_x {
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(x, y, x + 1000, y + 150),
                    "",
                    "",
                );
                add_flat(
                    &mut shapes,
                    "",
                    "poly",
                    rect(x - 200, y, x + 1200, y + 150),
                    g,
                    "",
                );
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(x, y - 300, x + 1000, y),
                    a,
                    "",
                );
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(x, y + 150, x + 1000, y + 450),
                    b,
                    "",
                );
            } else {
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(x, y, x + 150, y + 1000),
                    "",
                    "",
                );
                add_flat(
                    &mut shapes,
                    "",
                    "poly",
                    rect(x, y - 200, x + 150, y + 1200),
                    g,
                    "",
                );
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(x - 300, y, x, y + 1000),
                    a,
                    "",
                );
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(x + 150, y, x + 450, y + 1000),
                    b,
                    "",
                );
            }
            let m = mosfet_full(g, s, d, 1000, 150, 1, 1, Polarity::NMOS);
            if mode == 3 {
                dummies.push(("D0".to_owned(), m));
            } else {
                mosfets.push(("M0".to_owned(), m));
            }
        }
        let walk = [Placed {
            path: "",
            name: if missing_module { "missing" } else { "cell" },
            external,
            dummies,
        }];
        let modules = vec![("cell", mosfets)];
        check(
            format!("empty_or_one/{case}"),
            &shapes,
            &walk,
            &modules,
            &mut ok_count,
            &mut err_count,
        );
    }

    // 2. Wrong gates and missing ends (700 cases, 1..36 channels so both Small and Tree run).
    for case in 0..700 {
        let mut shapes = Vec::new();
        let mut mosfets = Vec::new();
        let mut dummies = Vec::new();
        let n = 1 + rng.below(36) as usize;
        for k in 0..n {
            let x = (k as i64 % 8) * 1600 - 4000;
            let y = (k as i64 / 8) * 2200 - 4000;
            let along_x = rng.below(2) == 0;
            let ch = if along_x {
                rect(x, y, x + 1000, y + 150)
            } else {
                rect(x, y, x + 150, y + 1000)
            };
            add_flat(&mut shapes, "", "diff", ch, "", "");
            let g = format!("g{k}");
            let s = format!("s{k}");
            let d = format!("d{k}");
            // Inject gate faults: missing poly, touching-only poly, short poly,
            // two gate nets, crossing both axes.
            match rng.below(9) {
                0 => {} // no gate
                1 => {
                    // Poly touches edge only (no overlap).
                    add_flat(
                        &mut shapes,
                        "",
                        "poly",
                        rect(ch.x1, ch.y0 - 200, ch.x1 + 150, ch.y1 + 200),
                        &g,
                        "",
                    );
                }
                2 => {
                    // Poly doesn't cross past both sides.
                    add_flat(
                        &mut shapes,
                        "",
                        "poly",
                        rect(ch.x0, ch.y0 + 10, ch.x1, ch.y1 + 200),
                        &g,
                        "",
                    );
                }
                3 => {
                    // Two distinct gate nets over channel.
                    add_flat(
                        &mut shapes,
                        "",
                        "poly",
                        rect(ch.x0, ch.y0 - 200, ch.x1, ch.y1 + 200),
                        &g,
                        "",
                    );
                    add_flat(
                        &mut shapes,
                        "",
                        "poly",
                        rect(ch.x0, ch.y0 - 100, ch.x1, ch.y1 + 100),
                        "other_g",
                        "",
                    );
                }
                4 => {
                    // Poly crosses all 4 sides.
                    add_flat(
                        &mut shapes,
                        "",
                        "poly",
                        rect(ch.x0 - 100, ch.y0 - 100, ch.x1 + 100, ch.y1 + 100),
                        &g,
                        "",
                    );
                }
                _ => {
                    let poly = if along_x {
                        rect(ch.x0 - 200, ch.y0, ch.x1 + 200, ch.y1)
                    } else {
                        rect(ch.x0, ch.y0 - 200, ch.x1, ch.y1 + 200)
                    };
                    add_flat(&mut shapes, "", "poly", poly, &g, "");
                }
            }
            // Inject end diffusion faults: missing first, missing second,
            // extra conflicting net, extra same-net region, or 4-sided diffusion.
            let add_side = |shapes: &mut Vec<OwnedFlat>, side: Side, net: &str, pad: i64| {
                let r = match side {
                    Side::Left => rect(ch.x0 - 300 - pad, ch.y0, ch.x0, ch.y1),
                    Side::Right => rect(ch.x1, ch.y0, ch.x1 + 300 + pad, ch.y1),
                    Side::Bottom => rect(ch.x0, ch.y0 - 300 - pad, ch.x1, ch.y0),
                    Side::Top => rect(ch.x0, ch.y1, ch.x1, ch.y1 + 300 + pad),
                };
                add_flat(shapes, "", "diff", r, net, "");
            };
            let (first, second) = if along_x {
                (Side::Bottom, Side::Top)
            } else {
                (Side::Left, Side::Right)
            };
            match rng.below(8) {
                0 => add_side(&mut shapes, second, &d, 0), // missing first
                1 => add_side(&mut shapes, first, &s, 0),  // missing second
                2 => {
                    // Two nets on first side.
                    add_side(&mut shapes, first, &s, 0);
                    add_side(&mut shapes, first, "clash", 50);
                    add_side(&mut shapes, second, &d, 0);
                }
                3 => {
                    // Two same-net regions on each side (order sensitive!).
                    add_side(&mut shapes, first, &s, 80);
                    add_side(&mut shapes, first, &s, 0);
                    add_side(&mut shapes, second, &d, 80);
                    add_side(&mut shapes, second, &d, 0);
                }
                4 => {
                    // Diffusion on all 4 sides (ambiguous when poly crosses both).
                    add_side(&mut shapes, Side::Left, &s, 0);
                    add_side(&mut shapes, Side::Right, &d, 0);
                    add_side(&mut shapes, Side::Bottom, &s, 0);
                    add_side(&mut shapes, Side::Top, &d, 0);
                }
                _ => {
                    add_side(&mut shapes, first, &s, 0);
                    add_side(&mut shapes, second, &d, 0);
                }
            }
            if rng.below(5) != 0 {
                let m = mosfet_full(&g, &s, &d, 1000, 150, 1, 1, Polarity::NMOS);
                mosfets.push((format!("M{k}"), m));
                if rng.below(12) == 0 {
                    // Parallel device on same nets.
                    mosfets.push((
                        format!("P{k}"),
                        mosfet_full(&g, &s, &d, 1000, 150, 1, 1, Polarity::NMOS),
                    ));
                }
            } else if rng.below(2) == 0 {
                dummies.push((
                    format!("D{k}"),
                    mosfet_full("unused", "vss", "vss", 1000, 150, 0, 1, Polarity::NMOS),
                ));
            }
        }
        rng.shuffle(&mut shapes);
        rng.shuffle(&mut mosfets);
        let walk = [Placed {
            path: "",
            name: "cell",
            external: false,
            dummies,
        }];
        let modules = vec![("cell", mosfets)];
        check(
            format!("wrong_gates_ends/{case}"),
            &shapes,
            &walk,
            &modules,
            &mut ok_count,
            &mut err_count,
        );
    }

    // 3. Dummies, multipliers, size disambiguation and polarity implants (700 cases).
    for case in 0..700 {
        let mut shapes = Vec::new();
        let mut mosfets = Vec::new();
        let mut dummies = Vec::new();
        let n = 1 + rng.below(36) as usize;
        let widths = [500i64, 1000, 1500, 2000];
        let lengths = [150i64, 300];
        // Shared dummy candidates of different sizes and polarities on vss.
        let mut dummy_counts: std::collections::BTreeMap<(i64, i64, bool), i32> =
            std::collections::BTreeMap::new();
        for k in 0..n {
            let x = (k as i64 % 9) * 2400;
            let y = (k as i64 / 9) * 3000;
            let along_x = rng.below(3) == 0;
            let w = *rng.choose(&widths);
            let l = *rng.choose(&lengths);
            let is_pmos = rng.below(2) == 0;
            let ch = if along_x {
                rect(x, y, x + w, y + l)
            } else {
                rect(x, y, x + l, y + w)
            };
            add_flat(&mut shapes, "", "diff", ch, "", "");
            let is_dummy = rng.below(2) == 0;
            let (g, s, d) = if is_dummy {
                ("vss".to_owned(), "vss".to_owned(), "vss".to_owned())
            } else {
                let dev_id = k / (1 + rng.below(3) as usize);
                (
                    format!("g{dev_id}"),
                    format!("s{dev_id}"),
                    if rng.below(4) == 0 {
                        format!("s{dev_id}")
                    } else {
                        format!("d{dev_id}")
                    },
                )
            };
            if along_x {
                add_flat(
                    &mut shapes,
                    "",
                    "poly",
                    rect(ch.x0 - 200, ch.y0, ch.x1 + 200, ch.y1),
                    &g,
                    "",
                );
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(ch.x0, ch.y0 - 300, ch.x1, ch.y0),
                    &s,
                    "",
                );
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(ch.x0, ch.y1, ch.x1, ch.y1 + 300),
                    &d,
                    "",
                );
            } else {
                add_flat(
                    &mut shapes,
                    "",
                    "poly",
                    rect(ch.x0, ch.y0 - 200, ch.x1, ch.y1 + 200),
                    &g,
                    "",
                );
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(ch.x0 - 300, ch.y0, ch.x0, ch.y1),
                    &s,
                    "",
                );
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(ch.x1, ch.y0, ch.x1 + 300, ch.y1),
                    &d,
                    "",
                );
            }
            // Implant over channel: whole, split in two halves, sliver, both, or none.
            let layer = if is_pmos { "pplus" } else { "nplus" };
            let other = if is_pmos { "nplus" } else { "pplus" };
            match rng.below(6) {
                0 => {
                    // Split into two touching halves covering channel.
                    let mx = (ch.x0 + ch.x1) / 2;
                    add_flat(
                        &mut shapes,
                        "",
                        layer,
                        rect(ch.x0 - 50, ch.y0 - 50, mx, ch.y1 + 50),
                        "",
                        "",
                    );
                    add_flat(
                        &mut shapes,
                        "",
                        layer,
                        rect(mx, ch.y0 - 50, ch.x1 + 50, ch.y1 + 50),
                        "",
                        "",
                    );
                }
                1 => {
                    // Covered by one, other touches edge alone (no overlap).
                    add_flat(
                        &mut shapes,
                        "",
                        layer,
                        rect(ch.x0 - 50, ch.y0 - 50, ch.x1 + 50, ch.y1 + 50),
                        "",
                        "",
                    );
                    add_flat(
                        &mut shapes,
                        "",
                        other,
                        rect(ch.x1, ch.y0, ch.x1 + 200, ch.y1),
                        "",
                        "",
                    );
                }
                2 => {
                    // Sliver only (incomplete cover).
                    add_flat(
                        &mut shapes,
                        "",
                        layer,
                        rect(ch.x0, ch.y0, ch.x0 + 10, ch.y1),
                        "",
                        "",
                    );
                }
                3 => {
                    // Both implants overlap.
                    add_flat(
                        &mut shapes,
                        "",
                        layer,
                        rect(ch.x0 - 50, ch.y0 - 50, ch.x1 + 50, ch.y1 + 50),
                        "",
                        "",
                    );
                    add_flat(
                        &mut shapes,
                        "",
                        other,
                        rect(ch.x0, ch.y0, ch.x0 + 20, ch.y1),
                        "",
                        "",
                    );
                }
                _ => {
                    add_flat(
                        &mut shapes,
                        "",
                        layer,
                        rect(ch.x0 - 50, ch.y0 - 50, ch.x1 + 50, ch.y1 + 50),
                        "",
                        "",
                    );
                }
            }
            if is_dummy {
                *dummy_counts.entry((w, l, is_pmos)).or_insert(0) += 1;
            } else {
                let pol = if is_pmos {
                    Polarity::PMOS
                } else {
                    Polarity::NMOS
                };
                let mult = 1 + rng.below(3) as i32;
                let f = 1 + rng.below(3) as i32;
                mosfets.push((format!("M{k}"), mosfet_full(&g, &s, &d, w, l, f, mult, pol)));
            }
        }
        for (idx, ((w, l, is_pmos), count)) in dummy_counts.into_iter().enumerate() {
            let pol = if is_pmos {
                Polarity::PMOS
            } else {
                Polarity::NMOS
            };
            // Sometimes perturb count or size to test of_no_size and count errors.
            let (f, m) = if rng.below(5) == 0 {
                (count + 1, 1)
            } else if count % 2 == 0 {
                (count / 2, 2)
            } else {
                (count, 1)
            };
            let dw = if rng.below(10) == 0 { w + 100 } else { w };
            dummies.push((
                format!("D{idx}"),
                mosfet_full("vss", "vss", "vss", dw, l, f, m, pol),
            ));
        }
        // Occasionally add duplicate names in mosfets or dummies, or a shared name.
        if !mosfets.is_empty() && rng.below(4) == 0 {
            let dup = mosfets[0].clone();
            mosfets.push(dup);
        }
        if !mosfets.is_empty() && rng.below(5) == 0 {
            let mut shared = mosfets[0].clone();
            shared.1.fingers = 1;
            dummies.push(shared);
        }
        rng.shuffle(&mut shapes);
        let walk = [Placed {
            path: "",
            name: "cell",
            external: false,
            dummies,
        }];
        let modules = vec![("cell", mosfets)];
        check(
            format!("dummies_multipliers/{case}"),
            &shapes,
            &walk,
            &modules,
            &mut ok_count,
            &mut err_count,
        );
    }

    // 4. Fingers sharing regions, stacked same-net regions (shuffled order)
    //    and regions touching at a point or 1 nm short (700 cases).
    for case in 0..700 {
        let mut shapes = Vec::new();
        let mut mosfets = Vec::new();
        let rows = 1 + rng.below(4);
        let per_row = 2 + rng.below(14);
        let mut dev_idx = 0usize;
        for row in 0..rows {
            let y = row * 2500;
            let mut x = 0i64;
            let mut left_net = format!("r{row}_0");
            add_flat(
                &mut shapes,
                "",
                "diff",
                rect(x - 400, y, x, y + 1000),
                &left_net,
                "",
            );
            for col in 0..per_row {
                let right_net = format!("r{row}_{}", col + 1);
                let g = format!("g_{dev_idx}");
                let ch = rect(x, y, x + 150, y + 1000);
                add_flat(&mut shapes, "", "diff", ch, "", "");
                add_flat(
                    &mut shapes,
                    "",
                    "poly",
                    rect(x, y - 200, x + 150, y + 1200),
                    &g,
                    "",
                );
                let shared = rect(x + 150, y, x + 550, y + 1000);
                add_flat(&mut shapes, "", "diff", shared, &right_net, "");
                // Add an overlapping same-net region with a different centroid
                // so spatial order differs from cell order: catches any index
                // returning candidates out of cell order!
                if rng.below(2) == 0 {
                    let alt = rect(x + 150, y + 100, x + 550 + rng.below(300), y + 900);
                    add_flat(&mut shapes, "", "diff", alt, &right_net, "");
                }
                // Add a region touching the channel at a single corner point
                // alone (must be ignored by `is_beside`).
                if rng.below(2) == 0 {
                    add_flat(
                        &mut shapes,
                        "",
                        "diff",
                        rect(x - 200, y + 1000, x, y + 1200),
                        "corner_clash",
                        "",
                    );
                    add_flat(
                        &mut shapes,
                        "",
                        "diff",
                        rect(x + 150, y - 200, x + 350, y),
                        "corner_clash2",
                        "",
                    );
                }
                // Add a region 1 nm short of touching the channel (catches
                // off-by-one in query bounds).
                if rng.below(3) == 0 {
                    add_flat(
                        &mut shapes,
                        "",
                        "diff",
                        rect(x - 300, y, x - 1, y + 1000),
                        "short_clash",
                        "",
                    );
                }
                // Add a region reaching into the channel edge from outside.
                if rng.below(6) == 0 {
                    add_flat(
                        &mut shapes,
                        "",
                        "diff",
                        rect(x - 100, y + 200, x + 30, y + 800),
                        &left_net,
                        "",
                    );
                }
                let (s, d) = if rng.below(2) == 0 {
                    (left_net.clone(), right_net.clone())
                } else {
                    (right_net.clone(), left_net.clone())
                };
                mosfets.push((
                    format!("M{dev_idx}"),
                    mosfet_full(&g, &s, &d, 1000, 150, 1, 1, Polarity::NMOS),
                ));
                dev_idx += 1;
                left_net = right_net;
                x += 550;
            }
        }
        // Shuffle shapes so same-net overlapping diffusions appear in arbitrary
        // cell order unrelated to spatial coordinates.
        rng.shuffle(&mut shapes);
        rng.shuffle(&mut mosfets);
        let walk = [Placed {
            path: "",
            name: "cell",
            external: false,
            dummies: Vec::new(),
        }];
        let modules = vec![("cell", mosfets)];
        check(
            format!("shared_and_point/{case}"),
            &shapes,
            &walk,
            &modules,
            &mut ok_count,
            &mut err_count,
        );
    }

    // 5. Many devices in one cell (600 cases of 20..60 devices, mixed valid,
    //    multi-finger, multi-cell and failing cells, shuffled).
    for case in 0..600 {
        let mut shapes = Vec::new();
        let mut mosfets = Vec::new();
        let n_devs = 20 + rng.below(41) as usize;
        let mut x_cursor = 0i64;
        for d_idx in 0..n_devs {
            let f_count = 1 + rng.below(3) as i32;
            let mult = 1 + rng.below(2) as i32;
            let total = (f_count * mult) as usize;
            let g = format!("g{d_idx}");
            let s = format!("s{d_idx}");
            let d = format!("d{d_idx}");
            let row = (d_idx / 10) as i64;
            let y = row * 3000;
            if d_idx % 10 == 0 {
                x_cursor = 0;
            }
            for f in 0..total {
                // Occasionally drop one finger to trigger count errors.
                if case % 5 == 0 && d_idx == n_devs - 1 && f == 0 {
                    continue;
                }
                let x = x_cursor;
                x_cursor += 900;
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(x, y, x + 150, y + 1000),
                    "",
                    "",
                );
                add_flat(
                    &mut shapes,
                    "",
                    "poly",
                    rect(x, y - 200, x + 150, y + 1200),
                    &g,
                    "",
                );
                let (left_n, right_n) = if f % 2 == 0 { (&s, &d) } else { (&d, &s) };
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(x - 300, y, x, y + 1000),
                    left_n,
                    "",
                );
                add_flat(
                    &mut shapes,
                    "",
                    "diff",
                    rect(x + 150, y, x + 450, y + 1000),
                    right_n,
                    "",
                );
            }
            mosfets.push((
                format!("M{d_idx}"),
                mosfet_full(&g, &s, &d, 1000, 150, f_count, mult, Polarity::NMOS),
            ));
        }
        // Add an n-well on some cases.
        if case % 3 == 0 {
            add_flat(
                &mut shapes,
                "",
                "nwell",
                rect(-2000, -2000, 20_000, 20_000),
                "",
                "",
            );
        }
        rng.shuffle(&mut shapes);
        rng.shuffle(&mut mosfets);
        let walk = [Placed {
            path: "",
            name: "many",
            external: false,
            dummies: Vec::new(),
        }];
        let modules = vec![("many", mosfets)];
        check(
            format!("many_devices/{case}"),
            &shapes,
            &walk,
            &modules,
            &mut ok_count,
            &mut err_count,
        );
    }

    assert!(ok_count > 500, "too few valid seeded cells: {ok_count}");
    assert!(err_count > 500, "too few error seeded cells: {err_count}");
}

/// Inverted channels, polys, diffusion regions and implants, as only a
/// caller that doesn't check its rectangles gives, must match the unindexed
/// reference even when the cell passes the tree threshold.
#[test]
fn inverted_shapes_in_indexed_cell_match_reference() {
    let mut rng = Numbers(0x8a5c_d789_635d_2dff);
    for case in 0..100 {
        let mut shapes = Vec::new();
        let mut mosfets = Vec::new();
        let n = 24;
        for k in 0..n {
            let x = (k as i64) * 1000;
            let mut ch = rect(x, 0, x + 150, 1000);
            let mut poly = rect(x, -200, x + 150, 1200);
            let mut left = rect(x - 300, 0, x, 1000);
            let mut right = rect(x + 150, 0, x + 450, 1000);
            match rng.below(10) {
                0 => ch = rect(ch.x1, ch.y0, ch.x0, ch.y1),
                1 => poly = rect(poly.x1, poly.y0, poly.x0, poly.y1),
                2 => left = rect(left.x0, left.y1, left.x1, left.y0),
                3 => right = rect(right.x1, right.y0, right.x0, right.y1),
                _ => {}
            }
            let g = format!("g{k}");
            let s = format!("s{k}");
            let d = format!("d{k}");
            add_flat(&mut shapes, "", "diff", ch, "", "");
            add_flat(&mut shapes, "", "poly", poly, &g, "");
            add_flat(&mut shapes, "", "diff", left, &s, "");
            add_flat(&mut shapes, "", "diff", right, &d, "");
            mosfets.push((
                format!("M{k}"),
                mosfet_full(&g, &s, &d, 1000, 150, 1, 1, Polarity::NMOS),
            ));
        }
        // Add an inverted poly whose reversed x-interval lies strictly inside
        // channel 0 (rect(0, 0, 150, 1000)): `p.x0 (100) < c.x1 (150)` and
        // `c.x0 (0) < p.x1 (50)` so `p.overlaps(&c)` is true on a normal
        // channel, catching any index that drops inverted shapes.
        add_flat(
            &mut shapes,
            "",
            "poly",
            rect(100, -200, 50, 1200),
            "inv_g",
            "",
        );
        let walk = [Placed {
            path: "",
            name: "inv",
            external: false,
            dummies: Vec::new(),
        }];
        let modules = vec![("inv", mosfets)];
        assert_matches_reference(&format!("inverted/{case}"), &shapes, &walk, &modules);
    }

    // Inverted implant in an indexed ImplantIndex (> SMALL_SHAPES on both
    // nplus and pplus): a full nplus covers channel 0, while an inverted
    // pplus with both x ends strictly inside channel 0 (`100 < 150 && 0 < 50`)
    // overlaps it and stops polarity disambiguation from resolving `M0_n` vs
    // `M0_p`. Dropping inverted implants would resolve `M0_n` instead of
    // refusing the channel as ambiguous.
    let mut imp_shapes = Vec::new();
    let mut imp_mosfets = Vec::new();
    for k in 0..24 {
        let x = (k as i64) * 1000;
        let g = format!("g{k}");
        let s = format!("s{k}");
        let d = format!("d{k}");
        add_flat(
            &mut imp_shapes,
            "",
            "diff",
            rect(x, 0, x + 150, 1000),
            "",
            "",
        );
        add_flat(
            &mut imp_shapes,
            "",
            "poly",
            rect(x, -200, x + 150, 1200),
            &g,
            "",
        );
        add_flat(
            &mut imp_shapes,
            "",
            "diff",
            rect(x - 300, 0, x, 1000),
            &s,
            "",
        );
        add_flat(
            &mut imp_shapes,
            "",
            "diff",
            rect(x + 150, 0, x + 450, 1000),
            &d,
            "",
        );
        // Full nplus over each channel, plus faraway pplus rectangles so both
        // implant indices pass SMALL_SHAPES and build trees.
        add_flat(
            &mut imp_shapes,
            "",
            "nplus",
            rect(x - 400, -300, x + 550, 1300),
            "",
            "",
        );
        add_flat(
            &mut imp_shapes,
            "",
            "pplus",
            rect(x - 400, 5000, x + 550, 6000),
            "",
            "",
        );
        imp_mosfets.push((
            format!("M{k}_n"),
            mosfet_full(&g, &s, &d, 1000, 150, 1, 1, Polarity::NMOS),
        ));
        imp_mosfets.push((
            format!("M{k}_p"),
            mosfet_full(&g, &s, &d, 1000, 150, 1, 1, Polarity::PMOS),
        ));
    }
    add_flat(
        &mut imp_shapes,
        "",
        "pplus",
        rect(100, -200, 50, 1200),
        "",
        "",
    );
    let imp_walk = [Placed {
        path: "",
        name: "inv_imp",
        external: false,
        dummies: Vec::new(),
    }];
    let imp_modules = vec![("inv_imp", imp_mosfets)];
    let flat = borrow_flat(&imp_shapes);
    let err = recognised(&flat, &imp_walk, &imp_modules)
        .expect_err("inverted pplus must prevent polarity disambiguation on channel 0");
    assert!(
        err.iter()
            .any(|p| p.contains("M0_n or M0_p") && p.contains("on the same nets")),
        "expected M0_n or M0_p ambiguity, got {err:?}"
    );
    assert_matches_reference("inverted/implant", &imp_shapes, &imp_walk, &imp_modules);
}

/// Shapes placed near both ends of 64 bits (including spans across 64 bits)
/// build and query the BVH without overflow and match the unindexed
/// reference.
#[test]
fn indexed_cell_across_64_bit_extremes_matches_reference() {
    let mut shapes = Vec::new();
    let mut mosfets = Vec::new();
    let base_xs = [
        i64::MIN + 10_000,
        i64::MIN / 2,
        -100_000,
        0,
        100_000,
        i64::MAX / 2,
        i64::MAX - 10_000,
    ];
    let mut k = 0usize;
    for &bx in &base_xs {
        for j in 0..4i64 {
            let x = bx + j * 1500;
            let g = format!("g{k}");
            let s = format!("s{k}");
            let d = format!("d{k}");
            add_flat(&mut shapes, "", "diff", rect(x, 0, x + 150, 1000), "", "");
            add_flat(
                &mut shapes,
                "",
                "poly",
                rect(x, -200, x + 150, 1200),
                &g,
                "",
            );
            add_flat(&mut shapes, "", "diff", rect(x - 300, 0, x, 1000), &s, "");
            add_flat(
                &mut shapes,
                "",
                "diff",
                rect(x + 150, 0, x + 450, 1000),
                &d,
                "",
            );
            mosfets.push((
                format!("M{k}"),
                mosfet_full(&g, &s, &d, 1000, 150, 1, 1, Polarity::NMOS),
            ));
            k += 1;
        }
    }
    let walk = [Placed {
        path: "",
        name: "extremes",
        external: false,
        dummies: Vec::new(),
    }];
    let modules = vec![("extremes", mosfets)];
    assert_matches_reference("extremes", &shapes, &walk, &modules);
}

/// Duplicate MOSFET names passed directly to `channels_at` keep the old
/// scan's exact semantics (first entry in stable sorted order wins lookup,
/// and duplicate matches are refused as parallel).
#[test]
fn channels_at_with_duplicate_mosfet_names_matches_reference() {
    let mut owned = Vec::new();
    let mut mosfets = Vec::new();
    for k in 0..24 {
        let x = (k as i64) * 1000;
        let g = format!("g{k}");
        let s = format!("s{k}");
        let d = format!("d{k}");
        add_flat(&mut owned, "", "diff", rect(x, 0, x + 150, 1000), "", "");
        add_flat(&mut owned, "", "poly", rect(x, -200, x + 150, 1200), &g, "");
        add_flat(&mut owned, "", "diff", rect(x - 300, 0, x, 1000), &s, "");
        add_flat(
            &mut owned,
            "",
            "diff",
            rect(x + 150, 0, x + 450, 1000),
            &d,
            "",
        );
        mosfets.push((
            format!("M{k}"),
            mosfet_full(&g, &s, &d, 1000, 150, 1, 1, Polarity::NMOS),
        ));
    }
    // Duplicate M0 with same nets (parallel refusal), and duplicate M1 where
    // the first entry has different nets and the second matches.
    mosfets.push((
        "M0".to_owned(),
        mosfet_full("g0", "s0", "d0", 1000, 150, 1, 1, Polarity::NMOS),
    ));
    mosfets.insert(
        0,
        (
            "M1".to_owned(),
            mosfet_full("other", "x", "y", 1000, 150, 1, 1, Polarity::NMOS),
        ),
    );
    // Catching case for first-by-name lookup: unmatched PMOS `Z` first,
    // matching NMOS `Z` second, and matching PMOS `A` under `pplus`.
    // First-by-name sees `Z` as PMOS (matching `A`'s polarity) so polarity
    // disambiguation does not narrow and the channel is refused as ambiguous;
    // last-occurrence-wins sees `Z` as NMOS and returns `A`.
    let zx = 30_000;
    let z_channel_at = owned.len();
    add_flat(&mut owned, "", "diff", rect(zx, 0, zx + 150, 1000), "", "");
    add_flat(
        &mut owned,
        "",
        "poly",
        rect(zx, -200, zx + 150, 1200),
        "gz",
        "",
    );
    add_flat(
        &mut owned,
        "",
        "diff",
        rect(zx - 300, 0, zx, 1000),
        "sz",
        "",
    );
    add_flat(
        &mut owned,
        "",
        "diff",
        rect(zx + 150, 0, zx + 450, 1000),
        "dz",
        "",
    );
    add_flat(
        &mut owned,
        "",
        "pplus",
        rect(zx - 400, -300, zx + 550, 1300),
        "",
        "",
    );
    mosfets.push((
        "Z".to_owned(),
        mosfet_full("other_g", "sz", "dz", 1000, 150, 1, 1, Polarity::PMOS),
    ));
    mosfets.push((
        "Z".to_owned(),
        mosfet_full("gz", "sz", "dz", 1000, 150, 1, 1, Polarity::NMOS),
    ));
    mosfets.push((
        "A".to_owned(),
        mosfet_full("gz", "sz", "dz", 1000, 150, 1, 1, Polarity::PMOS),
    ));
    let borrowed = borrow_shapes(&owned);
    let actual = channels_at(&borrowed, &mosfets);
    let expected = channels_at_reference(&borrowed, &mosfets);
    assert_eq!(actual, expected);
    assert!(
        !actual.iter().any(|&(_, at)| at == z_channel_at),
        "first-by-name lookup must keep Z as PMOS and refuse the gz channel as ambiguous"
    );
}

/// Within one cell of 2,000 one-finger devices, recognising every finger
/// visits `O(n log n)` index nodes rather than scanning every poly and
/// diffusion region; likewise for 2,000 stacked wide horizontal strips
/// (centroid-bounds split) and 2,000 multi-polarity dummies with 2,000
/// implants.
#[test]
fn within_one_cell_index_visits_scale_logarithmically() {
    let n = 2000usize;
    // 1. 2,000 one-finger devices in a 2D array.
    let mut shapes = Vec::with_capacity(n * 4);
    let mut mosfets = Vec::with_capacity(n);
    for k in 0..n {
        let x = (k as i64 % 50) * 1500;
        let y = (k as i64 / 50) * 3000;
        let g = format!("g{k}");
        let s = format!("s{k}");
        let d = format!("d{k}");
        add_flat(
            &mut shapes,
            "",
            "diff",
            rect(x, y, x + 150, y + 1000),
            "",
            "",
        );
        add_flat(
            &mut shapes,
            "",
            "poly",
            rect(x, y - 200, x + 150, y + 1200),
            &g,
            "",
        );
        add_flat(
            &mut shapes,
            "",
            "diff",
            rect(x - 300, y, x, y + 1000),
            &s,
            "",
        );
        add_flat(
            &mut shapes,
            "",
            "diff",
            rect(x + 150, y, x + 450, y + 1000),
            &d,
            "",
        );
        mosfets.push((
            format!("M{k}"),
            mosfet_full(&g, &s, &d, 1000, 150, 1, 1, Polarity::NMOS),
        ));
    }
    let flat = borrow_flat(&shapes);
    let walk = [placed("", "big")];
    let modules = [("big", mosfets)];
    INDEX_VISITS.with(|v| v.set(0));
    let found = recognised(&flat, &walk, &modules).expect("valid big cell");
    assert_eq!(found.len(), n);
    let visits = INDEX_VISITS.with(std::cell::Cell::get);
    // Unindexed scan would touch ~6,000 * 2,000 = 12,000,000 shapes.
    assert!(visits < 60 * n, "too many index visits for grid: {visits}");

    // 2. 2,000 long horizontal strips stacked vertically (same x-centroid,
    //    200 um wide, 500 nm tall): centroid-bounds split must split along y.
    let mut strip_shapes = Vec::with_capacity(n * 4);
    let mut strip_mosfets = Vec::with_capacity(n);
    for k in 0..n {
        let y = (k as i64) * 2000;
        let g = format!("g{k}");
        let s = format!("s{k}");
        let d = format!("d{k}");
        add_flat(
            &mut strip_shapes,
            "",
            "diff",
            rect(0, y, 200_000, y + 150),
            "",
            "",
        );
        add_flat(
            &mut strip_shapes,
            "",
            "poly",
            rect(-200, y, 200_200, y + 150),
            &g,
            "",
        );
        add_flat(
            &mut strip_shapes,
            "",
            "diff",
            rect(0, y - 300, 200_000, y),
            &s,
            "",
        );
        add_flat(
            &mut strip_shapes,
            "",
            "diff",
            rect(0, y + 150, 200_000, y + 450),
            &d,
            "",
        );
        strip_mosfets.push((
            format!("M{k}"),
            mosfet_full(&g, &s, &d, 200_000, 150, 1, 1, Polarity::NMOS),
        ));
    }
    let flat = borrow_flat(&strip_shapes);
    let modules = [("big", strip_mosfets)];
    INDEX_VISITS.with(|v| v.set(0));
    let found = recognised(&flat, &walk, &modules).expect("valid strips cell");
    assert_eq!(found.len(), n);
    let visits = INDEX_VISITS.with(std::cell::Cell::get);
    assert!(
        visits < 60 * n,
        "too many index visits for strips: {visits}"
    );

    // 3. 2,000 NMOS + PMOS dummies of one size on vss, each under its own
    //    implant: lazy ImplantIndex keeps implant lookups O(log n).
    let mut imp_shapes = Vec::with_capacity(n * 5);
    for k in 0..n {
        let x = (k as i64 % 50) * 1500;
        let y = (k as i64 / 50) * 3000;
        let layer = if k % 2 == 0 { "nplus" } else { "pplus" };
        add_flat(
            &mut imp_shapes,
            "",
            "diff",
            rect(x, y, x + 150, y + 1000),
            "",
            "",
        );
        add_flat(
            &mut imp_shapes,
            "",
            "poly",
            rect(x, y - 200, x + 150, y + 1200),
            "vss",
            "",
        );
        add_flat(
            &mut imp_shapes,
            "",
            "diff",
            rect(x - 300, y, x, y + 1000),
            "vss",
            "",
        );
        add_flat(
            &mut imp_shapes,
            "",
            "diff",
            rect(x + 150, y, x + 450, y + 1000),
            "vss",
            "",
        );
        add_flat(
            &mut imp_shapes,
            "",
            layer,
            rect(x - 400, y - 300, x + 550, y + 1300),
            "",
            "",
        );
    }
    let flat = borrow_flat(&imp_shapes);
    let walk_imp = [Placed {
        path: "",
        name: "imp",
        external: false,
        dummies: vec![
            (
                "dn".to_owned(),
                mosfet_full(
                    "vss",
                    "vss",
                    "vss",
                    1000,
                    150,
                    (n / 2) as i32,
                    1,
                    Polarity::NMOS,
                ),
            ),
            (
                "dp".to_owned(),
                mosfet_full(
                    "vss",
                    "vss",
                    "vss",
                    1000,
                    150,
                    (n / 2) as i32,
                    1,
                    Polarity::PMOS,
                ),
            ),
        ],
    }];
    let modules = [("imp", vec![])];
    INDEX_VISITS.with(|v| v.set(0));
    let found = recognised(&flat, &walk_imp, &modules).expect("valid implants cell");
    assert_eq!(found.len(), n);
    let visits = INDEX_VISITS.with(std::cell::Cell::get);
    assert!(
        visits < 140 * n,
        "too many index visits with implants: {visits}"
    );
}

/// Edge-only poly candidates (8,000 identical poly rectangles ending at x = 0
/// beside 8,000 channels starting at x = 0) are rejected at the poly index's
/// root by strict overlap (`Query::Overlap`), visiting 0 nodes and finishing
/// quickly instead of visiting and sorting all 8,000 candidates per channel.
#[test]
fn edge_only_poly_candidates_are_rejected_without_scanning() {
    let n = 8000usize;
    let mut shapes = Vec::with_capacity(n * 2);
    for _ in 0..n {
        add_flat(&mut shapes, "", "poly", rect(-150, -200, 0, 1200), "g", "");
        add_flat(&mut shapes, "", "diff", rect(0, 0, 150, 1000), "", "");
    }
    let flat = borrow_flat(&shapes);
    let walk = [placed("", "edge_poly")];
    let modules = [("edge_poly", vec![])];
    INDEX_VISITS.with(|v| v.set(0));
    let t0 = std::time::Instant::now();
    let err = recognised(&flat, &walk, &modules).expect_err("edge-only poly cannot gate channels");
    let elapsed = t0.elapsed();
    let visits = INDEX_VISITS.with(std::cell::Cell::get);
    assert_eq!(err.len(), n);
    assert!(err.iter().all(|p| p.ends_with(" has no gate over it")));
    assert_eq!(
        visits, 0,
        "strict overlap must prune edge-only polys at the root, visited {visits} nodes"
    );
    assert!(
        elapsed < std::time::Duration::from_secs(5),
        "edge-only poly case took too long: {elapsed:?}"
    );

    // Smaller parity check against the unindexed reference with edge-only
    // polys and edge-only implants beside valid channels.
    let mut parity_shapes = Vec::new();
    let mut parity_mosfets = Vec::new();
    for k in 0..40 {
        add_flat(
            &mut parity_shapes,
            "",
            "poly",
            rect(-150, -200, 0, 1200),
            "edge_g",
            "",
        );
        add_flat(
            &mut parity_shapes,
            "",
            "pplus",
            rect(-400, -300, 0, 1300),
            "",
            "",
        );
        let y = (k as i64) * 2000;
        let g = format!("g{k}");
        let s = format!("s{k}");
        let d = format!("d{k}");
        add_flat(
            &mut parity_shapes,
            "",
            "diff",
            rect(0, y, 150, y + 1000),
            "",
            "",
        );
        add_flat(
            &mut parity_shapes,
            "",
            "poly",
            rect(0, y - 200, 150, y + 1200),
            &g,
            "",
        );
        add_flat(
            &mut parity_shapes,
            "",
            "diff",
            rect(-300, y, 0, y + 1000),
            &s,
            "",
        );
        add_flat(
            &mut parity_shapes,
            "",
            "diff",
            rect(150, y, 450, y + 1000),
            &d,
            "",
        );
        add_flat(
            &mut parity_shapes,
            "",
            "nplus",
            rect(-400, y - 300, 550, y + 1300),
            "",
            "",
        );
        parity_mosfets.push((
            format!("M{k}_n"),
            mosfet_full(&g, &s, &d, 1000, 150, 1, 1, Polarity::NMOS),
        ));
        parity_mosfets.push((
            format!("M{k}_p"),
            mosfet_full(&g, &s, &d, 1000, 150, 1, 1, Polarity::PMOS),
        ));
    }
    let parity_walk = [placed("", "edge_parity")];
    let parity_modules = vec![("edge_parity", parity_mosfets)];
    assert_matches_reference(
        "edge_only_parity",
        &parity_shapes,
        &parity_walk,
        &parity_modules,
    );
}

#[test]
fn overlapping_wells_have_the_outline_of_their_union() {
    // fingers_test.py's EdgesTest.test_overlapping, ported (F-1b): both
    // lists sorted, as the Python sorted them.
    let edge = |x0, y0, x1, y1| Edge { x0, y0, x1, y1 };
    let mut found = edges(&[rect(0, 0, 10, 10), rect(5, 5, 15, 15)]);
    found.sort_by_key(|e| (e.x0, e.y0, e.x1, e.y1));
    let mut expected = vec![
        edge(0, 0, 0, 10),
        edge(5, 10, 5, 15),
        edge(10, 0, 10, 5),
        edge(15, 5, 15, 15),
        edge(0, 0, 10, 0),
        edge(5, 15, 15, 15),
        edge(0, 10, 5, 10),
        edge(10, 5, 15, 5),
    ];
    expected.sort_by_key(|e| (e.x0, e.y0, e.x1, e.y1));
    assert_eq!(found, expected);
}

#[test]
fn abutting_wells_are_one_without_an_edge_between_them() {
    // fingers_test.py's EdgesTest.test_abutting, ported (F-1b): wells side
    // by side are one, without an edge between them; and none have no
    // edges (BoundaryTest.test_they_take_exactly_the_types_that_they_state's
    // `edges(())`, whose refusals of Python types were the binding's).
    let edge = |x0, y0, x1, y1| Edge { x0, y0, x1, y1 };
    let mut found = edges(&[rect(0, 0, 10, 10), rect(10, 0, 20, 10)]);
    found.sort_by_key(|e| (e.x0, e.y0, e.x1, e.y1));
    let mut expected = vec![
        edge(0, 0, 0, 10),
        edge(20, 0, 20, 10),
        edge(0, 0, 20, 0),
        edge(0, 10, 20, 10),
    ];
    expected.sort_by_key(|e| (e.x0, e.y0, e.x1, e.y1));
    assert_eq!(found, expected);
    assert_eq!(edges(&[]), []);
}
