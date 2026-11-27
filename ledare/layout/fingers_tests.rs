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
    // index, in the shapes' order.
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
